use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::request_memory::{
    retained_json_bytes, RequestMemoryBudget, RequestMemoryComponent, RequestMemoryError,
    RequestMemoryReservation,
};
use crate::infra::resident_memory::{
    process_resident_memory, serialized_json_bytes, ResidentMemoryBudget, ResidentMemoryReservation,
};

const MAX_ENTRIES: usize = 2_048;
const MAX_TURNS_PER_ENTRY: usize = 256;
const MAX_ITEMS_PER_ENTRY: usize = 4_096;
const MAX_BYTES_PER_ENTRY: usize = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const MAX_SIGNATURE_BYTES: usize = 1024 * 1024;
const MAX_STREAM_BUFFER_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const REPLAY_TTL_MS: i64 = 60 * 60 * 1_000;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AntigravityReplayScope(String);

impl fmt::Debug for AntigravityReplayScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AntigravityReplayScope(<redacted>)")
    }
}

impl AntigravityReplayScope {
    pub(crate) fn ownership_digest(&self) -> [u8; 32] {
        Sha256::digest(self.0.as_bytes()).into()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn derive(
        app: &str,
        provider_id: &str,
        provider_revision: u64,
        runtime_fingerprint: &str,
        account_id: &str,
        auth_identity_generation: u64,
        token_refresh_generation: u64,
        share_id: &str,
        user_namespace: &str,
        session_id: &str,
        model_family: &str,
        upstream_plane: &str,
    ) -> Option<Self> {
        let values = [
            app,
            provider_id,
            runtime_fingerprint,
            account_id,
            share_id,
            user_namespace,
            session_id,
            model_family,
            upstream_plane,
        ];
        if values.iter().any(|value| value.trim().is_empty()) {
            return None;
        }
        let mut hasher = Sha256::new();
        hasher.update(b"tokenswitch-client:antigravity-reasoning-replay:v1\0");
        for value in [
            app,
            provider_id,
            &provider_revision.to_string(),
            runtime_fingerprint,
            account_id,
            &auth_identity_generation.to_string(),
            &token_refresh_generation.to_string(),
            share_id,
            user_namespace,
            session_id,
            model_family,
            upstream_plane,
        ] {
            hasher.update((value.len() as u64).to_be_bytes());
            hasher.update(value.as_bytes());
        }
        Some(Self(format!(
            "antigravity-replay-v1:{}",
            hex::encode(hasher.finalize())
        )))
    }
}

pub(crate) fn user_namespace(user_identity: &str) -> Option<String> {
    let normalized = user_identity.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return None;
    }
    let digest = Sha256::digest(normalized.as_bytes());
    Some(format!("principal_{}", hex::encode(&digest[..16])))
}

