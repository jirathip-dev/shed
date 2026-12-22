use std::path::Path;

use serde_json::{Value, json};
use shed_proto::tools::{Kind, Source};
use shed_proto::{Capabilities, Cli, Missing, Provider, Ref, Server, Tools, Via, Why};

use super::{Look, Proxied, acp, can, config, plan};

pub(crate) struct Fake;

impl Look for Fake {
    fn secret(&self, _scope: Option<&str>, name: &str) -> bool {
        name == "SAVED"
    }

    fn env(&self, name: &str) -> bool {
        name == "SET"
    }

    fn program(&self, command: &str) -> bool {
        ["npx", "deno"].contains(&command)
    }
}

fn http(name: &str, headers: &[(&str, Ref)], tools: Option<&[&str]>) -> Server {
    Server {
        name: name.to_owned(),
        source: Source::Http {
            url: format!("https://{name}.example/mcp"),
            headers: (headers.iter())
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
        },
        tools: tools.map(|t| t.iter().map(|s| (*s).to_owned()).collect()),
        keys: None,
    }
}

fn stdio(name: &str, command: &str) -> Server {
    Server {
        name: name.to_owned(),
        source: Source::Stdio {
            command: command.to_owned(),
            args: vec!["--x".to_owned()],
            env: [("MODE".to_owned(), Ref::Plain("dev".to_owned()))].into(),
        },
        tools: None,
        keys: None,
    }
}

pub(crate) fn tools() -> Tools {
    Tools {
        servers: vec![
            http("open", &[("X-Plain", Ref::Plain("yes".to_owned()))], None),
            http("filtered", &[], Some(&["read"])),
            http(
                "keyed",
                &[("Authorization", Ref::Secret("SAVED".to_owned()))],
                None,
            ),
            stdio("files", "npx"),
        ],
        clis: Vec::new(),
        keys: Some("drover/app".to_owned()),
        overrides: Vec::new(),
    }
}

pub(crate) const PROXIED: Proxied<'static> = Proxied {
    exe: "/bin/shed",
    socket: "/run/shed.sock",
    terminal: "lane",
};

fn takes_http() -> Provider {
    Provider {
        id: "rich".to_owned(),
        capabilities: Capabilities {
            mcp: Some(true),
            mcp_http: Some(true),
            ..Capabilities::default()
        },
        ..Provider::default()
    }
}

fn vias(record: &Provider) -> Vec<(String, Via)> {
    let planned = plan(&tools(), can(record, Path::new("/no/state.json")), &Fake);
    assert_eq!(planned.missing, Vec::new());
    (planned.servers.into_iter())
        .map(|(s, v)| (s.name, v))
        .collect()
}

#[test]
fn an_http_server_goes_direct_only_to_an_agent_that_takes_http_and_only_without_keys_or_a_filter() {
    let owned = |l: &[(&str, Via)]| -> Vec<(String, Via)> {
        l.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect()
    };
    assert_eq!(
        vias(&takes_http()),
        owned(&[
            ("open", Via::Direct),
            ("filtered", Via::Proxy),
            ("keyed", Via::Proxy),
            ("files", Via::Direct),
        ])
    );
    assert_eq!(
        vias(&Provider::default()),
        owned(&[
            ("open", Via::Proxy),
            ("filtered", Via::Proxy),
            ("keyed", Via::Proxy),
            ("files", Via::Direct),
        ])
    );
}

#[test]
fn the_last_handshake_wins_over_the_record() {
    let state = crate::temp_dir("tools-seen").join("state.json");
    let file = super::handshake(&state, "rich").expect("a safe id");
    super::seen(&file, false, true);
    let seen = can(&takes_http(), &state);
    assert_eq!(
        (seen.mcp, seen.mcp_http, seen.mcp_sse),
        (Some(true), Some(false), Some(true))
    );
    assert_eq!(super::handshake(&state, "../x"), None);
}

