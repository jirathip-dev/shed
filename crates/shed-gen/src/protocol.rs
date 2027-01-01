use std::collections::BTreeSet;
use std::path::Path;

use crate::collect::{self, Record, arms, list, variants};
use crate::tables;

const METHOD_KEYS: [&str; 9] = [
    "wire", "params", "result", "stream", "schema", "on", "input", "hello", "script",
];

const IN_SCOPE: [&str; 5] = ["BTreeMap", "Empty", "String", "Value", "Vec"];

fn imports(records: &[Record], keys: &[&str]) -> String {
    let mut names = BTreeSet::new();
    for value in records
        .iter()
        .flat_map(|r| keys.iter().filter_map(|k| r.get(k)))
    {
        let words = value.split(|c: char| !c.is_alphanumeric() && c != '_');
        names.extend(words.filter(|w| w.starts_with(char::is_uppercase) && !IN_SCOPE.contains(w)));
    }
    format!(
        "use crate::{{{}}};",
        names.into_iter().collect::<Vec<_>>().join(", ")
    )
}

fn one_of(r: &Record, key: &str, values: &[&str]) -> Result<(), String> {
    match r.get(key) {
        Some(v) if !values.contains(&v) => {
            Err(format!("{}: `{key}: {v}` is not one of {values:?}", r.file))
        }
        _ => Ok(()),
    }
}

fn methods(home: &Path) -> Result<Vec<Record>, String> {
    let mut records = collect::records(home, "methods", &METHOD_KEYS, &["wire"])?;
    for r in &records {
        if r.get("script").is_none() {
            return Err(format!("{}: no `script:`", r.file));
        }
        one_of(r, "script", &["read", "guarded", "refused"])?;
        one_of(r, "on", &["machine", "name"])?;
        one_of(r, "input", &["yes"])?;
        one_of(r, "hello", &["no"])?;
        if r.prose.is_empty() {
            return Err(format!("{}: no prose after the keys", r.file));
        }
    }
    records.sort_by(|a, b| a.get("wire").cmp(&b.get("wire")));
    Ok(records)
}

/// `Method` from `methods/*.md`, and the table of each method's example.
pub fn method_files(home: &Path) -> Result<[(&'static str, String); 2], String> {
    let records = methods(home)?;
    Ok([
        ("methods.rs", method_enum(&records)),
        ("examples.rs", examples(&records)),
    ])
}

fn method_enum(records: &[Record]) -> String {
    let wire = |r: &Record| r.get("wire").unwrap_or_default().to_owned();
    let ty = |r: &Record, key| r.get(key).unwrap_or("Empty").to_owned();
    let route = |r: &Record| match r.get("on") {
        Some("machine") => "Some(Route::Machine)",
        Some(_) => "Some(Route::Name)",
        None => "None",
    };
    let schemas = |r: &Record| {
        let pair = format!("pair::<{}, {}>(g)", ty(r, "params"), ty(r, "result"));
        Some(
            r.get("schema")
                .map_or(pair.clone(), |f| format!("{f}({pair})")),
        )
    };
    let stream = |r: &Record| {
        r.get("stream")
            .map(|t| format!("Some(g.subschema_for::<{t}>())"))
    };
    let script = |r: &Record| {
        let class = collect::camel(r.get("script").unwrap_or_default());
        Some(format!("crate::Access::{class}"))
    };
    format!(
        "/// The methods, with their parameter and result types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {{
{variants}}}

impl Method {{
    /// Every method, in wire-name order.
    pub const ALL: [Self; {n}] = [{all}];

    /// The wire name.
    #[must_use]
    pub fn name(self) -> &'static str {{
        match self {{
{names}        }}
    }}

    /// The method with this wire name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {{
        match name {{
{parses}            _ => None,
        }}
    }}

    /// What the method does.
    #[must_use]
    pub fn summary(self) -> &'static str {{
        match self {{
{summaries}        }}
    }}

    /// The field that names the machine a held link carries the request to, if any.
    #[must_use]
    pub fn route(self) -> Option<Route> {{
        match self {{
{routes}        }}
    }}

    /// Whether a connection that marked the terminal read-only is refused it.
    #[must_use]
    pub fn input(self) -> bool {{
        matches!(self, {inputs})
    }}

    /// Whether it is refused before the handshake.
    #[must_use]
    pub fn needs_hello(self) -> bool {{
        !matches!(self, {no_hello})
    }}

    /// How the method may be called inside a script.
    #[must_use]
    pub const fn in_script(self) -> crate::Access {{
        match self {{
{scripts}        }}
    }}
}}

