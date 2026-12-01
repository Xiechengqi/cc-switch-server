#![allow(dead_code)]

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use super::gemini_grounding::{scalar_range_for_cited_text, GroundingAccumulator, TextMapping};
use super::reasoning_bridge::{
    anthropic_block_from_openai_reasoning_item, anthropic_block_from_responses_reasoning_item,
    openai_reasoning_item_from_anthropic_block, reasoning_summary_text,
    responses_reasoning_item_from_anthropic_block, unsigned_responses_reasoning_item,
};
pub(super) use super::responses_tool_identity::ResponsesToolKind;
use super::responses_tool_identity::{
    HistoricalToolNames, ResponsesToolIdentity as ResponsesToolSpec, APPLY_PATCH_PROXY_NAME,
    CHAT_TOOL_NAME_MAX_LEN, LOCAL_SHELL_PROXY_NAME, TOOL_SEARCH_PROXY_NAME,
};
use super::tool_media::{
    extract_tool_media, flush_chat_media, queue_chat_media, sanitized_tool_text, ToolMediaPart,
    ToolMediaScope,
};
use super::tool_schema::{normalize_function_parameters, normalize_gemini_function_parameters};

pub(super) const DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS: u64 = 8192;
const DEFAULT_UPSTREAM_REFUSAL_MESSAGE: &str = "The upstream model refused to provide a response.";
const ANTHROPIC_BILLING_HEADER_PREFIX: &str = "x-anthropic-billing-header:";
#[derive(Debug, Clone, Default)]
pub(crate) struct ResponsesToolContext {
    chat_name_to_spec: BTreeMap<String, ResponsesToolSpec>,
    namespace_name_to_chat_name: BTreeMap<(String, String), String>,
    historical_names: HistoricalToolNames,
    validation_error: Option<String>,
    web_search_requested: bool,
}

impl ResponsesToolContext {
    pub(crate) fn retained_bytes(&self) -> usize {
        let chat_specs = self
            .chat_name_to_spec
            .iter()
            .fold(0usize, |bytes, (key, spec)| {
                bytes
                    .saturating_add(std::mem::size_of::<String>())
                    .saturating_add(std::mem::size_of::<ResponsesToolSpec>())
                    .saturating_add(std::mem::size_of::<usize>() * 3)
                    .saturating_add(key.capacity())
                    .saturating_add(spec.name.capacity())
                    .saturating_add(
                        spec.namespace
                            .as_ref()
                            .map_or(0, |namespace| namespace.capacity()),
                    )
            });
        let namespace_names = self.namespace_name_to_chat_name.iter().fold(
            0usize,
            |bytes, ((namespace, name), chat_name)| {
                bytes
                    .saturating_add(std::mem::size_of::<(String, String)>())
                    .saturating_add(std::mem::size_of::<String>())
                    .saturating_add(std::mem::size_of::<usize>() * 3)
                    .saturating_add(namespace.capacity())
                    .saturating_add(name.capacity())
                    .saturating_add(chat_name.capacity())
            },
        );
        chat_specs
            .saturating_add(namespace_names)
            .saturating_add(self.historical_names.retained_bytes())
            .saturating_add(self.validation_error.as_ref().map_or(0, String::capacity))
    }

    fn from_custom_tool_names(names: &BTreeSet<String>) -> Self {
        let mut context = Self::default();
        for name in names {
            context.add_spec(
                name.clone(),
                ResponsesToolSpec {
                    kind: ResponsesToolKind::Custom,
                    name: name.clone(),
                    namespace: None,
                },
            );
        }
        context
    }

    pub(crate) fn custom_tool_names(&self) -> BTreeSet<String> {
        self.chat_name_to_spec
            .iter()
            .filter(|(_, spec)| spec.kind == ResponsesToolKind::Custom)
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(crate) fn is_custom_tool_chat_name(&self, name: &str) -> bool {
        self.chat_name_to_spec
            .get(name)
            .is_some_and(|spec| spec.kind == ResponsesToolKind::Custom)
    }

    pub(super) fn tool_kind(&self, name: &str) -> Option<ResponsesToolKind> {
        self.chat_name_to_spec.get(name).map(|spec| spec.kind)
    }

    pub(super) fn has_longer_chat_name(&self, prefix: &str) -> bool {
        use std::ops::Bound::{Excluded, Unbounded};
        self.chat_name_to_spec
            .range::<str, _>((Excluded(prefix), Unbounded))
            .next()
            .is_some_and(|(name, _)| name.starts_with(prefix))
    }

    pub(super) fn chat_name_ready(&self, name: &str, terminal: bool) -> bool {
        !name.is_empty()
            && (!self.has_longer_chat_name(name) || (terminal && self.tool_kind(name).is_some()))
    }

    pub(super) fn requires_grok_emulation(&self) -> bool {
        self.chat_name_to_spec.values().any(|spec| {
            matches!(
                spec.kind,
                ResponsesToolKind::Namespace
                    | ResponsesToolKind::Custom
                    | ResponsesToolKind::ToolSearch
                    | ResponsesToolKind::ApplyPatch
                    | ResponsesToolKind::LocalShell
            )
        })
    }

    pub(super) fn web_search_requested(&self) -> bool {
        self.web_search_requested
    }

    fn has_tool_kind(&self, kind: ResponsesToolKind) -> bool {
        self.chat_name_to_spec
            .values()
            .any(|spec| spec.kind == kind)
    }

    pub(super) fn chat_name_for_response_function(
        &self,
        name: &str,
        namespace: Option<&str>,
    ) -> String {
        let Some(namespace) = namespace.filter(|value| !value.is_empty()) else {
            return name.to_string();
        };
        self.namespace_name_to_chat_name
            .get(&(namespace.to_string(), name.to_string()))
            .cloned()
            .unwrap_or_else(|| flatten_namespace_tool_name(namespace, name))
    }

    fn history_name(&self, item: &Value) -> Option<String> {
        self.history_name_from_object(item.as_object()?)
    }

    fn history_name_from_object(&self, item: &Map<String, Value>) -> Option<String> {
        let identity = response_history_tool_identity_object(item)?;
        self.historical_names.get(&identity).map(str::to_string)
    }

    fn validate_bridge_request(&self, input: &Value) -> Result<(), TransformError> {
        if let Some(error) = &self.validation_error {
            return Err(TransformError::new(error));
        }
        if let Some(choice) = input.get("tool_choice") {
            self.selected_chat_name(choice)?;
        }
        Ok(())
    }

    fn selected_chat_name(&self, choice: &Value) -> Result<Option<String>, TransformError> {
        let Some(object) = choice.as_object() else {
            return Ok(None);
        };
        let namespace = object
            .get("namespace")
            .or_else(|| choice.pointer("/function/namespace"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        let choice_type = object
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (kind, name) = match choice_type {
            "function" | "custom" => (
                if choice_type == "custom" {
                    ResponsesToolKind::Custom
                } else if namespace.is_some() {
                    ResponsesToolKind::Namespace
                } else {
                    ResponsesToolKind::Function
                },
                object
                    .get("name")
                    .or_else(|| choice.pointer("/function/name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            "tool_search" => (ResponsesToolKind::ToolSearch, "tool_search"),
            "apply_patch" => (ResponsesToolKind::ApplyPatch, "apply_patch"),
            "local_shell" => (ResponsesToolKind::LocalShell, "local_shell"),
            "tool" => {
                let name = object
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                return self
                    .chat_name_to_spec
                    .contains_key(name)
                    .then(|| Some(name.to_string()))
                    .ok_or_else(|| {
                        TransformError::new("Responses tool_choice references an undeclared tool")
                    });
            }
            _ => return Ok(None),
        };
        self.chat_name_to_spec.iter()
            .find(|(_, spec)| spec.kind == kind && spec.name == name && spec.namespace.as_deref() == namespace)
            .map(|(alias, _)| Some(alias.clone()))
            .ok_or_else(|| TransformError::new("Responses tool_choice references an undeclared tool identity or mismatched tool kind"))
    }

    pub(crate) fn response_item_id(&self, call_id: &str, chat_name: &str) -> String {
        let prefix = if self.is_custom_tool_chat_name(chat_name) {
            "ctc"
        } else {
            "fc"
        };
        format!("{prefix}_{call_id}")
    }

    pub(crate) fn response_item(
        &self,
        item_id: &str,
        status: &str,
        call_id: &str,
        chat_name: &str,
        arguments: &str,
    ) -> Value {
        match self.chat_name_to_spec.get(chat_name) {
            Some(spec) if spec.kind == ResponsesToolKind::ToolSearch => json!({
                "type": "tool_search_call",
                "status": status,
                "call_id": call_id,
                "execution": "client",
                "arguments": parse_tool_search_arguments(arguments)
            }),
            Some(spec) if spec.kind == ResponsesToolKind::Custom => {
                let mut item = json!({
                    "id": item_id, "type": "custom_tool_call", "status": status,
                    "call_id": call_id, "name": spec.name,
                    "input": if status == "incomplete" {
                        decoded_custom_tool_input(arguments).unwrap_or_default()
                    } else {
                        unwrap_custom_tool_input(arguments)
                    }
                });
                if let Some(namespace) = &spec.namespace {
                    item["namespace"] = json!(namespace);
                }
                item
            }
            Some(spec) if spec.kind == ResponsesToolKind::ApplyPatch => json!({
                "id": item_id,
                "type": "apply_patch_call",
                "status": status,
                "call_id": call_id,
                "operation": parse_emulated_object_argument(arguments, "operation")
            }),
            Some(spec) if spec.kind == ResponsesToolKind::LocalShell => json!({
                "id": item_id,
                "type": "local_shell_call",
                "status": status,
                "call_id": call_id,
                "action": parse_local_shell_action(arguments)
            }),
            Some(spec) => {
                let mut item = json!({
                    "id": item_id,
                    "type": "function_call",
                    "status": status,
                    "call_id": call_id,
                    "name": spec.name,
                    "arguments": arguments
                });
                if let Some(namespace) = spec.namespace.as_deref() {
                    item["namespace"] = json!(namespace);
                }
                item
            }
            None => json!({
                "id": item_id,
                "type": "function_call",
                "status": status,
                "call_id": call_id,
                "name": chat_name,
                "arguments": arguments
            }),
        }
    }

    fn add_spec(&mut self, chat_name: String, spec: ResponsesToolSpec) {
        if chat_name.is_empty() {
            return;
        }
        if let Some(previous) = self.chat_name_to_spec.get(&chat_name) {
            if previous != &spec && self.validation_error.is_none() {
                self.validation_error = Some(
                    if previous.kind == ResponsesToolKind::ToolSearch
                        || spec.kind == ResponsesToolKind::ToolSearch
                    {
                        "built-in tool_search conflicts with another converted tool identity"
                            .to_string()
                    } else {
                        format!("Responses tool identity collision at converted name '{chat_name}'; rename one of the tools")
                    },
                );
            }
            return;
        }
        if let Some(namespace) = spec.namespace.as_ref() {
            self.namespace_name_to_chat_name
                .insert((namespace.clone(), spec.name.clone()), chat_name.clone());
        }
        self.chat_name_to_spec.insert(chat_name, spec);
    }

    fn add_response_tool(&mut self, tool: &Value) {
        if let Some(name) = tool.as_str().map(str::trim).filter(|name| !name.is_empty()) {
            self.add_spec(
                name.to_string(),
                ResponsesToolSpec {
                    kind: ResponsesToolKind::Custom,
                    name: name.to_string(),
                    namespace: None,
                },
            );
            return;
        }
        match tool
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("function")
        {
            "custom" => {
                if let Some(name) = response_tool_name(tool) {
                    self.add_spec(
                        name.clone(),
                        ResponsesToolSpec {
                            kind: ResponsesToolKind::Custom,
                            name,
                            namespace: None,
                        },
                    );
                }
            }
            "tool_search" => self.add_spec(
                TOOL_SEARCH_PROXY_NAME.to_string(),
                ResponsesToolSpec {
                    kind: ResponsesToolKind::ToolSearch,
                    name: TOOL_SEARCH_PROXY_NAME.to_string(),
                    namespace: None,
                },
            ),
            "apply_patch" => self.add_spec(
                APPLY_PATCH_PROXY_NAME.to_string(),
                ResponsesToolSpec {
                    kind: ResponsesToolKind::ApplyPatch,
                    name: "apply_patch".to_string(),
                    namespace: None,
                },
            ),
            "local_shell" => self.add_spec(
                LOCAL_SHELL_PROXY_NAME.to_string(),
                ResponsesToolSpec {
                    kind: ResponsesToolKind::LocalShell,
                    name: "local_shell".to_string(),
                    namespace: None,
                },
            ),
            "namespace" => {
                let namespace = tool.get("name").and_then(Value::as_str).unwrap_or_default();
                for child in tool
                    .get("tools")
                    .or_else(|| tool.get("children"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if !matches!(
                        child.get("type").and_then(Value::as_str),
                        None | Some("" | "function" | "custom")
                    ) {
                        self.validation_error.get_or_insert_with(|| {
                            "Responses namespace may contain only function or custom tools"
                                .to_string()
                        });
                        continue;
                    }
                    let Some(name) = response_tool_name(child) else {
                        continue;
                    };
                    let chat_name = flatten_namespace_tool_name(namespace, &name);
                    self.add_spec(
                        chat_name,
                        ResponsesToolSpec {
                            kind: if child.get("type").and_then(Value::as_str) == Some("custom") {
                                ResponsesToolKind::Custom
                            } else {
                                ResponsesToolKind::Namespace
                            },
                            name,
                            namespace: Some(namespace.to_string()),
                        },
                    );
                }
            }
            "function" | "" => {
                if let Some(name) = response_tool_name(tool) {
                    self.add_spec(
                        name.clone(),
                        ResponsesToolSpec {
                            kind: ResponsesToolKind::Function,
                            name,
                            namespace: None,
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

impl From<BTreeSet<String>> for ResponsesToolContext {
    fn from(names: BTreeSet<String>) -> Self {
        Self::from_custom_tool_names(&names)
    }
}

pub(crate) fn responses_tool_context(input: &Value) -> ResponsesToolContext {
    let mut context = ResponsesToolContext {
        web_search_requested: request_has_web_search_tool(input),
        ..Default::default()
    };
    for tool in response_tools_from_request(input) {
        if input.get("contents").is_some() {
            if let Some(declarations) = tool
                .get("functionDeclarations")
                .or_else(|| tool.get("function_declarations"))
                .and_then(Value::as_array)
            {
                for declaration in declarations {
                    context.add_response_tool(declaration);
                }
                continue;
            }
        }
        context.add_response_tool(tool);
    }
    match HistoricalToolNames::build(
        response_input_items(input)
            .iter()
            .filter_map(response_history_tool_identity)
            .collect(),
        context
            .chat_name_to_spec
            .iter()
            .map(|(alias, spec)| (alias.clone(), spec.clone())),
    ) {
        Ok(names) => context.historical_names = names,
        Err(error) => {
            context.validation_error.get_or_insert(error);
        }
    }
    context
}

fn response_history_tool_identity(item: &Value) -> Option<ResponsesToolSpec> {
    response_history_tool_identity_object(item.as_object()?)
}

fn response_history_tool_identity_object(item: &Map<String, Value>) -> Option<ResponsesToolSpec> {
    let namespace = item
        .get("namespace")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let (kind, name) = match item.get("type").and_then(Value::as_str)? {
        "function_call" => (
            if namespace.is_some() {
                ResponsesToolKind::Namespace
            } else {
                ResponsesToolKind::Function
            },
            item.get("name").and_then(Value::as_str)?,
        ),
        "custom_tool_call" => (
            ResponsesToolKind::Custom,
            item.get("name").and_then(Value::as_str)?,
        ),
        "tool_search_call" => (ResponsesToolKind::ToolSearch, "tool_search"),
        "apply_patch_call" => (ResponsesToolKind::ApplyPatch, "apply_patch"),
        "local_shell_call" => (ResponsesToolKind::LocalShell, "local_shell"),
        _ => return None,
    };
    Some(ResponsesToolSpec {
        kind,
        name: name.to_string(),
        namespace,
    })
}

fn request_has_web_search_tool(input: &Value) -> bool {
    input
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|tool| {
            tool.get("googleSearch")
                .or_else(|| tool.get("google_search"))
                .is_some_and(Value::is_object)
                || [tool.get("type"), tool.get("name")]
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .map(str::to_ascii_lowercase)
                    .any(|value| value.starts_with("web_search") || value == "google_search")
        })
}

pub(crate) fn responses_tool_context_from_bytes(input: &[u8]) -> ResponsesToolContext {
    serde_json::from_slice::<Value>(input)
        .ok()
        .map(|value| responses_tool_context(&value))
        .unwrap_or_default()
}

pub(crate) fn normalize_grok_responses_tool_compatibility(
    input: &mut Value,
) -> Result<bool, TransformError> {
    validate_response_tool_type_collisions(input)?;
    let context = responses_tool_context(input);
    context.validate_bridge_request(input)?;
    let explicit_reset = response_tools_explicitly_reset(input);
    let Some(object) = input.as_object_mut() else {
        return Ok(false);
    };
    let mut changed = false;
    let mut loaded_tools = Vec::new();

    if object.get("tools").is_some_and(Value::is_null) {
        object.remove("tools");
        changed = true;
    } else if let Some(tools) = object.get_mut("tools") {
        let source = tools
            .as_array()
            .ok_or_else(|| TransformError::new("Grok Responses tools must be an array"))?
            .clone();
        let normalized = normalize_grok_response_tool_list(&source, &context, false)?;
        changed |= normalized != source;
        *tools = Value::Array(normalized);
    }

    if let Some(items) = object.get_mut("input").and_then(Value::as_array_mut) {
        for item in items {
            let Some(item_object) = item.as_object_mut() else {
                continue;
            };
            match item_object.get("type").and_then(Value::as_str) {
                Some("additional_tools") => {
                    let source = item_object
                        .get("tools")
                        .and_then(Value::as_array)
                        .ok_or_else(|| {
                            TransformError::new(
                                "Grok Responses additional_tools.tools must be an array",
                            )
                        })?
                        .clone();
                    let normalized = if explicit_reset {
                        Vec::new()
                    } else {
                        normalize_grok_response_tool_list(&source, &context, true)?
                    };
                    changed |= normalized != source;
                    item_object.insert("tools".to_string(), Value::Array(normalized));
                }
                Some("tool_search_output") => {
                    if let Some(tools) =
                        history_declaration_tools(item_object).filter(|_| !explicit_reset)
                    {
                        loaded_tools
                            .extend(normalize_grok_response_tool_list(tools, &context, true)?);
                    }
                    *item = normalize_grok_tool_history_item(item_object, &context)?;
                    changed = true;
                }
                Some(
                    "custom_tool_call"
                    | "custom_tool_call_output"
                    | "tool_search_call"
                    | "apply_patch_call"
                    | "apply_patch_call_output"
                    | "local_shell_call"
                    | "local_shell_call_output",
                ) => {
                    *item = normalize_grok_tool_history_item(item_object, &context)?;
                    changed = true;
                }
                Some("function_call") => {
                    let Some(alias) = context.history_name_from_object(item_object) else {
                        continue;
                    };
                    changed |= item_object.get("name").and_then(Value::as_str)
                        != Some(alias.as_str())
                        || item_object.contains_key("namespace");
                    item_object.insert("name".to_string(), Value::String(alias));
                    item_object.remove("namespace");
                }
                _ => {}
            }
        }
    }

    if !loaded_tools.is_empty() {
        let target = object
            .entry("tools")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| TransformError::new("Grok Responses tools must be an array"))?;
        for tool in loaded_tools {
            if !target.contains(&tool) {
                target.push(tool);
            }
        }
        changed = true;
    }

    if let Some(tool_choice) = object.get_mut("tool_choice") {
        changed |= normalize_grok_tool_choice(tool_choice, &context)?;
    }
    if context.has_tool_kind(ResponsesToolKind::ToolSearch)
        && object.get("parallel_tool_calls").and_then(Value::as_bool) != Some(false)
    {
        object.insert("parallel_tool_calls".to_string(), Value::Bool(false));
        changed = true;
    }
    Ok(changed)
}

fn normalize_grok_response_tool_list(
    tools: &[Value],
    context: &ResponsesToolContext,
    force_deferred: bool,
) -> Result<Vec<Value>, TransformError> {
    let mut output = Vec::new();
    for tool in tools {
        output.extend(normalize_grok_response_tool(tool, context, force_deferred)?);
    }
    Ok(output)
}

fn normalize_grok_response_tool(
    tool: &Value,
    context: &ResponsesToolContext,
    force_deferred: bool,
) -> Result<Vec<Value>, TransformError> {
    let object = tool
        .as_object()
        .ok_or_else(|| TransformError::new("Grok Responses tool declaration must be an object"))?;
    let tool_type = object
        .get("type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| TransformError::new("Grok Responses tool type is required"))?;
    match tool_type {
        "function" => {
            let name = response_tool_name(tool)
                .ok_or_else(|| TransformError::new("Grok Responses function name is required"))?;
            if object.get("defer_loading").and_then(Value::as_bool) == Some(true) && !force_deferred
            {
                return Ok(Vec::new());
            }
            let mut normalized = object.clone();
            normalized.insert("name".to_string(), Value::String(name));
            normalized.remove("defer_loading");
            Ok(vec![Value::Object(normalized)])
        }
        "namespace" => {
            let namespace = object
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| TransformError::new("Grok Responses namespace name is required"))?;
            let children = object
                .get("tools")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    TransformError::new("Grok Responses namespace tools must be an array")
                })?;
            let mut output = Vec::new();
            for child in children {
                if !matches!(
                    child.get("type").and_then(Value::as_str),
                    Some("function" | "custom")
                ) {
                    return Err(TransformError::new(
                        "Grok Responses namespace may contain only function or custom tools",
                    ));
                }
                if child.get("defer_loading").and_then(Value::as_bool) == Some(true)
                    && !force_deferred
                {
                    continue;
                }
                let name = response_tool_name(child).ok_or_else(|| {
                    TransformError::new("Grok Responses namespace function name is required")
                })?;
                let alias = context.chat_name_for_response_function(&name, Some(namespace));
                let mut normalized = child.as_object().cloned().unwrap_or_default();
                normalized.insert("name".to_string(), Value::String(alias));
                normalized.remove("defer_loading");
                output.extend(normalize_grok_response_tool(
                    &Value::Object(normalized),
                    context,
                    force_deferred,
                )?);
            }
            Ok(output)
        }
        "custom" => {
            let name = response_tool_name(tool).ok_or_else(|| {
                TransformError::new("Grok Responses custom tool name is required")
            })?;
            let mut description = object
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if !description.is_empty() {
                description.push('\n');
            }
            description.push_str("Provide the custom tool input in the input string field.");
            Ok(vec![json!({
                "type": "function",
                "name": name,
                "description": description,
                "parameters": {
                    "type": "object",
                    "properties": {"input": {"type": "string"}},
                    "required": ["input"],
                    "additionalProperties": false
                }
            })])
        }
        "tool_search" => Ok(vec![json!({
            "type": "function",
            "name": TOOL_SEARCH_PROXY_NAME,
            "description": object.get("description").cloned().unwrap_or_else(|| json!("Search and load Codex tools or connectors for the current task.")),
            "parameters": object.get("parameters").cloned().unwrap_or_else(|| json!({
                "type": "object",
                "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}},
                "required": ["query"]
            }))
        })]),
        "apply_patch" => Ok(vec![json!({
            "type": "function",
            "name": APPLY_PATCH_PROXY_NAME,
            "description": "Create, update, or delete one file using a structured V4A patch operation. create_file and update_file require path and diff; delete_file requires path.",
            "parameters": {
                "type": "object",
                "properties": {"operation": {
                    "type": "object",
                    "properties": {
                        "type": {"type": "string", "enum": ["create_file", "update_file", "delete_file"]},
                        "path": {"type": "string", "minLength": 1},
                        "diff": {"type": "string"}
                    },
                    "required": ["type", "path"],
                    "additionalProperties": false
                }},
                "required": ["operation"],
                "additionalProperties": false
            },
            "strict": true
        })]),
        "local_shell" => Ok(vec![json!({
            "type": "function",
            "name": LOCAL_SHELL_PROXY_NAME,
            "description": "Execute one local shell action and return its output.",
            "parameters": {
                "type": "object",
                "properties": {"action": {"type": "object"}},
                "required": ["action"],
                "additionalProperties": false
            }
        })]),
        "web_search_preview" | "web_search_preview_2025_03_11" | "web_search_2025_08_26" => {
            let mut normalized = json!({"type": "web_search"});
            // Preserve this permission control until the Grok wire boundary
            // validates it. Dropping false here would silently broaden access.
            if let Some(control) = object.get("external_web_access") {
                normalized["external_web_access"] = control.clone();
            }
            Ok(vec![normalized])
        }
        _ => Ok(vec![tool.clone()]),
    }
}

fn normalize_grok_tool_history_item(
    item: &Map<String, Value>,
    context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    let item_type = item.get("type").and_then(Value::as_str).unwrap_or_default();
    let call_id = item
        .get("call_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match item_type {
        "custom_tool_call" => {
            let name = context.history_name_from_object(item).unwrap_or_default();
            let input = item.get("input").and_then(Value::as_str).ok_or_else(|| {
                TransformError::new("Grok Responses custom_tool_call.input must be a string")
            })?;
            Ok(json!({
                "type": "function_call", "call_id": call_id, "name": name,
                "arguments": json!({"input": input}).to_string()
            }))
        }
        "tool_search_call" => Ok(json!({
            "type": "function_call", "call_id": call_id, "name": context.history_name_from_object(item),
            "arguments": response_history_arguments(item.get("arguments").or_else(|| item.get("query")))
        })),
        "apply_patch_call" => Ok(json!({
            "type": "function_call", "call_id": call_id, "name": context.history_name_from_object(item),
            "arguments": json!({"operation": item.get("operation").cloned().unwrap_or(Value::Null)}).to_string()
        })),
        "local_shell_call" => Ok(json!({
            "type": "function_call", "call_id": call_id, "name": context.history_name_from_object(item),
            "arguments": json!({"action": item.get("action").cloned().unwrap_or(Value::Null)}).to_string()
        })),
        "custom_tool_call_output" | "apply_patch_call_output" | "local_shell_call_output" => {
            let output = if item_type == "apply_patch_call_output" {
                let status = item
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("completed");
                let detail = response_tool_output_text(item.get("output"));
                if detail.is_empty() {
                    format!("Apply patch status: {status}")
                } else {
                    format!("Apply patch status: {status}\n{detail}")
                }
            } else {
                response_tool_output_text(item.get("output"))
            };
            Ok(json!({
                "type": "function_call_output", "call_id": call_id,
                "output": output
            }))
        }
        "tool_search_output" => Ok(json!({
            "type": "function_call_output", "call_id": call_id,
            "output": json!({"tools": item.get("tools").cloned().unwrap_or_else(|| json!([]))}).to_string()
        })),
        _ => Ok(Value::Object(item.clone())),
    }
}

fn response_history_arguments(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.clone(),
        Some(value) => value.to_string(),
        None => "{}".to_string(),
    }
}

fn normalize_grok_tool_choice(
    choice: &mut Value,
    context: &ResponsesToolContext,
) -> Result<bool, TransformError> {
    let Some(name) = context.selected_chat_name(choice)? else {
        return Ok(false);
    };
    *choice = json!({"type": "function", "name": name});
    Ok(true)
}

pub(crate) fn restore_grok_responses_tool_items(value: &mut Value, context: &ResponsesToolContext) {
    restore_grok_responses_tool_items_inner(value, context);
}

fn restore_grok_responses_tool_items_inner(value: &mut Value, context: &ResponsesToolContext) {
    match value {
        Value::Array(items) => {
            for item in items {
                restore_grok_responses_tool_items_inner(item, context);
            }
        }
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("function_call") {
                let name = object
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if context
                    .tool_kind(name)
                    .is_some_and(|kind| kind != ResponsesToolKind::Function)
                {
                    let item_id = object
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("fc_tool");
                    let call_id = object
                        .get("call_id")
                        .and_then(Value::as_str)
                        .unwrap_or("call_tool");
                    let status = object
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("completed");
                    let arguments = object
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    *value = context.response_item(item_id, status, call_id, name, arguments);
                    return;
                }
            }
            for child in object.values_mut() {
                restore_grok_responses_tool_items_inner(child, context);
            }
        }
        _ => {}
    }
}

fn parse_emulated_object_argument(arguments: &str, key: &str) -> Value {
    serde_json::from_str::<Value>(arguments)
        .ok()
        .and_then(|value| value.get(key).cloned().or(Some(value)))
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn parse_local_shell_action(arguments: &str) -> Value {
    let action = parse_emulated_object_argument(arguments, "action");
    if !action.as_object().is_some_and(Map::is_empty) {
        return action;
    }
    json!({"type": "exec", "command": arguments})
}

fn flatten_namespace_tool_name(namespace: &str, name: &str) -> String {
    let full_name = format!("{namespace}__{name}");
    if full_name.len() <= CHAT_TOOL_NAME_MAX_LEN {
        return full_name;
    }

    let digest = Sha256::digest(full_name.as_bytes());
    let hash = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let suffix = format!("__{hash}");
    let prefix_len = CHAT_TOOL_NAME_MAX_LEN.saturating_sub(suffix.len());
    let mut prefix = String::new();
    for character in full_name.chars() {
        if prefix.len() + character.len_utf8() > prefix_len {
            break;
        }
        prefix.push(character);
    }
    format!("{prefix}{suffix}")
}

fn parse_tool_search_arguments(arguments: &str) -> Value {
    if arguments.trim().is_empty() {
        return json!({});
    }
    serde_json::from_str::<Value>(arguments)
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({"query": arguments}))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransformError {
    message: String,
}

impl TransformError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for TransformError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TransformError {}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamPayload {
    Json(Value),
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamFrame {
    pub event: Option<&'static str>,
    pub payload: StreamPayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReasoningEffortMode {
    Passthrough,
    Ollama,
}

impl StreamFrame {
    pub fn json(payload: Value) -> Self {
        Self {
            event: None,
            payload: StreamPayload::Json(payload),
        }
    }

    pub fn event(event: &'static str, payload: Value) -> Self {
        Self {
            event: Some(event),
            payload: StreamPayload::Json(payload),
        }
    }

    pub fn done() -> Self {
        Self {
            event: None,
            payload: StreamPayload::Done,
        }
    }
}

pub(crate) fn openai_chat_to_kiro(input: &Value) -> Result<Value, TransformError> {
    openai_chat_to_anthropic_with_policy(input, false, true)
}

pub(crate) fn openai_responses_to_kiro(input: &Value) -> Result<Value, TransformError> {
    openai_responses_to_anthropic_with_policy(input, false, true)
}

pub fn openai_chat_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    openai_chat_to_anthropic_with_policy(input, false, false)
}

#[cfg(test)]
mod claude_fable52_tests {
    use super::*;
    #[test]
    fn oauth_fable52_preserves_effort_system_position_and_cache_blocks_only_on_reviewed_path() {
        let input = json!({"model":"claude-fable-5-2","reasoning_effort":"xhigh","messages":[
            {"role":"system","content":[{"type":"text","text":"first","cache_control":{"type":"ephemeral"}},{"type":"text","text":"second"}]},
            {"role":"user","content":"hello"},{"role":"system","content":"new instructions"}
        ]});
        let output = openai_chat_to_claude_oauth(&input).unwrap();
        assert_eq!(output["output_config"]["effort"], "xhigh");
        assert_eq!(output["system"].as_array().unwrap().len(), 2);
        assert!(output["system"][0].get("cache_control").is_some());
        assert_eq!(output["messages"][1]["role"], "system");
        let legacy = openai_chat_to_anthropic(&input).unwrap();
        assert_eq!(legacy["output_config"]["effort"], "max");
        assert!(legacy["messages"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["role"] != "system"));
        let responses = json!({"model":"claude-fable-5-2","reasoning":{"effort":"xhigh"},"input":[
            {"role":"user","content":"hello"},{"role":"developer","content":[{"type":"input_text","text":"changed","cache_control":{"type":"ephemeral"}}]}
        ]});
        let output = openai_responses_to_claude_oauth(&responses).unwrap();
        assert_eq!(output["output_config"]["effort"], "xhigh");
        assert_eq!(output["messages"][1]["role"], "system");
        assert!(output["messages"][1]["content"][0]
            .get("cache_control")
            .is_some());
    }

    #[test]
    fn oauth_system_queue_never_demotes_or_loses_instructions_and_keeps_strict_tools() {
        for responses in [false, true] {
            let field = if responses { "input" } else { "messages" };
            let convert = if responses {
                openai_responses_to_claude_oauth
            } else {
                openai_chat_to_claude_oauth
            };
            let mut input = json!({"model":"claude-fable-5-2"});
            input[field] = json!([
                {"role":"user","content":"first"}, {"role":"assistant","content":"answer"},
                {"role":"system","content":"after assistant"},
                {"role":"developer","content":"second instruction"},
                {"role":"user","content":"second"},
                {"role":"system","content":"after user"},
                {"role":"developer","content":"adjacent instruction"}
            ]);
            input["tools"] = if responses {
                json!([{"type":"function","name":"strict_tool","parameters":{"type":"object","properties":{"bad name":{"type":"string"}}},"strict":true}])
            } else {
                json!([{"type":"function","function":{"name":"strict_tool","parameters":{"type":"object","properties":{"bad name":{"type":"string"}}},"strict":true}}])
            };
            let output = convert(&input).unwrap();
            assert_eq!(output["messages"][3]["role"], "system");
            let texts = output["messages"][3]["content"]
                .as_array()
                .unwrap()
                .iter()
                .map(|block| block["text"].as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                texts,
                [
                    "after assistant",
                    "second instruction",
                    "after user",
                    "adjacent instruction"
                ]
            );
            assert_eq!(output["tools"][0]["strict"], true);
            input[field].as_array_mut().unwrap().truncate(4);
            assert!(
                convert(&input).is_err(),
                "unplaceable instruction must not be silently demoted"
            );
        }
    }
}

pub(crate) fn openai_chat_to_claude_oauth(input: &Value) -> Result<Value, TransformError> {
    let mut output =
        openai_chat_to_anthropic_with_policy(input, claude_oauth_system_policy(input), false)?;
    preserve_claude_tool_strictness(input, &mut output);
    Ok(output)
}

fn preserve_claude_tool_strictness(input: &Value, output: &mut Value) {
    let strict: HashMap<&str, bool> = input
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tool| {
            let function = tool.get("function").unwrap_or(tool);
            Some((
                function.get("name")?.as_str()?,
                function
                    .get("strict")
                    .or_else(|| tool.get("strict"))?
                    .as_bool()?,
            ))
        })
        .collect();
    for tool in output
        .get_mut("tools")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if let Some(value) = tool
            .get("name")
            .and_then(Value::as_str)
            .and_then(|name| strict.get(name))
        {
            tool["strict"] = json!(value);
        }
    }
}

fn claude_oauth_system_policy(input: &Value) -> bool {
    input
        .get("model")
        .and_then(Value::as_str)
        .and_then(crate::domain::claude_models::claude_model_capability)
        .is_some_and(|capability| capability.mid_conversation_system)
}

fn claude_system_blocks(value: &Value) -> Result<Vec<Value>, TransformError> {
    match value {
        Value::String(text) => Ok(vec![json!({"type":"text", "text":text})]),
        Value::Array(parts) => parts
            .iter()
            .map(|part| {
                if !matches!(
                    part.get("type").and_then(Value::as_str),
                    Some("text" | "input_text" | "output_text")
                ) {
                    return Err(TransformError::new("Claude system instructions support text blocks only; refusing to drop non-text content"));
                }
                let text = part.get("text").and_then(Value::as_str).ok_or_else(|| TransformError::new("Claude system text block must contain a string"))?;
                let mut block = json!({"type":"text","text":text});
                if let Some(cache) = part.get("cache_control") {
                    block["cache_control"] = cache.clone();
                }
                Ok(block)
            })
            .collect(),
        Value::Null => Ok(Vec::new()),
        _ => Err(TransformError::new("Claude system instructions must be text or text blocks")),
    }
}

fn emit_pending_claude_system(messages: &mut Vec<Value>, pending: &mut Vec<Value>) {
    if messages
        .last()
        .is_some_and(|message| message["role"] == "system")
    {
        if let Some(content) = messages
            .last_mut()
            .and_then(|message| message.get_mut("content"))
            .and_then(Value::as_array_mut)
        {
            content.append(pending);
        }
        return;
    }
    if !pending.is_empty()
        && messages
            .last()
            .is_some_and(|message| message["role"] == "user")
    {
        messages.push(json!({"role":"system","content":std::mem::take(pending)}));
    }
}

fn openai_chat_to_anthropic_with_policy(
    input: &Value,
    preserve_system: bool,
    preserve_tool_turns: bool,
) -> Result<Value, TransformError> {
    let messages = input
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("openai chat messages must be an array"))?;
    let mut output_messages = Vec::new();
    let mut system_parts = Vec::new();
    let mut leading_system = true;
    let mut system_blocks = Vec::new();
    let mut pending_system = Vec::new();

    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user");
        if matches!(role, "system" | "developer") {
            if preserve_system {
                if leading_system {
                    system_blocks.extend(claude_system_blocks(&message["content"])?);
                } else {
                    pending_system.extend(claude_system_blocks(&message["content"])?);
                    emit_pending_claude_system(&mut output_messages, &mut pending_system);
                }
            } else if leading_system {
                collect_text_like(&message["content"], &mut system_parts);
            } else if let Some(message) = demoted_system_message(message.get("content")) {
                output_messages.push(message);
            }
            continue;
        }
        leading_system = false;
        output_messages.extend(openai_chat_message_to_anthropic(message, role)?);
        emit_pending_claude_system(&mut output_messages, &mut pending_system);
    }
    if !pending_system.is_empty() {
        return Err(TransformError::new(
            "Claude mid-conversation system instructions require a following user turn",
        ));
    }
    if let Some(instruction) = input
        .get("response_format")
        .and_then(claude_structured_output_instruction)
    {
        if preserve_system {
            system_blocks.push(json!({"type":"text","text":instruction}));
        } else {
            system_parts.push(instruction);
        }
    }

    merge_adjacent_anthropic_messages(&mut output_messages);
    drop_empty_anthropic_messages(&mut output_messages);
    if !preserve_tool_turns {
        drop_incomplete_anthropic_tool_turns(&mut output_messages);
    }
    drop_empty_anthropic_messages(&mut output_messages);
    merge_adjacent_anthropic_messages(&mut output_messages);
    order_anthropic_tool_results_first(&mut output_messages);
    if output_messages.is_empty() {
        return Err(TransformError::new(
            "openai chat messages contain no valid anthropic messages",
        ));
    }
    ensure_leading_anthropic_user_message(&mut output_messages);
    let thinking_history_is_valid = trailing_turn_supports_thinking(&output_messages, false);

    let mut output = Map::new();
    copy_string(input, &mut output, "model");
    if !system_parts.is_empty() {
        output.insert("system".to_string(), Value::String(system_parts.join("\n")));
    }
    if !system_blocks.is_empty() {
        output.insert("system".to_string(), Value::Array(system_blocks));
    }
    output.insert("messages".to_string(), Value::Array(output_messages));
    copy_bool(input, &mut output, "stream");
    copy_object(input, &mut output, "metadata");
    if let Some(tools) = openai_tools_to_anthropic(input.get("tools")) {
        output.insert("tools".to_string(), tools);
    }
    apply_openai_request_controls_to_anthropic(
        input,
        &mut output,
        &["max_completion_tokens", "max_tokens", "max_output_tokens"],
    );
    apply_openai_reasoning_to_anthropic(
        input,
        &mut output,
        thinking_history_is_valid,
        preserve_system,
    )?;
    apply_openai_tool_controls_to_anthropic(input, &mut output, None)?;

    Ok(Value::Object(output))
}

pub fn openai_responses_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    openai_responses_to_anthropic_with_policy(input, false, false)
}

pub(crate) fn openai_responses_to_claude_oauth(input: &Value) -> Result<Value, TransformError> {
    let mut output =
        openai_responses_to_anthropic_with_policy(input, claude_oauth_system_policy(input), false)?;
    preserve_claude_tool_strictness(input, &mut output);
    Ok(output)
}

fn openai_responses_to_anthropic_with_policy(
    input: &Value,
    preserve_system: bool,
    preserve_tool_turns: bool,
) -> Result<Value, TransformError> {
    validate_response_tool_type_collisions(input)?;
    validate_anthropic_tool_search_execution(input)?;
    super::responses_phase::observe_items(input, "input", "messages", "request");
    let tool_context = responses_tool_context(input);
    tool_context.validate_bridge_request(input)?;
    let mut output = Map::new();
    copy_string(input, &mut output, "model");
    copy_bool(input, &mut output, "stream");
    copy_object(input, &mut output, "metadata");
    if let Some(tools) = openai_response_tools_to_anthropic(input, &tool_context)? {
        output.insert("tools".to_string(), tools);
    }
    apply_openai_request_controls_to_anthropic(
        input,
        &mut output,
        &["max_output_tokens", "max_completion_tokens", "max_tokens"],
    );
    let mut system_parts = Vec::new();
    let mut system_blocks = Vec::new();
    if preserve_system {
        system_blocks.extend(claude_system_blocks(&input["instructions"])?);
    }
    append_response_system_text(input.get("instructions"), &mut system_parts);
    if let Some(items) = input.get("input").and_then(Value::as_array) {
        for item in items.iter().take_while(|item| {
            matches!(
                item.get("role").and_then(Value::as_str),
                Some("system" | "developer")
            )
        }) {
            if preserve_system {
                system_blocks.extend(claude_system_blocks(&item["content"])?);
            } else {
                append_response_system_text(item.get("content"), &mut system_parts);
            }
        }
    }
    if let Some(instruction) = input
        .pointer("/text/format")
        .or_else(|| input.get("response_format"))
        .and_then(claude_structured_output_instruction)
    {
        if preserve_system {
            system_blocks.push(json!({"type":"text","text":instruction}));
        } else {
            system_parts.push(instruction);
        }
    }
    if preserve_system {
        if !system_blocks.is_empty() {
            output.insert("system".to_string(), Value::Array(system_blocks));
        }
    } else if !system_parts.is_empty() {
        output.insert(
            "system".to_string(),
            Value::String(system_parts.join("\n\n")),
        );
    }

    let fable_52 = !preserve_tool_turns
        && input
            .get("model")
            .and_then(Value::as_str)
            .and_then(crate::domain::claude_models::claude_model_capability)
            .is_some_and(|capability| capability.id == "claude-fable-5-2");
    let mut lost_turn_thinking = false;
    let mut messages = Vec::new();
    match input.get("input") {
        Some(Value::String(text)) => messages.push(json!({
            "role": "user",
            "content": [{"type": "text", "text": text}]
        })),
        Some(Value::Array(items)) => {
            let mut leading_system = true;
            let mut pending_system = Vec::new();
            for item in items {
                if matches!(
                    item.get("role").and_then(Value::as_str),
                    Some("system" | "developer")
                ) {
                    if !leading_system {
                        if preserve_system {
                            pending_system.extend(claude_system_blocks(&item["content"])?);
                            emit_pending_claude_system(&mut messages, &mut pending_system);
                        } else if let Some(message) = demoted_system_message(item.get("content")) {
                            messages.push(message);
                        }
                    }
                    continue;
                }
                leading_system = false;
                let converted = openai_response_item_to_anthropic(item, &tool_context)?;
                if fable_52 {
                    if item["role"] == "user" {
                        lost_turn_thinking = false;
                    }
                    if (item["type"] == "reasoning" && converted.is_empty())
                        || (item["role"] == "assistant"
                            && item["content"].as_array().is_some_and(|blocks| {
                                blocks.iter().any(|block| {
                                    matches!(
                                        block["type"].as_str(),
                                        Some("thinking" | "redacted_thinking")
                                    ) && !anthropic_history_thinking_is_signed(block)
                                })
                            }))
                    {
                        lost_turn_thinking = true;
                    }
                }
                messages.extend(converted);
                emit_pending_claude_system(&mut messages, &mut pending_system);
            }
            if !pending_system.is_empty() {
                return Err(TransformError::new(
                    "Claude mid-conversation system instructions require a following user turn",
                ));
            }
        }
        _ => return Err(TransformError::new("openai responses input is required")),
    }
    merge_adjacent_anthropic_messages(&mut messages);
    drop_empty_anthropic_messages(&mut messages);
    // Check the original pairing before generic history cleanup can demote an
    // unmatched tool result to text. Missing opaque reasoning is not a skipped turn.
    let fable_tool_turn = fable_52
        && messages
            .iter()
            .rev()
            .find(|message| message["role"] != "system")
            .is_some_and(|message| {
                !anthropic_message_block_ids(message, "tool_result", "tool_use_id").is_empty()
            });
    if fable_tool_turn && (lost_turn_thinking || !trailing_turn_supports_thinking(&messages, true))
    {
        return Err(TransformError::new(
            "Claude Fable 5.2 tool continuation requires paired calls and intact thinking history",
        ));
    }
    if !preserve_tool_turns {
        drop_incomplete_anthropic_tool_turns(&mut messages);
    }
    drop_empty_anthropic_messages(&mut messages);
    merge_adjacent_anthropic_messages(&mut messages);
    order_anthropic_tool_results_first(&mut messages);
    if messages.is_empty() {
        return Err(TransformError::new(
            "openai responses input contains no valid anthropic messages",
        ));
    }
    ensure_leading_anthropic_user_message(&mut messages);
    let thinking_history_is_valid = trailing_turn_supports_thinking(&messages, fable_tool_turn);
    output.insert("messages".to_string(), Value::Array(messages));
    apply_openai_reasoning_to_anthropic(
        input,
        &mut output,
        thinking_history_is_valid,
        preserve_system,
    )?;
    apply_openai_tool_controls_to_anthropic(input, &mut output, Some(&tool_context))?;

    Ok(Value::Object(output))
}

fn claude_structured_output_instruction(format: &Value) -> Option<String> {
    const JSON_ONLY: &str = "You must format your entire response as a valid JSON object. Do not include explanations, Markdown code blocks, or text outside the JSON object.";
    match format.get("type").and_then(Value::as_str)?.trim() {
        "json_object" => Some(JSON_ONLY.to_string()),
        "json_schema" => {
            let descriptor = format.get("json_schema").unwrap_or(format);
            let Some(schema) = descriptor.get("schema").or_else(|| format.get("schema")) else {
                return Some(JSON_ONLY.to_string());
            };
            let mut instruction = String::from(
                "You must format your entire response as valid JSON that strictly conforms to this JSON schema:\n",
            );
            if let Some(name) = descriptor
                .get("name")
                .or_else(|| format.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                instruction.push_str("Schema name: ");
                instruction.push_str(name);
                instruction.push('\n');
            }
            if let Some(description) = descriptor
                .get("description")
                .or_else(|| format.get("description"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                instruction.push_str("Schema description: ");
                instruction.push_str(description);
                instruction.push('\n');
            }
            instruction.push_str("JSON schema:\n");
            instruction
                .push_str(&serde_json::to_string(schema).unwrap_or_else(|_| "{}".to_string()));
            instruction.push_str(
                "\nDo not include explanations, Markdown code blocks, or text outside the JSON object.",
            );
            Some(instruction)
        }
        _ => None,
    }
}

pub fn openai_chat_to_responses(input: &Value) -> Result<Value, TransformError> {
    let messages = input
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("openai chat messages must be an array"))?;
    let (instructions, response_input) = openai_chat_messages_to_response_input(messages);

    let mut output = Map::new();
    copy_value(input, &mut output, "model");
    if !instructions.is_empty() {
        output.insert(
            "instructions".to_string(),
            Value::String(instructions.join("\n\n")),
        );
    }
    output.insert("input".to_string(), Value::Array(response_input));

    if let Some(value) = input
        .get("max_completion_tokens")
        .or_else(|| input.get("max_tokens"))
    {
        output.insert("max_output_tokens".to_string(), value.clone());
    }
    for key in [
        "temperature",
        "top_p",
        "stream",
        "store",
        "metadata",
        "parallel_tool_calls",
        "include",
        "service_tier",
        "prompt_cache_key",
        "truncation",
        "stop",
        "previous_response_id",
        "user",
        "safety_identifier",
    ] {
        copy_value(input, &mut output, key);
    }
    if let Some(reasoning) = input.get("reasoning") {
        output.insert("reasoning".to_string(), reasoning.clone());
    } else if let Some(effort) = input.get("reasoning_effort") {
        output.insert("reasoning".to_string(), json!({"effort": effort.clone()}));
    }
    if let Some(tools) = openai_chat_tools_to_responses(input.get("tools")) {
        output.insert("tools".to_string(), tools);
    }
    if let Some(tool_choice) = input.get("tool_choice") {
        output.insert(
            "tool_choice".to_string(),
            openai_chat_tool_choice_to_responses(tool_choice),
        );
    }
    if let Some(response_format) = input.get("response_format") {
        output.insert(
            "text".to_string(),
            json!({"format": response_format.clone()}),
        );
    } else {
        copy_value(input, &mut output, "text");
    }

    Ok(Value::Object(output))
}

pub fn openai_chat_to_codex_oauth_responses(input: &Value) -> Result<Value, TransformError> {
    let mut bounded = input.clone();
    normalize_codex_oauth_chat_call_ids(&mut bounded);
    openai_chat_to_responses(&bounded)
}

fn normalize_codex_oauth_chat_call_ids(input: &mut Value) {
    let Some(messages) = input.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };
    let mut used = HashSet::new();
    for message in messages.iter() {
        match message.get("role").and_then(Value::as_str) {
            Some("assistant") => {
                for call in message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    reserve_short_codex_call_id(call.get("id"), &mut used);
                }
                reserve_short_codex_call_id(
                    message.get("function_call").and_then(|call| call.get("id")),
                    &mut used,
                );
            }
            Some("tool" | "function") => {
                reserve_short_codex_call_id(message.get("tool_call_id"), &mut used);
            }
            _ => {}
        }
    }

    let mut mapped = BTreeMap::new();
    for message in messages {
        match message.get("role").and_then(Value::as_str) {
            Some("assistant") => {
                if let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
                    for call in calls {
                        if let Some(id) = call.get_mut("id") {
                            shorten_codex_chat_call_id(id, &mut mapped, &mut used);
                        }
                    }
                }
                if let Some(id) = message
                    .get_mut("function_call")
                    .and_then(|call| call.get_mut("id"))
                {
                    shorten_codex_chat_call_id(id, &mut mapped, &mut used);
                }
            }
            Some("tool" | "function") => {
                if let Some(id) = message.get_mut("tool_call_id") {
                    shorten_codex_chat_call_id(id, &mut mapped, &mut used);
                }
            }
            _ => {}
        }
    }
}

fn reserve_short_codex_call_id(value: Option<&Value>, used: &mut HashSet<String>) {
    if let Some(id) = value.and_then(Value::as_str).filter(|id| id.len() <= 64) {
        used.insert(id.to_string());
    }
}

fn shorten_codex_chat_call_id(
    value: &mut Value,
    mapped: &mut BTreeMap<String, String>,
    used: &mut HashSet<String>,
) {
    let Some(raw) = value.as_str().filter(|id| id.len() > 64) else {
        return;
    };
    let raw = raw.to_string();
    let shortened = mapped.entry(raw.clone()).or_insert_with(|| {
        let mut attempt = 0_u64;
        loop {
            let candidate = if attempt == 0 {
                bounded_codex_call_id(&raw)
            } else {
                bounded_codex_call_id(&format!("{raw}_{attempt}"))
            };
            if used.insert(candidate.clone()) {
                break candidate;
            }
            attempt = attempt.saturating_add(1);
        }
    });
    *value = Value::String(shortened.clone());
}

fn bounded_codex_call_id(raw: &str) -> String {
    const MAX_LEN: usize = 64;
    const HASH_BYTES: usize = 8;
    let suffix = hex::encode(&Sha256::digest(raw.as_bytes())[..HASH_BYTES]);
    let mut prefix_len = (MAX_LEN - 1 - suffix.len()).min(raw.len());
    while !raw.is_char_boundary(prefix_len) {
        prefix_len -= 1;
    }
    format!("{}_{}", &raw[..prefix_len], suffix)
}

pub fn openai_responses_to_chat(input: &Value) -> Result<Value, TransformError> {
    openai_responses_to_chat_with_reasoning_effort(input, ReasoningEffortMode::Passthrough)
}

pub(crate) fn openai_responses_to_chat_with_reasoning_effort(
    input: &Value,
    effort_mode: ReasoningEffortMode,
) -> Result<Value, TransformError> {
    let tool_context = responses_tool_context(input);
    openai_responses_to_chat_with_context(input, effort_mode, &tool_context)
}

pub(super) fn openai_responses_to_chat_with_context(
    input: &Value,
    effort_mode: ReasoningEffortMode,
    tool_context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    validate_response_tool_type_collisions(input)?;
    super::responses_phase::observe_items(input, "input", "chat", "request");
    tool_context.validate_bridge_request(input)?;
    let mut messages = Vec::new();
    let mut pending_media = Vec::new();
    let mut pending_reasoning = Vec::new();
    let mut latest_real_reasoning = None;
    let mut last_assistant_index = None;
    if let Some(instructions) = input.get("instructions") {
        if let Some(text) = response_instruction_text(instructions) {
            messages.push(json!({"role": "system", "content": text}));
        }
    }
    match input.get("input") {
        Some(Value::String(text)) => {
            messages.push(json!({"role": "user", "content": text}));
        }
        Some(Value::Array(items)) => {
            for item in items {
                append_response_input_item_to_chat_messages(
                    item,
                    tool_context,
                    &mut messages,
                    &mut pending_media,
                    &mut pending_reasoning,
                    &mut latest_real_reasoning,
                    &mut last_assistant_index,
                );
            }
        }
        Some(value @ Value::Object(_)) => append_response_input_item_to_chat_messages(
            value,
            tool_context,
            &mut messages,
            &mut pending_media,
            &mut pending_reasoning,
            &mut latest_real_reasoning,
            &mut last_assistant_index,
        ),
        _ => return Err(TransformError::new("openai responses input is required")),
    }
    flush_chat_media(&mut messages, &mut pending_media);
    attach_pending_reasoning_to_previous_assistant(
        &mut messages,
        last_assistant_index,
        &mut pending_reasoning,
    );

    let mut output = Map::new();
    copy_value(input, &mut output, "model");
    output.insert("messages".to_string(), Value::Array(messages));
    if let Some(max_tokens) = input.get("max_output_tokens") {
        output.insert("max_completion_tokens".to_string(), max_tokens.clone());
    }
    for key in [
        "temperature",
        "top_p",
        "stream",
        "frequency_penalty",
        "logit_bias",
        "logprobs",
        "metadata",
        "n",
        "parallel_tool_calls",
        "presence_penalty",
        "seed",
        "service_tier",
        "stop",
        "stream_options",
        "top_logprobs",
        "user",
    ] {
        copy_value(input, &mut output, key);
    }
    if let Some(effort) = input.pointer("/reasoning/effort") {
        if let Some(effort) = map_chat_reasoning_effort(effort, effort_mode) {
            output.insert("reasoning_effort".to_string(), effort);
        }
    }
    if let Some(tools) = openai_response_tools_to_chat(input, tool_context)? {
        output.insert("tools".to_string(), tools);
    }
    if let Some(tool_choice) = input.get("tool_choice") {
        output.insert(
            "tool_choice".to_string(),
            openai_response_tool_choice_to_chat(tool_choice, tool_context)?,
        );
    }
    if let Some(format) = input.pointer("/text/format") {
        output.insert("response_format".to_string(), format.clone());
    }

    Ok(Value::Object(output))
}

fn map_chat_reasoning_effort(effort: &Value, effort_mode: ReasoningEffortMode) -> Option<Value> {
    let ReasoningEffortMode::Ollama = effort_mode else {
        return Some(effort.clone());
    };

    let effort = effort.as_str()?.trim().to_ascii_lowercase();
    let mapped = match effort.as_str() {
        "max" | "xhigh" => "max",
        "high" => "high",
        "medium" => "medium",
        "low" | "minimal" => "low",
        "none" | "off" | "disabled" => "none",
        _ => return None,
    };
    Some(Value::String(mapped.to_string()))
}

pub fn gemini_native_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    let contents = input
        .get("contents")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("gemini contents must be an array"))?;
    let messages = gemini_contents_to_anthropic(contents)?;
    let mut output = Map::new();
    copy_string(input, &mut output, "model");

    if let Some(system) = gemini_system_text(input.get("systemInstruction")) {
        output.insert("system".to_string(), Value::String(system));
    }

    output.insert("messages".to_string(), Value::Array(messages));
    let function_calling_config = gemini_function_calling_config(input);
    let allowed_function_names = gemini_allowed_function_names(function_calling_config);
    let tool_filter = (!matches!(
        gemini_function_calling_mode(function_calling_config).as_deref(),
        Some("NONE")
    ))
    .then_some(allowed_function_names.as_ref())
    .flatten();
    let tools = gemini_tools_to_anthropic(input.get("tools"), tool_filter);
    let available_function_names = tools
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tool| tool.get("name"))
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<BTreeSet<_>>();
    if gemini_requires_tool_call(function_calling_config) && available_function_names.is_empty() {
        return Err(TransformError::new(
            "gemini required tool mode has no available function declarations",
        ));
    }
    if let Some(tools) =
        tools.filter(|tools| tools.as_array().is_some_and(|tools| !tools.is_empty()))
    {
        output.insert("tools".to_string(), tools);
    }
    apply_gemini_request_controls_to_anthropic(input, &mut output);
    if output.get("tools").is_some() {
        let effective_allowed_function_names = allowed_function_names
            .as_ref()
            .map(|allowed_function_names| {
                allowed_function_names
                    .intersection(&available_function_names)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if let Some(tool_choice) = gemini_tool_choice_to_anthropic(
            function_calling_config,
            &effective_allowed_function_names,
        ) {
            output.insert("tool_choice".to_string(), tool_choice);
        }
    }

    let mut metadata = Map::new();
    if let Some(value) = input
        .get("generationConfig")
        .or_else(|| input.get("generation_config"))
    {
        metadata.insert("geminiGenerationConfig".to_string(), value.clone());
    }
    if let Some(value) = input
        .get("safetySettings")
        .or_else(|| input.get("safety_settings"))
    {
        metadata.insert("geminiSafetySettings".to_string(), value.clone());
    }
    if !metadata.is_empty() {
        output.insert("metadata".to_string(), Value::Object(metadata));
    }

    Ok(Value::Object(output))
}

pub fn openai_chat_response_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    if let Some(code) = chat_choice_failure(input) {
        return Ok(json!({"type":"error","error":chat_provider_error(code)}));
    }
    let choices = input
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("openai chat choices must be an array"))?;
    let mut content = Vec::new();
    let mut stop_reason = None;
    let mut has_refusal = false;

    for choice in choices {
        if stop_reason.is_none() {
            stop_reason = choice
                .get("finish_reason")
                .and_then(Value::as_str)
                .map(openai_finish_reason_to_anthropic);
        }
        let message = choice.get("message").or_else(|| choice.get("delta"));
        let Some(message) = message else {
            continue;
        };
        has_refusal |= openai_chat_message_has_refusal(message);
        if let Some(reasoning) = openai_chat_message_reasoning_text(message) {
            content.push(json!({"type": "thinking", "thinking": reasoning}));
        }
        content.extend(openai_chat_response_content_to_anthropic(
            message.get("content"),
        ));
        if let Some(refusal) = message
            .get("refusal")
            .and_then(Value::as_str)
            .filter(|refusal| !refusal.is_empty())
        {
            content.push(json!({"type": "text", "text": refusal}));
        }
        // Messages has no representation for an incomplete tool input.
        if matches!(
            choice.get("finish_reason").and_then(Value::as_str),
            Some("length" | "content_filter")
        ) {
            continue;
        }
        let mut has_modern_tool_calls = false;
        if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
            has_modern_tool_calls = !tool_calls.is_empty();
            content.extend(tool_calls.iter().map(openai_tool_call_to_anthropic));
        }
        if !has_modern_tool_calls {
            if let Some(item) = message
                .get("function_call")
                .and_then(openai_chat_legacy_function_call_to_response_item)
            {
                content.push(openai_function_call_to_anthropic(&item));
            }
        }
    }

    Ok(json!({
        "id": input.get("id").and_then(Value::as_str).unwrap_or("chatcmpl"),
        "type": "message",
        "role": "assistant",
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "content": content,
        "stop_reason": if has_refusal {"refusal"} else {stop_reason.unwrap_or("end_turn")},
        "stop_sequence": Value::Null,
        "usage": anthropic_usage_from_openai_usage(input.get("usage"))
    }))
}

pub fn openai_responses_response_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    super::responses_phase::observe_items(input, "output", "messages", "response");
    let mut content = Vec::new();
    let mut web_search_requests = 0_u64;
    let mut x_search_requests = 0_u64;
    let mut saw_client_tool = false;
    if let Some(output) = input.get("output").and_then(Value::as_array) {
        for item in output {
            match item.get("type").and_then(Value::as_str) {
                Some("message") => {
                    if let Some(items) = item.get("content").and_then(Value::as_array) {
                        content
                            .extend(items.iter().filter_map(openai_response_output_to_anthropic));
                    }
                }
                Some("web_search_call") => {
                    content.extend(openai_hosted_search_to_anthropic(item, "web_search"));
                    web_search_requests = web_search_requests.saturating_add(1);
                }
                Some("custom_tool_call") if openai_hosted_x_search(item) => {
                    content.extend(openai_hosted_search_to_anthropic(item, "x_search"));
                    x_search_requests = x_search_requests.saturating_add(1);
                }
                Some("function_call") | Some("custom_tool_call") | Some("tool_search_call") => {
                    saw_client_tool = true;
                    content.push(openai_function_call_to_anthropic(item));
                }
                Some("reasoning") => {
                    if let Some(block) = anthropic_block_from_responses_reasoning_item(item)
                        .or_else(|| anthropic_block_from_openai_reasoning_item(item))
                    {
                        content.push(block);
                    }
                }
                _ => {}
            }
        }
    }
    if content.is_empty() {
        if let Some(text) = input.get("output_text").and_then(Value::as_str) {
            content.push(json!({"type": "text", "text": text}));
        }
    }
    let mut usage = anthropic_usage_from_openai_usage(input.get("usage"));
    let hosted_search_requests = web_search_requests.saturating_add(x_search_requests);
    if hosted_search_requests > 0 {
        usage["server_tool_use"] = json!({
            "web_search_requests": hosted_search_requests,
            "x_search_requests": x_search_requests
        });
    }
    Ok(json!({
        "id": input.get("id").and_then(Value::as_str).unwrap_or("resp"),
        "type": "message",
        "role": "assistant",
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "content": content,
        "stop_reason": openai_response_to_anthropic_stop_with_tools(input, saw_client_tool),
        "stop_sequence": Value::Null,
        "usage": usage
    }))
}

pub fn openai_responses_response_to_chat(input: &Value) -> Result<Value, TransformError> {
    super::responses_phase::observe_items(input, "output", "chat", "response");
    let mut text = Vec::new();
    let mut tool_calls = Vec::new();
    let mut reasoning = Vec::new();
    if let Some(output) = input.get("output").and_then(Value::as_array) {
        for item in output {
            match item.get("type").and_then(Value::as_str) {
                Some("message") => {
                    if let Some(content) = item.get("content").and_then(Value::as_array) {
                        for part in content {
                            match part.get("type").and_then(Value::as_str) {
                                Some("output_text") | Some("text") => {
                                    if let Some(value) = part.get("text").and_then(Value::as_str) {
                                        text.push(value.to_string());
                                    }
                                }
                                Some("refusal") => {
                                    if let Some(value) = part
                                        .get("refusal")
                                        .or_else(|| part.get("text"))
                                        .and_then(Value::as_str)
                                    {
                                        text.push(value.to_string());
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Some("function_call") | Some("custom_tool_call") | Some("tool_search_call") => {
                    if let Some(tool_call) = openai_response_function_call_to_chat(
                        item,
                        &ResponsesToolContext::default(),
                    ) {
                        tool_calls.push(tool_call);
                    }
                }
                Some("reasoning") => {
                    let summary = reasoning_summary_text(item);
                    if !summary.is_empty() {
                        reasoning.push(summary);
                    }
                }
                _ => {}
            }
        }
    }
    if text.is_empty() {
        if let Some(output_text) = input.get("output_text").and_then(Value::as_str) {
            text.push(output_text.to_string());
        }
    }
    if text.is_empty() && tool_calls.is_empty() && reasoning.is_empty() {
        return Err(TransformError::new("openai responses output is empty"));
    }

    let has_tool_calls = !tool_calls.is_empty();
    let mut message = Map::new();
    message.insert("role".to_string(), Value::String("assistant".to_string()));
    message.insert("content".to_string(), Value::String(text.join("")));
    if has_tool_calls {
        message.insert("tool_calls".to_string(), Value::Array(tool_calls));
    }
    if !reasoning.is_empty() {
        message.insert(
            "reasoning_content".to_string(),
            Value::String(reasoning.join("\n\n")),
        );
    }

    Ok(json!({
        "id": chat_id_from_response_id(input.get("id").and_then(Value::as_str)),
        "object": "chat.completion",
        "created": super::openai_chat_compat::preferred_created(input),
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "choices": [{
            "index": 0,
            "message": Value::Object(message),
            "finish_reason": openai_response_finish_reason_to_chat(input, has_tool_calls)
        }],
        "usage": openai_chat_usage_from_responses_usage(input.get("usage"))
    }))
}

pub fn openai_chat_response_to_responses(input: &Value) -> Result<Value, TransformError> {
    openai_chat_response_to_responses_with_tool_context(input, &ResponsesToolContext::default())
}

pub(crate) fn openai_chat_response_to_responses_with_custom_tools(
    input: &Value,
    custom_tool_names: &BTreeSet<String>,
) -> Result<Value, TransformError> {
    let tool_context = ResponsesToolContext::from_custom_tool_names(custom_tool_names);
    openai_chat_response_to_responses_with_tool_context(input, &tool_context)
}

pub(crate) fn openai_chat_response_to_responses_with_tool_context(
    input: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    chat_response_to_responses(input, tool_context, false)
}

/// Qoder treats a filtered generation as a legal incomplete Responses result.
pub(super) fn chat_response_to_responses(
    input: &Value,
    tool_context: &ResponsesToolContext,
    filter_is_incomplete: bool,
) -> Result<Value, TransformError> {
    let choices = input
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("openai chat choices must be an array"))?;
    let mut output = Vec::new();
    let mut output_text = Vec::new();
    let mut status = "completed";

    let mut incomplete_reason = "max_output_tokens";
    for choice in choices {
        let reason = choice.get("finish_reason").and_then(Value::as_str);
        let choice_status = if filter_is_incomplete && reason == Some("content_filter") {
            incomplete_reason = "content_filter";
            "incomplete"
        } else {
            openai_chat_finish_reason_to_response_status(reason)
        };
        if choice_status == "failed" || status == "completed" {
            status = choice_status;
        }
        let tool_status = if choice_status == "completed" {
            "completed"
        } else {
            "incomplete"
        };
        let message = choice.get("message").or_else(|| choice.get("delta"));
        let Some(message) = message else {
            continue;
        };

        if let Some(reasoning) = openai_chat_message_reasoning_text(message) {
            output.push(json!({
                "type": "reasoning",
                "summary": [{"type": "summary_text", "text": reasoning}]
            }));
        }

        let mut content =
            openai_chat_content_to_responses_content("assistant", message.get("content"));
        if let Some(refusal) = message
            .get("refusal")
            .and_then(Value::as_str)
            .filter(|refusal| !refusal.is_empty())
        {
            content.push(json!({"type": "refusal", "refusal": refusal}));
        }
        if !content.is_empty() {
            for part in &content {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    output_text.push(text.to_string());
                }
            }
            output.push(json!({
                "type": "message",
                "role": "assistant",
                "content": content
            }));
        }
        if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
            for (index, tool_call) in tool_calls.iter().enumerate() {
                if let Some(item) = openai_chat_tool_call_to_response_item_with_tool_context(
                    tool_call,
                    index,
                    tool_context,
                    tool_status,
                ) {
                    output.push(item);
                }
            }
        }
        if let Some(function_call) = message.get("function_call") {
            if let Some(item) = openai_chat_legacy_function_call_to_response_item_with_context(
                function_call,
                tool_context,
                tool_status,
            ) {
                output.push(item);
            }
        }
    }

    if output.is_empty()
        && chat_choice_failure(input).is_none()
        && !(filter_is_incomplete && status == "incomplete")
    {
        return Err(TransformError::new("openai chat response content is empty"));
    }

    let mut response = json!({
        "id": response_id_from_chat_id(input.get("id").and_then(Value::as_str)),
        "object": "response",
        "status": status,
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "output": output,
        "output_text": output_text.join(""),
        "usage": openai_responses_usage_from_chat_usage(input.get("usage"))
    });
    if status == "incomplete" {
        response["incomplete_details"] = json!({"reason": incomplete_reason});
    } else if let Some(code) = chat_choice_failure(input) {
        response["error"] = chat_provider_error(code);
    } else if status == "failed" {
        response["error"] = json!({"type":"content_filter_error","code":"content_filter","message":"upstream response was blocked by content filtering"});
    }
    Ok(response)
}

pub fn gemini_response_to_anthropic(input: &Value) -> Result<Value, TransformError> {
    let response_id = super::gemini_response_identity::message_id(input);
    if input
        .get("candidates")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
        && gemini_prompt_block_reason(input).is_some()
    {
        return Ok(json!({
            "id": response_id,
            "type": "message",
            "role": "assistant",
            "model": input.get("modelVersion").and_then(Value::as_str).unwrap_or_default(),
            "content": [],
            "stop_reason": "refusal",
            "stop_sequence": Value::Null,
            "usage": anthropic_usage_from_gemini_usage(
                input.get("usageMetadata").or_else(|| input.get("usage_metadata"))
            )
        }));
    }
    let candidates = input
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("gemini candidates must be an array"))?;
    let first = candidates
        .first()
        .ok_or_else(|| TransformError::new("gemini candidates must not be empty"))?;
    let finish_reason = first
        .get("finishReason")
        .or_else(|| first.get("finish_reason"))
        .and_then(Value::as_str);
    let parts = match first.pointer("/content/parts") {
        Some(Value::Array(parts)) => parts.as_slice(),
        None if finish_reason.is_some() => &[],
        _ => {
            return Err(TransformError::new(
                "gemini candidate parts must be an array",
            ))
        }
    };
    // A completed response contains full calls, not unidentified deltas. Do
    // not turn an absent/blank name into an executable synthetic `tool`.
    for part in parts {
        if let Some(call) = part
            .get("functionCall")
            .or_else(|| part.get("function_call"))
        {
            // JSON null is an unset optional protobuf field when another
            // actual part payload is present. Keep that payload unchanged.
            let has_other_payload = part.get("text").is_some_and(Value::is_string)
                || part.get("thought").and_then(Value::as_bool) == Some(true)
                || ["inlineData", "inline_data", "fileData", "file_data"]
                    .iter()
                    .any(|name| part.get(name).is_some_and(Value::is_object));
            if call.is_null() && has_other_payload {
                continue;
            }
            if call
                .get("name")
                .and_then(Value::as_str)
                .is_none_or(|name| name.trim().is_empty())
            {
                return Err(TransformError::new(
                    "Gemini function call is missing its tool identity",
                ));
            }
        }
    }
    let grounding = GroundingAccumulator::from_candidate(first);
    let mappings = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| part.get("thought").and_then(Value::as_bool) != Some(true))
        .filter_map(|(part_index, part)| {
            part.get("text")
                .and_then(Value::as_str)
                .map(|text| TextMapping {
                    part_index,
                    block_index: part_index as u64,
                    start_scalar_in_block: 0,
                    text: text.to_string(),
                })
        })
        .collect::<Vec<_>>();
    let citations = grounding.citations_by_block(&mappings);
    let mut content = gemini_parts_to_anthropic(parts, true);
    if parts.iter().zip(&content).any(|(part, block)| {
        part.get("functionCall")
            .or_else(|| part.get("function_call"))
            .is_some_and(Value::is_null)
            && block.get("type").and_then(Value::as_str) == Some("tool_use")
    }) {
        return Err(TransformError::new(
            "Gemini null function call has no other response content",
        ));
    }
    for (block_index, block_citations) in citations {
        let Some(block) = usize::try_from(block_index)
            .ok()
            .and_then(|block_index| content.get_mut(block_index))
        else {
            continue;
        };
        block["citations"] = Value::Array(
            block_citations
                .iter()
                .map(|citation| citation.anthropic())
                .collect(),
        );
    }
    if grounding.has_web_grounding() {
        let tool_use_id = super::gemini_response_identity::search_tool_id();
        content.splice(
            0..0,
            [
                json!({
                    "type": "server_tool_use",
                    "id": tool_use_id,
                    "name": "web_search",
                    "input": {"query": grounding.primary_query()}
                }),
                json!({
                    "type": "web_search_tool_result",
                    "tool_use_id": tool_use_id,
                    "content": grounding.anthropic_search_results()
                }),
            ],
        );
    }
    let has_tool_calls = parts.iter().any(|part| {
        part.get("functionCall")
            .or_else(|| part.get("function_call"))
            .is_some_and(|call| !call.is_null())
    });
    let mapped_stop_reason = gemini_finish_reason_to_anthropic(finish_reason);
    let stop_reason = if matches!(mapped_stop_reason, "max_tokens" | "refusal") {
        mapped_stop_reason
    } else if has_tool_calls {
        "tool_use"
    } else {
        mapped_stop_reason
    };
    let mut usage = anthropic_usage_from_gemini_usage(
        input
            .get("usageMetadata")
            .or_else(|| input.get("usage_metadata")),
    );
    if grounding.has_web_grounding() {
        usage["server_tool_use"] = json!({"web_search_requests": 1});
    }
    Ok(json!({
        "id": response_id,
        "type": "message",
        "role": "assistant",
        "model": input.get("modelVersion").and_then(Value::as_str).unwrap_or_default(),
        "content": content,
        "stop_reason": stop_reason,
        "stop_sequence": Value::Null,
        "usage": usage
    }))
}

fn gemini_prompt_block_reason(input: &Value) -> Option<&str> {
    input
        .get("promptFeedback")
        .and_then(|feedback| feedback.get("blockReason"))
        .or_else(|| {
            input
                .get("prompt_feedback")
                .and_then(|feedback| feedback.get("block_reason"))
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
}

pub fn anthropic_response_to_openai_chat(input: &Value) -> Result<Value, TransformError> {
    let content_blocks = input
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic response content must be an array"))?;
    let mut text = Vec::new();
    let mut tool_calls = Vec::new();
    let mut reasoning = Vec::new();
    let mut annotations = Vec::new();
    let mut text_scalar_offset = 0usize;
    for block in content_blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("tool_use") => tool_calls.push(anthropic_tool_use_to_openai(block)),
            Some("thinking") => {
                if let Some(value) = block.get("thinking").and_then(Value::as_str) {
                    reasoning.push(value.to_string());
                }
            }
            Some("redacted_thinking") => {}
            _ => {
                if let Some(value) = block.get("text").and_then(Value::as_str) {
                    annotations.extend(anthropic_citations_to_chat_annotations(
                        block,
                        text_scalar_offset,
                    ));
                    text_scalar_offset = text_scalar_offset.saturating_add(value.chars().count());
                    text.push(value.to_string());
                }
            }
        }
    }
    let empty_output = text.is_empty() && tool_calls.is_empty() && reasoning.is_empty();
    let is_refusal = input.get("stop_reason").and_then(Value::as_str) == Some("refusal");
    if empty_output && !is_refusal {
        return Err(TransformError::new("anthropic response content is empty"));
    }

    let mut message = Map::new();
    message.insert("role".to_string(), Value::String("assistant".to_string()));
    if empty_output {
        message.insert("content".to_string(), Value::Null);
        message.insert(
            "refusal".to_string(),
            Value::String(DEFAULT_UPSTREAM_REFUSAL_MESSAGE.to_string()),
        );
    } else {
        message.insert("content".to_string(), Value::String(text.join("")));
    }
    if !tool_calls.is_empty() {
        message.insert("tool_calls".to_string(), Value::Array(tool_calls));
    }
    if !reasoning.is_empty() {
        message.insert(
            "reasoning_content".to_string(),
            Value::String(reasoning.join("\n\n")),
        );
    }
    if !annotations.is_empty() {
        message.insert("annotations".to_string(), Value::Array(annotations));
    }

    Ok(json!({
        "id": input.get("id").and_then(Value::as_str).unwrap_or("chatcmpl"),
        "object": "chat.completion",
        "created": super::openai_chat_compat::preferred_created(input),
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "choices": [{
            "index": 0,
            "message": Value::Object(message),
            "finish_reason": anthropic_stop_reason_to_openai(input.get("stop_reason").and_then(Value::as_str))
        }],
        "usage": openai_usage_from_anthropic_usage(input.get("usage"))
    }))
}

pub fn anthropic_response_to_openai_responses(input: &Value) -> Result<Value, TransformError> {
    anthropic_response_to_openai_responses_with_tool_context(
        input,
        &ResponsesToolContext::default(),
    )
}

pub(crate) fn anthropic_response_to_openai_responses_with_custom_tools(
    input: &Value,
    custom_tool_names: &BTreeSet<String>,
) -> Result<Value, TransformError> {
    let tool_context = ResponsesToolContext::from_custom_tool_names(custom_tool_names);
    anthropic_response_to_openai_responses_with_tool_context(input, &tool_context)
}

pub(crate) fn anthropic_response_to_openai_responses_with_tool_context(
    input: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    let content_blocks = input
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic response content must be an array"))?;
    let mut message_content = Vec::new();
    let mut output = Vec::new();
    let mut output_text = Vec::new();

    let response_id = input.get("id").and_then(Value::as_str).unwrap_or("resp");
    for block in content_blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("server_tool_use")
                if block.get("name").and_then(Value::as_str) == Some("web_search") =>
            {
                flush_response_output_message(&mut output, &mut message_content);
                let tool_use_id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("srvtoolu_search");
                let item_id = if tool_use_id.starts_with("ws_") {
                    tool_use_id.to_string()
                } else {
                    format!("ws_{}", tool_use_id.trim_start_matches("srvtoolu_"))
                };
                let query = block
                    .pointer("/input/query")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let sources = anthropic_web_search_sources(content_blocks, tool_use_id);
                output.push(json!({
                    "id": item_id,
                    "type": "web_search_call",
                    "status": "completed",
                    "action": {
                        "type": "search",
                        "query": query,
                        "sources": sources
                    }
                }));
            }
            Some("web_search_tool_result") => {
                flush_response_output_message(&mut output, &mut message_content);
            }
            Some("tool_use") => {
                flush_response_output_message(&mut output, &mut message_content);
                output.push(anthropic_tool_use_to_openai_response_with_tool_context(
                    block,
                    tool_context,
                ));
            }
            Some("thinking" | "redacted_thinking") => {
                flush_response_output_message(&mut output, &mut message_content);
                let item_id = format!("rs_{response_id}_{}", output.len());
                if let Some(item) = openai_reasoning_item_from_anthropic_block(block) {
                    output.push(item);
                } else if let Some(item) =
                    responses_reasoning_item_from_anthropic_block(&item_id, block)
                {
                    output.push(item);
                } else if let Some(item) = block
                    .get("thinking")
                    .and_then(Value::as_str)
                    .and_then(|text| unsigned_responses_reasoning_item(&item_id, text))
                {
                    output.push(item);
                }
            }
            Some("text") => {
                let text = block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !text.is_empty() {
                    output_text.push(text.to_string());
                }
                append_anthropic_text_to_response_content(&mut message_content, block);
            }
            Some("refusal") => {
                flush_response_output_message(&mut output, &mut message_content);
                message_content.push(json!({
                    "type": "refusal",
                    "refusal": block
                        .get("refusal")
                        .or_else(|| block.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or(DEFAULT_UPSTREAM_REFUSAL_MESSAGE)
                }));
                flush_response_output_message(&mut output, &mut message_content);
            }
            _ => {
                flush_response_output_message(&mut output, &mut message_content);
            }
        }
    }
    flush_response_output_message(&mut output, &mut message_content);
    if output.is_empty() {
        if input.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
            message_content.push(json!({
                "type": "refusal",
                "refusal": DEFAULT_UPSTREAM_REFUSAL_MESSAGE
            }));
            flush_response_output_message(&mut output, &mut message_content);
        } else {
            return Err(TransformError::new("anthropic response content is empty"));
        }
    }

    let incomplete_details =
        anthropic_responses_incomplete_details(input.get("stop_reason").and_then(Value::as_str));
    let mut response = json!({
        "id": response_id,
        "object": "response",
        "status": if incomplete_details.is_some() {"incomplete"} else {"completed"},
        "model": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "output": output,
        "output_text": output_text.join(""),
        "usage": openai_responses_usage_from_anthropic_usage(input.get("usage"))
    });
    if let Some(details) = incomplete_details {
        response["incomplete_details"] = details;
    }
    Ok(response)
}

fn append_anthropic_text_to_response_content(content: &mut Vec<Value>, block: &Value) {
    let text = block
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(last) = content
        .last_mut()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("output_text"))
    else {
        content.push(json!({
            "type": "output_text",
            "text": text,
            "annotations": anthropic_citations_to_responses_annotations(block, 0)
        }));
        return;
    };

    let base = last
        .get("text")
        .and_then(Value::as_str)
        .map(|existing| existing.chars().count())
        .unwrap_or_default();
    let next_annotations = anthropic_citations_to_responses_annotations(block, base);
    if let Some(existing) = last.get("text").and_then(Value::as_str) {
        let mut merged = String::with_capacity(existing.len().saturating_add(text.len()));
        merged.push_str(existing);
        merged.push_str(text);
        last["text"] = Value::String(merged);
    } else {
        last["text"] = Value::String(text.to_string());
    }
    if !next_annotations.is_empty() {
        if let Some(annotations) = last.get_mut("annotations").and_then(Value::as_array_mut) {
            annotations.extend(next_annotations);
        } else {
            last["annotations"] = Value::Array(next_annotations);
        }
    }
}

fn flush_response_output_message(output: &mut Vec<Value>, content: &mut Vec<Value>) {
    if !content.is_empty() {
        output.push(json!({
            "type": "message",
            "role": "assistant",
            "content": std::mem::take(content)
        }));
    }
}

fn anthropic_web_search_sources(content_blocks: &[Value], tool_use_id: &str) -> Vec<Value> {
    content_blocks
        .iter()
        .find(|block| {
            block.get("type").and_then(Value::as_str) == Some("web_search_tool_result")
                && block.get("tool_use_id").and_then(Value::as_str) == Some(tool_use_id)
        })
        .and_then(|block| block.get("content"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|result| {
            let url = result.get("url").and_then(Value::as_str)?.trim();
            if url.is_empty() {
                return None;
            }
            Some(json!({
                "type": "url",
                "url": url,
                "title": result.get("title").and_then(Value::as_str).unwrap_or_default()
            }))
        })
        .collect()
}

fn anthropic_citations_to_responses_annotations(block: &Value, base: usize) -> Vec<Value> {
    let text = block
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut search_from_byte = 0usize;
    let mut seen = BTreeSet::new();
    block
        .get("citations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|citation| {
            let url = citation.get("url").and_then(Value::as_str)?.trim();
            let cited_text = citation
                .get("cited_text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if url.is_empty() || cited_text.is_empty() {
                return None;
            }
            let range = scalar_range_for_cited_text(text, cited_text, search_from_byte)
                .or_else(|| scalar_range_for_cited_text(text, cited_text, 0))?;
            search_from_byte = range.2;
            let start_index = base.saturating_add(range.0);
            let end_index = base.saturating_add(range.1);
            let key = format!("{url}:{start_index}:{end_index}");
            if !seen.insert(key) {
                return None;
            }
            Some(json!({
                "type": "url_citation",
                "url": url,
                "title": citation.get("title").and_then(Value::as_str).unwrap_or_default(),
                "start_index": start_index,
                "end_index": end_index,
                "text": cited_text
            }))
        })
        .collect()
}

fn anthropic_citations_to_chat_annotations(block: &Value, base: usize) -> Vec<Value> {
    anthropic_citations_to_responses_annotations(block, base)
        .into_iter()
        .map(|annotation| {
            json!({
                "type": "url_citation",
                "url_citation": {
                    "url": annotation.get("url").cloned().unwrap_or(Value::Null),
                    "title": annotation.get("title").cloned().unwrap_or(Value::Null),
                    "start_index": annotation.get("start_index").cloned().unwrap_or(Value::Null),
                    "end_index": annotation.get("end_index").cloned().unwrap_or(Value::Null)
                }
            })
        })
        .collect()
}

pub fn anthropic_response_to_gemini(input: &Value) -> Result<Value, TransformError> {
    let content_blocks = input
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic response content must be an array"))?;
    let finish_reason =
        anthropic_stop_reason_to_gemini(input.get("stop_reason").and_then(Value::as_str));
    if content_blocks.is_empty() && finish_reason != "SAFETY" {
        return Err(TransformError::new("anthropic response content is empty"));
    }
    let mut candidate = json!({"finishReason": finish_reason});
    if !content_blocks.is_empty() {
        candidate["content"] = json!({
            "role": "model",
            "parts": content_blocks
                .iter()
                .map(anthropic_block_to_gemini_part)
                .collect::<Vec<_>>()
        });
    }
    Ok(json!({
        "candidates": [candidate],
        "usageMetadata": gemini_usage_from_anthropic_usage(input.get("usage")),
        "modelVersion": input.get("model").and_then(Value::as_str).unwrap_or_default(),
        "responseId": input.get("id").and_then(Value::as_str).unwrap_or("gemini")
    }))
}

pub fn openai_responses_stream_to_anthropic(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("response.created") => vec![StreamFrame::event(
            "message_start",
            json!({
                "type": "message_start",
                "message": {
                    "id": input.pointer("/response/id").and_then(Value::as_str).unwrap_or("resp"),
                    "type": "message",
                    "role": "assistant",
                    "model": input.pointer("/response/model").and_then(Value::as_str).unwrap_or_default(),
                    "content": [],
                    "stop_reason": Value::Null,
                    "stop_sequence": Value::Null,
                    "usage": {"input_tokens": 0, "output_tokens": 0}
                }
            }),
        )],
        Some("response.output_text.delta") => input
            .get("delta")
            .and_then(Value::as_str)
            .map(|text| {
                vec![StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {"type": "text_delta", "text": text}
                    }),
                )]
            })
            .unwrap_or_default(),
        Some("response.output_item.added") => {
            let Some(item) = input.get("item") else {
                return Vec::new();
            };
            if item.get("type").and_then(Value::as_str) != Some("function_call") {
                return Vec::new();
            }
            let index = input
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            vec![StreamFrame::event(
                "content_block_start",
                json!({
                    "type": "content_block_start",
                    "index": index,
                    "content_block": {
                        "type": "tool_use",
                        "id": item.get("call_id").or_else(|| item.get("id")).and_then(Value::as_str).unwrap_or("tool"),
                        "name": item.get("name").and_then(Value::as_str).unwrap_or("tool"),
                        "input": {}
                    }
                }),
            )]
        }
        Some("response.function_call_arguments.delta") => {
            let index = input
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            input
                .get("delta")
                .and_then(Value::as_str)
                .map(|partial_json| {
                    vec![StreamFrame::event(
                        "content_block_delta",
                        json!({
                            "type": "content_block_delta",
                            "index": index,
                            "delta": {"type": "input_json_delta", "partial_json": partial_json}
                        }),
                    )]
                })
                .unwrap_or_default()
        }
        Some("response.output_item.done") => {
            let index = input
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            vec![StreamFrame::event(
                "content_block_stop",
                json!({"type": "content_block_stop", "index": index}),
            )]
        }
        Some("response.completed" | "response.incomplete") => {
            let mut frames = Vec::new();
            let response = input.get("response").unwrap_or(input);
            let mut message_delta = json!({
                "type": "message_delta",
                "delta": {
                    "stop_reason": openai_response_to_anthropic_stream_stop(response),
                    "stop_sequence": Value::Null
                }
            });
            if let Some(usage) = response.get("usage") {
                message_delta["usage"] = anthropic_usage_from_openai_usage(Some(usage));
            }
            frames.push(StreamFrame::event("message_delta", message_delta));
            frames.push(StreamFrame::event(
                "message_stop",
                json!({"type": "message_stop"}),
            ));
            frames
        }
        _ => Vec::new(),
    }
}

pub fn openai_responses_stream_to_chat(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("response.created") => vec![openai_chat_stream_chunk(
            input.pointer("/response/id").and_then(Value::as_str),
            input.pointer("/response/model").and_then(Value::as_str),
            json!({"role": "assistant"}),
            Value::Null,
            None,
        )],
        Some("response.in_progress") => Vec::new(),
        Some("response.output_item.added") => {
            let Some(item) = input.get("item") else {
                return Vec::new();
            };
            if item.get("type").and_then(Value::as_str) != Some("function_call") {
                return Vec::new();
            }
            let index = input
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            vec![openai_chat_stream_chunk(
                None,
                None,
                json!({
                    "tool_calls": [{
                        "index": index,
                        "id": item.get("call_id").or_else(|| item.get("id")).cloned().unwrap_or_else(|| json!("call_0")),
                        "type": "function",
                        "function": {
                            "name": item.get("name").and_then(Value::as_str).unwrap_or_default(),
                            "arguments": item.get("arguments").and_then(Value::as_str).unwrap_or_default()
                        }
                    }]
                }),
                Value::Null,
                None,
            )]
        }
        Some("response.output_text.delta") => input
            .get("delta")
            .and_then(Value::as_str)
            .map(|text| {
                vec![openai_chat_stream_chunk(
                    None,
                    None,
                    json!({"content": text}),
                    Value::Null,
                    None,
                )]
            })
            .unwrap_or_default(),
        Some("response.function_call_arguments.delta") => {
            let index = input
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            input
                .get("delta")
                .and_then(Value::as_str)
                .map(|arguments| {
                    vec![openai_chat_stream_chunk(
                        None,
                        None,
                        json!({
                            "tool_calls": [{
                                "index": index,
                                "function": {"arguments": arguments}
                            }]
                        }),
                        Value::Null,
                        None,
                    )]
                })
                .unwrap_or_default()
        }
        Some("response.completed" | "response.incomplete") => {
            let response = input.get("response").unwrap_or(input);
            let finish_reason = openai_response_finish_reason_to_chat(
                response,
                response_output_has_tool_calls(response),
            );
            let usage = response
                .get("usage")
                .map(|usage| openai_chat_usage_from_responses_usage(Some(usage)));
            vec![
                openai_chat_stream_chunk(
                    response.get("id").and_then(Value::as_str),
                    response.get("model").and_then(Value::as_str),
                    json!({}),
                    finish_reason,
                    usage,
                ),
                StreamFrame::done(),
            ]
        }
        Some("response.failed") => {
            let error = input
                .pointer("/response/error")
                .or_else(|| input.get("error"));
            vec![StreamFrame::json(json!({
                "error": error.cloned().unwrap_or_else(|| json!({
                    "message": "upstream response failed",
                    "type": "upstream_error"
                }))
            }))]
        }
        Some("error") => vec![StreamFrame::json(input.clone())],
        _ => Vec::new(),
    }
}

pub fn openai_chat_stream_to_responses(input: &Value) -> Vec<StreamFrame> {
    openai_chat_stream_to_responses_with_tool_context(input, &ResponsesToolContext::default())
}

pub(crate) fn openai_chat_stream_to_responses_with_custom_tools(
    input: &Value,
    custom_tool_names: &BTreeSet<String>,
) -> Vec<StreamFrame> {
    let tool_context = ResponsesToolContext::from_custom_tool_names(custom_tool_names);
    openai_chat_stream_to_responses_with_tool_context(input, &tool_context)
}

pub(crate) fn openai_chat_stream_to_responses_with_tool_context(
    input: &Value,
    tool_context: &ResponsesToolContext,
) -> Vec<StreamFrame> {
    if let Some(error) = input.get("error") {
        return vec![StreamFrame::json(json!({
            "type": "error",
            "error": error
        }))];
    }
    let Some(choice) = input
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
    else {
        if let Some(usage) = input.get("usage") {
            return vec![StreamFrame::json(json!({
                "type": "response.completed",
                "response": {"usage": openai_responses_usage_from_chat_usage(Some(usage))}
            }))];
        }
        return Vec::new();
    };

    let mut frames = Vec::new();
    if let Some(text) = choice.pointer("/delta/content").and_then(Value::as_str) {
        frames.push(StreamFrame::json(json!({
            "type": "response.output_text.delta",
            "delta": text
        })));
    }
    if let Some(tool_calls) = choice
        .pointer("/delta/tool_calls")
        .and_then(Value::as_array)
    {
        for tool_call in tool_calls {
            let index = tool_call.get("index").cloned().unwrap_or_else(|| json!(0));
            let name = tool_call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let call_id = tool_call
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("call_0");
            if tool_call.get("id").is_some() || !name.is_empty() {
                let is_custom = tool_context.is_custom_tool_chat_name(name);
                let item_id = tool_context.response_item_id(call_id, name);
                let mut item =
                    tool_context.response_item(&item_id, "in_progress", call_id, name, "");
                if is_custom {
                    item["tokenswitch_custom_bridge"] = Value::Bool(true);
                }
                frames.push(StreamFrame::json(json!({
                    "type": "response.output_item.added",
                    "output_index": index,
                    "item": item
                })));
            }
            if let Some(arguments) = tool_call
                .pointer("/function/arguments")
                .and_then(Value::as_str)
            {
                frames.push(StreamFrame::json(json!({
                    "type": "response.function_call_arguments.delta",
                    "output_index": index,
                    "delta": arguments
                })));
            }
        }
    }
    if choice.get("finish_reason").is_some() || input.get("usage").is_some() {
        frames.push(StreamFrame::json(json!({
            "type": "response.completed",
            "response": {
                "id": response_id_from_chat_id(input.get("id").and_then(Value::as_str)),
                "status": openai_chat_finish_reason_to_response_status(choice.get("finish_reason").and_then(Value::as_str)),
                "model": input.get("model").cloned().unwrap_or_else(|| json!("")),
                "usage": openai_responses_usage_from_chat_usage(input.get("usage"))
            }
        })));
        frames.push(StreamFrame::done());
    }
    frames
}

pub fn openai_chat_stream_to_anthropic(input: &Value) -> Vec<StreamFrame> {
    let Some(choice) = input
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
    else {
        return Vec::new();
    };
    if let Some(text) = choice.pointer("/delta/content").and_then(Value::as_str) {
        return vec![StreamFrame::event(
            "content_block_delta",
            json!({
                "type": "content_block_delta",
                "index": 0,
                "delta": {"type": "text_delta", "text": text}
            }),
        )];
    }
    if let Some(tool_calls) = choice
        .pointer("/delta/tool_calls")
        .and_then(Value::as_array)
    {
        let mut frames = Vec::new();
        for tool_call in tool_calls {
            if tool_call.get("id").is_some() || tool_call.pointer("/function/name").is_some() {
                frames.push(openai_chat_tool_delta_to_anthropic_start(tool_call));
            }
            if let Some(arguments) = tool_call
                .pointer("/function/arguments")
                .and_then(Value::as_str)
                .filter(|arguments| !arguments.is_empty())
            {
                let index = tool_call.get("index").and_then(Value::as_u64).unwrap_or(0);
                frames.push(StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": index,
                        "delta": {"type": "input_json_delta", "partial_json": arguments}
                    }),
                ));
            }
        }
        if !frames.is_empty() {
            return frames;
        }
    }
    if choice.get("finish_reason").is_some() {
        return vec![StreamFrame::event(
            "message_stop",
            json!({"type": "message_stop"}),
        )];
    }
    Vec::new()
}

pub fn gemini_stream_to_anthropic(input: &Value) -> Vec<StreamFrame> {
    let mut frames = Vec::new();
    if let Some(parts) = input
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
    {
        for (index, part) in parts.iter().enumerate() {
            let index = index as u64;
            let thought = part.get("thought").and_then(Value::as_bool) == Some(true);
            if let Some(text) = part
                .get("text")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
            {
                frames.push(StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": index,
                        "delta": if thought {
                            json!({"type": "thinking_delta", "thinking": text})
                        } else {
                            json!({"type": "text_delta", "text": text})
                        }
                    }),
                ));
            }
            if thought {
                if let Some(signature) = gemini_thought_signature(part) {
                    frames.push(StreamFrame::event(
                        "content_block_delta",
                        json!({
                            "type": "content_block_delta",
                            "index": index,
                            "delta": {"type": "signature_delta", "signature": signature}
                        }),
                    ));
                }
            }
            if let Some(function_call) = part
                .get("functionCall")
                .or_else(|| part.get("function_call"))
            {
                frames.extend(gemini_function_call_to_anthropic_frames(
                    part,
                    function_call,
                    index,
                ));
            }
        }
    }
    if let Some(usage) = input.get("usageMetadata") {
        frames.push(StreamFrame::event(
            "message_delta",
            json!({
                "type": "message_delta",
                "delta": {"stop_reason": "end_turn", "stop_sequence": Value::Null},
                "usage": anthropic_usage_from_gemini_usage(Some(usage))
            }),
        ));
    }
    frames
}

pub fn anthropic_stream_to_openai_responses(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("content_block_start") => {
            let Some(block) = input.get("content_block") else {
                return Vec::new();
            };
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                return Vec::new();
            }
            vec![StreamFrame::json(json!({
                "type": "response.output_item.added",
                "output_index": input.get("index").cloned().unwrap_or_else(|| json!(0)),
                "item": {
                    "type": "function_call",
                    "call_id": block.get("id").and_then(Value::as_str).unwrap_or("tool"),
                    "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                    "arguments": ""
                }
            }))]
        }
        Some("content_block_delta") => input
            .pointer("/delta/text")
            .and_then(Value::as_str)
            .map(|text| {
                vec![StreamFrame::json(json!({
                    "type": "response.output_text.delta",
                    "delta": text
                }))]
            })
            .or_else(|| {
                input
                    .pointer("/delta/partial_json")
                    .and_then(Value::as_str)
                    .map(|partial_json| {
                        vec![StreamFrame::json(json!({
                            "type": "response.function_call_arguments.delta",
                            "output_index": input.get("index").cloned().unwrap_or_else(|| json!(0)),
                            "delta": partial_json
                        }))]
                    })
            })
            .unwrap_or_default(),
        Some("content_block_stop") => vec![StreamFrame::json(json!({
            "type": "response.output_item.done",
            "output_index": input.get("index").cloned().unwrap_or_else(|| json!(0))
        }))],
        Some("message_delta") => {
            let usage = input
                .get("usage")
                .map(|usage| openai_responses_usage_from_anthropic_usage(Some(usage)));
            vec![StreamFrame::json(json!({
                "type": "response.completed",
                "response": {"usage": usage.unwrap_or_else(|| json!({}))}
            }))]
        }
        Some("message_stop") => vec![StreamFrame::done()],
        _ => Vec::new(),
    }
}

pub fn anthropic_stream_to_openai_chat(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("content_block_start") => {
            let Some(block) = input.get("content_block") else {
                return Vec::new();
            };
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                return Vec::new();
            }
            vec![StreamFrame::json(json!({
                "choices": [{
                    "index": 0,
                    "delta": {
                        "tool_calls": [{
                            "index": input.get("index").cloned().unwrap_or_else(|| json!(0)),
                            "id": block.get("id").and_then(Value::as_str).unwrap_or("tool"),
                            "type": "function",
                            "function": {
                                "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                                "arguments": ""
                            }
                        }]
                    },
                    "finish_reason": Value::Null
                }]
            }))]
        }
        Some("content_block_delta") => input
            .pointer("/delta/text")
            .and_then(Value::as_str)
            .map(|text| {
                vec![StreamFrame::json(json!({
                    "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": Value::Null}]
                }))]
            })
            .or_else(|| {
                input
                    .pointer("/delta/partial_json")
                    .and_then(Value::as_str)
                    .map(|partial_json| {
                        vec![StreamFrame::json(json!({
                            "choices": [{
                                "index": 0,
                                "delta": {
                                    "tool_calls": [{
                                        "index": input.get("index").cloned().unwrap_or_else(|| json!(0)),
                                        "function": {"arguments": partial_json}
                                    }]
                                },
                                "finish_reason": Value::Null
                            }]
                        }))]
                    })
            })
            .unwrap_or_default(),
        Some("message_delta") => {
            let mut frames = Vec::new();
            if let Some(reason) = input.pointer("/delta/stop_reason").and_then(Value::as_str) {
                frames.push(StreamFrame::json(json!({
                    "choices": [{
                        "index": 0,
                        "delta": {},
                        "finish_reason": anthropic_stop_reason_to_openai(Some(reason))
                    }]
                })));
            }
            if let Some(usage) = input.get("usage") {
                frames.push(StreamFrame::json(json!({
                    "choices": [],
                    "usage": openai_usage_from_anthropic_usage(Some(usage))
                })));
            }
            frames
        }
        Some("message_stop") => vec![
            StreamFrame::json(json!({
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
            })),
            StreamFrame::done(),
        ],
        _ => Vec::new(),
    }
}

pub fn anthropic_stream_to_gemini(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("content_block_delta") => {
            if let Some(thinking) = input.pointer("/delta/thinking").and_then(Value::as_str) {
                vec![StreamFrame::json(json!({
                    "candidates": [{
                        "content": {
                            "role": "model",
                            "parts": [{"text": thinking, "thought": true}]
                        }
                    }]
                }))]
            } else if let Some(signature) =
                input.pointer("/delta/signature").and_then(Value::as_str)
            {
                vec![StreamFrame::json(json!({
                    "candidates": [{
                        "content": {
                            "role": "model",
                            "parts": [{"thought": true, "thoughtSignature": signature}]
                        }
                    }]
                }))]
            } else {
                input
                    .pointer("/delta/text")
                    .and_then(Value::as_str)
                    .map(|text| {
                        vec![StreamFrame::json(json!({
                            "candidates": [{
                                "content": {"role": "model", "parts": [{"text": text}]}
                            }]
                        }))]
                    })
                    .unwrap_or_default()
            }
        }
        Some("message_delta") => {
            let mut frames = Vec::new();
            if let Some(reason) = input.pointer("/delta/stop_reason").and_then(Value::as_str) {
                frames.push(StreamFrame::json(json!({
                    "candidates": [{
                        "finishReason": anthropic_stop_reason_to_gemini(Some(reason))
                    }]
                })));
            }
            if let Some(usage) = input.get("usage") {
                frames.push(StreamFrame::json(json!({
                    "usageMetadata": gemini_usage_from_anthropic_usage(Some(usage))
                })));
            }
            frames
        }
        _ => Vec::new(),
    }
}

pub fn openai_responses_stream_to_gemini(input: &Value) -> Vec<StreamFrame> {
    match input.get("type").and_then(Value::as_str) {
        Some("response.output_text.delta") => input
            .get("delta")
            .and_then(Value::as_str)
            .map(|text| {
                vec![StreamFrame::json(json!({
                    "candidates": [{
                        "content": {"role": "model", "parts": [{"text": text}]}
                    }]
                }))]
            })
            .unwrap_or_default(),
        Some("response.completed" | "response.incomplete") => {
            let response = input.get("response").unwrap_or(input);
            let mut frames = vec![StreamFrame::json(json!({
                "candidates": [{
                    "finishReason": openai_response_finish_reason_to_gemini(response)
                }]
            }))];
            if let Some(usage) = response.get("usage") {
                frames.push(StreamFrame::json(json!({
                    "usageMetadata": gemini_usage_from_openai_usage(Some(usage))
                })));
            }
            frames
        }
        _ => Vec::new(),
    }
}

pub fn openai_chat_stream_to_gemini(input: &Value) -> Vec<StreamFrame> {
    let mut frames = Vec::new();
    if let Some(choice) = input
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
    {
        if let Some(text) = choice.pointer("/delta/content").and_then(Value::as_str) {
            frames.push(StreamFrame::json(json!({
                "candidates": [{
                    "content": {"role": "model", "parts": [{"text": text}]}
                }]
            })));
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            let finish_reason =
                if openai_chat_message_has_refusal(openai_chat_choice_payload(choice)) {
                    "SAFETY"
                } else {
                    openai_finish_reason_to_gemini(reason)
                };
            frames.push(StreamFrame::json(json!({
                "candidates": [{
                    "finishReason": finish_reason
                }]
            })));
        }
    }
    if let Some(usage) = input.get("usage") {
        frames.push(StreamFrame::json(json!({
            "usageMetadata": gemini_usage_from_openai_usage(Some(usage))
        })));
    }
    frames
}

pub fn gemini_stream_to_openai_responses(input: &Value) -> Vec<StreamFrame> {
    let mut frames = Vec::new();
    if let Some(parts) = input
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
    {
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                frames.push(StreamFrame::json(json!({
                    "type": "response.output_text.delta",
                    "delta": text
                })));
            }
        }
    }
    if let Some(usage) = input.get("usageMetadata") {
        frames.push(StreamFrame::json(json!({
            "type": "response.completed",
            "response": {"usage": openai_usage_from_gemini_usage(Some(usage))}
        })));
    }
    frames
}

pub fn gemini_stream_to_openai_chat(input: &Value) -> Vec<StreamFrame> {
    let mut frames = Vec::new();
    if let Some(parts) = input
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
    {
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                frames.push(StreamFrame::json(json!({
                    "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": Value::Null}]
                })));
            }
        }
    }
    if let Some(usage) = input.get("usageMetadata") {
        frames.push(StreamFrame::json(json!({
            "choices": [],
            "usage": openai_usage_from_gemini_usage(Some(usage))
        })));
    }
    frames
}

pub fn anthropic_to_openai_chat(input: &Value) -> Result<Value, TransformError> {
    anthropic_to_openai_chat_with_history(input, AnthropicChatHistory::Standard)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnthropicChatHistory {
    Standard,
    ToolResultsFirst,
    ToolResultsAndThinking,
}

pub(super) fn anthropic_to_openai_chat_preserving_history(
    input: &Value,
    replay_plain_thinking: bool,
) -> Result<Value, TransformError> {
    let history = if replay_plain_thinking {
        AnthropicChatHistory::ToolResultsAndThinking
    } else {
        AnthropicChatHistory::ToolResultsFirst
    };
    anthropic_to_openai_chat_with_history(input, history)
}

fn anthropic_to_openai_chat_with_history(
    input: &Value,
    history: AnthropicChatHistory,
) -> Result<Value, TransformError> {
    let messages = input
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic messages must be an array"))?;
    let mut output_messages = Vec::new();
    if let Some(system) = anthropic_system_to_openai_chat(input.get("system")) {
        output_messages.push(system);
    }
    for message in messages {
        output_messages.extend(anthropic_message_to_openai_chat(message, history));
    }

    let mut output = Map::new();
    copy_string(input, &mut output, "model");
    output.insert("messages".to_string(), Value::Array(output_messages));
    copy_bool(input, &mut output, "stream");
    copy_object(input, &mut output, "metadata");
    if let Some(reasoning) = anthropic_reasoning_to_openai(input) {
        output.insert("reasoning".to_string(), reasoning);
    }
    if let Some(tools) = anthropic_tools_to_openai_chat(input.get("tools")) {
        output.insert("tools".to_string(), tools);
    }
    apply_anthropic_request_controls_to_openai_chat(input, &mut output);

    Ok(Value::Object(output))
}

pub fn anthropic_to_openai_responses(input: &Value) -> Result<Value, TransformError> {
    anthropic_to_openai_responses_with_system_mode(input, false)
}

pub(crate) fn anthropic_to_openai_responses_with_instructions(
    input: &Value,
) -> Result<Value, TransformError> {
    anthropic_to_openai_responses_with_system_mode(input, true)
}

fn anthropic_to_openai_responses_with_system_mode(
    input: &Value,
    system_as_instructions: bool,
) -> Result<Value, TransformError> {
    let messages = input
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic messages must be an array"))?;
    let mut output = Map::new();
    copy_string(input, &mut output, "model");
    copy_bool(input, &mut output, "stream");
    copy_object(input, &mut output, "metadata");
    if let Some(reasoning) = anthropic_reasoning_to_openai(input) {
        output.insert("reasoning".to_string(), reasoning);
    }
    if let Some(tools) = anthropic_tools_to_openai_responses(input.get("tools")) {
        output.insert("tools".to_string(), tools);
    }
    apply_anthropic_request_controls_to_openai_responses(input, &mut output);
    let mut response_input = Vec::new();
    if system_as_instructions {
        if let Some(instructions) = anthropic_system_to_openai_instructions(input.get("system")) {
            output.insert("instructions".to_string(), Value::String(instructions));
        }
    } else if let Some(system) = anthropic_system_to_openai_responses(input.get("system")) {
        response_input.push(system);
    }
    response_input.extend(
        messages
            .iter()
            .flat_map(anthropic_message_to_openai_response_items),
    );
    output.insert("input".to_string(), Value::Array(response_input));

    Ok(Value::Object(output))
}

pub fn anthropic_to_gemini_native(input: &Value) -> Result<Value, TransformError> {
    let messages = input
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| TransformError::new("anthropic messages must be an array"))?;
    let mut output = Map::new();
    copy_string(input, &mut output, "model");
    let gemini_three = input
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|model| model.to_ascii_lowercase().contains("gemini-3"));
    let tool_names = anthropic_tool_names(messages);

    if let Some(system) = anthropic_system_to_gemini(input.get("system")) {
        output.insert("systemInstruction".to_string(), system);
    }
    output.insert(
        "contents".to_string(),
        Value::Array(
            messages
                .iter()
                .map(|message| {
                    anthropic_message_to_gemini_content(message, gemini_three, &tool_names)
                })
                .collect(),
        ),
    );
    if let Some(tools) = anthropic_tools_to_gemini(input.get("tools")) {
        output.insert("tools".to_string(), tools);
    }
    if let Some(tool_config) = anthropic_tool_choice_to_gemini(input.get("tool_choice")) {
        output.insert("toolConfig".to_string(), tool_config);
    }
    let metadata_generation_config = input.pointer("/metadata/geminiGenerationConfig");
    let mut generation_config = metadata_generation_config
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    apply_anthropic_request_controls_to_gemini(input, &mut generation_config);
    if !generation_config.is_empty() {
        output.insert(
            "generationConfig".to_string(),
            Value::Object(generation_config),
        );
    } else if let Some(config) = metadata_generation_config {
        output.insert("generationConfig".to_string(), config.clone());
    }
    if let Some(metadata) = input.get("metadata") {
        if let Some(safety) = metadata.get("geminiSafetySettings") {
            output.insert("safetySettings".to_string(), safety.clone());
        }
    }

    Ok(Value::Object(output))
}

fn openai_chat_messages_to_response_input(messages: &[Value]) -> (Vec<String>, Vec<Value>) {
    let mut instructions = Vec::new();
    let mut input = Vec::new();
    let mut pending_media = Vec::new();

    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user");
        if !matches!(role, "tool" | "function") {
            flush_responses_tool_media(&mut input, &mut pending_media);
        }
        match role {
            "system" | "developer" => {
                if let Some(text) = openai_chat_content_to_plain_text(message.get("content")) {
                    let text = text.trim();
                    if !text.is_empty() {
                        instructions.push(text.to_string());
                    }
                }
            }
            "tool" | "function" => {
                let call_id = message
                    .get("tool_call_id")
                    .or_else(|| message.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let output = message.get("content").cloned().unwrap_or(Value::Null);
                let extraction = extract_tool_media(&output, ToolMediaScope::ResponsesNative);
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": extraction
                        .as_ref()
                        .map(|value| sanitized_tool_text(&value.sanitized))
                        .unwrap_or_else(|| openai_chat_tool_output_to_string(message.get("content")))
                }));
                if let Some(extraction) = extraction {
                    queue_responses_tool_media(&mut pending_media, call_id, &extraction.media);
                }
            }
            "assistant" => {
                if let Some(reasoning) = openai_chat_message_reasoning_text(message) {
                    input.push(json!({
                        "type": "reasoning",
                        "summary": [{
                            "type": "summary_text",
                            "text": reasoning
                        }]
                    }));
                }
                let content =
                    openai_chat_content_to_responses_content("assistant", message.get("content"));
                if !content.is_empty() {
                    input.push(json!({
                        "role": "assistant",
                        "content": content
                    }));
                }
                if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
                    for (index, tool_call) in tool_calls.iter().enumerate() {
                        if let Some(item) = openai_chat_tool_call_to_response_item(tool_call, index)
                        {
                            input.push(item);
                        }
                    }
                }
                if let Some(function_call) = message.get("function_call") {
                    if let Some(item) =
                        openai_chat_legacy_function_call_to_response_item(function_call)
                    {
                        input.push(item);
                    }
                }
            }
            _ => {
                let content =
                    openai_chat_content_to_responses_content("user", message.get("content"));
                input.push(json!({
                    "role": "user",
                    "content": content
                }));
            }
        }
    }
    flush_responses_tool_media(&mut input, &mut pending_media);

    (instructions, input)
}

fn queue_responses_tool_media(pending: &mut Vec<Value>, call_id: &str, media: &[ToolMediaPart]) {
    let parts = media
        .iter()
        .filter_map(ToolMediaPart::to_responses_part)
        .collect::<Vec<_>>();
    if parts.is_empty() {
        return;
    }
    pending.push(json!({
        "type": "input_text",
        "text": format!("[tokenswitch-client: media output of tool call {call_id}]")
    }));
    pending.extend(parts);
}

fn flush_responses_tool_media(input: &mut Vec<Value>, pending: &mut Vec<Value>) {
    if !pending.is_empty() {
        input.push(json!({
            "role": "user",
            "content": std::mem::take(pending)
        }));
    }
}

fn responses_text_part_type(role: &str) -> &'static str {
    if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    }
}

/// Repair only direct text parts of ordinary messages with known roles. Native
/// agent items, tool payloads, and future item/part schemas remain opaque.
pub(super) fn normalize_responses_message_text_parts(item: &mut Value) {
    if item
        .get("type")
        .is_some_and(|kind| kind.as_str() != Some("message"))
    {
        return;
    }
    let Some(role) = item
        .get("role")
        .and_then(Value::as_str)
        .filter(|role| matches!(*role, "assistant" | "user" | "system" | "developer"))
    else {
        return;
    };
    let text_type = responses_text_part_type(role);
    let Some(parts) = item.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    for part in parts {
        if part
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|kind| {
                matches!(kind, "text" | "input_text" | "output_text") && kind != text_type
            })
        {
            part["type"] = Value::String(text_type.to_string());
        }
    }
}

const RESPONSES_TOOL_EXECUTION_FAILED: &str = "[Tool execution failed]";

// Responses has no top-level tool-result failure flag. Preserve explicit
// failures in legal output content; nested business JSON remains opaque.
fn responses_tool_output_with_error(output: Value, is_error: Option<&Value>) -> Value {
    if is_error.and_then(Value::as_bool) != Some(true) {
        return output;
    }
    match output {
        Value::String(text) if !text.is_empty() => {
            Value::String(format!("{RESPONSES_TOOL_EXECUTION_FAILED}\n{text}"))
        }
        Value::String(_) | Value::Null => Value::String(RESPONSES_TOOL_EXECUTION_FAILED.into()),
        Value::Array(mut parts) => {
            parts.insert(
                0,
                json!({"type":"input_text", "text":RESPONSES_TOOL_EXECUTION_FAILED}),
            );
            Value::Array(parts)
        }
        // Malformed output is not a license to serialize or rewrite arbitrary
        // objects. Leave its existing validation/handling to the target path.
        other => other,
    }
}

/// Repair only known Responses tool-output items. Removing the legacy flag
/// makes repeated normalization idempotent without inspecting user text.
pub(super) fn normalize_responses_tool_result_error(item: &mut Value) {
    if !matches!(
        item.get("type").and_then(Value::as_str),
        Some("function_call_output" | "custom_tool_call_output")
    ) {
        return;
    }
    let Some(object) = item.as_object_mut() else {
        return;
    };
    let Some(is_error) = object.remove("is_error") else {
        return;
    };
    if is_error.as_bool() == Some(true) {
        let output = object.remove("output").unwrap_or(Value::Null);
        object.insert(
            "output".into(),
            responses_tool_output_with_error(output, Some(&is_error)),
        );
    }
}

fn openai_chat_content_to_responses_content(role: &str, content: Option<&Value>) -> Vec<Value> {
    let text_type = responses_text_part_type(role);
    let Some(content) = content else {
        return Vec::new();
    };
    match content {
        Value::String(text) if !text.is_empty() => vec![json!({
            "type": text_type,
            "text": text
        })],
        Value::String(_) | Value::Null => Vec::new(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| openai_chat_content_part_to_response_part(role, text_type, part))
            .collect(),
        other => vec![json!({
            "type": text_type,
            "text": other.to_string()
        })],
    }
}

fn openai_chat_content_part_to_response_part(
    role: &str,
    text_type: &str,
    part: &Value,
) -> Option<Value> {
    match part.get("type").and_then(Value::as_str) {
        Some("text") | Some("input_text") | Some("output_text") => {
            let text = part.get("text").and_then(Value::as_str)?;
            if text.is_empty() {
                return None;
            }
            Some(json!({"type": text_type, "text": text}))
        }
        Some("refusal") if role == "assistant" => part
            .get("refusal")
            .or_else(|| part.get("text"))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(|text| json!({"type": "refusal", "refusal": text})),
        Some("image_url") if role != "assistant" => {
            let url = part
                .pointer("/image_url/url")
                .or_else(|| part.get("image_url"))
                .and_then(Value::as_str)?;
            (!url.is_empty()).then(|| {
                let mut output = json!({"type": "input_image", "image_url": url});
                if let Some(detail) = part
                    .pointer("/image_url/detail")
                    .or_else(|| part.get("detail"))
                {
                    output["detail"] = detail.clone();
                }
                output
            })
        }
        Some("input_image") if role != "assistant" => {
            let url = part
                .get("image_url")
                .or_else(|| part.get("url"))
                .and_then(Value::as_str)?;
            (!url.is_empty()).then(|| {
                let mut output = json!({"type": "input_image", "image_url": url});
                if let Some(detail) = part
                    .pointer("/image_url/detail")
                    .or_else(|| part.get("detail"))
                {
                    output["detail"] = detail.clone();
                }
                output
            })
        }
        Some("file") if role != "assistant" => {
            let file = part.get("file")?;
            let mut output = Map::new();
            output.insert("type".to_string(), json!("input_file"));
            for key in ["file_id", "file_data", "filename"] {
                if let Some(value) = file.get(key) {
                    output.insert(key.to_string(), value.clone());
                }
            }
            (output.len() > 1).then_some(Value::Object(output))
        }
        Some("input_audio") if role != "assistant" => part.get("input_audio").map(|audio| {
            json!({
                "type": "input_audio",
                "input_audio": audio
            })
        }),
        _ => part
            .get("text")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(|text| json!({"type": text_type, "text": text})),
    }
}

fn openai_chat_content_to_plain_text(content: Option<&Value>) -> Option<String> {
    match content? {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let text = parts
                .iter()
                .filter_map(|part| {
                    part.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| part.as_str())
                })
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            (!text.is_empty()).then_some(text)
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn openai_chat_tool_output_to_string(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(_)) => openai_chat_content_to_plain_text(content).unwrap_or_default(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn openai_chat_message_reasoning_text(message: &Value) -> Option<String> {
    if let Some(text) = super::chat_reasoning::text(message).filter(|text| !text.trim().is_empty())
    {
        return Some(text.to_string());
    }
    message
        .get("reasoning")
        .and_then(|value| value.get("summary"))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToString::to_string)
}

pub(super) fn openai_chat_choice_payload(choice: &Value) -> &Value {
    let delta = choice.get("delta");
    if delta
        .and_then(Value::as_object)
        .is_some_and(|delta| !delta.is_empty())
    {
        return delta.expect("non-empty delta exists");
    }
    choice.get("message").or(delta).unwrap_or(choice)
}

pub(super) fn openai_chat_visible_text_fragments(payload: &Value) -> Vec<&str> {
    let mut fragments = Vec::new();
    match payload.get("content") {
        Some(Value::String(text)) if !text.is_empty() => fragments.push(text.as_str()),
        Some(Value::Array(parts)) => fragments.extend(parts.iter().filter_map(|part| {
            part.get("text")
                .or_else(|| part.get("refusal"))
                .and_then(Value::as_str)
                .or_else(|| part.as_str())
                .filter(|text| !text.is_empty())
        })),
        _ => {}
    }
    if let Some(refusal) = payload
        .get("refusal")
        .and_then(Value::as_str)
        .filter(|refusal| !refusal.is_empty())
    {
        fragments.push(refusal);
    }
    fragments
}

fn openai_chat_message_has_refusal(message: &Value) -> bool {
    message
        .get("refusal")
        .and_then(Value::as_str)
        .is_some_and(|refusal| !refusal.is_empty())
        || message
            .get("content")
            .and_then(Value::as_array)
            .is_some_and(|parts| {
                parts.iter().any(|part| {
                    part.get("type").and_then(Value::as_str) == Some("refusal")
                        || part
                            .get("refusal")
                            .and_then(Value::as_str)
                            .is_some_and(|refusal| !refusal.is_empty())
                })
            })
}

pub(super) fn openai_chat_legacy_tool_delta(payload: &Value) -> Option<Value> {
    let function_call = payload
        .get("function_call")
        .filter(|function_call| function_call.is_object() && !function_call.is_null())?;
    if function_call.get("name").is_none() && function_call.get("arguments").is_none() {
        return None;
    }
    Some(json!({
        "index": 0,
        "id": function_call
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .unwrap_or("call_0"),
        "type": "function",
        "function": function_call
    }))
}

fn openai_chat_tools_to_responses(tools: Option<&Value>) -> Option<Value> {
    let tools = tools?.as_array()?;
    let response_tools = tools
        .iter()
        .filter_map(openai_chat_tool_to_response_tool)
        .collect::<Vec<_>>();
    (!response_tools.is_empty()).then_some(Value::Array(response_tools))
}

fn openai_chat_tool_to_response_tool(tool: &Value) -> Option<Value> {
    if tool.get("type").and_then(Value::as_str) != Some("function") {
        return None;
    }
    let function = tool.get("function").unwrap_or(tool);
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())?;
    let mut output = json!({
        "type": "function",
        "name": name,
        "description": function.get("description").cloned().unwrap_or(Value::Null),
        "parameters": normalize_function_parameters(function.get("parameters"))
    });
    if let Some(strict) = function.get("strict").or_else(|| tool.get("strict")) {
        output["strict"] = strict.clone();
    }
    Some(output)
}

fn openai_chat_tool_choice_to_responses(tool_choice: &Value) -> Value {
    match tool_choice {
        Value::Object(object) if object.get("type").and_then(Value::as_str) == Some("function") => {
            let name = object
                .get("function")
                .and_then(|function| function.get("name"))
                .or_else(|| object.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            json!({"type": "function", "name": name})
        }
        _ => tool_choice.clone(),
    }
}

fn openai_chat_tool_call_to_response_item(tool_call: &Value, index: usize) -> Option<Value> {
    openai_chat_tool_call_to_response_item_with_tool_context(
        tool_call,
        index,
        &ResponsesToolContext::default(),
        "completed",
    )
}

fn openai_chat_tool_call_to_response_item_with_custom_tools(
    tool_call: &Value,
    index: usize,
    custom_tool_names: &BTreeSet<String>,
) -> Option<Value> {
    let tool_context = ResponsesToolContext::from_custom_tool_names(custom_tool_names);
    openai_chat_tool_call_to_response_item_with_tool_context(
        tool_call,
        index,
        &tool_context,
        "completed",
    )
}

fn openai_chat_tool_call_to_response_item_with_tool_context(
    tool_call: &Value,
    index: usize,
    tool_context: &ResponsesToolContext,
    status: &str,
) -> Option<Value> {
    let function = tool_call.get("function")?;
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())?;
    let call_id = tool_call
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("call_{index}"));
    let arguments = openai_tool_arguments_to_string(function.get("arguments"));
    let item_id = tool_context.response_item_id(&call_id, name);
    Some(tool_context.response_item(&item_id, status, &call_id, name, &arguments))
}

fn decoded_custom_tool_input(arguments: &str) -> Option<String> {
    serde_json::from_str::<Value>(arguments)
        .ok()
        .and_then(|value| {
            value
                .get("input")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
}

pub(super) fn unwrap_custom_tool_input(arguments: &str) -> String {
    decoded_custom_tool_input(arguments).unwrap_or_else(|| arguments.to_string())
}

fn openai_chat_legacy_function_call_to_response_item(function_call: &Value) -> Option<Value> {
    openai_chat_legacy_function_call_to_response_item_with_context(
        function_call,
        &ResponsesToolContext::default(),
        "completed",
    )
}

fn openai_chat_legacy_function_call_to_response_item_with_context(
    function_call: &Value,
    tool_context: &ResponsesToolContext,
    status: &str,
) -> Option<Value> {
    let name = function_call
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())?;
    let call_id = function_call
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .unwrap_or(name);
    let arguments = openai_tool_arguments_to_string(function_call.get("arguments"));
    let item_id = tool_context.response_item_id(call_id, name);
    Some(tool_context.response_item(&item_id, status, call_id, name, &arguments))
}

fn openai_tool_arguments_to_string(arguments: Option<&Value>) -> String {
    match arguments {
        Some(Value::String(text)) => serde_json::from_str::<Value>(text)
            .map(|value| value.to_string())
            .unwrap_or_else(|_| text.clone()),
        Some(value) if !value.is_null() => value.to_string(),
        _ => "{}".to_string(),
    }
}

fn response_instruction_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => (!text.is_empty()).then_some(text.clone()),
        Value::Array(parts) => {
            let text = parts
                .iter()
                .filter_map(|part| {
                    part.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| part.as_str())
                })
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            (!text.is_empty()).then_some(text)
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn append_response_input_item_to_chat_messages(
    item: &Value,
    tool_context: &ResponsesToolContext,
    messages: &mut Vec<Value>,
    pending_media: &mut Vec<Value>,
    pending_reasoning: &mut Vec<String>,
    latest_real_reasoning: &mut Option<String>,
    last_assistant_index: &mut Option<usize>,
) {
    match item.get("type").and_then(Value::as_str) {
        Some("function_call") => append_response_tool_call_to_chat(
            item,
            tool_context,
            messages,
            pending_media,
            pending_reasoning,
            latest_real_reasoning,
            last_assistant_index,
        ),
        Some("function_call_output") => {
            attach_pending_reasoning_to_previous_assistant(
                messages,
                *last_assistant_index,
                pending_reasoning,
            );
            append_response_tool_output_to_chat(item, messages, pending_media, false)
        }
        Some("custom_tool_call") => append_response_tool_call_to_chat(
            item,
            tool_context,
            messages,
            pending_media,
            pending_reasoning,
            latest_real_reasoning,
            last_assistant_index,
        ),
        Some("custom_tool_call_output") => {
            attach_pending_reasoning_to_previous_assistant(
                messages,
                *last_assistant_index,
                pending_reasoning,
            );
            append_response_tool_output_to_chat(item, messages, pending_media, true)
        }
        Some("tool_search_call") => append_response_tool_call_to_chat(
            item,
            tool_context,
            messages,
            pending_media,
            pending_reasoning,
            latest_real_reasoning,
            last_assistant_index,
        ),
        Some("tool_search_output") => {
            attach_pending_reasoning_to_previous_assistant(
                messages,
                *last_assistant_index,
                pending_reasoning,
            );
            append_response_tool_output_to_chat(item, messages, pending_media, true)
        }
        Some("additional_tools") => {}
        Some("message") => {
            flush_chat_media(messages, pending_media);
            let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
            let chat_role = response_role_to_chat(role);
            let mut message = json!({
                "role": chat_role,
                "content": response_content_to_chat_content(role, item.get("content"))
            });
            if chat_role == "assistant" {
                let item_reasoning = openai_chat_message_reasoning_text(item);
                remember_latest_real_reasoning(latest_real_reasoning, item_reasoning.as_deref());
                append_pending_reasoning(pending_reasoning, item_reasoning);
                attach_pending_reasoning_to_assistant(&mut message, pending_reasoning);
                remember_latest_real_reasoning(
                    latest_real_reasoning,
                    message.get("reasoning_content").and_then(Value::as_str),
                );
                *last_assistant_index = Some(messages.len());
            } else {
                attach_pending_reasoning_to_previous_assistant(
                    messages,
                    *last_assistant_index,
                    pending_reasoning,
                );
                *latest_real_reasoning = None;
                *last_assistant_index = None;
            }
            messages.push(message);
        }
        Some("reasoning") => {
            flush_chat_media(messages, pending_media);
            let reasoning = reasoning_summary_text(item);
            remember_latest_real_reasoning(latest_real_reasoning, Some(&reasoning));
            append_pending_reasoning(pending_reasoning, Some(reasoning));
        }
        _ => {
            flush_chat_media(messages, pending_media);
            let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
            if item.get("content").is_some() {
                let chat_role = response_role_to_chat(role);
                let mut message = json!({
                    "role": chat_role,
                    "content": response_content_to_chat_content(role, item.get("content"))
                });
                if chat_role == "assistant" {
                    attach_pending_reasoning_to_assistant(&mut message, pending_reasoning);
                    remember_latest_real_reasoning(
                        latest_real_reasoning,
                        message.get("reasoning_content").and_then(Value::as_str),
                    );
                    *last_assistant_index = Some(messages.len());
                } else {
                    attach_pending_reasoning_to_previous_assistant(
                        messages,
                        *last_assistant_index,
                        pending_reasoning,
                    );
                    *latest_real_reasoning = None;
                    *last_assistant_index = None;
                }
                messages.push(message);
            }
        }
    }
}

fn append_response_tool_call_to_chat(
    item: &Value,
    tool_context: &ResponsesToolContext,
    messages: &mut Vec<Value>,
    pending_media: &mut Vec<Value>,
    pending_reasoning: &mut Vec<String>,
    latest_real_reasoning: &mut Option<String>,
    last_assistant_index: &mut Option<usize>,
) {
    flush_chat_media(messages, pending_media);
    let item_reasoning = openai_chat_message_reasoning_text(item);
    remember_latest_real_reasoning(latest_real_reasoning, item_reasoning.as_deref());
    append_pending_reasoning(pending_reasoning, item_reasoning);
    if pending_reasoning.is_empty() {
        append_pending_reasoning(pending_reasoning, latest_real_reasoning.clone());
    }
    let Some(mut tool_call) = openai_response_function_call_to_chat(item, tool_context) else {
        return;
    };
    if let Some(name) = tool_context.history_name(item) {
        tool_call["function"]["name"] = json!(name);
    }
    if item.get("type").and_then(Value::as_str) == Some("function_call") {
        if let Some(Value::String(arguments)) = item.get("arguments") {
            tool_call["function"]["arguments"] = json!(arguments);
        }
    }
    if let Some(message) = messages.last_mut().filter(|message| {
        message.get("role").and_then(Value::as_str) == Some("assistant")
            && message.get("content").is_some_and(Value::is_null)
            && message.get("tool_calls").is_some_and(Value::is_array)
    }) {
        if let Some(tool_calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
            tool_calls.push(tool_call);
        }
        attach_pending_reasoning_to_assistant(message, pending_reasoning);
        *last_assistant_index = messages.len().checked_sub(1);
        return;
    }
    let mut message = json!({
        "role": "assistant",
        "content": Value::Null,
        "tool_calls": [tool_call]
    });
    attach_pending_reasoning_to_assistant(&mut message, pending_reasoning);
    *last_assistant_index = Some(messages.len());
    messages.push(message);
}

fn remember_latest_real_reasoning(latest: &mut Option<String>, reasoning: Option<&str>) {
    let Some(reasoning) = reasoning.map(str::trim).filter(|value| {
        !value.is_empty() && !value.eq_ignore_ascii_case("[reasoning unavailable]")
    }) else {
        return;
    };
    *latest = Some(reasoning.to_string());
}

fn append_pending_reasoning(pending: &mut Vec<String>, reasoning: Option<String>) {
    let Some(reasoning) = reasoning else {
        return;
    };
    let reasoning = reasoning.trim();
    if reasoning.is_empty() {
        return;
    }
    if !pending.iter().any(|existing| existing == reasoning) {
        pending.push(reasoning.to_string());
    }
}

fn take_pending_reasoning(pending: &mut Vec<String>) -> Option<String> {
    if pending.is_empty() {
        None
    } else {
        Some(std::mem::take(pending).join("\n\n"))
    }
}

fn attach_pending_reasoning_to_assistant(message: &mut Value, pending: &mut Vec<String>) {
    let Some(reasoning) = take_pending_reasoning(pending) else {
        return;
    };
    append_reasoning_to_chat_message(message, &reasoning);
}

fn attach_pending_reasoning_to_previous_assistant(
    messages: &mut [Value],
    last_assistant_index: Option<usize>,
    pending: &mut Vec<String>,
) {
    let Some(reasoning) = take_pending_reasoning(pending) else {
        return;
    };
    let Some(message) = last_assistant_index.and_then(|index| messages.get_mut(index)) else {
        return;
    };
    if message.get("role").and_then(Value::as_str) == Some("assistant") {
        append_reasoning_to_chat_message(message, &reasoning);
    }
}

fn append_reasoning_to_chat_message(message: &mut Value, reasoning: &str) {
    let reasoning = reasoning.trim();
    if reasoning.is_empty() {
        return;
    }
    let Some(message) = message.as_object_mut() else {
        return;
    };
    match message
        .get_mut("reasoning_content")
        .and_then(|value| value.as_str())
        .map(str::to_string)
    {
        Some(existing) if !existing.trim().is_empty() => {
            message.insert(
                "reasoning_content".to_string(),
                Value::String(format!("{existing}\n\n{reasoning}")),
            );
        }
        _ => {
            message.insert(
                "reasoning_content".to_string(),
                Value::String(reasoning.to_string()),
            );
        }
    }
}

fn append_response_tool_output_to_chat(
    item: &Value,
    messages: &mut Vec<Value>,
    pending_media: &mut Vec<Value>,
    legacy_text_output: bool,
) {
    let call_id = item
        .get("call_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let output = item.get("output").cloned().unwrap_or_else(|| json!(""));
    let extraction = extract_tool_media(&output, ToolMediaScope::ChatNative);
    let content = extraction
        .as_ref()
        .map(|value| json!(sanitized_tool_text(&value.sanitized)))
        .unwrap_or_else(|| {
            if legacy_text_output {
                json!(response_tool_output_text(Some(&output)))
            } else {
                output.clone()
            }
        });
    messages.push(json!({
        "role": "tool",
        "tool_call_id": call_id,
        "content": content
    }));
    if let Some(extraction) = extraction {
        queue_chat_media(pending_media, call_id, &extraction.media);
    }
}

fn response_content_to_chat_content(role: &str, content: Option<&Value>) -> Value {
    let Some(content) = content else {
        return Value::Null;
    };
    match content {
        Value::String(text) => json!(text),
        Value::Array(parts) => {
            let chat_parts = parts
                .iter()
                .filter_map(|part| response_content_part_to_chat_part(role, part))
                .collect::<Vec<_>>();
            if chat_parts.len() == 1 {
                if let Some(text) = chat_parts[0].get("text").and_then(Value::as_str) {
                    return json!(text);
                }
            }
            Value::Array(chat_parts)
        }
        Value::Null => Value::Null,
        other => json!(other.to_string()),
    }
}

fn response_content_part_to_chat_part(role: &str, part: &Value) -> Option<Value> {
    match part.get("type").and_then(Value::as_str) {
        Some("input_text") | Some("output_text") | Some("text") => part
            .get("text")
            .and_then(Value::as_str)
            .map(|text| json!({"type": "text", "text": text})),
        Some("refusal") if role == "assistant" => part
            .get("refusal")
            .or_else(|| part.get("text"))
            .and_then(Value::as_str)
            .map(|text| json!({"type": "refusal", "refusal": text})),
        Some("input_image") => part
            .get("image_url")
            .or_else(|| part.get("url"))
            .and_then(Value::as_str)
            .map(|url| {
                let mut image = json!({"url": url});
                if let Some(detail) = part.get("detail") {
                    image["detail"] = detail.clone();
                }
                json!({"type": "image_url", "image_url": image})
            }),
        Some("input_file") => {
            let mut file = Map::new();
            for key in ["file_id", "file_data", "filename"] {
                if let Some(value) = part.get(key) {
                    file.insert(key.to_string(), value.clone());
                }
            }
            (!file.is_empty()).then_some(json!({"type": "file", "file": file}))
        }
        _ => None,
    }
}

fn response_role_to_chat(role: &str) -> &'static str {
    match role {
        "assistant" => "assistant",
        "system" | "developer" => "system",
        "tool" => "tool",
        _ => "user",
    }
}

fn response_tool_output_text(output: Option<&Value>) -> String {
    match output {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<String>(),
        Some(Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    }
}

pub(crate) fn responses_custom_tool_names(input: &Value) -> BTreeSet<String> {
    response_tools_from_request(input)
        .into_iter()
        .filter(|tool| tool.get("type").and_then(Value::as_str) == Some("custom"))
        .filter_map(response_tool_name)
        .collect()
}

pub(crate) fn responses_custom_tool_names_from_bytes(input: &[u8]) -> BTreeSet<String> {
    serde_json::from_slice::<Value>(input)
        .ok()
        .map(|value| responses_custom_tool_names(&value))
        .unwrap_or_default()
}

pub(super) fn response_tools_from_request(input: &Value) -> Vec<&Value> {
    let mut tools = input
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if !response_tools_explicitly_reset(input) {
        for item in response_input_items(input) {
            if let Some(declarations) = item.as_object().and_then(history_declaration_tools) {
                tools.extend(declarations);
            }
        }
    }
    tools
}

pub(super) fn response_input_items(input: &Value) -> &[Value] {
    match input.get("input") {
        Some(Value::Array(items)) => items,
        Some(item @ Value::Object(_)) => std::slice::from_ref(item),
        _ => &[],
    }
}

fn response_tools_explicitly_reset(input: &Value) -> bool {
    input
        .get("tools")
        .is_some_and(|tools| tools.is_null() || tools.as_array().is_some_and(Vec::is_empty))
}

fn history_declaration_tools(item: &Map<String, Value>) -> Option<&Vec<Value>> {
    match item.get("type").and_then(Value::as_str)? {
        "additional_tools" => {}
        "tool_search_output"
            if item
                .get("status")
                .is_none_or(|status| status.as_str() == Some("completed")) => {}
        _ => return None,
    }
    item.get("tools").and_then(Value::as_array)
}

fn validate_response_tool_type_collisions(input: &Value) -> Result<(), TransformError> {
    let mut custom_names = BTreeSet::new();
    let mut function_names = BTreeSet::new();
    for tool in response_tools_from_request(input) {
        let Some(name) = response_tool_name(tool) else {
            continue;
        };
        match tool.get("type").and_then(Value::as_str) {
            Some("custom") => {
                custom_names.insert(name);
            }
            None | Some("") | Some("function") => {
                function_names.insert(name);
            }
            _ => {}
        }
    }
    if let Some(name) = custom_names.intersection(&function_names).next() {
        return Err(TransformError::new(format!(
            "Responses custom tool '{name}' conflicts with a function tool of the same name; rename one of the tools"
        )));
    }
    Ok(())
}

fn validate_anthropic_tool_search_execution(input: &Value) -> Result<(), TransformError> {
    let is_hosted = |value: &Value| {
        value.get("execution").is_some()
            && value
                .get("execution")
                .and_then(Value::as_str)
                .map(str::trim)
                != Some("client")
    };
    let hosted_declaration = response_tools_from_request(input).into_iter().any(|tool| {
        tool.get("type").and_then(Value::as_str) == Some("tool_search") && is_hosted(tool)
    });
    let hosted_history = input
        .get("input")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|item| {
            matches!(
                item.get("type").and_then(Value::as_str),
                Some("tool_search_call" | "tool_search_output")
            ) && is_hosted(item)
        });
    if hosted_declaration || hosted_history {
        return Err(TransformError::new(
            "hosted tool_search cannot be executed by an Anthropic client tool bridge",
        ));
    }
    Ok(())
}

fn openai_response_tools_to_chat(
    input: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Option<Value>, TransformError> {
    let tools = response_tools_from_request(input);
    let named_tools = tools
        .iter()
        .filter(|tool| {
            matches!(
                tool.get("type").and_then(Value::as_str),
                None | Some("") | Some("function") | Some("custom")
            )
        })
        .filter_map(|tool| response_tool_name(tool))
        .collect::<BTreeSet<_>>();
    let has_tool_search = tools
        .iter()
        .any(|tool| tool.get("type").and_then(Value::as_str) == Some("tool_search"));
    if has_tool_search && named_tools.contains("tool_search") {
        return Err(TransformError::new(
            "built-in tool_search conflicts with a declared tool named tool_search; rename the custom tool",
        ));
    }

    let mut chat_tools = Vec::new();
    let mut seen = BTreeSet::new();
    for tool in tools {
        for chat_tool in openai_response_tool_to_chat_tools(tool, tool_context) {
            let name = chat_tool
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if seen.insert(name) {
                chat_tools.push(chat_tool);
            }
        }
    }
    Ok((!chat_tools.is_empty()).then_some(Value::Array(chat_tools)))
}

fn openai_response_tool_to_chat_tools(
    tool: &Value,
    tool_context: &ResponsesToolContext,
) -> Vec<Value> {
    if let Some(name) = tool.as_str().map(str::trim).filter(|name| !name.is_empty()) {
        return vec![openai_response_custom_tool_to_chat(name, &Value::Null)];
    }
    match tool
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function")
    {
        "namespace" => {
            let namespace = tool.get("name").and_then(Value::as_str).unwrap_or_default();
            return tool
                .get("tools")
                .or_else(|| tool.get("children"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|child| {
                    let child_name = response_tool_name(child)?;
                    let name =
                        tool_context.chat_name_for_response_function(&child_name, Some(namespace));
                    if child.get("type").and_then(Value::as_str) == Some("custom") {
                        Some(openai_response_custom_tool_to_chat(
                            &name,
                            child.get("description").unwrap_or(&Value::Null),
                        ))
                    } else {
                        openai_response_function_tool_to_chat(child, &name)
                    }
                })
                .collect();
        }
        "custom" => {
            let Some(name) = response_tool_name(tool) else {
                return Vec::new();
            };
            return vec![openai_response_custom_tool_to_chat(
                &name,
                tool.get("description").unwrap_or(&Value::Null),
            )];
        }
        "tool_search" => {
            return vec![json!({
                "type": "function",
                "function": {
                    "name": "tool_search",
                    "description": "Search and load Codex tools or connectors for the current task.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "query": {"type": "string"},
                            "limit": {"type": "integer"}
                        },
                        "required": ["query"]
                    }
                }
            })];
        }
        "function" | "" => {}
        _ => return Vec::new(),
    }
    response_tool_name(tool)
        .and_then(|name| openai_response_function_tool_to_chat(tool, &name))
        .into_iter()
        .collect()
}

fn openai_response_custom_tool_to_chat(name: &str, description: &Value) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "properties": {"input": {"type": "string"}},
                "required": ["input"]
            }
        }
    })
}

fn response_tool_name(tool: &Value) -> Option<String> {
    tool.get("name")
        .or_else(|| tool.pointer("/function/name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn openai_response_function_tool_to_chat(tool: &Value, name: &str) -> Option<Value> {
    if name.is_empty() {
        return None;
    }
    let mut function = Map::new();
    function.insert("name".to_string(), json!(name));
    if let Some(description) = tool.get("description") {
        function.insert("description".to_string(), description.clone());
    }
    function.insert(
        "parameters".to_string(),
        normalize_function_parameters(
            tool.get("parameters")
                .or_else(|| tool.get("parametersJsonSchema"))
                .or_else(|| tool.get("input_schema"))
                .or_else(|| tool.pointer("/function/parameters")),
        ),
    );
    if let Some(strict) = tool.get("strict") {
        function.insert("strict".to_string(), strict.clone());
    }
    Some(json!({"type": "function", "function": function}))
}

fn openai_response_tool_choice_to_chat(
    tool_choice: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    Ok(match tool_context.selected_chat_name(tool_choice)? {
        Some(name) => json!({"type":"function","function":{"name":name}}),
        None => tool_choice.clone(),
    })
}

fn openai_response_function_call_to_chat(
    item: &Value,
    tool_context: &ResponsesToolContext,
) -> Option<Value> {
    let call_id = item
        .get("call_id")
        .or_else(|| item.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("call_0");
    let item_type = item
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function_call");
    let (name, arguments) = match item_type {
        "custom_tool_call" => (
            item.get("name").and_then(Value::as_str)?.to_string(),
            json!({
                "input": item.get("input").cloned().unwrap_or_else(|| json!(""))
            })
            .to_string(),
        ),
        "tool_search_call" => (
            TOOL_SEARCH_PROXY_NAME.to_string(),
            item.get("arguments")
                .cloned()
                .or_else(|| item.get("query").map(|query| json!({"query": query})))
                .map(|value| match value {
                    Value::String(text) => text,
                    other => other.to_string(),
                })
                .unwrap_or_else(|| "{}".to_string()),
        ),
        _ => {
            let name = item.get("name").and_then(Value::as_str)?;
            let namespace = item.get("namespace").and_then(Value::as_str);
            (
                tool_context.chat_name_for_response_function(name, namespace),
                openai_tool_arguments_to_string(item.get("arguments")),
            )
        }
    };
    Some(json!({
        "id": call_id,
        "type": "function",
        "function": {
            "name": name,
            "arguments": arguments
        }
    }))
}

pub(super) fn openai_response_finish_reason_to_chat(
    response: &Value,
    has_tool_calls: bool,
) -> Value {
    match response.get("status").and_then(Value::as_str) {
        Some("incomplete")
            if response
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                == Some("content_filter") =>
        {
            json!("content_filter")
        }
        Some("incomplete") => json!("length"),
        _ if response_output_has_refusal(response) => json!("content_filter"),
        Some("failed") | Some("cancelled") => json!("stop"),
        _ if has_tool_calls => json!("tool_calls"),
        _ => json!("stop"),
    }
}

fn response_output_has_tool_calls(response: &Value) -> bool {
    response
        .get("output")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                matches!(
                    item.get("type").and_then(Value::as_str),
                    Some("function_call") | Some("custom_tool_call") | Some("tool_search_call")
                )
            })
        })
}

fn response_output_has_refusal(response: &Value) -> bool {
    response
        .get("refusal")
        .and_then(Value::as_str)
        .is_some_and(|refusal| !refusal.is_empty())
        || response
            .get("output")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    item.get("type").and_then(Value::as_str) == Some("refusal")
                        || item
                            .get("content")
                            .and_then(Value::as_array)
                            .is_some_and(|content| {
                                content.iter().any(|part| {
                                    part.get("type").and_then(Value::as_str) == Some("refusal")
                                        || part
                                            .get("refusal")
                                            .and_then(Value::as_str)
                                            .is_some_and(|refusal| !refusal.is_empty())
                                })
                            })
                })
            })
}

pub(super) fn chat_failure_reason(reason: &str) -> Option<&'static str> {
    match reason {
        "error" => Some("error"),
        "network_error" => Some("network_error"),
        _ => None,
    }
}

pub(super) fn chat_choice_failure(input: &Value) -> Option<&'static str> {
    input
        .get("choices")?
        .as_array()?
        .iter()
        .find_map(|choice| chat_failure_reason(choice.get("finish_reason")?.as_str()?))
}

pub(super) fn chat_provider_error(code: &str) -> Value {
    json!({"type":"api_error","code":code,"message":format!("Upstream Chat generation failed with {code}")})
}

fn openai_chat_finish_reason_to_response_status(finish_reason: Option<&str>) -> &'static str {
    match finish_reason {
        Some("length") => "incomplete",
        Some("content_filter") => "failed",
        Some(reason) if chat_failure_reason(reason).is_some() => "failed",
        _ => "completed",
    }
}

fn chat_id_from_response_id(id: Option<&str>) -> String {
    match id {
        Some(value) if value.starts_with("chatcmpl_") => value.to_string(),
        Some(value) if value.starts_with("resp_") => {
            format!("chatcmpl_{}", value.trim_start_matches("resp_"))
        }
        Some(value) if !value.is_empty() => value.to_string(),
        _ => "chatcmpl_tokenswitch".to_string(),
    }
}

fn response_id_from_chat_id(id: Option<&str>) -> String {
    match id {
        Some(value) if value.starts_with("resp_") => value.to_string(),
        Some(value) if value.starts_with("chatcmpl_") => {
            format!("resp_{}", value.trim_start_matches("chatcmpl_"))
        }
        Some(value) if !value.is_empty() => format!("resp_{value}"),
        _ => "resp_tokenswitch".to_string(),
    }
}

fn openai_chat_stream_chunk(
    id: Option<&str>,
    model: Option<&str>,
    delta: Value,
    finish_reason: Value,
    usage: Option<Value>,
) -> StreamFrame {
    let mut chunk = json!({
        "id": chat_id_from_response_id(id),
        "object": "chat.completion.chunk",
        "created": super::openai_chat_compat::unix_timestamp_seconds(),
        "model": model.unwrap_or_default(),
        "choices": [{
            "index": 0,
            "delta": delta,
            "finish_reason": finish_reason
        }]
    });
    if let Some(usage) = usage {
        chunk["usage"] = usage;
    }
    StreamFrame::json(chunk)
}

fn openai_chat_message_to_anthropic(
    message: &Value,
    role: &str,
) -> Result<Vec<Value>, TransformError> {
    if role == "tool" {
        let output = message.get("content").cloned().unwrap_or(Value::Null);
        return Ok(vec![json!({
            "role": "user",
            "content": [anthropic_tool_result_block(
                message.get("tool_call_id").and_then(Value::as_str).unwrap_or_default(),
                &output,
                message.get("is_error")
            )]
        })]);
    }

    let mut content = openai_content_to_anthropic(message.get("content"));
    if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
        for tool_call in tool_calls {
            content.push(openai_chat_request_tool_call_to_anthropic(tool_call)?);
        }
    }
    Ok(vec![json!({
        "role": if role == "assistant" { "assistant" } else { "user" },
        "content": content
    })])
}

fn openai_chat_request_tool_call_to_anthropic(tool_call: &Value) -> Result<Value, TransformError> {
    let function = tool_call.get("function").unwrap_or(&Value::Null);
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| TransformError::new("openai chat tool call name is required"))?;
    let input = response_function_arguments_object(function, name)?;
    Ok(json!({
        "type": "tool_use",
        "id": tool_call.get("id").and_then(Value::as_str).unwrap_or_default(),
        "name": name,
        "input": input
    }))
}

fn openai_response_item_to_anthropic(
    item: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Vec<Value>, TransformError> {
    if matches!(
        item.get("role").and_then(Value::as_str),
        Some("system" | "developer")
    ) {
        return Ok(Vec::new());
    }
    match item.get("type").and_then(Value::as_str) {
        Some("additional_tools") => return Ok(Vec::new()),
        Some("reasoning") => {
            return Ok(anthropic_block_from_responses_reasoning_item(item)
                .map(|block| vec![json!({"role": "assistant", "content": [block]})])
                .unwrap_or_default());
        }
        Some("function_call" | "custom_tool_call" | "tool_search_call") => {
            if item.get("status").and_then(Value::as_str) == Some("incomplete") {
                return Ok(Vec::new());
            }
            return Ok(vec![json!({
                "role": "assistant",
                "content": [openai_response_request_tool_call_to_anthropic(item, tool_context)?]
            })]);
        }
        Some("function_call_output" | "custom_tool_call_output" | "tool_search_output") => {
            let output = item.get("output").cloned().unwrap_or(Value::Null);
            let block = anthropic_tool_result_block(
                item.get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                &output,
                item.get("is_error"),
            );
            return Ok(vec![json!({"role": "user", "content": [block]})]);
        }
        Some("input_text" | "output_text" | "text") => {
            let role = if item.get("type").and_then(Value::as_str) == Some("output_text") {
                "assistant"
            } else {
                "user"
            };
            return Ok(vec![json!({
                "role": role,
                "content": [openai_content_item_to_anthropic(item)]
            })]);
        }
        Some("input_image") => {
            return Ok(vec![json!({
                "role": "user",
                "content": [openai_content_item_to_anthropic(item)]
            })]);
        }
        _ => {}
    }
    let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
    Ok(vec![json!({
        "role": if role == "assistant" { "assistant" } else { "user" },
        "content": openai_content_to_anthropic(item.get("content"))
    })])
}

fn openai_response_request_tool_call_to_anthropic(
    item: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Value, TransformError> {
    let item_type = item
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function_call");
    let original_name = item.get("name").and_then(Value::as_str).unwrap_or("tool");
    let name = tool_context
        .history_name(item)
        .unwrap_or_else(|| original_name.to_string());
    let input = match item_type {
        "custom_tool_call" => {
            json!({"input": item.get("input").cloned().unwrap_or_else(|| json!(""))})
        }
        "tool_search_call" => item
            .get("arguments")
            .filter(|value| value.is_object())
            .cloned()
            .or_else(|| item.get("query").map(|query| json!({"query": query})))
            .unwrap_or_else(|| json!({})),
        _ => response_function_arguments_object(item, original_name)?,
    };
    Ok(json!({
        "type": "tool_use",
        "id": item
            .get("call_id")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default(),
        "name": name,
        "input": input
    }))
}

fn response_function_arguments_object(item: &Value, name: &str) -> Result<Value, TransformError> {
    let input = match item.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(Value::String(arguments)) if arguments.trim().is_empty() => json!({}),
        Some(Value::String(arguments)) => {
            serde_json::from_str::<Value>(arguments).map_err(|error| {
                TransformError::new(format!(
                    "invalid function_call arguments for '{name}': {error}"
                ))
            })?
        }
        Some(value @ Value::Object(_)) => value.clone(),
        Some(_) => {
            return Err(TransformError::new(format!(
                "function_call arguments for '{name}' must be a json object"
            )))
        }
    };
    if !input.is_object() {
        return Err(TransformError::new(format!(
            "function_call arguments for '{name}' must be a json object"
        )));
    }
    Ok(input)
}

fn merge_adjacent_anthropic_messages(messages: &mut Vec<Value>) {
    let mut merged: Vec<Value> = Vec::with_capacity(messages.len());
    for message in std::mem::take(messages) {
        let role = message.get("role").and_then(Value::as_str);
        let can_merge = merged
            .last()
            .and_then(|previous| previous.get("role").and_then(Value::as_str))
            == role;
        if can_merge {
            let next = message
                .get("content")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(content) = merged
                .last_mut()
                .and_then(|previous| previous.get_mut("content"))
                .and_then(Value::as_array_mut)
            {
                content.extend(next);
                continue;
            }
        }
        merged.push(message);
    }
    *messages = merged;
}

fn append_response_system_text(value: Option<&Value>, output: &mut Vec<String>) {
    let Some(text) = value.and_then(response_instruction_text) else {
        return;
    };
    let text = text.trim();
    if !text.is_empty() {
        output.push(text.to_string());
    }
}

fn demoted_system_message(content: Option<&Value>) -> Option<Value> {
    let text = content.and_then(response_instruction_text)?;
    if text.trim().is_empty() {
        return None;
    }
    Some(json!({
        "role": "user",
        "content": [{
            "type": "text",
            "text": format!("<system-reminder>\n{text}\n</system-reminder>")
        }]
    }))
}

fn drop_empty_anthropic_messages(messages: &mut Vec<Value>) {
    for message in messages.iter_mut() {
        if let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) {
            content.retain(|block| {
                block.get("type").and_then(Value::as_str) != Some("text")
                    || block
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.trim().is_empty())
            });
        }
    }
    messages.retain(|message| {
        message
            .get("content")
            .and_then(Value::as_array)
            .is_none_or(|content| !content.is_empty())
    });
}

fn drop_incomplete_anthropic_tool_turns(messages: &mut Vec<Value>) {
    let original = std::mem::take(messages);
    let mut sanitized = Vec::with_capacity(original.len());
    let mut index = 0;

    while index < original.len() {
        let message = &original[index];
        let tool_use_ids = if message.get("role").and_then(Value::as_str) == Some("assistant") {
            anthropic_message_block_ids(message, "tool_use", "id")
        } else {
            Vec::new()
        };
        if !tool_use_ids.is_empty() {
            let paired_user = original
                .get(index + 1)
                .filter(|next| next.get("role").and_then(Value::as_str) == Some("user"));
            let tool_result_ids = paired_user.map_or_else(Vec::new, |user| {
                anthropic_message_block_ids(user, "tool_result", "tool_use_id")
            });
            let tool_use_counts = id_counts(&tool_use_ids);
            let tool_result_counts = id_counts(&tool_result_ids);
            let paired_ids = tool_use_counts
                .iter()
                .filter_map(|(id, count)| {
                    if !id.is_empty()
                        && *count == 1
                        && tool_result_counts.get(id).copied() == Some(1)
                    {
                        Some(id.clone())
                    } else {
                        None
                    }
                })
                .collect::<BTreeSet<_>>();

            let mut assistant = message.clone();
            retain_paired_tool_uses(&mut assistant, &paired_ids);
            if anthropic_message_has_content(&assistant) {
                sanitized.push(assistant);
            }
            if let Some(user) = paired_user {
                let mut user = user.clone();
                demote_unpaired_tool_results(&mut user, &paired_ids);
                if anthropic_message_has_content(&user) {
                    sanitized.push(user);
                }
            }
            index += if paired_user.is_some() { 2 } else { 1 };
            continue;
        }

        let mut message = message.clone();
        if message.get("role").and_then(Value::as_str) == Some("user") {
            demote_unpaired_tool_results(&mut message, &BTreeSet::new());
        }
        if anthropic_message_has_content(&message) {
            sanitized.push(message);
        }
        index += 1;
    }

    *messages = sanitized;
}

fn id_counts(ids: &[&str]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for id in ids {
        *counts.entry((*id).to_string()).or_insert(0) += 1;
    }
    counts
}

fn retain_paired_tool_uses(message: &mut Value, paired_ids: &BTreeSet<String>) {
    if let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) {
        content.retain(|block| {
            block.get("type").and_then(Value::as_str) != Some("tool_use")
                || block
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| paired_ids.contains(id))
        });
    }
}

fn demote_unpaired_tool_results(message: &mut Value, paired_ids: &BTreeSet<String>) {
    let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    for block in content.iter_mut() {
        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
            continue;
        }
        let tool_use_id = block
            .get("tool_use_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if paired_ids.contains(tool_use_id) {
            continue;
        }
        let mut payload = Map::new();
        payload.insert(
            "tool_use_id".to_string(),
            Value::String(tool_use_id.to_string()),
        );
        payload.insert(
            "content".to_string(),
            block.get("content").cloned().unwrap_or(Value::Null),
        );
        if let Some(is_error) = block.get("is_error") {
            payload.insert("is_error".to_string(), is_error.clone());
        }
        let payload = serde_json::to_string(&Value::Object(payload)).unwrap_or_default();
        *block = json!({
            "type": "text",
            "text": format!(
                "<tokenswitch-client-orphan-tool-output-v1>\n{payload}\n</tokenswitch-client-orphan-tool-output-v1>"
            )
        });
    }
}

fn anthropic_message_block_ids<'a>(
    message: &'a Value,
    block_type: &str,
    id_field: &str,
) -> Vec<&'a str> {
    message
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some(block_type))
        .map(|block| {
            block
                .get(id_field)
                .and_then(Value::as_str)
                .unwrap_or_default()
        })
        .collect()
}

fn anthropic_message_has_content(message: &Value) -> bool {
    message
        .get("content")
        .and_then(Value::as_array)
        .is_none_or(|content| !content.is_empty())
}

fn trailing_turn_supports_thinking(messages: &[Value], allow_absent_thinking: bool) -> bool {
    // Reviewed Claude OAuth models allow system instructions after a user
    // turn. They do not change the underlying user/tool replay boundary.
    let Some(last_dialogue) = messages
        .iter()
        .rposition(|message| message["role"] != "system")
    else {
        return false;
    };
    let messages = &messages[..=last_dialogue];
    let Some(last) = messages.last() else {
        return false;
    };
    if last.get("role").and_then(Value::as_str) != Some("user") {
        return false;
    }
    let tool_result_ids = anthropic_message_block_ids(last, "tool_result", "tool_use_id");
    if tool_result_ids.is_empty() {
        return true;
    }
    if tool_result_ids.iter().any(|id| id.is_empty()) {
        return false;
    }

    let Some(paired_assistant) = messages.get(messages.len().saturating_sub(2)) else {
        return false;
    };
    if paired_assistant.get("role").and_then(Value::as_str) != Some("assistant") {
        return false;
    }
    let Some(blocks) = paired_assistant.get("content").and_then(Value::as_array) else {
        return false;
    };
    let requires_signature = !allow_absent_thinking
        || blocks.iter().any(|block| {
            matches!(
                block["type"].as_str(),
                Some("thinking" | "redacted_thinking")
            )
        });
    if requires_signature && !blocks.iter().any(anthropic_history_thinking_is_signed) {
        return false;
    }

    let paired_tool_use_ids = anthropic_message_block_ids(paired_assistant, "tool_use", "id");
    let unique_tool_uses: HashSet<&str> = paired_tool_use_ids.iter().copied().collect();
    let unique_tool_results: HashSet<&str> = tool_result_ids.iter().copied().collect();
    paired_tool_use_ids.iter().all(|id| !id.is_empty())
        && unique_tool_uses.len() == paired_tool_use_ids.len()
        && unique_tool_results.len() == tool_result_ids.len()
        && unique_tool_uses == unique_tool_results
}

fn anthropic_history_thinking_is_signed(block: &Value) -> bool {
    match block.get("type").and_then(Value::as_str) {
        Some("thinking") => block
            .get("signature")
            .and_then(Value::as_str)
            .is_some_and(|signature| !signature.trim().is_empty()),
        Some("redacted_thinking") => block
            .get("data")
            .and_then(Value::as_str)
            .is_some_and(|data| !data.trim().is_empty()),
        _ => false,
    }
}

fn order_anthropic_tool_results_first(messages: &mut [Value]) {
    for message in messages {
        if message.get("role").and_then(Value::as_str) != Some("user") {
            continue;
        }
        let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        content
            .sort_by_key(|block| block.get("type").and_then(Value::as_str) != Some("tool_result"));
    }
}

fn ensure_leading_anthropic_user_message(messages: &mut Vec<Value>) {
    if messages
        .first()
        .and_then(|message| message.get("role"))
        .and_then(Value::as_str)
        != Some("user")
    {
        messages.insert(
            0,
            json!({
                "role": "user",
                "content": [{"type": "text", "text": "(continuing the conversation)"}]
            }),
        );
    }
}

fn anthropic_tool_result_content(output: &Value) -> Value {
    let Some(extraction) = extract_tool_media(output, ToolMediaScope::AnthropicNative) else {
        return match output {
            Value::String(_) | Value::Array(_) => output.clone(),
            Value::Null => json!(""),
            other => json!(other.to_string()),
        };
    };
    let mut content = vec![json!({
        "type": "text",
        "text": sanitized_tool_text(&extraction.sanitized)
    })];
    content.extend(
        extraction
            .media
            .iter()
            .filter_map(ToolMediaPart::to_anthropic_block),
    );
    Value::Array(content)
}

fn anthropic_tool_result_block(
    tool_use_id: &str,
    output: &Value,
    is_error: Option<&Value>,
) -> Value {
    let cache_control = match output {
        Value::Array(parts) => parts
            .iter()
            .find_map(|part| part.get("cache_control"))
            .cloned(),
        Value::Object(object) => object.get("cache_control").cloned(),
        _ => None,
    };
    let mut content = anthropic_tool_result_content(output);
    if let Value::Array(parts) = &mut content {
        for part in parts {
            if let Some(object) = part.as_object_mut() {
                object.remove("cache_control");
            }
        }
    }
    let mut block = json!({
        "type": "tool_result",
        "tool_use_id": tool_use_id,
        "content": content
    });
    if let Some(cache_control) = cache_control.filter(Value::is_object) {
        block["cache_control"] = cache_control;
    }
    if let Some(is_error) = is_error {
        block["is_error"] = is_error.clone();
    }
    block
}

fn gemini_contents_to_anthropic(contents: &[Value]) -> Result<Vec<Value>, TransformError> {
    let tool_ids = gemini_history_tool_ids(contents)?;
    Ok(contents
        .iter()
        .enumerate()
        .map(|(content_index, content)| {
            let role = match content.get("role").and_then(Value::as_str) {
                Some("model") => "assistant",
                _ => "user",
            };
            let parts = content
                .get("parts")
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .enumerate()
                        .map(|(part_index, part)| {
                            let key = (content_index, part_index);
                            let tool_use_id = tool_ids
                                .calls
                                .get(&key)
                                .or_else(|| tool_ids.responses.get(&key))
                                .map(String::as_str);
                            gemini_part_to_anthropic(part, tool_use_id)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            json!({"role": role, "content": parts})
        })
        .collect())
}

fn anthropic_system_to_openai_chat(system: Option<&Value>) -> Option<Value> {
    match system? {
        Value::String(text) => Some(json!({"role": "system", "content": text})),
        Value::Array(blocks) => {
            let content = blocks
                .iter()
                .filter(|block| anthropic_text_from_block(block).is_some())
                .map(anthropic_block_to_openai_chat_content)
                .collect::<Vec<_>>();
            (!content.is_empty()).then(|| json!({"role": "system", "content": content}))
        }
        _ => None,
    }
}

fn anthropic_system_to_openai_instructions(system: Option<&Value>) -> Option<String> {
    let instructions = match system? {
        Value::String(text) => {
            if is_anthropic_billing_metadata_block(text) {
                String::new()
            } else {
                text.to_string()
            }
        }
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(anthropic_text_from_block)
            .filter(|text| !is_anthropic_billing_metadata_block(text))
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => return None,
    };
    (!instructions.is_empty()).then_some(instructions)
}

fn anthropic_system_to_openai_responses(system: Option<&Value>) -> Option<Value> {
    match system? {
        Value::String(text) => Some(json!({"role": "system", "content": text})),
        Value::Array(blocks) => {
            let content = blocks
                .iter()
                .filter(|block| anthropic_text_from_block(block).is_some())
                .map(|block| anthropic_block_to_openai_response_content("system", block))
                .collect::<Vec<_>>();
            (!content.is_empty()).then(|| json!({"role": "system", "content": content}))
        }
        _ => None,
    }
}

fn is_anthropic_billing_metadata_block(text: &str) -> bool {
    let text = text.trim();
    text.starts_with(ANTHROPIC_BILLING_HEADER_PREFIX)
        && !text.contains('\n')
        && !text.contains('\r')
}

fn anthropic_system_to_gemini(system: Option<&Value>) -> Option<Value> {
    let parts: Vec<Value> = match system? {
        Value::String(text) => (!is_anthropic_billing_metadata_block(text))
            .then(|| json!({"text": text}))
            .into_iter()
            .collect(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| {
                anthropic_text_from_block(block)
                    .is_some_and(|text| !is_anthropic_billing_metadata_block(text))
            })
            .map(anthropic_block_to_gemini_part)
            .collect(),
        _ => return None,
    };
    (!parts.is_empty()).then(|| json!({"parts": parts}))
}

fn apply_anthropic_request_controls_to_openai_chat(input: &Value, output: &mut Map<String, Value>) {
    copy_value(input, output, "max_tokens");
    copy_value(input, output, "temperature");
    copy_value(input, output, "top_p");
    if let Some(stop) = input.get("stop_sequences") {
        output.insert("stop".to_string(), stop.clone());
    }
    if let Some(tool_choice) = anthropic_tool_choice_to_openai_chat(input.get("tool_choice")) {
        output.insert("tool_choice".to_string(), tool_choice);
    }
    apply_anthropic_parallel_tool_control(input.get("tool_choice"), output);
}

fn apply_anthropic_request_controls_to_openai_responses(
    input: &Value,
    output: &mut Map<String, Value>,
) {
    if let Some(max_tokens) = input.get("max_tokens") {
        output.insert("max_output_tokens".to_string(), max_tokens.clone());
    }
    copy_value(input, output, "temperature");
    copy_value(input, output, "top_p");
    if let Some(stop) = input.get("stop_sequences") {
        output.insert("stop".to_string(), stop.clone());
    }
    if let Some(tool_choice) = anthropic_tool_choice_to_openai_responses(input.get("tool_choice")) {
        output.insert("tool_choice".to_string(), tool_choice);
    }
    apply_anthropic_parallel_tool_control(input.get("tool_choice"), output);
}

fn apply_anthropic_parallel_tool_control(
    tool_choice: Option<&Value>,
    output: &mut Map<String, Value>,
) {
    if let Some(disabled) = tool_choice
        .and_then(|choice| choice.get("disable_parallel_tool_use"))
        .and_then(Value::as_bool)
    {
        output.insert("parallel_tool_calls".to_string(), Value::Bool(!disabled));
    }
}

fn anthropic_tool_choice_to_openai_chat(tool_choice: Option<&Value>) -> Option<Value> {
    let tool_choice = tool_choice?;
    match anthropic_tool_choice_type(tool_choice)? {
        "auto" => Some(json!("auto")),
        "any" => Some(json!("required")),
        "none" => Some(json!("none")),
        "tool" => anthropic_tool_choice_name(tool_choice).map(|name| {
            json!({
                "type": "function",
                "function": {"name": name}
            })
        }),
        _ => None,
    }
}

fn anthropic_tool_choice_to_openai_responses(tool_choice: Option<&Value>) -> Option<Value> {
    let tool_choice = tool_choice?;
    match anthropic_tool_choice_type(tool_choice)? {
        "auto" => Some(json!("auto")),
        "any" => Some(json!("required")),
        "none" => Some(json!("none")),
        "tool" => anthropic_tool_choice_name(tool_choice)
            .map(|name| json!({"type": "function", "name": name})),
        _ => None,
    }
}

fn anthropic_tool_choice_to_gemini(tool_choice: Option<&Value>) -> Option<Value> {
    let tool_choice = tool_choice?;
    let choice_type = anthropic_tool_choice_type(tool_choice)?;
    let mode = match choice_type {
        "auto" => "AUTO",
        "any" | "tool" => "ANY",
        "none" => "NONE",
        _ => return None,
    };
    let mut function_calling = Map::new();
    function_calling.insert("mode".to_string(), json!(mode));
    if choice_type == "tool" {
        let name = anthropic_tool_choice_name(tool_choice)?;
        function_calling.insert("allowedFunctionNames".to_string(), json!([name]));
    }
    Some(json!({
        "functionCallingConfig": Value::Object(function_calling)
    }))
}

fn anthropic_tool_choice_type(tool_choice: &Value) -> Option<&str> {
    tool_choice
        .as_str()
        .or_else(|| tool_choice.get("type").and_then(Value::as_str))
}

fn anthropic_tool_choice_name(tool_choice: &Value) -> Option<&str> {
    tool_choice
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

fn gemini_function_calling_config(input: &Value) -> Option<&Map<String, Value>> {
    input
        .get("toolConfig")
        .or_else(|| input.get("tool_config"))
        .and_then(|config| {
            config
                .get("functionCallingConfig")
                .or_else(|| config.get("function_calling_config"))
        })
        .and_then(Value::as_object)
}

fn gemini_allowed_function_names(
    function_calling_config: Option<&Map<String, Value>>,
) -> Option<BTreeSet<String>> {
    function_calling_config
        .and_then(|config| {
            config
                .get("allowedFunctionNames")
                .or_else(|| config.get("allowed_function_names"))
        })
        .and_then(Value::as_array)
        .map(|allowed_function_names| {
            allowed_function_names
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        })
}

fn gemini_tool_choice_to_anthropic(
    function_calling_config: Option<&Map<String, Value>>,
    allowed_function_names: &BTreeSet<String>,
) -> Option<Value> {
    let mode = gemini_function_calling_mode(function_calling_config)?;
    match mode.as_str() {
        "AUTO" | "VALIDATED" => Some(json!({"type": "auto"})),
        "ANY" | "FORCED" | "REQUIRED" => {
            if allowed_function_names.len() == 1 {
                Some(json!({
                    "type": "tool",
                    "name": allowed_function_names
                        .iter()
                        .next()
                        .expect("one allowed function name exists")
                }))
            } else {
                Some(json!({"type": "any"}))
            }
        }
        "NONE" => Some(json!({"type": "none"})),
        _ => None,
    }
}

fn gemini_function_calling_mode(
    function_calling_config: Option<&Map<String, Value>>,
) -> Option<String> {
    let config = function_calling_config?;
    Some(
        config
            .get("mode")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("AUTO")
            .to_ascii_uppercase(),
    )
}

fn gemini_requires_tool_call(function_calling_config: Option<&Map<String, Value>>) -> bool {
    matches!(
        gemini_function_calling_mode(function_calling_config).as_deref(),
        Some("ANY" | "FORCED" | "REQUIRED")
    )
}

fn apply_gemini_request_controls_to_anthropic(input: &Value, output: &mut Map<String, Value>) {
    let generation_config = input
        .get("generationConfig")
        .or_else(|| input.get("generation_config"))
        .and_then(Value::as_object);
    let max_tokens = generation_config
        .and_then(|config| {
            config
                .get("maxOutputTokens")
                .or_else(|| config.get("max_output_tokens"))
        })
        .and_then(Value::as_u64)
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS);
    output.insert("max_tokens".to_string(), json!(max_tokens));

    let Some(generation_config) = generation_config else {
        return;
    };
    for (gemini_key, gemini_alias, anthropic_key) in [
        ("temperature", "temperature", "temperature"),
        ("topP", "top_p", "top_p"),
        ("topK", "top_k", "top_k"),
        ("stopSequences", "stop_sequences", "stop_sequences"),
    ] {
        if let Some(value) = generation_config
            .get(gemini_key)
            .or_else(|| generation_config.get(gemini_alias))
        {
            output.insert(anthropic_key.to_string(), value.clone());
        }
    }
}

fn apply_anthropic_request_controls_to_gemini(
    input: &Value,
    generation_config: &mut Map<String, Value>,
) {
    if let Some(value) = input.get("max_tokens") {
        generation_config.insert("maxOutputTokens".to_string(), value.clone());
    }
    if let Some(value) = input.get("temperature") {
        generation_config.insert("temperature".to_string(), value.clone());
    }
    if let Some(value) = input.get("top_p") {
        generation_config.insert("topP".to_string(), value.clone());
    }
    if let Some(value) = input.get("top_k") {
        generation_config.insert("topK".to_string(), value.clone());
    }
    if let Some(value) = input.get("stop_sequences") {
        generation_config.insert("stopSequences".to_string(), value.clone());
    }
    if let Some(thinking_config) = anthropic_thinking_to_gemini(input) {
        generation_config.insert("thinkingConfig".to_string(), thinking_config);
    }
}

fn anthropic_thinking_to_gemini(input: &Value) -> Option<Value> {
    let thinking = input.get("thinking").and_then(Value::as_object);
    let effort = thinking
        .and_then(|thinking| thinking.get("effort"))
        .or_else(|| input.pointer("/output_config/effort"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|effort| !effort.is_empty());
    if thinking.is_none() && effort.is_none() {
        return None;
    }

    let disabled = thinking
        .and_then(|thinking| thinking.get("type"))
        .and_then(Value::as_str)
        .is_some_and(|thinking_type| thinking_type == "disabled");
    if disabled {
        return Some(json!({"includeThoughts": false, "thinkingBudget": 0}));
    }

    let mut output = Map::new();
    output.insert("includeThoughts".to_string(), Value::Bool(true));
    if let Some(budget) = thinking.and_then(|thinking| thinking.get("budget_tokens")) {
        output.insert("thinkingBudget".to_string(), budget.clone());
    } else if let Some(effort) = effort {
        output.insert("thinkingLevel".to_string(), json!(effort));
    }
    Some(Value::Object(output))
}

pub(super) fn plain_anthropic_thinking(block: &Value) -> Option<&str> {
    if block
        .get("signature")
        .is_some_and(|signature| signature.as_str() != Some(""))
    {
        return None;
    }
    block.get("thinking").and_then(Value::as_str)
}

fn anthropic_message_to_openai_chat(message: &Value, history: AnthropicChatHistory) -> Vec<Value> {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    let mut messages = Vec::new();
    let mut content_items = Vec::new();
    let mut tool_calls = Vec::new();
    let mut pending_media = Vec::new();
    let mut thinking = String::new();

    for block in anthropic_content_blocks(message) {
        match block.get("type").and_then(Value::as_str) {
            Some("tool_use") => tool_calls.push(anthropic_tool_use_to_openai(block)),
            Some("tool_result") => {
                let call_id = block
                    .get("tool_use_id")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let output = block
                    .get("content")
                    .cloned()
                    .unwrap_or(Value::String(String::new()));
                let extraction = extract_tool_media(&output, ToolMediaScope::ChatNative);
                let content = extraction
                    .as_ref()
                    .map(|value| json!(sanitized_tool_text(&value.sanitized)))
                    .unwrap_or(output);
                let content =
                    if history != AnthropicChatHistory::Standard && block["is_error"] == true {
                        // Chat's tool message has no failure flag. Preserve the
                        // status in the same text form used by Responses.
                        responses_tool_output_with_error(
                            Value::String(sanitized_tool_text(&content)),
                            block.get("is_error"),
                        )
                    } else {
                        content
                    };
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": content
                }));
                if let Some(extraction) = extraction {
                    queue_chat_media(&mut pending_media, call_id, &extraction.media);
                }
            }
            Some("thinking")
                if role == "assistant"
                    && history == AnthropicChatHistory::ToolResultsAndThinking =>
            {
                if let Some(text) = plain_anthropic_thinking(block) {
                    thinking.push_str(text);
                }
            }
            Some("thinking" | "redacted_thinking") => {}
            _ => content_items.push(anthropic_block_to_openai_chat_content(block)),
        }
    }

    if !content_items.is_empty() || !tool_calls.is_empty() || !thinking.is_empty() {
        let mut base = Map::new();
        base.insert(
            "role".to_string(),
            Value::String(if role == "assistant" {
                "assistant".to_string()
            } else {
                "user".to_string()
            }),
        );
        base.insert("content".to_string(), Value::Array(content_items));
        if !tool_calls.is_empty() {
            base.insert("tool_calls".to_string(), Value::Array(tool_calls));
        }
        if !thinking.is_empty() {
            base.insert("reasoning_content".to_string(), Value::String(thinking));
        }
        if history == AnthropicChatHistory::Standard {
            messages.insert(0, Value::Object(base));
        } else {
            // A Chat tool result must directly follow the assistant call,
            // even when a Claude user turn also carries a text block.
            messages.push(Value::Object(base));
        }
    }
    flush_chat_media(&mut messages, &mut pending_media);
    messages
}

fn anthropic_message_to_openai_response_items(message: &Value) -> Vec<Value> {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    let response_role = if role == "assistant" {
        "assistant"
    } else {
        "user"
    };
    let mut items = Vec::new();
    let mut content = Vec::new();
    let mut pending_media = Vec::new();
    let message_start = items.len();
    for block in anthropic_content_blocks(message) {
        match block.get("type").and_then(Value::as_str) {
            Some("tool_use") => {
                flush_response_message(&mut items, response_role, &mut content);
                flush_responses_tool_media(&mut items, &mut pending_media);
                items.push(anthropic_tool_use_to_openai_response(block));
            }
            Some("tool_result") => {
                flush_response_message(&mut items, response_role, &mut content);
                let call_id = block
                    .get("tool_use_id")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let output = block.get("content").cloned().unwrap_or(Value::Null);
                let extraction = extract_tool_media(&output, ToolMediaScope::ResponsesNative);
                let text = extraction
                    .as_ref()
                    .map(|value| sanitized_tool_text(&value.sanitized))
                    .unwrap_or_else(|| sanitized_tool_text(&output));
                let result = if output.is_null()
                    && block.get("is_error").and_then(Value::as_bool) == Some(true)
                {
                    Value::Null
                } else {
                    Value::String(text)
                };
                items.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": responses_tool_output_with_error(result, block.get("is_error"))
                }));
                if let Some(extraction) = extraction {
                    queue_responses_tool_media(&mut pending_media, call_id, &extraction.media);
                }
            }
            Some("thinking" | "redacted_thinking") => {
                flush_response_message(&mut items, response_role, &mut content);
                flush_responses_tool_media(&mut items, &mut pending_media);
                if let Some(item) = openai_reasoning_item_from_anthropic_block(block) {
                    items.push(item);
                } else {
                    let item_id = format!("rs_history_{}", items.len());
                    if let Some(item) =
                        responses_reasoning_item_from_anthropic_block(&item_id, block)
                    {
                        items.push(item);
                    }
                }
            }
            _ => {
                flush_responses_tool_media(&mut items, &mut pending_media);
                content.extend(anthropic_block_to_openai_response_contents(
                    response_role,
                    block,
                ));
            }
        }
    }
    flush_response_message(&mut items, response_role, &mut content);
    flush_responses_tool_media(&mut items, &mut pending_media);
    if response_role == "assistant" {
        remove_reasoning_without_generated_follower(&mut items, message_start);
    }
    items
}

fn remove_reasoning_without_generated_follower(items: &mut Vec<Value>, start: usize) {
    let mut has_generated_follower = false;
    for index in (start..items.len()).rev() {
        let item_type = items[index].get("type").and_then(Value::as_str);
        let assistant_message =
            items[index].get("role").and_then(Value::as_str) == Some("assistant");
        if item_type == Some("reasoning") {
            if !has_generated_follower {
                items.remove(index);
            }
        } else if matches!(
            item_type,
            Some("function_call" | "custom_tool_call" | "tool_search_call")
        ) || assistant_message
        {
            has_generated_follower = true;
        }
    }
}

fn flush_response_message(items: &mut Vec<Value>, role: &str, content: &mut Vec<Value>) {
    if !content.is_empty() {
        items.push(json!({"role": role, "content": std::mem::take(content)}));
    }
}

fn anthropic_tool_names(messages: &[Value]) -> BTreeMap<String, String> {
    messages
        .iter()
        .flat_map(anthropic_content_blocks)
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
        .filter_map(|block| {
            let id = block.get("id").and_then(Value::as_str)?.trim();
            let name = block.get("name").and_then(Value::as_str)?.trim();
            (!id.is_empty() && !name.is_empty()).then(|| (id.to_string(), name.to_string()))
        })
        .collect()
}

fn anthropic_message_to_gemini_content(
    message: &Value,
    gemini_three: bool,
    tool_names: &BTreeMap<String, String>,
) -> Value {
    let role = match message.get("role").and_then(Value::as_str) {
        Some("assistant") => "model",
        _ => "user",
    };
    let mut parts = Vec::new();
    for block in anthropic_content_blocks(message) {
        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
            parts.push(anthropic_block_to_gemini_part(block));
            continue;
        }
        let call_id = block
            .get("tool_use_id")
            .and_then(Value::as_str)
            .unwrap_or("tool");
        let name = tool_names
            .get(call_id)
            .map(String::as_str)
            .unwrap_or(call_id);
        let output = block.get("content").cloned().unwrap_or(Value::Null);
        let extraction = extract_tool_media(&output, ToolMediaScope::GeminiNative);
        let mut function_response = json!({
            "name": name,
            "id": call_id,
            "response": extraction
                .as_ref()
                .map(|value| value.sanitized.clone())
                .unwrap_or(output)
        });
        if let Some(is_error) = block.get("is_error") {
            function_response["isError"] = is_error.clone();
        }
        let media_parts = extraction
            .as_ref()
            .map(|value| {
                value
                    .media
                    .iter()
                    .filter_map(ToolMediaPart::to_gemini_part)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if gemini_three && !media_parts.is_empty() {
            function_response["parts"] = Value::Array(media_parts);
            parts.push(json!({"functionResponse": function_response}));
        } else {
            parts.push(json!({"functionResponse": function_response}));
            if !media_parts.is_empty() {
                parts.push(json!({
                    "text": format!("[tokenswitch-client: media output of tool call {call_id}]")
                }));
                parts.extend(media_parts);
            }
        }
    }
    json!({
        "role": role,
        "parts": parts
    })
}

fn openai_content_to_anthropic(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(text)) => vec![json!({"type": "text", "text": text})],
        Some(Value::Array(items)) => items.iter().map(openai_content_item_to_anthropic).collect(),
        Some(value) if !value.is_null() => vec![json!({"type": "text", "text": value.to_string()})],
        _ => Vec::new(),
    }
}

fn openai_content_item_to_anthropic(item: &Value) -> Value {
    match item.get("type").and_then(Value::as_str) {
        Some("text") | Some("input_text") | Some("output_text") => json!({
            "type": "text",
            "text": item.get("text").and_then(Value::as_str).unwrap_or_default()
        }),
        Some("refusal") => json!({
            "type": "text",
            "text": item.get("refusal").or_else(|| item.get("text")).and_then(Value::as_str).unwrap_or_default()
        }),
        Some("image_url") => image_url_to_anthropic(item.pointer("/image_url/url")),
        Some("input_image") => {
            image_url_to_anthropic(item.get("image_url").or_else(|| item.get("url")))
        }
        _ => item.clone(),
    }
}

fn openai_chat_response_content_to_anthropic(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(text)) if !text.is_empty() => {
            vec![json!({"type": "text", "text": text})]
        }
        Some(Value::Array(items)) => items.iter().map(openai_content_item_to_anthropic).collect(),
        _ => Vec::new(),
    }
}

fn openai_response_output_to_anthropic(item: &Value) -> Option<Value> {
    match item.get("type").and_then(Value::as_str) {
        Some("output_text") | Some("text") => {
            let mut block = json!({
                "type": "text",
                "text": item.get("text").and_then(Value::as_str).unwrap_or_default()
            });
            let citations = item
                .get("annotations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|annotation| {
                    annotation.get("type").and_then(Value::as_str) == Some("url_citation")
                })
                .map(openai_hosted_search_citation)
                .collect::<Vec<_>>();
            if !citations.is_empty() {
                block["citations"] = Value::Array(citations);
            }
            Some(block)
        }
        Some("refusal") => Some(json!({
            "type": "text",
            "text": item.get("refusal").or_else(|| item.get("text")).and_then(Value::as_str).unwrap_or_default()
        })),
        _ => None,
    }
}

fn openai_hosted_x_search(item: &Value) -> bool {
    item.get("name")
        .and_then(Value::as_str)
        .is_some_and(|name| name == "x_search" || name.starts_with("x_"))
}

fn openai_hosted_search_to_anthropic(item: &Value, name: &str) -> Vec<Value> {
    let raw_id = item
        .get("id")
        .or_else(|| item.get("call_id"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("search");
    let tool_use_id = if raw_id.starts_with("srvtoolu_") {
        raw_id.to_string()
    } else {
        format!("srvtoolu_{raw_id}")
    };
    let query = if name == "web_search" {
        item.pointer("/action/query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    } else {
        openai_hosted_search_query(item.get("input").cloned().unwrap_or(Value::Null))
    };
    vec![
        json!({
            "type": "server_tool_use",
            "id": tool_use_id,
            "name": name,
            "input": {"query": query}
        }),
        json!({
            "type": format!("{name}_tool_result"),
            "tool_use_id": tool_use_id,
            "content": []
        }),
    ]
}

fn openai_hosted_search_query(input: Value) -> String {
    let input = match input {
        Value::String(value) => {
            serde_json::from_str::<Value>(&value).unwrap_or_else(|_| Value::String(value))
        }
        value => value,
    };
    input
        .get("query")
        .and_then(Value::as_str)
        .or_else(|| input.as_str())
        .unwrap_or_default()
        .to_string()
}

fn openai_hosted_search_citation(annotation: &Value) -> Value {
    json!({
        "type": "web_search_result_location",
        "url": annotation.get("url").and_then(Value::as_str).unwrap_or_default(),
        "title": annotation.get("title").and_then(Value::as_str).unwrap_or_default(),
        "cited_text": annotation.get("text").and_then(Value::as_str).unwrap_or_default()
    })
}

fn image_url_to_anthropic(url: Option<&Value>) -> Value {
    let url = url.and_then(Value::as_str).unwrap_or_default();
    if let Some((media_type, data)) = parse_data_url(url) {
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": media_type,
                "data": data
            }
        })
    } else {
        json!({"type": "image", "source": {"type": "url", "url": url}})
    }
}

fn openai_tool_call_to_anthropic(tool_call: &Value) -> Value {
    let function = tool_call.get("function").unwrap_or(&Value::Null);
    let input = function
        .get("arguments")
        .and_then(Value::as_str)
        .and_then(|arguments| serde_json::from_str::<Value>(arguments).ok())
        .unwrap_or_else(|| {
            function
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}))
        });
    json!({
        "type": "tool_use",
        "id": tool_call.get("id").and_then(Value::as_str).unwrap_or("tool"),
        "name": function.get("name").and_then(Value::as_str).unwrap_or("tool"),
        "input": input
    })
}

fn openai_function_call_to_anthropic(item: &Value) -> Value {
    let item_type = item
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function_call");
    let input = if item_type == "custom_tool_call" {
        json!({"input": item.get("input").cloned().unwrap_or_else(|| json!(""))})
    } else if item_type == "tool_search_call" {
        item.get("arguments")
            .cloned()
            .or_else(|| item.get("query").map(|query| json!({"query": query})))
            .unwrap_or_else(|| json!({}))
    } else {
        item.get("arguments")
            .and_then(Value::as_str)
            .and_then(|arguments| serde_json::from_str::<Value>(arguments).ok())
            .unwrap_or_else(|| item.get("arguments").cloned().unwrap_or_else(|| json!({})))
    };
    let name = if item_type == "tool_search_call" {
        "tool_search"
    } else {
        item.get("name").and_then(Value::as_str).unwrap_or("tool")
    };
    json!({
        "type": "tool_use",
        "id": item.get("call_id").or_else(|| item.get("id")).and_then(Value::as_str).unwrap_or("tool"),
        "name": name,
        "input": input
    })
}

fn gemini_parts_to_anthropic(parts: &[Value], synthesize_missing_ids: bool) -> Vec<Value> {
    let mut used_ids = parts
        .iter()
        .filter_map(gemini_function_call)
        .filter_map(|function_call| function_call.get("id"))
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect::<HashSet<_>>();
    let mut next_synthetic_id = 0usize;
    parts
        .iter()
        .map(|part| {
            let synthetic_id = synthesize_missing_ids
                .then(|| gemini_function_call(part))
                .flatten()
                .filter(|function_call| {
                    function_call
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .is_none_or(str::is_empty)
                })
                .map(|_| loop {
                    let candidate = format!("gemini_call_{next_synthetic_id}");
                    next_synthetic_id = next_synthetic_id.saturating_add(1);
                    if used_ids.insert(candidate.clone()) {
                        break candidate;
                    }
                });
            gemini_part_to_anthropic(part, synthetic_id.as_deref())
        })
        .collect()
}

#[derive(Debug, Default)]
struct GeminiHistoryToolIds {
    calls: BTreeMap<(usize, usize), String>,
    responses: BTreeMap<(usize, usize), String>,
}

#[derive(Debug)]
struct PendingGeminiHistoryToolCall {
    key: (usize, usize),
    name: String,
    id: String,
    explicit_id: bool,
}

fn gemini_history_tool_ids(contents: &[Value]) -> Result<GeminiHistoryToolIds, TransformError> {
    let reserved_explicit_ids = contents
        .iter()
        .filter_map(|content| content.get("parts").and_then(Value::as_array))
        .flatten()
        .filter_map(|part| {
            gemini_function_call(part).or_else(|| {
                part.get("functionResponse")
                    .or_else(|| part.get("function_response"))
            })
        })
        .filter_map(gemini_explicit_function_id)
        .map(str::to_string)
        .collect::<HashSet<_>>();
    let mut assigned_call_ids = HashSet::new();
    let mut pending_calls = VecDeque::<PendingGeminiHistoryToolCall>::new();
    let mut tool_ids = GeminiHistoryToolIds::default();
    let mut next_synthetic_id = 0usize;

    for (content_index, content) in contents.iter().enumerate() {
        let Some(parts) = content.get("parts").and_then(Value::as_array) else {
            continue;
        };
        for (part_index, part) in parts.iter().enumerate() {
            let key = (content_index, part_index);
            if let Some(function_call) = gemini_function_call(part) {
                let explicit_id = gemini_explicit_function_id(function_call);
                let id = explicit_id.map(str::to_string).unwrap_or_else(|| loop {
                    let candidate = format!("gemini_call_{next_synthetic_id}");
                    next_synthetic_id = next_synthetic_id.saturating_add(1);
                    if !reserved_explicit_ids.contains(&candidate)
                        && !assigned_call_ids.contains(&candidate)
                    {
                        break candidate;
                    }
                });
                if !assigned_call_ids.insert(id.clone()) {
                    return Err(TransformError::new(format!(
                        "duplicate Gemini functionCall id `{id}` in contents[{content_index}]"
                    )));
                }
                tool_ids.calls.insert(key, id.clone());
                pending_calls.push_back(PendingGeminiHistoryToolCall {
                    key,
                    name: gemini_function_name(function_call)
                        .unwrap_or("tool")
                        .to_string(),
                    id,
                    explicit_id: explicit_id.is_some(),
                });
            }
            if let Some(function_response) = part
                .get("functionResponse")
                .or_else(|| part.get("function_response"))
            {
                let response_id = gemini_explicit_function_id(function_response);
                let response_name = gemini_function_name(function_response).unwrap_or("tool");
                let matching_index = response_id
                    .and_then(|response_id| {
                        pending_calls
                            .iter()
                            .position(|pending| pending.id == response_id)
                    })
                    .or_else(|| {
                        response_id
                            .filter(|response_id| !assigned_call_ids.contains(*response_id))
                            .and_then(|_| {
                                pending_calls.iter().position(|pending| {
                                    !pending.explicit_id && pending.name == response_name
                                })
                            })
                    })
                    .or_else(|| {
                        response_id.is_none().then(|| {
                            pending_calls
                                .iter()
                                .position(|pending| pending.name == response_name)
                        })?
                    });
                let Some(matching_index) = matching_index else {
                    return Err(TransformError::new(format!(
                        "Gemini functionResponse `{response_name}` in contents[{content_index}] does not match a preceding functionCall"
                    )));
                };
                let mut pending = pending_calls
                    .remove(matching_index)
                    .expect("matching pending Gemini function call exists");
                if gemini_function_name(function_response).is_some_and(|name| name != pending.name)
                {
                    return Err(TransformError::new(format!(
                        "Gemini functionResponse name `{response_name}` does not match functionCall name `{}`",
                        pending.name
                    )));
                }
                if let Some(response_id) = response_id.filter(|id| *id != pending.id) {
                    if pending.explicit_id || assigned_call_ids.contains(response_id) {
                        return Err(TransformError::new(format!(
                            "Gemini functionResponse id `{response_id}` does not match its preceding functionCall"
                        )));
                    }
                    assigned_call_ids.remove(&pending.id);
                    assigned_call_ids.insert(response_id.to_string());
                    pending.id = response_id.to_string();
                    tool_ids.calls.insert(pending.key, pending.id.clone());
                }
                tool_ids.responses.insert(key, pending.id);
            }
        }
    }
    Ok(tool_ids)
}

fn gemini_function_call(part: &Value) -> Option<&Value> {
    part.get("functionCall")
        .or_else(|| part.get("function_call"))
}

fn gemini_explicit_function_id(function: &Value) -> Option<&str> {
    function
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

fn gemini_function_name(function: &Value) -> Option<&str> {
    function
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

fn gemini_function_identifier(function: &Value) -> &str {
    gemini_explicit_function_id(function)
        .or_else(|| gemini_function_name(function))
        .unwrap_or("tool")
}

fn gemini_part_to_anthropic(part: &Value, tool_use_id_override: Option<&str>) -> Value {
    if part.get("thought").and_then(Value::as_bool) == Some(true) {
        let mut block = json!({
            "type": "thinking",
            "thinking": part.get("text").and_then(Value::as_str).unwrap_or_default()
        });
        copy_gemini_thought_signature(part, &mut block);
        return block;
    }
    if let Some(text) = part.get("text").and_then(Value::as_str) {
        return json!({"type": "text", "text": text});
    }
    if part.get("inlineData").is_some()
        || part.get("inline_data").is_some()
        || part.get("fileData").is_some()
        || part.get("file_data").is_some()
    {
        if let Some(block) =
            extract_tool_media(part, ToolMediaScope::AnthropicNative).and_then(|value| {
                value
                    .media
                    .first()
                    .and_then(ToolMediaPart::to_anthropic_block)
            })
        {
            return block;
        }
    }
    if let Some(function_call) = gemini_function_call(part) {
        let id = function_call
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .or(tool_use_id_override)
            .unwrap_or_else(|| gemini_function_identifier(function_call));
        let mut block = json!({
            "type": "tool_use",
            "id": id,
            "name": function_call.get("name").and_then(Value::as_str).unwrap_or("tool"),
            "input": function_call
                .get("args")
                .or_else(|| function_call.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}))
        });
        copy_gemini_thought_signature(part, &mut block);
        return block;
    }
    if let Some(function_response) = part
        .get("functionResponse")
        .or_else(|| part.get("function_response"))
    {
        return gemini_function_response_to_anthropic(function_response, tool_use_id_override);
    }
    part.clone()
}

fn copy_gemini_thought_signature(part: &Value, block: &mut Value) {
    if let Some(signature) = gemini_thought_signature(part) {
        block["signature"] = Value::String(signature.to_string());
    }
}

fn gemini_thought_signature(part: &Value) -> Option<&str> {
    part.get("thoughtSignature")
        .or_else(|| part.get("thought_signature"))
        .and_then(Value::as_str)
        .filter(|signature| !signature.is_empty())
}

fn gemini_function_response_to_anthropic(
    function_response: &Value,
    tool_use_id_override: Option<&str>,
) -> Value {
    let output = function_response
        .get("response")
        .cloned()
        .unwrap_or(Value::Null);
    let output_extraction = extract_tool_media(&output, ToolMediaScope::AnthropicNative);
    let parts = function_response
        .get("parts")
        .cloned()
        .unwrap_or(Value::Null);
    let parts_extraction = extract_tool_media(&parts, ToolMediaScope::AnthropicNative);
    let mut media = Vec::new();
    let mut content = Vec::new();
    if let Some(extraction) = output_extraction {
        content.push(json!({
            "type": "text",
            "text": sanitized_tool_text(&extraction.sanitized)
        }));
        media.extend(extraction.media);
    } else if !output.is_null() {
        content.push(json!({
            "type": "text",
            "text": sanitized_tool_text(&output)
        }));
    }
    if let Some(extraction) = parts_extraction {
        if extraction.sanitized != Value::Null {
            content.push(json!({
                "type": "text",
                "text": sanitized_tool_text(&extraction.sanitized)
            }));
        }
        media.extend(extraction.media);
    } else if let Some(parts) = parts.as_array().filter(|parts| !parts.is_empty()) {
        content.push(json!({
            "type": "text",
            "text": serde_json::to_string(parts).unwrap_or_default()
        }));
    }
    content.extend(media.iter().filter_map(ToolMediaPart::to_anthropic_block));
    let mut block = json!({
        "type": "tool_result",
        "tool_use_id": tool_use_id_override
            .unwrap_or_else(|| gemini_function_identifier(function_response)),
        "content": content
    });
    if let Some(is_error) = function_response
        .get("isError")
        .or_else(|| function_response.get("is_error"))
    {
        block["is_error"] = is_error.clone();
    }
    block
}

fn anthropic_block_to_openai_chat_content(block: &Value) -> Value {
    match block.get("type").and_then(Value::as_str) {
        Some("image") => anthropic_image_to_openai_chat(block),
        _ => {
            let mut output = json!({
                "type": "text",
                "text": anthropic_text_from_block(block).unwrap_or_default()
            });
            copy_cache_control(block, &mut output);
            output
        }
    }
}

// Reuse the same typed media parser as tool results. Never traverse arbitrary
// user JSON here: only Anthropic-owned document/source positions are expanded.
fn anthropic_block_to_openai_response_contents(role: &str, block: &Value) -> Vec<Value> {
    if let Some(part) =
        super::tool_media::media_part(block).and_then(|media| media.to_responses_part())
    {
        return vec![part];
    }
    if block.get("type").and_then(Value::as_str) == Some("document") {
        match block.pointer("/source/type").and_then(Value::as_str) {
            Some("text") => {
                return vec![json!({"type": responses_text_part_type(role),
                    "text": block.pointer("/source/data").and_then(Value::as_str).unwrap_or_default()})];
            }
            Some("content") => {
                return block
                    .pointer("/source/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .flat_map(|part| anthropic_block_to_openai_response_contents(role, part))
                    .collect();
            }
            _ => {}
        }
    }
    vec![json!({"type": responses_text_part_type(role),
        "text": anthropic_text_from_block(block).unwrap_or_default()})]
}

fn anthropic_block_to_openai_response_content(role: &str, block: &Value) -> Value {
    anthropic_block_to_openai_response_contents(role, block)
        .into_iter()
        .next()
        .unwrap_or_else(|| json!({"type": responses_text_part_type(role), "text": ""}))
}

fn anthropic_block_to_gemini_part(block: &Value) -> Value {
    match block.get("type").and_then(Value::as_str) {
        Some("image") => json!({
            "inlineData": {
                "mimeType": block.pointer("/source/media_type").and_then(Value::as_str).unwrap_or("application/octet-stream"),
                "data": block.pointer("/source/data").and_then(Value::as_str).unwrap_or_default()
            }
        }),
        Some("thinking") => {
            let mut part = json!({
                "text": block.get("thinking").and_then(Value::as_str).unwrap_or_default(),
                "thought": true
            });
            copy_anthropic_signature(block, &mut part);
            part
        }
        Some("tool_use") => {
            let mut function_call = json!({
                "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                "args": block.get("input").cloned().unwrap_or_else(|| json!({}))
            });
            if let Some(id) = block
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
            {
                function_call["id"] = Value::String(id.to_string());
            }
            let mut part = json!({"functionCall": function_call});
            copy_anthropic_signature(block, &mut part);
            part
        }
        Some("tool_result") => json!({
            "functionResponse": {
                "name": block.get("tool_use_id").and_then(Value::as_str).unwrap_or("tool"),
                "id": block.get("tool_use_id").and_then(Value::as_str).unwrap_or("tool"),
                "response": block.get("content").cloned().unwrap_or(Value::Null)
            }
        }),
        _ => {
            let mut output = json!({"text": anthropic_text_from_block(block).unwrap_or_default()});
            copy_cache_control(block, &mut output);
            output
        }
    }
}

fn copy_anthropic_signature(block: &Value, part: &mut Value) {
    if let Some(signature) = block
        .get("signature")
        .and_then(Value::as_str)
        .filter(|signature| !signature.is_empty())
    {
        part["thoughtSignature"] = Value::String(signature.to_string());
    }
}

fn anthropic_tool_use_to_openai(block: &Value) -> Value {
    json!({
        "id": block.get("id").and_then(Value::as_str).unwrap_or("tool"),
        "type": "function",
        "function": {
            "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
            "arguments": block.get("input").cloned().unwrap_or_else(|| json!({})).to_string()
        }
    })
}

fn anthropic_tool_use_to_openai_response(block: &Value) -> Value {
    json!({
        "type": "function_call",
        "call_id": block.get("id").and_then(Value::as_str).unwrap_or("tool"),
        "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
        "arguments": block.get("input").cloned().unwrap_or_else(|| json!({})).to_string()
    })
}

fn anthropic_tool_use_to_openai_response_with_custom_tools(
    block: &Value,
    custom_tool_names: &BTreeSet<String>,
) -> Value {
    let tool_context = ResponsesToolContext::from_custom_tool_names(custom_tool_names);
    anthropic_tool_use_to_openai_response_with_tool_context(block, &tool_context)
}

fn anthropic_tool_use_to_openai_response_with_tool_context(
    block: &Value,
    tool_context: &ResponsesToolContext,
) -> Value {
    let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
    let call_id = block.get("id").and_then(Value::as_str).unwrap_or("tool");
    let arguments = block
        .get("input")
        .cloned()
        .unwrap_or_else(|| json!({}))
        .to_string();
    let item_id = tool_context.response_item_id(call_id, name);
    tool_context.response_item(&item_id, "completed", call_id, name, &arguments)
}

fn anthropic_image_to_openai_chat(block: &Value) -> Value {
    super::tool_media::media_part(block)
        .and_then(|media| media.to_chat_part())
        .unwrap_or_else(|| json!({"type": "text", "text": ""}))
}

fn openai_tools_to_anthropic(tools: Option<&Value>) -> Option<Value> {
    let tools = tools?.as_array()?;
    Some(Value::Array(
        tools.iter().filter_map(openai_tool_to_anthropic).collect(),
    ))
}

fn openai_response_tools_to_anthropic(
    input: &Value,
    tool_context: &ResponsesToolContext,
) -> Result<Option<Value>, TransformError> {
    let Some(chat_tools) = openai_response_tools_to_chat(input, tool_context)? else {
        return Ok(None);
    };
    let tools = chat_tools
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(openai_tool_to_anthropic)
        .collect::<Vec<_>>();
    Ok((!tools.is_empty()).then_some(Value::Array(tools)))
}

fn apply_openai_request_controls_to_anthropic(
    input: &Value,
    output: &mut Map<String, Value>,
    max_token_keys: &[&str],
) {
    let max_tokens = max_token_keys
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_u64))
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS);
    output.insert("max_tokens".to_string(), json!(max_tokens));

    copy_value(input, output, "temperature");
    copy_value(input, output, "top_p");
    if let Some(stop_sequences) = openai_stop_sequences(input.get("stop")) {
        output.insert("stop_sequences".to_string(), stop_sequences);
    }
}

fn openai_stop_sequences(stop: Option<&Value>) -> Option<Value> {
    match stop? {
        Value::String(stop) if !stop.is_empty() => Some(json!([stop])),
        Value::Array(stops) => {
            let stops = stops
                .iter()
                .filter_map(Value::as_str)
                .filter(|stop| !stop.is_empty())
                .map(|stop| Value::String(stop.to_string()))
                .collect::<Vec<_>>();
            (!stops.is_empty()).then_some(Value::Array(stops))
        }
        _ => None,
    }
}

fn apply_openai_tool_controls_to_anthropic(
    input: &Value,
    output: &mut Map<String, Value>,
    tool_context: Option<&ResponsesToolContext>,
) -> Result<(), TransformError> {
    let has_tools = output
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| !tools.is_empty());
    if !has_tools {
        return Ok(());
    }

    if let Some(tool_choice) = input
        .get("tool_choice")
        .map(|choice| openai_tool_choice_to_anthropic(choice, tool_context))
        .transpose()?
        .flatten()
    {
        let forced = matches!(
            tool_choice.get("type").and_then(Value::as_str),
            Some("any" | "tool")
        );
        let thinking_enabled = matches!(
            output
                .get("thinking")
                .and_then(|thinking| thinking.get("type"))
                .and_then(Value::as_str),
            Some("enabled" | "adaptive")
        );
        if forced && thinking_enabled {
            let model = output
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if super::thinking::thinking_cannot_be_disabled(model) {
                return Err(TransformError::new(
                    "anthropic model requires adaptive thinking and cannot honor a forced tool_choice",
                ));
            }
            output.insert("thinking".to_string(), json!({"type": "disabled"}));
            output.remove("output_config");
            copy_value(input, output, "temperature");
            copy_value(input, output, "top_p");
        }
        output.insert("tool_choice".to_string(), tool_choice);
    }
    if input.get("parallel_tool_calls").and_then(Value::as_bool) == Some(false) {
        let tool_choice = output
            .entry("tool_choice".to_string())
            .or_insert_with(|| json!({"type": "auto"}));
        if let Some(tool_choice) = tool_choice.as_object_mut() {
            tool_choice.insert("disable_parallel_tool_use".to_string(), Value::Bool(true));
        }
    }
    Ok(())
}

fn openai_tool_choice_to_anthropic(
    tool_choice: &Value,
    tool_context: Option<&ResponsesToolContext>,
) -> Result<Option<Value>, TransformError> {
    if let Some(context) = tool_context {
        if let Some(name) = context.selected_chat_name(tool_choice)? {
            return Ok(Some(json!({"type":"tool","name":name})));
        }
    }
    Ok(match tool_choice {
        Value::String(choice) => match choice.as_str() {
            "auto" => Some(json!({"type": "auto"})),
            "required" => Some(json!({"type": "any"})),
            "none" => Some(json!({"type": "none"})),
            _ => None,
        },
        Value::Object(choice) => match choice.get("type").and_then(Value::as_str) {
            Some("auto" | "any" | "none") => Some(tool_choice.clone()),
            Some("required") => Some(json!({"type": "any"})),
            Some("function" | "custom") => choice
                .get("name")
                .or_else(|| {
                    choice
                        .get("function")
                        .and_then(|function| function.get("name"))
                })
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(|name| json!({"type": "tool", "name": name})),
            Some("tool_search") => Some(json!({"type": "tool", "name": "tool_search"})),
            Some("tool") => choice
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(|name| json!({"type": "tool", "name": name})),
            _ => None,
        },
        _ => None,
    })
}

fn openai_tool_to_anthropic(tool: &Value) -> Option<Value> {
    if tool.get("type").and_then(Value::as_str) == Some("custom") {
        let name = response_tool_name(tool)?;
        return Some(json!({
            "name": name,
            "description": tool.get("description").cloned().unwrap_or(Value::String(String::new())),
            "input_schema": {
                "type": "object",
                "properties": {"input": {"type": "string"}},
                "required": ["input"],
                "additionalProperties": false
            }
        }));
    }

    let function = match tool.get("function") {
        Some(function) => function,
        None if tool.get("type").and_then(Value::as_str) == Some("function") => tool,
        None => return None,
    };
    Some(json!({
        "name": function.get("name").and_then(Value::as_str).unwrap_or("tool"),
        "description": function.get("description").cloned().unwrap_or(Value::String(String::new())),
        "input_schema": normalize_function_parameters(function.get("parameters"))
    }))
}

fn gemini_tools_to_anthropic(
    tools: Option<&Value>,
    allowed_function_names: Option<&BTreeSet<String>>,
) -> Option<Value> {
    let tools = tools?.as_array()?;
    let mut output = Vec::new();
    for tool in tools {
        if let Some(declarations) = tool
            .get("functionDeclarations")
            .or_else(|| tool.get("function_declarations"))
            .and_then(Value::as_array)
        {
            for declaration in declarations {
                let name = declaration
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                if allowed_function_names.is_some_and(|allowed| !allowed.contains(name)) {
                    continue;
                }
                output.push(json!({
                    "name": name,
                    "description": declaration.get("description").cloned().unwrap_or(Value::String(String::new())),
                    "input_schema": normalize_function_parameters(declaration.get("parameters"))
                }));
            }
        }
    }
    Some(Value::Array(output))
}

fn anthropic_tools_to_openai_chat(tools: Option<&Value>) -> Option<Value> {
    let tools = tools?.as_array()?;
    Some(Value::Array(
        tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.get("name").and_then(Value::as_str).unwrap_or("tool"),
                        "description": tool.get("description").cloned().unwrap_or(Value::String(String::new())),
                        "parameters": normalize_function_parameters(tool.get("input_schema"))
                    }
                })
            })
            .collect(),
    ))
}

fn anthropic_tools_to_openai_responses(tools: Option<&Value>) -> Option<Value> {
    let tools = tools?.as_array()?;
    Some(Value::Array(
        tools
            .iter()
            .map(|tool| {
                if is_anthropic_web_search_tool(tool) {
                    return json!({"type": "web_search"});
                }
                let mut output = Map::new();
                output.insert("type".to_string(), json!("function"));
                output.insert(
                    "name".to_string(),
                    Value::String(
                        tool.get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_string(),
                    ),
                );
                output.insert(
                    "description".to_string(),
                    tool.get("description")
                        .cloned()
                        .unwrap_or(Value::String(String::new())),
                );
                output.insert(
                    "parameters".to_string(),
                    normalize_function_parameters(tool.get("input_schema")),
                );
                if let Some(strict) = tool.get("strict").and_then(Value::as_bool) {
                    output.insert("strict".to_string(), Value::Bool(strict));
                }
                Value::Object(output)
            })
            .collect(),
    ))
}

fn anthropic_tools_to_gemini(tools: Option<&Value>) -> Option<Value> {
    let tools = tools?.as_array()?;
    let has_web_search = tools.iter().any(is_anthropic_web_search_tool);
    let function_declarations = tools
        .iter()
        .filter(|tool| !is_anthropic_web_search_tool(tool))
        .map(|tool| {
            json!({
                "name": tool.get("name").and_then(Value::as_str).unwrap_or("tool"),
                "description": tool.get("description").cloned().unwrap_or(Value::String(String::new())),
                "parameters": normalize_gemini_function_parameters(tool.get("input_schema"))
            })
        })
        .collect::<Vec<_>>();
    let mut declarations = Vec::new();
    if !function_declarations.is_empty() {
        declarations.push(json!({"functionDeclarations": function_declarations}));
    }
    if has_web_search {
        declarations.push(json!({
            "googleSearch": {
                "enhancedContent": {"imageSearch": {"maxResultCount": 5}}
            }
        }));
    }
    (!declarations.is_empty()).then_some(Value::Array(declarations))
}

fn is_anthropic_web_search_tool(tool: &Value) -> bool {
    [tool.get("type"), tool.get("name")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .any(|value| value.starts_with("web_search") || value == "google_search")
}

fn apply_openai_reasoning_to_anthropic(
    input: &Value,
    output: &mut Map<String, Value>,
    thinking_history_is_valid: bool,
    preserve_effort: bool,
) -> Result<(), TransformError> {
    let reasoning_effort = input
        .pointer("/reasoning/effort")
        .and_then(Value::as_str)
        .or_else(|| input.get("reasoning_effort").and_then(Value::as_str));
    let model = output
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let max_tokens = output
        .get("max_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS);
    let adaptive_model = super::thinking::uses_adaptive_thinking(model);
    let adaptive_by_default = super::thinking::adaptive_thinking_is_default(model);
    let cannot_disable_thinking = super::thinking::thinking_cannot_be_disabled(model);
    let explicitly_disabled = reasoning_effort.is_some_and(reasoning_explicitly_disabled);
    let mapped_effort = if preserve_effort
        && reasoning_effort == Some("xhigh")
        && crate::domain::claude_models::claude_model_capability(model)
            .is_some_and(|capability| capability.effort_levels.contains(&"xhigh"))
    {
        Some("xhigh")
    } else {
        reasoning_effort.and_then(openai_effort_to_anthropic)
    };
    let adaptive_should_think = adaptive_model && (adaptive_by_default || mapped_effort.is_some());
    let mut thinking_enabled = false;

    if !thinking_history_is_valid {
        if cannot_disable_thinking {
            return Err(TransformError::new(
                "anthropic model requires thinking, but the tool history has no signed thinking block to replay",
            ));
        }
        if adaptive_should_think {
            output.insert("thinking".to_string(), json!({"type": "disabled"}));
        }
    } else if adaptive_should_think && (!explicitly_disabled || cannot_disable_thinking) {
        thinking_enabled = true;
        output.insert("thinking".to_string(), json!({"type": "adaptive"}));
        if let Some(effort) = mapped_effort {
            output.insert("output_config".to_string(), json!({"effort": effort}));
        } else if explicitly_disabled && cannot_disable_thinking {
            output.insert("output_config".to_string(), json!({"effort": "low"}));
        }
    } else if explicitly_disabled {
        output.insert("thinking".to_string(), json!({"type": "disabled"}));
    } else if let Some(mut budget_tokens) =
        reasoning_effort.and_then(openai_effort_to_thinking_budget)
    {
        budget_tokens = budget_tokens.min(max_tokens / 2);
        if budget_tokens >= 1024 {
            thinking_enabled = true;
            output.insert(
                "thinking".to_string(),
                json!({"type": "enabled", "budget_tokens": budget_tokens}),
            );
        }
    }

    if thinking_enabled {
        output.remove("temperature");
        output.remove("top_p");
    }
    Ok(())
}

fn openai_effort_to_thinking_budget(effort: &str) -> Option<u64> {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => Some(2048),
        "medium" => Some(8192),
        "high" => Some(16384),
        "xhigh" | "max" => Some(24576),
        _ => None,
    }
}

fn openai_effort_to_anthropic(effort: &str) -> Option<&'static str> {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "max" => Some("max"),
        _ => None,
    }
}

fn reasoning_explicitly_disabled(effort: &str) -> bool {
    matches!(
        effort.trim().to_ascii_lowercase().as_str(),
        "none" | "off" | "disabled"
    )
}

fn anthropic_reasoning_to_openai(input: &Value) -> Option<Value> {
    let explicit_effort = input
        .pointer("/output_config/effort")
        .and_then(Value::as_str)
        .or_else(|| {
            input
                .pointer("/metadata/geminiGenerationConfig/thinkingConfig/thinkingLevel")
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|effort| !effort.is_empty())
        .map(str::to_ascii_lowercase);
    if let Some(effort) = explicit_effort {
        return Some(json!({"effort": effort}));
    }
    anthropic_thinking_to_openai(input.get("thinking"))
}

fn anthropic_thinking_to_openai(thinking: Option<&Value>) -> Option<Value> {
    let thinking = thinking?;
    let mut output = Map::new();
    if let Some(effort) = thinking.get("effort").and_then(Value::as_str) {
        output.insert("effort".to_string(), Value::String(effort.to_string()));
    }
    if let Some(summary) = thinking.get("summary").and_then(Value::as_str) {
        output.insert("summary".to_string(), Value::String(summary.to_string()));
    }
    if output.is_empty() {
        output.insert("effort".to_string(), Value::String("medium".to_string()));
    }
    Some(Value::Object(output))
}

fn anthropic_content_blocks(message: &Value) -> Vec<&Value> {
    match message.get("content") {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(value) => vec![value],
        None => Vec::new(),
    }
}

fn anthropic_text_from_block(block: &Value) -> Option<&str> {
    block
        .as_str()
        .or_else(|| block.get("text").and_then(Value::as_str))
}

fn gemini_system_text(system: Option<&Value>) -> Option<String> {
    let parts = system?.get("parts")?.as_array()?;
    let text = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

fn collect_text_like(value: &Value, output: &mut Vec<String>) {
    match value {
        Value::String(text) => output.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    output.push(text.to_string());
                }
            }
        }
        _ => {}
    }
}

fn text_from_value(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        value => Some(value.to_string()),
    }
}

fn parse_data_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let (media_type, data) = rest.split_once(";base64,")?;
    Some((media_type, data))
}

fn copy_string(input: &Value, output: &mut Map<String, Value>, key: &str) {
    if let Some(value) = input.get(key).and_then(Value::as_str) {
        output.insert(key.to_string(), Value::String(value.to_string()));
    }
}

fn copy_bool(input: &Value, output: &mut Map<String, Value>, key: &str) {
    if let Some(value) = input.get(key).and_then(Value::as_bool) {
        output.insert(key.to_string(), Value::Bool(value));
    }
}

fn copy_object(input: &Value, output: &mut Map<String, Value>, key: &str) {
    if let Some(value) = input.get(key).filter(|value| value.is_object()) {
        output.insert(key.to_string(), value.clone());
    }
}

fn copy_value(input: &Value, output: &mut Map<String, Value>, key: &str) {
    if let Some(value) = input.get(key) {
        output.insert(key.to_string(), value.clone());
    }
}

fn copy_cache_control(input: &Value, output: &mut Value) {
    if let Some(cache_control) = input.get("cache_control") {
        if let Some(object) = output.as_object_mut() {
            object.insert("cache_control".to_string(), cache_control.clone());
        }
    }
}

pub(super) fn openai_finish_reason_to_anthropic(reason: &str) -> &'static str {
    match reason {
        "tool_calls" | "function_call" => "tool_use",
        "length" => "max_tokens",
        "content_filter" => "refusal",
        _ => "end_turn",
    }
}

fn openai_response_to_anthropic_stop(response: &Value) -> &'static str {
    openai_response_to_anthropic_stop_with_tools(response, response_output_has_tool_calls(response))
}

pub(super) fn openai_response_to_anthropic_stop_with_tools(
    response: &Value,
    has_tool_calls: bool,
) -> &'static str {
    match (
        response.get("status").and_then(Value::as_str),
        response
            .pointer("/incomplete_details/reason")
            .and_then(Value::as_str),
    ) {
        (Some("incomplete"), Some("content_filter")) => "refusal",
        (Some("incomplete"), _) => "max_tokens",
        _ if response_output_has_refusal(response) => "refusal",
        _ if has_tool_calls => "tool_use",
        _ => "end_turn",
    }
}

fn openai_response_to_anthropic_stream_stop(response: &Value) -> &'static str {
    openai_response_to_anthropic_stop(response)
}

fn openai_finish_reason_to_gemini(reason: &str) -> &'static str {
    match reason {
        "length" => "MAX_TOKENS",
        "content_filter" => "SAFETY",
        _ => "STOP",
    }
}

fn openai_response_finish_reason_to_gemini(response: &Value) -> &'static str {
    match (
        response.get("status").and_then(Value::as_str),
        response
            .pointer("/incomplete_details/reason")
            .and_then(Value::as_str),
    ) {
        (Some("incomplete"), Some("content_filter")) => "SAFETY",
        (Some("incomplete"), _) => "MAX_TOKENS",
        _ if response_output_has_refusal(response) => "SAFETY",
        _ => "STOP",
    }
}

pub(super) fn gemini_finish_reason_to_anthropic(reason: Option<&str>) -> &'static str {
    match reason {
        Some("MAX_TOKENS") => "max_tokens",
        Some(reason) if super::gemini_semantics::is_content_filter(reason) => "refusal",
        Some("STOP") | None => "end_turn",
        _ => "stop_sequence",
    }
}

pub(super) fn anthropic_stop_reason_to_openai(reason: Option<&str>) -> &'static str {
    match reason {
        Some("tool_use") => "tool_calls",
        Some("max_tokens" | "model_context_window_exceeded") => "length",
        Some("refusal") => "content_filter",
        _ => "stop",
    }
}

/// `None` means completed; `Some(null)` is Anthropic's paused server-tool turn.
/// Responses has no corresponding incomplete reason for `pause_turn`.
pub(super) fn anthropic_responses_incomplete_details(reason: Option<&str>) -> Option<Value> {
    match reason {
        Some("refusal") => Some(json!({"reason": "content_filter"})),
        Some("max_tokens" | "model_context_window_exceeded") => {
            Some(json!({"reason": "max_output_tokens"}))
        }
        Some("pause_turn") => Some(Value::Null),
        _ => None,
    }
}

fn anthropic_stop_reason_to_gemini(reason: Option<&str>) -> &'static str {
    match reason {
        Some("max_tokens" | "model_context_window_exceeded") => "MAX_TOKENS",
        Some("refusal") => "SAFETY",
        _ => "STOP",
    }
}

fn openai_chat_tool_delta_to_anthropic_start(tool_call: &Value) -> StreamFrame {
    let index = tool_call.get("index").and_then(Value::as_u64).unwrap_or(0);
    StreamFrame::event(
        "content_block_start",
        json!({
            "type": "content_block_start",
            "index": index,
            "content_block": {
                "type": "tool_use",
                "id": tool_call.get("id").and_then(Value::as_str).unwrap_or("tool"),
                "name": tool_call.pointer("/function/name").and_then(Value::as_str).unwrap_or("tool"),
                "input": {}
            }
        }),
    )
}

fn gemini_function_call_to_anthropic_frames(
    part: &Value,
    function_call: &Value,
    index: u64,
) -> Vec<StreamFrame> {
    let mut content_block = json!({
        "type": "tool_use",
        "id": function_call.get("id").and_then(Value::as_str).unwrap_or("tool"),
        "name": function_call.get("name").and_then(Value::as_str).unwrap_or("tool"),
        "input": {}
    });
    copy_gemini_thought_signature(part, &mut content_block);
    let mut frames = vec![StreamFrame::event(
        "content_block_start",
        json!({
            "type": "content_block_start",
            "index": index,
            "content_block": content_block
        }),
    )];
    if let Some(args) = function_call
        .get("args")
        .or_else(|| function_call.get("arguments"))
    {
        if !args.is_null() {
            frames.push(StreamFrame::event(
                "content_block_delta",
                json!({
                    "type": "content_block_delta",
                    "index": index,
                    "delta": {
                        "type": "input_json_delta",
                        "partial_json": serde_json::to_string(args).unwrap_or_else(|_| "{}".to_string())
                    }
                }),
            ));
        }
    }
    frames
}

pub(super) fn anthropic_usage_from_openai_usage(usage: Option<&Value>) -> Value {
    let inclusive_input_tokens = usage_number(
        usage,
        &[
            &["prompt_tokens"],
            &["input_tokens"],
            &["total_prompt_tokens"],
        ],
    )
    .unwrap_or(0);
    let output_tokens =
        usage_number(usage, &[&["completion_tokens"], &["output_tokens"]]).unwrap_or(0);
    let cache_read = openai_chat_cache_read_tokens(usage);
    let cache_creation = openai_chat_cache_write_tokens(usage);
    let input_tokens = inclusive_input_tokens
        .saturating_sub(cache_read.unwrap_or(0))
        .saturating_sub(cache_creation.unwrap_or(0));
    let mut output = Map::new();
    output.insert("input_tokens".to_string(), json!(input_tokens));
    output.insert("output_tokens".to_string(), json!(output_tokens));
    if let Some(cache_read) = cache_read {
        output.insert("cache_read_input_tokens".to_string(), json!(cache_read));
    }
    if let Some(cache_creation) = cache_creation {
        output.insert(
            "cache_creation_input_tokens".to_string(),
            json!(cache_creation),
        );
    }
    if let Some(thinking) = nonnegative_integer_usage_number(
        usage,
        &[
            &["completion_tokens_details", "reasoning_tokens"],
            &["output_tokens_details", "reasoning_tokens"],
        ],
    )
    .filter(|thinking| *thinking <= output_tokens)
    {
        output.insert(
            "output_tokens_details".into(),
            json!({"thinking_tokens":thinking}),
        );
    }
    copy_provider_metering(usage, &mut output);
    Value::Object(output)
}

pub(super) fn anthropic_usage_from_gemini_usage(usage: Option<&Value>) -> Value {
    let inclusive_input_tokens =
        usage_number(usage, &[&["promptTokenCount"], &["prompt_token_count"]]).unwrap_or(0);
    let candidate_tokens = usage_number(
        usage,
        &[&["candidatesTokenCount"], &["candidates_token_count"]],
    );
    let thought_tokens = usage_number(usage, &[&["thoughtsTokenCount"], &["thoughts_token_count"]]);
    let output_tokens = if candidate_tokens.is_some() || thought_tokens.is_some() {
        candidate_tokens
            .unwrap_or(0)
            .saturating_add(thought_tokens.unwrap_or(0))
    } else {
        usage_number(usage, &[&["totalTokenCount"], &["total_token_count"]])
            .unwrap_or(inclusive_input_tokens)
            .saturating_sub(inclusive_input_tokens)
    };
    let cache_read = usage_number(
        usage,
        &[
            &["cachedContentTokenCount"],
            &["cached_content_token_count"],
        ],
    );
    let input_tokens = inclusive_input_tokens.saturating_sub(cache_read.unwrap_or(0));
    let mut output = Map::new();
    output.insert("input_tokens".to_string(), json!(input_tokens));
    output.insert("output_tokens".to_string(), json!(output_tokens));
    if let Some(cache_read) = cache_read {
        output.insert("cache_read_input_tokens".to_string(), json!(cache_read));
    }
    Value::Object(output)
}

pub(crate) fn add_gemini_reasoning_usage_details(anthropic: &mut Value, gemini: &Value) {
    let gemini_usage = gemini
        .get("usageMetadata")
        .or_else(|| gemini.get("usage_metadata"));
    let Some(thought_tokens) = gemini_usage
        .and_then(|usage| {
            usage
                .get("thoughtsTokenCount")
                .or_else(|| usage.get("thoughts_token_count"))
        })
        .and_then(Value::as_u64)
    else {
        return;
    };
    if let Some(usage) = anthropic.get_mut("usage").and_then(Value::as_object_mut) {
        usage.insert(
            "output_tokens_details".to_string(),
            json!({"reasoning_tokens": thought_tokens}),
        );
    }
}

/// Anthropic thinking and OpenAI reasoning are the same output-token subset.
/// Keep explicit zero and unrelated details, without accepting malformed counts.
pub(super) fn openai_output_details_from_anthropic_usage(usage: Option<&Value>) -> Option<Value> {
    let details = usage?.get("output_tokens_details")?.as_object()?;
    let reasoning_tokens = details
        .get("thinking_tokens")
        .and_then(Value::as_u64)
        .or_else(|| details.get("reasoning_tokens").and_then(Value::as_u64));
    let mut normalized = details.clone();
    normalized.remove("thinking_tokens");
    normalized.remove("reasoning_tokens");
    if let Some(tokens) = reasoning_tokens {
        normalized.insert("reasoning_tokens".to_string(), json!(tokens));
    }
    Some(Value::Object(normalized))
}

fn openai_usage_from_anthropic_usage(usage: Option<&Value>) -> Value {
    let fresh_input_tokens = usage_number(usage, &[&["input_tokens"]]).unwrap_or(0);
    let output_tokens = usage_number(usage, &[&["output_tokens"]]).unwrap_or(0);
    let cache_read = usage_number(usage, &[&["cache_read_input_tokens"]]);
    let cache_creation = usage_number(usage, &[&["cache_creation_input_tokens"]]);
    let input_tokens = fresh_input_tokens
        .saturating_add(cache_read.unwrap_or(0))
        .saturating_add(cache_creation.unwrap_or(0));
    let mut output = json!({
        "prompt_tokens": input_tokens,
        "completion_tokens": output_tokens,
        "total_tokens": input_tokens + output_tokens,
        "prompt_tokens_details": {"cached_tokens": cache_read.unwrap_or(0)}
    });
    if let Some(cache_creation) = cache_creation {
        output["cache_creation_input_tokens"] = json!(cache_creation);
        output["prompt_tokens_details"]["cached_creation_tokens"] = json!(cache_creation);
    }
    if let Some(details) = openai_output_details_from_anthropic_usage(usage) {
        output["completion_tokens_details"] = details;
    }
    if let Some(output) = output.as_object_mut() {
        copy_provider_metering(usage, output);
    }
    output
}

pub(super) fn openai_responses_usage_from_anthropic_usage(usage: Option<&Value>) -> Value {
    let fresh_input_tokens = usage_number(usage, &[&["input_tokens"]]).unwrap_or(0);
    let output_tokens = usage_number(usage, &[&["output_tokens"]]).unwrap_or(0);
    let cache_read = usage_number(usage, &[&["cache_read_input_tokens"]]);
    let cache_creation = usage_number(usage, &[&["cache_creation_input_tokens"]]);
    let input_tokens = fresh_input_tokens
        .saturating_add(cache_read.unwrap_or(0))
        .saturating_add(cache_creation.unwrap_or(0));
    let mut output = json!({
        "input_tokens": input_tokens,
        "output_tokens": output_tokens,
        "total_tokens": input_tokens + output_tokens,
        "input_tokens_details": {"cached_tokens": cache_read.unwrap_or(0)}
    });
    if let Some(cache_creation) = cache_creation {
        output["cache_creation_input_tokens"] = json!(cache_creation);
        output["input_tokens_details"]["cache_write_tokens"] = json!(cache_creation);
    }
    if let Some(details) = openai_output_details_from_anthropic_usage(usage) {
        output["output_tokens_details"] = details;
    }
    if let Some(output) = output.as_object_mut() {
        copy_provider_metering(usage, output);
    }
    output
}

pub(super) fn openai_chat_usage_from_responses_usage(usage: Option<&Value>) -> Value {
    let prompt_tokens = usage_number(usage, &[&["input_tokens"], &["prompt_tokens"]]).unwrap_or(0);
    let completion_tokens =
        usage_number(usage, &[&["output_tokens"], &["completion_tokens"]]).unwrap_or(0);
    let total_tokens =
        usage_number(usage, &[&["total_tokens"]]).unwrap_or(prompt_tokens + completion_tokens);
    let cached_tokens = usage_number(
        usage,
        &[
            &["input_tokens_details", "cached_tokens"],
            &["prompt_tokens_details", "cached_tokens"],
        ],
    )
    .unwrap_or(0);

    let mut output = Map::new();
    output.insert("prompt_tokens".to_string(), json!(prompt_tokens));
    output.insert("completion_tokens".to_string(), json!(completion_tokens));
    output.insert("total_tokens".to_string(), json!(total_tokens));
    output.insert(
        "prompt_tokens_details".to_string(),
        json!({"cached_tokens": cached_tokens}),
    );
    if let Some(cache_creation) = usage_number(
        usage,
        &[
            &["cache_creation_input_tokens"],
            &["input_tokens_details", "cache_creation_tokens"],
            &["input_tokens_details", "cache_write_tokens"],
        ],
    ) {
        output.insert(
            "cache_creation_input_tokens".to_string(),
            json!(cache_creation),
        );
        output["prompt_tokens_details"]["cached_creation_tokens"] = json!(cache_creation);
        output["prompt_tokens_details"]["cache_write_tokens"] = json!(cache_creation);
    }
    if let Some(details) = usage
        .and_then(|usage| usage.get("output_tokens_details"))
        .or_else(|| usage.and_then(|usage| usage.get("completion_tokens_details")))
    {
        output.insert("completion_tokens_details".to_string(), details.clone());
    }
    copy_provider_metering(usage, &mut output);
    Value::Object(output)
}

pub(super) fn openai_responses_usage_from_chat_usage(usage: Option<&Value>) -> Value {
    let input_tokens = usage_number(usage, &[&["prompt_tokens"], &["input_tokens"]]).unwrap_or(0);
    let output_tokens =
        usage_number(usage, &[&["completion_tokens"], &["output_tokens"]]).unwrap_or(0);
    let total_tokens =
        usage_number(usage, &[&["total_tokens"]]).unwrap_or(input_tokens + output_tokens);
    let cached_tokens = openai_chat_cache_read_tokens(usage).unwrap_or(0);

    let mut output = Map::new();
    output.insert("input_tokens".to_string(), json!(input_tokens));
    output.insert("output_tokens".to_string(), json!(output_tokens));
    output.insert("total_tokens".to_string(), json!(total_tokens));
    output.insert(
        "input_tokens_details".to_string(),
        json!({"cached_tokens": cached_tokens}),
    );
    if let Some(cache_creation) = openai_chat_cache_write_tokens(usage) {
        output.insert(
            "cache_creation_input_tokens".to_string(),
            json!(cache_creation),
        );
        output["input_tokens_details"]["cache_write_tokens"] = json!(cache_creation);
    }
    if let Some(details) = usage
        .and_then(|usage| usage.get("completion_tokens_details"))
        .or_else(|| usage.and_then(|usage| usage.get("output_tokens_details")))
    {
        output.insert("output_tokens_details".to_string(), details.clone());
    }
    copy_provider_metering(usage, &mut output);
    Value::Object(output)
}

fn copy_provider_metering(source: Option<&Value>, target: &mut Map<String, Value>) {
    let Some(source) = source.and_then(Value::as_object) else {
        return;
    };
    for key in [
        "credit_usage",
        "credit_unit",
        "credit_unit_plural",
        "server_tool_use",
    ] {
        if let Some(value) = source.get(key) {
            target.insert(key.to_string(), value.clone());
        }
    }
}

fn openai_usage_from_gemini_usage(usage: Option<&Value>) -> Value {
    let input_tokens =
        usage_number(usage, &[&["promptTokenCount"], &["prompt_token_count"]]).unwrap_or(0);
    let candidate_tokens = usage_number(
        usage,
        &[&["candidatesTokenCount"], &["candidates_token_count"]],
    )
    .unwrap_or(0);
    let thought_tokens = usage_number(usage, &[&["thoughtsTokenCount"], &["thoughts_token_count"]]);
    let output_tokens = candidate_tokens.saturating_add(thought_tokens.unwrap_or(0));
    let cache_read = usage_number(
        usage,
        &[
            &["cachedContentTokenCount"],
            &["cached_content_token_count"],
        ],
    );
    let mut output = json!({
        "prompt_tokens": input_tokens,
        "completion_tokens": output_tokens,
        "total_tokens": input_tokens.saturating_add(output_tokens),
        "prompt_tokens_details": {"cached_tokens": cache_read.unwrap_or(0)}
    });
    if let Some(thought_tokens) = thought_tokens {
        output["completion_tokens_details"] = json!({"reasoning_tokens": thought_tokens});
    }
    output
}

fn gemini_usage_from_anthropic_usage(usage: Option<&Value>) -> Value {
    let fresh_input_tokens = usage_number(usage, &[&["input_tokens"]]).unwrap_or(0);
    let output_tokens = usage_number(usage, &[&["output_tokens"]]).unwrap_or(0);
    let cache_read = usage_number(usage, &[&["cache_read_input_tokens"]]);
    let cache_creation = usage_number(usage, &[&["cache_creation_input_tokens"]]);
    let input_tokens = fresh_input_tokens
        .saturating_add(cache_read.unwrap_or(0))
        .saturating_add(cache_creation.unwrap_or(0));
    let mut result = json!({
        "promptTokenCount": input_tokens,
        "candidatesTokenCount": output_tokens,
        "totalTokenCount": input_tokens + output_tokens,
        "cachedContentTokenCount": cache_read.unwrap_or(0)
    });
    if let Some(thinking) = nonnegative_integer_usage_number(
        usage,
        &[
            &["output_tokens_details", "thinking_tokens"],
            &["output_tokens_details", "reasoning_tokens"],
        ],
    )
    .filter(|thinking| *thinking <= output_tokens)
    {
        result["candidatesTokenCount"] = json!(output_tokens.saturating_sub(thinking));
        result["thoughtsTokenCount"] = json!(thinking);
    }
    result
}

fn gemini_usage_from_openai_usage(usage: Option<&Value>) -> Value {
    let input_tokens = usage_number(
        usage,
        &[
            &["prompt_tokens"],
            &["input_tokens"],
            &["total_prompt_tokens"],
        ],
    )
    .unwrap_or(0);
    let output_tokens =
        usage_number(usage, &[&["completion_tokens"], &["output_tokens"]]).unwrap_or(0);
    let cache_read = openai_chat_cache_read_tokens(usage);
    json!({
        "promptTokenCount": input_tokens,
        "candidatesTokenCount": output_tokens,
        "totalTokenCount": input_tokens + output_tokens,
        "cachedContentTokenCount": cache_read.unwrap_or(0)
    })
}

fn openai_chat_cache_read_tokens(usage: Option<&Value>) -> Option<i64> {
    nonnegative_integer_usage_number(
        usage,
        &[
            &["cache_read_tokens"],
            &["cacheReadTokens"],
            &["prompt_tokens_details", "cached_tokens"],
            &["input_tokens_details", "cached_tokens"],
            &["cache_read_input_tokens"],
            &["cacheReadInputTokens"],
            &["cached_tokens"],
            &["cachedTokens"],
            &["prompt_cache_hit_tokens"],
        ],
    )
}

fn openai_chat_cache_write_tokens(usage: Option<&Value>) -> Option<i64> {
    nonnegative_integer_usage_number(
        usage,
        &[
            &["cache_write_tokens"],
            &["cacheWriteTokens"],
            &["prompt_tokens_details", "cache_write_tokens"],
            &["prompt_tokens_details", "cache_creation_tokens"],
            &["prompt_tokens_details", "cached_creation_tokens"],
            &["input_tokens_details", "cache_write_tokens"],
            &["input_tokens_details", "cache_creation_tokens"],
            &["cache_creation_input_tokens"],
            &["cacheCreationInputTokens"],
            &["cache_creation_tokens"],
            &["cacheCreationTokens"],
            &["cacheWriteInputTokens"],
            &["cache_write_input_tokens"],
            &["prompt_cache_write_tokens"],
        ],
    )
}

fn nonnegative_integer_usage_number(usage: Option<&Value>, paths: &[&[&str]]) -> Option<i64> {
    let usage = usage?;
    for path in paths {
        let mut cursor = usage;
        let mut found = true;
        for key in *path {
            if let Some(next) = cursor.get(*key) {
                cursor = next;
            } else {
                found = false;
                break;
            }
        }
        if found {
            if let Some(value) = cursor.as_u64().and_then(|value| i64::try_from(value).ok()) {
                return Some(value);
            }
        }
    }
    None
}

fn usage_number(usage: Option<&Value>, paths: &[&[&str]]) -> Option<i64> {
    let usage = usage?;
    for path in paths {
        let mut cursor = usage;
        let mut found = true;
        for key in *path {
            if let Some(next) = cursor.get(*key) {
                cursor = next;
            } else {
                found = false;
                break;
            }
        }
        if found {
            if let Some(value) = cursor.as_i64() {
                return Some(value);
            }
            if let Some(value) = cursor.as_u64() {
                return Some(value as i64);
            }
            if let Some(value) = cursor.as_f64() {
                return Some(value as i64);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::usage::store::usage_from_json;

    fn frame_json(frame: &StreamFrame) -> &Value {
        match &frame.payload {
            StreamPayload::Json(value) => value,
            other => panic!("expected json payload: {other:?}"),
        }
    }

    #[test]
    fn openai_chat_to_anthropic_preserves_tools_thinking_cache_and_image() {
        let input = json!({
            "model": "gpt-5.5",
            "max_completion_tokens": 2048,
            "stream": true,
            "metadata": {"user_id": "u1"},
            "reasoning": {"effort": "medium", "summary": "auto"},
            "tools": [{
                "type": "function",
                "function": {
                    "name": "lookup",
                    "description": "Lookup data",
                    "parameters": {"type": "object", "properties": {"q": {"type": "string"}}}
                }
            }],
            "messages": [
                {"role": "system", "content": "system text"},
                {"role": "user", "content": [
                    {"type": "text", "text": "hello", "cache_control": {"type": "ephemeral"}},
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA=="}}
                ]},
                {"role": "assistant", "content": "checking", "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}
                }]},
                {"role": "tool", "tool_call_id": "call_1", "content": "result"},
                {"role": "assistant", "content": "done"},
                {"role": "user", "content": "continue"}
            ]
        });

        let output = openai_chat_to_anthropic(&input).unwrap();

        assert_eq!(output["system"], "system text");
        assert_eq!(
            output.pointer("/thinking/type").and_then(Value::as_str),
            Some("enabled")
        );
        assert_eq!(
            output
                .pointer("/thinking/budget_tokens")
                .and_then(Value::as_u64),
            Some(1024)
        );
        assert!(output.pointer("/thinking/effort").is_none());
        assert!(output.pointer("/thinking/summary").is_none());
        assert_eq!(
            output.pointer("/tools/0/name").and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/messages/0/content/1/source/media_type")
                .and_then(Value::as_str),
            Some("image/png")
        );
        assert_eq!(
            output
                .pointer("/messages/1/content/1/type")
                .and_then(Value::as_str),
            Some("tool_use")
        );
        assert_eq!(
            output
                .pointer("/messages/2/content/0/type")
                .and_then(Value::as_str),
            Some("tool_result")
        );
        assert_eq!(
            output.pointer("/metadata/user_id").and_then(Value::as_str),
            Some("u1")
        );
        assert_eq!(output["max_tokens"], 2048);
    }

    #[test]
    fn tool_result_part_cache_control_is_hoisted_to_the_block() {
        let messages = openai_chat_message_to_anthropic(
            &json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": [{
                    "type": "text",
                    "text": "4",
                    "cache_control": {"type": "ephemeral"}
                }]
            }),
            "tool",
        )
        .unwrap();
        let block = &messages[0]["content"][0];
        assert_eq!(block["type"], "tool_result");
        assert_eq!(block["cache_control"]["type"], "ephemeral");
        assert_eq!(block["content"][0]["text"], "4");
        assert!(block["content"][0].get("cache_control").is_none());
    }

    #[test]
    fn openai_responses_string_input_is_a_single_claude_user_turn() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "claude-opus-5-5",
            "instructions": "Be concise.",
            "input": "line 1\n\"line 2\"\n你好，世界 🌍",
            "max_output_tokens": 32
        }))
        .unwrap();
        assert_eq!(output["system"], "Be concise.");
        assert_eq!(output["messages"].as_array().unwrap().len(), 1);
        assert_eq!(output["messages"][0]["role"], "user");
        assert_eq!(
            output["messages"][0]["content"][0]["text"],
            "line 1\n\"line 2\"\n你好，世界 🌍"
        );
    }

    #[test]
    fn openai_chat_to_anthropic_validates_arguments_and_demotes_orphan_outputs() {
        for arguments in [json!("{broken"), json!("[]"), json!(1)] {
            let error = openai_chat_to_anthropic(&json!({
                "model": "claude-sonnet-4-5",
                "messages": [
                    {"role": "user", "content": "run"},
                    {"role": "assistant", "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "lookup", "arguments": arguments}
                    }]}
                ]
            }))
            .expect_err("invalid chat tool arguments must fail closed");
            assert!(error.to_string().contains("arguments"));
        }

        let output = openai_chat_to_anthropic(&json!({
            "model": "claude-sonnet-4-5",
            "messages": [
                {"role": "tool", "tool_call_id": "orphan", "content": "ignored"},
                {"role": "user", "content": "run"},
                {"role": "assistant", "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "lookup", "arguments": "{}"}
                }]},
                {"role": "user", "content": "continue"}
            ]
        }))
        .unwrap();

        let messages = output["messages"].as_array().unwrap();
        assert!(!messages
            .iter()
            .flat_map(|message| message["content"].as_array().into_iter().flatten())
            .any(|block| matches!(
                block.get("type").and_then(Value::as_str),
                Some("tool_use" | "tool_result")
            )));
        let serialized = output["messages"].to_string();
        assert!(serialized.contains("tokenswitch-client-orphan-tool-output-v1"));
        assert!(serialized.contains("orphan"));
        assert!(serialized.contains("ignored"));
        assert!(serialized.contains("run"));
        assert!(serialized.contains("continue"));
    }

    #[test]
    fn openai_responses_to_anthropic_preserves_input_image_reasoning_and_usage_shape() {
        let input = json!({
            "model": "gpt-5.5",
            "max_output_tokens": 4096,
            "reasoning": {"effort": "low"},
            "input": [{
                "role": "user",
                "content": [
                    {"type": "input_text", "text": "describe"},
                    {"type": "input_image", "image_url": "data:image/jpeg;base64,BB=="}
                ]
            }]
        });

        let output = openai_responses_to_anthropic(&input).unwrap();
        assert_eq!(
            output
                .pointer("/messages/0/content/1/source/media_type")
                .and_then(Value::as_str),
            Some("image/jpeg")
        );
        assert_eq!(
            output.pointer("/thinking/type").and_then(Value::as_str),
            Some("enabled")
        );
        assert_eq!(output["thinking"]["budget_tokens"], 2048);
        assert_eq!(output["max_tokens"], 4096);

        let usage = usage_from_json(&json!({
            "response": {
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 4,
                    "input_tokens_details": {"cached_tokens": 60}
                }
            }
        }));
        assert_eq!(usage.raw_input_tokens, Some(100));
        assert_eq!(usage.cache_read_tokens, Some(60));
        assert_eq!(usage.total_tokens, Some(104));
    }

    #[test]
    fn openai_reasoning_maps_to_valid_anthropic_legacy_and_adaptive_shapes() {
        let adaptive = openai_responses_to_anthropic(&json!({
            "model": "anthropic.claude-sonnet-4-6-20250514-v1:0",
            "max_output_tokens": 4096,
            "temperature": 0.2,
            "top_p": 0.9,
            "reasoning": {"effort": "high", "summary": "auto"},
            "input": "ping"
        }))
        .unwrap();

        assert_eq!(adaptive["thinking"], json!({"type": "adaptive"}));
        assert_eq!(adaptive["output_config"], json!({"effort": "high"}));
        assert!(adaptive.get("temperature").is_none());
        assert!(adaptive.get("top_p").is_none());
        assert!(adaptive.pointer("/thinking/summary").is_none());

        let legacy = openai_chat_to_anthropic(&json!({
            "model": "claude-sonnet-4-5",
            "max_completion_tokens": 8192,
            "reasoning_effort": "high",
            "messages": [{"role": "user", "content": "ping"}]
        }))
        .unwrap();

        assert_eq!(
            legacy["thinking"],
            json!({"type": "enabled", "budget_tokens": 4096})
        );
        assert!(legacy.get("output_config").is_none());
    }

    #[test]
    fn openai_reasoning_disable_and_small_budget_preserve_sampling() {
        let disabled = openai_chat_to_anthropic(&json!({
            "model": "claude-sonnet-4-5",
            "max_completion_tokens": 4096,
            "reasoning_effort": "none",
            "temperature": 0.2,
            "top_p": 0.9,
            "messages": [{"role": "user", "content": "ping"}]
        }))
        .unwrap();

        assert_eq!(disabled["thinking"], json!({"type": "disabled"}));
        assert_eq!(disabled["temperature"], 0.2);
        assert_eq!(disabled["top_p"], 0.9);

        let too_small = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-5",
            "max_output_tokens": 1024,
            "temperature": 0.3,
            "reasoning": {"effort": "high"},
            "input": "ping"
        }))
        .unwrap();

        assert!(too_small.get("thinking").is_none());
        assert_eq!(too_small["temperature"], 0.3);

        let required = openai_responses_to_anthropic(&json!({
            "model": "claude-fable-5",
            "reasoning": {"effort": "disabled"},
            "input": "ping"
        }))
        .unwrap();
        assert_eq!(required["thinking"], json!({"type": "adaptive"}));
        assert_eq!(required["output_config"], json!({"effort": "low"}));

        let opus_5_5 = openai_responses_to_anthropic(&json!({
            "model": "claude-opus-5-5",
            "max_output_tokens": 4096,
            "temperature": 0.2,
            "reasoning": {"effort": "none"},
            "input": "ping"
        }))
        .unwrap();
        assert_eq!(opus_5_5["thinking"], json!({"type": "adaptive"}));
        assert_eq!(opus_5_5["output_config"], json!({"effort": "low"}));
        assert!(opus_5_5.get("temperature").is_none());
    }

    #[test]
    fn anthropic_tool_continuation_requires_signed_thinking_history() {
        let unsigned = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-6",
            "max_output_tokens": 4096,
            "temperature": 0.4,
            "reasoning": {"effort": "high"},
            "input": [
                {"role": "user", "content": "run"},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "ok"}
            ]
        }))
        .unwrap();
        assert_eq!(unsigned["thinking"], json!({"type": "disabled"}));
        assert_eq!(unsigned["temperature"], 0.4);

        let signed_reasoning = responses_reasoning_item_from_anthropic_block(
            "rs_1",
            &json!({
                "type": "thinking",
                "thinking": "use the tool",
                "signature": "anthropic-signature"
            }),
        )
        .unwrap();
        let signed = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-6",
            "max_output_tokens": 4096,
            "reasoning": {"effort": "high"},
            "input": [
                {"role": "user", "content": "run"},
                signed_reasoning,
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "ok"}
            ]
        }))
        .unwrap();
        assert_eq!(signed["thinking"], json!({"type": "adaptive"}));

        let error = openai_responses_to_anthropic(&json!({
            "model": "claude-fable-5",
            "input": [
                {"role": "user", "content": "run"},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "ok"}
            ]
        }))
        .expect_err("required thinking cannot continue unsigned tool history");
        assert!(error.to_string().contains("no signed thinking block"));
    }

    #[test]
    fn fable_52_responses_tool_continuation_distinguishes_skipped_and_lost_thinking() {
        let mut source = json!({"model":"claude-fable-5-2","input":[
            {"role":"user","content":"lookup"},
            {"type":"function_call","call_id":"id","name":"lookup","arguments":"{}"},
            {"type":"function_call_output","call_id":"id","output":"ok"}]});
        let body = openai_responses_to_anthropic(&source).unwrap();
        assert_eq!(body["thinking"]["type"], "adaptive");
        assert_eq!(body["messages"][1]["content"][0]["id"], "id");
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "id");
        for model in ["claude-fable-5-1", "claude-fable-5-20260609"] {
            source["model"] = json!(model);
            assert!(openai_responses_to_anthropic(&source).is_err());
        }
        source["model"] = json!("claude-fable-5-2[1m]");
        source["input"][2]["call_id"] = json!("wrong");
        assert!(openai_responses_to_anthropic(&source).is_err());
        source["input"][2]["call_id"] = json!("id");
        source["input"]
            .as_array_mut()
            .unwrap()
            .insert(1, json!({"type":"reasoning","summary":[]}));
        assert!(openai_responses_to_anthropic(&source).is_err());
        let block =
            json!({"type":"thinking","thinking":"consider","signature":"original-signature"});
        source["input"][1] =
            crate::proxy::reasoning_bridge::responses_reasoning_item_from_anthropic_block(
                "reason", &block,
            )
            .unwrap();
        assert_eq!(
            openai_responses_to_anthropic(&source).unwrap()["messages"][1]["content"][0],
            block
        );
    }

    #[test]
    fn forced_anthropic_tool_choice_disables_optional_thinking() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-6",
            "temperature": 0.3,
            "reasoning": {"effort": "high"},
            "tools": [{
                "type": "function",
                "name": "lookup",
                "parameters": {"type": "object"}
            }],
            "tool_choice": {"type": "function", "name": "lookup"},
            "input": "ping"
        }))
        .unwrap();

        assert_eq!(output["thinking"], json!({"type": "disabled"}));
        assert!(output.get("output_config").is_none());
        assert_eq!(output["temperature"], 0.3);
        assert_eq!(
            output["tool_choice"],
            json!({"type": "tool", "name": "lookup"})
        );

        let error = openai_responses_to_anthropic(&json!({
            "model": "claude-fable-5",
            "tools": [{
                "type": "function",
                "name": "lookup",
                "parameters": {"type": "object"}
            }],
            "tool_choice": "required",
            "input": "ping"
        }))
        .expect_err("required thinking cannot honor forced tools");
        assert!(error
            .to_string()
            .contains("cannot honor a forced tool_choice"));
    }

    #[test]
    fn openai_responses_to_anthropic_extracts_system_and_normalizes_leading_assistant() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "instructions": "top-level policy",
            "input": [
                {"role": "system", "content": "system policy"},
                {"role": "developer", "content": [{"type": "input_text", "text": "developer policy"}]},
                {"role": "assistant", "content": [{"type": "output_text", "text": "prior answer"}]}
            ]
        }))
        .unwrap();

        assert_eq!(
            output.get("system").and_then(Value::as_str),
            Some("top-level policy\n\nsystem policy\n\ndeveloper policy")
        );
        assert_eq!(output["messages"][0]["role"], "user");
        assert_eq!(
            output["messages"][0]["content"][0]["text"],
            "(continuing the conversation)"
        );
        assert_eq!(output["messages"][1]["role"], "assistant");
        assert_eq!(output["messages"][1]["content"][0]["text"], "prior answer");
        assert_eq!(output["max_tokens"], DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS);
    }

    #[test]
    fn openai_requests_demote_mid_session_system_messages_without_reordering_them() {
        let chat = openai_chat_to_anthropic(&json!({
            "model": "claude-sonnet-4-6",
            "messages": [
                {"role": "system", "content": "initial system"},
                {"role": "developer", "content": "initial developer"},
                {"role": "user", "content": "turn one"},
                {"role": "assistant", "content": "answer one"},
                {"role": "developer", "content": "call a tool now"},
                {"role": "system", "content": [{"type": "text", "text": "be concise"}]},
                {"role": "user", "content": "turn two"}
            ]
        }))
        .unwrap();
        assert_eq!(chat["system"], "initial system\ninitial developer");
        assert_eq!(chat["messages"][2]["role"], "user");
        assert_eq!(
            chat["messages"][2]["content"][0]["text"],
            "<system-reminder>\ncall a tool now\n</system-reminder>"
        );
        assert_eq!(
            chat["messages"][2]["content"][1]["text"],
            "<system-reminder>\nbe concise\n</system-reminder>"
        );
        assert_eq!(chat["messages"][2]["content"][2]["text"], "turn two");

        let responses = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-6",
            "instructions": "top-level",
            "input": [
                {"role": "system", "content": "initial system"},
                {"role": "user", "content": "turn one"},
                {"role": "assistant", "content": "answer one"},
                {"role": "developer", "content": "call a tool now"},
                {"role": "user", "content": "turn two"}
            ]
        }))
        .unwrap();
        assert_eq!(responses["system"], "top-level\n\ninitial system");
        assert_eq!(
            responses["messages"][2]["content"][0]["text"],
            "<system-reminder>\ncall a tool now\n</system-reminder>"
        );
        assert_eq!(responses["messages"][2]["content"][1]["text"], "turn two");
    }

    #[test]
    fn claude_structured_output_translation_is_scoped_and_preserves_system_text() {
        let chat = openai_chat_to_anthropic(&json!({
            "model":"claude-sonnet-4-6",
            "messages":[
                {"role":"system","content":"Operator instruction."},
                {"role":"user","content":"extract"}
            ],
            "response_format": {
                "type":"json_schema",
                "json_schema": {
                    "name":"facts",
                    "description":"Extracted facts",
                    "schema":{"type":"object","properties":{"items":{"type":"array"}}}
                }
            }
        }))
        .unwrap();
        let system = chat["system"].as_str().unwrap();
        assert!(system.contains("Operator instruction."));
        assert!(system.contains("Schema name: facts"));
        assert!(system.contains("Extracted facts"));
        assert!(system.contains("\"items\""));

        let responses = openai_responses_to_anthropic(&json!({
            "model":"claude-sonnet-4-6",
            "instructions":"Be concise.",
            "input":"extract",
            "text":{"format":{"type":"json_object"}},
            "response_format":{"type":"json_schema","schema":{"type":"string"}}
        }))
        .unwrap();
        let system = responses["system"].as_str().unwrap();
        assert!(system.contains("Be concise."));
        assert!(system.contains("valid JSON object"));
        assert!(!system.contains("\"type\":\"string\""));

        let plain = openai_chat_to_anthropic(&json!({
            "model":"claude-sonnet-4-6",
            "messages":[{"role":"user","content":"plain"}],
            "response_format":{"type":"text"}
        }))
        .unwrap();
        assert!(plain.get("system").is_none());
    }

    #[test]
    fn openai_responses_to_anthropic_maps_request_controls() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "max_output_tokens": 1024,
            "temperature": 0.2,
            "top_p": 0.9,
            "stop": ["END", "STOP"],
            "parallel_tool_calls": false,
            "tool_choice": {"type": "function", "name": "lookup"},
            "tools": [{
                "type": "function",
                "name": "lookup",
                "parameters": {"type": "object"}
            }],
            "input": "ping"
        }))
        .unwrap();

        assert_eq!(output["max_tokens"], 1024);
        assert_eq!(output["temperature"], 0.2);
        assert_eq!(output["top_p"], 0.9);
        assert_eq!(output["stop_sequences"], json!(["END", "STOP"]));
        assert_eq!(output["tool_choice"]["type"], "tool");
        assert_eq!(output["tool_choice"]["name"], "lookup");
        assert_eq!(output["tool_choice"]["disable_parallel_tool_use"], true);

        let unsupported = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "tools": [{"type": "web_search_preview"}],
            "tool_choice": "required",
            "input": "ping"
        }))
        .unwrap();
        assert!(unsupported.get("tools").is_none());
        assert!(unsupported.get("tool_choice").is_none());
    }

    #[test]
    fn anthropic_request_normalization_matches_bridge_contract_fixture() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/proxy_bridge/request_normalization.json"
        ))
        .unwrap();
        assert_eq!(fixture["id"], "anthropic-request-normalization");
        assert_eq!(fixture["category"], "request_normalization");

        let output = openai_responses_to_anthropic(&fixture["input"]).unwrap();
        let expected = &fixture["expected"];
        assert_eq!(output["system"], expected["system"]);
        assert_eq!(output["max_tokens"], expected["maxTokens"]);
        assert_eq!(
            output["messages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|message| message["role"].clone())
                .collect::<Vec<_>>(),
            expected["roles"].as_array().unwrap().clone()
        );
        assert_eq!(
            output["messages"][1]["content"]
                .as_array()
                .unwrap()
                .iter()
                .map(|block| block["id"].clone())
                .collect::<Vec<_>>(),
            expected["toolUseIds"].as_array().unwrap().clone()
        );
        assert_eq!(
            output["messages"][2]["content"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|block| block["type"] == "tool_result")
                .map(|block| block["tool_use_id"].clone())
                .collect::<Vec<_>>(),
            expected["toolResultIds"].as_array().unwrap().clone()
        );
        assert_eq!(
            output["messages"][2]["content"][2]["text"],
            expected["trailingText"]
        );
        assert_eq!(output["tool_choice"]["type"], expected["toolChoiceType"]);
        assert_eq!(
            output["tool_choice"]["disable_parallel_tool_use"],
            expected["disableParallelToolUse"]
        );

        let error = openai_responses_to_anthropic(&fixture["invalidArgumentsInput"])
            .expect_err("invalid completed arguments must fail closed");
        assert!(error
            .to_string()
            .contains("invalid function_call arguments"));
    }

    #[test]
    fn openai_responses_to_anthropic_keeps_complete_parallel_tool_turn() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"role": "user", "content": "run both"},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{\"q\":1}"},
                {"type": "function_call", "call_id": "c2", "name": "lookup", "arguments": "{\"q\":2}"},
                {"role": "user", "content": [{"type": "input_text", "text": "then summarize"}]},
                {"type": "function_call_output", "call_id": "c1", "output": "one"},
                {"type": "function_call_output", "call_id": "c2", "output": "two"}
            ]
        }))
        .unwrap();

        assert_eq!(
            output["messages"][1]["content"].as_array().unwrap().len(),
            2
        );
        assert_eq!(output["messages"][2]["content"][0]["tool_use_id"], "c1");
        assert_eq!(output["messages"][2]["content"][1]["tool_use_id"], "c2");
        assert_eq!(
            output["messages"][2]["content"][2]["text"],
            "then summarize"
        );
    }

    #[test]
    fn openai_responses_to_anthropic_drops_unverifiable_reasoning_history() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "claude-sonnet-4-5",
            "input": [
                {"role": "user", "content": "before"},
                {
                    "id": "rs_openai",
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "visible"}],
                    "encrypted_content": "openai-provider-opaque"
                },
                {"role": "user", "content": "after"}
            ]
        }))
        .unwrap();

        let serialized = output["messages"].to_string();
        assert!(!serialized.contains("thinking"));
        assert!(!serialized.contains("openai-provider-opaque"));
        assert!(!serialized.contains("tokenswitch-client-reasoning-v1"));
    }

    #[test]
    fn openai_responses_to_anthropic_repairs_partial_and_incomplete_tool_turns() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"role": "user", "content": "run both"},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call", "call_id": "c2", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "one"},
                {"role": "user", "content": "continue"},
                {"type": "function_call", "call_id": "c3", "name": "lookup", "arguments": "{broken", "status": "incomplete"},
                {"type": "function_call_output", "call_id": "c3", "output": "never ran"}
            ]
        }))
        .unwrap();

        let serialized = output["messages"].to_string();
        assert!(serialized.contains("\"id\":\"c1\""));
        assert!(serialized.contains("\"tool_use_id\":\"c1\""));
        assert!(!serialized.contains("\"id\":\"c2\""));
        assert!(!serialized.contains("\"tool_use_id\":\"c2\""));
        assert!(serialized.contains("run both"));
        assert!(serialized.contains("continue"));
        assert!(serialized.contains("tokenswitch-client-orphan-tool-output-v1"));
        assert!(serialized.contains("never ran"));
    }

    #[test]
    fn openai_responses_to_anthropic_requires_object_function_arguments() {
        let empty = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": ""},
                {"type": "function_call_output", "call_id": "c1", "output": "ok"}
            ]
        }))
        .unwrap();
        assert_eq!(empty["messages"][1]["content"][0]["input"], json!({}));

        for arguments in [json!("{broken"), json!("[1,2]"), json!([1, 2])] {
            let error = openai_responses_to_anthropic(&json!({
                "model": "gpt-5.5",
                "input": [
                    {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": arguments},
                    {"type": "function_call_output", "call_id": "c1", "output": "ok"}
                ]
            }))
            .unwrap_err();
            assert!(error.to_string().contains("function_call arguments"));
        }
    }

    #[test]
    fn openai_responses_to_anthropic_demotes_orphan_and_mismatched_results_to_user_text() {
        let output = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"type": "function_call_output", "call_id": "ghost", "output": "preserved"},
                {"role": "user", "content": "keep this"}
            ]
        }))
        .unwrap();
        assert_eq!(output["messages"].as_array().unwrap().len(), 1);
        assert!(output["messages"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("preserved"));
        assert_eq!(output["messages"][0]["content"][1]["text"], "keep this");

        let only_orphan = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"type": "function_call_output", "call_id": "ghost", "output": "still here"}
            ]
        }))
        .unwrap();
        assert!(only_orphan["messages"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("still here"));

        let mismatched = openai_responses_to_anthropic(&json!({
            "model": "gpt-5.5",
            "input": [
                {"role": "user", "content": "run"},
                {"type": "function_call", "call_id": "expected", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "different", "output": "do not lose me"}
            ]
        }))
        .unwrap();
        let serialized = mismatched["messages"].to_string();
        assert!(!serialized.contains("\"type\":\"tool_use\""));
        assert!(!serialized.contains("\"type\":\"tool_result\""));
        assert!(serialized.contains("do not lose me"));
    }

    #[test]
    fn codex_oauth_chat_call_ids_preserve_pairing_and_avoid_short_id_collisions() {
        let long_id = "工具调用".repeat(18);
        let conflicting_short_id = bounded_codex_call_id(&long_id);
        let input = json!({
            "model":"gpt-5.5",
            "messages":[
                {"role":"assistant","tool_calls":[
                    {"id":long_id,"type":"function","function":{"name":"lookup","arguments":"{}"}},
                    {"id":conflicting_short_id,"type":"function","function":{"name":"lookup","arguments":"{}"}}
                ]},
                {"role":"tool","tool_call_id":long_id,"content":"long result"},
                {"role":"tool","tool_call_id":conflicting_short_id,"content":"short result"}
            ]
        });
        let output = openai_chat_to_codex_oauth_responses(&input).unwrap();
        let long_wire = output["input"][0]["call_id"].as_str().unwrap();
        assert!(long_wire.len() <= 64);
        assert_ne!(long_wire, conflicting_short_id);
        assert_eq!(output["input"][1]["call_id"], conflicting_short_id);
        assert_eq!(output["input"][2]["call_id"], long_wire);
        assert_eq!(output["input"][3]["call_id"], conflicting_short_id);
        assert_eq!(
            openai_chat_to_codex_oauth_responses(&input).unwrap(),
            output
        );
        assert_eq!(
            openai_chat_to_responses(&input).unwrap()["input"][0]["call_id"],
            long_id
        );
    }

    #[test]
    fn openai_chat_to_responses_preserves_codex_bridge_fields() {
        let input = json!({
            "model": "gpt-5.5",
            "max_completion_tokens": 16,
            "reasoning_effort": "low",
            "response_format": {"type": "json_object"},
            "stream": true,
            "store": false,
            "parallel_tool_calls": true,
            "metadata": {"trace": "t1"},
            "tools": [{
                "type": "function",
                "function": {
                    "name": "lookup",
                    "description": "Lookup data",
                    "parameters": {"type": "object"},
                    "strict": true
                }
            }],
            "tool_choice": {"type": "function", "function": {"name": "lookup"}},
            "messages": [
                {"role": "system", "content": "system text"},
                {"role": "developer", "content": [{"type": "text", "text": "developer text"}]},
                {"role": "user", "content": [
                    {"type": "text", "text": "describe"},
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA=="}}
                ]},
                {"role": "assistant", "content": "checking", "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}
                }]},
                {"role": "tool", "tool_call_id": "call_1", "content": {"ok": true}}
            ]
        });

        let output = openai_chat_to_responses(&input).unwrap();

        assert_eq!(
            output.get("instructions").and_then(Value::as_str),
            Some("system text\n\ndeveloper text")
        );
        assert_eq!(
            output.get("max_output_tokens").and_then(Value::as_i64),
            Some(16)
        );
        assert_eq!(
            output.pointer("/reasoning/effort").and_then(Value::as_str),
            Some("low")
        );
        assert_eq!(
            output.pointer("/text/format/type").and_then(Value::as_str),
            Some("json_object")
        );
        assert_eq!(
            output.pointer("/tools/0/name").and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output.pointer("/tool_choice/name").and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/input/0/content/1/type")
                .and_then(Value::as_str),
            Some("input_image")
        );
        assert_eq!(
            output.pointer("/input/2/type").and_then(Value::as_str),
            Some("function_call")
        );
        assert_eq!(
            output.pointer("/input/3/output").and_then(Value::as_str),
            Some("{\"ok\":true}")
        );
    }

    #[test]
    fn openai_responses_to_chat_preserves_multimodal_request_fields() {
        let input = json!({
            "model": "gpt-5.5",
            "instructions": ["system text", {"type": "message", "content": "developer text"}],
            "max_output_tokens": 32,
            "reasoning": {"effort": "high"},
            "stream": true,
            "parallel_tool_calls": true,
            "text": {"format": {"type": "json_object"}},
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_text", "text": "describe"},
                    {"type": "input_image", "image_url": "data:image/png;base64,AA=="},
                    {"type": "input_file", "file_id": "file_123", "filename": "notes.txt"}
                ]
            }]
        });

        let output = openai_responses_to_chat(&input).unwrap();

        assert_eq!(
            output.pointer("/messages/0/role").and_then(Value::as_str),
            Some("system")
        );
        assert_eq!(
            output
                .pointer("/messages/1/content/1/type")
                .and_then(Value::as_str),
            Some("image_url")
        );
        assert_eq!(
            output
                .pointer("/messages/1/content/2/file/file_id")
                .and_then(Value::as_str),
            Some("file_123")
        );
        assert_eq!(
            output.get("max_completion_tokens").and_then(Value::as_i64),
            Some(32)
        );
        assert_eq!(
            output.get("reasoning_effort").and_then(Value::as_str),
            Some("high")
        );
        assert_eq!(
            output
                .pointer("/response_format/type")
                .and_then(Value::as_str),
            Some("json_object")
        );
        assert_eq!(
            output.get("parallel_tool_calls").and_then(Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn openai_responses_to_chat_maps_function_call_and_output_items() {
        let input = json!({
            "model": "gpt-5.5",
            "input": [
                {"type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{\"q\":\"x\"}"},
                {"type": "function_call_output", "call_id": "call_1", "output": {"ok": true}}
            ]
        });

        let output = openai_responses_to_chat(&input).unwrap();

        assert_eq!(
            output
                .pointer("/messages/0/tool_calls/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/messages/1/tool_call_id")
                .and_then(Value::as_str),
            Some("call_1")
        );
        assert_eq!(
            output
                .pointer("/messages/1/content/ok")
                .and_then(Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn openai_responses_to_chat_maps_function_tools_and_tool_choice() {
        let input = json!({
            "model": "gpt-5.5",
            "input": "hello",
            "tools": [
                {"type": "function", "name": "lookup", "description": "Lookup", "parameters": {"type": "object"}, "strict": true},
                {"type": "web_search_preview"}
            ],
            "tool_choice": {"type": "function", "name": "lookup"}
        });

        let output = openai_responses_to_chat(&input).unwrap();

        assert_eq!(
            output
                .pointer("/tools/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output.get("tools").and_then(Value::as_array).map(Vec::len),
            Some(1)
        );
        assert_eq!(
            output
                .pointer("/tool_choice/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
    }

    #[test]
    fn openai_responses_response_to_chat_preserves_tools_and_usage() {
        let input = json!({
            "id": "resp_1",
            "object": "response",
            "status": "completed",
            "created_at": 123,
            "model": "gpt-5.5",
            "output": [
                {
                    "type": "message",
                    "role": "assistant",
                    "content": [{"type": "output_text", "text": "hello"}]
                },
                {
                    "type": "function_call",
                    "call_id": "call_1",
                    "name": "lookup",
                    "arguments": "{\"q\":\"x\"}"
                }
            ],
            "usage": {
                "input_tokens": 10,
                "output_tokens": 4,
                "total_tokens": 14,
                "input_tokens_details": {"cached_tokens": 2},
                "output_tokens_details": {"reasoning_tokens": 1}
            }
        });

        let output = openai_responses_response_to_chat(&input).unwrap();

        assert_eq!(output.get("created").and_then(Value::as_i64), Some(123));

        assert_eq!(
            output
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str),
            Some("hello")
        );
        assert_eq!(
            output
                .pointer("/choices/0/message/tool_calls/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("tool_calls")
        );
        assert_eq!(
            output
                .pointer("/usage/prompt_tokens")
                .and_then(Value::as_i64),
            Some(10)
        );
        assert_eq!(
            output
                .pointer("/usage/completion_tokens_details/reasoning_tokens")
                .and_then(Value::as_i64),
            Some(1)
        );
    }

    #[test]
    fn openai_responses_response_to_chat_maps_incomplete_status_to_length() {
        let input = json!({
            "id": "resp_1",
            "object": "response",
            "status": "incomplete",
            "model": "gpt-5.5",
            "output": [{
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": "partial"}]
            }]
        });

        let output = openai_responses_response_to_chat(&input).unwrap();

        assert!(output
            .get("created")
            .and_then(Value::as_i64)
            .is_some_and(|created| created > 0));

        assert_eq!(
            output
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("length")
        );
    }

    #[test]
    fn response_finish_reason_matrix_maps_across_protocols() {
        for (anthropic, openai, gemini) in [
            ("end_turn", "stop", "STOP"),
            ("tool_use", "tool_calls", "STOP"),
            ("max_tokens", "length", "MAX_TOKENS"),
            ("model_context_window_exceeded", "length", "MAX_TOKENS"),
            ("refusal", "content_filter", "SAFETY"),
        ] {
            let input = json!({
                "id": "msg_1",
                "type": "message",
                "role": "assistant",
                "model": "claude-sonnet-4",
                "content": [{"type": "text", "text": "hello"}],
                "stop_reason": anthropic
            });

            let chat = anthropic_response_to_openai_chat(&input).unwrap();
            assert!(chat
                .get("created")
                .and_then(Value::as_i64)
                .is_some_and(|created| created > 0));
            assert_eq!(
                chat.pointer("/choices/0/finish_reason")
                    .and_then(Value::as_str),
                Some(openai)
            );

            let gemini_output = anthropic_response_to_gemini(&input).unwrap();
            assert_eq!(
                gemini_output
                    .pointer("/candidates/0/finishReason")
                    .and_then(Value::as_str),
                Some(gemini)
            );
        }
    }

    #[test]
    fn empty_anthropic_refusal_becomes_legal_gemini_safety_candidate() {
        let output = anthropic_response_to_gemini(&json!({
            "id": "msg_refusal",
            "type": "message",
            "role": "assistant",
            "model": "claude-sonnet-4",
            "content": [],
            "stop_reason": "refusal",
            "usage": {"input_tokens": 4, "output_tokens": 0}
        }))
        .unwrap();

        assert_eq!(output["candidates"][0]["finishReason"], "SAFETY");
        assert!(output["candidates"][0].get("content").is_none());
        assert_eq!(output["usageMetadata"]["promptTokenCount"], 4);
    }

    #[test]
    fn openai_refusals_and_incomplete_streams_map_to_gemini_finish_reasons() {
        let chat_refusal = openai_chat_response_to_anthropic(&json!({
            "id": "chatcmpl_refusal",
            "model": "gpt-5",
            "choices": [{
                "message": {"role": "assistant", "content": null, "refusal": "blocked"},
                "finish_reason": "stop"
            }]
        }))
        .and_then(|response| anthropic_response_to_gemini(&response))
        .unwrap();
        assert_eq!(chat_refusal["candidates"][0]["finishReason"], "SAFETY");

        let responses_refusal = openai_responses_response_to_anthropic(&json!({
            "id": "resp_refusal",
            "status": "completed",
            "model": "gpt-5",
            "output": [{
                "type": "message",
                "role": "assistant",
                "content": [{"type": "refusal", "refusal": "blocked"}]
            }]
        }))
        .and_then(|response| anthropic_response_to_gemini(&response))
        .unwrap();
        assert_eq!(responses_refusal["candidates"][0]["finishReason"], "SAFETY");

        let anthropic_context = anthropic_stream_to_gemini(&json!({
            "type": "message_delta",
            "delta": {"stop_reason": "model_context_window_exceeded"}
        }));
        assert_eq!(
            frame_json(&anthropic_context[0])["candidates"][0]["finishReason"],
            "MAX_TOKENS"
        );

        let responses_context = openai_responses_stream_to_gemini(&json!({
            "type": "response.incomplete",
            "response": {
                "status": "incomplete",
                "incomplete_details": {"reason": "model_context_window_exceeded"}
            }
        }));
        assert_eq!(
            frame_json(&responses_context[0])["candidates"][0]["finishReason"],
            "MAX_TOKENS"
        );

        let responses_stream_refusal = openai_responses_stream_to_gemini(&json!({
            "type": "response.completed",
            "response": {
                "status": "completed",
                "output": [{
                    "type": "message",
                    "content": [{"type": "refusal", "refusal": "blocked"}]
                }]
            }
        }));
        assert_eq!(
            frame_json(&responses_stream_refusal[0])["candidates"][0]["finishReason"],
            "SAFETY"
        );
    }

    #[test]
    fn gemini_native_to_anthropic_preserves_schema_safety_tools_and_media() {
        let input = json!({
            "model": "gemini-2.5-pro",
            "systemInstruction": {"parts": [{"text": "system"}]},
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": "hello"},
                    {"inlineData": {"mimeType": "image/png", "data": "AA=="}},
                    {"functionCall": {"name": "lookup", "args": {"q": "x"}}}
                ]
            }],
            "tools": [{"functionDeclarations": [{"name": "lookup", "parameters": {"type": "object"}}]}],
            "generationConfig": {"responseSchema": {"type": "object"}},
            "safetySettings": [{"category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": "BLOCK_NONE"}]
        });

        let output = gemini_native_to_anthropic(&input).unwrap();

        assert_eq!(output["system"], "system");
        assert_eq!(
            output
                .pointer("/messages/0/content/1/source/media_type")
                .and_then(Value::as_str),
            Some("image/png")
        );
        assert_eq!(
            output
                .pointer("/messages/0/content/2/type")
                .and_then(Value::as_str),
            Some("tool_use")
        );
        assert_eq!(
            output.pointer("/tools/0/name").and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/metadata/geminiGenerationConfig/responseSchema/type")
                .and_then(Value::as_str),
            Some("object")
        );
        assert_eq!(
            output
                .pointer("/metadata/geminiSafetySettings/0/threshold")
                .and_then(Value::as_str),
            Some("BLOCK_NONE")
        );
    }

    #[test]
    fn gemini_native_request_maps_generation_and_forced_tool_controls_across_protocols() {
        let input = json!({
            "model": "gemini-2.5-pro",
            "contents": [{"role": "user", "parts": [{"text": "hello"}]}],
            "tools": [{"functionDeclarations": [
                {"name": "lookup", "parameters": {"type": "object"}},
                {"name": "ignored", "parameters": {"type": "object"}}
            ]}],
            "generationConfig": {
                "maxOutputTokens": 2048,
                "temperature": 0.2,
                "topP": 0.8,
                "topK": 40,
                "stopSequences": ["END", "STOP"]
            },
            "toolConfig": {
                "functionCallingConfig": {
                    "mode": "ANY",
                    "allowedFunctionNames": ["lookup"]
                }
            }
        });

        let anthropic = gemini_native_to_anthropic(&input).unwrap();
        assert_eq!(anthropic["model"], "gemini-2.5-pro");
        assert_eq!(anthropic["max_tokens"], 2048);
        assert_eq!(anthropic["temperature"], json!(0.2));
        assert_eq!(anthropic["top_p"], json!(0.8));
        assert_eq!(anthropic["top_k"], 40);
        assert_eq!(anthropic["stop_sequences"], json!(["END", "STOP"]));
        assert_eq!(anthropic["tools"].as_array().unwrap().len(), 1);
        assert_eq!(anthropic["tools"][0]["name"], "lookup");
        assert_eq!(
            anthropic["tool_choice"],
            json!({"type": "tool", "name": "lookup"})
        );

        let chat = anthropic_to_openai_chat(&anthropic).unwrap();
        assert_eq!(chat["model"], "gemini-2.5-pro");
        assert_eq!(chat["max_tokens"], 2048);
        assert_eq!(chat["temperature"], json!(0.2));
        assert_eq!(chat["top_p"], json!(0.8));
        assert_eq!(chat["stop"], json!(["END", "STOP"]));
        assert_eq!(chat["tool_choice"]["function"]["name"], "lookup");
        assert_eq!(
            chat.pointer("/metadata/geminiGenerationConfig/topK"),
            Some(&json!(40))
        );

        let responses = anthropic_to_openai_responses(&anthropic).unwrap();
        assert_eq!(responses["model"], "gemini-2.5-pro");
        assert_eq!(responses["max_output_tokens"], 2048);
        assert_eq!(responses["temperature"], json!(0.2));
        assert_eq!(responses["top_p"], json!(0.8));
        assert_eq!(responses["stop"], json!(["END", "STOP"]));
        assert_eq!(responses["tool_choice"]["name"], "lookup");
        assert_eq!(
            responses.pointer("/metadata/geminiGenerationConfig/topK"),
            Some(&json!(40))
        );
    }

    #[test]
    fn gemini_native_request_maps_auto_any_and_none_tool_modes() {
        for (mode, allowed_names, expected_choice, expected_tool_count) in [
            ("AUTO", json!(["lookup"]), json!({"type": "auto"}), 1),
            ("ANY", json!(["lookup", "other"]), json!({"type": "any"}), 2),
            ("NONE", json!([]), json!({"type": "none"}), 2),
        ] {
            let output = gemini_native_to_anthropic(&json!({
                "contents": [{"role": "user", "parts": [{"text": "hello"}]}],
                "tools": [{"functionDeclarations": [
                    {"name": "lookup", "parameters": {"type": "object"}},
                    {"name": "other", "parameters": {"type": "object"}}
                ]}],
                "toolConfig": {
                    "functionCallingConfig": {
                        "mode": mode,
                        "allowedFunctionNames": allowed_names
                    }
                }
            }))
            .unwrap();

            assert_eq!(output["tool_choice"], expected_choice, "mode={mode}");
            assert_eq!(
                output["tools"].as_array().unwrap().len(),
                expected_tool_count,
                "mode={mode}"
            );
        }
    }

    #[test]
    fn gemini_required_tool_modes_reject_empty_filtered_declarations() {
        for mode in ["ANY", "REQUIRED"] {
            for allowed_function_names in [json!([]), json!(["missing"])] {
                let error = gemini_native_to_anthropic(&json!({
                    "contents": [{"role": "user", "parts": [{"text": "hello"}]}],
                    "tools": [{"functionDeclarations": [{
                        "name": "lookup",
                        "parameters": {"type": "object"}
                    }]}],
                    "toolConfig": {
                        "functionCallingConfig": {
                            "mode": mode,
                            "allowedFunctionNames": allowed_function_names
                        }
                    }
                }))
                .unwrap_err();

                assert!(
                    error
                        .to_string()
                        .contains("required tool mode has no available function declarations"),
                    "mode={mode}, error={error}"
                );
            }
        }
    }

    #[test]
    fn gemini_history_pairs_same_name_parallel_tools_by_occurrence() {
        let output = gemini_native_to_anthropic(&json!({
            "contents": [
                {
                    "role": "model",
                    "parts": [
                        {"functionCall": {"name": "lookup", "args": {"q": "first"}}},
                        {"functionCall": {"name": "lookup", "args": {"q": "second"}}}
                    ]
                },
                {
                    "role": "user",
                    "parts": [
                        {"functionResponse": {"name": "lookup", "response": {"value": 1}}},
                        {"functionResponse": {"name": "lookup", "response": {"value": 2}}}
                    ]
                }
            ]
        }))
        .unwrap();

        assert_eq!(output["messages"][0]["content"][0]["id"], "gemini_call_0");
        assert_eq!(output["messages"][0]["content"][1]["id"], "gemini_call_1");
        assert_eq!(
            output["messages"][1]["content"][0]["tool_use_id"],
            "gemini_call_0"
        );
        assert_eq!(
            output["messages"][1]["content"][1]["tool_use_id"],
            "gemini_call_1"
        );
        assert_eq!(
            output["messages"][1]["content"][0]["content"][0]["text"],
            "{\"value\":1}"
        );
        assert_eq!(
            output["messages"][1]["content"][1]["content"][0]["text"],
            "{\"value\":2}"
        );
    }

    #[test]
    fn gemini_history_backfills_response_ids_into_idless_calls() {
        let output = gemini_native_to_anthropic(&json!({
            "contents": [
                {
                    "role": "model",
                    "parts": [
                        {"functionCall": {"name": "lookup", "args": {"q": "first"}}},
                        {"functionCall": {"name": "lookup", "args": {"q": "second"}}}
                    ]
                },
                {
                    "role": "user",
                    "parts": [
                        {"functionResponse": {"id": "call_first", "name": "lookup", "response": {"value": 1}}},
                        {"functionResponse": {"id": "call_second", "name": "lookup", "response": {"value": 2}}}
                    ]
                }
            ]
        }))
        .unwrap();

        assert_eq!(output["messages"][0]["content"][0]["id"], "call_first");
        assert_eq!(output["messages"][0]["content"][1]["id"], "call_second");
        assert_eq!(
            output["messages"][1]["content"][0]["tool_use_id"],
            "call_first"
        );
        assert_eq!(
            output["messages"][1]["content"][1]["tool_use_id"],
            "call_second"
        );
    }

    #[test]
    fn gemini_native_request_defaults_required_anthropic_max_tokens() {
        let output = gemini_native_to_anthropic(&json!({
            "contents": [{"role": "user", "parts": [{"text": "hello"}]}]
        }))
        .unwrap();

        assert_eq!(output["max_tokens"], DEFAULT_OPENAI_TO_ANTHROPIC_MAX_TOKENS);
    }

    #[test]
    fn responses_tool_result_error_conversion_preserves_failure_and_history() {
        for flag in [
            None,
            Some(json!(false)),
            Some(json!(true)),
            Some(json!(null)),
            Some(json!("true")),
            Some(json!(1)),
        ] {
            for content in [
                None,
                Some(Value::Null),
                Some(json!("")),
                Some(json!("Permission denied")),
                Some(json!([{"type":"text","text":"failed", "data":{"is_error":true}}])),
            ] {
                let mut result = json!({"type":"tool_result","tool_use_id":"call_1"});
                if let Some(flag) = &flag {
                    result["is_error"] = flag.clone();
                }
                if let Some(content) = &content {
                    result["content"] = content.clone();
                }
                let request = json!({"model":"fixture", "messages":[
                    {"role":"user", "content":"run lookup"},
                    {"role":"assistant", "content":[{"type":"tool_use","id":"call_1","name":"lookup","input":{"is_error":true}}]},
                    {"role":"user", "content":[result]}
                ]});
                for instructions in [false, true] {
                    let converted =
                        anthropic_to_openai_responses_with_system_mode(&request, instructions)
                            .unwrap();
                    let items = converted["input"].as_array().unwrap();
                    assert_eq!(items.len(), 3);
                    assert_eq!(items[1]["arguments"], r#"{"is_error":true}"#);
                    let output = &items[2];
                    assert_eq!(output["type"], "function_call_output");
                    assert_eq!(output["call_id"], "call_1");
                    assert!(output.get("is_error").is_none(), "{output}");
                    let original = content.clone().unwrap_or(Value::Null);
                    let text = sanitized_tool_text(&original);
                    let expected = if flag == Some(json!(true)) {
                        if original.is_null() || text.is_empty() {
                            "[Tool execution failed]".to_string()
                        } else {
                            format!("[Tool execution failed]\n{text}")
                        }
                    } else {
                        text
                    };
                    assert_eq!(output["output"], expected);
                }
            }
        }
    }

    #[test]
    fn responses_tool_result_error_conversion_preserves_media_and_parallel_results() {
        let request = json!({"model":"fixture", "messages":[
            {"role":"assistant", "content":[
                {"type":"tool_use","id":"a","name":"lookup","input":{}},
                {"type":"tool_use","id":"b","name":"lookup","input":{}}
            ]},
            {"role":"user", "content":[
                {"type":"tool_result","tool_use_id":"a","is_error":true,"content":[
                    {"type":"text","text":"capture failed"},
                    {"type":"image","source":{"type":"base64","media_type":"image/png","data":"AA=="}}
                ]},
                {"type":"tool_result","tool_use_id":"b","is_error":false,"content":"ok"}
            ]}
        ]});
        let converted = anthropic_to_openai_responses_with_instructions(&request).unwrap();
        let items = converted["input"].as_array().unwrap();
        assert_eq!(items[0]["call_id"], "a");
        assert_eq!(items[1]["call_id"], "b");
        assert_eq!(items[2]["call_id"], "a");
        assert!(items[2]["output"]
            .as_str()
            .unwrap()
            .starts_with("[Tool execution failed]\n"));
        assert!(items[2]["output"]
            .as_str()
            .unwrap()
            .contains("capture failed"));
        assert_eq!(items[3]["call_id"], "b");
        assert_eq!(items[3]["output"], "ok");
        assert_eq!(items[4]["role"], "user");
        assert!(items[4]["content"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["image_url"] == "data:image/png;base64,AA=="));
        assert!(items.iter().all(|item| item.get("is_error").is_none()));
        // The source/native Anthropic protocol still retains its failure flag.
        assert_eq!(request["messages"][1]["content"][0]["is_error"], true);
        let native = anthropic_tool_result_block("a", &json!("denied"), Some(&json!(true)));
        assert_eq!(native["is_error"], true);
    }

    #[test]
    fn anthropic_to_openai_chat_and_responses_preserve_tool_cache_and_image() {
        let input = json!({
            "model": "claude-sonnet-4",
            "system": "system",
            "thinking": {"type": "enabled", "effort": "high"},
            "tools": [{"name": "lookup", "input_schema": {"type": "object"}}],
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "hello", "cache_control": {"type": "ephemeral"}},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AA=="}}
                ]},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "call_1", "name": "lookup", "input": {"q": "x"}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "call_1", "content": "result"}
                ]}
            ]
        });

        let chat = anthropic_to_openai_chat(&input).unwrap();
        assert_eq!(
            chat.pointer("/messages/0/role").and_then(Value::as_str),
            Some("system")
        );
        assert_eq!(
            chat.pointer("/messages/1/content/0/cache_control/type")
                .and_then(Value::as_str),
            Some("ephemeral")
        );
        assert_eq!(
            chat.pointer("/messages/2/tool_calls/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            chat.pointer("/messages/3/role").and_then(Value::as_str),
            Some("tool")
        );
        assert_eq!(
            chat.pointer("/reasoning/effort").and_then(Value::as_str),
            Some("high")
        );

        let responses = anthropic_to_openai_responses(&input).unwrap();
        assert_eq!(
            responses
                .pointer("/input/1/content/1/type")
                .and_then(Value::as_str),
            Some("input_image")
        );
        assert_eq!(
            responses.pointer("/tools/0/name").and_then(Value::as_str),
            Some("lookup")
        );
    }

    #[test]
    fn anthropic_request_transforms_preserve_system_strings_and_string_content() {
        let input = json!({
            "model": "claude-sonnet-4",
            "system": "system string",
            "messages": [{"role": "user", "content": "user string"}]
        });

        let chat = anthropic_to_openai_chat(&input).unwrap();
        assert_eq!(chat["messages"][0]["content"], "system string");
        assert_eq!(chat["messages"][1]["content"][0]["text"], "user string");

        let responses = anthropic_to_openai_responses(&input).unwrap();
        assert_eq!(responses["input"][0]["role"], "system");
        assert_eq!(responses["input"][0]["content"], "system string");
        assert_eq!(responses["input"][1]["content"][0]["text"], "user string");

        let gemini = anthropic_to_gemini_native(&input).unwrap();
        assert_eq!(
            gemini["systemInstruction"]["parts"][0]["text"],
            "system string"
        );
        assert_eq!(gemini["contents"][0]["parts"][0]["text"], "user string");
    }

    #[test]
    fn anthropic_billing_metadata_filter_is_block_scoped_and_shared_with_gemini() {
        for (system, expected) in [
            (
                "x-anthropic-billing-header: dynamic\n\nStable policy",
                "x-anthropic-billing-header: dynamic\n\nStable policy",
            ),
            (
                "x-anthropic-billing-header: dynamic\r\n\r\nStable policy",
                "x-anthropic-billing-header: dynamic\r\n\r\nStable policy",
            ),
            (
                "Keep literal:\nx-anthropic-billing-header: user text",
                "Keep literal:\nx-anthropic-billing-header: user text",
            ),
        ] {
            let responses = anthropic_to_openai_responses_with_instructions(&json!({
                "model": "gpt-5.5",
                "system": system,
                "messages": [{"role": "user", "content": "ping"}]
            }))
            .unwrap();
            assert_eq!(responses["instructions"], expected);
        }

        let responses = anthropic_to_openai_responses_with_instructions(&json!({
            "model": "gpt-5.5",
            "system": [
                {"type": "text", "text": "x-anthropic-billing-header: dynamic\n"},
                {"type": "text", "text": "Stable policy"}
            ],
            "messages": [{"role": "user", "content": "ping"}]
        }))
        .unwrap();
        assert_eq!(responses["instructions"], "Stable policy");

        let input = json!({
            "model": "gemini-2.5-flash",
            "system": [
                {"type": "text", "text": "  x-anthropic-billing-header: dynamic  \n"},
                {"type": "text", "text": "Stable policy"},
                {"type": "text", "text": "x-anthropic-billing-header: quoted\nKeep this line"}
            ],
            "messages": [{"role": "user", "content": "ping"}]
        });
        let responses = anthropic_to_openai_responses_with_instructions(&input).unwrap();
        assert_eq!(
            responses["instructions"],
            "Stable policy\n\nx-anthropic-billing-header: quoted\nKeep this line"
        );
        let gemini = anthropic_to_gemini_native(&input).unwrap();
        assert_eq!(
            gemini["systemInstruction"]["parts"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            gemini["systemInstruction"]["parts"][1]["text"],
            "x-anthropic-billing-header: quoted\nKeep this line"
        );

        let only_metadata = json!({
            "model": "gemini-2.5-flash",
            "system": "x-anthropic-billing-header: dynamic",
            "messages": [{"role": "user", "content": "ping"}]
        });
        assert!(
            anthropic_to_openai_responses_with_instructions(&only_metadata)
                .unwrap()
                .get("instructions")
                .is_none()
        );
        assert!(anthropic_to_gemini_native(&only_metadata)
            .unwrap()
            .get("systemInstruction")
            .is_none());
    }

    #[test]
    fn anthropic_request_transforms_preserve_system_blocks_and_controls() {
        let input = json!({
            "model": "claude-sonnet-4",
            "system": [
                {"type": "text", "text": "first"},
                {
                    "type": "text",
                    "text": "second",
                    "cache_control": {"type": "ephemeral"}
                }
            ],
            "messages": [{"role": "user", "content": "hello"}],
            "max_tokens": 512,
            "temperature": 0.2,
            "top_p": 0.8,
            "top_k": 40,
            "stop_sequences": ["END", "STOP"],
            "thinking": {"type": "enabled", "budget_tokens": 2048},
            "tools": [{"name": "lookup", "input_schema": {"type": "object"}}],
            "tool_choice": {
                "type": "tool",
                "name": "lookup",
                "disable_parallel_tool_use": true
            },
            "metadata": {
                "geminiGenerationConfig": {
                    "responseMimeType": "application/json",
                    "maxOutputTokens": 1,
                    "thinkingConfig": {"thinkingLevel": "LOW"}
                }
            }
        });

        let chat = anthropic_to_openai_chat(&input).unwrap();
        assert_eq!(chat["messages"][0]["content"][0]["text"], "first");
        assert_eq!(chat["messages"][0]["content"][1]["text"], "second");
        assert_eq!(
            chat["messages"][0]["content"][1]["cache_control"]["type"],
            "ephemeral"
        );
        assert_eq!(chat["max_tokens"], 512);
        assert_eq!(chat["temperature"], json!(0.2));
        assert_eq!(chat["top_p"], json!(0.8));
        assert_eq!(chat["stop"], json!(["END", "STOP"]));
        assert_eq!(chat["tool_choice"]["function"]["name"], "lookup");
        assert_eq!(chat["parallel_tool_calls"], false);

        let responses = anthropic_to_openai_responses(&input).unwrap();
        assert_eq!(responses["input"][0]["role"], "system");
        assert_eq!(responses["input"][0]["content"][0]["text"], "first");
        assert_eq!(responses["input"][1]["content"][0]["text"], "hello");
        assert_eq!(responses["max_output_tokens"], 512);
        assert_eq!(responses["temperature"], json!(0.2));
        assert_eq!(responses["top_p"], json!(0.8));
        assert_eq!(responses["stop"], json!(["END", "STOP"]));
        assert_eq!(responses["tool_choice"]["name"], "lookup");
        assert_eq!(responses["parallel_tool_calls"], false);

        let gemini = anthropic_to_gemini_native(&input).unwrap();
        assert_eq!(gemini["systemInstruction"]["parts"][0]["text"], "first");
        assert_eq!(gemini["systemInstruction"]["parts"][1]["text"], "second");
        assert_eq!(gemini["contents"][0]["parts"][0]["text"], "hello");
        assert_eq!(
            gemini["generationConfig"]["responseMimeType"],
            "application/json"
        );
        assert_eq!(gemini["generationConfig"]["maxOutputTokens"], 512);
        assert_eq!(gemini["generationConfig"]["temperature"], json!(0.2));
        assert_eq!(gemini["generationConfig"]["topP"], json!(0.8));
        assert_eq!(gemini["generationConfig"]["topK"], 40);
        assert_eq!(
            gemini["generationConfig"]["stopSequences"],
            json!(["END", "STOP"])
        );
        assert_eq!(
            gemini["generationConfig"]["thinkingConfig"],
            json!({"includeThoughts": true, "thinkingBudget": 2048})
        );
        assert_eq!(
            gemini["toolConfig"]["functionCallingConfig"],
            json!({"mode": "ANY", "allowedFunctionNames": ["lookup"]})
        );

        let disabled = anthropic_to_gemini_native(&json!({
            "model": "gemini-2.5-flash",
            "messages": [{"role": "user", "content": "hello"}],
            "thinking": {"type": "disabled"}
        }))
        .unwrap();
        assert_eq!(
            disabled["generationConfig"]["thinkingConfig"],
            json!({"includeThoughts": false, "thinkingBudget": 0})
        );
    }

    #[test]
    fn anthropic_tool_choice_modes_map_across_outbound_protocols() {
        for (choice_type, chat_choice, responses_choice, gemini_mode) in [
            ("auto", json!("auto"), json!("auto"), "AUTO"),
            ("any", json!("required"), json!("required"), "ANY"),
            ("none", json!("none"), json!("none"), "NONE"),
        ] {
            let input = json!({
                "model": "claude-sonnet-4",
                "messages": [{"role": "user", "content": "hello"}],
                "tools": [{"name": "lookup", "input_schema": {"type": "object"}}],
                "tool_choice": {"type": choice_type}
            });

            assert_eq!(
                anthropic_to_openai_chat(&input).unwrap()["tool_choice"],
                chat_choice
            );
            assert_eq!(
                anthropic_to_openai_responses(&input).unwrap()["tool_choice"],
                responses_choice
            );
            assert_eq!(
                anthropic_to_gemini_native(&input).unwrap()["toolConfig"]["functionCallingConfig"]
                    ["mode"],
                gemini_mode
            );
        }
    }

    #[test]
    fn translated_explicit_reasoning_effort_survives_claude_and_gemini_inputs() {
        let anthropic = json!({
            "model": "gpt-5.6-sol",
            "output_config": {"effort": "MAX"},
            "messages": [{"role": "user", "content": "ping"}]
        });
        let responses = anthropic_to_openai_responses(&anthropic).unwrap();
        assert_eq!(
            responses
                .pointer("/reasoning/effort")
                .and_then(Value::as_str),
            Some("max")
        );

        let gemini = json!({
            "model": "gpt-5.6-sol",
            "contents": [{"role": "user", "parts": [{"text": "ping"}]}],
            "generationConfig": {
                "thinkingConfig": {"thinkingLevel": "HIGH"}
            }
        });
        let anthropic = gemini_native_to_anthropic(&gemini).unwrap();
        let responses = anthropic_to_openai_responses(&anthropic).unwrap();
        assert_eq!(
            responses
                .pointer("/reasoning/effort")
                .and_then(Value::as_str),
            Some("high")
        );
    }

    #[test]
    fn anthropic_to_gemini_preserves_system_tools_schema_safety_and_usage_metadata() {
        let input = json!({
            "model": "claude-sonnet-4",
            "system": "system",
            "metadata": {
                "geminiGenerationConfig": {"responseSchema": {"type": "object"}},
                "geminiSafetySettings": [{"threshold": "BLOCK_NONE"}]
            },
            "tools": [{"name": "lookup", "input_schema": {"type": "object"}}],
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "hello"},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AA=="}}
                ]
            }]
        });

        let output = anthropic_to_gemini_native(&input).unwrap();
        assert_eq!(
            output
                .pointer("/systemInstruction/parts/0/text")
                .and_then(Value::as_str),
            Some("system")
        );
        assert_eq!(
            output
                .pointer("/contents/0/parts/1/inlineData/mimeType")
                .and_then(Value::as_str),
            Some("image/png")
        );
        assert_eq!(
            output
                .pointer("/tools/0/functionDeclarations/0/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            output
                .pointer("/generationConfig/responseSchema/type")
                .and_then(Value::as_str),
            Some("object")
        );
        assert_eq!(
            output
                .pointer("/safetySettings/0/threshold")
                .and_then(Value::as_str),
            Some("BLOCK_NONE")
        );

        let usage = usage_from_json(&json!({
            "usageMetadata": {
                "promptTokenCount": 10,
                "candidatesTokenCount": 3,
                "cachedContentTokenCount": 6,
                "totalTokenCount": 13
            }
        }));
        assert_eq!(usage.input_tokens, Some(4));
        assert_eq!(usage.cache_read_tokens, Some(6));
        assert_eq!(usage.total_tokens, Some(13));
    }

    #[test]
    fn anthropic_to_gemini_preserves_web_search_alongside_functions() {
        let output = anthropic_to_gemini_native(&json!({
            "model": "claude-sonnet-4-6",
            "messages": [{"role": "user", "content": "search"}],
            "tools": [
                {
                    "name": "lookup",
                    "description": "Lookup a value",
                    "input_schema": {"type": "object"}
                },
                {"type": "web_search_20250305", "name": "web_search"}
            ]
        }))
        .unwrap();

        assert_eq!(
            output.pointer("/tools/0/functionDeclarations/0/name"),
            Some(&json!("lookup"))
        );
        assert!(output.pointer("/tools/1/googleSearch").is_some());
        assert_eq!(output["tools"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn anthropic_to_openai_responses_uses_flat_function_and_hosted_tool_shapes() {
        let output = anthropic_to_openai_responses(&json!({
            "model": "grok-4.6",
            "messages": [{"role": "user", "content": "search"}],
            "tools": [
                {
                    "name": "lookup",
                    "description": "Lookup a value",
                    "input_schema": {"type": "object", "required": ["query"]},
                    "strict": true
                },
                {"type": "web_search_20250305", "name": "web_search"}
            ]
        }))
        .unwrap();

        assert_eq!(output.pointer("/tools/0/type"), Some(&json!("function")));
        assert_eq!(output.pointer("/tools/0/name"), Some(&json!("lookup")));
        assert_eq!(
            output.pointer("/tools/0/parameters/required"),
            Some(&json!(["query"]))
        );
        assert_eq!(output.pointer("/tools/0/strict"), Some(&json!(true)));
        assert!(output.pointer("/tools/0/function").is_none());
        assert_eq!(
            output.pointer("/tools/1"),
            Some(&json!({"type": "web_search"}))
        );
    }

    #[test]
    fn gemini_thought_tokens_count_as_anthropic_output_tokens() {
        let usage = anthropic_usage_from_gemini_usage(Some(&json!({
            "promptTokenCount": 11,
            "cachedContentTokenCount": 3,
            "candidatesTokenCount": 5,
            "thoughtsTokenCount": 7
        })));

        assert_eq!(usage["input_tokens"], 8);
        assert_eq!(usage["cache_read_input_tokens"], 3);
        assert_eq!(usage["output_tokens"], 12);
    }

    #[test]
    fn gemini_thought_tokens_count_as_openai_completion_tokens() {
        for (candidates, thoughts, expected) in [(Some(5), 7, 12), (Some(0), 7, 7), (None, 7, 7)] {
            let mut usage = json!({
                "promptTokenCount": 11,
                "cachedContentTokenCount": 3,
                "thoughtsTokenCount": thoughts,
                "totalTokenCount": 11 + expected
            });
            if let Some(candidates) = candidates {
                usage["candidatesTokenCount"] = json!(candidates);
            }
            let converted = openai_usage_from_gemini_usage(Some(&usage));
            assert_eq!(converted["prompt_tokens"], 11);
            assert_eq!(converted["completion_tokens"], expected);
            assert_eq!(converted["total_tokens"], 11 + expected);
            assert_eq!(
                converted["completion_tokens_details"]["reasoning_tokens"],
                thoughts
            );

            let chat = gemini_stream_to_openai_chat(&json!({"usageMetadata": usage}));
            assert_eq!(chat.len(), 1);
            assert_eq!(
                chat[0].payload,
                StreamPayload::Json(json!({
                    "choices": [],
                    "usage": converted
                }))
            );
        }
    }

    #[test]
    fn gemini_total_tokens_fill_missing_output_token_breakdown_only() {
        let fallback = anthropic_usage_from_gemini_usage(Some(&json!({
            "promptTokenCount": 11,
            "totalTokenCount": 29
        })));
        assert_eq!(fallback["input_tokens"], 11);
        assert_eq!(fallback["output_tokens"], 18);

        let explicit_zero = anthropic_usage_from_gemini_usage(Some(&json!({
            "promptTokenCount": 11,
            "candidatesTokenCount": 0,
            "totalTokenCount": 29
        })));
        assert_eq!(explicit_zero["output_tokens"], 0);
    }

    #[test]
    fn blocked_gemini_prompt_becomes_anthropic_refusal() {
        let output = gemini_response_to_anthropic(&json!({
            "responseId": "blocked-response",
            "modelVersion": "gemini-2.5-flash",
            "promptFeedback": {"blockReason": "SAFETY"},
            "usageMetadata": {
                "promptTokenCount": 6,
                "candidatesTokenCount": 0,
                "thoughtsTokenCount": 0
            }
        }))
        .unwrap();

        assert_eq!(output["content"], json!([]));
        assert_eq!(output["stop_reason"], "refusal");
        assert_eq!(output["usage"]["input_tokens"], 6);
        assert_eq!(output["usage"]["output_tokens"], 0);
    }

    #[test]
    fn candidate_level_gemini_safety_stop_becomes_anthropic_refusal() {
        let output = gemini_response_to_anthropic(&json!({
            "responseId": "candidate-blocked-response",
            "modelVersion": "gemini-2.5-flash",
            "candidates": [{"finishReason": "SAFETY"}],
            "usageMetadata": {
                "promptTokenCount": 6,
                "candidatesTokenCount": 0
            }
        }))
        .unwrap();

        assert_eq!(output["content"], json!([]));
        assert_eq!(output["stop_reason"], "refusal");
        assert_eq!(output["usage"]["input_tokens"], 6);
        assert_eq!(output["usage"]["output_tokens"], 0);
    }

    #[test]
    fn gemini_safety_responses_are_legal_openai_refusals() {
        for input in [
            json!({
                "responseId": "prompt-blocked",
                "modelVersion": "gemini-2.5-flash",
                "promptFeedback": {"blockReason": "SAFETY"}
            }),
            json!({
                "responseId": "candidate-blocked",
                "modelVersion": "gemini-2.5-flash",
                "candidates": [{"finishReason": "SAFETY"}]
            }),
        ] {
            let anthropic = gemini_response_to_anthropic(&input).unwrap();

            let chat = anthropic_response_to_openai_chat(&anthropic).unwrap();
            assert!(chat
                .pointer("/choices/0/message/content")
                .is_some_and(Value::is_null));
            assert!(chat
                .pointer("/choices/0/message/refusal")
                .and_then(Value::as_str)
                .is_some_and(|refusal| !refusal.is_empty()));
            assert_eq!(chat["choices"][0]["finish_reason"], "content_filter");

            let responses = anthropic_response_to_openai_responses(&anthropic).unwrap();
            assert_eq!(responses["status"], "incomplete");
            assert_eq!(
                responses.pointer("/incomplete_details/reason"),
                Some(&json!("content_filter"))
            );
            assert_eq!(
                responses.pointer("/output/0/content/0/type"),
                Some(&json!("refusal"))
            );
            assert!(responses
                .pointer("/output/0/content/0/refusal")
                .and_then(Value::as_str)
                .is_some_and(|refusal| !refusal.is_empty()));
        }
    }

    #[test]
    fn gemini_terminal_safety_and_max_tokens_override_tool_use() {
        for (finish_reason, anthropic_stop, chat_finish, responses_reason) in [
            ("SAFETY", "refusal", "content_filter", "content_filter"),
            ("MAX_TOKENS", "max_tokens", "length", "max_output_tokens"),
        ] {
            let anthropic = gemini_response_to_anthropic(&json!({
                "responseId": "tool-terminal",
                "modelVersion": "gemini-2.5-flash",
                "candidates": [{
                    "content": {
                        "role": "model",
                        "parts": [{
                            "functionCall": {"name": "lookup", "args": {"q": "x"}}
                        }]
                    },
                    "finishReason": finish_reason
                }]
            }))
            .unwrap();

            assert_eq!(anthropic["stop_reason"], anthropic_stop);
            assert_eq!(anthropic["content"][0]["type"], "tool_use");

            let chat = anthropic_response_to_openai_chat(&anthropic).unwrap();
            assert_eq!(chat["choices"][0]["finish_reason"], chat_finish);
            assert_eq!(
                chat.pointer("/choices/0/message/tool_calls/0/id"),
                Some(&json!("gemini_call_0"))
            );

            let responses = anthropic_response_to_openai_responses(&anthropic).unwrap();
            assert_eq!(responses["status"], "incomplete");
            assert_eq!(
                responses.pointer("/incomplete_details/reason"),
                Some(&json!(responses_reason))
            );
            assert_eq!(
                responses.pointer("/output/0/call_id"),
                Some(&json!("gemini_call_0"))
            );
        }
    }

    #[test]
    fn gemini_missing_tool_call_ids_are_unique_across_openai_bridges() {
        let anthropic = gemini_response_to_anthropic(&json!({
            "responseId": "parallel-tools",
            "modelVersion": "gemini-2.5-flash",
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {"functionCall": {"name": "lookup", "args": {"q": "first"}}},
                        {"functionCall": {
                            "id": "gemini_call_1",
                            "name": "lookup",
                            "args": {"q": "explicit"}
                        }},
                        {"functionCall": {"name": "lookup", "args": {"q": "second"}}}
                    ]
                },
                "finishReason": "STOP"
            }]
        }))
        .unwrap();
        let expected_ids = json!(["gemini_call_0", "gemini_call_1", "gemini_call_2"]);
        assert_eq!(
            Value::Array(
                anthropic["content"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|block| block["id"].clone())
                    .collect()
            ),
            expected_ids
        );
        assert_eq!(anthropic["stop_reason"], "tool_use");

        let chat = anthropic_response_to_openai_chat(&anthropic).unwrap();
        assert_eq!(
            Value::Array(
                chat["choices"][0]["message"]["tool_calls"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|call| call["id"].clone())
                    .collect()
            ),
            expected_ids
        );

        let responses = anthropic_response_to_openai_responses(&anthropic).unwrap();
        assert_eq!(
            Value::Array(
                responses["output"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|call| call["call_id"].clone())
                    .collect()
            ),
            expected_ids
        );
    }

    #[test]
    fn response_snapshots_convert_openai_responses_to_anthropic() {
        let input = json!({
            "id": "resp_1",
            "object": "response",
            "status": "completed",
            "model": "gpt-5.5",
            "output": [{
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": "hello"}]
            }],
            "usage": {
                "input_tokens": 100,
                "output_tokens": 8,
                "input_tokens_details": {"cached_tokens": 60}
            }
        });

        let output = openai_responses_response_to_anthropic(&input).unwrap();

        assert_eq!(
            output,
            json!({
                "id": "resp_1",
                "type": "message",
                "role": "assistant",
                "model": "gpt-5.5",
                "content": [{"type": "text", "text": "hello"}],
                "stop_reason": "end_turn",
                "stop_sequence": Value::Null,
                "usage": {
                    "input_tokens": 40,
                    "output_tokens": 8,
                    "cache_read_input_tokens": 60
                }
            })
        );
    }

    #[test]
    fn response_snapshots_preserve_grok_hosted_search_and_citations() {
        let output = openai_responses_response_to_anthropic(&json!({
            "id": "resp_search",
            "status": "completed",
            "model": "grok-4.5",
            "output": [
                {
                    "type": "web_search_call",
                    "id": "ws_1",
                    "action": {"query": "rust news"}
                },
                {
                    "type": "custom_tool_call",
                    "id": "xs_1",
                    "name": "x_search",
                    "input": "{\"query\":\"release notes\"}"
                },
                {
                    "type": "message",
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "Result",
                        "annotations": [{
                            "type": "url_citation",
                            "url": "https://example.com",
                            "title": "Example",
                            "text": "cited"
                        }]
                    }]
                }
            ],
            "usage": {"input_tokens": 4, "output_tokens": 3}
        }))
        .unwrap();

        assert_eq!(output["content"][0]["type"], "server_tool_use");
        assert_eq!(output["content"][1]["type"], "web_search_tool_result");
        assert_eq!(output["content"][2]["name"], "x_search");
        assert_eq!(output["content"][3]["type"], "x_search_tool_result");
        assert_eq!(
            output["content"][4]["citations"][0]["url"],
            "https://example.com"
        );
        assert_eq!(output["stop_reason"], "end_turn");
        assert_eq!(output["usage"]["server_tool_use"]["web_search_requests"], 2);
        assert_eq!(output["usage"]["server_tool_use"]["x_search_requests"], 1);
    }

    #[test]
    fn gemini_grounding_maps_to_all_snapshot_surfaces_with_scalar_offsets() {
        let gemini = json!({
            "responseId": "grounded-1",
            "modelVersion": "gemini-2.5-flash",
            "candidates": [
                {
                    "index": 0,
                    "content": {"parts": [{"text": "A中🙂e\u{301}Z"}]},
                    "finishReason": "STOP",
                    "groundingMetadata": {
                        "webSearchQueries": ["unicode sources"],
                        "groundingChunks": [
                            {"web": {"uri": "https://example.test/a", "title": "A"}},
                            {"web": {"uri": "https://example.test/a", "title": "duplicate"}},
                            {"web": {"uri": "https://example.test/b", "title": "B"}}
                        ],
                        "groundingSupports": [{
                            "segment": {"partIndex": 0, "startIndex": 1, "endIndex": 11},
                            "groundingChunkIndices": [0, 1, 2, 99]
                        }]
                    }
                },
                {
                    "index": 1,
                    "content": {"parts": [{"text": "must be ignored"}]},
                    "groundingMetadata": {
                        "groundingChunks": [{"web": {"uri": "https://wrong.test"}}]
                    }
                }
            ],
            "usageMetadata": {"promptTokenCount": 3, "candidatesTokenCount": 4}
        });

        let anthropic = gemini_response_to_anthropic(&gemini).unwrap();
        assert_eq!(anthropic["content"][0]["type"], "server_tool_use");
        assert_eq!(anthropic["content"][1]["type"], "web_search_tool_result");
        assert_eq!(
            anthropic["content"][1]["content"].as_array().unwrap().len(),
            2
        );
        assert_eq!(
            anthropic["content"][2]["citations"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            anthropic["content"][2]["citations"][0]["cited_text"],
            "中🙂e\u{301}"
        );
        assert_eq!(
            anthropic["usage"]["server_tool_use"]["web_search_requests"],
            1
        );
        assert!(!anthropic.to_string().contains("wrong.test"));

        let responses = anthropic_response_to_openai_responses(&anthropic).unwrap();
        assert_eq!(responses["output"][0]["type"], "web_search_call");
        assert_eq!(
            responses["output"][0]["action"]["sources"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let annotation = &responses["output"][1]["content"][0]["annotations"][0];
        assert_eq!(annotation["start_index"], 1);
        assert_eq!(annotation["end_index"], 5);
        assert_eq!(annotation["url"], "https://example.test/a");

        let chat = anthropic_response_to_openai_chat(&anthropic).unwrap();
        let chat_annotation = &chat["choices"][0]["message"]["annotations"][0];
        assert_eq!(chat_annotation["type"], "url_citation");
        assert_eq!(chat_annotation["url_citation"]["start_index"], 1);
        assert_eq!(chat_annotation["url_citation"]["end_index"], 5);
        assert_eq!(
            chat_annotation["url_citation"]["url"],
            "https://example.test/a"
        );
    }

    #[test]
    fn anthropic_response_bridges_preserve_empty_content_as_an_array() {
        let chat = openai_chat_response_to_anthropic(&json!({
            "id": "chatcmpl-empty",
            "model": "empty-model",
            "choices": [{
                "message": {"role": "assistant", "content": ""},
                "finish_reason": "stop"
            }]
        }))
        .unwrap();
        let responses = openai_responses_response_to_anthropic(&json!({
            "id": "resp-empty",
            "model": "empty-model",
            "status": "completed",
            "output": []
        }))
        .unwrap();
        let gemini = gemini_response_to_anthropic(&json!({
            "responseId": "gem-empty",
            "modelVersion": "empty-model",
            "candidates": [{
                "content": {"role": "model", "parts": []},
                "finishReason": "STOP"
            }]
        }))
        .unwrap();

        for output in [chat, responses, gemini] {
            assert_eq!(output["content"], json!([]));
            assert_eq!(output["stop_reason"], json!("end_turn"));
            assert_eq!(output["stop_sequence"], Value::Null);
        }
    }

    #[test]
    fn chat_response_maps_legacy_function_call_to_anthropic_tool_use() {
        let output = openai_chat_response_to_anthropic(&json!({
            "id": "chatcmpl-legacy",
            "model": "legacy-model",
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "function_call": {
                        "name": "get_weather",
                        "arguments": "{\"city\":\"Tokyo\"}"
                    }
                },
                "finish_reason": "function_call"
            }]
        }))
        .unwrap();

        assert_eq!(output["stop_reason"], json!("tool_use"));
        assert_eq!(output["content"][0]["type"], json!("tool_use"));
        assert_eq!(output["content"][0]["name"], json!("get_weather"));
        assert_eq!(output["content"][0]["input"]["city"], json!("Tokyo"));
    }

    #[test]
    fn chat_response_preserves_part_and_message_level_refusals() {
        let input = json!({
            "id": "chatcmpl-refusal",
            "model": "guarded-model",
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [{"type": "refusal", "refusal": "part refusal"}],
                    "refusal": "message refusal"
                },
                "finish_reason": "content_filter"
            }]
        });

        let anthropic = openai_chat_response_to_anthropic(&input).unwrap();
        assert_eq!(
            anthropic["content"][0],
            json!({"type": "text", "text": "part refusal"})
        );
        assert_eq!(
            anthropic["content"][1],
            json!({"type": "text", "text": "message refusal"})
        );
        assert_eq!(anthropic["stop_reason"], json!("refusal"));

        let responses = openai_chat_response_to_responses(&input).unwrap();
        assert_eq!(
            responses["output"][0]["content"][0]["type"],
            json!("refusal")
        );
        assert_eq!(
            responses["output"][0]["content"][1]["refusal"],
            json!("message refusal")
        );
        assert_eq!(responses["status"], json!("failed"));
    }

    #[test]
    fn claude_r4_json_usage_normalizes_thinking_details() {
        let cases = [
            (json!({"thinking_tokens": 4}), Some(4)),
            (json!({"thinking_tokens": 0}), Some(0)),
            (json!({"reasoning_tokens": 3}), Some(3)),
            (
                json!({"thinking_tokens": 4, "reasoning_tokens": 9}),
                Some(4),
            ),
            (
                json!({"thinking_tokens": -1, "reasoning_tokens": 2}),
                Some(2),
            ),
            (json!({"thinking_tokens": -1}), None),
            (json!({"thinking_tokens": 1.5}), None),
            (json!({"thinking_tokens": "4"}), None),
            (json!({"thinking_tokens": true}), None),
            (json!({"thinking_tokens": null}), None),
            (json!({"reasoning_tokens": -2}), None),
            (json!({}), None),
        ];
        for (details, expected) in cases {
            let mut details = details;
            details["accepted_prediction_tokens"] = json!(1);
            let input = json!({
                "id": "msg_claude_r4_usage", "type": "message", "role": "assistant",
                "model": "claude-opus-5-5", "content": [{"type": "text", "text": "ok"}],
                "stop_reason": "end_turn",
                "usage": {"input_tokens": 13, "output_tokens": 10,
                    "cache_read_input_tokens": 3, "cache_creation_input_tokens": 2,
                    "output_tokens_details": details, "credit_usage": 0.5}
            });
            let original = input.clone();
            let chat = anthropic_response_to_openai_chat(&input).unwrap();
            let responses = anthropic_response_to_openai_responses(&input).unwrap();
            for (usage, detail_key, input_key, output_key) in [
                (
                    &chat["usage"],
                    "completion_tokens_details",
                    "prompt_tokens",
                    "completion_tokens",
                ),
                (
                    &responses["usage"],
                    "output_tokens_details",
                    "input_tokens",
                    "output_tokens",
                ),
            ] {
                assert_eq!(usage[input_key], 18);
                assert_eq!(usage[output_key], 10);
                assert_eq!(usage["total_tokens"], 28);
                assert_eq!(usage["credit_usage"], 0.5);
                assert_eq!(usage[detail_key]["accepted_prediction_tokens"], 1);
                assert_eq!(
                    usage[detail_key].get("reasoning_tokens"),
                    expected.map(Value::from).as_ref(),
                    "{details}"
                );
                assert!(
                    usage[detail_key].get("thinking_tokens").is_none(),
                    "{details}"
                );
            }
            assert_eq!(input, original, "native Anthropic usage remains untouched");
        }
        for details in [Value::Null, json!(4), json!([]), json!("invalid")] {
            let usage =
                json!({"input_tokens": 1, "output_tokens": 2, "output_tokens_details": details});
            assert!(openai_usage_from_anthropic_usage(Some(&usage))
                .get("completion_tokens_details")
                .is_none());
            assert!(openai_responses_usage_from_anthropic_usage(Some(&usage))
                .get("output_tokens_details")
                .is_none());
        }
        let usage = json!({"input_tokens": 1, "output_tokens": 2});
        assert!(openai_usage_from_anthropic_usage(Some(&usage))
            .get("completion_tokens_details")
            .is_none());
        assert!(openai_responses_usage_from_anthropic_usage(Some(&usage))
            .get("output_tokens_details")
            .is_none());
    }

    #[test]
    fn responses_anthropic_usage_round_trip_preserves_cache_creation() {
        let responses_usage = json!({
            "input_tokens": 100,
            "output_tokens": 8,
            "cache_creation_input_tokens": 20,
            "input_tokens_details": {"cached_tokens": 60},
            "credit_usage": 0.75,
            "credit_unit": "credit",
            "credit_unit_plural": "credits"
        });
        let anthropic = anthropic_usage_from_openai_usage(Some(&responses_usage));
        assert_eq!(anthropic["input_tokens"], json!(20));
        assert_eq!(anthropic["cache_read_input_tokens"], json!(60));
        assert_eq!(anthropic["cache_creation_input_tokens"], json!(20));
        assert_eq!(anthropic["credit_usage"], json!(0.75));
        assert_eq!(anthropic["credit_unit"], json!("credit"));

        let round_trip = openai_responses_usage_from_anthropic_usage(Some(&anthropic));
        assert_eq!(round_trip["input_tokens"], json!(100));
        assert_eq!(round_trip["total_tokens"], json!(108));
        assert_eq!(
            round_trip["input_tokens_details"]["cached_tokens"],
            json!(60)
        );
        assert_eq!(round_trip["cache_creation_input_tokens"], json!(20));
        assert_eq!(
            round_trip["input_tokens_details"]["cache_write_tokens"],
            json!(20)
        );
        assert_eq!(round_trip["credit_usage"], json!(0.75));
        assert_eq!(round_trip["credit_unit_plural"], json!("credits"));

        let chat = openai_chat_usage_from_responses_usage(Some(&json!({
            "input_tokens": 10,
            "output_tokens": 1,
            "input_tokens_details": {"cached_tokens": 3, "cache_write_tokens": 0}
        })));
        assert_eq!(
            chat["prompt_tokens_details"]["cached_creation_tokens"],
            json!(0)
        );
        let chat_with_metering = openai_chat_usage_from_responses_usage(Some(&responses_usage));
        assert_eq!(chat_with_metering["credit_usage"], json!(0.75));
        let responses_round_trip =
            openai_responses_usage_from_chat_usage(Some(&chat_with_metering));
        assert_eq!(responses_round_trip["credit_unit"], json!("credit"));
    }

    #[test]
    fn codebuddy_cache_usage_explicit_zero_wins_across_all_surfaces() {
        let chat = json!({
            "id": "chatcmpl-codebuddy-cache-zero",
            "model": "default-model",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 3,
                "total_tokens": 13,
                "cache_read_tokens": 0,
                "cache_write_tokens": 0,
                "cache_read_input_tokens": 7,
                "cache_creation_input_tokens": 6,
                "prompt_tokens_details": {
                    "cached_tokens": 5,
                    "cache_write_tokens": 4
                }
            }
        });

        let claude = openai_chat_response_to_anthropic(&chat).unwrap();
        assert_eq!(claude["usage"]["input_tokens"], 10);
        assert_eq!(claude["usage"]["output_tokens"], 3);
        assert_eq!(claude["usage"]["cache_read_input_tokens"], 0);
        assert_eq!(claude["usage"]["cache_creation_input_tokens"], 0);

        let codex = openai_chat_response_to_responses(&chat).unwrap();
        assert_eq!(codex["usage"]["input_tokens"], 10);
        assert_eq!(codex["usage"]["output_tokens"], 3);
        assert_eq!(codex["usage"]["total_tokens"], 13);
        assert_eq!(codex["usage"]["input_tokens_details"]["cached_tokens"], 0);
        assert_eq!(
            codex["usage"]["input_tokens_details"]["cache_write_tokens"],
            0
        );

        let gemini = anthropic_response_to_gemini(&claude).unwrap();
        assert_eq!(gemini["usageMetadata"]["promptTokenCount"], 10);
        assert_eq!(gemini["usageMetadata"]["candidatesTokenCount"], 3);
        assert_eq!(gemini["usageMetadata"]["totalTokenCount"], 13);
        assert_eq!(gemini["usageMetadata"]["cachedContentTokenCount"], 0);

        let invalid_top_level = json!({
            "prompt_tokens": 10,
            "completion_tokens": 3,
            "cache_read_tokens": -1,
            "cache_write_tokens": 1.5,
            "prompt_tokens_details": {
                "cached_tokens": 5,
                "cache_write_tokens": 4
            }
        });
        let normalized = anthropic_usage_from_openai_usage(Some(&invalid_top_level));
        assert_eq!(normalized["input_tokens"], 1);
        assert_eq!(normalized["cache_read_input_tokens"], 5);
        assert_eq!(normalized["cache_creation_input_tokens"], 4);
    }

    #[test]
    fn response_snapshots_convert_anthropic_to_openai_responses_and_chat() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "model": "claude-sonnet-4",
            "content": [
                {"type": "text", "text": "hello"},
                {"type": "tool_use", "id": "tool_1", "name": "lookup", "input": {"q": "x"}}
            ],
            "stop_reason": "tool_use",
            "usage": {
                "input_tokens": 40,
                "output_tokens": 5,
                "cache_read_input_tokens": 10
            }
        });

        let responses = anthropic_response_to_openai_responses(&input).unwrap();
        assert_eq!(
            responses
                .pointer("/output/0/content/0/text")
                .and_then(Value::as_str),
            Some("hello")
        );
        assert_eq!(
            responses.pointer("/output/1/type").and_then(Value::as_str),
            Some("function_call")
        );
        assert_eq!(
            responses
                .pointer("/usage/input_tokens_details/cached_tokens")
                .and_then(Value::as_i64),
            Some(10)
        );

        let chat = anthropic_response_to_openai_chat(&input).unwrap();
        assert_eq!(
            chat.pointer("/choices/0/message/content")
                .and_then(Value::as_str),
            Some("hello")
        );
        assert_eq!(
            chat.pointer("/choices/0/message/tool_calls/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert_eq!(
            chat.pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("tool_calls")
        );
    }

    #[test]
    fn response_snapshots_convert_gemini_to_anthropic_and_back() {
        let input = json!({
            "responseId": "gem_1",
            "modelVersion": "gemini-2.5-pro",
            "candidates": [{
                "content": {"role": "model", "parts": [{"text": "hi"}]},
                "finishReason": "STOP"
            }],
            "usageMetadata": {
                "promptTokenCount": 9,
                "candidatesTokenCount": 3,
                "cachedContentTokenCount": 4,
                "totalTokenCount": 12
            }
        });

        let anthropic = gemini_response_to_anthropic(&input).unwrap();
        assert_eq!(
            anthropic.pointer("/content/0/text").and_then(Value::as_str),
            Some("hi")
        );
        assert_eq!(
            anthropic
                .pointer("/usage/cache_read_input_tokens")
                .and_then(Value::as_i64),
            Some(4)
        );

        let gemini = anthropic_response_to_gemini(&anthropic).unwrap();
        assert_eq!(
            gemini
                .pointer("/candidates/0/content/parts/0/text")
                .and_then(Value::as_str),
            Some("hi")
        );
        assert_eq!(
            gemini
                .pointer("/usageMetadata/cachedContentTokenCount")
                .and_then(Value::as_i64),
            Some(4)
        );
    }

    #[test]
    fn gemini_signed_thinking_and_tool_history_round_trips_for_replay() {
        let anthropic = gemini_response_to_anthropic(&json!({
            "responseId": "gem_signed",
            "modelVersion": "gemini-3-pro-preview",
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {
                            "text": "private plan",
                            "thought": true,
                            "thoughtSignature": "thought-signature"
                        },
                        {"text": "visible answer"},
                        {
                            "functionCall": {
                                "id": "call_lookup",
                                "name": "lookup",
                                "args": {"query": "server"}
                            },
                            "thoughtSignature": "tool-signature"
                        }
                    ]
                },
                "finishReason": "STOP"
            }]
        }))
        .unwrap();

        assert_eq!(anthropic["content"][0]["type"], "thinking");
        assert_eq!(anthropic["content"][0]["thinking"], "private plan");
        assert_eq!(anthropic["content"][0]["signature"], "thought-signature");
        assert_eq!(
            anthropic["content"][1],
            json!({
                "type": "text",
                "text": "visible answer"
            })
        );
        assert_eq!(anthropic["content"][2]["id"], "call_lookup");
        assert_eq!(anthropic["content"][2]["signature"], "tool-signature");
        assert_eq!(anthropic["stop_reason"], "tool_use");

        let replay = anthropic_to_gemini_native(&json!({
            "model": "gemini-3-pro-preview",
            "messages": [
                {"role": "assistant", "content": anthropic["content"].clone()},
                {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": "call_lookup",
                        "content": "lookup result"
                    }]
                }
            ]
        }))
        .unwrap();

        assert_eq!(replay["contents"][0]["parts"][0]["thought"], true);
        assert_eq!(
            replay["contents"][0]["parts"][0]["thoughtSignature"],
            "thought-signature"
        );
        assert_eq!(replay["contents"][0]["parts"][1]["text"], "visible answer");
        assert_eq!(
            replay["contents"][0]["parts"][2]["functionCall"]["id"],
            "call_lookup"
        );
        assert_eq!(
            replay["contents"][0]["parts"][2]["thoughtSignature"],
            "tool-signature"
        );
        assert_eq!(
            replay["contents"][1]["parts"][0]["functionResponse"]["id"],
            "call_lookup"
        );
        assert_eq!(
            replay["contents"][1]["parts"][0]["functionResponse"]["name"],
            "lookup"
        );
    }

    #[test]
    fn gemini_function_response_uses_anthropic_tool_stop_reason() {
        let anthropic = gemini_response_to_anthropic(&json!({
            "responseId": "gem_tool",
            "modelVersion": "gemini-test",
            "candidates": [{
                "content": {"role": "model", "parts": [{
                    "functionCall": {
                        "id": "call_lookup",
                        "name": "lookup",
                        "args": {"query": "server"}
                    }
                }]},
                "finishReason": "STOP"
            }]
        }))
        .unwrap();

        assert_eq!(anthropic["stop_reason"], "tool_use");
        assert_eq!(anthropic["content"][0]["type"], "tool_use");
    }

    #[test]
    fn stream_snapshots_convert_between_sse_formats() {
        let openai_frames = openai_responses_stream_to_anthropic(&json!({
            "type": "response.output_text.delta",
            "delta": "hi"
        }));
        assert_eq!(
            openai_frames,
            vec![StreamFrame::event(
                "content_block_delta",
                json!({
                    "type": "content_block_delta",
                    "index": 0,
                    "delta": {"type": "text_delta", "text": "hi"}
                })
            )]
        );

        let chat_frames = anthropic_stream_to_openai_chat(&json!({
            "type": "content_block_delta",
            "index": 0,
            "delta": {"type": "text_delta", "text": "hi"}
        }));
        assert_eq!(
            chat_frames,
            vec![StreamFrame::json(json!({
                "choices": [{"index": 0, "delta": {"content": "hi"}, "finish_reason": Value::Null}]
            }))]
        );

        let direct_chat_frames = openai_responses_stream_to_chat(&json!({
            "type": "response.output_text.delta",
            "delta": "hi"
        }));
        let direct_created = frame_json(&direct_chat_frames[0])["created"]
            .as_i64()
            .unwrap();
        assert!(direct_created > 0);
        assert_eq!(
            direct_chat_frames,
            vec![StreamFrame::json(json!({
                "id": "chatcmpl_tokenswitch",
                "object": "chat.completion.chunk",
                "created": direct_created,
                "model": "",
                "choices": [{
                    "index": 0,
                    "delta": {"content": "hi"},
                    "finish_reason": Value::Null
                }]
            }))]
        );

        let direct_done_frames = openai_responses_stream_to_chat(&json!({
            "type": "response.completed",
            "response": {
                "id": "resp_1",
                "model": "gpt-5.5",
                "status": "completed",
                "output": [],
                "usage": {"input_tokens": 4, "output_tokens": 2, "total_tokens": 6}
            }
        }));
        let done_created = frame_json(&direct_done_frames[0])["created"]
            .as_i64()
            .unwrap();
        assert!(done_created > 0);
        assert_eq!(
            direct_done_frames,
            vec![
                StreamFrame::json(json!({
                    "id": "chatcmpl_1",
                    "object": "chat.completion.chunk",
                    "created": done_created,
                    "model": "gpt-5.5",
                    "choices": [{
                        "index": 0,
                        "delta": {},
                        "finish_reason": "stop"
                    }],
                    "usage": {
                        "prompt_tokens": 4,
                        "completion_tokens": 2,
                        "total_tokens": 6,
                        "prompt_tokens_details": {"cached_tokens": 0}
                    }
                })),
                StreamFrame::done()
            ]
        );

        let gemini_frames = openai_responses_stream_to_gemini(&json!({
            "type": "response.output_text.delta",
            "delta": "hi"
        }));
        assert_eq!(
            gemini_frames,
            vec![StreamFrame::json(json!({
                "candidates": [{
                    "content": {"role": "model", "parts": [{"text": "hi"}]}
                }]
            }))]
        );

        let gemini_chat_frames = openai_chat_stream_to_gemini(&json!({
            "choices": [{"index": 0, "delta": {"content": "hi"}, "finish_reason": Value::Null}],
            "usage": {"prompt_tokens": 7, "completion_tokens": 2, "total_tokens": 9}
        }));
        assert_eq!(
            gemini_chat_frames,
            vec![
                StreamFrame::json(json!({
                    "candidates": [{
                        "content": {"role": "model", "parts": [{"text": "hi"}]}
                    }]
                })),
                StreamFrame::json(json!({
                    "usageMetadata": {
                        "promptTokenCount": 7,
                        "candidatesTokenCount": 2,
                        "totalTokenCount": 9,
                        "cachedContentTokenCount": 0
                    }
                }))
            ]
        );
    }

    #[test]
    fn streaming_tool_call_deltas_map_to_anthropic_tool_use_events() {
        let start_frames = openai_chat_stream_to_anthropic(&json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 1,
                        "id": "call_weather",
                        "type": "function",
                        "function": {"name": "get_weather", "arguments": ""}
                    }]
                },
                "finish_reason": Value::Null
            }]
        }));
        assert_eq!(
            start_frames,
            vec![StreamFrame::event(
                "content_block_start",
                json!({
                    "type": "content_block_start",
                    "index": 1,
                    "content_block": {
                        "type": "tool_use",
                        "id": "call_weather",
                        "name": "get_weather",
                        "input": {}
                    }
                })
            )]
        );

        let argument_frames = openai_chat_stream_to_anthropic(&json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 1,
                        "function": {"arguments": "{\"city\":\"SF\"}"}
                    }]
                },
                "finish_reason": Value::Null
            }]
        }));
        assert_eq!(
            argument_frames,
            vec![StreamFrame::event(
                "content_block_delta",
                json!({
                    "type": "content_block_delta",
                    "index": 1,
                    "delta": {
                        "type": "input_json_delta",
                        "partial_json": "{\"city\":\"SF\"}"
                    }
                })
            )]
        );
    }

    #[test]
    fn responses_streaming_function_call_maps_to_anthropic_tool_events() {
        let start = openai_responses_stream_to_anthropic(&json!({
            "type": "response.output_item.added",
            "output_index": 2,
            "item": {
                "type": "function_call",
                "call_id": "call_lookup",
                "name": "lookup"
            }
        }));
        assert_eq!(
            start,
            vec![StreamFrame::event(
                "content_block_start",
                json!({
                    "type": "content_block_start",
                    "index": 2,
                    "content_block": {
                        "type": "tool_use",
                        "id": "call_lookup",
                        "name": "lookup",
                        "input": {}
                    }
                })
            )]
        );

        let delta = openai_responses_stream_to_anthropic(&json!({
            "type": "response.function_call_arguments.delta",
            "output_index": 2,
            "delta": "{\"query\":\"server\"}"
        }));
        assert_eq!(
            delta,
            vec![StreamFrame::event(
                "content_block_delta",
                json!({
                    "type": "content_block_delta",
                    "index": 2,
                    "delta": {
                        "type": "input_json_delta",
                        "partial_json": "{\"query\":\"server\"}"
                    }
                })
            )]
        );

        let completed = openai_responses_stream_to_anthropic(&json!({
            "type": "response.completed",
            "response": {
                "status": "completed",
                "output": [{
                    "type": "function_call",
                    "call_id": "call_lookup",
                    "name": "lookup",
                    "arguments": "{\"query\":\"server\"}"
                }]
            }
        }));
        assert_eq!(
            completed,
            vec![
                StreamFrame::event(
                    "message_delta",
                    json!({
                        "type": "message_delta",
                        "delta": {"stop_reason": "tool_use", "stop_sequence": Value::Null}
                    })
                ),
                StreamFrame::event("message_stop", json!({"type": "message_stop"}))
            ]
        );
    }

    #[test]
    fn gemini_streaming_function_call_maps_to_anthropic_tool_events() {
        let frames = gemini_stream_to_anthropic(&json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "functionCall": {
                            "id": "call_gemini",
                            "name": "lookup",
                            "args": {"query": "server"}
                        }
                    }]
                }
            }]
        }));
        assert_eq!(
            frames,
            vec![
                StreamFrame::event(
                    "content_block_start",
                    json!({
                        "type": "content_block_start",
                        "index": 0,
                        "content_block": {
                            "type": "tool_use",
                            "id": "call_gemini",
                            "name": "lookup",
                            "input": {}
                        }
                    })
                ),
                StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {
                            "type": "input_json_delta",
                            "partial_json": "{\"query\":\"server\"}"
                        }
                    })
                )
            ]
        );
    }

    #[test]
    fn gemini_streaming_thought_and_signature_use_anthropic_thinking_deltas() {
        let frames = gemini_stream_to_anthropic(&json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "text": "private plan",
                        "thought": true,
                        "thoughtSignature": "thought-signature"
                    }]
                }
            }]
        }));

        assert_eq!(
            frames,
            vec![
                StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {
                            "type": "thinking_delta",
                            "thinking": "private plan"
                        }
                    })
                ),
                StreamFrame::event(
                    "content_block_delta",
                    json!({
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {
                            "type": "signature_delta",
                            "signature": "thought-signature"
                        }
                    })
                )
            ]
        );

        let gemini = anthropic_stream_to_gemini(&json!({
            "type": "content_block_delta",
            "index": 0,
            "delta": {
                "type": "signature_delta",
                "signature": "thought-signature"
            }
        }));
        assert_eq!(
            frame_json(&gemini[0]).pointer("/candidates/0/content/parts/0/thoughtSignature"),
            Some(&json!("thought-signature"))
        );
        assert_eq!(
            frame_json(&gemini[0]).pointer("/candidates/0/content/parts/0/thought"),
            Some(&json!(true))
        );
    }

    #[test]
    fn anthropic_streaming_tool_use_maps_to_openai_chat_tool_call_deltas() {
        let start = anthropic_stream_to_openai_chat(&json!({
            "type": "content_block_start",
            "index": 3,
            "content_block": {
                "type": "tool_use",
                "id": "call_anthropic",
                "name": "lookup",
                "input": {}
            }
        }));
        assert_eq!(
            start,
            vec![StreamFrame::json(json!({
                "choices": [{
                    "index": 0,
                    "delta": {
                        "tool_calls": [{
                            "index": 3,
                            "id": "call_anthropic",
                            "type": "function",
                            "function": {"name": "lookup", "arguments": ""}
                        }]
                    },
                    "finish_reason": Value::Null
                }]
            }))]
        );

        let delta = anthropic_stream_to_openai_chat(&json!({
            "type": "content_block_delta",
            "index": 3,
            "delta": {
                "type": "input_json_delta",
                "partial_json": "{\"query\":\"server\"}"
            }
        }));
        assert_eq!(
            delta,
            vec![StreamFrame::json(json!({
                "choices": [{
                    "index": 0,
                    "delta": {
                        "tool_calls": [{
                            "index": 3,
                            "function": {"arguments": "{\"query\":\"server\"}"}
                        }]
                    },
                    "finish_reason": Value::Null
                }]
            }))]
        );
    }

    #[test]
    fn anthropic_streaming_tool_use_maps_to_openai_responses_events() {
        let start = anthropic_stream_to_openai_responses(&json!({
            "type": "content_block_start",
            "index": 4,
            "content_block": {
                "type": "tool_use",
                "id": "call_response",
                "name": "lookup",
                "input": {}
            }
        }));
        assert_eq!(
            start,
            vec![StreamFrame::json(json!({
                "type": "response.output_item.added",
                "output_index": 4,
                "item": {
                    "type": "function_call",
                    "call_id": "call_response",
                    "name": "lookup",
                    "arguments": ""
                }
            }))]
        );

        let delta = anthropic_stream_to_openai_responses(&json!({
            "type": "content_block_delta",
            "index": 4,
            "delta": {
                "type": "input_json_delta",
                "partial_json": "{\"query\":\"server\"}"
            }
        }));
        assert_eq!(
            delta,
            vec![StreamFrame::json(json!({
                "type": "response.function_call_arguments.delta",
                "output_index": 4,
                "delta": "{\"query\":\"server\"}"
            }))]
        );

        let stop = anthropic_stream_to_openai_responses(&json!({
            "type": "content_block_stop",
            "index": 4
        }));
        assert_eq!(
            stop,
            vec![StreamFrame::json(json!({
                "type": "response.output_item.done",
                "output_index": 4
            }))]
        );
    }

    #[test]
    fn anthropic_streaming_tool_stop_maps_to_openai_finish_reasons() {
        let chat = anthropic_stream_to_openai_chat(&json!({
            "type": "message_delta",
            "delta": {"stop_reason": "tool_use", "stop_sequence": Value::Null}
        }));
        assert_eq!(
            chat,
            vec![StreamFrame::json(json!({
                "choices": [{
                    "index": 0,
                    "delta": {},
                    "finish_reason": "tool_calls"
                }]
            }))]
        );
    }

    #[test]
    fn anthropic_response_maps_max_tokens_stop_reason_to_openai_length() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "done"}],
            "model": "claude-sonnet-4",
            "stop_reason": "max_tokens",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });
        let output = anthropic_response_to_openai_chat(&input).unwrap();
        assert_eq!(
            output
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("length")
        );
        let responses = anthropic_response_to_openai_responses(&input).unwrap();
        assert_eq!(responses["status"], "incomplete");
        assert_eq!(
            responses["incomplete_details"]["reason"],
            "max_output_tokens"
        );
    }

    #[test]
    fn content_filter_and_refusal_map_consistently_across_snapshots() {
        let responses = json!({
            "id": "resp_filtered",
            "status": "incomplete",
            "incomplete_details": {"reason": "content_filter"},
            "model": "gpt",
            "output": [{
                "type": "message",
                "role": "assistant",
                "content": [{"type": "refusal", "refusal": "blocked"}]
            }, {
                "type": "function_call",
                "call_id": "call_partial",
                "name": "lookup",
                "arguments": "{"
            }]
        });
        assert_eq!(
            openai_responses_response_to_anthropic(&responses).unwrap()["stop_reason"],
            "refusal"
        );
        assert_eq!(
            openai_responses_response_to_chat(&responses).unwrap()["choices"][0]["finish_reason"],
            "content_filter"
        );

        let anthropic = json!({
            "id": "msg_refused",
            "model": "claude",
            "content": [{"type": "text", "text": "blocked"}],
            "stop_reason": "refusal"
        });
        let chat = anthropic_response_to_openai_chat(&anthropic).unwrap();
        let responses = anthropic_response_to_openai_responses(&anthropic).unwrap();
        assert_eq!(chat["choices"][0]["finish_reason"], "content_filter");
        assert_eq!(responses["status"], "incomplete");
        assert_eq!(responses["incomplete_details"]["reason"], "content_filter");
    }

    #[test]
    fn responses_max_tokens_wins_over_partial_tool_output() {
        let responses = json!({
            "id": "resp_truncated_tool",
            "status": "incomplete",
            "incomplete_details": {"reason": "max_output_tokens"},
            "model": "gpt",
            "output": [{
                "type": "function_call",
                "call_id": "call_partial",
                "name": "lookup",
                "arguments": "{"
            }]
        });

        assert_eq!(
            openai_responses_response_to_anthropic(&responses).unwrap()["stop_reason"],
            "max_tokens"
        );
        assert_eq!(
            openai_responses_response_to_chat(&responses).unwrap()["choices"][0]["finish_reason"],
            "length"
        );
    }

    #[test]
    fn anthropic_response_maps_tool_use_stop_reason_to_openai_tool_calls() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "tool_use", "id": "toolu_1", "name": "lookup", "input": {}}],
            "model": "claude-sonnet-4",
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });
        let output = anthropic_response_to_openai_chat(&input).unwrap();
        assert_eq!(
            output
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("tool_calls")
        );
    }

    #[test]
    fn anthropic_response_maps_end_turn_to_gemini_stop() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "ok"}],
            "model": "claude-sonnet-4",
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });
        let output = anthropic_response_to_gemini(&input).unwrap();
        assert_eq!(
            output
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str),
            Some("STOP")
        );
    }

    #[test]
    fn anthropic_response_maps_max_tokens_to_gemini_max_tokens() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "ok"}],
            "model": "claude-sonnet-4",
            "stop_reason": "max_tokens",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });
        let output = anthropic_response_to_gemini(&input).unwrap();
        assert_eq!(
            output
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str),
            Some("MAX_TOKENS")
        );
    }

    #[test]
    fn anthropic_stream_stop_sequence_maps_to_openai_stop() {
        let frames = anthropic_stream_to_openai_chat(&json!({
            "type": "message_delta",
            "delta": {"stop_reason": "stop_sequence", "stop_sequence": "END"}
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("stop")
        );
    }

    #[test]
    fn anthropic_stream_max_tokens_maps_to_openai_length() {
        let frames = anthropic_stream_to_openai_chat(&json!({
            "type": "message_delta",
            "delta": {"stop_reason": "max_tokens", "stop_sequence": null}
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("length")
        );
    }

    #[test]
    fn anthropic_stream_text_delta_emits_openai_chat_chunk() {
        let frames = anthropic_stream_to_openai_chat(&json!({
            "type": "content_block_delta",
            "index": 0,
            "delta": {"text": "hello"}
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str),
            Some("hello")
        );
    }

    #[test]
    fn anthropic_stream_text_delta_emits_gemini_text_part() {
        let frames = anthropic_stream_to_gemini(&json!({
            "type": "content_block_delta",
            "index": 0,
            "delta": {"text": "hello"}
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/candidates/0/content/parts/0/text")
                .and_then(Value::as_str),
            Some("hello")
        );
    }

    #[test]
    fn openai_chat_stream_length_maps_to_gemini_max_tokens() {
        let frames = openai_chat_stream_to_gemini(&json!({
            "choices": [{"index": 0, "delta": {}, "finish_reason": "length"}]
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str),
            Some("MAX_TOKENS")
        );
    }

    #[test]
    fn openai_chat_stream_stop_maps_to_gemini_stop() {
        let frames = openai_chat_stream_to_gemini(&json!({
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str),
            Some("STOP")
        );
    }

    #[test]
    fn openai_responses_completed_maps_tool_output_to_chat_tool_calls_finish() {
        let frames = openai_responses_stream_to_chat(&json!({
            "type": "response.completed",
            "response": {
                "id": "resp_1",
                "model": "gpt-5",
                "status": "completed",
                "output": [{"type": "function_call", "call_id": "call_1", "name": "lookup"}]
            }
        }));
        assert_eq!(
            frame_json(&frames[0])
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str),
            Some("tool_calls")
        );
    }

    #[test]
    fn anthropic_to_openai_chat_maps_tools_array() {
        let input = json!({
            "model": "claude-sonnet-4",
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{
                "name": "lookup",
                "description": "search",
                "input_schema": {"type": "object", "properties": {}}
            }]
        });
        let output = anthropic_to_openai_chat(&input).unwrap();
        assert_eq!(
            output
                .pointer("/tools/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
    }

    #[test]
    fn anthropic_to_gemini_native_maps_system_instruction() {
        let input = json!({
            "model": "claude-sonnet-4",
            "system": "be helpful",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let output = anthropic_to_gemini_native(&input).unwrap();
        assert_eq!(
            output
                .pointer("/systemInstruction/parts/0/text")
                .and_then(Value::as_str),
            Some("be helpful")
        );
    }

    #[test]
    fn responses_cache_control_conversion_preserves_business_data_and_chat_cache() {
        let business = json!({"cache_control":{"type":"business","ttl":42}});
        let source = json!({
            "model":"gpt-5.4",
            "system":[{"type":"text","text":"system","cache_control":{"type":"ephemeral"}}],
            "tools":[{"name":"lookup","cache_control":{"type":"ephemeral"},
                "input_schema":{"type":"object","properties":{"cache_control":{"type":"string"}}}}],
            "messages":[
                {"role":"user","content":[{"type":"text","text":"question","cache_control":{"type":"ephemeral","ttl":"1h"}}]},
                {"role":"assistant","content":[
                    {"type":"text","text":"answer","cache_control":null},
                    {"type":"tool_use","id":"a","name":"lookup","input":business}
                ]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"a","content":business.to_string()}]}
            ]
        });
        for instructions in [false, true] {
            let result =
                anthropic_to_openai_responses_with_system_mode(&source, instructions).unwrap();
            for item in result["input"].as_array().unwrap() {
                if let Some(parts) = item["content"].as_array() {
                    for part in parts {
                        assert!(part.get("cache_control").is_none(), "{part}");
                    }
                }
                if item["type"] == "function_call" {
                    assert_eq!(
                        serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(),
                        business
                    );
                }
                if item["type"] == "function_call_output" {
                    assert_eq!(
                        serde_json::from_str::<Value>(item["output"].as_str().unwrap()).unwrap(),
                        business
                    );
                }
            }
            assert!(result["tools"][0].get("cache_control").is_none());
            assert_eq!(
                result["tools"][0]["parameters"]["properties"]["cache_control"]["type"],
                "string"
            );
        }
        let chat = anthropic_to_openai_chat(&source).unwrap();
        assert_eq!(
            chat["messages"][1]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        let result = openai_chat_to_responses(&chat).unwrap();
        for item in result["input"].as_array().unwrap() {
            if let Some(parts) = item["content"].as_array() {
                for part in parts {
                    assert!(part.get("cache_control").is_none(), "{part}");
                }
            }
        }
    }

    #[test]
    fn anthropic_to_openai_responses_maps_user_message() {
        let input = json!({
            "model": "claude-sonnet-4",
            "messages": [{"role": "user", "content": [{"type": "text", "text": "ping"}]}]
        });
        let output = anthropic_to_openai_responses(&input).unwrap();
        assert_eq!(
            output.pointer("/input/0/role").and_then(Value::as_str),
            Some("user")
        );
        assert_eq!(
            output
                .pointer("/input/0/content/0/text")
                .and_then(Value::as_str),
            Some("ping")
        );
    }

    #[test]
    fn ordinary_anthropic_media_preserves_sources_order_and_image_detail() {
        let input = json!({"model": "gpt-6.2-sol", "max_tokens": 64, "messages": [{
            "role": "user", "content": [
                {"type": "text", "text": "before"},
                {"type": "image", "source": {"type": "url", "url": "https://example.test/image.png"}, "detail": "original"},
                {"type": "document", "title": "report.pdf", "source": {"type": "base64", "media_type": "application/pdf", "data": "cGRm"}},
                {"type": "document", "source": {"type": "url", "url": "https://example.test/report.pdf"}},
                {"type": "document", "source": {"type": "text", "data": "document text"}},
                {"type": "document", "source": {"type": "content", "content": [
                    {"type": "text", "text": "embedded text"},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "aW1n"}}
                ]}},
                {"type": "input_audio", "input_audio": {"data": "YXVkaW8=", "format": "wav"}},
                {"type": "text", "text": "after"}
            ]
        }]});
        let output = anthropic_to_openai_responses_with_instructions(&input).unwrap();
        let content = &output["input"][0]["content"];
        assert_eq!(content.as_array().unwrap().len(), 9);
        assert_eq!(content[0]["text"], "before");
        assert_eq!(
            content[1],
            json!({"type": "input_image", "image_url": "https://example.test/image.png", "detail": "original"})
        );
        assert_eq!(content[2]["file_data"], "data:application/pdf;base64,cGRm");
        assert_eq!(content[2]["filename"], "report.pdf");
        assert_eq!(content[3]["file_url"], "https://example.test/report.pdf");
        assert_eq!(content[4]["text"], "document text");
        assert_eq!(content[5]["text"], "embedded text");
        assert_eq!(content[6]["image_url"], "data:image/png;base64,aW1n");
        assert_eq!(
            content[7],
            json!({"type": "input_audio", "input_audio": {"data": "YXVkaW8=", "format": "wav"}})
        );
        assert_eq!(content[8]["text"], "after");
        let part = openai_chat_content_part_to_response_part("user", "input_text", &json!({
            "type": "image_url", "image_url": {"url": "https://example.test/img", "detail": "original"}
        })).unwrap();
        assert_eq!(part["detail"], "original");
    }

    #[test]
    fn responses_message_text_types_follow_anthropic_history_roles() {
        for block_content in [false, true] {
            let content = |text: &str| {
                if block_content {
                    json!([{"type":"text", "text":text, "cache_control":{"type":"ephemeral"}}])
                } else {
                    json!(text)
                }
            };
            let input = json!({
                "model":"gpt-5.4",
                "system":content("be helpful"),
                "messages":[
                    {"role":"user", "content":content("first")},
                    {"role":"assistant", "content":content("answer")},
                    {"role":"user", "content":content("next")}
                ]
            });
            for instructions in [false, true] {
                let output =
                    anthropic_to_openai_responses_with_system_mode(&input, instructions).unwrap();
                let offset = usize::from(!instructions);
                if instructions {
                    assert_eq!(output["instructions"], "be helpful");
                } else if block_content {
                    assert_eq!(output["input"][0]["role"], "system");
                    assert_eq!(output["input"][0]["content"][0]["type"], "input_text");
                }
                for (index, (role, text_type, text)) in [
                    ("user", "input_text", "first"),
                    ("assistant", "output_text", "answer"),
                    ("user", "input_text", "next"),
                ]
                .into_iter()
                .enumerate()
                {
                    let item = &output["input"][offset + index];
                    assert_eq!(item["role"], role);
                    assert_eq!(item["content"][0]["type"], text_type);
                    assert_eq!(item["content"][0]["text"], text);
                    if block_content {
                        assert!(item["content"][0].get("cache_control").is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn responses_message_text_types_preserve_tool_turn_order() {
        let arguments = json!({"type":"input_text", "text":"opaque argument"});
        let input = json!({
            "model":"gpt-5.4",
            "messages":[
                {"role":"assistant", "content":[
                    {"type":"text", "text":"before"},
                    {"type":"tool_use", "id":"call_1", "name":"lookup", "input":arguments},
                    {"type":"text", "text":"after"}
                ]},
                {"role":"user", "content":[
                    {"type":"tool_result", "tool_use_id":"call_1", "content":"tool output"},
                    {"type":"text", "text":"continue"}
                ]}
            ]
        });
        let output = anthropic_to_openai_responses_with_instructions(&input).unwrap();
        let items = output["input"].as_array().unwrap();
        assert_eq!(items.len(), 5);
        for (index, text) in [(0, "before"), (2, "after")] {
            assert_eq!(items[index]["role"], "assistant");
            assert_eq!(
                items[index]["content"][0],
                json!({"type":"output_text", "text":text})
            );
        }
        assert_eq!(items[1]["type"], "function_call");
        assert_eq!(
            serde_json::from_str::<Value>(items[1]["arguments"].as_str().unwrap()).unwrap(),
            arguments
        );
        assert_eq!(items[3]["type"], "function_call_output");
        assert_eq!(items[3]["output"], "tool output");
        assert_eq!(items[4]["role"], "user");
        assert_eq!(
            items[4]["content"][0],
            json!({"type":"input_text", "text":"continue"})
        );
    }

    #[test]
    fn responses_message_text_types_preserve_reasoning_history_round_trip() {
        let reasoning = json!({
            "id":"rs_history_source", "type":"reasoning",
            "summary":[{"type":"summary_text", "text":"visible reasoning"}],
            "encrypted_content":"opaque-reasoning"
        });
        let previous = openai_responses_response_to_anthropic(&json!({
            "id":"resp_history_source", "status":"completed", "model":"gpt-6-astra",
            "output":[reasoning, {
                "type":"message", "role":"assistant",
                "content":[{"type":"output_text", "text":"previous answer"}]
            }]
        }))
        .unwrap();
        let next = anthropic_to_openai_responses_with_instructions(&json!({
            "model":"gpt-6-astra", "messages":[
                {"role":"user", "content":"first"},
                {"role":"assistant", "content":previous["content"]},
                {"role":"user", "content":"next"}
            ]
        }))
        .unwrap();
        assert_eq!(next["input"][1], reasoning);
        assert_eq!(next["input"][2]["role"], "assistant");
        assert_eq!(
            next["input"][2]["content"][0],
            json!({"type":"output_text", "text":"previous answer"})
        );
        assert_eq!(next["input"][3]["content"][0]["type"], "input_text");
    }

    #[test]
    fn anthropic_response_to_openai_responses_maps_text_blocks() {
        let input = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "hello"}],
            "model": "claude-sonnet-4",
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });
        let output = anthropic_response_to_openai_responses(&input).unwrap();
        assert_eq!(
            output
                .pointer("/output/0/content/0/text")
                .and_then(Value::as_str),
            Some("hello")
        );
    }

    #[test]
    fn anthropic_pause_turn_is_incomplete_without_token_limit_details() {
        let input = json!({
            "id": "msg_pause",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "Searching"}],
            "model": "claude-sonnet-4-6",
            "stop_reason": "pause_turn",
            "usage": {"input_tokens": 7, "output_tokens": 3}
        });
        let responses = anthropic_response_to_openai_responses(&input).unwrap();
        assert_eq!(responses["status"], "incomplete");
        assert!(responses["incomplete_details"].is_null());
        assert_eq!(responses["output_text"], "Searching");
        assert_eq!(responses["usage"]["input_tokens"], 7);
        assert_eq!(responses["usage"]["output_tokens"], 3);

        let chat = anthropic_response_to_openai_chat(&input).unwrap();
        assert_eq!(chat["choices"][0]["finish_reason"], "stop");
    }

    #[test]
    fn anthropic_response_to_responses_merges_adjacent_text_with_scalar_citations() {
        let input = json!({
            "id": "msg_adjacent_citations",
            "type": "message",
            "role": "assistant",
            "content": [
                {
                    "type": "text",
                    "text": "🙂e\u{301} same ",
                    "citations": [{
                        "type": "web_search_result_location",
                        "url": "https://example.test/unicode",
                        "title": "Unicode",
                        "cited_text": "🙂e\u{301}"
                    }]
                },
                {
                    "type": "text",
                    "text": "same same",
                    "citations": [
                        {
                            "type": "web_search_result_location",
                            "url": "https://example.test/first",
                            "title": "First",
                            "cited_text": "same"
                        },
                        {
                            "type": "web_search_result_location",
                            "url": "https://example.test/second",
                            "title": "Second",
                            "cited_text": "same"
                        }
                    ]
                },
                {"type": "text", "text": "!"},
                {"type": "thinking", "thinking": "boundary", "signature": "sig"},
                {"type": "text", "text": "tail"},
                {"type": "tool_use", "id": "toolu_1", "name": "lookup", "input": {}},
                {"type": "text", "text": "after tool"}
            ],
            "model": "claude-sonnet-4",
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 1, "output_tokens": 2}
        });

        let output = anthropic_response_to_openai_responses(&input).unwrap();
        assert_eq!(
            output["output_text"],
            "🙂e\u{301} same same same!tailafter tool"
        );
        assert_eq!(output["output"].as_array().unwrap().len(), 5);
        assert_eq!(output.pointer("/output/0/type"), Some(&json!("message")));
        assert_eq!(
            output.pointer("/output/0/content/0/text"),
            Some(&json!("🙂e\u{301} same same same!"))
        );
        assert_eq!(
            output
                .pointer("/output/0/content")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(1)
        );
        let annotations = output
            .pointer("/output/0/content/0/annotations")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(annotations.len(), 3);
        assert_eq!(annotations[0]["start_index"], 0);
        assert_eq!(annotations[0]["end_index"], 3);
        assert_eq!(annotations[1]["start_index"], 9);
        assert_eq!(annotations[1]["end_index"], 13);
        assert_eq!(annotations[2]["start_index"], 14);
        assert_eq!(annotations[2]["end_index"], 18);
        assert_eq!(output.pointer("/output/1/type"), Some(&json!("reasoning")));
        assert_eq!(
            output.pointer("/output/2/content/0/text"),
            Some(&json!("tail"))
        );
        assert_eq!(
            output.pointer("/output/3/type"),
            Some(&json!("function_call"))
        );
        assert_eq!(
            output.pointer("/output/4/content/0/text"),
            Some(&json!("after tool"))
        );
    }

    #[test]
    fn stream_finish_reason_matrix_maps_to_downstream_protocols() {
        let chat_to_gemini = openai_chat_stream_to_gemini(&json!({
            "choices": [{"index": 0, "delta": {}, "finish_reason": "length"}]
        }));
        assert_eq!(
            chat_to_gemini,
            vec![StreamFrame::json(json!({
                "candidates": [{"finishReason": "MAX_TOKENS"}]
            }))]
        );

        let responses_to_chat = openai_responses_stream_to_chat(&json!({
            "type": "response.completed",
            "response": {
                "id": "resp_tool",
                "model": "gpt-5.5",
                "status": "completed",
                "output": [{"type": "function_call", "call_id": "call_1", "name": "lookup"}]
            }
        }));
        let created = frame_json(&responses_to_chat[0])["created"]
            .as_i64()
            .unwrap();
        assert!(created > 0);
        assert_eq!(
            responses_to_chat[0],
            StreamFrame::json(json!({
                "id": "chatcmpl_tool",
                "object": "chat.completion.chunk",
                "created": created,
                "model": "gpt-5.5",
                "choices": [{
                    "index": 0,
                    "delta": {},
                    "finish_reason": "tool_calls"
                }]
            }))
        );

        let incomplete = json!({
            "type": "response.incomplete",
            "response": {
                "id": "resp_partial_tool",
                "model": "gpt-5.5",
                "status": "incomplete",
                "incomplete_details": {"reason": "content_filter"},
                "output": [{"type": "function_call", "call_id": "call_1", "name": "lookup"}]
            }
        });
        let responses_to_chat = openai_responses_stream_to_chat(&incomplete);
        let StreamPayload::Json(chat_terminal) = &responses_to_chat[0].payload else {
            panic!("expected chat terminal JSON frame");
        };
        assert_eq!(
            chat_terminal.pointer("/choices/0/finish_reason"),
            Some(&json!("content_filter"))
        );
        let responses_to_anthropic = openai_responses_stream_to_anthropic(&incomplete);
        let StreamPayload::Json(anthropic_terminal) = &responses_to_anthropic[0].payload else {
            panic!("expected Anthropic terminal JSON frame");
        };
        assert_eq!(
            anthropic_terminal.pointer("/delta/stop_reason"),
            Some(&json!("refusal"))
        );
    }

    #[test]
    fn responses_lite_additional_custom_tools_and_history_convert_to_chat() {
        let input = json!({
            "model": "gpt-5.6-sol",
            "input": [
                {"type": "additional_tools", "tools": [
                    {"type": "custom", "name": "exec", "description": "Run a command"},
                    {"type": "function", "name": "lookup", "parameters": {"type": "object"}}
                ]},
                {"type": "custom_tool_call", "call_id": "call_1", "name": "exec", "input": "pwd"},
                {"type": "custom_tool_call_output", "call_id": "call_1", "output": [
                    {"type": "input_text", "text": "/tmp"},
                    {"type": "input_text", "text": "\n"}
                ]}
            ]
        });
        let output = openai_responses_to_chat(&input).unwrap();
        assert_eq!(
            output.pointer("/tools/0/function/name"),
            Some(&json!("exec"))
        );
        assert_eq!(
            output.pointer("/tools/0/function/parameters/properties/input/type"),
            Some(&json!("string"))
        );
        assert_eq!(
            output.pointer("/messages/0/tool_calls/0/function/arguments"),
            Some(&json!(r#"{"input":"pwd"}"#))
        );
        assert_eq!(
            output.pointer("/messages/1/content"),
            Some(&json!("/tmp\n"))
        );
        assert_eq!(
            responses_custom_tool_names(&input),
            BTreeSet::from(["exec".to_string()])
        );
    }

    #[test]
    fn grok_extended_tool_history_and_response_round_trip() {
        let mut request = json!({
            "model": "gpt-5.6-sol",
            "tools": [
                {"type": "custom", "name": "exec"},
                {"type": "apply_patch"},
                {"type": "local_shell"}
            ],
            "input": [
                {"type": "custom_tool_call", "call_id": "call_exec", "name": "exec", "input": "pwd"},
                {"type": "custom_tool_call_output", "call_id": "call_exec", "output": "/tmp"},
                {"type": "apply_patch_call", "call_id": "call_patch", "operation": {
                    "type": "update_file", "path": "README.md", "diff": "@@"
                }},
                {"type": "apply_patch_call_output", "call_id": "call_patch", "status": "completed", "output": "Done"},
                {"type": "local_shell_call", "call_id": "call_shell", "action": {
                    "type": "exec", "command": ["git", "status"]
                }},
                {"type": "local_shell_call_output", "call_id": "call_shell", "output": "clean"}
            ]
        });
        let context = responses_tool_context(&request);

        assert!(normalize_grok_responses_tool_compatibility(&mut request).unwrap());
        assert_eq!(request["input"][0]["type"], "function_call");
        assert_eq!(request["input"][0]["name"], "exec");
        assert_eq!(request["input"][1]["type"], "function_call_output");
        assert_eq!(request["input"][2]["name"], APPLY_PATCH_PROXY_NAME);
        assert_eq!(request["input"][4]["name"], LOCAL_SHELL_PROXY_NAME);

        let mut response = json!({
            "id": "resp_1",
            "output": [
                {"id": "fc_exec", "type": "function_call", "status": "completed", "call_id": "call_exec_2", "name": "exec", "arguments": "{\"input\":\"ls\"}"},
                {"id": "fc_patch", "type": "function_call", "status": "completed", "call_id": "call_patch_2", "name": APPLY_PATCH_PROXY_NAME, "arguments": "{\"operation\":{\"type\":\"delete_file\",\"path\":\"old.txt\"}}"},
                {"id": "fc_shell", "type": "function_call", "status": "completed", "call_id": "call_shell_2", "name": LOCAL_SHELL_PROXY_NAME, "arguments": "{\"action\":{\"type\":\"exec\",\"command\":\"pwd\"}}"}
            ]
        });

        restore_grok_responses_tool_items(&mut response, &context);

        assert_eq!(response["output"][0]["type"], "custom_tool_call");
        assert_eq!(response["output"][0]["input"], "ls");
        assert_eq!(response["output"][1]["type"], "apply_patch_call");
        assert_eq!(response["output"][1]["operation"]["path"], "old.txt");
        assert_eq!(response["output"][2]["type"], "local_shell_call");
        assert_eq!(response["output"][2]["action"]["command"], "pwd");
    }

    #[test]
    fn responses_tool_search_name_collision_is_rejected() {
        let error = openai_responses_to_chat(&json!({
            "model": "gpt-5.6-sol",
            "input": "ping",
            "tools": [
                {"type": "tool_search"},
                {"type": "custom", "name": "tool_search"}
            ]
        }))
        .unwrap_err();
        assert!(error.to_string().contains("tool_search conflicts"));

        let output = openai_responses_to_chat(&json!({
            "model": "gpt-5.6-sol",
            "input": "ping",
            "tools": [{"type": "tool_search"}],
            "tool_choice": {"type": "tool_search"}
        }))
        .unwrap();
        assert_eq!(
            output.pointer("/tool_choice/function/name"),
            Some(&json!("tool_search"))
        );
    }

    #[test]
    fn responses_to_anthropic_rejects_hosted_tool_search_before_translation() {
        for request in [
            json!({
                "model": "claude-sonnet-4-6",
                "input": "ping",
                "tools": [{"type": "tool_search", "execution": "server"}]
            }),
            json!({
                "model": "claude-sonnet-4-6",
                "input": [{"type": "tool_search_call", "call_id": "call_1", "execution": "server", "arguments": {"query": "mail"}}],
                "tools": [{"type": "tool_search", "execution": "client"}]
            }),
            json!({
                "model": "claude-sonnet-4-6",
                "input": [{"type": "tool_search_output", "call_id": "call_1", "execution": "server", "tools": []}],
                "tools": [{"type": "tool_search", "execution": "client"}]
            }),
        ] {
            let error = openai_responses_to_anthropic(&request).unwrap_err();
            assert!(error.to_string().contains("hosted tool_search"), "{error}");
        }

        let client = json!({
            "model": "claude-sonnet-4-6",
            "input": "ping",
            "tools": [{"type": "tool_search", "execution": "client"}]
        });
        assert_eq!(
            openai_responses_to_anthropic(&client).unwrap()["tools"][0]["name"],
            "tool_search"
        );
    }

    #[test]
    fn responses_custom_and_function_name_collision_is_rejected() {
        let top_level = json!({
            "model": "gpt-5.6-sol",
            "input": "ping",
            "tools": [
                {"type": "custom", "name": "exec"},
                {"type": "function", "name": "exec", "parameters": {"type": "object"}}
            ]
        });
        let chat_error = openai_responses_to_chat(&top_level).unwrap_err();
        assert!(chat_error
            .to_string()
            .contains("custom tool 'exec' conflicts with a function tool"));

        let additional_tools = json!({
            "model": "gpt-5.6-sol",
            "input": [
                {"role": "user", "content": "ping"},
                {"type": "additional_tools", "tools": [
                    {"type": "custom", "name": "exec"},
                    {"type": "function", "name": "exec", "parameters": {"type": "object"}}
                ]}
            ]
        });
        let anthropic_error = openai_responses_to_anthropic(&additional_tools).unwrap_err();
        assert!(anthropic_error
            .to_string()
            .contains("custom tool 'exec' conflicts with a function tool"));
    }

    #[test]
    fn chat_custom_tool_response_is_restored_to_responses_item() {
        let custom_names = BTreeSet::from(["exec".to_string()]);
        let output = openai_chat_response_to_responses_with_custom_tools(
            &json!({
                "id": "chatcmpl_1",
                "model": "gpt-5.6-sol",
                "choices": [{
                    "finish_reason": "tool_calls",
                    "message": {"role": "assistant", "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "exec", "arguments": "{\"input\":\"pwd\"}"}
                    }]}
                }]
            }),
            &custom_names,
        )
        .unwrap();
        assert_eq!(
            output.pointer("/output/0/type"),
            Some(&json!("custom_tool_call"))
        );
        assert_eq!(output.pointer("/output/0/input"), Some(&json!("pwd")));
    }

    #[test]
    fn qoder_r4_active_response_tool_identity_collisions_fail_in_both_bridges() {
        let long_namespace = "工具".repeat(40);
        let namespace = |group: &str, name: &str| {
            json!({
                "type":"namespace", "name":group,
                "tools":[{"type":"function","name":name,"parameters":{"type":"object"}}]
            })
        };
        for mut tools in [
            vec![namespace("a", "b__c"), namespace("a__b", "c")],
            vec![
                namespace(&long_namespace, "b__c"),
                namespace(&format!("{long_namespace}__b"), "c"),
            ],
            vec![
                json!({"type":"function","name":"browser__js"}),
                namespace("browser", "js"),
            ],
            vec![
                json!({"type":"custom","name":"browser__js"}),
                namespace("browser", "js"),
            ],
            vec![
                json!({"type":"apply_patch"}),
                json!({"type":"function","name":APPLY_PATCH_PROXY_NAME}),
            ],
            vec![
                json!({"type":"local_shell"}),
                json!({"type":"custom","name":LOCAL_SHELL_PROXY_NAME}),
            ],
        ] {
            for _ in 0..2 {
                let request = json!({"model":"qwen3.8-max","input":"read","tools":tools});
                assert!(
                    openai_responses_to_chat(&request).is_err(),
                    "Chat accepted {tools:?}"
                );
                assert!(
                    openai_responses_to_anthropic(&request).is_err(),
                    "Messages accepted {tools:?}"
                );
                let mut grok = request.clone();
                assert!(
                    normalize_grok_responses_tool_compatibility(&mut grok).is_err(),
                    "native compatibility accepted {tools:?}"
                );
                tools.reverse();
            }
        }
    }

    #[test]
    fn qoder_r4_retired_history_names_are_distinct_stable_and_not_callable() {
        let long_namespace = "工具命名空间".repeat(40);
        let pairs = [
            ("one", "a", "b__c"),
            ("two", "a__b", "c"),
            ("three", "retired", "tool_search"),
            ("four", "工具命名空间", "历史函数"),
            ("five", long_namespace.as_str(), "b__c"),
        ];
        let mut expected = None;
        for reversed in [false, true] {
            let mut input = Vec::new();
            let mut order = (0..pairs.len()).collect::<Vec<_>>();
            if reversed {
                order.reverse();
            }
            for index in order {
                let (id, namespace, name) = pairs[index];
                input.push(json!({"type":"function_call","call_id":id,"namespace":namespace,"name":name,"arguments":"{\"literal\":\"a__b__c\"}"}));
                input.push(
                    json!({"type":"function_call_output","call_id":id,"output":"result a__b__c"}),
                );
            }
            let request = json!({
                "model":"qwen3.8-max", "tools":[{"type":"function","name":"a__b__c"},{"type":"tool_search"}],
                "tool_choice":"none", "input":input
            });
            let original = request.clone();
            let chat = openai_responses_to_chat(&request).unwrap();
            let mut names = BTreeMap::new();
            for message in chat["messages"].as_array().unwrap() {
                for call in message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let name = call["function"]["name"].as_str().unwrap();
                    assert!(
                        name.is_ascii() && name.len() <= CHAT_TOOL_NAME_MAX_LEN,
                        "{name}"
                    );
                    assert!(
                        !matches!(name, "a__b__c" | "tool_search"),
                        "history acquired a current identity"
                    );
                    assert_eq!(call["function"]["arguments"], r#"{"literal":"a__b__c"}"#);
                    names.insert(call["id"].as_str().unwrap().to_string(), name.to_string());
                }
            }
            assert_eq!(names.len(), pairs.len());
            assert_eq!(names.values().collect::<BTreeSet<_>>().len(), pairs.len());
            let context = responses_tool_context(&request);
            for name in names.values() {
                assert!(
                    context.tool_kind(name).is_none(),
                    "retired tool acquired response authority"
                );
            }
            let anthropic = openai_responses_to_anthropic(&request).unwrap();
            let anthropic_names = anthropic["messages"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|message| message["content"].as_array().unwrap())
                .filter(|block| block["type"] == "tool_use")
                .map(|block| {
                    (
                        block["id"].as_str().unwrap().to_string(),
                        block["name"].as_str().unwrap().to_string(),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            assert_eq!(names, anthropic_names);
            let mut grok = request.clone();
            normalize_grok_responses_tool_compatibility(&mut grok).unwrap();
            let grok_names = grok["input"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["type"] == "function_call")
                .map(|item| {
                    (
                        item["call_id"].as_str().unwrap().to_string(),
                        item["name"].as_str().unwrap().to_string(),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            assert_eq!(names, grok_names);
            if let Some(expected) = &expected {
                assert_eq!(&names, expected);
            } else {
                expected = Some(names);
            }
            assert_eq!(request, original);
            assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        }
    }

    #[test]
    fn qoder_r4_history_cannot_authorize_undeclared_or_wrong_kind_selectors() {
        for tools in [json!([]), json!([{"type":"tool_search"}])] {
            let request = json!({
                "model":"qwen3.8-max", "tools":tools,
                "tool_choice":{"type":"function","namespace":"retired","name":"read"},
                "input":[
                    {"type":"function_call","call_id":"old","namespace":"retired","name":"read","arguments":"{}"},
                    {"type":"function_call_output","call_id":"old","output":"old result"}
                ]
            });
            assert!(openai_responses_to_chat(&request).is_err());
            assert!(openai_responses_to_anthropic(&request).is_err());
            assert!(normalize_grok_responses_tool_compatibility(&mut request.clone()).is_err());
        }
        let request = json!({"model":"qwen3.8-max","input":"read",
            "tools":[{"type":"custom","name":"read"}],"tool_choice":{"type":"function","name":"read"}});
        assert!(openai_responses_to_chat(&request).is_err());
        assert!(openai_responses_to_anthropic(&request).is_err());
        assert!(normalize_grok_responses_tool_compatibility(&mut request.clone()).is_err());
    }

    #[test]
    fn qoder_r4_explicit_tool_reset_and_opaque_results_do_not_add_declarations() {
        let definition = json!({"type":"function","name":"retired","parameters":{"type":"object"}});
        for reset in [json!([]), Value::Null] {
            let request = json!({
                "model":"qwen3.8-max", "tools":reset,"tool_choice":"none",
                "input":[
                    {"type":"additional_tools","tools":[definition.clone()]},
                    {"type":"tool_search_output","call_id":"search","tools":[definition.clone()],"output":"loaded"},
                    {"type":"function_call","call_id":"old","name":"retired","arguments":"{}"},
                    {"type":"function_call_output","call_id":"old","output":"old result"}
                ]
            });
            for output in [
                openai_responses_to_chat(&request).unwrap(),
                openai_responses_to_anthropic(&request).unwrap(),
            ] {
                assert!(
                    output
                        .get("tools")
                        .is_none_or(|tools| tools.as_array().unwrap().is_empty()),
                    "{output}"
                );
            }
            let mut grok = request.clone();
            normalize_grok_responses_tool_compatibility(&mut grok).unwrap();
            assert!(grok
                .get("tools")
                .is_none_or(|tools| tools.as_array().unwrap().is_empty()));
            assert!(grok["input"][0]["tools"].as_array().unwrap().is_empty());
        }
        let request = json!({
            "model":"qwen3.8-max", "tools":[{"type":"function","name":"read"}],
            "input":[
                {"type":"function_call","call_id":"read","name":"read","arguments":"{}"},
                {"type":"function_call_output","call_id":"read","output":{"type":"additional_tools","tools":[definition]}}
            ]
        });
        let output = openai_responses_to_chat(&request).unwrap();
        assert_eq!(
            output["tools"].as_array().unwrap().len(),
            1,
            "result data became executable"
        );
        for status in [json!("in_progress"), json!("failed"), Value::Null, json!(3)] {
            let request = json!({"input":[{"type":"tool_search_output","call_id":"search","status":status,"tools":[{"type":"function","name":"not_loaded"}]}]});
            assert!(response_tools_from_request(&request).is_empty());
        }
    }

    #[test]
    fn qoder_r4_invalid_history_does_not_get_an_invented_tool_name() {
        for name in ["", " "] {
            let request = json!({"input":[{"type":"function_call","call_id":"old","namespace":"old","name":name,"arguments":"{}"}]});
            assert!(openai_responses_to_chat(&request).is_err());
            assert!(openai_responses_to_anthropic(&request).is_err());
        }
    }

    #[test]
    fn qoder_r4_history_preserves_raw_arguments_and_reserves_kind_and_bare_names() {
        let arguments = "{ \"text\" : \"read__read and tool_search\" }";
        let request = json!({
            "tools":[{"type":"custom","name":"read"},{"type":"function","name":"tool_search"}],
            "input":[
                {"type":"function_call","call_id":"wrong-kind","name":"read","arguments":arguments},
                {"type":"function_call_output","call_id":"wrong-kind","output":"unchanged"},
                {"type":"function_call","call_id":"bare","name":"read__read","arguments":"{}"},
                {"type":"function_call_output","call_id":"bare","output":"unchanged"},
                {"type":"function_call","call_id":"qualified","namespace":"read","name":"read","arguments":"{}"},
                {"type":"function_call_output","call_id":"qualified","output":"unchanged"},
                {"type":"tool_search_call","call_id":"builtin","arguments":{"query":"old"}},
                {"type":"tool_search_output","call_id":"builtin","output":"unchanged"}
            ]
        });
        let context = responses_tool_context(&request);
        let chat = openai_responses_to_chat(&request).unwrap();
        let calls = chat["messages"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|message| {
                message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .collect::<Vec<_>>();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0]["function"]["arguments"], arguments);
        assert_ne!(calls[0]["function"]["name"], "read");
        assert_eq!(calls[1]["function"]["name"], "read__read");
        assert_ne!(calls[2]["function"]["name"], "read__read");
        assert_ne!(calls[3]["function"]["name"], "tool_search");
        for call in calls {
            assert!(context
                .tool_kind(call["function"]["name"].as_str().unwrap())
                .is_none());
        }
        let without_history = responses_tool_context(&json!({"tools":request["tools"]}));
        assert!(context.retained_bytes() > without_history.retained_bytes() + arguments.len());
    }

    #[test]
    fn namespaced_custom_tools_preserve_identity_across_bridges() {
        for field in ["tools", "children"] {
            let mut ns = json!({"type":"namespace","name":"functions"});
            ns[field] = json!([
                {"type":"custom","name":"exec"},
                {"type":"function","name":"wait","parameters":{"type":"object"}}
            ]);
            for dynamic in [false, true] {
                let mut request = json!({"input":[
                    {"type":"custom_tool_call","call_id":"old","namespace":"functions","name":"exec","input":"pwd\n你好"},
                    {"type":"custom_tool_call_output","call_id":"old","output":"ok"}
                ],"tool_choice":{"type":"custom","namespace":"functions","name":"exec"}});
                if dynamic {
                    request["input"]
                        .as_array_mut()
                        .unwrap()
                        .insert(0, json!({"type":"additional_tools","tools":[ns]}));
                } else {
                    request["tools"] = json!([ns]);
                }
                let alias = flatten_namespace_tool_name("functions", "exec");
                let context = responses_tool_context(&request);
                let chat = openai_responses_to_chat(&request).unwrap();
                assert_eq!(chat["tools"][0]["function"]["name"], alias);
                assert_eq!(
                    chat["tools"][0]["function"]["parameters"]["required"],
                    json!(["input"])
                );
                assert_eq!(chat["tool_choice"]["function"]["name"], alias);
                assert_eq!(
                    chat["messages"][0]["tool_calls"][0]["function"]["name"],
                    alias
                );
                let arguments = chat["messages"][0]["tool_calls"][0]["function"]["arguments"]
                    .as_str()
                    .unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(arguments).unwrap()["input"],
                    "pwd\n你好"
                );
                let anthropic = openai_responses_to_anthropic(&request).unwrap();
                assert_eq!(anthropic["tools"][0]["name"], alias);
                assert_eq!(anthropic["tool_choice"]["name"], alias);
                let response = openai_chat_response_to_responses_with_tool_context(&json!({
                    "choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","tool_calls":[
                        {"id":"new","type":"function","function":{"name":alias,"arguments":arguments}}
                    ]}}]
                }), &context).unwrap();
                let item = &response["output"][0];
                assert_eq!(item["type"], "custom_tool_call");
                assert_eq!(item["namespace"], "functions");
                assert_eq!(item["name"], "exec");
                assert_eq!(item["input"], "pwd\n你好");
                let anthropic_response = anthropic_response_to_openai_responses_with_tool_context(&json!({
                    "id":"msg-custom", "content":[{"type":"tool_use","id":"new","name":alias,"input":{"input":"pwd\n你好"}}],"stop_reason":"tool_use"
                }), &context).unwrap();
                assert_eq!(anthropic_response["output"][0]["namespace"], "functions");
                assert_eq!(anthropic_response["output"][0]["type"], "custom_tool_call");
                assert_eq!(anthropic_response["output"][0]["input"], "pwd\n你好");
                let mut wrong = request.clone();
                wrong["tool_choice"]["type"] = json!("function");
                assert!(openai_responses_to_chat(&wrong).is_err());
                let mut missing = request.clone();
                missing["tool_choice"]
                    .as_object_mut()
                    .unwrap()
                    .remove("namespace");
                assert!(openai_responses_to_chat(&missing).is_err());
            }
        }
    }

    #[test]
    fn namespaced_custom_same_names_and_explicit_reset_remain_isolated() {
        let mut request = json!({"input":"hi","tools":[
            {"type":"custom","name":"exec"},
            {"type":"namespace","name":"a","tools":[{"type":"custom","name":"exec"}]},
            {"type":"namespace","name":"b","tools":[{"type":"custom","name":"exec"}]}
        ]});
        let context = responses_tool_context(&request);
        let chat = openai_responses_to_chat(&request).unwrap();
        let names: BTreeSet<_> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), 3);
        for (alias, ns) in [
            ("exec", None),
            ("a__exec", Some("a")),
            ("b__exec", Some("b")),
        ] {
            let item =
                context.response_item("id", "completed", "call", alias, "{\"input\":\"pwd\"}");
            assert_eq!(item["type"], "custom_tool_call");
            assert_eq!(item["namespace"].as_str(), ns);
        }
        request["input"] = json!([
            {"type":"additional_tools","tools":[{"type":"namespace","name":"a","tools":[{"type":"custom","name":"exec"}]}]},
            {"type":"custom_tool_call","call_id":"old","namespace":"a","name":"exec","input":"pwd"},
            {"type":"custom_tool_call_output","call_id":"old","output":"ok"}
        ]);
        request["tools"] = json!([]);
        assert!(openai_responses_to_chat(&request)
            .unwrap()
            .get("tools")
            .is_none());
        request["tool_choice"] = json!({"type":"custom","namespace":"a","name":"exec"});
        assert!(openai_responses_to_chat(&request).is_err());
    }

    #[test]
    fn namespaced_custom_grok_and_invalid_children() {
        let mut request = json!({"input":"hi","tools":[{"type":"namespace","name":"functions","tools":[
            {"type":"custom","name":"exec"},
            {"type":"function","name":"wait","parameters":{"type":"object"}}
        ]}],"tool_choice":{"type":"custom","namespace":"functions","name":"exec"}});
        let context = responses_tool_context(&request);
        assert!(normalize_grok_responses_tool_compatibility(&mut request).unwrap());
        assert_eq!(
            request["tools"][0]["name"],
            flatten_namespace_tool_name("functions", "exec")
        );
        assert_eq!(
            request["tools"][0]["parameters"]["required"],
            json!(["input"])
        );
        let item = context.response_item(
            "id",
            "completed",
            "call",
            request["tools"][0]["name"].as_str().unwrap(),
            "{\"input\":\"pwd\"}",
        );
        assert_eq!(item["namespace"], "functions");
        assert_eq!(item["type"], "custom_tool_call");
        for kind in ["namespace", "web_search", "unknown"] {
            let invalid = json!({"input":"hi","tools":[{"type":"namespace","name":"functions","tools":[{"type":kind,"name":"bad"}]}]});
            assert!(openai_responses_to_chat(&invalid).is_err());
            assert!(openai_responses_to_anthropic(&invalid).is_err());
            assert!(normalize_grok_responses_tool_compatibility(&mut invalid.clone()).is_err());
        }
        let collision = json!({"input":"hi","tools":[{"type":"namespace","name":"functions","tools":[{"type":"custom","name":"exec"},{"type":"function","name":"exec"}]}]});
        assert!(openai_responses_to_chat(&collision).is_err());
    }

    #[test]
    fn responses_namespace_tools_round_trip_through_chat_and_anthropic() {
        let request = json!({
            "model": "gpt-5.6-sol",
            "tools": [{
                "type": "namespace",
                "name": "mcp_files",
                "tools": [{
                    "type": "function",
                    "name": "read",
                    "description": "Read a file",
                    "parameters": {"type": "object", "properties": {"path": {"type": "string"}}}
                }]
            }],
            "tool_choice": {"type": "function", "name": "read", "namespace": "mcp_files"},
            "input": [
                {
                    "type": "function_call",
                    "call_id": "call_read",
                    "name": "read",
                    "namespace": "mcp_files",
                    "arguments": "{\"path\":\"README.md\"}"
                },
                {"type": "function_call_output", "call_id": "call_read", "output": "contents"}
            ]
        });
        let flat_name = flatten_namespace_tool_name("mcp_files", "read");

        let chat_request = openai_responses_to_chat(&request).unwrap();
        assert_eq!(chat_request["tools"][0]["function"]["name"], flat_name);
        assert_eq!(
            chat_request["messages"][0]["tool_calls"][0]["function"]["name"],
            flat_name
        );
        assert_eq!(chat_request["tool_choice"]["function"]["name"], flat_name);

        let anthropic_request = openai_responses_to_anthropic(&request).unwrap();
        assert_eq!(anthropic_request["tools"][0]["name"], flat_name);
        assert_eq!(
            anthropic_request["messages"][1]["content"][0]["name"],
            flat_name
        );
        assert_eq!(anthropic_request["tool_choice"]["name"], flat_name);

        let context = responses_tool_context(&request);
        let chat_response = openai_chat_response_to_responses_with_tool_context(
            &json!({
                "id": "chatcmpl_namespace",
                "model": "chat",
                "choices": [{
                    "finish_reason": "tool_calls",
                    "message": {"role": "assistant", "tool_calls": [{
                        "id": "call_read",
                        "type": "function",
                        "function": {"name": flat_name, "arguments": "{\"path\":\"README.md\"}"}
                    }]}
                }]
            }),
            &context,
        )
        .unwrap();
        assert_eq!(chat_response["output"][0]["type"], "function_call");
        assert_eq!(chat_response["output"][0]["name"], "read");
        assert_eq!(chat_response["output"][0]["namespace"], "mcp_files");

        let anthropic_response = anthropic_response_to_openai_responses_with_tool_context(
            &json!({
                "id": "msg_namespace",
                "model": "claude",
                "content": [{
                    "type": "tool_use",
                    "id": "call_read",
                    "name": flat_name,
                    "input": {"path": "README.md"}
                }],
                "stop_reason": "tool_use"
            }),
            &context,
        )
        .unwrap();
        assert_eq!(anthropic_response["output"][0]["name"], "read");
        assert_eq!(anthropic_response["output"][0]["namespace"], "mcp_files");
    }

    #[test]
    fn tool_search_responses_are_restored_as_native_calls() {
        let request = json!({
            "model": "gpt-5.6-sol",
            "input": "find email tools",
            "tools": [{"type": "tool_search"}]
        });
        let context = responses_tool_context(&request);
        let chat_response = openai_chat_response_to_responses_with_tool_context(
            &json!({
                "id": "chatcmpl_tool_search",
                "model": "chat",
                "choices": [{
                    "finish_reason": "tool_calls",
                    "message": {"role": "assistant", "tool_calls": [{
                        "id": "call_search",
                        "type": "function",
                        "function": {"name": "tool_search", "arguments": "{\"query\":\"gmail\",\"limit\":5}"}
                    }]}
                }]
            }),
            &context,
        )
        .unwrap();
        assert_eq!(chat_response["output"][0]["type"], "tool_search_call");
        assert_eq!(chat_response["output"][0]["call_id"], "call_search");
        assert_eq!(chat_response["output"][0]["arguments"]["query"], "gmail");
        assert!(chat_response["output"][0].get("name").is_none());

        let fallback = context.response_item(
            "fc_call_fallback",
            "completed",
            "call_fallback",
            "tool_search",
            "not-json",
        );
        assert_eq!(fallback["type"], "tool_search_call");
        assert_eq!(fallback["arguments"], json!({"query": "not-json"}));

        let anthropic_response = anthropic_response_to_openai_responses_with_tool_context(
            &json!({
                "id": "msg_tool_search",
                "model": "claude",
                "content": [{
                    "type": "tool_use",
                    "id": "call_search",
                    "name": "tool_search",
                    "input": {"query": "gmail"}
                }],
                "stop_reason": "tool_use"
            }),
            &context,
        )
        .unwrap();
        assert_eq!(anthropic_response["output"][0]["type"], "tool_search_call");
        assert_eq!(
            anthropic_response["output"][0]["arguments"],
            json!({"query": "gmail"})
        );
    }

    #[test]
    fn tool_search_output_adds_dynamic_namespace_tools() {
        let request = json!({
            "model": "gpt-5.6-sol",
            "tools": [{"type": "tool_search"}],
            "tool_choice": {"type": "function", "name": "search", "namespace": "mcp_mail"},
            "input": [
                {
                    "type": "tool_search_output",
                    "call_id": "call_search",
                    "output": "loaded",
                    "tools": [{
                        "type": "namespace",
                        "name": "mcp_mail",
                        "tools": [{
                            "type": "function",
                            "name": "search",
                            "parameters": {"type": "object", "properties": {}}
                        }]
                    }]
                },
                {"role": "user", "content": "find mail"}
            ]
        });
        let flat_name = flatten_namespace_tool_name("mcp_mail", "search");

        let chat = openai_responses_to_chat(&request).unwrap();
        let chat_names = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
            .collect::<BTreeSet<_>>();
        assert_eq!(
            chat_names,
            BTreeSet::from(["tool_search", flat_name.as_str()])
        );
        assert_eq!(chat["tool_choice"]["function"]["name"], flat_name);

        let anthropic = openai_responses_to_anthropic(&request).unwrap();
        let anthropic_names = anthropic["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Value::as_str))
            .collect::<BTreeSet<_>>();
        assert_eq!(
            anthropic_names,
            BTreeSet::from(["tool_search", flat_name.as_str()])
        );
        assert_eq!(anthropic["tool_choice"]["name"], flat_name);
    }

    #[test]
    fn long_namespace_tool_names_are_stable_and_byte_bounded() {
        let namespace = format!("{}-connector", "\u{754c}".repeat(24));
        let first = flatten_namespace_tool_name(&namespace, "search_messages_with_filters");
        let second = flatten_namespace_tool_name(&namespace, "search_messages_with_filters");
        let different = flatten_namespace_tool_name(&namespace, "search_messages_with_labels");

        assert_eq!(first, second);
        assert_ne!(first, different);
        assert!(first.len() <= CHAT_TOOL_NAME_MAX_LEN);
        assert!(different.len() <= CHAT_TOOL_NAME_MAX_LEN);
        assert!(first.is_char_boundary(first.len()));
    }

    #[test]
    fn responses_reasoning_attaches_forward_and_backfills_trailing_summary() {
        let output = openai_responses_to_chat(&json!({
            "model": "gpt-5.5",
            "input": [
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "before tool"}]
                },
                {
                    "type": "function_call",
                    "call_id": "call_1",
                    "name": "lookup",
                    "arguments": "{}"
                },
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "after tool"}]
                }
            ]
        }))
        .unwrap();

        assert_eq!(
            output.pointer("/messages/0/reasoning_content"),
            Some(&json!("before tool\n\nafter tool"))
        );
        assert_eq!(
            output.pointer("/messages/0/tool_calls/0/function/name"),
            Some(&json!("lookup"))
        );
    }

    #[test]
    fn responses_reasoning_reuses_only_real_content_across_contiguous_tool_rounds() {
        let output = openai_responses_to_chat(&json!({
            "model": "gpt-5.5",
            "reasoning": {"effort": "high"},
            "input": [
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "real reasoning"}]
                },
                {"type": "function_call", "call_id": "call_1", "name": "first", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "one"},
                {"type": "function_call", "call_id": "call_2", "name": "second", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_2", "output": "two"},
                {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "new turn"}]},
                {"type": "function_call", "call_id": "call_3", "name": "third", "arguments": "{}"}
            ]
        }))
        .unwrap();

        assert_eq!(
            output.pointer("/messages/0/reasoning_content"),
            Some(&json!("real reasoning"))
        );
        assert_eq!(
            output.pointer("/messages/2/reasoning_content"),
            Some(&json!("real reasoning"))
        );
        assert!(output.pointer("/messages/5/reasoning_content").is_none());
        assert!(!output.to_string().contains("[reasoning unavailable]"));
    }

    #[test]
    fn responses_reasoning_deduplicates_only_exact_fragments() {
        let output = openai_responses_to_chat(&json!({
            "model": "gpt-5.5",
            "input": [
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "prefix suffix"}]
                },
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "suffix"}]
                },
                {
                    "type": "reasoning",
                    "summary": [{"type": "summary_text", "text": "prefix suffix"}]
                },
                {
                    "type": "function_call",
                    "call_id": "call_1",
                    "name": "lookup",
                    "arguments": "{}"
                }
            ]
        }))
        .unwrap();

        assert_eq!(
            output.pointer("/messages/0/reasoning_content"),
            Some(&json!("prefix suffix\n\nsuffix"))
        );
    }

    #[test]
    fn anthropic_reasoning_only_assistant_history_is_removed() {
        let output = anthropic_to_openai_responses(&json!({
            "model": "claude-sonnet-4",
            "messages": [
                {
                    "role": "assistant",
                    "content": [{
                        "type": "thinking",
                        "thinking": "orphaned",
                        "signature": "provider-signature"
                    }]
                },
                {
                    "role": "user",
                    "content": [{"type": "text", "text": "continue"}]
                }
            ]
        }))
        .unwrap();

        assert!(!output["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item.get("type").and_then(Value::as_str) == Some("reasoning") }));
        assert_eq!(output.pointer("/input/0/role"), Some(&json!("user")));
    }

    #[test]
    fn responses_snapshot_preserves_all_reasoning_summary_fragments() {
        let output = openai_responses_response_to_chat(&json!({
            "id": "resp_reasoning",
            "status": "completed",
            "model": "gpt-5.5",
            "output": [{
                "type": "reasoning",
                "summary": [
                    {"type": "summary_text", "text": "first"},
                    {"type": "reasoning_text", "text": " second"},
                    {"type": "summary_text", "text": " third"}
                ]
            }]
        }))
        .unwrap();

        assert_eq!(
            output.pointer("/choices/0/message/reasoning_content"),
            Some(&json!("first second third"))
        );
    }

    #[test]
    fn openai_reasoning_opaque_payload_round_trips_through_anthropic() {
        let reasoning = json!({
            "id": "rs_opaque",
            "type": "reasoning",
            "summary": [{"type": "summary_text", "text": "visible"}],
            "encrypted_content": "provider-opaque"
        });
        let anthropic = openai_responses_response_to_anthropic(&json!({
            "id": "resp_opaque",
            "status": "completed",
            "output": [reasoning.clone()]
        }))
        .unwrap();
        let restored = anthropic_response_to_openai_responses(&anthropic).unwrap();

        assert_eq!(restored.pointer("/output/0"), Some(&reasoning));
    }

    #[test]
    fn unsigned_anthropic_reasoning_stays_visible_without_opaque_content() {
        let output = anthropic_response_to_openai_responses(&json!({
            "id": "msg_unsigned",
            "model": "claude-sonnet-4",
            "content": [{"type": "thinking", "thinking": "visible only"}],
            "stop_reason": "end_turn"
        }))
        .unwrap();

        assert_eq!(output.pointer("/output/0/type"), Some(&json!("reasoning")));
        assert_eq!(
            output.pointer("/output/0/summary/0/text"),
            Some(&json!("visible only"))
        );
        assert!(output.pointer("/output/0/encrypted_content").is_none());
    }

    #[test]
    fn responses_custom_tools_round_trip_through_anthropic() {
        let request = json!({
            "model": "gpt-5.6-sol",
            "input": [
                {"role": "user", "content": "run pwd"},
                {"type": "additional_tools", "tools": [
                    {"type": "custom", "name": "exec", "description": "Run a command"},
                    {"type": "function", "name": "lookup", "parameters": {
                        "type": "object",
                        "properties": {"query": {"type": "string"}}
                    }}
                ]},
                {"type": "custom_tool_call", "call_id": "call_exec", "name": "exec", "input": "pwd"},
                {"type": "custom_tool_call_output", "call_id": "call_exec", "output": "done"}
            ]
        });

        let anthropic_request = openai_responses_to_anthropic(&request).unwrap();
        assert_eq!(anthropic_request["tools"][0]["name"], "exec");
        assert_eq!(
            anthropic_request["tools"][0]["input_schema"]["properties"]["input"]["type"],
            "string"
        );
        assert_eq!(anthropic_request["tools"][1]["name"], "lookup");
        assert_eq!(
            anthropic_request["messages"][1]["content"][0]["input"]["input"],
            "pwd"
        );
        assert!(anthropic_request["messages"]
            .as_array()
            .unwrap()
            .iter()
            .all(|message| message["content"]
                .as_array()
                .is_some_and(|content| !content.is_empty())));

        let anthropic_response = json!({
            "id": "msg_custom",
            "model": "claude",
            "content": [{
                "type": "tool_use",
                "id": "call_exec",
                "name": "exec",
                "input": {"input": "pwd"}
            }],
            "stop_reason": "tool_use"
        });
        let restored = anthropic_response_to_openai_responses_with_custom_tools(
            &anthropic_response,
            &BTreeSet::from(["exec".to_string()]),
        )
        .unwrap();
        assert_eq!(restored["output"][0]["type"], "custom_tool_call");
        assert_eq!(restored["output"][0]["input"], "pwd");
    }
}
