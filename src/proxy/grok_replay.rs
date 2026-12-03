use std::collections::BTreeMap;
use std::fmt;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::infra::resident_memory::{
    process_resident_memory, ResidentMemoryBudget, ResidentMemoryReservation,
};

use super::request_memory::{
    retained_json_bytes, RequestMemoryBudget, RequestMemoryComponent, RequestMemoryError,
    RequestMemoryReservation,
};
use super::response_semantics::{self, SemanticObservation};
use super::responses_transport::{ResponsesTransportDecoder, ResponsesTransportItem};

const MAX_ENTRIES: usize = 2_048;
const MAX_CALLS: usize = 64;
const MAX_ITEM_BYTES: usize = 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const MAX_INPUT_ITEMS: usize = 256;
const MAX_STREAM_BYTES: usize = 8 * 1024 * 1024;
const MAX_STREAM_ITEMS: usize = 256;
pub(crate) const TTL_MS: i64 = 30 * 60 * 1_000;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GrokReplayScope(String);

impl fmt::Debug for GrokReplayScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("GrokReplayScope(<redacted>)")
    }
}

impl GrokReplayScope {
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
        account_incarnation: u64,
        request_identity_fingerprint: [u8; 32],
        share_id: &str,
        user_namespace: &str,
        session_id: &str,
        turn_index: u64,
        model_family: &str,
        rail: &str,
        upstream_plane: &str,
    ) -> Option<Self> {
        let text = [
            app,
            provider_id,
            runtime_fingerprint,
            account_id,
            share_id,
            user_namespace,
            session_id,
            model_family,
            rail,
            upstream_plane,
        ];
        if text.iter().any(|value| value.trim().is_empty()) {
            return None;
        }
        let mut hasher = Sha256::new();
        hasher.update(b"tokenswitch-client:grok-reasoning-replay:v2\0");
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
            &turn_index.to_string(),
            model_family,
            rail,
            upstream_plane,
        ] {
            hasher.update((value.len() as u64).to_be_bytes());
            hasher.update(value.as_bytes());
        }
        hasher.update(account_incarnation.to_be_bytes());
        hasher.update(request_identity_fingerprint);
        Some(Self(hex::encode(hasher.finalize())))
    }
}

pub(crate) fn user_namespace(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    (!value.is_empty()).then(|| hex::encode(&Sha256::digest(value.as_bytes())[..16]))
}

pub(crate) fn model_family(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 160
        || !value
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("grok"))
    {
        return None;
    }
    // Keep the exact wire ID: different model revisions can use different ciphertext.
    Some(value.to_owned())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GrokReplayProof {
    calls: BTreeMap<String, GrokCallProof>,
}

