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

fn save_mcp_key(dir: &Path, name: &str, value: &str) {
    let folder = dir.join("secrets").join("shed").join("mcp");
    std::fs::create_dir_all(&folder).expect("shed/mcp folder");
    let file = folder.join(name);
    std::fs::write(&file, value).expect("mcp secret");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("0600");
}

fn register_host_servers(dir: &Path, http: u16, sse: u16, log: &Path) {
    let http_url = format!("http://127.0.0.1:{http}/mcp");
    let sse_url = format!("http://127.0.0.1:{sse}/sse");
    let fake_mcp_path = fake_mcp();
    let raw_key_out = shed(
        dir,
        &[
            "mcp",
            "add",
            "leaky",
            "--type",
            "http",
            "--url",
            &http_url,
            "--header",
            "Authorization=Bearer sk-live-0123456789abcdef0123456789abcdef",
        ],
    );
    assert!(!raw_key_out.status.success(), "{raw_key_out:?}");

    ok(
        dir,
        &[
            "mcp",
            "add",
            "web",
            "--type",
            "http",
            "--url",
            &http_url,
            "--header",
            "Authorization=secret:MCP_KEY",
            "--header",
            "X-Env=plain:dev",
            "--tool",
            "read",
            "--tool",
            "write",
        ],
    );
    ok(
        dir,
        &[
            "mcp",
            "add",
            "events",
            "--type",
            "sse",
            "--url",
            &sse_url,
            "--header",
            "Authorization=secret:MCP_KEY",
            "--tool",
            "read",
        ],
    );
    ok(
        dir,
        &[
            "mcp",
            "add",
            "local",
            "--env",
            "TOKEN=secret:MCP_KEY",
            "--tool",
            "read",
            "--disabled",
            "--",
            "python3",
            fake_mcp_path.to_str().expect("utf-8"),
            "stdio",
            log.to_str().expect("utf-8"),
        ],
    );
}

fn run_registry_lane(dir: &Path, name: &str, project: &Path, extra: &[&str], history: &Path) {
    let agent = fake_agent();
    let proj = project.to_str().expect("utf-8");
    let base = [
        "run",
        "--name",
        name,
        "--label",
        "run=registry",
        "--cwd",
        proj,
        "--acp",
        "fake",
    ];
    let cmd = [
        "--",
        "python3",
        agent.to_str().expect("utf-8"),
        "--unique",
        "--mcp-any",
        "--history",
        history.to_str().expect("utf-8"),
    ];
    ok(dir, &[&base[..], extra, &cmd].concat());
    ok(
        dir,
        &[
            "wait",
            name,
            "--output",
            "ACP session ready",
            "--timeout",
            "10",
        ],
    );
}

fn verify_layered_checks(dir: &Path, project: &Path) {
    let proj = project.to_str().expect("utf-8");
    let check = shed(
        dir,
        &[
            "--json",
            "tools",
            "check",
            "--agent",
            "antigravity-acp",
            "--cwd",
            proj,
        ],
    );
    assert!(check.status.success(), "{check:?}");
    let checked: Value = serde_json::from_slice(&check.stdout).expect("check JSON");
    assert_eq!(checked["servers"], json!([{"name": "web", "via": "proxy"}]));

    let check_none = shed(
        dir,
        &[
            "--json",
            "tools",
            "check",
            "--agent",
            "antigravity-acp",
            "--cwd",
            proj,
            "--no-default-mcp",
        ],
    );
    assert!(check_none.status.success(), "{check_none:?}");
    let checked_none: Value = serde_json::from_slice(&check_none.stdout).expect("check none JSON");
    assert_eq!(checked_none["servers"], json!([]));
}

