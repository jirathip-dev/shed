use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};

use crate::common::{Server, eventually, temp_dir};
use crate::{events_until, fake_agent, is_state, ok, shed, until};

const KEY: &str = "mcp-key-716-Zq7xK2mP9vL4nR8tW3yB";

struct Upstream(Child);

impl Drop for Upstream {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn fake_mcp() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_mcp.py")
}

fn serve(dir: &Path, mode: &str) -> (Upstream, u16) {
    let port = dir.join(format!("{mode}.port"));
    let child = Command::new("python3")
        .arg(fake_mcp())
        .args([mode, &dir.join("upstream.log").to_string_lossy()])
        .arg(&port)
        .stdin(Stdio::piped())
        .spawn()
        .expect("the fake MCP server starts");
    eventually("the fake MCP server's port", || port.exists());
    let port = std::fs::read_to_string(&port).expect("the port");
    (Upstream(child), port.trim().parse().expect("a port"))
}

fn save_key(dir: &Path) {
    let folder = dir.join("secrets").join("test").join("app");
    std::fs::create_dir_all(&folder).expect("the scope's folder");
    let file = folder.join("MCP_KEY");
    std::fs::write(&file, KEY).expect("the key");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("0600");
}

fn tools(dir: &Path, http: u16, sse: u16) -> PathBuf {
    let log = dir.join("upstream.log");
    let key = json!({"secret": "MCP_KEY"});
    let list = json!({
        "keys": "test/app",
        "servers": [
            {"name": "web", "type": "http", "url": format!("http://127.0.0.1:{http}/mcp"),
             "headers": {"Authorization": key}, "tools": ["read"]},
            {"name": "events", "type": "sse", "url": format!("http://127.0.0.1:{sse}/sse"),
             "headers": {"Authorization": key}, "tools": ["read", "write"]},
            {"name": "local", "type": "stdio", "command": "python3",
             "args": [fake_mcp(), "stdio", log], "env": {"TOKEN": key}, "tools": ["read"]},
        ],
    });
    let file = dir.join("tools.json");
    std::fs::write(&file, list.to_string()).expect("the tools list");
    file
}

fn holding(dir: &Path, value: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read the dir").flatten() {
        let path = entry.path();
        if path.ends_with("secrets") {
            continue;
        }
        if path.is_dir() {
            found.extend(holding(&path, value));
        } else if std::fs::read(&path).is_ok_and(|b| String::from_utf8_lossy(&b).contains(value)) {
            found.push(path);
        }
    }
    found
}

#[test]
fn a_stdio_only_agent_gets_each_server_through_the_proxy_with_only_its_allowed_tools() {
    let dir = temp_dir("acp-tools");
    let _server = Server::start(&dir);
    let up = temp_dir("acp-tools-upstream");
    let ((_http, http), (_sse, sse)) = (serve(&up, "http"), serve(&up, "sse"));
    save_key(&dir);
    let file = tools(&up, http, sse);
    let agent = fake_agent();
    let run = [
        "run",
        "--name",
        "t",
        "--label",
        "run=tools",
        "--acp",
        "fake",
        "--tools",
    ];
    let cmd = ["--", "python3", agent.to_str().expect("utf-8"), "--mcp-any"];
    ok(
        &dir,
        &[&run[..], &[file.to_str().expect("utf-8")], &cmd].concat(),
    );
    let ready = [
        "wait",
        "t",
        "--output",
        "ACP session ready",
        "--timeout",
        "10",
    ];
    ok(&dir, &ready);
    ok(&dir, &["send", "t", "mcp"]);
    until(&dir, "t", "done");
    assert_eq!(
        ok(&dir, &["read", "t"]),
        "> mcp\n\
         web: tools read; read called read; drop tool drop of web is not allowed\n\
         events: tools read,write; read called read; drop tool drop of events is not allowed\n\
         local: tools read; read called read; drop tool drop of local is not allowed\n"
    );
    let log = std::fs::read_to_string(up.join("upstream.log")).expect("the upstream log");
    let heard: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    assert!(heard.iter().all(|h| h["key"] == KEY), "{log}");
    assert!(!heard.iter().any(|h| h["tool"] == "drop"), "{log}");
    assert_eq!(
        heard.iter().filter(|h| h["tool"] == "read").count(),
        3,
        "{log}"
    );

    let info: Value = serde_json::from_str(&ok(&dir, &["get", "t"])).expect("JSON");
    let servers = &info["session"]["mcp_servers"];
    assert_eq!(
        servers[0]["args"],
        json!(["mcp", "proxy", "t", "web"]),
        "{servers}"
    );
    let mut shown = info.to_string() + &ok(&dir, &["ls", "--json"]);
    let events = events_until(&dir, "tools", |e| e["name"] == "t" && is_state("done")(e));
    shown.push_str(&events.join("\n"));
    assert!(!shown.contains(KEY), "{shown}");
    assert_eq!(holding(&dir, KEY), Vec::<PathBuf>::new());
}

