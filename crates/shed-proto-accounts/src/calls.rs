use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

use shed_proto_acp::Tokens;

use crate::{Cost, LoginAnswer};

/// One account's tokens and cost on one day from one agent's lanes on this machine (`account.usage`).
#[derive(Debug, Clone, PartialEq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct UsageDay {
    /// `YYYY-MM-DD`, in the machine's local time.
    pub day: String,
    /// The account's provider: the record's `agent` name.
    pub provider: String,
    /// The account's name.
    pub account: String,
    /// The ACP agent id whose lanes used it.
    pub agent: String,
    /// The tokens they used.
    pub tokens: Tokens,
    /// What they cost.
    pub cost: Cost,
}

/// `account.usage` params: the days `from` to `to` (both `YYYY-MM-DD`, both included); every filter given must match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct UsageParams {
    /// The first day.
    pub from: String,
    /// The last day.
    pub to: String,
    /// Only this account's (by name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Only this ACP agent id's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl UsageParams {
    /// Whether `row` passes every filter and falls in the range.
    #[must_use]
    pub fn keeps(&self, row: &UsageDay) -> bool {
        (self.from.as_str()..=self.to.as_str()).contains(&row.day.as_str())
            && self.account.as_ref().is_none_or(|a| *a == row.account)
            && self.agent.as_ref().is_none_or(|a| *a == row.agent)
    }
}

/// `account.add` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountAdd {
    /// The record's `agent` name.
    pub provider: String,
    /// `[a-z0-9-]+`.
    pub name: String,
    /// Adopt this existing folder in place, by link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// A setup token file on this host (0600), copied in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_file: Option<PathBuf>,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.status`, `account.login` and `account.rm` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountName {
    /// The record's `agent` name.
    pub provider: String,
    /// The account.
    pub name: String,
    /// `account.status` after a login: its `file_at`. It fails when that login wrote only the credentials file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_at: Option<u64>,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.set` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountSet {
    /// The record's `agent` name.
    pub provider: String,
    /// The account.
    pub name: String,
    /// Its end date, `YYYY-MM-DD` in UTC; none clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<String>,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.use` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountUse {
    /// The record's `agent` name.
    pub provider: String,
    /// The named account to prefer and move the lanes to; none drops the preference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.use`'s result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountMoves {
    /// The lanes told to move.
    pub moved: Vec<String>,
    /// The provider's terminals that stay, and why.
    pub stayed: Vec<Stayed>,
}

/// A terminal `account.use` leaves where it is.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Stayed {
    /// The terminal.
    pub terminal: String,
    /// Why it stays.
    pub why: String,
}

/// `account.ls` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountsParams {
    /// Only this provider's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.login`'s result.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Login {
    /// The redacted terminal the login runs in.
    pub terminal: String,
    /// `remote`: the sign-in link, unredacted, once the login printed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// `remote`: the one-time code the link's page asks for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// `remote`: how the answer comes back (`account.answer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<LoginAnswer>,
    /// When the credentials file was last written before the login, in unix milliseconds, 0 without a file; none
    /// without `[credentials]`. For `account.status` once the login ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_at: Option<u64>,
}

/// `account.login` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountLogin {
    /// The record's `agent` name.
    pub provider: String,
    /// The account.
    pub name: String,
    /// Run the record's `token.command` and save the setup token it prints (0600).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub token: bool,
    /// Run the record's `remote_login`: no browser on the host, the link handed back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remote: bool,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `account.answer` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountAnswer {
    /// The record's `agent` name.
    pub provider: String,
    /// The account.
    pub name: String,
    /// The code, or the callback address, one line.
    pub answer: String,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}
