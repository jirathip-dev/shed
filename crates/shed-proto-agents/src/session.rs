//! How a harness is told: the record's `[session]` table and the setup it gives an app's wishes.

use std::collections::BTreeMap;
use std::fmt;

#[cfg(feature = "schema")]
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Provider;
use crate::calls::Class;

/// How an app sets up a session on this harness: where each wish goes, and by absence what it cannot be told.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct Session {
    /// Where the brief goes; none: the first prompt.
    pub brief: Option<Brief>,
    /// The constants that hide the user's global instructions, settings and MCP servers; none: a gap.
    pub hide: Option<Hide>,
    /// The tool list that `tools` switches go through.
    pub tools: Option<ToolList>,
    /// How each built-in is switched; one with no entry stays on.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "BTreeMap::is_empty"))]
    pub builtins: BTreeMap<Builtin, Switch>,
    /// How it is made to ask before it acts; none: it acts on every class unasked.
    pub ask: Option<Ask>,
    /// Where an app merges its own settings object.
    pub settings: Option<Addr>,
}

/// The brief's address, and the constants set with it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct Brief {
    /// Where the brief's text goes.
    pub at: Addr,
    /// The constants set with it.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub set: BTreeMap<Addr, Value>,
}

/// The constants that hide the personal setup.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct Hide {
    /// Each constant by its address.
    pub set: BTreeMap<Addr, Value>,
}

/// A list of tool names the harness takes, kept or dropped.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ToolList {
    /// Where the list goes.
    pub at: Addr,
    /// Whether it names the tools kept or those dropped.
    pub list: Listed,
    /// Tools a kept list always holds.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub always: Vec<String>,
}

/// What a [`ToolList`] names.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum Listed {
    /// The tools the session keeps.
    Kept,
    /// The tools the session drops.
    Dropped,
}

/// A harness built-in an app may turn off.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum Builtin {
    /// Web search and fetch.
    Web,
    /// A browser.
    Browser,
    /// Memory across sessions.
    Memory,
    /// Sub-agents and workflows.
    SubAgents,
    /// Skills.
    Skills,
}

impl Builtin {
    /// Every built-in.
    pub const ALL: [Self; 5] = [
        Self::Web,
        Self::Browser,
        Self::Memory,
        Self::SubAgents,
        Self::Skills,
    ];
}

/// How one built-in is switched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    /// By these tool names in the [`ToolList`].
    Tools(Vec<String>),
    /// By a boolean at this address, true when on.
    Flag(Addr),
    /// Off only when this other built-in is.
    With(Builtin),
    /// The harness has none.
    Absent,
}

/// What makes the harness ask before it acts, and what it acts on unasked anyway.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct Ask {
    /// The constants that make it ask.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "BTreeMap::is_empty"))]
    pub set: BTreeMap<Addr, Value>,
    /// The tools it is told one by one to ask for.
    pub list: Option<AskList>,
    /// The classes it acts on unasked whatever it is told.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "Vec::is_empty"))]
    pub silent: Vec<Class>,
    /// The classes it acts on unasked while that built-in stays on.
    #[cfg_attr(feature = "schema", serde(skip_serializing_if = "BTreeMap::is_empty"))]
    pub silent_with: BTreeMap<Builtin, Vec<Class>>,
}

/// The tools a harness is told to ask for, and where the list goes.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct AskList {
    /// Where the list goes.
    pub at: Addr,
    /// The tools, in order; those of a built-in turned off are left out.
    pub tools: Vec<String>,
}

/// Where one value goes: `meta.a.b` in the session's ACP `_meta`, `env.VAR` a variable, `env.VAR.a.b` a path in
/// the JSON object a variable carries.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Addr {
    /// A path in `_meta`.
    Meta(Vec<String>),
    /// A variable, or a path in the JSON object it carries.
    Env {
        /// The variable.
        var: String,
        /// The path in its object; empty: the variable itself.
        path: Vec<String>,
    },
}

impl TryFrom<String> for Addr {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let words: Vec<String> = text.split('.').map(str::to_owned).collect();
        let bad = || format!("`{text}` is not meta.<path>, env.<VAR> or env.<VAR>.<path>");
        if words.iter().any(String::is_empty) {
            return Err(bad());
        }
        match words.split_first() {
            Some((head, path)) if head == "meta" && !path.is_empty() => {
                Ok(Self::Meta(path.to_vec()))
            }
            Some((head, rest)) if head == "env" => match rest.split_first() {
                Some((var, path)) => Ok(Self::Env {
                    var: var.clone(),
                    path: path.to_vec(),
                }),
                None => Err(bad()),
            },
            _ => Err(bad()),
        }
    }
}

impl From<Addr> for String {
    fn from(addr: Addr) -> Self {
        addr.to_string()
    }
}

impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (head, path) = match self {
            Self::Meta(path) => ("meta".to_owned(), path),
            Self::Env { var, path } => (format!("env.{var}"), path),
        };
        f.write_str(&head)?;
        path.iter().try_for_each(|p| write!(f, ".{p}"))
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for Addr {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Addr".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

/// What an app asks of a session; each wish left unset is neither set nor reported.
#[derive(Debug, Clone, Copy, Default)]
pub struct Want<'a> {
    /// The brief.
    pub brief: Option<&'a str>,
    /// Every built-in stated: those listed off, the others on; `None` leaves them as the harness has them.
    pub off: Option<&'a [Builtin]>,
    /// Hide the user's personal setup.
    pub hide: bool,
    /// Make it ask before it acts.
    pub ask: bool,
}