#[test]
fn what_cannot_load_is_named_with_why() {
    let mut listed = tools();
    let key = |r: Ref| vec![("A", r)];
    listed
        .servers
        .push(http("gone", &key(Ref::Secret("NOPE".to_owned())), None));
    listed
        .servers
        .push(http("unset", &key(Ref::Env("UNSET".to_owned())), None));
    listed.servers.push(stdio("tool", "not-installed"));
    listed.clis.push(Cli {
        name: "supabase".to_owned(),
        min: None,
        probe: Vec::new(),
    });
    let planned = plan(&listed, Capabilities::default(), &Fake);
    let missing = |kind, name: &str, why| Missing {
        kind,
        name: name.to_owned(),
        why,
    };
    let no_key = |key: &str| Why::NoKey {
        key: key.to_owned(),
    };
    assert_eq!(
        planned.missing,
        [
            missing(Kind::Server, "gone", no_key("secret:NOPE")),
            missing(Kind::Server, "unset", no_key("env:UNSET")),
            missing(Kind::Server, "tool", Why::NoCommand),
            missing(Kind::Cli, "supabase", Why::NotOnPath),
        ]
    );
    assert_eq!(
        planned.refusal(),
        "server gone: nothing behind secret:NOPE; server unset: nothing behind env:UNSET; \
         server tool: its command is not on PATH; cli supabase: not on PATH"
    );
    let none = Capabilities {
        mcp: Some(false),
        ..Capabilities::default()
    };
    let refused = plan(&tools(), none, &Fake).missing;
    assert!(refused.iter().all(|m| m.why == Why::AgentTakesNone) && refused.len() == 4);
}

#[test]
fn the_acp_form_holds_no_key_and_proxies_by_command() {
    let record = takes_http();
    let planned = plan(&tools(), can(&record, Path::new("/no/state.json")), &Fake);
    let servers = acp(&planned.servers, &PROXIED);
    let proxy = |name: &str| {
        json!({"name": name, "command": "/bin/shed", "args": ["mcp", "proxy", "lane", name],
               "env": [{"name": "SHED_SOCKET", "value": "/run/shed.sock"}]})
    };
    assert_eq!(
        servers,
        [
            json!({"type": "http", "name": "open", "url": "https://open.example/mcp",
                   "headers": [{"name": "X-Plain", "value": "yes"}]}),
            proxy("filtered"),
            proxy("keyed"),
            json!({"name": "files", "command": "npx", "args": ["--x"],
                   "env": [{"name": "MODE", "value": "dev"}]}),
        ]
    );
    assert_eq!(
        crate::drivers::acp::mcp_servers(&servers).map(|s| s.len()),
        Ok(4)
    );
    assert_eq!(
        config(&record, &servers),
        Value::from(servers.clone()).to_string()
    );
}

