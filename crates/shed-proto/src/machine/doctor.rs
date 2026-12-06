#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `doctor` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DoctorParams {
    /// Ask this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// How one `doctor` check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    /// It passed.
    Ok,
    /// Worth a look; `shed doctor` still exits 0.
    Warn,
    /// It failed; `shed doctor` exits 1.
    Fail,
}

/// One `doctor` check, as `shed doctor` prints it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DoctorCheck {
    /// What it checks: `job`, `socket`, `version`, `provider`, ….
    pub check: String,
    /// How it came out.
    pub status: CheckStatus,
    /// What it found, with the fix when it is not `ok`.
    pub detail: String,
}
