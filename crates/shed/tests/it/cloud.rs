use std::fs;
use std::io::{BufRead as _, Read as _, Write as _};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::common::{Server, Shed, eventually, shed, temp_dir};
use serde_json::Value;
use shed_client::Conn;
use shed_host::proto::{EventsParams, Method};
use shed_host::{Paths, clock};

const FAKE_PROVIDER: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, shutil, subprocess, sys, time

root = pathlib.Path(os.environ["FAKE_CLOUD_ROOT"])
root.mkdir(parents=True, exist_ok=True)
state_file = root / "state.json"
with open(root / "argv.log", "a") as log:
    log.write(json.dumps(sys.argv) + "\n")

def load():
    if state_file.exists():
        return json.loads(state_file.read_text())
    return {"next": 0, "vms": {}, "deleted": []}

def save(st):
    state_file.write_text(json.dumps(st))

import atexit

args = [a for a in sys.argv[1:] if a != "--json"]
cmd = args[0] if args else ""

def answered():
    with open(root / "answered.log", "a") as log:
        log.write(cmd + "\n")

if cmd != "forward":
    atexit.register(answered)

if cmd == "new":
    if os.environ.get("FAKE_CLOUD_FAIL_NEW") == "1":
        print(json.dumps({"code": "limit_reached", "error": "simulated start failure"}))
        sys.exit(1)
    if gate := os.environ.get("FAKE_CLOUD_GATE"):
        pathlib.Path(gate + ".asked").touch()
        while not os.path.exists(gate):
            time.sleep(0.02)
    st = load()
    st["next"] += 1
    n = st["next"]
    vid = f"fake-vm-{n}"
    label = args[args.index("--label") + 1] if "--label" in args else ""
    home = root / vid
    home.mkdir(parents=True, exist_ok=True)
    st["vms"][vid] = {"id": vid, "label": label, "home": str(home)}
    save(st)
    print(json.dumps({"id": vid}))
elif cmd == "info":
    vid = args[1]
    st = load()
    if vid not in st["vms"]:
        print(json.dumps({"code": "not_found", "error": "no such vm"}))
        sys.exit(1)
    print(json.dumps({"id": vid}))
elif cmd == "list":
    label = args[args.index("--label") + 1] if "--label" in args else ""
    st = load()
    found = [{"id": v["id"]} for v in st["vms"].values() if not label or v["label"] == label]
    print(json.dumps({"sandboxes": found, "pageInfo": {"hasMore": False}}))
elif cmd == "delete":
    vid = args[1]
    st = load()
    st["vms"].pop(vid, None)
    st["deleted"].append(vid)
    save(st)
    print(json.dumps({"deleted": True}))
elif cmd == "exec":
    vid = args[1]
    st = load()
    if vid not in st["vms"]:
        print(json.dumps({"code": "not_found", "error": "gone"}))
        sys.exit(1)
    idx = args.index("--")
    sub = ["-c" if a == "-lc" else a for a in args[idx + 1:]]
    env = os.environ.copy()
    env["HOME"] = st["vms"][vid]["home"]
    env["PATH"] = "/usr/bin:/bin"
    res = subprocess.run(sub, cwd=env["HOME"], env=env, capture_output=True, text=True)
    print(json.dumps({"exitCode": res.returncode, "stdout": res.stdout + res.stderr}))
elif cmd == "scp":
    st = load()
    def res_path(spec):
        if ":" in spec:
            vid, rel = spec.split(":", 1)
            return pathlib.Path(st["vms"][vid]["home"]) / rel
        return pathlib.Path(spec)
    shutil.copyfile(res_path(args[1]), res_path(args[2]))
    print(json.dumps({"ok": True}))
elif cmd == "forward":
    import socket, threading
    if os.environ.get("FAKE_CLOUD_NO_TUNNEL") == "1":
        sys.exit("no route to the sandbox")
    if args[1] not in load()["vms"] or "--reverse" not in args:
        sys.exit("no such vm")
    to, at = (int(args[args.index(a) + 1]) for a in ("--local", "--remote"))
    def pump(a, b):
        try:
            while data := a.recv(65536):
                b.sendall(data)
            b.shutdown(socket.SHUT_WR)
        except OSError:
            pass
    door = socket.create_server(("127.0.0.1", at))
    while True:
        far, _ = door.accept()
        near = socket.create_connection(("127.0.0.1", to))
        for pair in ((far, near), (near, far)):
            threading.Thread(target=pump, args=pair, daemon=True).start()