#[cfg(feature = \"schema\")]
impl Method {{
    fn schemas(self, g: &mut SchemaGenerator) -> [Schema; 2] {{
        {schema_types}
        match self {{
{schemas}        }}
    }}

    fn stream(self, g: &mut SchemaGenerator) -> Option<Schema> {{
        {stream_types}
        match self {{
{streams}            _ => None,
        }}
    }}
}}
",
        variants = variants(records, |r| format!(
            "`{}`: `{}` → `{}`.",
            wire(r),
            ty(r, "params"),
            ty(r, "result")
        )),
        n = records.len(),
        all = list(records, |_| true).replace(" |", ","),
        names = arms(records, |r| Some(format!("{:?}", wire(r)))),
        parses = records
            .iter()
            .map(|r| format!("{:?} => Some(Self::{}),\n", wire(r), r.variant))
            .collect::<Vec<_>>()
            .concat(),
        summaries = arms(records, |r| Some(format!("{:?}", r.prose.join(" ")))),
        routes = arms(records, |r| Some(route(r).to_owned())),
        inputs = list(records, |r| r.get("input").is_some()),
        no_hello = list(records, |r| r.get("hello").is_some()),
        scripts = arms(records, script),
        schemas = arms(records, schemas),
        streams = arms(records, stream),
        schema_types = imports(records, &["params", "result"]),
        stream_types = imports(records, &["stream"]),
    )
}

fn examples(records: &[Record]) -> String {
    let stem = |r: &Record| {
        r.file
            .trim_start_matches("methods/")
            .trim_end_matches(".md")
            .to_owned()
    };
    let modules: Vec<String> = records
        .iter()
        .map(|r| {
            let s = stem(r);
            collect::module(&s, &format!("tests/protocol_doc/examples/{s}.rs"))
        })
        .collect();
    let arms: Vec<String> = records
        .iter()
        .map(|r| format!("Method::{} => {}::example(),\n", r.variant, stem(r)))
        .collect();
    format!(
        "{}\nuse serde_json::Value;\nuse shed_proto::Method;\n\npub(crate) fn example(method: Method) -> (Value, Value) {{\n    match method {{\n{}    }}\n}}\n",
        modules.concat(),
        arms.concat()
    )
}

/// `ErrorCode` from `errors/*.md`.
pub fn errors(home: &Path) -> Result<String, String> {
    let records = collect::records(home, "errors", &["name", "code"], &["name", "code"])?;
    let mut coded = Vec::new();
    for r in records {
        let code = r.get("code").unwrap_or_default();
        let code: i64 = code
            .parse()
            .map_err(|e| format!("{}: `code: {code}`: {e}", r.file))?;
        coded.push((code, r));
    }
    coded.sort_by_key(|(code, _)| std::cmp::Reverse(*code));
    let records: Vec<Record> = coded.into_iter().map(|(_, r)| r).collect();
    Ok(format!(
        "/// The error codes: shed's own from -32000 down, then JSON-RPC's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {{
{variants}}}

impl ErrorCode {{
    /// Every code, in code order from -32000 down.
    pub const ALL: [Self; {n}] = [{all}];

    /// The numeric JSON-RPC code.
    #[must_use]
    pub fn code(self) -> i64 {{
        match self {{
{codes}        }}
    }}

    /// The name that starts the error message.
    #[must_use]
    pub fn name(self) -> &'static str {{
        match self {{
{names}        }}
    }}
}}
",
        variants = variants(&records, |r| r.prose.join(" ")),
        n = records.len(),
        all = list(&records, |_| true).replace(" |", ","),
        codes = arms(&records, |r| r.get("code").map(str::to_owned)),
        names = arms(&records, |r| r.get("name").map(|n| format!("{n:?}"))),
    ))
}

