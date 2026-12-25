use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// `machine.add` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct MachineParams {
    /// The machine's name.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with (`ssh -F`), in place of the user's own: an absolute path to a file only that user can change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_config: Option<PathBuf>,
}