elif cmd == "ssh":
    vid = args[1]
    script = args[2]
    st = load()
    if vid not in st["vms"]:
        sys.exit(1)
    env = os.environ.copy()
    env["HOME"] = st["vms"][vid]["home"]
    os.execvpe("bash", ["bash", "-c", script], env)
else:
    sys.exit(2)
"#;

const AGENT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys, urllib.error, urllib.request

kept = pathlib.Path(os.environ["CLOUDTEST_HOME"]) / "session"
web = urllib.request.build_opener(urllib.request.ProxyHandler({}))
how = {"cwd": None, "loaded": False, "args": sys.argv[1:]}

def send(msg):
    print(json.dumps({"jsonrpc": "2.0", **msg}), flush=True)

def call(path):
    url = f"{os.environ['CLOUDTEST_URL']}/v1/{path}"
    signed = {"Authorization": f"Bearer {os.environ['CLOUDTEST_KEY']}"}
    try:
        with web.open(urllib.request.Request(url, headers=signed), timeout=30) as got:
            return got.read().decode()
    except urllib.error.HTTPError as e:
        return f"{e.code} {e.read().decode()}"

for line in sys.stdin:
    msg = json.loads(line)
    method, params, result = msg.get("method"), msg.get("params", {}), {}
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}, "authMethods": []}
    elif method == "session/new":
        kept.write_text("s-1")
        how["cwd"], result = params["cwd"], {"sessionId": "s-1"}
        how["mcp"] = params["mcpServers"]
    elif method == "session/load":
        if kept.read_text() != params["sessionId"]:
            sys.exit("no such session")
        how.update(cwd=params["cwd"], loaded=True)
    elif method == "session/prompt":
        text = f"{call(params['prompt'][0]['text'].split()[0])}\n{json.dumps(how)}"
        chunk = {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}
        send({"method": "session/update", "params": {"sessionId": "s-1", "update": chunk}})
        result = {"stopReason": "end_turn"}
    if msg.get("id") is not None:
        send({"id": msg["id"], "result": result})
"#;

fn upstream() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let token = head
                .lines()
                .find_map(|l| l.strip_prefix("authorization: Bearer "));
            let token = token.unwrap_or("nothing");
            let said = if head.starts_with("GET /v1/limit ") && token == "tok-work" {
                "You've hit your limit · resets 3pm".to_owned()
            } else {
                format!("signed with {token}")
            };
            let size = said.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-length: {size}\r\nconnection: close\r\n\r\n{said}"
            )
            .ok();
        }
    });
    port
}

fn events(dir: &Path) -> impl Iterator<Item = Value> {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let _: Value = client
        .call(Method::Events, &EventsParams::default())
        .expect("events");
    let (reader, writer) = client.split();
    let timeout = Some(clock::PATIENCE);
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    reader.lines().map(move |line| {
        let _open = &writer;
        serde_json::from_str(&line.expect("an event line")).expect("event JSON")
    })
}

fn turn(dir: &Path, name: &str, text: &str) -> String {
    let mut seen = events(dir);
    run_cli(dir, &["send", name, text], true);
    let mut reply = String::new();
    for e in seen.by_ref().filter(|e| e["name"] == name) {
        if e["event"] == "reply" {
            e["text"]
                .as_str()
                .unwrap_or_default()
                .clone_into(&mut reply);
        } else if e["event"] == "state"
            && ["done", "error"].contains(&e["state"].as_str().unwrap_or_default())
        {
            assert_eq!(e["state"], "done", "{name}: {e}");
            break;
        }
    }
    reply
}