#[test]
fn check_answers_per_agent_and_run_refuses_what_cannot_load() {
    let dir = temp_dir("acp-tools-check");
    let _server = Server::start(&dir);
    let file = dir.join("tools.json");
    let list = |extra: Value| {
        let mut servers = vec![
            json!({"name": "web", "type": "http", "url": "https://web.example/mcp"}),
            json!({"name": "keyed", "type": "http", "url": "https://k.example/mcp",
                   "headers": {"Authorization": {"secret": "MCP_KEY"}}}),
        ];
        servers.push(extra);
        let list = json!({"keys": "test/app", "servers": servers, "clis": [{"name": "sh"}]});
        std::fs::write(&file, list.to_string()).expect("the tools list");
    };
    list(json!({"name": "files", "type": "stdio", "command": "sh"}));
    let file = file.to_str().expect("utf-8");
    let check = |agent: &str| {
        let out = shed(&dir, &["--json", "tools", "check", "--agent", agent, file]);
        let reply: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        (out.status.success(), reply)
    };
    let (_, missing) = check("claude-acp");
    let gone = json!([{"kind": "server", "name": "keyed",
                       "why": {"code": "no_key", "key": "secret:MCP_KEY"}}]);
    assert_eq!(missing["missing"], gone);
    assert_eq!(missing.get("config"), None);
    save_key(&dir);
    let (loaded, claude) = check("claude-acp");
    let via = |reply: &Value| -> Vec<String> {
        let all = reply["servers"].as_array().expect("servers").iter();
        all.map(|s| {
            format!(
                "{} {}",
                s["name"].as_str().unwrap_or(""),
                s["via"].as_str().unwrap_or("")
            )
        })
        .collect()
    };
    assert!(loaded, "{claude}");
    assert_eq!(via(&claude), ["web direct", "keyed proxy", "files direct"]);
    let (loaded, other) = check("antigravity-acp");
    assert!(loaded, "{other}");
    assert_eq!(via(&other), ["web proxy", "keyed proxy", "files direct"]);
    let config = other["config"]["text"].as_str().expect("the agent's form");
    let config: Value = serde_json::from_str(config).expect("ACP's list");
    assert_eq!(
        config[0]["args"],
        json!(["mcp", "proxy", "{terminal}", "web"])
    );
    assert!(!other.to_string().contains(KEY));

    list(json!({"name": "files", "type": "stdio", "command": "no-such-mcp-server"}));
    let agent = fake_agent();
    let run = ["run", "--name", "r", "--acp", "fake", "--tools", file, "--"];
    let out = shed(
        &dir,
        &[&run[..], &["python3", agent.to_str().expect("utf-8")]].concat(),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success()
            && err.contains("TOOLS_MISSING: server files: its command is not on PATH"),
        "{err}"
    );
    let ls: Value = serde_json::from_str(&ok(&dir, &["ls", "--json"])).expect("JSON");
    assert_eq!(ls, json!([]));
}
