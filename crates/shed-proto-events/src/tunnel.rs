/// What became of a cloud lane's tunnel, in a `tunnel` event.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum TunnelState {
    /// It stopped working; shed opens it again.
    Broken,
    /// It works again.
    Restored,
    /// It stayed broken, so the lane ends.
    Lost,
}

/// How a cloud lane's tunnel broke, in a `tunnel` event.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum TunnelBreak {
    /// Its process on this host ended.
    Ended,
    /// Its process runs, but the machine gets no answer through it.
    Silent,
    /// The machine could not be asked.
    Unreachable,
}

shed_record::tables!("tunnel");