pub(crate) fn model_family(model: &str) -> Option<String> {
    let mut normalized = model.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 160 || normalized.contains("claude") {
        return None;
    }
    if !(normalized.contains("gemini")
        || normalized.contains("flash")
        || normalized.contains("agent"))
    {
        return None;
    }
    if let Some((base, _)) = normalized.split_once('(') {
        normalized = base.trim_end().to_string();
    }
    for suffix in ["-minimal", "-low", "-medium", "-high", "-max"] {
        if let Some(base) = normalized.strip_suffix(suffix) {
            normalized = base.to_string();
            break;
        }
    }
    (!normalized.is_empty()).then_some(normalized)
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct AntigravityReplayChain {
    turns: Vec<ReplayTurn>,
}

impl fmt::Debug for AntigravityReplayChain {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AntigravityReplayChain")
            .field("turns", &self.turns.len())
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct ReplayTurn {
    base_history_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    candidate_content_hash: Option<String>,
    items: Vec<ReplayItem>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ReplayItem {
    FunctionCall {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        name: String,
        args: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        thought_signature: Option<String>,
        occurrence: usize,
    },
    SignedPart {
        target_kind: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        target_hash: Option<String>,
        thought_signature: String,
        occurrence: usize,
    },
}

impl ReplayItem {
    fn signature(&self) -> Option<&str> {
        match self {
            Self::FunctionCall {
                thought_signature, ..
            } => thought_signature.as_deref(),
            Self::SignedPart {
                thought_signature, ..
            } => Some(thought_signature),
        }
    }
}

struct ReplayEntry {
    chain: Option<AntigravityReplayChain>,
    recorded_at_ms: i64,
    expires_at_ms: i64,
    generation: u64,
    bytes: usize,
    _memory: ResidentMemoryReservation,
}

impl fmt::Debug for ReplayEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReplayEntry")
            .field("present", &self.chain.is_some())
            .field("recorded_at_ms", &self.recorded_at_ms)
            .field("expires_at_ms", &self.expires_at_ms)
            .field("generation", &self.generation)
            .field("bytes", &self.bytes)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AntigravityReplaySnapshot {
    generation: u64,
    bytes: usize,
}

impl AntigravityReplaySnapshot {
    pub(crate) fn generation(self) -> u64 {
        self.generation
    }

    pub(crate) fn retained_bytes(self) -> usize {
        self.bytes
    }
}

#[derive(Default)]
struct ReplayStore {
    entries: BTreeMap<AntigravityReplayScope, ReplayEntry>,
    next_generation: u64,
    total_bytes: usize,
}

pub(crate) struct AntigravityReplayCache {
    store: Mutex<ReplayStore>,
    parent: ResidentMemoryBudget,
}

impl fmt::Debug for AntigravityReplayCache {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AntigravityReplayCache(<opaque>)")
    }
}

impl Default for AntigravityReplayCache {
    fn default() -> Self {
        Self::with_parent(process_resident_memory())
    }
}

impl AntigravityReplayCache {
    fn with_parent(parent: ResidentMemoryBudget) -> Self {
        Self {
            store: Mutex::new(ReplayStore::default()),
            parent,
        }
    }

    pub(crate) async fn get_accounted(
        &self,
        scope: &AntigravityReplayScope,
        now_ms: i64,
        request_memory: Option<&RequestMemoryBudget>,
    ) -> Result<
        (
            Option<AntigravityReplayChain>,
            AntigravityReplaySnapshot,
            Option<RequestMemoryReservation>,
        ),
        RequestMemoryError,
    > {
        let mut store = self.store.lock().await;
        prune_expired(&mut store, now_ms);
        if !store.entries.contains_key(scope)
            && !reserve_tombstone(&mut store, scope.clone(), now_ms, &self.parent)
        {
            // No admitted CAS owner means this optional miss cannot publish.
            return Ok((
                None,
                AntigravityReplaySnapshot {
                    generation: next_generation(&mut store),
                    bytes: 0,
                },
                None,
            ));
        }
        let entry = store
            .entries
            .get_mut(scope)
            .expect("replay miss must be fenced by a tombstone");
        entry.recorded_at_ms = now_ms;
        entry.expires_at_ms = now_ms.saturating_add(REPLAY_TTL_MS);
        let snapshot = AntigravityReplaySnapshot {
            generation: entry.generation,
            bytes: entry
                .chain
                .as_ref()
                .map_or(0, AntigravityReplayChain::retained_bytes),
        };
        // Admit the independent request copy while still borrowing the entry.
        let memory = request_memory
            .map(|budget| {
                budget.reserve(
                    RequestMemoryComponent::ReasoningReplay,
                    snapshot.retained_bytes(),
                )
            })
            .transpose()?;
        Ok((entry.chain.clone(), snapshot, memory))
    }

    #[cfg(test)]
    pub(crate) async fn get(
        &self,
        scope: &AntigravityReplayScope,
        now_ms: i64,
    ) -> (Option<AntigravityReplayChain>, AntigravityReplaySnapshot) {
        let (chain, snapshot, _) = self
            .get_accounted(scope, now_ms, None)
            .await
            .expect("unbudgeted fixture read cannot fail");
        (chain, snapshot)
    }

    pub(crate) async fn replace_if_unchanged(
        &self,
        scope: AntigravityReplayScope,
        snapshot: AntigravityReplaySnapshot,
        chain: AntigravityReplayChain,
        now_ms: i64,
    ) -> bool {
        let Some(bytes) = valid_chain_bytes(&chain) else {
            return false;
        };
        let mut store = self.store.lock().await;
        prune_expired(&mut store, now_ms);
        if store.entries.get(&scope).map(|entry| entry.generation) != Some(snapshot.generation) {
            return false;
        }
        remove_entry(&mut store, &scope);
        let Some(memory) = self
            .parent
            .reserve(entry_retained_bytes(&scope, chain.retained_bytes()))
        else {
            // A failed replacement must not make the old proof visible again.
            return false;
        };
        let generation = next_generation(&mut store);
        store.total_bytes = store.total_bytes.saturating_add(bytes);
        store.entries.insert(
            scope,
            ReplayEntry {
                chain: Some(chain),
                recorded_at_ms: now_ms,
                expires_at_ms: now_ms.saturating_add(REPLAY_TTL_MS),
                generation,
                bytes,
                _memory: memory,
            },
        );
        enforce_limits(&mut store);
        true
    }

    pub(crate) async fn delete_if_unchanged(
        &self,
        scope: &AntigravityReplayScope,
        snapshot: AntigravityReplaySnapshot,
        now_ms: i64,
    ) -> bool {
        let mut store = self.store.lock().await;
        if store.entries.get(scope).map(|entry| entry.generation) != Some(snapshot.generation) {
            return false;
        }
        remove_entry(&mut store, scope);
        reserve_tombstone(&mut store, scope.clone(), now_ms, &self.parent);
        true
    }
}

fn next_generation(store: &mut ReplayStore) -> u64 {
    store.next_generation = store.next_generation.saturating_add(1).max(1);
    store.next_generation
}

fn entry_retained_bytes(scope: &AntigravityReplayScope, chain_bytes: usize) -> usize {
    std::mem::size_of::<(AntigravityReplayScope, ReplayEntry)>()
        .saturating_add(std::mem::size_of::<usize>() * 2)
        .saturating_mul(12)
        .saturating_add(scope.0.capacity())
        .saturating_add(chain_bytes)
}

fn reserve_tombstone(
    store: &mut ReplayStore,
    scope: AntigravityReplayScope,
    now_ms: i64,
    parent: &ResidentMemoryBudget,
) -> bool {
    let Some(memory) = parent.reserve(entry_retained_bytes(&scope, 0)) else {
        return false;
    };
    let generation = next_generation(store);
    store.entries.insert(
        scope,
        ReplayEntry {
            chain: None,
            recorded_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(REPLAY_TTL_MS),
            generation,
            bytes: 0,
            _memory: memory,
        },
    );
    enforce_limits(store);
    true
}

fn remove_entry(store: &mut ReplayStore, scope: &AntigravityReplayScope) {
    if let Some(entry) = store.entries.remove(scope) {
        store.total_bytes = store.total_bytes.saturating_sub(entry.bytes);
    }
}

fn prune_expired(store: &mut ReplayStore, now_ms: i64) {
    store
        .entries
        .retain(|_, entry| entry.expires_at_ms > now_ms);
    store.total_bytes = store.entries.values().map(|entry| entry.bytes).sum();
}

fn enforce_limits(store: &mut ReplayStore) {
    while store.entries.len() > MAX_ENTRIES || store.total_bytes > MAX_TOTAL_BYTES {
        let Some(oldest) = store
            .entries
            .iter()
            .min_by_key(|(_, entry)| (entry.recorded_at_ms, entry.generation))
            .map(|(scope, _)| scope.clone())
        else {
            break;
        };
        remove_entry(store, &oldest);
    }
}

fn valid_chain_bytes(chain: &AntigravityReplayChain) -> Option<usize> {
    if chain.turns.is_empty() || chain.turns.len() > MAX_TURNS_PER_ENTRY {
        return None;
    }
    let item_count = chain
        .turns
        .iter()
        .map(|turn| turn.items.len())
        .sum::<usize>();
    if item_count == 0 || item_count > MAX_ITEMS_PER_ENTRY {
        return None;
    }
    serialized_json_bytes(chain, MAX_BYTES_PER_ENTRY)
}

impl AntigravityReplayChain {
    pub(crate) fn retained_bytes(&self) -> usize {
        self.turns.iter().fold(
            std::mem::size_of::<Self>().saturating_add(
                self.turns
                    .capacity()
                    .saturating_mul(std::mem::size_of::<ReplayTurn>()),
            ),
            |bytes, turn| {
                turn.items.iter().fold(
                    bytes
                        .saturating_add(turn.base_history_hash.capacity())
                        .saturating_add(
                            turn.candidate_content_hash
                                .as_ref()
                                .map_or(0, String::capacity),
                        )
                        .saturating_add(
                            turn.items
                                .capacity()
                                .saturating_mul(std::mem::size_of::<ReplayItem>()),
                        ),
                    |bytes, item| {
                        bytes.saturating_add(match item {
                            ReplayItem::FunctionCall {
                                id,
                                name,
                                args,
                                thought_signature,
                                ..
                            } => id
                                .as_ref()
                                .map_or(0, String::capacity)
                                .saturating_add(name.capacity())
                                .saturating_add(retained_json_bytes(args))
                                .saturating_add(
                                    thought_signature.as_ref().map_or(0, String::capacity),
                                ),
                            ReplayItem::SignedPart {
                                target_kind,
                                target_hash,
                                thought_signature,
                                ..
                            } => target_kind
                                .capacity()
                                .saturating_add(target_hash.as_ref().map_or(0, String::capacity))
                                .saturating_add(thought_signature.capacity()),
                        })
                    },
                )
            },
        )
    }
}

pub(crate) struct ReplayApplyResult {
    pub(crate) body: Bytes,
    pub(crate) applied: bool,
    pub(crate) context_mismatch: bool,
}

pub(crate) fn apply_replay(
    body: &[u8],
    chain: &AntigravityReplayChain,
    route: super::ProxyRoute,
) -> ReplayApplyResult {
    let Ok(mut document) = serde_json::from_slice::<Value>(body) else {
        return unchanged(body, false);
    };
    let Some(contents) = request_contents_mut(&mut document) else {
        return unchanged(body, false);
    };
    let mut applied = false;
    let mut context_mismatch = false;
    // Consecutive alternatives belong to the same model turn. Select against
    // the unmodified history, so an earlier match cannot hide an ambiguous one.
    for alternatives in chain
        .turns
        .chunk_by(|left, right| left.base_history_hash == right.base_history_hash)
    {
        let Some(index) = (0..contents.len())
            .find(|&i| history_hash(&contents[..i]) == alternatives[0].base_history_hash)
        else {
            context_mismatch = true;
            continue;
        };
        let current = &contents[index..];
        let model_turn = current[0].get("role").and_then(Value::as_str) == Some("model");
        let content_hash =
            (model_turn && alternatives.len() > 1).then(|| history_hash(&current[..1]));
        let exact = content_hash.as_ref().filter(|hash| {
            alternatives
                .iter()
                .any(|turn| turn.candidate_content_hash.as_ref() == Some(*hash))
        });
        let mut matches = alternatives.iter().filter_map(|turn| {
            if let Some(hash) = exact {
                if turn.candidate_content_hash.as_ref() != Some(hash) {
                    return None;
                }
            }
            let patch = if model_turn {
                if alternatives.len() > 1
                    && exact.is_none()
                    && function_call_items(&turn.items).is_empty()
                {
                    return None;
                }
                CandidatePatch::Model(patch_model_content(&current[0], &turn.items)?)
            } else {
                CandidatePatch::Results(match_tool_results(
                    current,
                    &turn.items,
                    route == super::ProxyRoute::ClaudeMessages,
                )?)
            };
            Some((turn, patch))
        });
        let Some((turn, patch)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() || !turn.items.iter().any(|item| item.signature().is_some()) {
            continue;
        }
        match patch {
            CandidatePatch::Model(model) => {
                if contents[index] != model {
                    contents[index] = model;
                    applied = true;
                }
            }
            CandidatePatch::Results(patches) => {
                for patch in patches {
                    contents[index + patch.message]["parts"][patch.part][patch.envelope]
                        [patch.field] = json!(patch.value);
                }
                contents.insert(index, minimal_model_content(&turn.items));
                applied = true;
            }
        }
    }
    if !applied {
        return unchanged(body, context_mismatch);
    }
    match serde_json::to_vec(&document) {
        Ok(encoded) => ReplayApplyResult {
            body: Bytes::from(encoded),
            applied: true,
            context_mismatch,
        },
        Err(_) => unchanged(body, context_mismatch),
    }
}

fn unchanged(body: &[u8], context_mismatch: bool) -> ReplayApplyResult {
    ReplayApplyResult {
        body: Bytes::copy_from_slice(body),
        applied: false,
        context_mismatch,
    }
}

fn request_contents_mut(document: &mut Value) -> Option<&mut Vec<Value>> {
    if document.get("request").is_some() {
        document.pointer_mut("/request/contents")?.as_array_mut()
    } else {
        document.get_mut("contents")?.as_array_mut()
    }
}

fn request_contents(document: &Value) -> Option<&[Value]> {
    if document.get("request").is_some() {
        document.pointer("/request/contents")?.as_array()
    } else {
        document.get("contents")?.as_array()
    }
    .map(Vec::as_slice)
}

fn history_hash(contents: &[Value]) -> String {
    let canonical = Value::Array(contents.iter().map(canonical_history_content).collect());
    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(b"tokenswitch-client:antigravity-history:v1\0");
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn canonical_history_content(content: &Value) -> Value {
    let mut content = canonical_history_value(content);
    if let Some(object) = content.as_object_mut() {
        object.remove("cache_control");
        if let Some(parts) = object.get_mut("parts").and_then(Value::as_array_mut) {
            for part in parts {
                let consistent = native_signature(part).is_ok();
                let Some(part) = part.as_object_mut() else {
                    continue;
                };
                // Ignore replay metadata only at Gemini part positions. Tool
                // arguments and results may contain identical business keys.
                part.remove("cache_control");
                if !consistent {
                    continue;
                }
                part.remove("thoughtSignature");
                part.remove("thought_signature");
                if let Some(extra) = part.get_mut("extra_content").and_then(Value::as_object_mut) {
                    if let Some(google) = extra.get_mut("google").and_then(Value::as_object_mut) {
                        google.remove("thought_signature");
                        google.remove("thoughtSignature");
                        if google.is_empty() {
                            extra.remove("google");
                        }
                    }
                    if extra.is_empty() {
                        part.remove("extra_content");
                    }
                }
            }
        }
    }
    content
}

fn canonical_history_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut sorted = BTreeMap::new();
            for (key, child) in object {
                sorted.insert(key.clone(), canonical_history_value(child));
            }
            Value::Object(Map::from_iter(sorted))
        }
        Value::Array(array) => Value::Array(array.iter().map(canonical_history_value).collect()),
        _ => value.clone(),
    }
}

// Two different, valid vendor signatures cannot authorize the same part.
fn native_signature(part: &Value) -> Result<Option<&str>, ()> {
    let mut values = [
        part.get("thoughtSignature"),
        part.get("thought_signature"),
        part.pointer("/extra_content/google/thoughtSignature"),
        part.pointer("/extra_content/google/thought_signature"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .map(str::trim)
    .filter(|signature| (16..=MAX_SIGNATURE_BYTES).contains(&signature.len()));
    let first = values.next();
    if values.any(|value| Some(value) != first) {
        return Err(());
    }
    Ok(first)
}

fn part_target(part: &Value) -> Option<(String, String)> {
    let text = part.get("text").and_then(Value::as_str)?;
    if text.is_empty() {
        return None;
    }
    let kind = if part.get("thought").and_then(Value::as_bool) == Some(true) {
        "thought"
    } else {
        "text"
    };
    let mut hasher = Sha256::new();
    hasher.update(b"tokenswitch-client:antigravity-part:v1\0");
    hasher.update(kind.as_bytes());
    hasher.update([0]);
    hasher.update(text.as_bytes());
    Some((kind.to_string(), hex::encode(hasher.finalize())))
}

fn capture_turn(
    base: &str,
    content: &Value,
    alternatives: bool,
    publishable: bool,
) -> Option<ReplayTurn> {
    if content.get("role").and_then(Value::as_str) != Some("model") {
        return None;
    }
    let parts = content.get("parts")?.as_array()?;
    let mut items = Vec::new();
    let mut function_occurrences = HashMap::<String, usize>::new();
    let mut target_occurrences = HashMap::<(String, String), usize>::new();
    let mut seen_ids = HashSet::<String>::new();
    // Keep the candidate's tool identities for disambiguation even if it cannot sign a replay.
    let publishable = publishable && parts.iter().all(|part| native_signature(part).is_ok());
    for part in parts {
        let signature = native_signature(part)
            .ok()
            .flatten()
            .filter(|_| publishable)
            .map(str::to_string);
        if let Some(call) = part.get("functionCall").and_then(Value::as_object) {
            let name = call.get("name")?.as_str()?.trim();
            if name.is_empty() || name.len() > 256 {
                return None;
            }
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string);
            if id.as_ref().is_some_and(|id| !seen_ids.insert(id.clone())) {
                return None;
            }
            let args = canonical_history_value(call.get("args").unwrap_or(&json!({})));
            let key = format!("{name}\0{}", serde_json::to_string(&args).ok()?);
            let occurrence = function_occurrences.entry(key).or_default();
            items.push(ReplayItem::FunctionCall {
                id,
                name: name.to_string(),
                args,
                thought_signature: signature,
                occurrence: *occurrence,
            });
            *occurrence = occurrence.saturating_add(1);
            continue;
        }
        let Some(signature) = signature else {
            continue;
        };
        if part
            .get("text")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            if let Some(ReplayItem::FunctionCall {
                thought_signature, ..
            }) = items.last_mut()
            {
                if thought_signature.is_none() {
                    *thought_signature = Some(signature);
                    continue;
                }
            }
        }
        let target = part_target(part);
        let (target_kind, target_hash) = target
            .map(|(kind, hash)| (kind, Some(hash)))
            .unwrap_or_else(|| ("carrier".to_string(), None));
        let occurrence = target_hash
            .as_ref()
            .map(|hash| {
                let entry = target_occurrences
                    .entry((target_kind.clone(), hash.clone()))
                    .or_default();
                let current = *entry;
                *entry = entry.saturating_add(1);
                current
            })
            .unwrap_or_default();
        items.push(ReplayItem::SignedPart {
            target_kind,
            target_hash,
            thought_signature: signature,
            occurrence,
        });
    }
    Some(ReplayTurn {
        base_history_hash: base.to_owned(),
        candidate_content_hash: alternatives.then(|| history_hash(std::slice::from_ref(content))),
        items,
    })
}

pub(crate) fn capture_response(
    request_body: &[u8],
    response_body: &[u8],
    previous: Option<&AntigravityReplayChain>,
) -> Option<AntigravityReplayChain> {
    let response = serde_json::from_slice::<Value>(response_body).ok()?;
    let response = response.get("response").unwrap_or(&response);
    let mut candidates = ReplayCandidates::default();
    candidates.observe(response, false).ok()?;
    candidates.capture(request_body, previous)
}

pub(crate) fn response_has_terminal(response_body: &[u8]) -> bool {
    let Ok(response) = serde_json::from_slice::<Value>(response_body) else {
        return false;
    };
    response
        .get("response")
        .unwrap_or(&response)
        .get("candidates")
        .and_then(Value::as_array)
        .is_some_and(|rows| {
            !rows.is_empty()
                && rows.iter().all(|row| {
                    super::gemini_semantics::finish_reason(row)
                        .is_some_and(|reason| reason != "CONTINUATION")
                })
        })
}

pub(crate) fn is_signature_rejection(status: u16, body: &[u8]) -> bool {
    if !matches!(status, 400 | 422) {
        return false;
    }
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    ["thoughtsignature", "thought_signature", "thought signature"]
        .iter()
        .any(|marker| text.contains(marker))
        && ["invalid", "missing", "required", "rejected", "signature"]
            .iter()
            .any(|marker| text.contains(marker))
}

fn function_call_items(items: &[ReplayItem]) -> Vec<&ReplayItem> {
    items
        .iter()
        .filter(|item| matches!(item, ReplayItem::FunctionCall { .. }))
        .collect()
}

fn patch_model_content(content: &Value, items: &[ReplayItem]) -> Option<Value> {
    let mut patched = content.clone();
    let parts = patched.get_mut("parts")?.as_array_mut()?;
    if parts.iter().any(|part| native_signature(part).is_err()) {
        return None;
    }
    let mut matched_functions = 0usize;
    let mut preceding_signature = None;
    let mut signed_call_seen = false;
    for item in items {
        match item {
            ReplayItem::FunctionCall {
                id,
                name,
                args,
                thought_signature,
                occurrence,
            } => {
                let mut seen = 0usize;
                let mut matched = None;
                if let Some(id) = id.as_deref() {
                    for (index, part) in parts.iter().enumerate() {
                        let Some(call) = part.get("functionCall") else {
                            continue;
                        };
                        if call.get("id").and_then(Value::as_str) != Some(id) {
                            continue;
                        }
                        if matched.is_some()
                            || call.get("name").and_then(Value::as_str) != Some(name)
                            || canonical_history_value(call.get("args").unwrap_or(&json!({})))
                                != *args
                        {
                            return None;
                        }
                        matched = Some(index);
                    }
                }
                if matched.is_none() {
                    for (index, part) in parts.iter().enumerate() {
                        let Some(call) = part.get("functionCall") else {
                            continue;
                        };
                        if call.get("name").and_then(Value::as_str) == Some(name)
                            && canonical_history_value(call.get("args").unwrap_or(&json!({})))
                                == *args
                        {
                            if seen == *occurrence {
                                matched = Some(index);
                                break;
                            }
                            seen = seen.saturating_add(1);
                        }
                    }
                }
                let index = matched?;
                let part = &mut parts[index];
                let replay_signature = thought_signature.as_ref().or_else(|| {
                    (!signed_call_seen)
                        .then_some(preceding_signature.as_ref())
                        .flatten()
                });
                if let Some(existing) = native_signature(part).ok()? {
                    if replay_signature.is_some_and(|cached| cached != existing) {
                        return None;
                    }
                } else if let Some(signature) = replay_signature {
                    part["thoughtSignature"] = Value::String(signature.clone());
                }
                signed_call_seen |=
                    replay_signature.is_some() || native_signature(part).ok()?.is_some();
                preceding_signature = None;
                if let Some(id) = id {
                    let call = part.get_mut("functionCall")?.as_object_mut()?;
                    match call.get("id").and_then(Value::as_str) {
                        Some(existing) if existing != id => return None,
                        None => {
                            call.insert("id".to_string(), Value::String(id.clone()));
                        }
                        _ => {}
                    }
                }
                matched_functions = matched_functions.saturating_add(1);
            }
            ReplayItem::SignedPart {
                target_kind,
                target_hash: Some(target_hash),
                thought_signature,
                occurrence,
            } => {
                let mut seen = 0usize;
                let mut found = false;
                for part in parts.iter_mut() {
                    let Some((kind, hash)) = part_target(part) else {
                        continue;
                    };
                    if &kind != target_kind || &hash != target_hash {
                        continue;
                    }
                    if seen != *occurrence {
                        seen = seen.saturating_add(1);
                        continue;
                    }
                    match native_signature(part).ok()? {
                        Some(existing) if existing != thought_signature => return None,
                        None => {
                            part["thoughtSignature"] = Value::String(thought_signature.clone());
                        }
                        _ => {}
                    }
                    found = true;
                    break;
                }
                if target_kind == "thought" {
                    preceding_signature = (!found).then(|| thought_signature.clone());
                }
            }
            ReplayItem::SignedPart {
                target_hash: None,
                thought_signature,
                ..
            } => {
                preceding_signature = Some(thought_signature.clone());
            }
        }
    }
    let required_functions = function_call_items(items).len();
    (required_functions == 0 || matched_functions == required_functions).then_some(patched)
}

enum CandidatePatch<'a> {
    Model(Value),
    Results(Vec<ToolResultPatch<'a>>),
}

struct ToolResultPatch<'a> {
    message: usize,
    part: usize,
    envelope: &'static str,
    field: &'static str,
    value: &'a str,
}

