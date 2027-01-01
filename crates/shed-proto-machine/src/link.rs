use std::path::PathBuf;

/// `machine.add` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineParams {
    /// The machine's name.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with (`ssh -F`), in place of the user's own: an absolute path to a file only that user can change.
    pub ssh_config: Option<PathBuf>,
}

shed_record::tables!("link");
