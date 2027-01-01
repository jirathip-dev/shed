use crate::TerminalInfo;

/// `wait` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WaitParams {
    /// The terminal's name; with `children`, the parent's.
    pub name: String,
    /// Wait on the terminal's children instead of the terminal.
    pub children: Option<Children>,
    /// Reported states that end the wait.
    #[cfg_attr(feature = "schema", serde(default))]
    pub until: Vec<String>,
    /// With `blocked` in `until`: only a block of this kind (`permission`, `question` or `auth`) ends the wait.
    pub kind: Option<String>,
    /// A pattern in the `regex` crate's syntax (ASCII `\d \w \s \b`) that ends the wait when a screen line matches.
    pub output: Option<String>,
    /// Give up after this many seconds; none waits for ever.
    pub timeout: Option<f64>,
}

/// Which children end a `wait`.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum Children {
    /// No child is working: each has exited or reports something other than `working`.
    All,
    /// The next child that reports `done`, `blocked` or `error`, or exits; the result names it.
    Any,
}

/// How a `wait` ended.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum WaitOutcome {
    /// A state in `until` or the `output` pattern matched.
    Matched,
    /// The program exited first.
    Exited,
    /// The timeout passed first.
    Timeout,
}

/// `wait` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WaitResult {
    /// How the wait ended.
    pub outcome: WaitOutcome,
    /// The terminal at that moment.
    pub terminal: TerminalInfo,
}

shed_record::tables!("wait");
