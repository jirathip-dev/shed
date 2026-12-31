use shed_record::record;

/// `doctor` params.
#[record(Default, Eq)]
pub struct DoctorParams {
    /// Ask this machine, over its held link.
    pub machine: Option<String>,
}

/// How one `doctor` check came out.
#[record(Copy, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    /// It passed.
    Ok,
    /// Worth a look; `shed doctor` still exits 0.
    Warn,
    /// It failed; `shed doctor` exits 1.
    Fail,
}

/// One `doctor` check, as `shed doctor` prints it.
#[record(Eq)]
pub struct DoctorCheck {
    /// What it checks: `job`, `socket`, `version`, `provider`, ….
    pub check: String,
    /// How it came out.
    pub status: CheckStatus,
    /// What it found, with the fix when it is not `ok`.
    pub detail: String,
}
