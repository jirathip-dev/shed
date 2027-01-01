use std::collections::BTreeMap;

/// `ls` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LsParams {
    /// Only terminals carrying every one of these labels.
    #[cfg_attr(feature = "schema", serde(default))]
    pub labels: BTreeMap<String, String>,
    /// Only the children of this terminal.
    pub parent: Option<String>,
}

/// `get`, `kill` and `rm` params: the terminal's name.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Target {
    /// The terminal's name.
    pub name: String,
}

/// `read` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadParams {
    /// The terminal's name.
    pub name: String,
    /// Only the last N lines.
    pub lines: Option<usize>,
    /// Scrollback and screen instead of the screen alone.
    #[cfg_attr(feature = "schema", serde(default))]
    pub history: bool,
    /// ACP: the transcript's events instead of text.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub events: bool,
    /// With `events`: only those before this `seq`.
    pub before: Option<u64>,
    /// With `events`: only the last N.
    pub n: Option<usize>,
    /// Only what came after this `cursor` of an earlier `read` (ACP: the events after its `seq`).
    pub since: Option<Cursor>,
}

/// A place in a terminal's output, as `read` returns it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Copy, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Cursor {
    /// The lines that have scrolled off the screen so far (ACP: the transcript's last `seq`).
    pub seq: u64,
    /// A hash of the visible screen's text (ACP: 0).
    pub screen: u32,
}

/// `send` and `terminal.input` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SendParams {
    /// The terminal's name (`terminal` in `terminal.input`).
    #[cfg_attr(feature = "schema", serde(alias = "terminal"))]
    pub name: String,
    /// The text, sent as UTF-8.
    pub text: String,
    /// `send`: no enter after the text.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub no_enter: bool,
    /// `send`: the text as typed keys even when the program has turned bracketed paste on.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub no_paste: bool,
    /// `send`: seconds after a person's last key that their unsent line holds the send (default 60, 0 off).
    pub draft_wait: Option<u64>,
    /// `send`, ACP: the message joins the running turn, else it starts one; a `steer` event says which.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub steer: bool,
    /// `send` with `steer`: the caller's own name for this message, which its `steer` event carries.
    pub id: Option<String>,
    /// Files `upload` saved for this terminal, by `handle`, sent with the text.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub attachments: Vec<String>,
}

/// `upload` params: one chunk of a file for a terminal's prompts.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UploadParams {
    /// The terminal's name.
    pub name: String,
    /// A new upload: the file's name, which its `handle` ends with.
    pub file: Option<String>,
    /// The upload this chunk continues: an earlier chunk's `handle`.
    pub handle: Option<String>,
    /// Where the chunk starts: the bytes saved so far (0 for a new upload).
    #[cfg_attr(feature = "schema", serde(default))]
    pub offset: u64,
    /// The chunk's bytes.
    pub data: Vec<u8>,
}

/// `upload` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Upload {
    /// The upload's handle: the next chunk's `handle` and an entry of `send`'s `attachments`.
    pub handle: String,
    /// The bytes saved so far.
    pub size: u64,
}

/// `keys` and `terminal.keys` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KeysParams {
    /// The terminal's name (`terminal` in `terminal.keys`).
    #[cfg_attr(feature = "schema", serde(alias = "terminal"))]
    pub name: String,
    /// Key names, pressed in order.
    pub keys: Vec<String>,
}

/// `resize` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResizeParams {
    /// The terminal's name.
    pub name: String,
    /// Rows, at least 1.
    pub rows: u16,
    /// Columns, at least 1.
    pub cols: u16,
}

shed_record::tables!("io");