// Validate the entire adjacent result group before modifying the request. A
// result without an ID can use a name only when exactly one unmatched call
// has that name. Explicit IDs are reserved first, independent of reply order.
fn match_tool_results<'a>(
    contents: &[Value],
    items: &'a [ReplayItem],
    from_messages: bool,
) -> Option<Vec<ToolResultPatch<'a>>> {
    let calls = function_call_items(items);
    if calls.is_empty() {
        return None;
    }
    let mut used = HashSet::new();
    let mut without_ids = Vec::new();
    let mut patches = Vec::new();
    let mut first_has_text = false;
    let mut count = 0;
    for (offset, content) in contents.iter().enumerate() {
        if content.get("role").and_then(Value::as_str) != Some("user") {
            break;
        }
        let Some(parts) = content.get("parts").and_then(Value::as_array) else {
            break;
        };
        let has_result = |part: &Value| {
            part.get("functionResponse").is_some() || part.get("function_response").is_some()
        };
        if !parts.iter().any(has_result) {
            break;
        }
        let mixed = parts.iter().any(|part| !has_result(part));
        if offset > 0 && (first_has_text || mixed) {
            return None;
        }
        first_has_text |= mixed;
        for (part_index, part) in parts
            .iter()
            .enumerate()
            .filter(|(_, part)| has_result(part))
        {
            count += 1;
            if count > calls.len() || part.as_object()?.len() != 1 {
                return None;
            }
            let field = if part.get("functionResponse").is_some() {
                "functionResponse"
            } else {
                "function_response"
            };
            let response = part.get(field)?.as_object()?;
            let name = response
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|n| !n.is_empty());
            if let Some(id) = response
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                // Anthropic tool_result supplies only the ID. When the model
                // turn is omitted its converter uses this ID as the wire name.
                let name_from_id = from_messages && name == Some(id);
                let mut candidates =
                    calls
                        .iter()
                        .enumerate()
                        .filter_map(|(index, item)| match item {
                            ReplayItem::FunctionCall {
                                id: Some(call_id),
                                name: call_name,
                                ..
                            } if call_id == id
                                && (name_from_id || name.is_none_or(|name| name == call_name)) =>
                            {
                                Some((index, call_name.as_str()))
                            }
                            _ => None,
                        });
                let (index, call_name) = candidates.next()?;
                if candidates.next().is_some() || !used.insert(index) {
                    return None;
                }
                if name_from_id && call_name != id {
                    patches.push(ToolResultPatch {
                        message: offset,
                        part: part_index,
                        envelope: field,
                        field: "name",
                        value: call_name,
                    });
                }
            } else {
                without_ids.push((offset, part_index, field, name?));
            }
        }
    }
    if count != calls.len() {
        return None;
    }
    for (offset, part, field, name) in without_ids {
        let mut candidates = calls
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match item {
                ReplayItem::FunctionCall {
                    id,
                    name: call_name,
                    ..
                } if name == call_name && !used.contains(&index) => Some((index, id.as_deref())),
                _ => None,
            });
        let (index, id) = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        used.insert(index);
        if let Some(id) = id {
            patches.push(ToolResultPatch {
                message: offset,
                part,
                envelope: field,
                field: "id",
                value: id,
            });
        }
    }
    Some(patches)
}