fn run_cli(dir: &Path, args: &[&str], expect_ok: bool) -> (Output, String) {
    let out = shed(dir, args);
    if expect_ok {
        assert!(out.status.success(), "shed {args:?} failed: {out:?}");
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out, text)
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    fs::create_dir_all(&repo).expect("repo");
    git_in(&repo, &["init", "-q", "-b", "main"]);
    git_in(&repo, &["config", "user.name", "Tester"]);
    git_in(&repo, &["config", "user.email", "tester@example.com"]);
    fs::write(repo.join("a.txt"), "one\n").expect("write");
    git_in(&repo, &["add", "a.txt"]);
    git_in(&repo, &["commit", "-q", "-m", "init"]);
    repo
}

fn run_lane(dir: &Path, cwd: &Path, workspace: &str, more: &[&str], expect_ok: bool) -> Output {
    let cwd = cwd.to_str().expect("utf8");
    let mut args = vec![
        "run",
        "--json",
        "--cwd",
        cwd,
        "--acp",
        "cloudtest",
        "--cloud",
    ];
    args.extend(["--workspace", workspace, "--no-fallback-local"]);
    args.extend(more);
    run_cli(dir, &args, expect_ok).0
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&run_cli(dir, args, true).1).expect("JSON")
}

fn live_keys(dir: &Path) -> Vec<Value> {
    let keys = json_of(dir, &["proxy", "keys", "--json"]);
    let keys = keys.as_array().expect("keys").iter();
    keys.filter(|k| k["flow"]["state"] != "ended")
        .cloned()
        .collect()
}

struct Pace<'a> {
    server: &'a Server,
    log: PathBuf,
    answered: usize,
    polls: u32,
}

impl<'a> Pace<'a> {
    const STEPS: u32 = 4;
    const QUIET: u32 = 50;

    fn of(server: &'a Server, root: &Path) -> Self {
        Self {
            server,
            log: root.join("answered.log"),
            answered: 0,
            polls: 0,
        }
    }

    fn advance(&mut self) {
        let answered = fs::read_to_string(&self.log).unwrap_or_default();
        let answered = answered.lines().count();
        if answered != self.answered || self.polls == Self::QUIET {
            (self.answered, self.polls) = (answered, 0);
        }
        if self.polls < Self::STEPS {
            self.server.1.advance(std::time::Duration::from_secs(5));
        }
        self.polls += 1;
    }
}

fn cloud_vm_count(boat_root: &Path) -> usize {
    let raw = fs::read_to_string(boat_root.join("state.json")).unwrap_or_default();
    let st: Value = serde_json::from_str(&raw).unwrap_or_default();
    st["vms"].as_object().map_or(0, serde_json::Map::len)
}

fn setup_cloud_lab(name: &str, enabled: bool, fail_new: bool) -> (PathBuf, PathBuf, Server) {
    let fail = if fail_new { "1" } else { "0" };
    cloud_lab(name, enabled, &[("FAKE_CLOUD_FAIL_NEW", fail)])
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("addr").port()
}

fn cloud_lab(name: &str, enabled: bool, env: &[(&str, &str)]) -> (PathBuf, PathBuf, Server) {
    let dir = temp_dir(name);
    let root = dir.join("provider-state");
    let bin = dir.join("fake-provider.py");
    fs::write(&bin, FAKE_PROVIDER).expect("write fake provider");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    let agent = dir.join("agent.py");
    fs::write(&agent, AGENT).expect("write the agent");
    let providers = Paths::in_dir(&dir).providers();
    fs::create_dir_all(&providers).expect("providers");
    let record = format!(
        "id = \"cloudtest\"\n\
         agent = \"cloudtest\"\n\
         config_dir_var = \"CLOUDTEST_HOME\"\n\
         limit = [\"hit your limit\"]\n\
         resets = [\"resets \"]\n\
         effort_args = [\"--effort\", \"{{effort}}\"]\n\
         efforts = [\"low\", \"high\"]\n\
         [proxy]\n\
         upstream = \"http://127.0.0.1:{}\"\n\
         paths = [\"/v1/\"]\n\
         base_url_var = \"CLOUDTEST_URL\"\n\
         key_var = \"CLOUDTEST_KEY\"\n\
         auth = \"authorization: Bearer {{token}}\"\n\
         [proxy.vm]\n\
         cmd = [\"python3\", \"{}\"]\n",
        upstream(),
        agent.display()
    );
    fs::write(providers.join("cloudtest.toml"), record).expect("write provider");
    let cfg = format!(
        "[cloud]\n\
         enabled = {enabled}\n\
         size = \"default\"\n\
         ttl_mins = 60\n\
         max_machines = 4\n\
         fallback_local = true\n\
         host_name = \"test-host\"\n\
         remote_port = {}\n\
         bin = \"{}\"\n",
        free_port(),
        bin.display()
    );
    fs::write(Paths::in_dir(&dir).config, cfg).expect("write config");
    let root_s = root.to_string_lossy().into_owned();
    let env = [&[("FAKE_CLOUD_ROOT", root_s.as_str())], env].concat();
    let server = Server::with_env(&dir, "3600", &env);
    for account in ["work", "spare"] {
        let tok = dir.join("token");
        fs::write(&tok, format!("tok-{account}")).expect("tok");
        fs::set_permissions(&tok, fs::Permissions::from_mode(0o600)).expect("chmod");
        let file = tok.to_str().expect("utf8");
        let add = ["account", "add", "cloudtest", account, "--token-file", file];
        run_cli(&dir, &add, true);
        fs::remove_file(&tok).expect("removed");
    }
    (dir, root, server)
}

