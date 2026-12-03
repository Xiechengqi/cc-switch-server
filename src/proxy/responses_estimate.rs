//! Compatibility renderer for the public Responses input-token estimate.
//! Only its character count leaves this module. The original tool-directive
//! wording and method identifier are part of the published estimate.
use super::json_schema::{validate_tool_schema, ToolSchemaErrorKind};
use serde_json::{json, Value};

const TOOL_COMMIT_DIRECTIVE: &str = "\
You are serving an OpenAI-compatible API request through Cursor SDK and the outer client has provided executable tools.\n\
The declared client tool names are execution targets, not Cursor SDK builtin names. For local work, call the exact client target through SDK mcp with providerIdentifier \"client\", toolName set to the declared client tool name, and args matching its declared schema.\n\
When a tool is needed to answer (real-time data, web/search lookups, file or project operations), you MUST issue the actual SDK tool call. Do NOT describe what you are about to do as prose and then stop — call the tool.\n\
Answer directly only when no tool is needed.\n\
Do not emit duplicate tool calls: call each operation once, then continue after the tool result is returned.\n\
Never claim that tools are unavailable.";

const LOCAL_TOOL_REQUIRED_DIRECTIVE: &str = "\
\n\nLOCAL TOOL REQUIRED FOR THE LATEST USER REQUEST:\n\
The latest request requires local filesystem or shell execution. The next response is invalid unless it contains exactly one SDK mcp tool call before any prose or progress text.\n\
Use providerIdentifier \"client\" and an exact toolName from the SDK CLIENT TOOL ROUTING MAP, then wait for the outer client to return the tool result.";

const MAX_RESPONSE_TOOL_COUNT: usize = 128;
const MAX_RESPONSE_TOOL_NAMESPACE_DEPTH: usize = 4;
const MAX_RESPONSE_TOOL_TEXT_BYTES: usize = 64 * 1024;

#[derive(Clone, PartialEq)]
struct ToolDefinition {
    name: String,
    description: String,
    input_schema: Value,
}

#[derive(Default)]
struct OpenAiResponseToolInventory {
    tools: Vec<ToolDefinition>,
    registrations: std::collections::HashMap<String, ToolRegistrationSignature>,
}

#[derive(PartialEq)]
struct ToolRegistrationSignature {
    custom: bool,
    description: String,
    schema: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum ExtractedToolChoice {
    #[default]
    Auto,
    None,
    Required,
    Named(String),
}

pub(crate) fn estimate_responses_input_tokens(body: &Value) -> Result<u32, String> {
    validate_explicit_images(body)?;
    validate_explicit_tool_choice(body)?;
    let choice = extract_tool_choice(body);
    let mut tools = openai_response_tool_inventory(body)?.tools;
    validate_mcp_tool_schemas(&tools)?;
    if matches!(choice, ExtractedToolChoice::None) {
        tools.clear();
    }
    let (system, user) = decompose_openai_responses(body);
    let text = match system.filter(|text| !text.trim().is_empty()) {
        Some(system) => format!("{system}\n\n{user}"),
        None => user,
    };
    let mut prompt = enhance_agent_user_text(&text, &choice, &tools, body);
    let items = body
        .get("input")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let outputs = items
        .iter()
        .rev()
        .take_while(|item| {
            matches!(
                item["type"].as_str(),
                Some("function_call_output" | "custom_tool_call_output")
            )
        })
        .collect::<Vec<_>>();
    if outputs.is_empty() {
        if request_requires_local_tool(body, &tools) && tool_commit_enabled() {
            prompt.push_str(LOCAL_TOOL_REQUIRED_DIRECTIVE);
        }
    } else {
        let calls = items
            .iter()
            .filter(|item| {
                matches!(
                    item["type"].as_str(),
                    Some("function_call" | "custom_tool_call")
                )
            })
            .filter_map(|item| {
                item.get("call_id")
                    .or_else(|| item.get("id"))
                    .and_then(Value::as_str)
            })
            .collect::<std::collections::HashSet<_>>();
        if outputs.iter().all(|item| {
            item["call_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty() && id.trim() == id && calls.contains(id))
        }) {
            prompt.push_str("\n\nTOOL CONTINUATION SAFETY:\nThe tool results in this request have already been executed by the client. Continue from those results. Do not repeat an identical tool call or repeat its side effects.");
        }
    }
    let mut characters = prompt.chars().count() as u64;
    for tool in tools {
        characters = characters
            .saturating_add(tool.name.chars().count() as u64)
            .saturating_add(tool.description.chars().count() as u64)
            .saturating_add(tool.input_schema.to_string().len() as u64);
    }
    Ok((characters.saturating_add(3) / 4).min(u64::from(u32::MAX)) as u32)
}

fn validate_mcp_tool_schemas(tools: &[ToolDefinition]) -> Result<(), String> {
    for tool in tools {
        validate_tool_schema(&tool.input_schema).map_err(|error| {
            let reason = match error.kind {
                ToolSchemaErrorKind::InvalidSchema => "invalid_tool_schema",
                ToolSchemaErrorKind::ComplexityLimit => "schema_complexity_limit",
                ToolSchemaErrorKind::Validation => "invalid_tool_schema",
            };
            format!(
                "Cursor tool `{}` schema is invalid ({reason}): {} at {}",
                tool.name, error.message, error.path
            )
        })?;
    }
    Ok(())
}

fn stringify_json_text(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

fn response_tool_output_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let rendered = items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Object(object) => object
                        .get("text")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| Some(Value::Object(object.clone()).to_string())),
                    other if !other.is_null() => Some(other.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if rendered.is_empty() {
                value.to_string()
            } else {
                rendered.join("\n")
            }
        }
        Value::Object(object) => object
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| value.to_string()),
        _ => stringify_json_text(value),
    }
}