impl GrokReplayProof {
    pub(crate) fn retained_bytes(&self) -> usize {
        self.calls.iter().fold(
            std::mem::size_of::<Self>().saturating_add(
                self.calls.len().saturating_mul(
                    std::mem::size_of::<String>()
                        .saturating_add(std::mem::size_of::<GrokCallProof>())
                        .saturating_add(std::mem::size_of::<usize>() * 4),
                ),
            ),
            |bytes, (call_id, call)| {
                bytes
                    .saturating_add(call_id.capacity())
                    .saturating_add(call.fingerprint.capacity())
                    .saturating_add(retained_json_bytes(&call.reasoning))
            },
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GrokCallProof {
    fingerprint: String,
    reasoning: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GrokReplaySnapshot {
    generation: u64,
    bytes: usize,
}

impl GrokReplaySnapshot {
    pub(crate) fn generation(self) -> u64 {
        self.generation
    }

    pub(crate) fn retained_bytes(self) -> usize {
        self.bytes
    }
}

struct Entry {
    proof: Option<GrokReplayProof>,
    generation: u64,
    touched_at_ms: i64,
    expires_at_ms: i64,
    bytes: usize,
    _memory: ResidentMemoryReservation,
}

#[derive(Default)]
struct Store {
    entries: BTreeMap<GrokReplayScope, Entry>,
    generation: u64,
    total_bytes: usize,
}

pub(crate) struct GrokReplayCache {
    store: Mutex<Store>,
    parent: ResidentMemoryBudget,
}

impl Default for GrokReplayCache {
    fn default() -> Self {
        Self::with_parent(process_resident_memory())
    }
}

impl fmt::Debug for GrokReplayCache {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("GrokReplayCache(<opaque>)")
    }
}

impl GrokReplayCache {
    fn with_parent(parent: ResidentMemoryBudget) -> Self {
        Self {
            store: Mutex::new(Store::default()),
            parent,
        }
    }

    pub(crate) async fn snapshot(
        &self,
        scope: &GrokReplayScope,
        now_ms: i64,
    ) -> GrokReplaySnapshot {
        let mut store = self.store.lock().await;
        prune(&mut store, now_ms);
        if !store.entries.contains_key(scope)
            && !reserve(&mut store, scope.clone(), now_ms, &self.parent)
        {
            // Optional replay cannot publish without an admitted CAS owner.
            // A fresh uninstalled generation also fences older writers.
            return GrokReplaySnapshot {
                generation: next_generation(&mut store),
                bytes: 0,
            };
        }
        let entry = store.entries.get_mut(scope).expect("scope is reserved");
        entry.touched_at_ms = now_ms;
        entry.expires_at_ms = now_ms.saturating_add(TTL_MS);
        GrokReplaySnapshot {
            generation: entry.generation,
            bytes: entry.bytes,
        }
    }

    pub(crate) async fn get_accounted(
        &self,
        scope: &GrokReplayScope,
        now_ms: i64,
        request_memory: Option<&RequestMemoryBudget>,
    ) -> Result<
        (
            Option<GrokReplayProof>,
            GrokReplaySnapshot,
            Option<RequestMemoryReservation>,
        ),
        RequestMemoryError,
    > {
        let mut store = self.store.lock().await;
        prune(&mut store, now_ms);
        if !store.entries.contains_key(scope)
            && !reserve(&mut store, scope.clone(), now_ms, &self.parent)
        {
            return Ok((
                None,
                GrokReplaySnapshot {
                    generation: next_generation(&mut store),
                    bytes: 0,
                },
                None,
            ));
        }
        let entry = store.entries.get_mut(scope).expect("scope is reserved");
        entry.touched_at_ms = now_ms;
        entry.expires_at_ms = now_ms.saturating_add(TTL_MS);
        let snapshot = GrokReplaySnapshot {
            generation: entry.generation,
            bytes: entry.bytes,
        };
        // Reserve while the cache entry is still borrowed so a rejected
        // request never clones the retained proof first.
        let reservation = request_memory
            .map(|budget| {
                budget.reserve(
                    RequestMemoryComponent::ReasoningReplay,
                    snapshot.retained_bytes(),
                )
            })
            .transpose()?;
        Ok((entry.proof.clone(), snapshot, reservation))
    }

    #[cfg(test)]
    pub(crate) async fn get(
        &self,
        scope: &GrokReplayScope,
        now_ms: i64,
    ) -> (Option<GrokReplayProof>, GrokReplaySnapshot) {
        let (proof, snapshot, _) = self
            .get_accounted(scope, now_ms, None)
            .await
            .expect("unbudgeted test cache read cannot fail");
        (proof, snapshot)
    }

    pub(crate) async fn replace_if_unchanged(
        &self,
        scope: GrokReplayScope,
        snapshot: GrokReplaySnapshot,
        proof: GrokReplayProof,
        now_ms: i64,
    ) -> bool {
        if valid_proof_bytes(&proof).is_none() {
            return false;
        }
        let bytes = proof.retained_bytes();
        if bytes > MAX_ENTRY_BYTES {
            return false;
        }
        let mut store = self.store.lock().await;
        prune(&mut store, now_ms);
        if store.entries.get(&scope).map(|entry| entry.generation) != Some(snapshot.generation) {
            return false;
        }
        remove(&mut store, &scope);
        let Some(memory) = self.parent.reserve(entry_retained_bytes(&scope, bytes)) else {
            // Do not expose the superseded proof again after a failed update.
            return false;
        };
        let generation = next_generation(&mut store);
        store.total_bytes = store.total_bytes.saturating_add(bytes);
        store.entries.insert(
            scope,
            Entry {
                proof: Some(proof),
                generation,
                touched_at_ms: now_ms,
                expires_at_ms: now_ms.saturating_add(TTL_MS),
                bytes,
                _memory: memory,
            },
        );
        enforce_limits(&mut store);
        true
    }

    pub(crate) async fn delete_if_unchanged(
        &self,
        scope: &GrokReplayScope,
        snapshot: GrokReplaySnapshot,
        now_ms: i64,
    ) -> bool {
        let mut store = self.store.lock().await;
        if store.entries.get(scope).map(|entry| entry.generation) != Some(snapshot.generation) {
            return false;
        }
        remove(&mut store, scope);
        reserve(&mut store, scope.clone(), now_ms, &self.parent);
        true
    }

    #[cfg(test)]
    pub(crate) async fn proof_count(&self) -> usize {
        self.store
            .lock()
            .await
            .entries
            .values()
            .filter(|entry| entry.proof.is_some())
            .count()
    }

    #[cfg(test)]
    pub(crate) async fn entry_count(&self) -> usize {
        self.store.lock().await.entries.len()
    }
}

fn next_generation(store: &mut Store) -> u64 {
    store.generation = store.generation.saturating_add(1).max(1);
    store.generation
}

fn entry_retained_bytes(scope: &GrokReplayScope, proof_bytes: usize) -> usize {
    // A sparse B-tree node per entry is deliberately conservative. Deletion
    // frees nodes, unlike retaining the high-water capacity of a HashMap.
    std::mem::size_of::<(GrokReplayScope, Entry)>()
        .saturating_add(std::mem::size_of::<usize>() * 2)
        .saturating_mul(12)
        .saturating_add(scope.0.capacity())
        .saturating_add(proof_bytes)
}

fn reserve(
    store: &mut Store,
    scope: GrokReplayScope,
    now_ms: i64,
    parent: &ResidentMemoryBudget,
) -> bool {
    let Some(memory) = parent.reserve(entry_retained_bytes(&scope, 0)) else {
        return false;
    };
    let generation = next_generation(store);
    store.entries.insert(
        scope,
        Entry {
            proof: None,
            generation,
            touched_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(TTL_MS),
            bytes: 0,
            _memory: memory,
        },
    );
    enforce_limits(store);
    true
}

fn remove(store: &mut Store, scope: &GrokReplayScope) {
    if let Some(entry) = store.entries.remove(scope) {
        store.total_bytes = store.total_bytes.saturating_sub(entry.bytes);
    }
}

fn prune(store: &mut Store, now_ms: i64) {
    store.entries.retain(|_, entry| {
        if entry.expires_at_ms > now_ms {
            true
        } else {
            store.total_bytes = store.total_bytes.saturating_sub(entry.bytes);
            false
        }
    });
}

fn enforce_limits(store: &mut Store) {
    while store.entries.len() > MAX_ENTRIES || store.total_bytes > MAX_TOTAL_BYTES {
        let Some(scope) = store
            .entries
            .iter()
            .min_by_key(|(_, entry)| (entry.touched_at_ms, entry.generation))
            .map(|(scope, _)| scope.clone())
        else {
            break;
        };
        remove(store, &scope);
    }
}

fn valid_proof_bytes(proof: &GrokReplayProof) -> Option<usize> {
    if proof.calls.is_empty() || proof.calls.len() > MAX_CALLS {
        return None;
    }
    crate::infra::resident_memory::serialized_json_bytes(proof, MAX_ENTRY_BYTES)
}

#[derive(Debug)]
pub(crate) struct ApplyResult {
    pub(crate) body: Bytes,
    pub(crate) applied: bool,
    pub(crate) context_mismatch: bool,
}

pub(crate) fn apply(body: &[u8], proof: &GrokReplayProof) -> ApplyResult {
    let Ok(mut document) = serde_json::from_slice::<Value>(body) else {
        return unchanged(body, false);
    };
    let Some(input) = document.get_mut("input").and_then(Value::as_array_mut) else {
        return unchanged(body, false);
    };
    if input.len() > MAX_INPUT_ITEMS {
        return unchanged(body, true);
    }
    let mut seen = BTreeMap::new();
    for item in input.iter() {
        if item.get("type").and_then(Value::as_str) != Some("function_call") {
            continue;
        }
        let Some(call_id) = bounded_call_id(item.get("call_id"), 256) else {
            return unchanged(body, true);
        };
        let Some(fingerprint) = call_fingerprint(item) else {
            return unchanged(body, true);
        };
        if seen
            .insert(call_id.to_string(), fingerprint.clone())
            .is_some()
        {
            return unchanged(body, true);
        }
        if proof
            .calls
            .get(call_id)
            .is_some_and(|cached| cached.fingerprint != fingerprint)
        {
            return unchanged(body, true);
        }
    }
    let mut rebuilt = Vec::with_capacity(input.len().saturating_add(proof.calls.len()));
    let mut applied = false;
    let mut last_injected: Option<Value> = None;
    for item in input.drain(..) {
        let cached = (item.get("type").and_then(Value::as_str) == Some("function_call"))
            .then(|| item.get("call_id").and_then(Value::as_str))
            .flatten()
            .and_then(|call_id| proof.calls.get(call_id));
        if let Some(cached) = cached {
            let already_preceded = rebuilt
                .last()
                .and_then(|value: &Value| value.get("type"))
                .and_then(Value::as_str)
                == Some("reasoning");
            if !already_preceded && last_injected.as_ref() != Some(&cached.reasoning) {
                rebuilt.push(cached.reasoning.clone());
                last_injected = Some(cached.reasoning.clone());
                applied = true;
            }
        }
        rebuilt.push(item);
    }
    *input = rebuilt;
    if !applied {
        return unchanged(body, false);
    }
    serde_json::to_vec(&document)
        .map(Bytes::from)
        .map(|body| ApplyResult {
            body,
            applied: true,
            context_mismatch: false,
        })
        .unwrap_or_else(|_| unchanged(body, true))
}

fn unchanged(body: &[u8], context_mismatch: bool) -> ApplyResult {
    ApplyResult {
        body: Bytes::copy_from_slice(body),
        applied: false,
        context_mismatch,
    }
}

fn call_fingerprint(item: &Value) -> Option<String> {
    let name = bounded_raw_text(item.get("name"), 256)?;
    let arguments = item.get("arguments").unwrap_or(&Value::Null);
    let canonical = canonical_value(arguments);
    let mut hasher = Sha256::new();
    hasher.update(b"tokenswitch-client:grok-call:v1\0");
    hasher.update(name.as_bytes());
    hasher.update([0]);
    hasher.update(serde_json::to_vec(&canonical).ok()?);
    Some(hex::encode(hasher.finalize()))
}

fn canonical_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(Map::from_iter(
            object
                .iter()
                .map(|(key, value)| (key.clone(), canonical_value(value)))
                .collect::<BTreeMap<_, _>>(),
        )),
        Value::Array(values) => Value::Array(values.iter().map(canonical_value).collect()),
        _ => value.clone(),
    }
}

fn bounded_text(value: Option<&Value>, max: usize) -> Option<&str> {
    value?
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= max)
}