/// `Provider` from `record/*.md`, with its table.
pub fn provider(home: &Path) -> Result<String, String> {
    let mut fields = Vec::new();
    for r in collect::records(home, "record", &["type", "serde"], &[])? {
        let ty = r
            .get("type")
            .ok_or_else(|| format!("{}: no `type`", r.file))?;
        if r.prose.is_empty() {
            return Err(format!("{}: no prose after the keys", r.file));
        }
        let key = r.file.trim_start_matches("record/").trim_end_matches(".md");
        let serde = r.get("serde").unwrap_or_default();
        let read = if serde.is_empty() {
            String::new()
        } else {
            format!("#[cfg_attr(feature = \"schema\", serde({serde}))]\n")
        };
        let null = if tables::is_option(ty) && !serde.contains("Option::is_none") {
            "#[cfg_attr(false, null)]\n"
        } else {
            ""
        };
        let doc = r.prose.join(" ");
        fields.push(format!("#[doc = {doc:?}]\n{read}{null}pub {key}: {ty},\n"));
    }
    let item = format!(
        "/// What shed knows about one agent, as data: a built-in file, overridden key by key, or added, by a file of
/// the same name in `<config>/providers/` (`docs/acp/provider-records.md`).
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = \"schema\", derive(schemars::JsonSchema))]
#[cfg_attr(feature = \"schema\", serde(default, deny_unknown_fields))]
pub struct Provider {{
{}}}
",
        fields.concat()
    );
    Ok(format!("{item}{}", tables::tables(&item)?))
}

fn kinds(home: &Path, dir: &str) -> Result<(String, Vec<String>), String> {
    let rows = collect::rows(home, dir, "rs")?;
    let (mut body, mut names) = (String::new(), Vec::new());
    for row in rows {
        let file = &row.file;
        let inner = (row.text)
            .strip_prefix("enum Kind {\n")
            .and_then(|t| t.trim_end().strip_suffix('}'))
            .ok_or_else(|| format!("{file}: not `enum Kind {{ … }}`"))?;
        let name = row.variant();
        let found = inner.lines().any(|l| {
            l.strip_prefix("    ")
                .and_then(|l| l.strip_prefix(name.as_str()))
                .is_some_and(|rest| [",", " {", "("].iter().any(|p| rest.starts_with(p)))
        });
        if !found {
            return Err(format!("{file}: no variant `{name}`"));
        }
        body.push_str(inner);
        names.push(format!("Self::{name} {{ .. }}"));
    }
    Ok((body, names))
}

/// `EventKind` from `src/events/`; a field that is `None` is left out unless its row marks it `null`.
pub fn events(home: &Path) -> Result<String, String> {
    let (server, _) = kinds(home, "src/events/server")?;
    let (acp, names) = kinds(home, "src/events/acp")?;
    tables::left_out(&format!(
        "/// What an [`Event`] reports; the `event` field names it.
#[derive(Debug, Clone, PartialEq, Default, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = \"schema\", derive(schemars::JsonSchema))]
#[serde(tag = \"event\", rename_all = \"snake_case\")]
pub enum EventKind {{
{server}{acp}}}

impl EventKind {{
    /// One of the ACP events `emit` takes.
    #[must_use]
    pub fn is_acp(&self) -> bool {{
        matches!(self, {names})
    }}
}}
",
        names = names.join(" | "),
    ))
}
