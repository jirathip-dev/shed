use std::path::Path;

use serde_json::{Value, json};
use shed_proto::tools::{Kind, Source};
use shed_proto::{Capabilities, Cli, Missing, Provider, Ref, Server, Tools, Via, Why};

use super::{Look, Proxied, acp, can, config, plan};

pub(crate) struct Fake;

impl Look for Fake {
    fn secret(&self, name: &str) -> bool {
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