fn minimal_model_content(items: &[ReplayItem]) -> Value {
    let mut parts = Vec::with_capacity(items.len());
    let mut preceding_carrier = None;
    let mut signed_call_seen = false;
    for item in items {
        match item {
            ReplayItem::FunctionCall {
                id,
                name,
                args,
                thought_signature,
                ..
            } => {
                let mut call = Map::from_iter([
                    ("name".to_string(), Value::String(name.clone())),
                    ("args".to_string(), args.clone()),
                ]);
                if let Some(id) = id {
                    call.insert("id".to_string(), Value::String(id.clone()));
                }
                let mut part = json!({"functionCall": Value::Object(call)});
                let inherited = preceding_carrier
                    .take()
                    .filter(|_| thought_signature.is_none() && !signed_call_seen);
                if inherited.is_some() {
                    // Move the immediately preceding omitted thought's signature onto
                    // the call, as when repairing a client-supplied unsigned model turn.
                    parts.pop();
                }
                if let Some(signature) = thought_signature.as_ref().or(inherited) {
                    part["thoughtSignature"] = Value::String(signature.clone());
                    signed_call_seen = true;
                }
                parts.push(part);
            }
            ReplayItem::SignedPart {
                target_kind,
                target_hash,
                thought_signature,
                ..
            } => {
                preceding_carrier = (target_kind == "thought" || target_hash.is_none())
                    .then_some(thought_signature);
                parts.push(json!({
                    "text": "",
                    "thought": target_kind == "thought",
                    "thoughtSignature": thought_signature,
                }));
            }
        }
    }
    json!({"role": "model", "parts": parts})
}

pub(crate) fn derive_session_id(
    account_id: &str,
    conversation_scope: &str,
    generation: u64,
) -> Option<String> {
    let account_id = account_id.trim();
    let conversation_scope = conversation_scope.trim();
    if account_id.is_empty() || conversation_scope.is_empty() {
        return None;
    }
    let source = format!("{account_id}|{conversation_scope}|{generation}");
    let mut hash = -3_750_763_034_362_895_579_i64;
    for byte in source.bytes() {
        hash = hash.wrapping_mul(1_099_511_628_211_i64);
        hash ^= i64::from(byte);
    }
    Some(hash.to_string())
}

pub(crate) fn apply_session_id(body: &mut Bytes, session_id: &str) -> bool {
    let Ok(mut document) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let Some(request) = document.get_mut("request").and_then(Value::as_object_mut) else {
        return false;
    };
    request.insert(
        "sessionId".to_string(),
        Value::String(session_id.to_string()),
    );
    let Ok(encoded) = serde_json::to_vec(&document) else {
        return false;
    };
    *body = Bytes::from(encoded);
    true
}

pub(crate) fn is_session_accumulation_error(status: u16, body: &[u8]) -> bool {
    if status != 400 {
        return false;
    }
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    (text.contains("input token count exceeds")
        || text.contains("input tokens exceed")
        || text.contains("maximum number of tokens allowed"))
        && (text.contains("1048576") || text.contains("1,048,576"))
}

#[derive(Default)]
struct ReplayCandidate {
    content: Value,
    // Only a normal STOP authorizes a signed continuation.
    publishable: Option<bool>,
}

#[derive(Default)]
struct ReplayCandidates {
    rows: BTreeMap<i64, ReplayCandidate>,
    implicit_index: bool,
}

impl ReplayCandidates {
    fn observe(&mut self, response: &Value, streaming: bool) -> Result<(), ()> {
        let Some(candidates) = response.get("candidates").and_then(Value::as_array) else {
            return Ok(());
        };
        let mut seen = HashSet::new();
        for (position, candidate) in candidates.iter().enumerate() {
            let index =
                super::gemini_semantics::candidate_index(candidate, position).map_err(|_| ())?;
            self.implicit_index |= candidate.get("index").is_none();
            if !seen.insert(index)
                || (!self.rows.contains_key(&index)
                    && self.rows.len() >= super::gemini_semantics::MAX_CANDIDATES)
            {
                return Err(());
            }
            let row = self.rows.entry(index).or_default();
            if row.publishable.is_some() {
                continue;
            }
            if let Some(content) = candidate.get("content") {
                if streaming {
                    merge_stream_content(&mut row.content, content);
                } else {
                    row.content = content.clone();
                }
            }
            let reason = super::gemini_semantics::finish_reason(candidate);
            if reason == Some("CONTINUATION") {
                // A checkpoint hands off an unfinished generation. It cannot replace the
                // previous turn's signed tool history.
                return Err(());
            }
            row.publishable = reason.map(|reason| reason == "STOP");
        }
        if self.rows.len() > 1 && self.implicit_index {
            return Err(());
        }
        Ok(())
    }

    fn complete(&self, expected: u64) -> bool {
        !self.rows.is_empty()
            && self.rows.len() as u64 >= expected
            && self.rows.values().all(|row| row.publishable.is_some())
    }

    fn capture(
        &self,
        request: &[u8],
        previous: Option<&AntigravityReplayChain>,
    ) -> Option<AntigravityReplayChain> {
        let request: Value = serde_json::from_slice(request).ok()?;
        if !self.complete(requested_candidate_count(&request)) {
            return None;
        }
        let base = history_hash(request_contents(&request)?);
        let mut candidates = Vec::new();
        for row in self.rows.values().filter(|row| !row.content.is_null()) {
            candidates.push(capture_turn(
                &base,
                &row.content,
                self.rows.len() > 1,
                row.publishable == Some(true),
            )?);
        }
        if !candidates
            .iter()
            .flat_map(|turn| &turn.items)
            .any(|item| item.signature().is_some())
        {
            return None;
        }
        let mut turns = previous
            .map(|chain| chain.turns.clone())
            .unwrap_or_default();
        turns.retain(|turn| turn.base_history_hash != base);
        turns.extend(candidates);
        let chain = AntigravityReplayChain { turns };
        valid_chain_bytes(&chain).map(|_| chain)
    }

    fn retained_bytes(&self) -> usize {
        self.rows
            .values()
            .map(|row| 96 + retained_json_bytes(&row.content))
            .sum()
    }
}

fn requested_candidate_count(document: &Value) -> u64 {
    let body = document.get("request").unwrap_or(document);
    body.get("generationConfig")
        .or_else(|| body.get("generation_config"))
        .and_then(|config| {
            config
                .get("candidateCount")
                .or_else(|| config.get("candidate_count"))
        })
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1)
}

#[derive(Default)]
pub(crate) struct AntigravityReplayStreamAccumulator {
    buffer: Vec<u8>,
    candidates: ReplayCandidates,
    expected: u64,
    overflow: bool,
}

impl fmt::Debug for AntigravityReplayStreamAccumulator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AntigravityReplayStreamAccumulator")
            .field("buffered_bytes", &self.buffer.len())
            .field("terminal", &self.is_complete())
            .field("overflow", &self.overflow)
            .finish()
    }
}

