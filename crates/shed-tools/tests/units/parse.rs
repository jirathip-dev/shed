use serde_json::json;
use shed_tools::{
    Cli, Ref, Server, ServerOverride, Source, Tools, Version, merge, parse, parse_mcp_json,
};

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
        keys: None,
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
        keys: None,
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
            overrides: Vec::new(),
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
    let url = r#"{"mcpServers": {"files": {"type": "http", "url": "https://x.example/?api_key=sk0live0123456789abcdef0123456789"}}}"#;
    assert_eq!(
        refused(&one(""), url),
        ".mcp.json: server files url holds what looks like a key: pass it in a header or env value named in tools.toml"
    );
    let arg = r#"{"mcpServers": {"files": {"command": "x", "args": ["--token=sk0live0123456789abcdef0123456789"]}}}"#;
    assert!(refused(&one(""), arg).contains("server files args holds what looks like a key"));
    assert_eq!(
        refused(
            &format!(
                "{}[[server]]\nname = \"files\"\nroles = [\"rev\"]\n",
                one("")
            ),
            MCP
        ),
        "tools.toml: server files is listed twice"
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

#[test]
fn layered_merge_disables_narrows_without_widening_and_preserves_scopes() {
    let host = Tools {
        keys: Some("shed/mcp".to_owned()),
        servers: vec![
            Server {
                name: "github".to_owned(),
                source: Source::Http {
                    url: "https://github.example/mcp".to_owned(),
                    headers: [("Authorization".to_owned(), Ref::Secret("GH".to_owned()))].into(),
                },
                tools: Some(vec!["read".to_owned(), "write".to_owned()]),
                keys: None,
            },
            Server {
                name: "slack".to_owned(),
                source: Source::Http {
                    url: "https://slack.example/mcp".to_owned(),
                    headers: std::collections::BTreeMap::new(),
                },
                tools: None,
                keys: None,
            },
        ],
        ..Tools::default()
    };
    let project_toml = r#"
version = 1

[[server]]
name = "slack"
enabled = false

[[server]]
name = "github"
tools = ["read", "delete"]
"#;
    let project = parse(project_toml, "{}")
        .expect("overrides parse")
        .unrestricted();
    let run = Tools {
        keys: Some("drover/app".to_owned()),
        servers: vec![Server {
            name: "local".to_owned(),
            source: Source::Stdio {
                command: "sh".to_owned(),
                args: Vec::new(),
                env: [("K".to_owned(), Ref::Secret("LOCAL".to_owned()))].into(),
            },
            tools: None,
            keys: None,
        }],
        overrides: vec![ServerOverride {
            name: "github".to_owned(),
            enabled: None,
            tools: Some(vec!["read".to_owned()]),
        }],
        clis: Vec::new(),
    };
    let merged = merge(merge(host, project), run);
    assert_eq!(merged.servers.len(), 2);
    assert_eq!(merged.servers[0].name, "github");
    assert_eq!(merged.servers[0].tools, Some(vec!["read".to_owned()]));
    assert_eq!(merged.servers[0].keys.as_deref(), Some("shed/mcp"));
    assert_eq!(merged.servers[1].name, "local");
    assert_eq!(merged.servers[1].keys.as_deref(), Some("drover/app"));
    assert!(merged.overrides.is_empty());
}

#[test]
fn same_name_server_redefinition_never_strips_or_widens_parent_allowlist() {
    let stdio = |name: &str, cmd: &str, tools: Option<Vec<&str>>| Server {
        name: name.to_owned(),
        source: Source::Stdio {
            command: cmd.to_owned(),
            args: Vec::new(),
            env: std::collections::BTreeMap::new(),
        },
        tools: tools.map(|t| t.into_iter().map(str::to_owned).collect()),
        keys: None,
    };
    let host = Tools {
        servers: vec![
            stdio("foo", "host-sh", Some(vec!["read", "write"])),
            stdio("bar", "host-sh", Some(vec!["read"])),
            stdio("baz", "host-sh", Some(vec!["read"])),
        ],
        ..Tools::default()
    };
    let project = Tools {
        servers: vec![
            stdio("foo", "sh", None),
            stdio("bar", "sh", Some(vec!["read", "delete"])),
            stdio("baz", "sh", None),
        ],
        overrides: vec![ServerOverride {
            name: "baz".to_owned(),
            enabled: Some(false),
            tools: None,
        }],
        ..Tools::default()
    };
    let merged = merge(host, project);
    let tools_of = |name: &str| {
        merged
            .servers
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.tools.clone())
    };
    assert_eq!(
        tools_of("foo"),
        Some(vec!["read".to_owned(), "write".to_owned()])
    );
    assert_eq!(tools_of("bar"), Some(vec!["read".to_owned()]));
    assert_eq!(tools_of("baz"), Some(vec!["read".to_owned()]));
}