#[test]
fn cloud_git_multi_turn_lifecycle_sync_and_delete_on_close() {
    let (dir, root, _server) = setup_cloud_lab("cloud-git", true, false);
    let repo = repo(&dir);
    let (_, info_json) = run_cli(
        &dir,
        &[
            "run",
            "--json",
            "--name",
            "cg",
            "--cwd",
            repo.to_str().expect("utf8"),
            "--acp",
            "cloudtest",
            "--cloud",
            "--workspace",
            "git",
            "--account",
            "work",
            "--no-fallback-local",
        ],
        true,
    );
    let info: Value = serde_json::from_str(&info_json).expect("info json");
    assert_eq!(info["cloud"]["place"], "cloud");
    assert_eq!(info["cloud"]["workspace"], "git");
    assert!(
        info["cloud"]["name"]
            .as_str()
            .is_some_and(|n| !n.is_empty())
    );
    let key_id = info["cloud"]["key_id"].as_str().expect("key id").to_owned();

    let said = turn(&dir, "cg", "hello");
    assert!(said.contains("signed with tok-work"), "{said}");
    let at = root
        .join("fake-vm-1/repo")
        .canonicalize()
        .expect("a folder");
    assert!(said.contains(at.to_str().expect("utf8")), "{said}");
    let vm_repo = root.join("fake-vm-1").join("repo");
    fs::write(vm_repo.join("vm_out.txt"), "synced\n").expect("vm write");
    git_in(&vm_repo, &["add", "vm_out.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "from cloud"]);
    turn(&dir, "cg", "turn two");
    eventually("git sync back on turn end", || {
        repo.join("vm_out.txt").is_file()
    });
    assert_eq!(
        fs::read_to_string(repo.join("vm_out.txt")).expect("read"),
        "synced\n"
    );

    run_cli(&dir, &["kill", "cg"], true);
    run_cli(&dir, &["rm", "cg"], true);
    eventually("vm deleted on close", || cloud_vm_count(&root) == 0);
    let (_, keys_json) = run_cli(&dir, &["proxy", "keys", "--json"], true);
    let keys: Vec<Value> = serde_json::from_str(&keys_json).expect("keys");
    let key = keys.iter().find(|k| k["id"] == key_id).expect("key");
    assert_eq!(key["flow"]["state"], "ended");
}

#[test]
fn cloud_scratch_multi_turn_lifecycle_and_delete_on_close() {
    let (dir, root, _server) = setup_cloud_lab("cloud-scratch", true, false);
    let scratch_dir = dir.join("scratch-cwd");
    fs::create_dir_all(&scratch_dir).expect("mkdir");
    let (_, sc_json) = run_cli(
        &dir,
        &[
            "run",
            "--json",
            "--name",
            "cs",
            "--cwd",
            scratch_dir.to_str().expect("utf8"),
            "--acp",
            "cloudtest",
            "--cloud",
            "--workspace",
            "scratch",
            "--account",
            "work",
            "--no-fallback-local",
        ],
        true,
    );
    let sc: Value = serde_json::from_str(&sc_json).expect("sc json");
    assert_eq!(sc["cloud"]["place"], "cloud");
    assert_eq!(sc["cloud"]["workspace"], "scratch");
    turn(&dir, "cs", "scratch turn 1");
    turn(&dir, "cs", "scratch turn 2");
    run_cli(&dir, &["kill", "cs"], true);
    eventually("scratch vm deleted", || cloud_vm_count(&root) == 0);
}

#[test]
fn cloud_startup_failure_falls_back_to_host_and_disabled_is_noop() {
    let fake_acp = crate::python_agent();
    let (dir, _, _server) = setup_cloud_lab("cloud-fallback", true, true);
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let (_, info_json) = run_cli(
        &dir,
        &[
            "run",
            "--json",
            "--name",
            "fb",
            "--cwd",
            cwd.to_str().expect("utf8"),
            "--acp",
            "cloudtest",
            "--cloud",
            "--workspace",
            "scratch",
            "--account",
            "work",
            "--fallback-local",
            "--",
            "python3",
            fake_acp.to_str().expect("utf8"),
        ],
        true,
    );
    let info: Value = serde_json::from_str(&info_json).expect("json");
    assert_eq!(info["cloud"]["place"], "host");
    assert_eq!(info["cloud"]["name"], "test-host");
    turn(&dir, "fb", "local hello");
    run_cli(&dir, &["kill", "fb"], true);

    let (off_dir, _, _off_server) = setup_cloud_lab("cloud-off", false, false);
    let off_cwd = off_dir.join("work");
    fs::create_dir_all(&off_cwd).expect("mkdir");
    let (refused, _) = run_cli(
        &off_dir,
        &[
            "run",
            "--name",
            "refused",
            "--cwd",
            off_cwd.to_str().expect("utf8"),
            "--acp",
            "cloudtest",
            "--cloud",
            "--workspace",
            "scratch",
            "--no-fallback-local",
            "--",
            "python3",
            fake_acp.to_str().expect("utf8"),
        ],
        false,
    );
    assert!(!refused.status.success());
    assert!(!off_dir.join("cloud").exists());
}

#[test]
fn a_leaked_vm_is_swept_on_server_start_also_with_cloud_off() {
    let dir = temp_dir("cloud-orphan-sweep");
    let root = dir.join("provider-state");
    fs::create_dir_all(&root).expect("mkdir");
    let bin = dir.join("fake-provider.py");
    fs::write(&bin, FAKE_PROVIDER).expect("write");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    let leaked_home = root.join("leaked-1");
    fs::create_dir_all(&leaked_home).expect("mkdir");
    let provider_state = serde_json::json!({
        "next": 1,
        "vms": {
            "leaked-1": { "id": "leaked-1", "label": "shed-cloud=leaked-100", "home": leaked_home }
        },
        "deleted": []
    });
    fs::write(root.join("state.json"), provider_state.to_string()).expect("write state");
    let cloud_dir = dir.join("cloud");
    fs::create_dir_all(&cloud_dir).expect("mkdir");
    let ledger = serde_json::json!([{
        "name": "leaked-100",
        "key": "shed-leaked",
        "provider": "boat",
        "workspace": "scratch",
        "state": "up",
        "id": "leaked-1",
        "created": 100,
        "base": null,
        "head": null
    }]);
    fs::write(cloud_dir.join("machines.json"), ledger.to_string()).expect("write ledger");
    let cfg = format!("[cloud]\nenabled = false\nbin = \"{}\"\n", bin.display());
    fs::write(Paths::in_dir(&dir).config, cfg).expect("write config");
    let root_s = root.to_string_lossy().into_owned();
    let _server = Server::with_env(&dir, "3600", &[("FAKE_CLOUD_ROOT", root_s.as_str())]);
    eventually("startup sweep deletes leaked VM", || {
        cloud_vm_count(&root) == 0
    });
}

#[test]
fn a_killed_lane_s_commits_survive_a_dirty_worktree() {
    let (dir, root, _server) = setup_cloud_lab("cloud-dirty", true, false);
    let repo = repo(&dir);
    let part = repo.join("part");
    fs::create_dir(&part).expect("mkdir");
    run_lane(
        &dir,
        &part,
        "git",
        &["--name", "cd", "--account", "work"],
        true,
    );
    let said = turn(&dir, "cd", "hello");
    assert!(said.contains("/fake-vm-1/repo/part\""), "{said}");
    let vm_repo = root.join("fake-vm-1/repo");
    fs::write(repo.join("a.txt"), "mine\n").expect("a local edit");
    fs::write(vm_repo.join("b.txt"), "two\n").expect("vm write");
    git_in(&vm_repo, &["add", "b.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "from cloud"]);
    let work = git_in(&vm_repo, &["rev-parse", "HEAD"]);
    let killed = json_of(&dir, &["kill", "--json", "cd"]);
    let kept = format!("refs/shed-cloud/{work}");
    let told = |info: &Value| {
        info["reported"]["note"]
            .as_str()
            .unwrap_or_default()
            .contains(&kept)
    };
    assert!(told(&killed), "{killed}");
    assert!(told(&json_of(&dir, &["get", "--json", "cd"])));
    assert_eq!(cloud_vm_count(&root), 0);
    assert_eq!(git_in(&repo, &["show", &format!("{kept}:b.txt")]), "two");
    let mine = fs::read_to_string(repo.join("a.txt")).expect("read");
    assert_eq!(mine, "mine\n");
}

#[test]
fn a_lane_moves_accounts_and_restarts_its_agent_on_the_same_vm() {
    let (dir, root, _server) = setup_cloud_lab("cloud-switch", true, false);
    let repo = repo(&dir);
    run_cli(&dir, &["account", "use", "cloudtest", "work"], true);
    run_lane(
        &dir,
        &repo,
        "git",
        &["--name", "ca", "--account", "auto"],
        true,
    );
    assert!(turn(&dir, "ca", "hello").contains("signed with tok-work"));

    let moved = json_of(&dir, &["account", "use", "cloudtest", "spare", "--json"]);
    assert_eq!(moved["moved"], serde_json::json!(["ca"]), "{moved}");
    assert!(turn(&dir, "ca", "hello").contains("signed with tok-spare"));
    let on = |dir: &Path| json_of(dir, &["get", "--json", "ca"])["account"].clone();
    assert_eq!(on(&dir), "spare");

    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let set = serde_json::json!({"name": "ca", "effort": "high", "confirm": true});
    let set: Value = client.call(Method::Set, &set).expect("set");
    assert_eq!(set, "restarted");
    let said = turn(&dir, "ca", "hello");
    let now = r#""loaded": true, "args": ["--effort", "high"]"#;
    assert!(said.contains("tok-spare") && said.contains(now), "{said}");

    run_cli(&dir, &["account", "use", "cloudtest", "work"], true);
    let mut seen = events(&dir);
    run_cli(&dir, &["send", "ca", "limit"], true);
    let replies = seen
        .by_ref()
        .filter(|e| e["name"] == "ca" && e["event"] == "reply");
    let replies = replies.filter_map(|e| e["text"].as_str().map(str::to_owned));
    let replies: Vec<String> = replies.take(2).collect();
    assert!(replies[0].contains("hit your limit"), "{replies:?}");
    assert!(replies[1].contains("signed with tok-spare"), "{replies:?}");
    assert_eq!(on(&dir), "spare");
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (1, 1));
    assert!(root.join("fake-vm-1").is_dir() && !root.join("fake-vm-2").exists());
    run_cli(&dir, &["kill", "ca"], true);
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (0, 0));
}

#[test]
fn a_refused_run_starts_no_vm_and_an_unnamed_lane_s_key_has_its_name() {
    let (dir, root, _server) = setup_cloud_lab("cloud-refused", true, false);
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let on = ["--account", "work"];
    let first = run_lane(&dir, &cwd, "scratch", &on, true);
    let first: Value = serde_json::from_slice(&first.stdout).expect("JSON");
    let keys = live_keys(&dir);
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0]["terminal"], first["name"]);
    assert_eq!(keys[0]["id"], first["cloud"]["key_id"]);
    let taken = first["name"].as_str().expect("a name");
    for (more, code) in [
        (vec!["--name", taken], "NAME_TAKEN"),
        (vec!["--name", "no/slash"], "INVALID_PARAMS"),
        (
            vec!["--name", "x", "--parent", "nobody"],
            "NO_SUCH_TERMINAL",
        ),
        (vec!["--name", "x", "--effort", "wild"], "INVALID_PARAMS"),
    ] {
        let refused = run_lane(&dir, &cwd, "scratch", &[&more[..], &on].concat(), false);
        let said = String::from_utf8_lossy(&refused.stderr);
        assert!(
            !refused.status.success() && said.contains(code),
            "{more:?}: {said}"
        );
    }
    assert!(!root.join("fake-vm-2").exists(), "a refused run made a VM");
    assert_eq!(live_keys(&dir).len(), 1);
    turn(&dir, taken, "hello");
    run_cli(&dir, &["kill", taken], true);
}

