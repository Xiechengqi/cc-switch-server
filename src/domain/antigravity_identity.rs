use serde::{Deserialize, Serialize};

/// Serialized identity retained in historical account observations.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityClientIdentity {
    pub version: String,
    pub user_agent: String,
    pub generation: String,
    /// Absent on legacy Hub observations. CLI evidence is never interchangeable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
}
