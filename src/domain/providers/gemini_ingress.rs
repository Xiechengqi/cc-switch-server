//! The signed Gemini execution identity. Both peers validate the Profile/Driver
//! pair; a compatibility ProviderType or a presentation identity is ambiguous.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeminiIngress {
    pub profile_id: String,
    pub driver_id: String,
}

/// A Gemini model resource contains exactly one model ID after the optional prefix.
pub(crate) fn native_model_id(name: &str) -> Option<&str> {
    let id = name.strip_prefix("models/").unwrap_or(name);
    (!id.is_empty()
        && !matches!(id, "." | "..")
        && !id
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "/:?#\\".contains(c)))
    .then_some(id)
}

impl GeminiIngress {
    pub fn allows_profile(profile: &str) -> bool {
        matches!(
            profile,
            "gemini.antigravity_oauth" | "gemini.google_api_key" | "gemini.custom_http"
        )
    }

    pub fn matches_provider(&self, provider_type: &str) -> bool {
        match (self.profile_id.as_str(), self.driver_id.as_str()) {
            ("gemini.antigravity_oauth", ProviderType::ANTIGRAVITY_OAUTH_DRIVER) => {
                provider_type == "antigravity_oauth"
            }
            ("gemini.google_api_key" | "gemini.custom_http", "http.gemini_native") => {
                provider_type == "gemini"
            }
            ("gemini.custom_http", "http.openai_chat" | "http.openai_responses") => {
                provider_type == "codex"
            }
            ("gemini.custom_http", "http.anthropic_messages") => {
                matches!(provider_type, "claude" | "claude_auth")
            }
            _ => false,
        }
    }

    pub fn generation_methods(&self) -> &'static [&'static str] {
        match (self.profile_id.as_str(), self.driver_id.as_str()) {
            ("gemini.antigravity_oauth", ProviderType::ANTIGRAVITY_OAUTH_DRIVER) => {
                &["generateContent", "streamGenerateContent", "countTokens"]
            }
            ("gemini.google_api_key" | "gemini.custom_http", "http.gemini_native") => {
                &["generateContent", "streamGenerateContent", "countTokens"]
            }
            (
                "gemini.custom_http",
                "http.openai_chat" | "http.openai_responses" | "http.anthropic_messages",
            ) => &["generateContent", "streamGenerateContent"],
            _ => &[],
        }
    }

    pub fn accepts_action(&self, action: &str) -> bool {
        let methods = self.generation_methods();
        methods.contains(&action)
            || (!methods.is_empty()
                && self.driver_id == "http.gemini_native"
                && matches!(action, "embedContent" | "batchEmbedContents"))
    }
}

use super::{
    model::{AppKind, ProviderType},
    registry::{profile_by_id, resolve_custom_binding, DriverBinding},
    store::StoredProvider,
};

impl StoredProvider {
    pub fn has_current_client_profile(&self) -> bool {
        if self.provider_type == ProviderType::AntigravityOAuth {
            return self
                .resource
                .profile_id
                .as_ref()
                .and_then(|id| profile_by_id(id.as_str()))
                .is_some_and(|profile| {
                    profile.app == self.app
                        && self.resource.profile_schema_revision
                            == Some(profile.profile_schema_revision)
                        && matches!(
                            &profile.driver_binding,
                            DriverBinding::Fixed { driver_id }
                                if driver_id.as_str() == ProviderType::ANTIGRAVITY_OAUTH_DRIVER
                        )
                });
        }
        self.app != AppKind::Gemini
            || self
                .resource
                .profile_id
                .as_ref()
                .is_some_and(|id| GeminiIngress::allows_profile(id.as_str()))
    }

    pub fn supports_client_app(&self) -> bool {
        !self.provider_type.is_retired()
            && self.has_current_client_profile()
            && (self.app != AppKind::Gemini || self.gemini_ingress().is_some())
    }

    pub fn gemini_ingress(&self) -> Option<GeminiIngress> {
        let id = self.resource.profile_id.as_ref()?;
        if self.app != AppKind::Gemini || !self.has_current_client_profile() {
            return None;
        }
        let profile = profile_by_id(id.as_str())?;
        let driver_id = match &profile.driver_binding {
            DriverBinding::Fixed { driver_id } if self.resource.custom_binding.is_none() => {
                driver_id.clone()
            }
            DriverBinding::Fixed { .. } => return None,
            DriverBinding::Custom { .. } => {
                let binding = self.resource.custom_binding.as_ref()?;
                if super::registry::custom_binding_compatibility_provider_type(binding).ok()?
                    != self.provider_type
                {
                    return None;
                }
                resolve_custom_binding(profile, binding).ok()?.driver_id
            }
        };
        let ingress = GeminiIngress {
            profile_id: id.as_str().to_owned(),
            driver_id: driver_id.as_str().to_owned(),
        };
        ingress
            .matches_provider(self.provider_type.as_str())
            .then_some(ingress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_ingress_v1_wire_matrix() {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            profile_id: String,
            driver_id: String,
            provider_type: String,
            count_tokens: bool,
            embed_content: bool,
        }
        let rows: Vec<Row> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/gemini-ingress-v1.json"
        )))
        .unwrap();
        for row in rows {
            let binding = GeminiIngress {
                profile_id: row.profile_id,
                driver_id: row.driver_id,
            };
            assert!(binding.matches_provider(&row.provider_type), "{binding:?}");
            assert!(binding.accepts_action("generateContent"));
            assert!(binding.accepts_action("streamGenerateContent"));
            assert_eq!(binding.accepts_action("countTokens"), row.count_tokens);
            assert_eq!(binding.accepts_action("embedContent"), row.embed_content);
            assert_eq!(
                binding.accepts_action("batchEmbedContents"),
                row.embed_content
            );
            assert!(!binding.accepts_action("unknownAction"));
            assert!(!binding.matches_provider("grok_oauth"));
        }
        for (profile, driver, provider_type) in [
            (
                "gemini.google_oauth",
                "oauth.gemini_code_assist",
                "gemini_cli",
            ),
            ("gemini.google_api_key", "http.openai_chat", "codex"),
            ("gemini.custom_http", "special.agy", "agy_oauth"),
            (
                "gemini.antigravity_oauth",
                "special.antigravity",
                "antigravity_oauth",
            ),
            ("gemini.antigravity_cli", "special.agy", "agy_oauth"),
            ("gemini.grok_oauth", "http.gemini_native", "gemini"),
            ("gemini.legacy_compat", "http.openai_chat", "codex"),
        ] {
            let binding = GeminiIngress {
                profile_id: profile.into(),
                driver_id: driver.into(),
            };
            assert!(!binding.matches_provider(provider_type));
            assert!(binding.generation_methods().is_empty());
            assert!(!binding.accepts_action("embedContent"));
        }
    }
}