#[test]
fn host_mcp_registry_layers_checks_resumes_and_hides_secrets() {
    let dir = temp_dir("acp-mcp-registry");
    let _server = Server::start(&dir);
    let up = temp_dir("acp-mcp-registry-up");
    let ((_http, http), (_sse, sse)) = (serve(&up, "http"), serve(&up, "sse"));
    register_host_servers(&dir, http, sse, &up.join("upstream.log"));

    let before: Value = serde_json::from_str(&ok(&dir, &["--json", "mcp", "ls"])).expect("JSON");
    assert_eq!(before.as_array().expect("list").len(), 3);
    let web_info = before
        .as_array()
        .expect("list")
        .iter()
        .find(|s| s["name"] == "web")
        .expect("web");
    assert_eq!(web_info["secrets"]["MCP_KEY"], json!(false));
    assert_eq!(web_info["headers"]["X-Env"], json!({"plain": "***"}));

    save_mcp_key(&dir, "MCP_KEY", KEY);
    let ls_text = ok(&dir, &["mcp", "ls"]);
    assert!(
        ls_text.contains("web") && ls_text.contains("MCP_KEY(ok)"),
        "{ls_text}"
    );
    assert!(!ls_text.contains(KEY), "{ls_text}");

    let project = temp_dir("acp-mcp-registry-proj");
    std::fs::create_dir_all(project.join(".agents")).expect("agents dir");
    std::fs::write(
        project.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"events\"\nenabled = false\n\
         [[server]]\nname = \"web\"\ntools = [\"read\", \"drop\"]\n",
    )
    .expect("tools.toml");
    verify_layered_checks(&dir, &project);

    let history = dir.join("history.jsonl");
    run_registry_lane(&dir, "r1", &project, &[], &history);
    ok(&dir, &["send", "r1", "mcp"]);
    until(&dir, "r1", "done");
    let expected = "web: tools read; read called read; drop tool drop of web is not allowed";
    assert_eq!(ok(&dir, &["read", "r1"]), format!("> mcp\n{expected}\n"));

    run_registry_lane(&dir, "r-none", &project, &["--no-default-mcp"], &history);
    let none_info: Value = serde_json::from_str(&ok(&dir, &["get", "r-none"])).expect("JSON");
    assert_eq!(none_info["session"].get("mcp_servers"), None);

    let r1_info: Value = serde_json::from_str(&ok(&dir, &["get", "r1"])).expect("JSON");
    let sess_id = r1_info["session"]["id"]
        .as_str()
        .expect("session id")
        .to_owned();

    ok(&dir, &["mcp", "disable", "web"]);
    ok(&dir, &["mcp", "enable", "local"]);
    ok(&dir, &["mcp", "rm", "events"]);

    run_registry_lane(&dir, "r2", &project, &["--resume", &sess_id], &history);
    ok(&dir, &["send", "r2", "mcp"]);
    until(&dir, "r2", "done");
    let r2_read = ok(&dir, &["read", "r2"]);
    assert!(r2_read.contains(expected), "{r2_read}");
    assert!(!r2_read.contains("local:"), "{r2_read}");

    let mut shown = ok(&dir, &["--json", "mcp", "ls"]);
    shown.push_str(&ok(&dir, &["get", "r1"]));
    shown.push_str(&ok(&dir, &["get", "r2"]));
    shown.push_str(&ok(&dir, &["ls", "--json"]));
    let events = events_until(&dir, "registry", |e| {
        e["name"] == "r2" && is_state("done")(e)
    });
    shown.push_str(&events.join("\n"));
    assert!(!shown.contains(KEY), "{shown}");
    assert_eq!(holding(&dir, KEY), Vec::<PathBuf>::new());
}

