use shed_record::record;

/// `acp.model` params.
#[record(Default, Eq)]
pub struct ModelParams {
    /// The terminal's name.
    pub name: String,
    /// The model id, one of the session's `models`.
    pub model: String,
}