fn openai_response_tool_inventory(body: &Value) -> Result<OpenAiResponseToolInventory, String> {
    let mut inventory = OpenAiResponseToolInventory::default();
    if let Some(tools) = body.get("tools").and_then(Value::as_array) {
        for tool in tools {
            collect_openai_response_tool(tool, None, 0, &mut inventory)?;
        }
    }
    if let Some(items) = body.get("input").and_then(Value::as_array) {
        for item in items
            .iter()
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("additional_tools"))
        {
            let tools = item.get("tools").and_then(Value::as_array).ok_or_else(|| {
                "Responses additional_tools item requires a tools array".to_string()
            })?;
            for tool in tools {
                collect_openai_response_tool(tool, None, 0, &mut inventory)?;
            }
        }
    }
    Ok(inventory)
}

fn collect_openai_response_tool(
    tool: &Value,
    namespace: Option<&str>,
    depth: usize,
    inventory: &mut OpenAiResponseToolInventory,
) -> Result<(), String> {
    if inventory.tools.len() >= MAX_RESPONSE_TOOL_COUNT {
        return Err(format!(
            "Responses tool inventory exceeds {MAX_RESPONSE_TOOL_COUNT} tools"
        ));
    }
    let kind = tool
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function");
    if kind == "namespace" {
        if depth >= MAX_RESPONSE_TOOL_NAMESPACE_DEPTH {
            return Err(format!(
                "Responses tool namespace exceeds depth {MAX_RESPONSE_TOOL_NAMESPACE_DEPTH}"
            ));
        }
        let name = response_tool_name(tool)
            .ok_or_else(|| "Responses namespace tool requires a non-empty name".to_string())?;
        let full_namespace = qualify_response_tool_name(namespace, name);
        let children = tool.get("tools").and_then(Value::as_array).ok_or_else(|| {
            format!("Responses namespace `{full_namespace}` requires a tools array")
        })?;
        for child in children {
            collect_openai_response_tool(child, Some(&full_namespace), depth + 1, inventory)?;
        }
        return Ok(());
    }

    let name = response_tool_name(tool)
        .ok_or_else(|| format!("Responses {kind} tool requires a non-empty name"))?;
    let full_name = qualify_response_tool_name(namespace, name);
    if full_name.len() > 256 {
        return Err("Responses tool name exceeds 256 bytes".to_string());
    }
    let description = response_tool_description(tool);
    if description.len() > MAX_RESPONSE_TOOL_TEXT_BYTES {
        return Err(format!(
            "Responses tool `{full_name}` description exceeds {MAX_RESPONSE_TOOL_TEXT_BYTES} bytes"
        ));
    }

    let (definition, custom) = match kind {
        "function" => {
            let parameters = response_function_parameters(tool)
                .unwrap_or_else(|| json!({"type":"object","properties":{}}));
            (
                ToolDefinition {
                    name: full_name.clone(),
                    description,
                    input_schema: parameters,
                },
                false,
            )
        }
        "custom" => {
            let format = tool
                .get("format")
                .and_then(Value::as_object)
                .ok_or_else(|| format!("Responses custom tool `{full_name}` requires format"))?;
            if format.get("type").and_then(Value::as_str) != Some("grammar")
                || format.get("syntax").and_then(Value::as_str) != Some("lark")
            {
                return Err(format!(
                    "Responses custom tool `{full_name}` only supports Lark grammar format"
                ));
            }
            let grammar = format
                .get("definition")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    format!("Responses custom tool `{full_name}` requires grammar definition")
                })?;
            if grammar.is_empty() || grammar.len() > MAX_RESPONSE_TOOL_TEXT_BYTES {
                return Err(format!(
                    "Responses custom tool `{full_name}` grammar must be 1..={MAX_RESPONSE_TOOL_TEXT_BYTES} bytes"
                ));
            }
            let description = format!(
                "{description}\n\nCUSTOM TOOL INPUT CONTRACT:\nCall this tool with a JSON object containing exactly one string field named `input`. The value is the raw custom-tool source and must satisfy this Lark grammar:\n{grammar}"
            );
            let schema = json!({
                "type":"object",
                "properties":{
                    "input":{
                        "type":"string",
                        "description":"Raw custom tool input satisfying the declared Lark grammar"
                    }
                },
                "required":["input"],
                "additionalProperties":false
            });
            (
                ToolDefinition {
                    name: full_name.clone(),
                    description,
                    input_schema: schema,
                },
                true,
            )
        }
        other => {
            return Err(format!(
                "unsupported Responses tool type `{other}` in Cursor AgentService inventory"
            ))
        }
    };

    let normalized = normalize_response_tool_identity(&full_name);
    let signature = ToolRegistrationSignature {
        custom,
        description: definition.description.clone(),
        schema: definition.input_schema.clone(),
    };
    if let Some(existing) = inventory.registrations.get(&normalized) {
        if existing == &signature {
            return Ok(());
        }
        return Err(format!(
            "Responses tool `{full_name}` conflicts with another normalized tool name"
        ));
    }
    inventory.registrations.insert(normalized, signature);
    inventory.tools.push(definition);
    Ok(())
}