#[test]
fn a_lane_with_no_way_to_the_proxy_ends_with_its_reason_and_its_vm() {
    let no_tunnel = [("FAKE_CLOUD_NO_TUNNEL", "1")];
    let (dir, root, server) = cloud_lab("cloud-no-tunnel", true, &no_tunnel);
    let mut pace = Pace::of(&server, &root);
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let on = ["--name", "nt", "--account", "work"];
    run_lane(&dir, &cwd, "scratch", &on, true);
    eventually("the lane gives up", || {
        pace.advance();
        json_of(&dir, &["get", "--json", "nt"])["flow"]["state"] == "gone"
    });
    let ended = json_of(&dir, &["get", "--json", "nt"]);
    let note = ended["reported"]["note"].as_str().unwrap_or_default();
    assert!(note.contains("no route to the sandbox"), "{ended}");
    assert_eq!(cloud_vm_count(&root), 0);
    eventually("the key ends", || {
        server.1.advance(std::time::Duration::from_secs(30));
        live_keys(&dir).is_empty()
    });
}

#[test]
fn no_mcp_server_and_no_key_of_this_host_reaches_the_vm_or_a_process_list() {
    let (dir, root, _server) = setup_cloud_lab("cloud-mcp", true, false);
    let repo = repo(&dir);
    let add = ["mcp", "add", "host-srv", "--env", "API_KEY=host-only"];
    run_cli(&dir, &[&add[..], &["--", "sh"]].concat(), true);
    fs::write(
        repo.join(".mcp.json"),
        r#"{"mcpServers": {"mine": {"command": "sh"}}}"#,
    )
    .expect("a project server");
    let on = ["--name", "cm", "--account", "work"];
    run_lane(
        &dir,
        &repo,
        "git",
        &[&on[..], &["--trust-project"]].concat(),
        true,
    );
    let said = turn(&dir, "cm", "hello");
    assert!(said.contains(r#""mcp": []"#), "{said}");
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    assert!(argv.contains("\"ssh\"") && !argv.contains("shk-"), "{argv}");
    run_cli(&dir, &["kill", "cm"], true);

    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let server = serde_json::json!({"name": "m", "command": "sh", "args": [], "env": []});
    for (field, value) in [
        ("mcp_servers", serde_json::json!([server])),
        ("tools", serde_json::json!({"servers": []})),
    ] {
        let mut run = serde_json::json!({"cwd": repo, "cmd": [], "acp": "cloudtest", "cloud": {}});
        run[field] = value;
        let refused = client.call::<_, Value>(Method::Run, &run);
        let why = refused.expect_err(field).to_string();
        assert!(why.contains("cloud takes no tools or mcp_servers"), "{why}");
    }
}

fn gated_lab(name: &str) -> (PathBuf, PathBuf, Server, PathBuf) {
    let gate = temp_dir(&format!("{name}-gate")).join("open");
    let env = [("FAKE_CLOUD_GATE", gate.to_str().expect("utf8"))];
    let (dir, root, server) = cloud_lab(name, true, &env);
    (dir, root, server, gate)
}

fn started(dir: &Path, more: &[&str]) -> std::sync::mpsc::Receiver<Output> {
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let on = ["run", "--json", "--id", "same.run", "--acp", "cloudtest"];
    let mut run = Shed::new(crate::SHED);
    run.arg("--dir").arg(dir).args(on).arg("--cwd").arg(cwd);
    run.args(["--account", "work"]).args(more).started()
}

fn answer(from: &std::sync::mpsc::Receiver<Output>) -> Value {
    let out = from.recv_timeout(clock::PATIENCE).expect("an answer");
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).expect("JSON")
}

const ON_VM: [&str; 3] = ["--cloud", "--workspace", "scratch"];

#[test]
fn a_retry_while_the_vm_starts_answers_the_same_lane() {
    let (dir, root, _server, gate) = gated_lab("cloud-retry");
    let first = started(&dir, &ON_VM);
    eventually("the VM is asked for", || {
        gate.with_extension("asked").exists()
    });
    let again = started(&dir, &ON_VM);
    let early = again.recv_timeout(std::time::Duration::from_millis(300));
    assert!(early.is_err(), "answered before the VM was up: {early:?}");
    fs::write(&gate, "").expect("opened");
    let (first, again) = (answer(&first), answer(&again));
    assert_eq!(first["cloud"]["place"], "cloud", "{first}");
    for same in ["name", "id", "cloud"] {
        assert_eq!(first[same], again[same]);
    }
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (1, 1));
    assert!(!root.join("fake-vm-2").exists());
    let name = first["name"].as_str().expect("a name");
    turn(&dir, name, "hello");
    run_cli(&dir, &["kill", name], true);
}

