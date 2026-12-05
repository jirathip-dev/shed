#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::TerminalInfo;

/// `wait` params.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct WaitParams {
    /// The terminal's name; with `children`, the parent's.
    pub name: String,
    /// Wait on the terminal's children instead of the terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Children>,
    /// Reported states that end the wait.
    #[serde(default)]
    pub until: Vec<String>,
    /// With `blocked` in `until`: only a block of this kind (`permission`, `question` or `auth`) ends the wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// A pattern (`.`, `[…]`, `\d \w \s`, `( | )`, `* + ? {n,m}`, `\b`, `^ $`) that ends the wait when a screen line matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Give up after this many seconds; none waits for ever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<f64>,
}

/// Which children end a `wait`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Children {
    /// No child is working: each has exited or reports something other than `working`.
    All,
    /// The next child that reports `done`, `blocked` or `error`, or exits; the result names it.
    Any,
}

/// How a `wait` ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum WaitOutcome {
    /// A state in `until` or the `output` pattern matched.
    Matched,
    /// The program exited first.
    Exited,
    /// The timeout passed first.
    Timeout,
}

/// `wait` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct WaitResult {
    /// How the wait ended.
    pub outcome: WaitOutcome,
    /// The terminal at that moment.
    pub terminal: TerminalInfo,
}
