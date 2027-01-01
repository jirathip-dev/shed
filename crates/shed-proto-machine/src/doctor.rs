/// `doctor` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DoctorParams {
    /// Ask this machine, over its held link.
    pub machine: Option<String>,
}

/// How one `doctor` check came out.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum CheckStatus {
    /// It passed.
    Ok,
    /// Worth a look; `shed doctor` still exits 0.
    Warn,
    /// It failed; `shed doctor` exits 1.
    Fail,
}

/// One `doctor` check, as `shed doctor` prints it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DoctorCheck {
    /// What it checks: `job`, `socket`, `version`, `provider`, ….
    pub check: String,
    /// How it came out.
    pub status: CheckStatus,
    /// What it found, with the fix when it is not `ok`.
    pub detail: String,
}

shed_record::tables!("doctor");
