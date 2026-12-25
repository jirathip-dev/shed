#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// Workspace synchronization mode for a cloud run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CloudWorkspace {
    /// Bundle the local git branch and upstream ref out, and pull verified fast-forward commits back.
    #[default]
    Git,
    /// Start with a clean empty workspace on the VM with no local sync.
    Scratch,
}

/// Where a cloud-requested lane is running (`host` or `cloud`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CloudPlace {
    /// Running locally on the host (for example after fallback from cloud).
    Host,
    /// Running on a throwaway cloud VM.
    Cloud,
}

/// Cloud execution options on `run`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct CloudRun {
    /// Workspace mode (`git` or `scratch`, default `git`).
    #[serde(default)]
    pub workspace: CloudWorkspace,
    /// Override whether a cloud start failure falls back to running locally in the same lane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_local: Option<bool>,
    /// Optional git ref sent alongside `HEAD` in `git` mode, under its own name (default: `HEAD` alone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
}

/// Cloud location metadata exposed on a terminal (`place` and display `name`).
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct CloudInfo {
    /// Where the lane is running (`cloud` or `host` after fallback).
    pub place: CloudPlace,
    /// Display name of the cloud machine or host.
    pub name: String,
    /// Generic compute provider name (present when `place` is `cloud`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Workspace mode (`git` or `scratch`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<CloudWorkspace>,
    /// Ephemeral proxy key id bound to this cloud run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
}
