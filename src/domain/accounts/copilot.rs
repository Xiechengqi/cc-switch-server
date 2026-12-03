//! Copilot's catalog advertises protocol capability, not arbitrary target URLs.
//! Selection never guesses from model names or retries another endpoint.
pub(crate) mod quota;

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

/// Interpret only the official usage snapshot that belongs to these credentials.
pub(crate) fn current_usage_snapshot<'a>(
    account: &'a super::store::Account,
    domain: &str,
    now_ms: i64,
) -> Option<&'a serde_json::Value> {
    let raw = account.raw.as_ref()?;
    let scope = raw.get("copilotUsageScope")?;
    if scope["authIdentityGeneration"].as_u64() != Some(account.auth_identity_generation)
        || scope["tokenRefreshGeneration"].as_u64() != Some(account.token_refresh_generation)
        || scope["githubDomain"].as_str() != Some(domain)
        || scope["validUntilMs"].as_i64()? <= now_ms
    {
        return None;
    }
    raw.get("copilotUsage")
}

pub(crate) fn account_tier(
    account: &super::store::Account,
    domain: &str,
    now_ms: i64,
) -> Option<&'static str> {
    usage_tier(current_usage_snapshot(account, domain, now_ms)?)
}

/// Seat labels and the catalog's restricted_to names use the same official plan/SKU observation.
pub(crate) fn usage_tier(usage: &serde_json::Value) -> Option<&'static str> {
    match usage
        .get("access_type_sku")
        .or_else(|| usage.get("accessTypeSku"))
        .and_then(|v| v.as_str())
    {
        Some("free_educational_quota") => return Some("edu"),
        Some("free_limited_copilot") => return Some("free"),
        _ => {}
    }
    let plan = ["copilot_plan", "copilotPlan", "plan"]
        .into_iter()
        .find_map(|key| usage.get(key)?.as_str())?;
    match plan.trim().to_ascii_lowercase().as_str() {
        "free" => Some("free"),
        "individual" | "pro" => Some("pro"),
        "individual_pro" | "pro_plus" | "pro+" => Some("pro_plus"),
        "individual_max" | "max" => Some("max"),
        "individual_edu" | "edu" | "education" => Some("edu"),
        "business" => Some("business"),
        "enterprise" => Some("enterprise"),
        _ => None,
    }
}

pub(crate) fn plan_label(tier: Option<&str>) -> &'static str {
    match tier {
        Some("free") => "Copilot Free",
        Some("edu") => "Copilot Education",
        Some("pro") => "Copilot Pro",
        Some("pro_plus") => "Copilot Pro+",
        Some("max") => "Copilot Max",
        Some("business") => "Copilot Business",
        Some("enterprise") => "Copilot Enterprise",
        _ => "GitHub Copilot",
    }
}

/// Numeric tiers on the Router protocol require a measured percentage.
pub(super) fn project_premium_hint(
    quota: &mut super::store::AccountQuota,
) -> Option<super::claude_quota::AccountQuotaTierHint> {
    let state = quota.extra_usage.as_ref()?.get("premiumState")?.as_str()?;
    let index = quota
        .tiers
        .iter()
        .position(|tier| tier.name == "premium" && tier.utilization.is_none())?;
    let tier = quota.tiers.remove(index);
    Some(super::claude_quota::AccountQuotaTierHint {
        name: tier.name,
        label: tier.label.unwrap_or_else(|| "Premium usage unknown".into()),
        scope: tier.scope.unwrap_or_else(|| "account".into()),
        capacity_pool: "copilot_premium".into(),
        model_family: None,
        relative_weekly_capacity: None,
        source: "copilot_internal_user".into(),
        reason: state.into(),
    })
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