/// What a session starts with for a [`Want`], and what the harness could not be told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    /// The session's ACP `_meta`.
    pub meta: Option<Value>,
    /// The adapter's variables, by name.
    pub env: Vec<(String, String)>,
    /// Where the app sends the brief.
    pub brief: Channel,
    /// What the harness could not be told.
    pub gaps: Vec<Gap>,
}

/// Where a session's brief goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Channel {
    /// In the session's options, as its system prompt.
    System,
    /// Before the first message, by the app.
    #[default]
    FirstPrompt,
}

/// Something a harness cannot be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// It reads the user's global instructions, settings and MCP servers.
    PersonalSetup,
    /// This built-in stays on.
    StillOn(Builtin),
    /// It acts on this class unasked.
    Silent(Class),
}

#[derive(Default)]
struct Out {
    meta: Map<String, Value>,
    env: BTreeMap<String, Value>,
}

impl Out {
    fn put(&mut self, addr: &Addr, value: Value) {
        match addr {
            Addr::Meta(path) => put_at(&mut self.meta, path, value),
            Addr::Env { var, path } => match path.as_slice() {
                [] => {
                    self.env.insert(var.clone(), value);
                }
                path => {
                    let slot = self
                        .env
                        .entry(var.clone())
                        .or_insert_with(|| Value::Object(Map::new()));
                    if let Value::Object(object) = slot {
                        put_at(object, path, value);
                    }
                }
            },
        }
    }

    fn put_all(&mut self, set: &BTreeMap<Addr, Value>) {
        for (addr, value) in set {
            self.put(addr, value.clone());
        }
    }
}

fn put_at(object: &mut Map<String, Value>, path: &[String], value: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut at = object;
    for key in parents {
        let slot = at
            .entry(key.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if !slot.is_object() {
            *slot = Value::Object(Map::new());
        }
        let Value::Object(next) = slot else { return };
        at = next;
    }
    at.insert(last.clone(), value);
}

impl Session {
    fn off(&self, want: &Want, builtin: Builtin) -> bool {
        let listed = |b: &Builtin| want.off.is_some_and(|off| off.contains(b));
        match self.builtins.get(&builtin) {
            Some(Switch::Tools(_) | Switch::Flag(_)) => listed(&builtin),
            Some(Switch::With(other)) => {
                matches!(
                    self.builtins.get(other),
                    Some(Switch::Tools(_) | Switch::Flag(_))
                ) && listed(other)
            }
            Some(Switch::Absent) => true,
            None => false,
        }
    }

    fn tools_of(&self, want: &Want, off: bool) -> Vec<String> {
        let switched = |b: &Builtin| match self.builtins.get(b) {
            Some(Switch::Tools(tools)) if self.off(want, *b) == off => tools.clone(),
            _ => Vec::new(),
        };
        Builtin::ALL.iter().flat_map(switched).collect()
    }

    fn switch(&self, want: &Want, out: &mut Out, gaps: &mut Vec<Gap>) {
        let Some(listed) = want.off else { return };
        for b in Builtin::ALL {
            if let Some(Switch::Flag(addr)) = self.builtins.get(&b) {
                out.put(addr, Value::Bool(!self.off(want, b)));
            }
            if listed.contains(&b) && !self.off(want, b) {
                gaps.push(Gap::StillOn(b));
            }
        }
        if let Some(list) = &self.tools {
            let tools = match list.list {
                Listed::Kept => {
                    let mut kept = list.always.clone();
                    kept.extend(self.tools_of(want, false));
                    kept
                }
                Listed::Dropped => self.tools_of(want, true),
            };
            out.put(&list.at, tools.into());
        }
    }

    fn ask(&self, want: &Want, out: &mut Out, gaps: &mut Vec<Gap>) {
        let Some(ask) = &self.ask else {
            gaps.extend(Class::ALL.map(Gap::Silent));
            return;
        };
        out.put_all(&ask.set);
        if let Some(list) = &ask.list {
            let dropped = self.tools_of(want, true);
            let tools: Vec<String> = list
                .tools
                .iter()
                .filter(|t| !dropped.contains(t))
                .cloned()
                .collect();
            out.put(&list.at, tools.into());
        }
        gaps.extend(ask.silent.iter().copied().map(Gap::Silent));
        for (b, classes) in &ask.silent_with {
            if !self.off(want, *b) {
                gaps.extend(classes.iter().copied().map(Gap::Silent));
            }
        }
    }
}

impl Provider {
    /// The options a session starts with for `want`, where the brief goes and what the harness could not be told.
    #[must_use]
    pub fn session(&self, want: &Want) -> Setup {
        let fallback = Session::default();
        let session = self.session.as_ref().unwrap_or(&fallback);
        let (mut out, mut gaps) = (Out::default(), Vec::new());
        if let (Some(brief), Some(text)) = (&session.brief, want.brief) {
            out.put(&brief.at, text.into());
            out.put_all(&brief.set);
        }
        if want.hide {
            match &session.hide {
                Some(hide) => out.put_all(&hide.set),
                None => gaps.push(Gap::PersonalSetup),
            }
        }
        session.switch(want, &mut out, &mut gaps);
        if want.ask {
            session.ask(want, &mut out, &mut gaps);
        }
        let text = |v: Value| match v {
            Value::String(s) => s,
            v => v.to_string(),
        };
        Setup {
            meta: (!out.meta.is_empty()).then_some(Value::Object(out.meta)),
            env: out.env.into_iter().map(|(k, v)| (k, text(v))).collect(),
            brief: match &session.brief {
                Some(_) => Channel::System,
                None => Channel::FirstPrompt,
            },
            gaps,
        }
    }
}

shed_record::tables!("session");
