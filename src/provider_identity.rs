pub const COPILOT_USER_AGENT: &str = "GitHubCopilotChat/0.54.0";
pub const COPILOT_EDITOR_VERSION: &str = "vscode/1.126.0";
pub const COPILOT_PLUGIN_VERSION: &str = "copilot-chat/0.54.0";
pub const COPILOT_API_VERSION: &str = "2026-06-01";

pub fn server_user_agent() -> String {
    format!("tokenswitch-client/{}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_identity_contains_the_package_version() {
        assert_eq!(
            server_user_agent(),
            format!("tokenswitch-client/{}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn copilot_identity_is_one_consistent_editor_plugin_release() {
        assert_eq!(COPILOT_USER_AGENT, "GitHubCopilotChat/0.54.0");
        assert_eq!(COPILOT_EDITOR_VERSION, "vscode/1.126.0");
        assert_eq!(COPILOT_PLUGIN_VERSION, "copilot-chat/0.54.0");
        assert_eq!(COPILOT_API_VERSION, "2026-06-01");
        assert_eq!(
            COPILOT_USER_AGENT.strip_prefix("GitHubCopilotChat/"),
            COPILOT_PLUGIN_VERSION.strip_prefix("copilot-chat/")
        );
    }
}
