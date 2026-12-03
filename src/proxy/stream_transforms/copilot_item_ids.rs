//! Copilot can assign fresh item IDs at each stage of one Responses stream.
use super::{Bytes, ProxyError, Value, MAX_STREAM_TRANSFORM_SSE_EVENT_BYTES};
use crate::proxy::sse_transport::raw::{
    rewrite_sse_data_payload, sse_data_payload, RawSseEventDecoder,
};
use std::collections::BTreeMap;

#[derive(Debug)]
pub(super) struct CopilotItemIds {
    decoder: RawSseEventDecoder,
    by_index: BTreeMap<u64, (String, String)>,
    identity_bytes: usize,
}

impl CopilotItemIds {
    pub(super) fn new() -> Self {
        Self {
            decoder: RawSseEventDecoder::new(MAX_STREAM_TRANSFORM_SSE_EVENT_BYTES),
            by_index: BTreeMap::new(),
            identity_bytes: 0,
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.decoder
            .retained_bytes()
            .saturating_add(self.identity_bytes)
    }

    pub(super) fn push(&mut self, chunk: Bytes) -> Result<Bytes, ProxyError> {
        let events = self.decoder.push(&chunk)?;
        self.normalize(events)
    }

    pub(super) fn finish(&mut self) -> Result<Bytes, ProxyError> {
        let events = self.decoder.finish()?;
        self.normalize(events)
    }

    fn normalize(&mut self, events: Vec<Vec<u8>>) -> Result<Bytes, ProxyError> {
        let mut output = Vec::new();
        for event in events {
            if let Some(mut value) =
                sse_data_payload(&event).and_then(|data| serde_json::from_slice(&data).ok())
            {
                if self.align(&mut value)? {
                    let payload = serde_json::to_vec(&value)
                        .map_err(|_| ProxyError::bad_gateway("invalid Copilot Responses event"))?;
                    output.extend(rewrite_sse_data_payload(&event, &payload));
                    continue;
                }
            }
            output.extend(event);
        }
        Ok(Bytes::from(output))
    }

    fn align(&mut self, event: &mut Value) -> Result<bool, ProxyError> {
        let Some(event_type) = event["type"].as_str() else {
            return Ok(false);
        };
        if matches!(
            event_type,
            "response.completed" | "response.incomplete" | "response.failed"
        ) {
            let mut changed = false;
            if let Some(output) = event
                .pointer_mut("/response/output")
                .and_then(Value::as_array_mut)
            {
                for (index, item) in output.iter_mut().enumerate() {
                    if let Some((id, kind)) = self.by_index.get(&(index as u64)) {
                        if item["type"].as_str() == Some(kind) {
                            changed |= replace_id(item.get_mut("id"), id);
                        }
                    }
                }
            }
            return Ok(changed);
        }
        let Some(index) = event["output_index"].as_u64() else {
            return Ok(false);
        };
        if event_type == "response.output_item.added" && !self.by_index.contains_key(&index) {
            if let (Some(id), Some(kind)) = (
                event.pointer("/item/id").and_then(Value::as_str),
                event.pointer("/item/type").and_then(Value::as_str),
            ) {
                if !id.is_empty() && !kind.is_empty() {
                    // Sparse wire indices never determine allocation. Include per-entry overhead.
                    let bytes = self
                        .identity_bytes
                        .saturating_add(id.len())
                        .saturating_add(kind.len())
                        .saturating_add(96);
                    if bytes > 1024 * 1024 {
                        return Err(ProxyError::bad_gateway(
                            "Copilot Responses output ID budget exceeded",
                        ));
                    }
                    self.by_index
                        .insert(index, (id.to_owned(), kind.to_owned()));
                    self.identity_bytes = bytes;
                }
            }
            return Ok(false);
        }
        let Some((id, kind)) = self.by_index.get(&index) else {
            return Ok(false);
        };
        let family = event_type
            .strip_prefix("response.")
            .and_then(|s| s.split_once('.'))
            .map(|(name, _)| name);
        let expected = match family {
            Some("content_part" | "output_text" | "refusal" | "output_text_annotation") => {
                "message"
            }
            Some("reasoning_text" | "reasoning_summary_part" | "reasoning_summary_text") => {
                "reasoning"
            }
            Some("function_call_arguments") => "function_call",
            Some("custom_tool_call_input") => "custom_tool_call",
            Some("output_item") => event
                .pointer("/item/type")
                .and_then(Value::as_str)
                .unwrap_or(""),
            Some(name) => name,
            None => return Ok(false),
        };
        if expected != kind
            || event
                .pointer("/item/type")
                .and_then(Value::as_str)
                .is_some_and(|ty| ty != kind)
        {
            return Ok(false);
        }
        let changed = replace_id(event.get_mut("item_id"), id);
        Ok(replace_id(event.pointer_mut("/item/id"), id) || changed)
    }
}

fn replace_id(field: Option<&mut Value>, id: &str) -> bool {
    if let Some(field) = field.filter(|v| v.as_str().is_some_and(|s| s != id)) {
        *field = Value::String(id.to_owned());
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_copilot_sse_preserves_framing_unchanged_events_and_terminal_identity() {
        let start = ": ping\r\nid: event-1\r\ndata: { \"type\" : \"response.output_item.added\", \"output_index\":1, \"item\":{\"type\":\"message\",\"id\":\"first\"} }\r\n\r\n";
        let mismatched = "data: {\"type\":\"response.function_call_arguments.done\",\"output_index\":1,\"item_id\":\"tool\",\"arguments\":\"{}\"}\n\n";
        for terminal in [
            "response.completed",
            "response.incomplete",
            "response.failed",
        ] {
            let end = format!("event: {terminal}\rid: end\rdata: {{\"type\":\"{terminal}\",\"response\":{{\"id\":\"response\",\"output\":[{{\"id\":\"other\"}},{{\"type\":\"message\",\"id\":\"changed\"}}]}}}}\r\r");
            let mut state = CopilotItemIds::new();
            let mut out = Vec::new();
            for b in format!("{start}{mismatched}{end}").bytes() {
                out.extend(state.push(Bytes::from(vec![b])).unwrap());
            }
            out.extend(state.finish().unwrap());
            let s = String::from_utf8(out).unwrap();
            assert!(s.starts_with(&format!("{start}{mismatched}event: {terminal}\rid: end\r")));
            assert!(s.ends_with("\r\r"));
            let value: Value = serde_json::from_slice(
                &sse_data_payload(&s.as_bytes()[start.len() + mismatched.len()..]).unwrap(),
            )
            .unwrap();
            assert_eq!(value["response"]["output"][1]["id"], "first");
            assert_eq!(value["response"]["id"], "response");
            assert_eq!(value["response"]["output"][0]["id"], "other");
        }
    }
}
