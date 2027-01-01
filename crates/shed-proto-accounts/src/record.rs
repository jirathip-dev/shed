use std::collections::BTreeMap;

use serde_json::Value;

/// How the status command's output reads; without it, exit 0 is signed in and the output is the status.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct StatusRead {
    /// The output's format.
    pub format: StatusFormat,
    /// The key whose `true` means signed in.
    pub signed_in: String,
    /// The keys that name who it is signed in as, the first one set wins.
    #[cfg_attr(feature = "schema", serde(default))]
    pub who: Vec<String>,
    /// The key that names how it signed in.
    #[cfg_attr(feature = "schema", serde(default))]
    #[cfg_attr(false, null)]
    pub how: Option<String>,
}

/// A status command's output format.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum StatusFormat {
    /// One JSON object.
    Json,
}

/// The usage probe: the command that prints an account's usage, and how its lines read.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct UsageProbe {
    /// The command.
    pub command: String,
    /// Variables it runs with.
    #[cfg_attr(feature = "schema", serde(default))]
    pub env: BTreeMap<String, String>,
    /// Variables it runs without.
    #[cfg_attr(feature = "schema", serde(default))]
    pub unset: Vec<String>,
    /// Seconds a reading stands.
    pub fresh: u64,
    /// Seconds a limit mark stands when no reading gives a reset time.
    pub hold: u64,
    /// The windows it reads.
    pub windows: Vec<WindowRead>,
    /// The text the line that says paid extra usage is in use starts with; none: the probe does not say.
    #[cfg_attr(feature = "schema", serde(default))]
    #[cfg_attr(false, null)]
    pub extra: Option<String>,
}

/// How one usage window's line reads.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct TokenSetup {
    /// The command that prints a new token.
    pub command: String,
    /// The text the token on the screen starts with.
    pub prefix: String,
    /// The days it lasts.
    pub days: u64,
}

/// A login the owner finishes on another device: the sign-in link it prints, and how the answer comes back.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct RemoteLogin {
    /// The command that logs in this way; the record's `login` when unset.
    #[cfg_attr(feature = "schema", serde(default))]
    #[cfg_attr(false, null)]
    pub command: Option<String>,
    /// The text the sign-in link starts with.
    pub link: String,
    /// Text on the line before the one-time code the link's page asks for.
    #[cfg_attr(feature = "schema", serde(default))]
    #[cfg_attr(false, null)]
    pub code: Option<String>,
    /// How the answer comes back.
    pub answer: LoginAnswer,
}

/// How the answer to a remote login comes back.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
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

/// Refresh request body format for interactive OAuth tokens.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum OAuthRefreshFormat {
    /// `application/x-www-form-urlencoded` fields.
    #[default]
    Form,
    /// `application/json` object.
    Json,
}

/// Interactive OAuth credential source and local refresh specification on the host.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ProxyOAuth {
    /// Relative path to the login JSON file inside the account folder (or default folder).
    pub file: String,
    /// JSON pointer to the access token inside the file.
    pub access_token: String,
    /// JSON pointer to the refresh token inside the file.
    pub refresh_token: String,
    /// Optional JSON pointer to the token expiry (unix seconds, unix ms, or RFC3339).
    pub expires_at: Option<String>,
    /// Optional JSON pointer to an account or project identifier.
    pub account_id: Option<String>,
    /// Optional upstream header name populated with `account_id`.
    pub account_id_header: Option<String>,
    /// Optional JSON pointer to the token refresh URL inside the file.
    pub token_uri_pointer: Option<String>,
    /// Default token refresh URL when `token_uri_pointer` is unset or missing.
    pub refresh_url: Option<String>,
    /// Optional JSON pointer to `client_id` inside the file.
    pub client_id_pointer: Option<String>,
    /// Static OAuth `client_id` used when `client_id_pointer` is unset or missing.
    pub client_id: Option<String>,
    /// Optional JSON pointer to `client_secret` inside the file.
    pub client_secret_pointer: Option<String>,
    /// Encoding of the OAuth refresh POST body (`form` or `json`).
    #[cfg_attr(feature = "schema", serde(default))]
    pub refresh_format: OAuthRefreshFormat,
    /// Read the `[credentials]` keychain item before `file`; a login found there is never refreshed.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub keychain: bool,
}

/// Proxy translation mode.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "kebab-case")
)]
pub enum ProxyMode {
    /// Forward allowed HTTP paths directly to `upstream`.
    #[default]
    Passthrough,
    /// Translate standard REST model-list and SSE generation calls to Cloud Code envelope endpoints.
    CloudCode,
}

/// How a throwaway remote VM configures the agent to reach the forwarded loopback proxy.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ProxyVm {
    /// Remote command to run the ACP agent on the VM when no explicit command is given; its program is looked up on a login shell's `PATH`, and a pick's arguments follow its last word.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub cmd: Vec<String>,
    /// Whether that agent takes its effort from the ACP session, not from the record's `effort_args`.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub session_effort: bool,
    /// Extra environment variables on the VM (`{port}`, `{key}`, `{config_dir}` are expanded).
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub env: BTreeMap<String, String>,
    /// Placeholder files written into the VM's clean config directory (`{port}`, `{key}`, `{config_dir}`, `{jwt}`, `{now_rfc3339}`).
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub files: BTreeMap<String, String>,
    /// ACP `authenticate` method id sent right after `initialize` (e.g. `gateway`).
    pub acp_auth_method: Option<String>,
    /// JSON object template for ACP `authenticate` `_meta` (`{port}` and `{key}` expanded).
    pub acp_auth_meta: Option<String>,
}

/// The token proxy: where a run on another machine's calls go, and how they are signed.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ProxyRecord {
    /// The provider's API.
    pub upstream: String,
    /// The path prefixes it signs; a request outside them is refused.
    pub paths: Vec<String>,
    /// The variable that points the agent at the proxy; without it a run on another machine is refused.
    #[cfg_attr(feature = "schema", serde(default))]
    pub base_url_var: String,
    /// The variable that carries the run's key; without it a run on another machine is refused.
    #[cfg_attr(feature = "schema", serde(default))]
    pub key_var: String,
    /// The header that carries the token, `{token}` standing for it.
    pub auth: String,
    /// Values added to a header's list when the request lacks them.
    #[cfg_attr(feature = "schema", serde(default))]
    pub append: BTreeMap<String, String>,
    /// Extra caller headers stripped before forwarding upstream.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub strip: Vec<String>,
    /// Local path answered synthetically with a fresh dummy JWT so remote clients never sign out.
    pub synthetic_refresh_path: Option<String>,
    /// Optional request/response translation mode.
    #[cfg_attr(feature = "schema", serde(default))]
    pub mode: ProxyMode,
    /// Interactive OAuth token source and local refresh config on the host.
    pub oauth: Option<ProxyOAuth>,
    /// How the agent on a throwaway VM is set up to reach the proxy.
    pub vm: Option<ProxyVm>,
}

/// Where a login lives besides its status command: a file in the config folder and a keychain item, whose
/// sha256 are compared for drift.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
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

shed_record::tables!("record");
