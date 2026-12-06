use std::collections::BTreeMap;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How the status command's output reads; without it, exit 0 is signed in and the output is the status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatusRead {
    /// The output's format.
    pub format: StatusFormat,
    /// The key whose `true` means signed in.
    pub signed_in: String,
    /// The keys that name who it is signed in as, the first one set wins.
    #[serde(default)]
    pub who: Vec<String>,
    /// The key that names how it signed in.
    #[serde(default)]
    pub how: Option<String>,
}

/// A status command's output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum StatusFormat {
    /// One JSON object.
    Json,
}

/// The usage probe: the command that prints an account's usage, and how its lines read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct UsageProbe {
    /// The command.
    pub command: String,
    /// Variables it runs with.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variables it runs without.
    #[serde(default)]
    pub unset: Vec<String>,
    /// Seconds a reading stands.
    pub fresh: u64,
    /// Seconds a limit mark stands when no reading gives a reset time.
    pub hold: u64,
    /// The windows it reads.
    pub windows: Vec<WindowRead>,
    /// The text the line that says paid extra usage is in use starts with; none: the probe does not say.
    #[serde(default)]
    pub extra: Option<String>,
}

/// How one usage window's line reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WindowRead {
    /// The window's name.
    pub id: String,
    /// The text its line starts with.
    pub line: String,
    /// The marker the percentage used comes before.
    pub used: String,
    /// The marker the reset time comes after.
    pub resets: String,
}

/// The balance probe: the API that answers an account's balance for its key, and where the answer holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BalanceProbe {
    /// The URL.
    pub url: String,
    /// The header that carries the key, `{token}` standing for it.
    pub auth: String,
    /// The keys and indexes down to the currency.
    pub currency: Vec<Value>,
    /// The keys and indexes down to the total, a number or a numeric string.
    pub total: Vec<Value>,
    /// Seconds a reading stands.
    pub fresh: u64,
}

/// The setup token: the command that makes one, how it starts and how long it lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TokenSetup {
    /// The command that prints a new token.
    pub command: String,
    /// The text the token on the screen starts with.
    pub prefix: String,
    /// The days it lasts.
    pub days: u64,
}

/// A login the owner finishes on another device: the sign-in link it prints, and how the answer comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RemoteLogin {
    /// The command that logs in this way; the record's `login` when unset.
    #[serde(default)]
    pub command: Option<String>,
    /// The text the sign-in link starts with.
    pub link: String,
    /// Text on the line before the one-time code the link's page asks for.
    #[serde(default)]
    pub code: Option<String>,
    /// How the answer comes back.
    pub answer: LoginAnswer,
}

/// How the answer to a remote login comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LoginAnswer {
    /// The code the link's page shows, typed into the waiting login.
    Paste,
    /// The localhost address the browser could not open, fetched on the host for the waiting login.
    Callback,
    /// None: the login finishes once the link's page is done.
    None,
}

impl RemoteLogin {
    /// The sign-in link on `screen` and the one-time code under the `code` line, once the link is there.
    #[must_use]
    pub fn read(&self, screen: &str) -> Option<(String, Option<String>)> {
        let link = screen
            .split_whitespace()
            .find(|w| w.starts_with(&self.link))?;
        let code = self.code.as_deref().and_then(|marker| {
            let mut lines = screen.lines().skip_while(|l| !l.contains(marker)).skip(1);
            lines.find_map(|l| l.split_whitespace().next())
        });
        Some((link.to_owned(), code.map(str::to_owned)))
    }
}

/// The token proxy: where a run on another machine's calls go, and how they are signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProxyRecord {
    /// The provider's API.
    pub upstream: String,
    /// The path prefixes it signs; a request outside them is refused.
    pub paths: Vec<String>,
    /// The variable that points the agent at the proxy.
    pub base_url_var: String,
    /// The variable that carries the run's key.
    pub key_var: String,
    /// The header that carries the token, `{token}` standing for it.
    pub auth: String,
    /// Values added to a header's list when the request lacks them.
    #[serde(default)]
    pub append: BTreeMap<String, String>,
}

/// Where a login lives besides its status command: a file in the config folder and a keychain item, whose
/// sha256 are compared for drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CredentialsRecord {
    /// The file under the config folder.
    pub file: String,
    /// The default config folder, under the home folder.
    pub default_dir: String,
    /// The keychain item's service for the default folder.
    pub service: String,
    /// A named folder's service: `service`, `-`, then this many hex digits of the folder path's sha256.
    pub folder_hash: usize,
    /// The command that prints an item's secret, `{service}` standing for its service.
    pub keychain: Vec<String>,
    /// The command's exit status when the item is missing.
    pub missing: i32,
}
