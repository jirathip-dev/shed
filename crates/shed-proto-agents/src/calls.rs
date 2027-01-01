//! How a harness's tool calls read: the record's `[calls]` table and the class it gives a call.

use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Provider;

/// How this harness's tool calls read beyond ACP's own fields.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct Calls {
    /// The title of an MCP tool call, as `<before>{server}<between>{tool}`.
    pub mcp: Option<McpTitle>,
    /// Whether an execute call's command is its title.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "std::ops::Not::not"))]
    pub run_title: bool,
    /// Whether its calls name their path, command or URL reliably enough to judge one.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "std::ops::Not::not"))]
    pub subjects: bool,
}

/// An MCP tool call's title: the text before the server, and between the server and the tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct McpTitle {
    /// The text before the server.
    pub before: String,
    /// The text between the server and the tool.
    pub between: String,
}

impl TryFrom<String> for McpTitle {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let parts = text
            .split_once("{server}")
            .and_then(|(before, rest)| Some((before, rest.strip_suffix("{tool}")?)));
        match parts {
            Some((before, between)) if !between.is_empty() => Ok(Self {
                before: before.to_owned(),
                between: between.to_owned(),
            }),
            _ => Err(format!(
                "`{text}` is not <before>{{server}}<between>{{tool}}"
            )),
        }
    }
}

impl From<McpTitle> for String {
    fn from(title: McpTitle) -> Self {
        format!("{}{{server}}{}{{tool}}", title.before, title.between)
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for McpTitle {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "McpTitle".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

impl McpTitle {
    fn read<'t>(&self, title: &'t str) -> Option<(&'t str, &'t str)> {
        let rest = title.strip_prefix(&self.before)?;
        let (server, tool) = rest.split_once(&self.between)?;
        (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
    }
}

/// The class of a tool call.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Default, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum Class {
    /// Reads a file.
    Read,
    /// Edits, deletes or moves a file.
    Edit,
    /// Runs a command.
    Run,
    /// Searches files.
    Search,
    /// Fetches a page.
    Fetch,
    /// Calls an MCP tool.
    Tool,
    /// Anything else.
    #[default]
    Other,
}

impl Class {
    /// Every class.
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Edit,
        Self::Run,
        Self::Search,
        Self::Fetch,
        Self::Tool,
        Self::Other,
    ];
}

/// ACP's facts about one tool call.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The agent's title.
    pub title: &'a str,
    /// ACP's kind: read, edit, delete, move, search, execute, think, fetch, other.
    pub kind: Option<&'a str>,
    /// The paths ACP's `locations` name.
    pub locations: &'a [PathBuf],
    /// ACP's `rawInput`.
    pub raw_input: Option<&'a Value>,
}

/// What a tool call does and to what: a path, a command, a URL, `server/tool`, or the call's title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    /// Its class.
    pub class: Class,
    /// What it acts on.
    pub subject: String,
    /// The folder a command runs in, when the call names one.
    pub folder: Option<String>,
}

fn words(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

impl Provider {
    /// A tool call's class and subject, by ACP's kind, the record's `[calls]` and its `[execute]` keys.
    #[must_use]
    pub fn class(&self, call: &Call) -> Action {
        let calls = self.calls.as_ref();
        let mcp = calls.and_then(|c| c.mcp.as_ref());
        if let Some((server, tool)) = mcp.and_then(|m| m.read(call.title)) {
            return Action {
                class: Class::Tool,
                subject: format!("{server}/{tool}"),
                folder: None,
            };
        }
        let class = match call.kind {
            Some("read") => Class::Read,
            Some("edit" | "delete" | "move") => Class::Edit,
            Some("execute") => Class::Run,
            Some("search") => Class::Search,
            Some("fetch") => Class::Fetch,
            _ => Class::Other,
        };
        let input = |k: &str| call.raw_input.and_then(|v| v.get(k));
        let first = |keys: &[String]| keys.iter().find_map(|k| input(k).and_then(words));
        let execute = self.execute.as_ref();
        let folder = execute
            .filter(|_| class == Class::Run)
            .and_then(|e| first(&e.cwd_keys));
        let subject = match class {
            Class::Run if calls.is_some_and(|c| c.run_title) => None,
            Class::Read | Class::Edit | Class::Search => {
                call.locations.first().map(|p| p.display().to_string())
            }
            Class::Run => match execute {
                Some(e) => first(&e.command_keys),
                None => input("command").and_then(words),
            },
            Class::Fetch => input("url").and_then(Value::as_str).map(str::to_owned),
            Class::Tool | Class::Other => None,
        };
        Action {
            class,
            subject: subject.unwrap_or_else(|| call.title.to_owned()),
            folder,
        }
    }
}

shed_record::tables!("calls");
