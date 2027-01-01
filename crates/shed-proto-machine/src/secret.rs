//! shed's own secrets on the wire: set by name, listed by name, removed; a value is never returned.

#[cfg(feature = "schema")]
use schemars::JsonSchema;

/// `secret.set` params, whose `Debug` leaves the value out.
#[cfg_attr(false, record)]
#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema), serde(deny_unknown_fields))]
pub struct SecretSet {
    /// `[A-Za-z0-9._-]`, 1 to 128, not starting with a dot.
    pub name: String,
    /// The caller's part of the store (`drover/app`, `cooee`): `/`-separated names; none: shed's own.
    #[cfg_attr(feature = "schema", serde(default))]
    pub scope: Option<String>,
    /// 1 to 8,192 bytes; never logged, saved in the state file or echoed in an error.
    pub value: String,
}

impl std::fmt::Debug for SecretSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretSet")
            .field("name", &self.name)
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
}

/// `secret.rm` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct SecretName {
    /// The secret's name.
    pub name: String,
    /// The caller's part of the store; none: shed's own.
    pub scope: Option<String>,
}

/// One of shed's own secrets in `secret.ls`: its name, never its value.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SavedSecret {
    /// The secret's name.
    pub name: String,
    /// When it was saved, when the store says.
    pub saved_at: Option<u64>,
}

shed_record::tables!("secret");