#[test]
fn a_vm_that_lost_its_run_to_a_host_lane_is_ended() {
    let fake_acp = crate::python_agent();
    let (dir, root, _server, gate) = gated_lab("cloud-overtaken");
    let first = started(&dir, &ON_VM);
    eventually("the VM is asked for", || {
        gate.with_extension("asked").exists()
    });
    let host = ["--", "python3", fake_acp.to_str().expect("utf8")];
    let on_host = answer(&started(&dir, &host));
    assert_eq!(on_host["cloud"], Value::Null, "{on_host}");
    fs::write(&gate, "").expect("opened");
    assert_eq!(answer(&first)["name"], on_host["name"]);
    assert!(root.join("fake-vm-1").exists());
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (0, 0));
    run_cli(
        &dir,
        &["kill", on_host["name"].as_str().expect("a name")],
        true,
    );
}

#[test]
fn a_lane_ended_at_its_ttl_reports_what_missed_the_branch() {
    let (dir, root, server) = setup_cloud_lab("cloud-ttl", true, false);
    let repo = repo(&dir);
    let on = ["--name", "ct", "--account", "work"];
    run_lane(&dir, &repo, "git", &on, true);
    turn(&dir, "ct", "hello");
    let vm_repo = root.join("fake-vm-1/repo");
    fs::write(repo.join("a.txt"), "mine\n").expect("a local edit");
    fs::write(vm_repo.join("b.txt"), "two\n").expect("vm write");
    git_in(&vm_repo, &["add", "b.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "from cloud"]);
    let kept = format!(
        "refs/shed-cloud/{}",
        git_in(&vm_repo, &["rev-parse", "HEAD"])
    );
    run_lane(
        &dir,
        &repo,
        "scratch",
        &["--name", "cs", "--account", "work"],
        true,
    );
    turn(&dir, "cs", "hello");
    let config = Paths::in_dir(&dir).config;
    let set = fs::read_to_string(&config).expect("config");
    fs::write(&config, set.replace("ttl_mins = 60", "ttl_mins = 1")).expect("shorter");
    server.1.advance(std::time::Duration::from_secs(61));
    let mut pace = Pace::of(&server, &root);
    for (lane, why) in [("ct", kept.as_str()), ("cs", "reached ttl_mins")] {
        eventually("the lane ends and says why", || {
            pace.advance();
            let ended = json_of(&dir, &["get", "--json", lane]);
            let note = ended["reported"]["note"].as_str().unwrap_or_default();
            ["exited", "gone"].contains(&ended["flow"]["state"].as_str().unwrap_or_default())
                && note.contains(why)
        });
    }
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (0, 0));
    assert_eq!(git_in(&repo, &["show", &format!("{kept}:b.txt")]), "two");
}
