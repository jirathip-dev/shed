use shed_record::record;

/// `acp.mode` params.
#[record(Default, Eq)]
pub struct ModeParams {
    /// The terminal's name.
    pub name: String,
    /// The mode id, one of the session's `modes`.
    pub mode: String,
}