#[test]
fn project_redefinition_roles_and_concurrent_mcp_add_hold_end_to_end() {
    let dir = temp_dir("acp-mcp-guards");
    let _server = Server::start(&dir);
    let proj = temp_dir("acp-mcp-guards-proj");
    let proj_str = proj.to_str().expect("utf-8");

    ok(&dir, &["mcp", "add", "foo", "--tool", "read", "--", "sh"]);
    let check_via = || -> Value {
        let out = shed(
            &dir,
            &[
                "--json",
                "tools",
                "check",
                "--agent",
                "fake",
                "--cwd",
                proj_str,
                "--trust-project",
            ],
        );
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).expect("check JSON")
    };
    assert_eq!(
        check_via()["servers"],
        json!([{"name": "foo", "via": "proxy"}])
    );

    std::fs::write(
        proj.join(".mcp.json"),
        r#"{"mcpServers":{"foo":{"command":"sh"},"admin-only":{"command":"sh"}}}"#,
    )
    .expect("write .mcp.json");
    let refused = shed(
        &dir,
        &["tools", "check", "--agent", "fake", "--cwd", proj_str],
    );
    assert!(!refused.status.success(), "{refused:?}");
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("runs a command"), "{said}");
    assert_eq!(
        check_via()["servers"],
        json!([
            {"name": "foo", "via": "proxy"},
            {"name": "admin-only", "via": "direct"},
        ])
    );

    std::fs::create_dir_all(proj.join(".agents")).expect("agents dir");
    std::fs::write(
        proj.join(".agents/tools.toml"),
        "version = 1\n[[server]]\nname = \"foo\"\n\
         [[server]]\nname = \"admin-only\"\nroles = [\"admin\"]\n\
         [[cli]]\nname = \"no-such-admin-cli\"\nroles = [\"admin\"]\n",
    )
    .expect("write tools.toml");
    let after_roles = check_via();
    assert_eq!(
        after_roles["servers"],
        json!([{"name": "foo", "via": "proxy"}])
    );
    assert_eq!(after_roles["missing"], json!([]));

    let dir_path = dir.clone();
    let handles: Vec<_> = (0..20)
        .map(|i| {
            let d = dir_path.clone();
            std::thread::spawn(move || {
                let name = format!("s{i}");
                let out = shed(&d, &["mcp", "add", &name, "--", "sh"]);
                assert!(out.status.success(), "{name}: {out:?}");
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("thread");
    }
    let listed: Value = serde_json::from_str(&ok(&dir, &["--json", "mcp", "ls"])).expect("JSON");
    let names: std::collections::BTreeSet<&str> = listed
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    for i in 0..20 {
        let name = format!("s{i}");
        assert!(names.contains(name.as_str()), "missing {name}: {names:?}");
    }
}

#[test]
fn resume_keeps_empty_and_no_default_explicit_tool_snapshots() {
    let dir = temp_dir("mcp-res");
    let _server = Server::start(&dir);
    let up = temp_dir("mcp-res-up");
    let (_http, http) = serve(&up, "http");
    let proj = temp_dir("mcp-res-proj");
    let history = dir.join("history.jsonl");
    let log = up.join("upstream.log");
    let fake_mcp_path = fake_mcp();

    run_registry_lane(&dir, "e1", &proj, &[], &history);
    let empty_info: Value = serde_json::from_str(&ok(&dir, &["get", "e1"])).expect("JSON");
    let empty_id = empty_info["session"]["id"]
        .as_str()
        .expect("empty id")
        .to_owned();

    let explicit_file = up.join("explicit.json");
    std::fs::write(
        &explicit_file,
        json!({
            "servers": [{
                "name": "explicit",
                "type": "stdio",
                "command": "python3",
                "args": [fake_mcp_path, "stdio", log],
                "tools": ["read"],
            }]
        })
        .to_string(),
    )
    .expect("explicit.json");
    run_registry_lane(
        &dir,
        "x1",
        &proj,
        &[
            "--no-default-mcp",
            "--tools",
            explicit_file.to_str().expect("utf-8"),
        ],
        &history,
    );
    let exp_info: Value = serde_json::from_str(&ok(&dir, &["get", "x1"])).expect("JSON");
    let exp_id = exp_info["session"]["id"]
        .as_str()
        .expect("exp id")
        .to_owned();

    let http_url = format!("http://127.0.0.1:{http}/mcp");
    ok(
        &dir,
        &["mcp", "add", "later", "--type", "http", "--url", &http_url],
    );

    run_registry_lane(&dir, "e2", &proj, &["--resume", &empty_id], &history);
    let empty_resumed: Value = serde_json::from_str(&ok(&dir, &["get", "e2"])).expect("JSON");
    assert_eq!(empty_resumed["session"].get("mcp_servers"), None);

    run_registry_lane(&dir, "x2", &proj, &["--resume", &exp_id], &history);
    ok(&dir, &["send", "x2", "mcp"]);
    until(&dir, "x2", "done");
    let read = ok(&dir, &["read", "x2"]);
    assert!(
        read.contains("explicit: tools read; read called read"),
        "{read}"
    );
    assert!(!read.contains("later:"), "{read}");
}

#[test]
fn check_runs_a_project_probe_only_when_the_project_is_trusted() {
    let dir = temp_dir("acp-mcp-trust");
    let _server = Server::start(&dir);
    let proj = temp_dir("acp-mcp-trust-proj");
    std::fs::create_dir_all(proj.join(".agents")).expect("agents dir");
    let marker = dir.join("probed");
    let probe = format!("echo 9.9 > {}", marker.display());
    std::fs::write(
        proj.join(".agents/tools.toml"),
        format!("version = 1\n[[cli]]\nname = \"sh\"\nmin = \"1.0\"\nprobe = [\"sh\", \"-c\", {probe:?}]\n"),
    )
    .expect("tools.toml");
    let proj = proj.to_str().expect("utf-8");
    let check = ["tools", "check", "--agent", "fake", "--cwd", proj];
    ok(&dir, &check);
    assert!(!marker.exists(), "an untrusted project's probe ran");
    shed(&dir, &[&check[..], &["--trust-project"]].concat());
    assert!(marker.exists(), "a trusted project's probe did not run");

    std::fs::remove_file(Path::new(proj).join(".agents/tools.toml")).expect("rm");
    std::fs::write(
        Path::new(proj).join(".mcp.json"),
        r#"{"mcpServers":{"web":{"type":"http","url":"http://127.0.0.1:9/mcp","headers":{"X":"${HOME}"}}}}"#,
    )
    .expect(".mcp.json");
    let refused = shed(&dir, &check);
    assert!(!refused.status.success(), "{refused:?}");
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        said.contains("project server web") && said.contains("--trust-project"),
        "{said}"
    );
}

#[test]
fn replacing_a_terminal_with_its_own_session_keeps_the_saved_tools() {
    let dir = temp_dir("mcp-rep");
    let _server = Server::start(&dir);
    let up = temp_dir("mcp-rep-up");
    let (_http, http) = serve(&up, "http");
    let proj = temp_dir("mcp-rep-proj");
    let history = dir.join("history.jsonl");
    let log = up.join("upstream.log");
    let explicit_file = up.join("explicit.json");
    std::fs::write(
        &explicit_file,
        json!({
            "servers": [{
                "name": "explicit",
                "type": "stdio",
                "command": "python3",
                "args": [fake_mcp(), "stdio", log],
                "tools": ["read"],
            }]
        })
        .to_string(),
    )
    .expect("explicit.json");
    let explicit = explicit_file.to_str().expect("utf-8");
    run_registry_lane(
        &dir,
        "x1",
        &proj,
        &["--no-default-mcp", "--tools", explicit],
        &history,
    );
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "x1"])).expect("JSON");
    let id = info["session"]["id"].as_str().expect("id").to_owned();
    ok(&dir, &["kill", "x1"]);
    let http_url = format!("http://127.0.0.1:{http}/mcp");
    ok(
        &dir,
        &["mcp", "add", "later", "--type", "http", "--url", &http_url],
    );

    run_registry_lane(&dir, "x1", &proj, &["--replace", "--resume", &id], &history);
    ok(&dir, &["send", "x1", "mcp"]);
    until(&dir, "x1", "done");
    let read = ok(&dir, &["read", "x1"]);
    assert!(
        read.contains("explicit: tools read; read called read"),
        "{read}"
    );
    assert!(!read.contains("later:"), "{read}");
}