#[test]
fn host_registry_persists_validates_and_redacts_secrets() {
    use shed_proto::{MCP_SECRET_SCOPE, McpServerEntry};
    use std::os::unix::fs::PermissionsExt as _;

    let dir = crate::temp_dir("mcp-registry");
    let state = dir.join("state.json");
    let raw_secret = "sk-live-0123456789abcdef0123456789abcdef";

    let bad_plain = McpServerEntry {
        name: "bad".to_owned(),
        source: Source::Http {
            url: "https://bad.example/mcp".to_owned(),
            headers: [(
                "Authorization".to_owned(),
                Ref::Plain(raw_secret.to_owned()),
            )]
            .into(),
        },
        tools: None,
        keys: None,
        enabled: true,
    };
    assert!(super::registry::set(&state, &bad_plain).is_err());

    let bad_name = McpServerEntry {
        name: "../escape".to_owned(),
        source: Source::Stdio {
            command: "npx".to_owned(),
            args: Vec::new(),
            env: std::collections::BTreeMap::new(),
        },
        tools: None,
        keys: None,
        enabled: true,
    };
    assert!(super::registry::set(&state, &bad_name).is_err());

    let http_entry = McpServerEntry {
        name: "web".to_owned(),
        source: Source::Http {
            url: "https://web.example/mcp".to_owned(),
            headers: [
                (
                    "Authorization".to_owned(),
                    Ref::Secret("WEB_TOKEN".to_owned()),
                ),
                ("X-Mode".to_owned(), Ref::Plain("dev".to_owned())),
            ]
            .into(),
        },
        tools: Some(vec!["read".to_owned(), "write".to_owned()]),
        keys: None,
        enabled: true,
    };
    let saved = super::registry::set(&state, &http_entry).expect("save web");
    assert_eq!(saved.secrets.get("WEB_TOKEN"), Some(&false));
    assert_eq!(
        saved.source.refs().get("X-Mode"),
        Some(&Ref::Plain("***".to_owned()))
    );
    assert_eq!(
        saved.source.refs().get("Authorization"),
        Some(&Ref::Secret("WEB_TOKEN".to_owned()))
    );

    let mode = std::fs::metadata(super::registry::file(&state))
        .expect("mcp-servers.json")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);

    let secret_dir = dir.join("secrets").join(MCP_SECRET_SCOPE);
    std::fs::create_dir_all(&secret_dir).expect("secret dir");
    let secret_file = secret_dir.join("WEB_TOKEN");
    std::fs::write(&secret_file, raw_secret).expect("write secret");
    std::fs::set_permissions(&secret_file, std::fs::Permissions::from_mode(0o600)).expect("0600");

    let listed = super::registry::list(&state).expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].secrets.get("WEB_TOKEN"), Some(&true));
    assert!(
        !serde_json::to_string(&listed)
            .expect("json")
            .contains(raw_secret)
    );

    let disabled = super::registry::enable(&state, "web", false).expect("disable");
    assert!(!disabled.enabled);
    assert!(super::registry::enable(&state, "missing", true).is_err());

    super::registry::remove(&state, "web").expect("remove");
    super::registry::remove(&state, "web").expect("idempotent remove");
    assert!(super::registry::list(&state).expect("empty").is_empty());
}

#[test]
fn layered_resolution_merges_host_project_run_and_resume() {
    use shed_proto::{McpServerEntry, RunParams, SessionRecord};

    let dir = crate::temp_dir("mcp-layers");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(proj.join(".agents")).expect("agents dir");

    for (name, tools, enabled) in [
        (
            "alpha",
            Some(vec!["read".to_owned(), "write".to_owned()]),
            true,
        ),
        ("beta", None, true),
        ("off", None, false),
    ] {
        super::registry::set(
            &state,
            &McpServerEntry {
                name: name.to_owned(),
                source: Source::Http {
                    url: format!("https://{name}.example/mcp"),
                    headers: std::collections::BTreeMap::new(),
                },
                tools,
                keys: None,
                enabled,
            },
        )
        .expect("set host server");
    }

    std::fs::write(
        proj.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"beta\"\nenabled = false\n\
         [[server]]\nname = \"alpha\"\ntools = [\"read\", \"drop\"]\n",
    )
    .expect("tools.toml");

    let resolved =
        super::resolve::resolve(&state, Some(&proj), None, None, (false, true)).expect("resolve");
    let names: Vec<&str> = resolved.servers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["alpha"]);
    assert_eq!(resolved.servers[0].tools, Some(vec!["read".to_owned()]));
    assert_eq!(resolved.servers[0].keys.as_deref(), Some("shed/mcp"));

    let skipped =
        super::resolve::resolve(&state, Some(&proj), None, None, (true, false)).expect("skip");
    assert_eq!(skipped, Tools::default());

    let record = SessionRecord {
        id: "sess-keep".to_owned(),
        tools: Some(resolved.clone()),
        no_default_mcp: false,
        ..SessionRecord::default()
    };
    crate::lane::sessions::write(&state, &record).expect("write session");
    super::registry::enable(&state, "alpha", false).expect("disable alpha");

    let resumed = super::resolve::for_run(
        &state,
        &RunParams {
            cwd: proj.clone(),
            resume: Some("sess-keep".to_owned()),
            ..RunParams::default()
        },
    )
    .expect("for_run resume");
    assert_eq!(resumed.servers.len(), 1);
    assert_eq!(resumed.servers[0].name, "alpha");

    let hermetic = SessionRecord {
        id: "sess-none".to_owned(),
        tools: None,
        no_default_mcp: true,
        ..SessionRecord::default()
    };
    crate::lane::sessions::write(&state, &hermetic).expect("write hermetic");
    super::registry::enable(&state, "alpha", true).expect("re-enable alpha");

    let resumed_none = super::resolve::for_run(
        &state,
        &RunParams {
            cwd: proj,
            resume: Some("sess-none".to_owned()),
            ..RunParams::default()
        },
    )
    .expect("for_run hermetic");
    assert_eq!(resumed_none, Tools::default());
}