fn response_tool_name(tool: &Value) -> Option<&str> {
    tool.get("function")
        .and_then(|function| function.get("name"))
        .or_else(|| tool.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

fn response_tool_description(tool: &Value) -> String {
    tool.get("function")
        .and_then(|function| function.get("description"))
        .or_else(|| tool.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn response_function_parameters(tool: &Value) -> Option<Value> {
    tool.get("function")
        .and_then(|function| function.get("parameters"))
        .or_else(|| tool.get("parameters"))
        .or_else(|| tool.get("input_schema"))
        .cloned()
}

fn qualify_response_tool_name(namespace: Option<&str>, name: &str) -> String {
    match namespace {
        Some(namespace) => format!("{namespace}.{name}"),
        None => name.to_string(),
    }
}

fn normalize_response_tool_identity(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn decompose_openai_responses(body: &Value) -> (Option<String>, String) {
    let mut system_chunks: Vec<String> = Vec::new();
    let mut conversation_lines: Vec<String> = Vec::new();
    let mut latest_user_text: Vec<String> = Vec::new();

    if let Some(instructions) = body.get("instructions").and_then(Value::as_str) {
        system_chunks.push(instructions.to_string());
    }

    // Responses `input` can be:
    //   * a string (single user turn)
    //   * an array of typed input items (messages, function_call,
    //     function_call_output, etc.)
    let input = body.get("input");
    if let Some(input) = input {
        match input {
            Value::String(s) => latest_user_text.push(s.clone()),
            Value::Array(items) => {
                let len = items.len();
                for (idx, item) in items.iter().enumerate() {
                    let kind = item
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("message");
                    let is_last = idx == len - 1;
                    match kind {
                        "message" | "" => {
                            let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
                            let text = openai_responses_content_parts(
                                item.get("content").unwrap_or(&Value::Null),
                            );
                            match role {
                                "system" => {
                                    if !text.is_empty() {
                                        system_chunks.push(text);
                                    }
                                }
                                "user" => {
                                    if !text.is_empty() {
                                        if is_last {
                                            latest_user_text.push(text);
                                        } else {
                                            conversation_lines.push(format!("User: {text}"));
                                        }
                                    }
                                }
                                "assistant" => {
                                    if !text.is_empty() {
                                        conversation_lines.push(format!("Assistant: {text}"));
                                    }
                                }
                                other => {
                                    if !text.is_empty() {
                                        conversation_lines.push(format!("{other}: {text}"));
                                    }
                                }
                            }
                        }
                        "function_call" => {
                            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                            let call_id = item
                                .get("call_id")
                                .or_else(|| item.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let args = item
                                .get("arguments")
                                .and_then(Value::as_str)
                                .unwrap_or("{}");
                            conversation_lines.push(format!(
                                "Assistant called tool {name} ({call_id}) with arguments: {args}"
                            ));
                        }
                        "custom_tool_call" => {
                            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                            let call_id = item
                                .get("call_id")
                                .or_else(|| item.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let input = item.get("input").and_then(Value::as_str).unwrap_or("");
                            conversation_lines.push(format!(
                                "Assistant called custom tool {name} ({call_id}) with input: {input}"
                            ));
                        }
                        "function_call_output" | "custom_tool_call_output" => {
                            let call_id = item
                                .get("call_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let output = item
                                .get("output")
                                .map(response_tool_output_text)
                                .unwrap_or_default();
                            conversation_lines.push(format!("Tool result ({call_id}): {output}"));
                        }
                        "compaction" => {
                            if let Some(summary) = item
                                .get("encrypted_content")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|summary| !summary.is_empty())
                            {
                                conversation_lines
                                    .push(format!("Prior conversation compaction: {summary}"));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    let user_text = if conversation_lines.is_empty() {
        latest_user_text.join("\n")
    } else {
        let mut all = conversation_lines;
        if !latest_user_text.is_empty() {
            all.push(format!("User: {}", latest_user_text.join("\n")));
        }
        all.join("\n\n")
    };
    let system_prompt = if system_chunks.is_empty() {
        None
    } else {
        Some(system_chunks.join("\n\n"))
    };
    (system_prompt, user_text)
}

fn openai_responses_content_parts(v: &Value) -> String {
    let mut texts = Vec::new();
    match v {
        Value::String(s) => texts.push(s.clone()),
        Value::Array(arr) => {
            for part in arr {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "input_text" | "text" | "output_text" => {
                        if let Some(t) = part.get("text").and_then(Value::as_str) {
                            texts.push(t.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    texts.join("\n")
}

fn validate_explicit_images(body: &Value) -> Result<(), String> {
    const INVALID: &str = "Cursor image input is missing, malformed, or unsupported";
    let valid_url = |url: Option<&str>| {
        url.is_some_and(|url| {
            crate::proxy::remote_image::is_data_image_uri(url)
                || crate::proxy::remote_image::is_http_image_url(url)
        })
    };
    for item in body
        .get("input")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if item.get("type").and_then(Value::as_str) == Some("input_image")
            || item.get("content").is_some_and(|content| {
                content.get("type").and_then(Value::as_str) == Some("input_image")
            })
        {
            return Err(INVALID.to_string());
        }
        let is_message = matches!(
            item.get("type").and_then(Value::as_str),
            None | Some("message") | Some("")
        );
        for part in item
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if part.get("type").and_then(Value::as_str) != Some("input_image") {
                continue;
            }
            if !is_message {
                return Err(INVALID.to_string());
            }
            let url = part
                .get("image_url")
                .and_then(Value::as_str)
                .or_else(|| part.get("url").and_then(Value::as_str));
            if !valid_url(url) {
                return Err(INVALID.to_string());
            }
        }
    }
    Ok(())
}

fn validate_explicit_tool_choice(body: &Value) -> Result<(), String> {
    const INVALID: &str =
        "invalid cursor tool_choice: explicit tool selection is malformed or unsupported";
    let Some(choice) = body.get("tool_choice").filter(|choice| !choice.is_null()) else {
        return Ok(());
    };
    if matches!(choice.as_str(), Some("auto" | "none" | "required")) {
        return Ok(());
    }
    let Some(kind) = choice.get("type").and_then(Value::as_str) else {
        return Err(INVALID.to_string());
    };
    if matches!(kind, "auto" | "none" | "required") {
        return Ok(());
    }
    if kind != "function" {
        return Err(INVALID.to_string());
    }
    if choice
        .get("function")
        .is_some_and(|function| !function.is_object())
    {
        return Err(INVALID.to_string());
    }
    let nested = choice.pointer("/function/name");
    let flat = choice.get("name");
    let name = nested.or(flat).and_then(Value::as_str);
    if name.is_none_or(|name| name.trim().is_empty())
        || nested
            .zip(flat)
            .is_some_and(|(nested, flat)| nested != flat)
    {
        return Err(INVALID.to_string());
    }
    Ok(())
}

fn extract_tool_choice(body: &Value) -> ExtractedToolChoice {
    let Some(raw) = body.get("tool_choice") else {
        return ExtractedToolChoice::Auto;
    };
    if raw.as_str() == Some("none") {
        ExtractedToolChoice::None
    } else if raw.as_str() == Some("required") {
        ExtractedToolChoice::Required
    } else if raw.get("type").and_then(Value::as_str) == Some("none") {
        ExtractedToolChoice::None
    } else if raw.get("type").and_then(Value::as_str) == Some("required") {
        ExtractedToolChoice::Required
    } else if raw.get("type").and_then(Value::as_str) == Some("function") {
        let name = raw
            .get("function")
            .and_then(|f| f.get("name"))
            .or_else(|| raw.get("name"))
            .and_then(Value::as_str);
        match name {
            Some(name) => {
                let namespace = raw
                    .get("function")
                    .and_then(|function| function.get("namespace"))
                    .or_else(|| raw.get("namespace"))
                    .and_then(Value::as_str);
                ExtractedToolChoice::Named(qualify_response_tool_name(namespace, name))
            }
            None => ExtractedToolChoice::Auto,
        }
    } else {
        ExtractedToolChoice::Auto
    }
}

fn tool_choice_directive_line(choice: &ExtractedToolChoice) -> &'static str {
    match choice {
        ExtractedToolChoice::Required => {
            "\nYou MUST call at least one of the available tools now; do not answer without calling a tool."
        }
        ExtractedToolChoice::Named(_) => {
            "\nYou MUST call the specified tool now and not any other tool."
        }
        _ => "",
    }
}

fn tool_choice_named_suffix(choice: &ExtractedToolChoice) -> String {
    if let ExtractedToolChoice::Named(name) = choice {
        format!("\nYou MUST call the `{name}` tool now and not any other tool.")
    } else {
        String::new()
    }
}

fn build_output_constraints(body: &Value) -> String {
    let mut constraints: Vec<String> = Vec::new();

    let max_tokens = body
        .get("max_output_tokens")
        .and_then(Value::as_u64)
        .or_else(|| body.get("max_tokens").and_then(Value::as_u64));
    if let Some(n) = max_tokens {
        if n > 0 {
            constraints.push(format!("Keep the answer within about {n} output tokens."));
        }
    }

    if let Some(stop) = body.get("stop") {
        match stop {
            Value::String(s) if !s.is_empty() => {
                constraints.push(format!(
                    "Do not include any text at or after this stop sequence: {s}"
                ));
            }
            Value::Array(arr) => {
                let parts: Vec<&str> = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .collect();
                if !parts.is_empty() {
                    constraints.push(format!(
                        "Stop before any of these sequences: {}",
                        parts.join(", ")
                    ));
                }
            }
            _ => {}
        }
    }

    let fmt = body.get("response_format").or_else(|| body.get("text"));
    if let Some(fmt) = fmt {
        let fmt_type = fmt.get("type").and_then(Value::as_str);
        if fmt_type == Some("json_object") {
            constraints.push(
                "Return a single valid JSON object and no surrounding prose or code fences."
                    .to_string(),
            );
        } else if fmt_type == Some("json_schema") {
            let schema = fmt
                .get("json_schema")
                .and_then(|js| js.get("schema"))
                .or_else(|| fmt.get("schema"));
            constraints.push(format!(
                "Return only valid JSON (no prose or code fences) matching this schema: {}",
                schema
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| fmt.to_string())
            ));
        }
    }

    if constraints.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nOUTPUT CONSTRAINTS:\n{}",
            constraints
                .iter()
                .map(|c| format!("- {c}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

fn tool_commit_enabled() -> bool {
    let configured = std::env::var("TOKENSWITCH_CURSOR_TOOL_DIRECTIVE")
        .or_else(|_| std::env::var("CURSOR_TOOL_DIRECTIVE"))
        .ok();
    tool_commit_enabled_from(configured.as_deref())
}

fn tool_commit_enabled_from(configured: Option<&str>) -> bool {
    configured.is_none_or(|value| {
        !(value == "0" || value.eq_ignore_ascii_case("false") || value.eq_ignore_ascii_case("off"))
    })
}

fn cursor_sdk_tool_routing_directive(tools: &[ToolDefinition]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let routes = tools
        .iter()
        .map(|tool| {
            let provider =
                serde_json::to_string("client").unwrap_or_else(|_| "\"client\"".to_string());
            let tool_name =
                serde_json::to_string(&tool.name).unwrap_or_else(|_| "\"unknown\"".to_string());
            let custom_input = tool
                .input_schema
                .get("properties")
                .and_then(|properties| properties.get("input"))
                .and_then(|input| input.get("type"))
                .and_then(Value::as_str)
                == Some("string")
                && tool
                    .input_schema
                    .get("required")
                    .and_then(Value::as_array)
                    .is_some_and(|required| required.iter().any(|field| field == "input"));
            format!(
                "- SDK mcp: providerIdentifier={provider}, toolName={tool_name}, args {}.",
                if custom_input {
                    "must be a JSON object with the raw custom-tool source in string field `input`"
                } else {
                    "must match the declared client tool schema"
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let preferred_local_route = preferred_local_execution_tool(tools)
        .map(|tool| {
            let provider = serde_json::to_string("client")
                .unwrap_or_else(|_| "\"client\"".to_string());
            let tool_name = serde_json::to_string(&tool.name)
                .unwrap_or_else(|_| "\"exec\"".to_string());
            format!(
                "\nFor local project inspection or changes, prefer SDK mcp with providerIdentifier={provider} and toolName={tool_name}; this is the outer client's unified local execution tool."
            )
        })
        .unwrap_or_default();
    format!(
        "\nSDK CLIENT TOOL ROUTING MAP:\n\
         Emit SDK `mcp` calls using these exact routes; the Server forwards them to the outer client:\n\
         {routes}{preferred_local_route}\n\
         Do not substitute an undeclared SDK builtin, a different tool name, or prose for these routes."
    )
}

fn preferred_local_execution_tool(tools: &[ToolDefinition]) -> Option<&ToolDefinition> {
    let exact_exec = |tool: &&ToolDefinition| tool.name.eq_ignore_ascii_case("exec");
    let functions_exec = |tool: &&ToolDefinition| {
        tool.name.rsplit_once('.').is_some_and(|(namespace, leaf)| {
            namespace.eq_ignore_ascii_case("functions") && leaf.eq_ignore_ascii_case("exec")
        })
    };
    let namespaced_exec = |tool: &&ToolDefinition| {
        tool.name
            .rsplit('.')
            .next()
            .is_some_and(|leaf| leaf.eq_ignore_ascii_case("exec"))
    };

    tools
        .iter()
        .find(exact_exec)
        .or_else(|| tools.iter().find(functions_exec))
        .or_else(|| tools.iter().find(namespaced_exec))
}

fn enhance_agent_user_text(
    user_text: &str,
    tool_choice: &ExtractedToolChoice,
    tools: &[ToolDefinition],
    body: &Value,
) -> String {
    let mut prefix = String::new();
    if !tools.is_empty() && tool_commit_enabled() {
        prefix.push_str(TOOL_COMMIT_DIRECTIVE);
        prefix.push_str(&cursor_sdk_tool_routing_directive(tools));
        if matches!(tool_choice, ExtractedToolChoice::Named(_)) {
            prefix.push_str(&tool_choice_named_suffix(tool_choice));
        } else {
            prefix.push_str(tool_choice_directive_line(tool_choice));
        }
        prefix.push_str("\n\n");
    }
    let constraints = build_output_constraints(body);
    if prefix.is_empty() && constraints.is_empty() {
        user_text.to_string()
    } else {
        format!("{prefix}{user_text}{constraints}")
    }
}

fn request_requires_local_tool(body: &Value, tools: &[ToolDefinition]) -> bool {
    if tools.is_empty() {
        return false;
    }
    let user_turns = current_user_turns(body);
    let Some(latest) = user_turns.last().map(String::as_str) else {
        return false;
    };
    if explicitly_requests_declared_tool(latest, tools) || local_project_intent(latest) {
        return true;
    }
    if !elliptical_local_followup(latest) {
        return false;
    }
    // Terse agent follow-ups often omit the repository noun entirely. Walk
    // past earlier terse turns ("details" -> "continue") and inherit only
    // the nearest substantive user task, rather than matching any stale local
    // task in the full conversation.
    user_turns[..user_turns.len().saturating_sub(1)]
        .iter()
        .rev()
        .find(|turn| !elliptical_local_followup(turn))
        .is_some_and(|turn| {
            explicitly_requests_declared_tool(turn, tools) || local_project_intent(turn)
        })
}

fn elliptical_local_followup(text: &str) -> bool {
    let normalized = text
        .trim()
        .trim_end_matches(['.', '。', '!', '！', '?', '？'])
        .trim()
        .to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "continue"
            | "go on"
            | "keep going"
            | "details"
            | "more details"
            | "inspect"
            | "analyze"
            | "analyse"
            | "review"
            | "read"
            | "write"
            | "继续"
            | "接着"
            | "继续分析"
            | "继续解读"
            | "深入"
            | "深入分析"
            | "深入解读"
            | "细节"
            | "更多细节"
            | "细节解读"
            | "分析"
            | "解读"
            | "审查"
            | "读取"
            | "写入"
    )
}

fn explicitly_requests_declared_tool(text: &str, tools: &[ToolDefinition]) -> bool {
    let normalized_text = normalize_tool_request_text(text);
    tools.iter().any(|tool| {
        let normalized_name = normalize_tool_request_text(&tool.name);
        if normalized_name.is_empty() {
            return false;
        }
        normalized_text == normalized_name
            || [
                format!("use{normalized_name}"),
                format!("call{normalized_name}"),
                format!("run{normalized_name}"),
                format!("使用{normalized_name}"),
                format!("调用{normalized_name}"),
                format!("运行{normalized_name}"),
            ]
            .contains(&normalized_text)
    })
}

fn normalize_tool_request_text(value: &str) -> String {
    value
        .trim()
        .trim_end_matches(['.', '。', '!', '！', '?', '？'])
        .chars()
        .filter(|character| !character.is_whitespace() && *character != '`')
        .flat_map(char::to_lowercase)
        .collect()
}

fn current_user_turns(body: &Value) -> Vec<String> {
    match body.get("input") {
        Some(Value::String(text)) if !text.trim().is_empty() => vec![text.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter(|item| {
                item.get("type")
                    .and_then(Value::as_str)
                    .is_none_or(|kind| kind == "message")
                    && item.get("role").and_then(Value::as_str).unwrap_or("user") == "user"
            })
            .filter_map(|item| {
                let text =
                    openai_responses_content_parts(item.get("content").unwrap_or(&Value::Null));
                (!text.trim().is_empty()).then_some(text)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn local_project_intent(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let local_signal = [
        "current project",
        "current directory",
        "this project",
        "repository",
        "repo",
        "codebase",
        "recent commit",
        "git history",
        "当前项目",
        "当前目录",
        "这个项目",
        "本项目",
        "仓库",
        "代码库",
        "项目结构",
        "最近提交",
        "提交记录",
    ]
    .iter()
    .any(|signal| lower.contains(signal));
    let action_signal = [
        "inspect",
        "analyze",
        "analyse",
        "review",
        "read",
        "summarize",
        "explain",
        "implement",
        "modify",
        "test",
        "查看",
        "读取",
        "分析",
        "解读",
        "审查",
        "总结",
        "实现",
        "修改",
        "测试",
    ]
    .iter()
    .any(|signal| lower.contains(signal));
    local_signal && action_signal
}
