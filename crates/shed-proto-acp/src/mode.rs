/// `acp.mode` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ModeParams {
    /// The terminal's name.
    pub name: String,
    /// The mode id, one of the session's `modes`.
    pub mode: String,
}

shed_record::tables!("mode");