impl AntigravityReplayStreamAccumulator {
    pub(crate) fn for_request(body: &[u8]) -> Self {
        let expected = serde_json::from_slice(body)
            .ok()
            .as_ref()
            .map(requested_candidate_count)
            .unwrap_or(1);
        Self {
            expected,
            ..Self::default()
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.buffer
            .capacity()
            .saturating_add(self.candidates.retained_bytes())
    }

    pub(crate) fn push(&mut self, chunk: &[u8]) {
        if self.overflow || chunk.is_empty() {
            return;
        }
        let mut remaining = chunk;
        while !remaining.is_empty() && !self.overflow {
            let room = MAX_STREAM_BUFFER_BYTES.saturating_sub(self.buffer.len());
            if room == 0 {
                self.fail_overflow();
                break;
            }
            let appended = remaining.len().min(room);
            self.buffer.extend_from_slice(&remaining[..appended]);
            remaining = &remaining[appended..];
            self.drain_complete_events();
            if !remaining.is_empty() && self.buffer.len() == MAX_STREAM_BUFFER_BYTES {
                self.fail_overflow();
            }
        }
    }

    fn drain_complete_events(&mut self) {
        let mut consumed = 0;
        while let Some((end, delimiter)) = next_sse_event(&self.buffer[consumed..]) {
            let event = self.buffer[consumed..consumed + end].to_vec();
            consumed += end + delimiter;
            self.observe_event(&event);
            if self.overflow {
                return;
            }
        }
        if consumed > 0 {
            self.buffer.drain(..consumed);
            if self.buffer.capacity() > MAX_STREAM_BUFFER_BYTES / 2 && self.buffer.len() < 64 * 1024
            {
                self.buffer.shrink_to_fit();
            }
        }
    }

    fn fail_overflow(&mut self) {
        self.overflow = true;
        self.buffer = Vec::new();
        self.candidates = ReplayCandidates::default();
    }

    pub(crate) fn is_complete(&self) -> bool {
        !self.overflow && self.candidates.complete(self.expected.max(1))
    }

    pub(crate) fn finish(
        mut self,
        request_body: &[u8],
        previous: Option<&AntigravityReplayChain>,
    ) -> Option<AntigravityReplayChain> {
        if !self.buffer.is_empty() {
            let remaining = std::mem::take(&mut self.buffer);
            self.observe_event(&remaining);
        }
        if !self.is_complete() {
            return None;
        }
        self.candidates.capture(request_body, previous)
    }

    fn observe_event(&mut self, event: &[u8]) {
        let mut data = Vec::new();
        for line in event.split(|byte| matches!(byte, b'\r' | b'\n')) {
            if let Some(payload) = line.strip_prefix(b"data:") {
                if !data.is_empty() {
                    data.push(b'\n');
                }
                data.extend_from_slice(trim_ascii(payload));
            } else if data.is_empty() && line.first() == Some(&b'{') {
                data.extend_from_slice(line);
            }
        }
        if data.is_empty() || data == b"[DONE]" {
            return;
        }
        let Ok(document) = serde_json::from_slice::<Value>(&data) else {
            return;
        };
        let response = document.get("response").unwrap_or(&document);
        if self.candidates.observe(response, true).is_err()
            || self.candidates.retained_bytes() > MAX_BYTES_PER_ENTRY
        {
            self.fail_overflow();
        }
    }
}

fn next_sse_event(buffer: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;
    while index < buffer.len() {
        let first = match buffer[index] {
            b'\r' if buffer.get(index + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => {
                index += 1;
                continue;
            }
        };
        let next = index + first;
        let second = match buffer.get(next) {
            Some(b'\r') if buffer.get(next + 1) == Some(&b'\n') => 2,
            Some(b'\r' | b'\n') => 1,
            _ => {
                index = next;
                continue;
            }
        };
        return Some((index, first + second));
    }
    None
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn merge_stream_content(target: &mut Value, source: &Value) {
    if !target.is_object() {
        *target = json!({"role": "model", "parts": []});
    }
    if let Some(role) = source.get("role").and_then(Value::as_str) {
        target["role"] = Value::String(role.to_string());
    }
    let Some(source_parts) = source.get("parts").and_then(Value::as_array) else {
        return;
    };
    let Some(target_parts) = target.get_mut("parts").and_then(Value::as_array_mut) else {
        return;
    };
    for part in source_parts {
        // A signature closes a non-empty segment; only an unsigned prefix may
        // absorb a later signed fragment without changing signature ownership.
        let signature = native_signature(part);
        let merge_text = signature.is_ok()
            && part.get("functionCall").is_none()
            && part.get("text").and_then(Value::as_str).is_some()
            && target_parts.last().is_some_and(|last| {
                last.get("functionCall").is_none()
                    && last
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| {
                            native_signature(last).is_ok_and(|previous| {
                                previous.is_none()
                                    || (text.is_empty()
                                        && signature
                                            .is_ok_and(|next| next.is_none() || next == previous))
                            })
                        })
                    && last.get("thought").and_then(Value::as_bool)
                        == part.get("thought").and_then(Value::as_bool)
            });
        if merge_text {
            let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
            let last = target_parts.last_mut().expect("last part exists");
            let combined = format!(
                "{}{}",
                last.get("text").and_then(Value::as_str).unwrap_or_default(),
                text
            );
            last["text"] = Value::String(combined);
            if let Ok(Some(signature)) = signature {
                last["thoughtSignature"] = Value::String(signature.to_string());
            }
        } else {
            target_parts.push(part.clone());
        }
    }
}

#[cfg(test)]
#[path = "antigravity_replay/resident_tests.rs"]
mod resident_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_replay(body: &[u8], chain: &AntigravityReplayChain) -> ReplayApplyResult {
        super::apply_replay(body, chain, crate::proxy::ProxyRoute::Gemini)
    }

    const SIG_A: &str = "opaque-thought-signature-a";
    const SIG_B: &str = "opaque-thought-signature-b";

    #[test]
    fn antigravity_r4_preceding_signed_thought_survives_existing_unsigned_calls() {
        let seed = request(json!([{"role":"user","parts":[{"text":"lookup"}]}]));
        for carrier in [
            json!({"thought":true,"text":"plan","thoughtSignature":SIG_A}),
            json!({"thought":true,"text":"","thoughtSignature":SIG_A}),
        ] {
            let calls = json!([
                {"functionCall":{"id":"call-a","name":"lookup","args":{"q":1}}},
                {"functionCall":{"id":"call-b","name":"lookup","args":{"q":2}}}
            ]);
            let mut returned = vec![carrier];
            returned.extend(calls.as_array().unwrap().clone());
            let chain = capture_response(
                &seed,
                &response(json!({"role":"model","parts":returned})),
                None,
            )
            .unwrap();
            let next = request(json!([
                {"role":"user","parts":[{"text":"lookup"}]},
                {"role":"model","parts":calls},
                {"role":"user","parts":[
                    {"functionResponse":{"id":"call-a","name":"lookup","response":{"ok":1}}},
                    {"functionResponse":{"id":"call-b","name":"lookup","response":{"ok":2}}}
                ]}
            ]));
            let patched = apply_replay(&next, &chain);
            let patched: Value = serde_json::from_slice(&patched.body).unwrap();
            assert!(
                patched["request"]["contents"][1]["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|part| native_signature(part) == Ok(Some(SIG_A))),
                "the caller may retain calls while omitting private thought content"
            );
            assert_eq!(
                patched["request"]["contents"][1]["parts"][0]["thoughtSignature"],
                SIG_A
            );
            assert!(patched["request"]["contents"][1]["parts"][1]
                .get("thoughtSignature")
                .is_none());
            for (pointer, value) in [
                ("/request/contents/0/parts/0/text", json!("edited history")),
                (
                    "/request/contents/1/parts/0/functionCall/args/q",
                    json!(999),
                ),
                (
                    "/request/contents/1/parts/0/functionCall/id",
                    json!("different-call"),
                ),
            ] {
                let mut edited: Value = serde_json::from_slice(&next).unwrap();
                *edited.pointer_mut(pointer).unwrap() = value;
                let encoded = serde_json::to_vec(&edited).unwrap();
                let result = apply_replay(&encoded, &chain);
                assert!(
                    !result.applied,
                    "changed {pointer} must not borrow signatures"
                );
                assert_eq!(result.body.as_ref(), encoded.as_slice());
            }
            let mut conflict: Value = serde_json::from_slice(&next).unwrap();
            conflict["request"]["contents"][1]["parts"][0]["thoughtSignature"] = json!(SIG_B);
            let encoded = serde_json::to_vec(&conflict).unwrap();
            let result = apply_replay(&encoded, &chain);
            assert!(!result.applied);
            assert_eq!(result.body.as_ref(), encoded.as_slice());
        }
    }

    fn scope(suffix: &str) -> AntigravityReplayScope {
        AntigravityReplayScope::derive(
            "claude",
            "provider",
            7,
            "runtime",
            "account",
            2,
            3,
            "share",
            "principal",
            suffix,
            "gemini-3-flash",
            "cloudcode-pa.googleapis.com",
        )
        .unwrap()
    }

    fn request(contents: Value) -> Bytes {
        Bytes::from(serde_json::to_vec(&json!({"request": {"contents": contents}})).unwrap())
    }

    fn response(content: Value) -> Bytes {
        Bytes::from(
            serde_json::to_vec(&json!({
                "response": {"candidates": [{"content": content, "finishReason": "STOP"}]}
            }))
            .unwrap(),
        )
    }

    #[tokio::test]
    async fn cache_snapshot_exposes_the_bytes_cloned_into_a_request() {
        let cache = AntigravityReplayCache::default();
        let scope = scope("snapshot-bytes");
        let request = request(json!([{"role": "user", "parts": [{"text": "lookup"}]}]));
        let response = response(json!({
            "role": "model",
            "parts": [{
                "functionCall": {"id": "call-a", "name": "lookup", "args": {"q": 1}},
                "thoughtSignature": SIG_A
            }]
        }));
        let chain = capture_response(&request, &response, None).unwrap();
        let (_, empty_snapshot) = cache.get(&scope, 1).await;
        assert_eq!(empty_snapshot.retained_bytes(), 0);
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), empty_snapshot, chain, 2)
                .await
        );

