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

/// Where a cloud machine's last commit is, seen from the lane's local branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CloudBranch {
    /// The branch is at exactly that commit.
    At,
    /// The branch has that commit in its history but is at another one: the agent took synced commits back, or the branch got others.
    Past,
    /// The branch does not have that commit: `kept` names the ref that does. Without one it did not come back, or the machine made no commit and the one it started from was rewritten.
    Lacks,
}

/// How a cloud lane ended, as shed last saw it; a field that is absent is unknown, never fine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct CloudEnded {
    /// The machine's name.
    pub machine: String,
    /// Whether the machine is confirmed deleted; until then the rest may still change.
    pub deleted: bool,
    /// The machine's last commit; absent when shed could not read it, and in `scratch` mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Where `commit` is, seen from the branch the lane was started from when the machine was closed: `at`, `past` or `lacks`; absent also when that branch is gone, or when the repository's shallow history cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<CloudBranch>,
    /// The local ref that keeps `commit` while the branch is not at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// Whether uncommitted changes were lost; absent when shed could not tell, and in `scratch` mode, which saves none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsaved_lost: Option<bool>,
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
    /// How it ended, once a lane on a cloud machine has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<CloudEnded>,
}
