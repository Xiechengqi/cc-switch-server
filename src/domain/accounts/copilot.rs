//! Copilot's catalog advertises protocol capability, not arbitrary target URLs.
//! Selection never guesses from model names or retries another endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopilotEndpoint {
    Messages,
    Responses,
    Chat,
}

impl CopilotEndpoint {
    pub fn path(self) -> &'static str {
        match self {
            Self::Messages => "/v1/messages",
            Self::Responses => "/responses",
            Self::Chat => "/chat/completions",
        }
    }

    pub fn api_format(self) -> &'static str {
        match self {
            Self::Messages => "anthropic",
            Self::Responses => "openai_responses",
            Self::Chat => "openai_chat",
        }
    }

    /// Return the protocol location of the first image in the final request.
    pub(crate) fn image_input_field(self, body: &serde_json::Value) -> Option<String> {
        use serde_json::Value;
        let (collection, image_type) = match self {
            Self::Responses => ("input", "input_image"),
            Self::Chat => ("messages", "image_url"),
            Self::Messages => ("messages", "image"),
        };
        for (index, item) in body[collection].as_array()?.iter().enumerate() {
            let field = if self == Self::Responses {
                match item.get("type").and_then(Value::as_str) {
                    Some("function_call_output" | "custom_tool_call_output") => "output",
                    Some("message") => "content",
                    None if item["role"].is_string() => "content",
                    _ => continue,
                }
            } else {
                "content"
            };
            let Some(parts) = item[field].as_array() else {
                continue;
            };
            for (part_index, part) in parts.iter().enumerate() {
                if part["type"] == image_type {
                    return Some(format!("/{collection}/{index}/{field}/{part_index}"));
                }
                if self == Self::Messages && part["type"] == "tool_result" {
                    if let Some(image_index) = part["content"]
                        .as_array()
                        .and_then(|blocks| blocks.iter().position(|block| block["type"] == "image"))
                    {
                        return Some(format!(
                            "/{collection}/{index}/{field}/{part_index}/content/{image_index}"
                        ));
                    }
                }
            }
        }
        None
    }

    pub fn select(advertised: &[String], preferred: Self) -> Result<Self, &'static str> {
        // Older authenticated catalogs omitted endpoint metadata and used Chat.
        // This compatibility applies only to a model present in a fresh catalog.
        if advertised.is_empty() {
            return Ok(Self::Chat);
        }
        let supports = |endpoint: Self| advertised.iter().any(|path| path == endpoint.path());
        let order = match preferred {
            Self::Messages => [Self::Messages, Self::Responses, Self::Chat],
            Self::Responses => [Self::Responses, Self::Messages, Self::Chat],
            Self::Chat => [Self::Chat, Self::Responses, Self::Messages],
        };
        order.into_iter().find(|endpoint| supports(*endpoint)).ok_or(
            "Copilot model has no reviewed supported endpoint; endpoint URLs and model-name heuristics are not accepted",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copilot_endpoint_uses_advertised_capability_not_model_family() {
        for endpoint in [
            CopilotEndpoint::Messages,
            CopilotEndpoint::Responses,
            CopilotEndpoint::Chat,
        ] {
            for preferred in [
                CopilotEndpoint::Messages,
                CopilotEndpoint::Responses,
                CopilotEndpoint::Chat,
            ] {
                assert_eq!(
                    CopilotEndpoint::select(&[endpoint.path().into()], preferred),
                    Ok(endpoint)
                );
            }
        }
    }

    #[test]
    fn copilot_endpoint_prefers_native_and_rejects_unreviewed_paths() {
        let endpoints = vec![
            "/responses".into(),
            "/chat/completions".into(),
            "/v1/messages".into(),
        ];
        assert_eq!(
            CopilotEndpoint::select(&endpoints, CopilotEndpoint::Messages),
            Ok(CopilotEndpoint::Messages)
        );
        assert_eq!(
            CopilotEndpoint::select(&endpoints, CopilotEndpoint::Responses),
            Ok(CopilotEndpoint::Responses)
        );
        for path in [
            "https://evil.example/responses",
            "/responses?paid=true",
            "/unknown/chat/completions",
            "/completions",
        ] {
            assert!(CopilotEndpoint::select(&[path.into()], CopilotEndpoint::Chat).is_err());
        }
        assert_eq!(
            CopilotEndpoint::select(&[], CopilotEndpoint::Messages),
            Ok(CopilotEndpoint::Chat)
        );
    }
}