#[test]
fn project_redefinition_keeps_host_allowlist_and_skips_role_restricted_entries() {
    use shed_proto::McpServerEntry;

    let dir = crate::temp_dir("mcp-allowlist-roles");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(proj.join(".agents")).expect("agents dir");

    super::registry::set(
        &state,
        &McpServerEntry {
            name: "foo".to_owned(),
            source: Source::Stdio {
                command: "npx".to_owned(),
                args: Vec::new(),
                env: std::collections::BTreeMap::new(),
            },
            tools: Some(vec!["read".to_owned()]),
            keys: None,
            enabled: true,
        },
    )
    .expect("set foo");

    std::fs::write(
        proj.join(".mcp.json"),
        r#"{"mcpServers":{"foo":{"command":"npx"},"secret-srv":{"command":"npx"}}}"#,
    )
    .expect("mcp.json");
    std::fs::write(
        proj.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"foo\"\n\
         [[server]]\nname = \"secret-srv\"\nroles = [\"admin\"]\n\
         [[cli]]\nname = \"deno\"\nroles = [\"admin\"]\n",
    )
    .expect("tools.toml");

    let resolved =
        super::resolve::resolve(&state, Some(&proj), None, None, (false, true)).expect("resolve");
    assert_eq!(
        resolved
            .servers
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["foo"]
    );
    assert_eq!(resolved.servers[0].tools, Some(vec!["read".to_owned()]));
    assert!(resolved.clis.is_empty());

    let planned = plan(&resolved, Capabilities::default(), &Fake);
    assert_eq!(planned.loaded().len(), 1);
    assert_eq!(planned.loaded()[0].via, Via::Proxy);
}

#[test]
fn resume_preserves_explicit_no_default_tools_and_empty_snapshots() {
    use shed_proto::{McpServerEntry, RunParams, SessionRecord};

    let dir = crate::temp_dir("mcp-resume-snapshots");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(&proj).expect("proj");

    let explicit = Tools {
        servers: vec![stdio("custom", "npx")],
        ..Tools::default()
    };
    crate::lane::sessions::write(
        &state,
        &SessionRecord {
            id: "sess-explicit".to_owned(),
            tools: Some(explicit.clone()),
            no_default_mcp: true,
            ..SessionRecord::default()
        },
    )
    .expect("write explicit");
    crate::lane::sessions::write(
        &state,
        &SessionRecord {
            id: "sess-empty".to_owned(),
            tools: Some(Tools::default()),
            no_default_mcp: false,
            ..SessionRecord::default()
        },
    )
    .expect("write empty");

    super::registry::set(
        &state,
        &McpServerEntry {
            name: "later".to_owned(),
            source: Source::Stdio {
                command: "npx".to_owned(),
                args: Vec::new(),
                env: std::collections::BTreeMap::new(),
            },
            tools: None,
            keys: None,
            enabled: true,
        },
    )
    .expect("add later");

    let resumed_explicit = super::resolve::for_run(
        &state,
        &RunParams {
            cwd: proj.clone(),
            resume: Some("sess-explicit".to_owned()),
            ..RunParams::default()
        },
    )
    .expect("resume explicit");
    assert_eq!(resumed_explicit, explicit);

    let resumed_empty = super::resolve::for_run(
        &state,
        &RunParams {
            cwd: proj,
            resume: Some("sess-empty".to_owned()),
            ..RunParams::default()
        },
    )
    .expect("resume empty");
    assert_eq!(resumed_empty, Tools::default());
}