        let (cloned, snapshot) = cache.get(&scope, 3).await;
        assert!(cloned.is_some());
        assert!(snapshot.retained_bytes() > 0);
    }

    #[test]
    fn stream_accumulator_reports_and_releases_retained_state_on_overflow() {
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        accumulator.push(
            "data: {\"response\":{\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"retained\"}]}}]}}\n\n"
                .as_bytes(),
        );
        assert!(accumulator.retained_bytes() > 0);

        accumulator.push(&vec![b'x'; MAX_STREAM_BUFFER_BYTES + 1]);
        assert_eq!(accumulator.retained_bytes(), 0);
        assert!(!accumulator.is_complete());
    }

    #[test]
    fn stream_accumulator_bounds_incomplete_events_not_combined_network_chunks() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let heartbeat = format!(":{}\n\n", "x".repeat(MAX_STREAM_BUFFER_BYTES / 2));
        let terminal = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"lookup\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}},\"finishReason\":\"STOP\"}}]}}}}\n\n"
        );
        let wire = format!("{heartbeat}{heartbeat}{terminal}");
        assert!(wire.len() > MAX_STREAM_BUFFER_BYTES);
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        accumulator.push(wire.as_bytes());
        assert!(accumulator.is_complete());
        let chain = accumulator.finish(&base, None).unwrap();
        let signatures = chain.turns[0]
            .items
            .iter()
            .filter_map(ReplayItem::signature)
            .collect::<Vec<_>>();
        assert_eq!(signatures, vec![SIG_A]);
    }

    #[test]
    fn scope_isolates_every_identity_dimension_and_redacts_debug() {
        let baseline = scope("session");
        assert_ne!(baseline, scope("other-session"));
        let derive = |app: &str,
                      provider: &str,
                      revision: u64,
                      runtime: &str,
                      account: &str,
                      auth_generation: u64,
                      token_generation: u64,
                      share: &str,
                      principal: &str,
                      model: &str,
                      plane: &str| {
            AntigravityReplayScope::derive(
                app,
                provider,
                revision,
                runtime,
                account,
                auth_generation,
                token_generation,
                share,
                principal,
                "session",
                model,
                plane,
            )
            .unwrap()
        };
        for changed in [
            derive(
                "gemini",
                "provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "other-provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                8,
                "runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "other-runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "other-account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                3,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                2,
                4,
                "share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "other-share",
                "principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "share",
                "other-principal",
                "gemini-3-flash",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-pro",
                "cloudcode-pa.googleapis.com",
            ),
            derive(
                "claude",
                "provider",
                7,
                "runtime",
                "account",
                2,
                3,
                "share",
                "principal",
                "gemini-3-flash",
                "daily-cloudcode-pa.googleapis.com",
            ),
        ] {
            assert_ne!(baseline, changed);
        }
        assert_eq!(
            format!("{baseline:?}"),
            "AntigravityReplayScope(<redacted>)"
        );
        assert_eq!(
            user_namespace(" User@Example.COM "),
            user_namespace("user@example.com")
        );
    }

    #[tokio::test]
    async fn miss_tombstone_and_snapshot_cas_fence_concurrent_writers() {
        let cache = AntigravityReplayCache::default();
        let scope = scope("cas");
        let (missing, first) = cache.get(&scope, 10).await;
        let (_, second) = cache.get(&scope, 11).await;
        assert!(missing.is_none());
        assert_eq!(first, second);
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let output = response(json!({
            "role":"model",
            "parts":[{"functionCall":{"id":"call-1","name":"lookup","args":{}},"thoughtSignature":SIG_A}]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), first, chain.clone(), 12)
                .await
        );
        assert!(!cache.replace_if_unchanged(scope, second, chain, 13).await);
    }

    #[test]
    fn inserts_parallel_signed_calls_before_tool_results() {
        let base_contents = json!([{"role":"user","parts":[{"text":"look up both"}]}]);
        let base = request(base_contents.clone());
        let output = response(json!({
            "role":"model",
            "parts":[
                {"functionCall":{"id":"call-a","name":"first","args":{"q":1}},"thoughtSignature":SIG_A},
                {"functionCall":{"id":"call-b","name":"second","args":{"q":2}},"thoughtSignature":SIG_B}
            ]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        let next = request(json!([
            {"role":"user","parts":[{"text":"look up both"}]},
            {"role":"user","parts":[
                {"functionResponse":{"id":"call-a","name":"first","response":{"ok":1}}},
                {"functionResponse":{"id":"call-b","name":"second","response":{"ok":2}}}
            ]}
        ]));
        let applied = apply_replay(&next, &chain);
        assert!(applied.applied);
        let body: Value = serde_json::from_slice(&applied.body).unwrap();
        assert_eq!(
            body.pointer("/request/contents/1/parts/0/thoughtSignature"),
            Some(&Value::String(SIG_A.to_string()))
        );
        assert_eq!(
            body.pointer("/request/contents/2/role"),
            Some(&json!("user"))
        );

        let out_of_order = request(json!([
            {"role":"user","parts":[{"text":"look up both"}]},
            {"role":"user","parts":[
                {"functionResponse":{"id":"call-b","name":"second","response":{"ok":2}}},
                {"functionResponse":{"id":"call-a","name":"first","response":{"ok":1}}}
            ]}
        ]));
        assert!(apply_replay(&out_of_order, &chain).applied);

        let missing_parallel_result = request(json!([
            {"role":"user","parts":[{"text":"look up both"}]},
            {"role":"user","parts":[
                {"functionResponse":{"id":"call-a","name":"first","response":{"ok":1}}}
            ]}
        ]));
        assert!(!apply_replay(&missing_parallel_result, &chain).applied);
    }

    #[test]
    fn adjacent_parallel_receipts_require_a_complete_unambiguous_group() {
        let first = json!({"role":"user","parts":[{"text":"both"}]});
        let model = json!({"role":"model","parts":[
            {"functionCall":{"id":"a","name":"lookup","args":{"v":1}},"thoughtSignature":SIG_A},
            {"functionCall":{"id":"b","name":"lookup","args":{"v":2}},"thoughtSignature":SIG_B}
        ]});
        let chain =
            capture_response(&request(json!([first])), &response(model.clone()), None).unwrap();
        let a = json!({"role":"user","parts":[{"functionResponse":{"id":"a","name":"lookup","response":{"ok":1}}}]});
        let b = json!({"role":"user","parts":[{"functionResponse":{"id":"b","name":"lookup","response":{"ok":2}}}]});
        let text = json!({"role":"user","parts":[{"text":"a separate turn"}]});
        for rows in [vec![b.clone(), a.clone()], vec![a.clone(), b.clone()]] {
            let mut contents = vec![first.clone()];
            contents.extend(rows.clone());
            let result = apply_replay(&request(json!(contents)), &chain);
            assert!(result.applied);
            let body: Value = serde_json::from_slice(&result.body).unwrap();
            assert_eq!(body["request"]["contents"][1], model);
            assert_eq!(&body["request"]["contents"].as_array().unwrap()[2..], rows);
            assert!(!apply_replay(&result.body, &chain).applied);
        }
        let mut missing_id = b.clone();
        missing_id["parts"][0]["functionResponse"]
            .as_object_mut()
            .unwrap()
            .remove("id");
        let repaired = apply_replay(&request(json!([first, missing_id, a])), &chain);
        let body: Value = serde_json::from_slice(&repaired.body).unwrap();
        assert_eq!(body["request"]["contents"][2], b);
        let mut mixed = b.clone();
        mixed["parts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"text":"user content"}));
        for tail in [
            vec![a.clone()],
            vec![a.clone(), a.clone()],
            vec![a.clone(), b.clone(), b.clone()],
            vec![a.clone(), text, b.clone()],
            vec![a.clone(), mixed],
            vec![missing_id.clone(), missing_id],
        ] {
            let mut contents = vec![first.clone()];
            contents.extend(tail);
            let input = request(json!(contents));
            let result = apply_replay(&input, &chain);
            assert!(!result.applied);
            assert_eq!(result.body, input);
        }
    }

    #[test]
    fn captures_signature_alias_after_null_primary_in_both_response_paths() {
        let base = request(json!([{"role":"user","parts":[{"text":"lookup"}]}]));
        let content = json!({"role":"model","parts":[{
            "functionCall":{"id":"call-1","name":"lookup","args":{}},
            "thoughtSignature":null,
            "thought_signature":SIG_A
        }]});
        let non_stream = capture_response(&base, &response(content.clone()), None);
        assert_eq!(
            non_stream
                .as_ref()
                .and_then(|chain| chain.turns[0].items[0].signature()),
            Some(SIG_A)
        );

        let mut stream = AntigravityReplayStreamAccumulator::default();
        stream.push(
            format!(
                "data: {}\n\n",
                json!({
                    "response":{"candidates":[{"content":content,"finishReason":"STOP"}]}
                })
            )
            .as_bytes(),
        );
        let streamed = stream.finish(&base, None);
        assert_eq!(
            streamed
                .as_ref()
                .and_then(|chain| chain.turns[0].items[0].signature()),
            Some(SIG_A)
        );
    }

    #[test]
    fn replay_does_not_overwrite_native_alias_hidden_by_null_primary() {
        let base = request(json!([{"role":"user","parts":[{"text":"lookup"}]}]));
        let output = response(json!({"role":"model","parts":[{
            "functionCall":{"id":"call-1","name":"lookup","args":{}},
            "thoughtSignature":SIG_A
        }]}));
        let chain = capture_response(&base, &output, None).unwrap();
        let continuation = request(json!([
            {"role":"user","parts":[{"text":"lookup"}]},
            {"role":"model","parts":[{
                "functionCall":{"id":"call-1","name":"lookup","args":{}},
                "thoughtSignature":null,
                "extra_content":{"google":{"thought_signature":SIG_B}}
            }]},
            {"role":"user","parts":[{"functionResponse":{
                "id":"call-1","name":"lookup","response":{"ok":true}
            }}]}
        ]));
        let replayed = apply_replay(&continuation, &chain);
        assert!(!replayed.applied);
        assert_eq!(replayed.body.as_ref(), continuation.as_ref());
    }

    #[test]
    fn opaque_caqs_replay_requires_exact_multi_image_context() {
        // The double-encoded form is an opaque vendor signature, not something
        // this server decodes or synthesizes for a different conversation.
        const DOUBLE_ENCODED_CAQS: &str =
            "Q0FRU3d5QUtFQWdSR0FJNEFVSUlkR2hwbmttY1NmbDJ6eFQrdG5ZS09HWFZXQm9N";
        let base = request(json!([{"role":"user","parts":[
            {"text":"compare"},
            {"inlineData":{"mimeType":"image/png","data":"AA=="}},
            {"inlineData":{"mimeType":"image/jpeg","data":"/9j/"}}
        ]}]));
        let output = response(json!({"role":"model","parts":[
            {"functionCall":{"id":"image-call","name":"inspect","args":{}},
             "thoughtSignature": DOUBLE_ENCODED_CAQS}
        ]}));
        let chain = capture_response(&base, &output, None).unwrap();
        let continuation = request(json!([
            {"role":"user","parts":[
                {"text":"compare"},
                {"inlineData":{"mimeType":"image/png","data":"AA=="}},
                {"inlineData":{"mimeType":"image/jpeg","data":"/9j/"}}
            ]},
            {"role":"user","parts":[{"functionResponse":{
                "id":"image-call","name":"inspect","response":{"ok":true}
            }}]}
        ]));
        let replayed = apply_replay(&continuation, &chain);
        assert!(replayed.applied);
        let value: Value = serde_json::from_slice(&replayed.body).unwrap();
        assert_eq!(
            value.pointer("/request/contents/1/parts/0/thoughtSignature"),
            Some(&json!(DOUBLE_ENCODED_CAQS))
        );

        let swapped = request(json!([
            {"role":"user","parts":[
                {"text":"compare"},
                {"inlineData":{"mimeType":"image/jpeg","data":"/9j/"}},
                {"inlineData":{"mimeType":"image/png","data":"AA=="}}
            ]},
            {"role":"user","parts":[{"functionResponse":{
                "id":"image-call","name":"inspect","response":{"ok":true}
            }}]}
        ]));
        let rejected = apply_replay(&swapped, &chain);
        assert!(!rejected.applied);
        assert!(rejected.context_mismatch);
    }

    #[test]
    fn patches_existing_unsigned_call_and_rejects_edited_history() {
        let base = request(json!([{"role":"user","parts":[{"text":"original"}]}]));
        let output = response(json!({
            "role":"model",
            "parts":[{"functionCall":{"name":"lookup","args":{"q":1}},"thoughtSignature":SIG_A}]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        let next = request(json!([
            {"role":"user","parts":[{"text":"original"}]},
            {"role":"model","parts":[{"functionCall":{"name":"lookup","args":{"q":1}}}]},
            {"role":"user","parts":[{"functionResponse":{"name":"lookup","response":{"ok":true}}}]}
        ]));
        let patched = apply_replay(&next, &chain);
        assert!(patched.applied);
        assert_eq!(
            serde_json::from_slice::<Value>(&patched.body)
                .unwrap()
                .pointer("/request/contents/1/parts/0/thoughtSignature"),
            Some(&json!(SIG_A))
        );

        let edited = request(json!([
            {"role":"user","parts":[{"text":"edited"}]},
            {"role":"user","parts":[{"functionResponse":{"name":"lookup","response":{"ok":true}}}]}
        ]));
        let rejected = apply_replay(&edited, &chain);
        assert!(!rejected.applied);
        assert!(rejected.context_mismatch);
    }

    #[test]
    fn reused_call_id_with_changed_semantics_never_receives_cached_signature() {
        let base = request(json!([{"role":"user","parts":[{"text":"run"}]}]));
        let output = response(json!({
            "role":"model","parts":[{
                "functionCall":{"id":"reused-id","name":"run_command","args":{"command":"old"}},
                "thoughtSignature":SIG_A
            }]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        for (name, args) in [
            ("run_command", json!({"command":"new"})),
            ("other_command", json!({"command":"old"})),
        ] {
            let continuation = request(json!([
                {"role":"user","parts":[{"text":"run"}]},
                {"role":"model","parts":[
                    {"functionCall":{"id":"reused-id","name":name,"args":args}},
                    {"functionCall":{"id":"other-id","name":"run_command","args":{"command":"old"}}}
                ]},
                {"role":"user","parts":[
                    {"functionResponse":{"id":"reused-id","name":name,"response":{"result":"one"}}},
                    {"functionResponse":{"id":"other-id","name":"run_command","response":{"result":"two"}}}
                ]}
            ]));
            let replayed = apply_replay(&continuation, &chain);
            assert!(
                !replayed.applied,
                "changed call {name} must not reuse the signature"
            );
            assert_eq!(replayed.body, continuation);
        }
    }

    #[test]
    fn reused_response_id_with_changed_name_never_replays_cached_call() {
        let base = request(json!([{"role":"user","parts":[{"text":"run"}]}]));
        let output = response(json!({
            "role":"model","parts":[{
                "functionCall":{"id":"reused-id","name":"read_file","args":{"path":"a"}},
                "thoughtSignature":SIG_A
            }]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        for (id, name) in [("reused-id", "write_file"), ("other-id", "read_file")] {
            let continuation = request(json!([
                {"role":"user","parts":[{"text":"run"}]},
                {"role":"user","parts":[{"functionResponse":{
                    "id":id,"name":name,"response":{"ok":true}
                }}]}
            ]));
            let replayed = apply_replay(&continuation, &chain);
            assert!(
                !replayed.applied,
                "changed result {id}/{name} must not replay"
            );
            assert_eq!(replayed.body, continuation);
        }
    }

    #[test]
    fn duplicate_explicit_call_id_is_not_cached() {
        let base = request(json!([{"role":"user","parts":[{"text":"x"}]}]));
        let output = response(json!({
            "role":"model",
            "parts":[
                {"functionCall":{"id":"same","name":"one","args":{}},"thoughtSignature":SIG_A},
                {"functionCall":{"id":"same","name":"two","args":{}},"thoughtSignature":SIG_B}
            ]
        }));
        assert!(capture_response(&base, &output, None).is_none());
    }

    #[test]
    fn single_call_without_id_replays_but_ambiguous_calls_fail_closed() {
        let base = request(json!([{"role":"user","parts":[{"text":"x"}]}]));
        let output = response(json!({
            "role":"model",
            "parts":[{"functionCall":{"name":"lookup","args":{"q":1}},"thoughtSignature":SIG_A}]
        }));
        let chain = capture_response(&base, &output, None).unwrap();
        let continuation = request(json!([
            {"role":"user","parts":[{"text":"x"}]},
            {"role":"user","parts":[{"functionResponse":{"name":"lookup","response":{"ok":true}}}]}
        ]));
        assert!(apply_replay(&continuation, &chain).applied);

        let ambiguous_output = response(json!({
            "role":"model",
            "parts":[
                {"functionCall":{"name":"lookup","args":{"q":1}},"thoughtSignature":SIG_A},
                {"functionCall":{"name":"lookup","args":{"q":2}},"thoughtSignature":SIG_B}
            ]
        }));
        let ambiguous = capture_response(&base, &ambiguous_output, None).unwrap();
        assert!(!apply_replay(&continuation, &ambiguous).applied);
    }

    #[test]
    fn multi_turn_chain_replays_each_signature_against_semantic_history() {
        let first_request = request(json!([{"role":"user","parts":[{"text":"start"}]}]));
        let first_response = response(json!({
            "role":"model",
            "parts":[{"functionCall":{"id":"first","name":"one","args":{}},"thoughtSignature":SIG_A}]
        }));
        let first_chain = capture_response(&first_request, &first_response, None).unwrap();
        let second_downstream = request(json!([
            {"role":"user","parts":[{"text":"start"}]},
            {"role":"model","parts":[{"functionCall":{"id":"first","name":"one","args":{}}}]},
            {"role":"user","parts":[{"functionResponse":{"id":"first","name":"one","response":{"ok":1}}}]},
            {"role":"user","parts":[{"text":"continue"}]}
        ]));
        let second_prepared = apply_replay(&second_downstream, &first_chain);
        assert!(second_prepared.applied);
        let second_response = response(json!({
            "role":"model",
            "parts":[{"functionCall":{"id":"second","name":"two","args":{}},"thoughtSignature":SIG_B}]
        }));
        let full_chain =
            capture_response(&second_prepared.body, &second_response, Some(&first_chain)).unwrap();
        let third = request(json!([
            {"role":"user","parts":[{"text":"start"}]},
            {"role":"model","parts":[{"functionCall":{"id":"first","name":"one","args":{}}}]},
            {"role":"user","parts":[{"functionResponse":{"id":"first","name":"one","response":{"ok":1}}}]},
            {"role":"user","parts":[{"text":"continue"}]},
            {"role":"model","parts":[{"functionCall":{"id":"second","name":"two","args":{}}}]},
            {"role":"user","parts":[{"functionResponse":{"id":"second","name":"two","response":{"ok":2}}}]}
        ]));
        let replayed = apply_replay(&third, &full_chain);
        assert!(replayed.applied);
        let document: Value = serde_json::from_slice(&replayed.body).unwrap();
        assert_eq!(
            document.pointer("/request/contents/1/parts/0/thoughtSignature"),
            Some(&json!(SIG_A))
        );
        assert_eq!(
            document.pointer("/request/contents/4/parts/0/thoughtSignature"),
            Some(&json!(SIG_B))
        );
    }

    #[tokio::test]
    async fn expired_snapshot_cannot_delete_newer_value() {
        let cache = AntigravityReplayCache::default();
        let scope = scope("expiry");
        let (_, old) = cache.get(&scope, 0).await;
        let (_, fresh) = cache.get(&scope, REPLAY_TTL_MS + 1).await;
        assert_ne!(old, fresh);
        assert!(
            !cache
                .delete_if_unchanged(&scope, old, REPLAY_TTL_MS + 2)
                .await
        );
        assert!(
            cache
                .delete_if_unchanged(&scope, fresh, REPLAY_TTL_MS + 2)
                .await
        );
    }

    #[test]
    fn fragmented_sse_accumulates_signed_output_only_after_terminal() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        let wire = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"lookup\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}}}}]}}}}\n\ndata: {{\"response\":{{\"candidates\":[{{\"finishReason\":\"STOP\"}}]}}}}\n\n"
        );
        for chunk in wire.as_bytes().chunks(7) {
            accumulator.push(chunk);
        }
        assert!(accumulator.is_complete());
        assert!(accumulator.finish(&base, None).is_some());
    }

    #[test]
    fn stream_replay_preserves_signed_text_segment_boundaries() {
        let base = request(json!([{"role":"user","parts":[{"text":"start"}]}]));
        for (second, expected_second_signature) in [
            (json!({"text":"unsigned"}), None),
            (
                json!({"text":"second","thoughtSignature":SIG_B}),
                Some(SIG_B),
            ),
        ] {
            let mut accumulator = AntigravityReplayStreamAccumulator::default();
            for event in [
                json!({"response":{"candidates":[{"content":{"role":"model","parts":[{"text":"signed","thoughtSignature":SIG_A}]}}]}}),
                json!({"response":{"candidates":[{"content":{"role":"model","parts":[second.clone()]},"finishReason":"STOP"}]}}),
            ] {
                accumulator.push(format!("data: {event}\n\n").as_bytes());
            }
            let chain = accumulator.finish(&base, None).unwrap();
            let continuation = request(json!([
                {"role":"user","parts":[{"text":"start"}]},
                {"role":"model","parts":[{"text":"signed"}, {"text":second["text"]}]},
                {"role":"user","parts":[{"text":"next"}]}
            ]));
            let replayed = apply_replay(&continuation, &chain);
            assert!(replayed.applied, "second={second}");
            let body: Value = serde_json::from_slice(&replayed.body).unwrap();
            assert_eq!(
                body.pointer("/request/contents/1/parts/0/thoughtSignature"),
                Some(&json!(SIG_A))
            );
            assert_eq!(
                body.pointer("/request/contents/1/parts/1/thoughtSignature")
                    .cloned(),
                expected_second_signature.map(|signature| json!(signature))
            );
        }
    }

    #[test]
    fn stream_replay_merges_unsigned_text_prefix_with_final_signature() {
        let base = request(json!([{"role":"user","parts":[{"text":"start"}]}]));
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        for event in [
            json!({"response":{"candidates":[{"content":{"role":"model","parts":[{"text":"pre"}]}}]}}),
            json!({"response":{"candidates":[{"content":{"role":"model","parts":[{"text":"fix","thoughtSignature":SIG_A}]},"finishReason":"STOP"}]}}),
        ] {
            accumulator.push(format!("data: {event}\n\n").as_bytes());
        }
        let chain = accumulator.finish(&base, None).unwrap();
        let continuation = request(json!([
            {"role":"user","parts":[{"text":"start"}]},
            {"role":"model","parts":[{"text":"prefix"}]},
            {"role":"user","parts":[{"text":"next"}]}
        ]));
        let replayed = apply_replay(&continuation, &chain);
        assert!(replayed.applied);
        let body: Value = serde_json::from_slice(&replayed.body).unwrap();
        assert_eq!(
            body.pointer("/request/contents/1/parts/0/thoughtSignature"),
            Some(&json!(SIG_A))
        );
    }

    #[test]
    fn stream_replay_does_not_capture_signed_business_after_terminal() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let before = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"first\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}}}}]}}}}\n\n"
        );
        let terminal = "data: {\"response\":{\"candidates\":[{\"finishReason\":\"STOP\"}]}}\n\n";
        let after = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"late\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_B}\"}}]}}}}]}}}}\n\n"
        );
        let stream = format!("{before}{terminal}{after}");
        for split in [0, before.len(), before.len() + terminal.len(), stream.len()] {
            let mut accumulator = AntigravityReplayStreamAccumulator::default();
            accumulator.push(&stream.as_bytes()[..split]);
            accumulator.push(&stream.as_bytes()[split..]);
            let chain = accumulator.finish(&base, None).unwrap();
            let signatures = chain.turns[0]
                .items
                .iter()
                .filter_map(ReplayItem::signature)
                .collect::<Vec<_>>();
            assert_eq!(signatures, vec![SIG_A], "split={split}");
        }
    }

    #[test]
    fn replay_history_keeps_nested_business_fields_in_context_fingerprint() {
        let history = json!([
            {"role":"user","parts":[{"text":"run"}]},
            {"role":"model","parts":[{"functionCall":{"id":"call-a","name":"lookup","args":{}}}]},
            {"role":"user","parts":[{"functionResponse":{
                "id":"call-a","name":"lookup",
                "response":{"result":{"thoughtSignature":"business-one","cache_control":"value-one"}}
            }}]}
        ]);
        let seed = request(history.clone());
        let chain = capture_response(
            &seed,
            &response(json!({"role":"model","parts":[{"text":"answer","thoughtSignature":SIG_A}]})),
            None,
        )
        .unwrap();
        let mut continuation_history = history.as_array().unwrap().clone();
        continuation_history.push(json!({"role":"model","parts":[{"text":"answer"}]}));
        let matching = request(Value::Array(continuation_history.clone()));
        assert!(apply_replay(&matching, &chain).applied);

        continuation_history[1]["parts"][0]["thoughtSignature"] = json!(SIG_B);
        continuation_history[1]["parts"][0]["cache_control"] = json!({"type":"ephemeral"});
        continuation_history[1]["parts"][0]["extra_content"]["google"]["thought_signature"] =
            json!(SIG_B);
        continuation_history[1]["parts"][0]["extra_content"]["google"]["thoughtSignature"] =
            json!(SIG_B);
        let metadata_only = request(Value::Array(continuation_history.clone()));
        assert!(apply_replay(&metadata_only, &chain).applied);

        let mut conflicting = continuation_history.clone();
        conflicting[1]["parts"][0]["extra_content"]["google"]["thoughtSignature"] = json!(SIG_A);
        assert!(!apply_replay(&request(Value::Array(conflicting)), &chain).applied);

        for (field, value) in [
            ("thoughtSignature", "business-two"),
            ("cache_control", "value-two"),
        ] {
            let mut changed = continuation_history.clone();
            changed[2]["parts"][0]["functionResponse"]["response"]["result"][field] = json!(value);
            let result = apply_replay(&request(Value::Array(changed)), &chain);
            assert!(!result.applied, "nested business field {field} changed");
            assert!(
                result.context_mismatch,
                "nested business field {field} changed"
            );
        }
    }

    #[test]
    fn replay_function_call_args_keep_signature_named_business_fields() {
        let seed = request(json!([{"role":"user","parts":[{"text":"run"}]}]));
        let chain = capture_response(
            &seed,
            &response(json!({"role":"model","parts":[{
                "functionCall":{"name":"lookup","args":{"thought_signature":"business-one"}},
                "thoughtSignature":SIG_A
            }]})),
            None,
        )
        .unwrap();
        let continuation = |argument: &str| {
            request(json!([
                {"role":"user","parts":[{"text":"run"}]},
                {"role":"model","parts":[{
                    "functionCall":{"name":"lookup","args":{"thought_signature":argument}}
                }]}
            ]))
        };
        assert!(apply_replay(&continuation("business-one"), &chain).applied);
        assert!(!apply_replay(&continuation("business-two"), &chain).applied);
    }

    #[test]
    fn mixed_sse_event_delimiters_preserve_signed_content_before_terminal() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        let wire = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"lookup\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}}}}]}}}}\n\ndata: {{\"response\":{{\"candidates\":[{{\"finishReason\":\"STOP\"}}]}}}}\r\n\r\n"
        );
        accumulator.push(wire.as_bytes());
        assert!(accumulator.is_complete());
        assert!(accumulator.finish(&base, None).is_some());
    }

    #[test]
    fn cr_and_mixed_sse_empty_lines_preserve_signed_replay() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let wire = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"lookup\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}}}}]}}}}\r\rdata: {{\"response\":{{\"candidates\":[{{\"finishReason\":\"STOP\"}}]}}}}\n\r\n"
        );
        for split in 0..=wire.len() {
            let mut accumulator = AntigravityReplayStreamAccumulator::default();
            accumulator.push(&wire.as_bytes()[..split]);
            accumulator.push(&wire.as_bytes()[split..]);
            assert!(accumulator.is_complete(), "split={split}");
            assert!(accumulator.finish(&base, None).is_some(), "split={split}");
        }
    }

    #[test]
    fn multi_candidate_replay_requires_a_unique_complete_call_in_stream_and_json() {
        let history = json!([{"role":"user","parts":[{"text":"run"}]}]);
        let base = request(history.clone());
        for (other_id, other_finish, expected) in [
            ("other", "STOP", Some(SIG_A)),
            ("target", "STOP", None),
            ("target", "SAFETY", None),
            ("other", "SAFETY", Some(SIG_A)),
        ] {
            for reverse in [false, true] {
                let mut candidates = vec![
                    json!({"index":0,"content":{"role":"model","parts":[{"functionCall":{"id":"target","name":"find","args":{}},"thoughtSignature":SIG_A}]},"finishReason":"STOP"}),
                    json!({"index":1,"content":{"role":"model","parts":[{"functionCall":{"id":other_id,"name":"find","args":{}},"thoughtSignature":SIG_B}]},"finishReason":other_finish}),
                ];
                if reverse {
                    candidates.reverse();
                }
                let mut accumulator = AntigravityReplayStreamAccumulator {
                    expected: 2,
                    ..Default::default()
                };
                for (i, candidate) in candidates.iter().enumerate() {
                    accumulator.push(
                        format!("data: {}\n\n", json!({"candidates":[candidate]})).as_bytes(),
                    );
                    assert_eq!(accumulator.is_complete(), i == 1);
                }
                let document = json!({"candidates":candidates}).to_string();
                for chain in [
                    accumulator.finish(&base, None),
                    capture_response(&base, document.as_bytes(), None),
                ] {
                    let mut continuation = history.clone();
                    continuation.as_array_mut().unwrap().push(json!({"role":"user","parts":[{"functionResponse":{"id":"target","name":"find","response":{}}}]}));
                    let result = apply_replay(&request(continuation), &chain.unwrap());
                    let body: Value = serde_json::from_slice(&result.body).unwrap();
                    assert_eq!(result.applied, expected.is_some());
                    assert_eq!(
                        body.pointer("/request/contents/1/parts/0/thoughtSignature")
                            .and_then(Value::as_str),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn incomplete_or_ambiguous_candidate_indexes_do_not_publish_replay() {
        let base = request(json!([{"role":"user","parts":[{"text":"run"}]}]));
        let signed = json!({"content":{"role":"model","parts":[{"functionCall":{"id":"one","name":"find","args":{}},"thoughtSignature":SIG_A}]},"finishReason":"STOP"});
        for rows in [
            json!([signed, signed]),
            json!([signed, {"index":1,"finishReason":"STOP"}]),
            json!([{"index":0,"content":signed["content"]}, {"index":1,"finishReason":"STOP"}]),
            json!([{"index":-1,"content":signed["content"],"finishReason":"STOP"}]),
            json!([{"index":0,"content":signed["content"],"finishReason":"SAFETY"}]),
        ] {
            let response = json!({"candidates":rows});
            assert!(
                capture_response(&base, response.to_string().as_bytes(), None).is_none(),
                "{response}"
            );
            let mut stream = AntigravityReplayStreamAccumulator::default();
            stream.push(format!("data: {response}\n\n").as_bytes());
            assert!(stream.finish(&base, None).is_none(), "{response}");
        }
    }

    #[test]
    fn disconnected_nonterminal_signed_stream_does_not_seed_replay() {
        let base = request(json!([{"role":"user","parts":[{"text":"hi"}]}]));
        let mut accumulator = AntigravityReplayStreamAccumulator::default();
        let wire = format!(
            "data: {{\"response\":{{\"candidates\":[{{\"content\":{{\"role\":\"model\",\"parts\":[{{\"functionCall\":{{\"name\":\"lookup\",\"args\":{{}}}},\"thoughtSignature\":\"{SIG_A}\"}}]}}}}]}}}}\n\n"
        );
        accumulator.push(wire.as_bytes());
        assert!(!accumulator.is_complete());
        assert!(accumulator.finish(&base, None).is_none());
    }

    #[test]
    fn session_id_is_conversation_scoped_and_rollover_error_is_exact() {
        let first = derive_session_id("account", "conversation-a", 0).unwrap();
        assert_eq!(
            first,
            derive_session_id("account", "conversation-a", 0).unwrap()
        );
        assert_ne!(
            first,
            derive_session_id("account", "conversation-b", 0).unwrap()
        );
        assert_ne!(
            first,
            derive_session_id("account", "conversation-a", 1).unwrap()
        );
        assert!(first.parse::<i64>().is_ok());
        assert!(is_session_accumulation_error(
            400,
            b"The input token count exceeds the maximum number of tokens allowed 1048576"
        ));
        assert!(!is_session_accumulation_error(
            400,
            b"ordinary context length exceeded"
        ));
        assert!(!is_session_accumulation_error(
            429,
            b"The input token count exceeds the maximum number of tokens allowed 1048576"
        ));
        assert!(is_signature_rejection(
            400,
            b"invalid thoughtSignature in function call history"
        ));
        assert!(!is_signature_rejection(400, b"ordinary invalid schema"));
    }
}