fn bounded_raw_text(value: Option<&Value>, max: usize) -> Option<&str> {
    value?
        .as_str()
        .filter(|value| !value.trim().is_empty() && value.len() <= max)
}

fn bounded_call_id(value: Option<&Value>, max: usize) -> Option<&str> {
    bounded_raw_text(value, max).filter(|value| value.trim() == *value)
}

fn sanitize_reasoning(item: &Value) -> Option<Value> {
    if item.get("type").and_then(Value::as_str) != Some("reasoning") {
        return None;
    }
    let encrypted = bounded_text(item.get("encrypted_content"), MAX_ITEM_BYTES)?;
    if encrypted.len() < 16 {
        return None;
    }
    let mut output = Map::new();
    output.insert("type".to_string(), Value::String("reasoning".to_string()));
    for key in ["id", "summary", "content", "encrypted_content"] {
        if let Some(value) = item.get(key).filter(|value| !value.is_null()) {
            output.insert(key.to_string(), value.clone());
        }
    }
    let value = Value::Object(output);
    (serde_json::to_vec(&value).ok()?.len() <= MAX_ITEM_BYTES).then_some(value)
}

pub(crate) fn capture_document(body: &[u8]) -> Option<GrokReplayProof> {
    let document = serde_json::from_slice::<Value>(body).ok()?;
    let response = document.get("response").unwrap_or(&document);
    if response.get("status").and_then(Value::as_str) != Some("completed") {
        return None;
    }
    capture_output(response.get("output")?.as_array()?)
}

