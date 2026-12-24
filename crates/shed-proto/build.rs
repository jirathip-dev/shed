#[path = "build/collect.rs"]
mod collect;

use std::collections::BTreeSet;
use std::env;
use std::process::Command;

use collect::{Record, arms, list, variants};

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

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.trim().to_owned())
}

fn stamp() {
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for path in watched {
        let file = git(&["rev-parse", "--path-format=absolute", "--git-path", &path]);
        if let Some(file) = file.filter(|f| std::path::Path::new(f).exists()) {
            println!("cargo:rerun-if-changed={file}");
        }
    }
    let sha = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=SHED_BUILD={sha}");
    let version =
        shed_version().unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=SHED_VERSION={version}");
}

fn shed_version() -> Option<String> {
    let crates = std::path::Path::new("..").canonicalize().ok()?;
    if crates.file_name()? != "crates" {
        return None;
    }
    let workspace = crates.parent()?.join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", workspace.display());
    let manifest = std::fs::read_to_string(workspace).ok()?;
    let (_, package) = manifest.split_once("\n[workspace.package]\n")?;
    let line = package.lines().find(|l| l.starts_with("version = "))?;
    Some(
        line.strip_prefix("version = ")?
            .trim_matches('"')
            .to_owned(),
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

fn methods() -> Result<Vec<Record>, String> {
    let mut records = collect::records("methods", &METHOD_KEYS, &["wire"])?;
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
    let dir = env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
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
            format!(
                "#[path = {:?}]\nmod {s};\n",
                format!("{dir}/tests/protocol_doc/examples/{s}.rs")
            )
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

fn main() -> Result<(), String> {
    stamp();
    let methods = methods()?;
    collect::write("methods.rs", &method_enum(&methods)).map_err(|e| e.to_string())?;
    collect::write("examples.rs", &examples(&methods)).map_err(|e| e.to_string())
}