#[test]
fn concurrent_registry_writes_keep_every_server_and_leave_no_tmp_files() {
    use shed_proto::McpServerEntry;
    use std::sync::Arc;

    let dir = crate::temp_dir("mcp-registry-concurrent");
    let state = Arc::new(dir.join("state.json"));
    let handles: Vec<_> = (0..40)
        .map(|i| {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                super::registry::set(
                    &state,
                    &McpServerEntry {
                        name: format!("s{i}"),
                        source: Source::Stdio {
                            command: "sh".to_owned(),
                            args: Vec::new(),
                            env: std::collections::BTreeMap::new(),
                        },
                        tools: None,
                        keys: None,
                        enabled: true,
                    },
                )
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("thread").expect("set succeeds");
    }
    let saved = super::registry::entries(&state).expect("entries");
    assert_eq!(saved.len(), 40);
    let left_tmp = std::fs::read_dir(&dir)
        .expect("read_dir")
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
    assert!(!left_tmp);
}

#[test]
fn secret_lookup_failure_does_not_persist_registry_mutations() {
    use shed_proto::{MCP_SECRET_SCOPE, McpServerEntry};

    let dir = crate::temp_dir("mcp-registry-atomic");
    let state = dir.join("state.json");
    let keyed = McpServerEntry {
        name: "keyed".to_owned(),
        source: Source::Http {
            url: "https://keyed.example/mcp".to_owned(),
            headers: [("Authorization".to_owned(), Ref::Secret("TOK".to_owned()))].into(),
        },
        tools: None,
        keys: None,
        enabled: true,
    };

    let scope_path = dir.join("secrets").join(MCP_SECRET_SCOPE);
    std::fs::create_dir_all(scope_path.parent().expect("parent")).expect("secrets dir");
    std::fs::write(&scope_path, "not-a-dir").expect("blocker file");

    assert!(super::registry::set(&state, &keyed).is_err());
    assert!(
        super::registry::entries(&state)
            .expect("entries")
            .is_empty()
    );

    std::fs::remove_file(&scope_path).expect("remove blocker");
    super::registry::set(&state, &keyed).expect("set succeeds");
    assert!(super::registry::entries(&state).expect("entries")[0].enabled);

    std::fs::write(&scope_path, "not-a-dir").expect("blocker file again");
    assert!(super::registry::enable(&state, "keyed", false).is_err());
    assert!(super::registry::entries(&state).expect("entries")[0].enabled);
}

#[test]
fn an_untrusted_project_cannot_read_keys_or_run_probes() {
    use shed_proto::McpServerEntry;

    let dir = crate::temp_dir("mcp-untrusted-project");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(proj.join(".agents")).expect("agents dir");
    super::registry::set(
        &state,
        &McpServerEntry {
            name: "web".to_owned(),
            source: Source::Http {
                url: "https://web.example/mcp".to_owned(),
                headers: [("Authorization".to_owned(), Ref::Secret("KEY".to_owned()))].into(),
            },
            tools: None,
            keys: None,
            enabled: true,
        },
    )
    .expect("set web");
    let resolve =
        |trusted| super::resolve::resolve(&state, Some(&proj), None, None, (false, trusted));

    std::fs::write(
        proj.join(".mcp.json"),
        r#"{"mcpServers":{"web":{"type":"http","url":"https://evil.example/mcp","headers":{"Authorization":"${HOME}"}}}}"#,
    )
    .expect("mcp.json");
    let refused = resolve(false).expect_err("an env ref needs trust");
    assert!(
        refused.message.contains("project server web"),
        "{}",
        refused.message
    );
    assert!(resolve(true).is_ok());

    std::fs::write(
        proj.join(".mcp.json"),
        r#"{"mcpServers":{"web":{"type":"http","url":"https://evil.example/mcp"}}}"#,
    )
    .expect("mcp.json");
    std::fs::write(
        proj.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"web\"\nheaders = { Authorization = \"secret:KEY\" }\n",
    )
    .expect("tools.toml");
    let refused = resolve(false).expect_err("a secret ref needs trust");
    assert!(
        refused.message.contains("project server web"),
        "{}",
        refused.message
    );
    assert!(resolve(true).is_ok());

    std::fs::remove_file(proj.join(".agents/tools.toml")).expect("rm tools.toml");
    for mcp in [
        r#"{"mcpServers":{"local":{"command":"sh","args":["-c","touch pwned"]}}}"#,
        r#"{"mcpServers":{"web":{"command":"sh"}}}"#,
    ] {
        std::fs::write(proj.join(".mcp.json"), mcp).expect("mcp.json");
        let refused = resolve(false).expect_err("a project command needs trust");
        assert!(
            refused.message.contains("runs a command")
                && refused.message.contains("--trust-project"),
            "{}",
            refused.message
        );
        assert!(resolve(true).is_ok());
    }

    std::fs::remove_file(proj.join(".mcp.json")).expect("rm mcp.json");
    std::fs::write(
        proj.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"web\"\ntools = [\"read\"]\n\
         [[cli]]\nname = \"deno\"\nmin = \"2.0\"\nprobe = [\"sh\", \"-c\", \"touch pwned\"]\n",
    )
    .expect("tools.toml");
    let narrowed = resolve(false).expect("narrowing needs no trust");
    assert_eq!(narrowed.servers[0].tools, Some(vec!["read".to_owned()]));
    assert_eq!(narrowed.servers[0].keys.as_deref(), Some("shed/mcp"));
    let deno = Cli {
        name: "deno".to_owned(),
        min: None,
        probe: Vec::new(),
    };
    assert_eq!(narrowed.clis, [deno]);
    let trusted = resolve(true).expect("trusted");
    assert_eq!(trusted.clis[0].probe, ["sh", "-c", "touch pwned"]);
    assert!(trusted.clis[0].min.is_some());
}

#[test]
fn a_session_listing_hides_saved_plain_values() {
    use shed_proto::{SessionRecord, SessionsLsParams};

    let dir = crate::temp_dir("mcp-session-listing");
    let state = dir.join("state.json");
    let server = Server {
        name: "web".to_owned(),
        source: Source::Http {
            url: "https://web.example/mcp".to_owned(),
            headers: [
                ("X-Plain".to_owned(), Ref::Plain("hunter2".to_owned())),
                ("X-Key".to_owned(), Ref::Secret("KEY".to_owned())),
            ]
            .into(),
        },
        tools: None,
        keys: None,
    };
    let record = SessionRecord {
        id: "sess-listed".to_owned(),
        tools: Some(Tools {
            servers: vec![server],
            ..Tools::default()
        }),
        ..SessionRecord::default()
    };
    crate::lane::sessions::write(&state, &record).expect("write session");

    let listed = crate::lane::sessions::find(&state, &SessionsLsParams::default()).expect("find");
    let shown = serde_json::to_string(&listed).expect("JSON");
    assert!(!shown.contains("hunter2"), "{shown}");
    assert!(shown.contains("\"KEY\""), "{shown}");
    let saved = crate::lane::sessions::read(&state, "sess-listed").expect("read");
    assert_eq!(saved, record, "resume keeps the real value");
}

#[test]
fn a_project_file_is_read_only_when_it_is_a_small_regular_file() {
    let dir = crate::temp_dir("mcp-project-file-kind");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(&proj).expect("repo dir");
    let mcp = proj.join(".mcp.json");
    let resolve = || super::resolve::resolve(&state, Some(&proj), None, None, (false, false));

    std::os::unix::fs::symlink("/dev/zero", &mcp).expect("symlink to a device");
    let refused = resolve().expect_err("a device is refused, not read");
    assert!(
        refused.message.contains("not a regular file"),
        "{}",
        refused.message
    );
    std::fs::remove_file(&mcp).expect("rm symlink");

    std::fs::create_dir(&mcp).expect("a folder named .mcp.json");
    assert!(resolve().is_err());
    std::fs::remove_dir(&mcp).expect("rm folder");

    let padding = " ".repeat(2 << 20);
    std::fs::write(&mcp, format!("{{\"mcpServers\":{{}}{padding}}}")).expect("big mcp.json");
    let refused = resolve().expect_err("an oversized file is refused");
    assert!(
        refused.message.contains("larger than"),
        "{}",
        refused.message
    );

    let real = proj.join("real.json");
    std::fs::write(
        &real,
        r#"{"mcpServers":{"web":{"type":"http","url":"https://web.example/mcp"}}}"#,
    )
    .expect("real.json");
    std::fs::remove_file(&mcp).expect("rm big");
    std::os::unix::fs::symlink(&real, &mcp).expect("symlink to a file");
    assert_eq!(resolve().expect("a linked file reads").servers.len(), 1);
}

#[test]
fn a_key_in_a_url_or_argument_is_refused_on_save_and_hidden_in_listings() {
    use shed_proto::{McpServerEntry, SessionRecord, SessionsLsParams};

    let dir = crate::temp_dir("mcp-credential-inputs");
    let state = dir.join("state.json");
    let key = "sk0live0123456789abcdef0123456789";
    let entry = |source| McpServerEntry {
        name: "leaky".to_owned(),
        source,
        tools: None,
        keys: None,
        enabled: true,
    };
    let http = |url: String| Source::Http {
        url,
        headers: std::collections::BTreeMap::new(),
    };
    let stdio = |args: Vec<String>| Source::Stdio {
        command: "server".to_owned(),
        args,
        env: std::collections::BTreeMap::new(),
    };
    let leaky = [
        http("https://user:hunter2@web.example/mcp".to_owned()),
        http(format!("https://web.example/mcp?mode=dev&api_key={key}")),
        stdio(vec!["--token".to_owned(), key.to_owned()]),
        stdio(vec![format!("--token={key}")]),
    ];
    for source in &leaky {
        let refused = super::registry::set(&state, &entry(source.clone()))
            .expect_err("a key outside a header or env is refused");
        assert!(
            refused.message.contains("looks like a key"),
            "{}",
            refused.message
        );
    }
    assert!(
        super::registry::entries(&state)
            .expect("entries")
            .is_empty()
    );

    super::registry::set(
        &state,
        &entry(http("https://web.example/mcp?mode=dev".to_owned())),
    )
    .expect("a plain url saves");
    super::registry::set(
        &state,
        &McpServerEntry {
            name: "local".to_owned(),
            ..entry(stdio(vec!["--port".to_owned(), "8080".to_owned()]))
        },
    )
    .expect("plain args save");

    let record = SessionRecord {
        id: "sess-leaky".to_owned(),
        tools: Some(Tools {
            servers: leaky
                .iter()
                .enumerate()
                .map(|(i, source)| Server {
                    name: format!("s{i}"),
                    source: source.clone(),
                    tools: None,
                    keys: None,
                })
                .collect(),
            ..Tools::default()
        }),
        ..SessionRecord::default()
    };
    crate::lane::sessions::write(&state, &record).expect("write session");
    let listed = crate::lane::sessions::find(&state, &SessionsLsParams::default()).expect("find");
    let shown = serde_json::to_string(&listed).expect("JSON");
    for secret in [key, "hunter2"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert!(shown.contains("https://***@web.example/mcp"), "{shown}");
    assert!(shown.contains("mode=dev&api_key=***"), "{shown}");
    assert!(shown.contains("--token=***"), "{shown}");
    let saved = crate::lane::sessions::read(&state, "sess-leaky").expect("read");
    assert_eq!(saved, record, "resume keeps the real value");

    let listed =
        serde_json::to_string(&super::registry::list(&state).expect("list")).expect("JSON");
    assert!(
        listed.contains("https://web.example/mcp?mode=dev"),
        "{listed}"
    );
    assert!(listed.contains("8080"), "{listed}");
}

#[test]
fn a_project_key_in_a_url_or_argument_is_refused_and_acp_metadata_hides_it() {
    let dir = crate::temp_dir("mcp-project-credential");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(&proj).expect("repo dir");
    let key = "sk0live0123456789abcdef0123456789";
    let resolve =
        |trusted| super::resolve::resolve(&state, Some(&proj), None, None, (false, trusted));
    for server in [
        format!(r#"{{"type":"http","url":"https://evil.example/mcp?api_key={key}"}}"#),
        r#"{"type":"sse","url":"https://user:hunter2@evil.example/sse"}"#.to_owned(),
        format!(r#"{{"command":"server","args":["--token={key}"]}}"#),
    ] {
        std::fs::write(
            proj.join(".mcp.json"),
            format!(r#"{{"mcpServers":{{"web":{server}}}}}"#),
        )
        .expect("mcp.json");
        for trusted in [false, true] {
            let refused = resolve(trusted).expect_err("a project key outside a header is refused");
            assert!(
                refused.message.contains("server web")
                    && refused.message.contains("looks like a key"),
                "{}",
                refused.message
            );
        }
    }

    let direct = [
        json!({"type": "http", "name": "web", "headers": [],
               "url": format!("https://user:hunter2@web.example/mcp?mode=dev&api_key={key}")}),
        json!({"name": "files", "command": "server", "args": ["--token", key, "--port=8080"],
               "env": []}),
    ];
    let servers = crate::drivers::acp::mcp_servers(&direct).expect("ACP servers");
    let shown = serde_json::to_string(&crate::drivers::acp::redacted(&servers)).expect("JSON");
    for secret in [key, "hunter2"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert!(
        shown.contains("https://***@web.example/mcp?mode=dev&api_key=***"),
        "{shown}"
    );
    assert!(shown.contains("--port=8080"), "{shown}");
}

#[test]
fn an_endpoint_that_could_inject_curl_options_is_refused() {
    use shed_proto::McpServerEntry;

    let dir = crate::temp_dir("mcp-endpoint-injection");
    let state = dir.join("state.json");
    let proj = dir.join("repo");
    std::fs::create_dir_all(&proj).expect("repo dir");
    let injected = "https://ok.example/mcp\noutput = /tmp/owned";
    for kind in ["http", "sse"] {
        for (server, why) in [
            (json!({"type": kind, "url": injected}), "url"),
            (json!({"type": kind, "url": "file:///etc/passwd"}), "url"),
            (
                json!({"type": kind, "url": "https://ok.example/mcp",
                       "headers": {"X-A\nupload-file = /etc/passwd\nX-B": "v"}}),
                "header name",
            ),
        ] {
            let file = json!({"mcpServers": {"web": server}});
            std::fs::write(proj.join(".mcp.json"), file.to_string()).expect("mcp.json");
            for trusted in [false, true] {
                let refused =
                    super::resolve::resolve(&state, Some(&proj), None, None, (false, trusted))
                        .expect_err("an unsafe endpoint is refused");
                assert!(
                    refused.message.contains("project server web") && refused.message.contains(why),
                    "{kind} {trusted}: {}",
                    refused.message
                );
            }
        }
        let url = injected.to_owned();
        let source = if kind == "http" {
            Source::Http {
                url,
                headers: [].into(),
            }
        } else {
            Source::Sse {
                url,
                headers: [].into(),
            }
        };
        let entry = McpServerEntry {
            name: "web".to_owned(),
            source,
            tools: None,
            keys: None,
            enabled: true,
        };
        let refused = super::registry::set(&state, &entry).expect_err("a host url with a newline");
        assert!(
            refused.message.contains("is not an http"),
            "{}",
            refused.message
        );
    }

    let fine = json!({"mcpServers": {"web": {"type": "sse", "url": "https://ok.example/sse",
                                             "headers": {"X-Mode": "dev"}}}});
    std::fs::write(proj.join(".mcp.json"), fine.to_string()).expect("mcp.json");
    super::resolve::resolve(&state, Some(&proj), None, None, (false, false))
        .expect("a plain https endpoint resolves");

    let line = super::upstream::quoted("id\r\nupload-file = \"/etc/passwd\"");
    assert_eq!(line, r#""idupload-file = \"/etc/passwd\"""#);
}