fn capture_output(output: &[Value]) -> Option<GrokReplayProof> {
    let mut current = None;
    let mut calls = BTreeMap::new();
    for item in output {
        match item.get("type").and_then(Value::as_str) {
            Some("reasoning") => current = sanitize_reasoning(item),
            Some("function_call") => {
                let reasoning = current.clone()?;
                let call_id = bounded_call_id(item.get("call_id"), 256)?.to_string();
                let fingerprint = call_fingerprint(item)?;
                if calls
                    .insert(
                        call_id,
                        GrokCallProof {
                            fingerprint,
                            reasoning,
                        },
                    )
                    .is_some()
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    let proof = GrokReplayProof { calls };
    valid_proof_bytes(&proof).map(|_| proof)
}

pub(crate) fn is_explicit_rejection(status: u16, body: &[u8]) -> bool {
    if status != 400 || body.len() > 64 * 1024 {
        return false;
    }
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    is_explicit_rejection_value(&value)
}

pub(crate) fn is_explicit_rejection_value(value: &Value) -> bool {
    let error = value
        .pointer("/response/error")
        .or_else(|| value.pointer("/response/status_details/error"))
        .or_else(|| value.get("error"))
        .unwrap_or(value);
    let code = error
        .get("code")
        .or_else(|| error.get("type"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let exact_code = matches!(
        code.as_str(),
        "invalid_reasoning"
            | "missing_reasoning"
            | "reasoning_rejected"
            | "invalid_encrypted_content"
    );
    let exact_message = message.contains("could not decode the compaction blob")
        || message.contains("could not decrypt the provided encrypted_content");
    (exact_code && (message.contains("reasoning") || message.contains("encrypted_content")))
        || exact_message
}

#[derive(Debug)]
pub(crate) struct GrokReplayStreamAccumulator {
    decoder: ResponsesTransportDecoder,
    output: Vec<Value>,
    terminal: Option<Value>,
    done_seen: bool,
    bytes: usize,
    invalid: bool,
}

impl Default for GrokReplayStreamAccumulator {
    fn default() -> Self {
        Self {
            decoder: ResponsesTransportDecoder::new(MAX_ITEM_BYTES, MAX_STREAM_BYTES),
            output: Vec::new(),
            terminal: None,
            done_seen: false,
            bytes: 0,
            invalid: false,
        }
    }
}

impl GrokReplayStreamAccumulator {
    pub(crate) fn retained_bytes(&self) -> usize {
        let output = self.output.iter().fold(
            self.output
                .capacity()
                .saturating_mul(std::mem::size_of::<Value>()),
            |bytes, value| bytes.saturating_add(retained_json_bytes(value)),
        );
        self.decoder
            .retained_bytes()
            .saturating_add(output)
            .saturating_add(self.terminal.as_ref().map_or(0, retained_json_bytes))
    }

    pub(crate) fn push(&mut self, chunk: &[u8]) {
        if self.invalid {
            return;
        }
        let Some(next) = self.bytes.checked_add(chunk.len()) else {
            self.invalid = true;
            self.clear();
            return;
        };
        if next > MAX_STREAM_BYTES {
            self.invalid = true;
            self.clear();
            return;
        }
        self.bytes = next;
        match self.decoder.push(chunk) {
            Ok(items) => self.observe(items),
            Err(_) => {
                self.invalid = true;
                self.clear();
            }
        }
    }

    pub(crate) fn finish(mut self) -> Option<GrokReplayProof> {
        if self.invalid {
            return None;
        }
        let items = self.decoder.finish().ok()?;
        self.observe(items);
        if self.invalid {
            return None;
        }
        let terminal = self.terminal?;
        let response = terminal.get("response")?;
        if response.get("status").and_then(Value::as_str) != Some("completed") {
            return None;
        }
        if let Some(items) = response.get("output").and_then(Value::as_array) {
            if !items.is_empty() {
                self.output = items.clone();
            }
        }
        capture_output(&self.output)
    }

    fn observe(&mut self, items: Vec<ResponsesTransportItem>) {
        for item in items {
            let (declared_event, value) = match item {
                ResponsesTransportItem::Liveness(_) => continue,
                ResponsesTransportItem::Done => {
                    if self.terminal.is_none() || self.done_seen {
                        self.invalid = true;
                        self.clear();
                        return;
                    }
                    self.done_seen = true;
                    continue;
                }
                ResponsesTransportItem::Json {
                    declared_event,
                    value,
                } => (declared_event, value),
            };
            // Replay proof is retained across requests, so its terminal
            // boundary must be stricter than a best-effort output observer.
            // A second JSON event after completion cannot add a trusted item.
            if self.terminal.is_some() || self.done_seen {
                self.invalid = true;
                self.clear();
                return;
            }
            let event_type = value
                .get("type")
                .and_then(Value::as_str)
                .or(declared_event.as_deref());
            if matches!(
                event_type,
                Some(
                    "response.failed"
                        | "response.incomplete"
                        | "response.cancelled"
                        | "response.canceled"
                        | "error"
                )
            ) || matches!(
                response_semantics::classify_value(&value),
                SemanticObservation::Failure(_)
                    | SemanticObservation::IncompleteTerminal
                    | SemanticObservation::ErrorFrame(_)
            ) {
                self.invalid = true;
                self.clear();
                return;
            }
            match event_type {
                Some("response.output_item.done") => {
                    let Some(item) = value.get("item").filter(|item| item.is_object()) else {
                        self.invalid = true;
                        self.clear();
                        return;
                    };
                    if self.output.len() >= MAX_STREAM_ITEMS {
                        self.invalid = true;
                        self.clear();
                        return;
                    }
                    self.output.push(item.clone());
                }
                Some("response.completed") => {
                    if self.terminal.replace(value).is_some() {
                        self.invalid = true;
                        self.clear();
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    fn clear(&mut self) {
        self.decoder = ResponsesTransportDecoder::new(MAX_ITEM_BYTES, MAX_STREAM_BYTES);
        self.output = Vec::new();
        self.terminal = None;
        self.done_seen = false;
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proof() -> GrokReplayProof {
        capture_document(
            &serde_json::to_vec(&json!({
                "status":"completed",
                "output":[
                    {"type":"reasoning","id":"rs_1","encrypted_content":"opaque-reasoning-proof-1234567890","summary":[]},
                    {"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{\"x\":1}"},
                    {"type":"function_call","call_id":"call_2","name":"lookup","arguments":"{\"x\":2}"}
                ]
            }))
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn replay_model_scope_preserves_the_exact_wire_id_and_revision() {
        let id = "grok-composer-2.5-fast@R1";
        assert_eq!(model_family(id).as_deref(), Some(id));
        for other in [
            "grok-composer-2.5-fast",
            "grok-composer-2.5-fast@r1",
            "grok-composer-2.5-fast@R2",
        ] {
            assert_ne!(model_family(id), model_family(other));
        }
        assert!(model_family("cursor-composer-fast").is_none());
    }

    #[test]
    fn parallel_calls_restore_one_exact_reasoning_item() {
        let body = serde_json::to_vec(&json!({"input":[
            {"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{\"x\":1}"},
            {"type":"function_call","call_id":"call_2","name":"lookup","arguments":"{\"x\":2}"},
            {"type":"function_call_output","call_id":"call_1","output":"a"},
            {"type":"function_call_output","call_id":"call_2","output":"b"}
        ]}))
        .unwrap();
        let applied = apply(&body, &proof());
        assert!(applied.applied);
        let value: Value = serde_json::from_slice(&applied.body).unwrap();
        assert_eq!(value["input"][0]["type"], "reasoning");
        assert_eq!(value["input"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn edited_or_duplicate_calls_fail_closed_without_partial_mutation() {
        for input in [
            json!([{"type":"function_call","call_id":"call_1","name":"other","arguments":"{\"x\":1}"}]),
            json!([
                {"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{\"x\":1}"},
                {"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{\"x\":1}"}
            ]),
        ] {
            let body = serde_json::to_vec(&json!({"input":input})).unwrap();
            let result = apply(&body, &proof());
            assert!(!result.applied);
            assert!(result.context_mismatch);
            assert_eq!(result.body.as_ref(), body);
        }
    }

    #[test]
    fn replay_rejects_whitespace_edits_to_call_name_and_id() {
        for input in [
            json!([{"type":"function_call","call_id":"call_1","name":" lookup ","arguments":"{\"x\":1}"}]),
            json!([{"type":"function_call","call_id":" call_1 ","name":"lookup","arguments":"{\"x\":1}"}]),
        ] {
            let body = serde_json::to_vec(&json!({"input":input})).unwrap();
            let result = apply(&body, &proof());
            assert!(
                !result.applied,
                "edited identity must not reuse proof: {input}"
            );
            assert!(result.context_mismatch, "{input}");
            assert_eq!(result.body.as_ref(), body);
        }

        let upstream_padded_id = json!({"status":"completed","output":[
            {"type":"reasoning","encrypted_content":"opaque-reasoning-proof-1234567890"},
            {"type":"function_call","call_id":" call_1 ","name":"lookup","arguments":"{\"x\":1}"}
        ]});
        assert!(capture_document(upstream_padded_id.to_string().as_bytes()).is_none());

        let upstream_padded_name = json!({"status":"completed","output":[
            {"type":"reasoning","encrypted_content":"opaque-reasoning-proof-1234567890"},
            {"type":"function_call","call_id":"call_1","name":" lookup ","arguments":"{\"x\":1}"}
        ]});
        let padded_proof = capture_document(upstream_padded_name.to_string().as_bytes()).unwrap();
        let edited = json!({"input":[
            {"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{\"x\":1}"}
        ]});
        let edited_body = edited.to_string();
        let result = apply(edited_body.as_bytes(), &padded_proof);
        assert!(!result.applied);
        assert!(result.context_mismatch);
        assert_eq!(result.body.as_ref(), edited_body.as_bytes());

        let exact = json!({"input":[
            {"type":"function_call","call_id":"call_1","name":" lookup ","arguments":"{\"x\":1}"}
        ]});
        let result = apply(exact.to_string().as_bytes(), &padded_proof);
        assert!(result.applied);
        assert!(!result.context_mismatch);
    }

    #[test]
    fn recovery_classifier_accepts_only_frozen_reasoning_rejections() {
        for body in [
            json!({"error":{"code":"missing_reasoning","message":"reasoning item is missing"}}),
            json!({"error":{"type":"invalid_request_error","message":"could not decrypt the provided encrypted_content"}}),
        ] {
            assert!(is_explicit_rejection(
                400,
                &serde_json::to_vec(&body).unwrap()
            ));
        }
        for body in [
            json!({"error":{"code":"invalid_schema","message":"reasoning property is malformed"}}),
            json!({"error":{"code":"invalid_reasoning","message":"token expired"}}),
            json!({"error":{"code":"rate_limit","message":"reasoning capacity exceeded"}}),
        ] {
            assert!(!is_explicit_rejection(
                400,
                &serde_json::to_vec(&body).unwrap()
            ));
        }
        let exact = serde_json::to_vec(&json!({
            "error":{"code":"missing_reasoning","message":"reasoning item is missing"}
        }))
        .unwrap();
        assert!(!is_explicit_rejection(401, &exact));
        assert!(!is_explicit_rejection(429, &exact));
        assert!(is_explicit_rejection_value(&json!({
            "type":"response.failed",
            "response":{"status":"failed","error":{
                "code":"missing_reasoning",
                "message":"reasoning item is missing"
            }}
        })));
    }

    #[test]
    fn stream_capture_handles_fragmented_crlf_and_raw_websocket_json() {
        let mut sse = GrokReplayStreamAccumulator::default();
        sse.push(b"data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"opaque-reasoning-proof-1234567890\"}}\r\n\r");
        sse.push(b"\ndata: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"lookup\",\"arguments\":\"{}\"}}\r\n\r\n");
        sse.push(b"data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[]}}\r\n\r\n");
        assert!(sse.finish().is_some());

        let mut websocket = GrokReplayStreamAccumulator::default();
        for value in [
            json!({"type":"response.output_item.done","item":{"type":"reasoning","encrypted_content":"opaque-reasoning-proof-1234567890"}}),
            json!({"type":"response.output_item.done","item":{"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{}"}}),
            json!({"type":"response.completed","response":{"status":"completed","output":[]}}),
        ] {
            websocket.push(&serde_json::to_vec(&value).unwrap());
        }
        assert!(websocket.finish().is_some());
    }

    #[test]
    fn stream_capture_rejects_events_after_completion() {
        let prefix = concat!(
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"opaque-reasoning-proof-1234567890\"}}\n\n",
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"lookup\",\"arguments\":\"{}\"}}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[]}}\n\n"
        );
        for trailing in [
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"late-proof-1234567890\"}}\n\n",
            "data: {\"type\":\"error\",\"error\":{\"message\":\"late\"}}\n\n",
            "data: {\"type\":\"response.failed\",\"response\":{\"status\":\"failed\"}}\n\n",
        ] {
            let mut accumulator = GrokReplayStreamAccumulator::default();
            accumulator.push(prefix.as_bytes());
            accumulator.push(trailing.as_bytes());
            assert!(accumulator.finish().is_none(), "{trailing}");
        }
    }

    #[test]
    fn stream_capture_rejects_error_before_completion() {
        let prefix = concat!(
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"opaque-reasoning-proof-1234567890\"}}\n\n",
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"lookup\",\"arguments\":\"{}\"}}\n\n"
        );
        let completed = "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[]}}\n\n";
        for failing in [
            "data: {\"type\":\"error\",\"error\":{\"message\":\"early\"}}\n\n",
            "event: error\ndata: {\"error\":{\"message\":\"early\"}}\n\n",
            "data: {\"type\":\"response.cancelled\",\"response\":{\"status\":\"cancelled\"}}\n\n",
            "data: {\"type\":\"response.incomplete\",\"response\":{\"status\":\"incomplete\"}}\n\n",
        ] {
            let mut accumulator = GrokReplayStreamAccumulator::default();
            accumulator.push(prefix.as_bytes());
            accumulator.push(failing.as_bytes());
            accumulator.push(completed.as_bytes());
            assert!(accumulator.finish().is_none(), "{failing}");
        }
    }

    #[test]
    fn stream_capture_requires_terminal_before_unique_done_sentinel() {
        let completed = concat!(
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"opaque-reasoning-proof-1234567890\"}}\n\n",
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"lookup\",\"arguments\":\"{}\"}}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[]}}\n\n"
        );
        let mut accepted = GrokReplayStreamAccumulator::default();
        accepted.push(completed.as_bytes());
        accepted.push(b"data: [DONE]\n\n");
        assert!(accepted.finish().is_some());

        let mut duplicate = GrokReplayStreamAccumulator::default();
        duplicate.push(completed.as_bytes());
        duplicate.push(b"data: [DONE]\n\ndata: [DONE]\n\n");
        assert!(duplicate.finish().is_none());

        let mut early = GrokReplayStreamAccumulator::default();
        early.push(b"data: [DONE]\n\n");
        early.push(completed.as_bytes());
        assert!(early.finish().is_none());
    }

    #[test]
    fn replay_proof_and_stream_retained_bytes_are_bounded_and_releasable() {
        let proof = proof();
        assert!(proof.retained_bytes() > 0);
        assert!(proof.retained_bytes() <= MAX_ENTRY_BYTES);

        let mut accumulator = GrokReplayStreamAccumulator::default();
        assert_eq!(accumulator.retained_bytes(), 0);
        accumulator.push(
            b"data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"encrypted_content\":\"opaque-reasoning-proof-1234567890\"}}\n\n",
        );
        assert!(accumulator.retained_bytes() > 0);
        accumulator.invalid = true;
        accumulator.clear();
        assert!(accumulator.output.is_empty());
        assert!(accumulator.terminal.is_none());
        assert_eq!(accumulator.retained_bytes(), 0);
    }

    #[tokio::test]
    async fn cache_cas_ttl_and_scope_are_bounded() {
        let cache = GrokReplayCache::default();
        let scope = GrokReplayScope("scope-a".into());
        let (_, snapshot) = cache.get(&scope, 1).await;
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), snapshot, proof(), 2)
                .await
        );
        assert!(
            !cache
                .replace_if_unchanged(scope.clone(), snapshot, proof(), 3)
                .await
        );
        assert!(cache.get(&scope, 3).await.0.is_some());
        let (_, retained_snapshot) = cache.get(&scope, 4).await;
        assert_eq!(retained_snapshot.retained_bytes(), proof().retained_bytes());
        assert!(cache.get(&scope, 4 + TTL_MS).await.0.is_none());
        assert!(cache
            .get(&GrokReplayScope("scope-b".into()), 3)
            .await
            .0
            .is_none());
    }

    #[tokio::test]
    async fn cache_read_reserves_before_returning_a_proof_clone() {
        let cache = GrokReplayCache::default();
        let scope = GrokReplayScope("scope-accounted".into());
        let snapshot = cache.snapshot(&scope, 1).await;
        let proof = proof();
        let retained = proof.retained_bytes();
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), snapshot, proof, 2)
                .await
        );

        let exhausted = RequestMemoryBudget::new(retained.saturating_sub(1));
        assert!(cache
            .get_accounted(&scope, 3, Some(&exhausted))
            .await
            .is_err());
        assert!(exhausted.is_exhausted());
        assert_eq!(exhausted.snapshot().used_bytes, 0);

        let exact = RequestMemoryBudget::new(retained);
        let (cloned, cloned_snapshot, reservation) =
            cache.get_accounted(&scope, 4, Some(&exact)).await.unwrap();
        assert!(cloned.is_some());
        assert_eq!(cloned_snapshot.retained_bytes(), retained);
        assert_eq!(exact.snapshot().used_bytes, retained);
        drop(reservation);
        assert_eq!(exact.snapshot().used_bytes, 0);
    }

    #[tokio::test]
    async fn grok_r4_replay_cache_and_request_clone_have_independent_owners() {
        let parent = ResidentMemoryBudget::new(None);
        let cache = GrokReplayCache::with_parent(parent.clone());
        let scope = GrokReplayScope("resident-scope".into());
        let snapshot = cache.snapshot(&scope, 1).await;
        let tombstone_bytes = parent.snapshot().used_bytes;
        assert!(tombstone_bytes > 0);
        let proof = proof();
        let proof_bytes = proof.retained_bytes();
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), snapshot, proof, 2)
                .await
        );
        let cache_bytes = parent.snapshot().used_bytes;
        assert!(cache_bytes > tombstone_bytes);
        let request = RequestMemoryBudget::with_parent(proof_bytes, parent.clone());
        let (copy, _, memory) = cache
            .get_accounted(&scope, 3, Some(&request))
            .await
            .unwrap();
        assert!(copy.is_some());
        assert_eq!(parent.snapshot().used_bytes, cache_bytes + proof_bytes);
        drop(cache);
        assert_eq!(parent.snapshot().used_bytes, proof_bytes);
        drop(copy);
        drop(memory);
        assert_eq!(parent.snapshot().used_bytes, 0);
    }

    #[tokio::test]
    async fn grok_r4_replay_capacity_miss_cannot_install_an_unowned_generation() {
        let parent = ResidentMemoryBudget::new(Some(0));
        let cache = GrokReplayCache::with_parent(parent.clone());
        let scope = GrokReplayScope("rejected-scope".into());
        let rejected = cache.snapshot(&scope, 1).await;
        assert_eq!(cache.entry_count().await, 0);
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert!(cache
            .get_accounted(&scope, 2, None)
            .await
            .unwrap()
            .0
            .is_none());
        parent.configure_limit(None);
        let current = cache.snapshot(&scope, 3).await;
        assert_ne!(rejected.generation(), current.generation());
        assert!(
            !cache
                .replace_if_unchanged(scope.clone(), rejected, proof(), 4)
                .await
        );
        assert!(cache.replace_if_unchanged(scope, current, proof(), 5).await);
        drop(cache);
        assert_eq!(parent.snapshot().used_bytes, 0);
    }

    #[tokio::test]
    async fn grok_r4_replay_rejected_replacement_invalidates_the_old_proof() {
        let parent = ResidentMemoryBudget::new(None);
        let cache = GrokReplayCache::with_parent(parent.clone());
        let scope = GrokReplayScope("replacement-scope".into());
        let initial = cache.snapshot(&scope, 1).await;
        assert!(
            cache
                .replace_if_unchanged(scope.clone(), initial, proof(), 2)
                .await
        );
        let old = cache.snapshot(&scope, 3).await;
        parent.configure_limit(Some(0));
        assert!(
            !cache
                .replace_if_unchanged(scope.clone(), old, proof(), 4)
                .await
        );
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert_eq!(cache.proof_count().await, 0);
        assert!(!cache.delete_if_unchanged(&scope, old, 5).await);
    }

    #[tokio::test]
    async fn grok_r4_replay_expiry_eviction_and_delete_release_resident_owners() {
        let parent = ResidentMemoryBudget::new(None);
        let cache = GrokReplayCache::with_parent(parent.clone());
        let scope = GrokReplayScope("evicted-scope".into());
        let old = cache.snapshot(&scope, 0).await;
        let each = parent.snapshot().used_bytes;
        for index in 0..MAX_ENTRIES {
            cache
                .snapshot(&GrokReplayScope(format!("entry-{index}")), 1)
                .await;
        }
        assert_eq!(cache.entry_count().await, MAX_ENTRIES);
        assert!(
            !cache
                .replace_if_unchanged(scope.clone(), old, proof(), 2)
                .await
        );
        let current = cache.snapshot(&scope, TTL_MS + 2).await;
        assert_eq!(cache.entry_count().await, 1);
        assert_eq!(parent.snapshot().used_bytes, each);
        assert!(cache.delete_if_unchanged(&scope, current, TTL_MS + 3).await);
        assert_eq!(parent.snapshot().used_bytes, each);
        assert!(
            !cache
                .replace_if_unchanged(scope, current, proof(), TTL_MS + 4)
                .await
        );
        drop(cache);
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert_eq!(parent.snapshot().active_reservations, 0);
    }

    #[test]
    fn derived_scope_fences_every_binding_and_transport_dimension() {
        let base = [
            "codex",
            "provider-a",
            "runtime-a",
            "account-a",
            "share-a",
            "user-a",
            "session-a",
            "grok-4.6",
            "http",
            "api.x.ai",
        ];
        let derive = |values: [&str; 10],
                      provider_revision,
                      auth_generation,
                      token_generation,
                      incarnation,
                      fingerprint,
                      turn| {
            GrokReplayScope::derive(
                values[0],
                values[1],
                provider_revision,
                values[2],
                values[3],
                auth_generation,
                token_generation,
                incarnation,
                fingerprint,
                values[4],
                values[5],
                values[6],
                turn,
                values[7],
                values[8],
                values[9],
            )
            .unwrap()
        };
        let expected = derive(base, 7, 11, 13, 19, [1; 32], 17);
        for index in 0..base.len() {
            let mut changed = base;
            changed[index] = match index {
                0 => "claude",
                1 => "provider-b",
                2 => "runtime-b",
                3 => "account-b",
                4 => "share-b",
                5 => "user-b",
                6 => "session-b",
                7 => "grok-4.7",
                8 => "websocket",
                _ => "cli-chat-proxy.grok.com",
            };
            assert_ne!(derive(changed, 7, 11, 13, 19, [1; 32], 17), expected);
        }
        for changed in [
            derive(base, 8, 11, 13, 19, [1; 32], 17),
            derive(base, 7, 12, 13, 19, [1; 32], 17),
            derive(base, 7, 11, 14, 19, [1; 32], 17),
            derive(base, 7, 11, 13, 20, [1; 32], 17),
            derive(base, 7, 11, 13, 19, [2; 32], 17),
            derive(base, 7, 11, 13, 19, [1; 32], 18),
        ] {
            assert_ne!(changed, expected);
        }
    }
}