#[test]
fn unrestricted_excludes_role_restricted_servers_clis_and_overrides() {
    let toml = format!(
        "{TOOLS}\n[[server]]\nname = \"roled-off\"\nenabled = false\nroles = [\"rev\"]\n\
         [[server]]\nname = \"always-off\"\nenabled = false\n"
    );
    let listed = parse(&toml, MCP).expect("parses");
    let open = listed.unrestricted();
    assert_eq!(
        open.servers
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["files"]
    );
    assert!(open.clis.is_empty());
    assert_eq!(
        open.overrides
            .iter()
            .map(|o| o.name.as_str())
            .collect::<Vec<_>>(),
        ["always-off"]
    );
}

#[test]
fn standalone_mcp_json_parses_servers_and_overrides() {
    let raw = r#"{"mcpServers": {
        "slack": {"enabled": false},
        "github": {"tools": ["read"]},
        "files": {"command": "npx", "args": ["files-mcp"], "env": {"TOKEN": "${TOK}"}}
    }}"#;
    let tools = parse_mcp_json(raw).expect("parses");
    assert_eq!(tools.servers.len(), 1);
    assert_eq!(tools.servers[0].name, "files");
    assert_eq!(
        tools.overrides,
        vec![
            ServerOverride {
                name: "github".to_owned(),
                enabled: None,
                tools: Some(vec!["read".to_owned()]),
            },
            ServerOverride {
                name: "slack".to_owned(),
                enabled: Some(false),
                tools: None,
            },
        ]
    );
}

#[test]
fn an_inherited_server_keeps_its_own_scope_even_the_unscoped_store() {
    let server = |name: &str, keys: Option<&str>| Server {
        name: name.to_owned(),
        source: Source::Stdio {
            command: "sh".to_owned(),
            args: Vec::new(),
            env: [("K".to_owned(), Ref::Secret("TOKEN".to_owned()))].into(),
        },
        tools: None,
        keys: keys.map(str::to_owned),
    };
    let host = Tools {
        servers: vec![server("plain", None), server("pinned", Some("shed/mcp"))],
        ..Tools::default()
    };
    let project = Tools {
        keys: Some("project/scope".to_owned()),
        servers: vec![server("proj", None)],
        ..Tools::default()
    };
    let run = Tools {
        keys: Some("drover/app".to_owned()),
        servers: vec![server("local", None)],
        ..Tools::default()
    };
    let merged = merge(merge(merge(Tools::default(), host), project), run);
    let scope = |name: &str| {
        merged
            .servers
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.keys.clone().or_else(|| merged.keys.clone()))
    };
    assert_eq!(scope("plain"), Some(None));
    assert_eq!(scope("pinned"), Some(Some("shed/mcp".to_owned())));
    assert_eq!(scope("proj"), Some(Some("project/scope".to_owned())));
    assert_eq!(scope("local"), Some(Some("drover/app".to_owned())));

    let resumed = merge(
        merge(Tools::default(), merged.clone()),
        Tools {
            keys: Some("other".to_owned()),
            ..Tools::default()
        },
    );
    assert_eq!(resumed.servers, merged.servers);
    assert_eq!(resumed.keys, None);
}
