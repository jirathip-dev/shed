use std::path::PathBuf;

use shed_record::record;

/// `machine.add` params.
#[record(Default, Eq)]
pub struct MachineParams {
    /// The machine's name.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with (`ssh -F`), in place of the user's own: an absolute path to a file only that user can change.
    pub ssh_config: Option<PathBuf>,
}
