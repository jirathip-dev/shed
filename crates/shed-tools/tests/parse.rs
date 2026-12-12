use serde_json::json;
use shed_tools::{Cli, Ref, Server, Source, Tools, Version, parse};

const MCP: &str = r#"{"mcpServers": {
    "supabase-dev": {"type": "http", "url": "https://mcp.supabase.com/mcp?project_ref=dev"},
    "supabase-prod": {"type": "http", "url": "https://mcp.supabase.com/mcp?project_ref=prod"},
    "files": {"command": "npx", "args": ["files-mcp"], "env": {"ROOT": "/srv", "TOKEN": "${FILES_TOKEN}"}}
}}"#;

const TOOLS: &str = r#"
version = 1

[[server]]
name = "supabase-dev"
roles = ["impl", "rev", "verify"]
tools = ["list_tables", "execute_sql"]
headers = { Authorization = "secret:SUPABASE_MCP_AUTH" }

[[server]]
name = "files"

[[cli]]
name = "supabase"
min = "2.0"
roles = ["impl", "verify"]

[[cli]]
name = "deno"
min = "2.0"
roles = ["impl", "rev", "verify"]
"#;

#[test]
fn the_worked_example_reads_and_narrows_by_role() {
    let listed = parse(TOOLS, MCP).expect("parses");
    let dev = Server {
        name: "supabase-dev".to_owned(),
        source: Source::Http {
            url: "https://mcp.supabase.com/mcp?project_ref=dev".to_owned(),
            headers: [(
                "Authorization".to_owned(),
                Ref::Secret("SUPABASE_MCP_AUTH".to_owned()),
            )]
            .into(),
        },
        tools: Some(vec!["list_tables".to_owned(), "execute_sql".to_owned()]),
    };
    let files = Server {
        name: "files".to_owned(),
        source: Source::Stdio {
            command: "npx".to_owned(),
            args: vec!["files-mcp".to_owned()],
            env: [
                ("ROOT".to_owned(), Ref::Plain("/srv".to_owned())),
                ("TOKEN".to_owned(), Ref::Env("FILES_TOKEN".to_owned())),
            ]
            .into(),
        },
        tools: None,
    };
    let deno = Cli {
        name: "deno".to_owned(),
        min: Some("2.0".parse().expect("a version")),
        probe: Vec::new(),
    };
    assert_eq!(
        listed.for_role("rev"),
        Tools {
            servers: vec![dev.clone(), files.clone()],
            clis: vec![deno.clone()],
            keys: None,
        }
    );
    let other = listed.for_role("triage");
    assert_eq!(other.servers, vec![files]);
    assert!(other.clis.is_empty());
    assert_eq!(listed.for_role("impl").clis.len(), 2);
    assert_eq!(deno.probe(), ["deno", "--version"]);
}

#[test]
fn the_wire_names_keys_and_never_shows_a_plain_value_in_debug() {
    let tools = parse(TOOLS, MCP).expect("parses").for_role("impl");
    let wire = serde_json::to_value(&tools).expect("JSON");
    assert_eq!(
        wire["servers"][0],
        json!({"name": "supabase-dev", "type": "http",
               "url": "https://mcp.supabase.com/mcp?project_ref=dev",
               "headers": {"Authorization": {"secret": "SUPABASE_MCP_AUTH"}},
               "tools": ["list_tables", "execute_sql"]})
    );
    let back: Tools = serde_json::from_value(wire).expect("reads back");
    assert_eq!(back, tools);
    let shown = format!("{tools:?}");
    assert!(
        shown.contains("secret:SUPABASE_MCP_AUTH") && !shown.contains("/srv"),
        "{shown}"
    );
}

#[test]
fn bad_lists_are_refused_with_the_entry_named() {
    let refused = |tools: &str, mcp: &str| parse(tools, mcp).expect_err("refused").to_string();
    let one = |entry: &str| format!("version = 1\n[[server]]\nname = \"files\"\n{entry}\n");
    assert_eq!(
        refused("version = 1\n[[server]]\nname = \"nope\"\n", MCP),
        "tools.toml: server nope is not in .mcp.json's mcpServers"
    );
    assert_eq!(
        refused(&one("env = { TOKEN = \"abc\" }"), MCP),
        "tools.toml: server files TOKEN: \"abc\" is not secret:NAME or env:NAME"
    );
    assert!(refused(&one("rolez = []"), MCP).contains("unknown field `rolez`"));
    assert_eq!(
        refused("version = 2\n", MCP),
        "tools.toml: version 2 is not 1"
    );
    let token = r#"{"mcpServers": {"files": {"command": "x", "env": {"K": "sbp_0123456789abcdef0123456789"}}}}"#;
    assert_eq!(
        refused(&one(""), token),
        ".mcp.json: server files K holds what looks like a key: name it as ${VAR} and list it in tools.toml"
    );
    let partial = r#"{"mcpServers": {"files": {"type": "http", "url": "u", "headers": {"A": "Bearer ${T}"}}}}"#;
    assert_eq!(
        refused(&one(""), partial),
        ".mcp.json: server files A: only a whole ${VAR} is a reference"
    );
    let ws = r#"{"mcpServers": {"files": {"type": "ws", "url": "u"}}}"#;
    assert_eq!(
        refused(&one(""), ws),
        ".mcp.json: server files is not a stdio, http or sse server"
    );
    let cli = "version = 1\n[[cli]]\nname = \"deno\"\nmin = \"two\"\n";
    assert!(refused(cli, MCP).starts_with("tools.toml: cli deno: \"two\""));
}

#[test]
fn versions_compare_number_by_number() {
    let v = |s: &str| s.parse::<Version>().expect("a version");
    assert!(v("10") > v("9.12.1"));
    assert_eq!(v("2"), v("2.0.0"));
    assert!(v("2.31.4") >= v("2.0"));
    assert_eq!(Version::find("supabase 2.31.4\n"), Some(v("2.31.4")));
    assert_eq!(
        Version::find("deno 2.1.4 (stable, release)"),
        Some(v("2.1.4"))
    );
    assert_eq!(Version::find("no number"), None);
}
