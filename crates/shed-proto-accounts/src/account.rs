use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;

use crate::Spend;
use crate::time::{DAY, iso};

/// What a status command says of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Signed in.
    pub signed_in: bool,
    /// The status on one line, not yet redacted.
    pub line: String,
    /// The email or organisation it is signed in as.
    pub who: Option<String>,
}

/// A usage reading.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Usage {
    /// Its windows.
    pub windows: Vec<Window>,
    /// When it was read.
    pub read_at: u64,
    /// Whether the account draws paid extra usage now; none when its source does not say.
    #[cfg_attr(feature = "schema", serde(default))]
    pub extra: Option<bool>,
}

/// One usage window.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Window {
    /// Its name.
    pub id: String,
    /// The percentage used.
    pub used_pct: u32,
    /// When it resets.
    #[cfg_attr(false, null)]
    pub resets_at: Option<u64>,
}

/// A balance reading.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Balance {
    /// Its currency.
    pub currency: String,
    /// The total left.
    pub total: f64,
    /// When it was read.
    pub read_at: u64,
}

/// An account: a provider's login in a config folder shed keeps, and what shed last read of it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Account {
    /// The record's `agent` name.
    pub provider: String,
    /// `[a-z0-9-]+`, or `default`: the CLI's own default folder.
    pub name: String,
    /// Its config folder; none for `default`.
    #[cfg_attr(feature = "schema", serde(default))]
    pub folder: Option<PathBuf>,
    /// An adopted folder, linked in: `account.rm` removes the link, never the folder.
    #[cfg_attr(feature = "schema", serde(default))]
    pub adopted: bool,
    /// Its place in the account flow: signed in, signed out, at its limit or switched, since when and by which row.
    #[cfg_attr(feature = "schema", serde(default))]
    pub flow: Option<shed_proto_flow::flow::Flow<shed_proto_flow::flow::account::State>>,
    /// The email or organisation the status command reports.
    #[cfg_attr(feature = "schema", serde(default))]
    pub who: Option<String>,
    /// The status on one line, redacted.
    #[cfg_attr(feature = "schema", serde(default))]
    pub line: String,
    /// Whether its keychain item and credentials file agree; none without a check.
    #[cfg_attr(feature = "schema", serde(default))]
    pub drift: Option<Drift>,
    /// When the status command last ran.
    #[cfg_attr(feature = "schema", serde(default))]
    pub checked_at: Option<u64>,
    /// After a status check that did not complete: when it is checked again.
    #[cfg_attr(feature = "schema", serde(default))]
    pub retry_at: Option<u64>,
    /// While `flow.state` is `at_limit` or `switched`: when the limit ends.
    #[cfg_attr(feature = "schema", serde(default))]
    pub limited_until: Option<u64>,
    /// The last usage reading.
    #[cfg_attr(feature = "schema", serde(default))]
    pub usage: Option<Usage>,
    /// The last balance reading.
    #[cfg_attr(feature = "schema", serde(default))]
    pub balance: Option<Balance>,
    /// An API-key account's tokens and cost this month on this machine.
    #[cfg_attr(feature = "schema", serde(default))]
    pub spend: Option<Spend>,
    /// Its setup token's dates, never the token.
    #[cfg_attr(feature = "schema", serde(default))]
    pub token: Option<TokenInfo>,
    /// The record's `setup_files` found in its folder; not empty: no run.
    #[cfg_attr(feature = "schema", serde(default))]
    pub setup: Vec<String>,
    /// The terminals on it now.
    #[cfg_attr(feature = "schema", serde(default))]
    pub runs: u32,
    /// Its login terminal, while one runs.
    #[cfg_attr(feature = "schema", serde(default))]
    pub login: Option<String>,
    /// `auto` picks it first while it is signed in (`account.use`).
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub preferred: bool,
    /// Its end date (`account.set`); `auto` skips it from the day before.
    #[cfg_attr(feature = "schema", serde(default))]
    pub ends: Option<AccountEnd>,
}

/// An account's end date and where now stands against it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AccountEnd {
    /// `YYYY-MM-DD`, in UTC.
    pub on: String,
    /// `ends` before the day before it, `ending` on that last day, `ended` from the date on.
    pub phase: EndPhase,
}

/// Where now stands against an account's end date.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "kebab-case")
)]
pub enum EndPhase {
    /// More than a day before it.
    Ends,
    /// Within a day of it: `auto` skips the account.
    Ending,
    /// It has passed.
    Ended,
}

impl EndPhase {
    /// The phase at `now` of an end date that starts at `day` (unix seconds).
    #[must_use]
    pub fn of(day: u64, now: u64) -> Self {
        match now {
            _ if now >= day => Self::Ended,
            _ if now.saturating_add(DAY) >= day => Self::Ending,
            _ => Self::Ends,
        }
    }
}

/// 00:00 UTC on `date` (`YYYY-MM-DD`) in unix seconds; none for any other text.
#[must_use]
pub fn day_start(date: &str) -> Option<u64> {
    let shaped = date.len() == 10 && date.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    shaped.then_some(())?;
    iso(&format!("{date}t00:00:00z"))
}

/// What the drift check found.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "kebab-case")
)]
pub enum Drift {
    /// They agree, or one of them is missing.
    Clear,
    /// Both are there and differ.
    Drifted,
    /// The keychain could not be read.
    Unknown,
}

/// A setup token's dates.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct TokenInfo {
    /// When it was saved.
    pub saved_at: u64,
    /// When it lapses, by the record's `token.days`.
    #[cfg_attr(feature = "schema", serde(default))]
    pub expires_at: Option<u64>,
    /// The upstream refused it.
    #[cfg_attr(feature = "schema", serde(default))]
    pub rejected: bool,
}

shed_record::tables!("account");

#[cfg(kani)]
mod laws {
    use super::{DAY, EndPhase};

    fn rank(p: EndPhase) -> u8 {
        match p {
            EndPhase::Ends => 0,
            EndPhase::Ending => 1,
            EndPhase::Ended => 2,
        }
    }

    #[kani::proof]
    fn end_phase_partitions_and_is_monotonic() {
        let (day, now, t2, d2): (u64, u64, u64, u64) =
            (kani::any(), kani::any(), kani::any(), kani::any());
        let p = EndPhase::of(day, now);
        match p {
            EndPhase::Ended => assert!(now >= day),
            EndPhase::Ending => assert!(now < day && day - now <= DAY),
            EndPhase::Ends => assert!(now < day && day - now > DAY),
        }
        if now <= t2 {
            assert!(rank(p) <= rank(EndPhase::of(day, t2)));
        }
        if day <= d2 {
            assert!(rank(EndPhase::of(d2, now)) <= rank(p));
        }
    }
}
