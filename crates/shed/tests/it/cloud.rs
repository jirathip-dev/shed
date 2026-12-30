use std::fs;
use std::io::{BufRead as _, Read as _, Write as _};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use crate::common::{Server, Shed, eventually, shed, temp_dir};
use serde_json::Value;
use shed_client::Conn;
use shed_core::runner::sync::run_timeout;
use shed_host::proto::{EventsParams, Method};
use shed_host::providers::Catalog;
use shed_host::{Paths, clock};

const FAKE_PROVIDER: &str = r#"import os, select, sys, time
from _json import encode_basestring_ascii as quoted

def dumps(of):
    if isinstance(of, dict):
        return "{" + ", ".join(f"{quoted(k)}: {dumps(v)}" for k, v in of.items()) + "}"
    if isinstance(of, list):
        return "[" + ", ".join(map(dumps, of)) + "]"
    return quoted(of) if isinstance(of, str) else str(of).lower()

def read(at):
    with open(at) as file:
        return file.read()

def write(at, text, how="w"):
    with open(at, how) as file:
        file.write(text)

def at(*names):
    return os.path.join(os.environ["FAKE_CLOUD_ROOT"], *names)

write(at("argv.log"), dumps(sys.argv) + "\n", "a")

def load():
    if os.path.exists(at("state.json")):
        return eval(read(at("state.json")), {})
    return {"next": 0, "vms": {}, "deleted": []}

def save(st):
    write(at("state.json"), dumps(st))

def vm_env(vid):
    git = {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "maintenance.auto", "GIT_CONFIG_VALUE_0": "false"}
    vm = load()["vms"][vid]
    return {"HOME": vm["home"], "PATH": vm["programs"] + ":/usr/bin:/bin", **git}

PS = '''#!/bin/bash
[ "$1" = axeww ] || exec /bin/ps "$@"
shift
[ ! -e "$HOME/.agents" ] || /bin/ps eww "$@" -p "$(cat "$HOME/.agents")" || true
'''

SUDO = '''#!/bin/bash
shift
exec "$@"
'''

NO_ROOT = '''#!/bin/bash
exit 1
'''

ROOTS_SS = '''#!/bin/bash
for a; do at=${a##*:}; done
[ ! -e "$HOME/.ports/$at" ] || echo "LISTEN 0 9 127.0.0.1:$at 0.0.0.0:*"
'''

SS = '''#!/bin/bash
for a; do at=${a##*:}; done
pid=$(cat "$HOME/.ports/$at.held") && kill -0 "$pid" && echo "LISTEN 0 9 127.0.0.1:$at 0.0.0.0:* users:((\\"sshd\\",pid=$pid,fd=9))"
'''

def held(kept):
    try:
        os.kill(int(read(kept + ".held")), 0)
        return True
    except (OSError, ValueError):
        return False

def own_ports(home, script):
    door = "/dev/tcp/127.0.0.1/"
    first, *rest = script.replace("read -r -t 10 ", "read -r -t 2 ").split(door)
    for part in rest:
        after = part.lstrip("0123456789")
        kept = os.path.join(home, ".ports", part[:len(part) - len(after)])
        first += door + (read(kept) if held(kept) else "1") + after
    return first

def run(argv, cwd, env):
    found = (os.path.join(d, argv[0]) for d in os.get_exec_path(env))
    program = next(one for one in found if os.access(one, os.X_OK))
    os.chdir(cwd)
    (out, out_end), (err, err_end) = os.pipe(), os.pipe()
    ends = [(os.POSIX_SPAWN_DUP2, out_end, 1), (os.POSIX_SPAWN_DUP2, err_end, 2)]
    pid = os.posix_spawn(program, argv, env, file_actions=ends)
    os.close(out_end)
    os.close(err_end)
    said, left = {out: b"", err: b""}, [out, err]
    while left:
        for end in select.select(left, [], [])[0]:
            part = os.read(end, 65536)
            said[end] += part
            if not part:
                left.remove(end)
    return os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]), b"".join(said.values()).decode()

import atexit

args = [a for a in sys.argv[1:] if a != "--json"]
cmd = args[0] if args else ""

def answered():
    write(at("answered.log"), cmd + "\n", "a")

if cmd != "forward":
    atexit.register(answered)

if cmd == "new":
    if os.environ.get("FAKE_CLOUD_FAIL_NEW") == "1":
        print(dumps({"code": "limit_reached", "error": "simulated start failure"}))
        sys.exit(1)
    if gate := os.environ.get("FAKE_CLOUD_GATE"):
        write(gate + ".asked", "")
        while not os.path.exists(gate):
            time.sleep(0.02)
    st = load()
    st["next"] += 1
    n = st["next"]
    vid = f"fake-vm-{n}"
    label = args[args.index("--label") + 1] if "--label" in args else ""
    home, programs = at(vid), at(vid + ".programs")
    os.makedirs(at(vid, "login"), exist_ok=True)
    write(at(vid, ".bash_profile"), 'echo welcome\nexport PATH="$HOME/login:$PATH"\n')
    if agent := os.environ.get("FAKE_CLOUD_AGENT"):
        os.symlink(agent, at(vid, "login", "cloud-agent"))
    os.mkdir(programs)
    os.symlink(os.environ["FAKE_CLOUD_GIT"], os.path.join(programs, "git"))
    os.symlink(os.path.realpath(sys.executable), at(vid, "login", "python3"))
    root_login = os.environ.get("FAKE_CLOUD_ROOT_LOGIN") == "1"
    sudo, ss = (SUDO, SS) if root_login else (NO_ROOT, ROOTS_SS)
    for name, script in (("ps", PS), ("sudo", sudo), ("ss", ss)):
        write(os.path.join(programs, name), script)
        os.chmod(os.path.join(programs, name), 0o755)
    st["vms"][vid] = {"id": vid, "label": label, "home": home, "programs": programs}
    save(st)
    print(dumps({"id": vid}))
elif cmd == "info":
    vid = args[1]
    st = load()
    if vid not in st["vms"]:
        print(dumps({"code": "not_found", "error": "no such vm"}))
        sys.exit(1)
    print(dumps({"id": vid}))
elif cmd == "list":
    label = args[args.index("--label") + 1] if "--label" in args else ""
    st = load()
    found = [{"id": v["id"]} for v in st["vms"].values() if not label or v["label"] == label]
    print(dumps({"sandboxes": found, "pageInfo": {"hasMore": False}}))
elif cmd == "delete":
    if gate := os.environ.get("FAKE_CLOUD_DELETE_GATE"):
        write(gate + ".asked", "")
        while not os.path.exists(gate):
            time.sleep(0.02)
    vid = args[1]
    st = load()
    st["vms"].pop(vid, None)
    st["deleted"].append(vid)
    save(st)
    print(dumps({"deleted": True}))
elif cmd == "exec":
    vid = args[1]
    while os.path.exists(at("slow")):
        time.sleep(0.02)
    if os.path.exists(at("offline")):
        print(dumps({"code": "network", "error": "no answer from vm.example as someone"}))
        sys.exit(1)
    st = load()
    if vid not in st["vms"]:
        print(dumps({"code": "not_found", "error": "gone"}))
        sys.exit(1)
    idx = args.index("--")
    sub = ["-c" if a == "-lc" else a for a in args[idx + 1:]]
    env = vm_env(vid)
    sub[-1] = own_ports(env["HOME"], sub[-1])
    code, said = run(sub, env["HOME"], env)
    print(dumps({"exitCode": code, "stdout": said}))
elif cmd == "scp":
    st = load()
    def res_path(spec):
        if ":" in spec:
            vid, rel = spec.split(":", 1)
            return os.path.join(st["vms"][vid]["home"], rel)
        return spec
    with open(res_path(args[1]), "rb") as here, open(res_path(args[2]), "wb") as there:
        there.write(here.read())
    print(dumps({"ok": True}))
elif cmd == "forward":
    import socket, threading
    if os.environ.get("FAKE_CLOUD_NO_TUNNEL") == "1":
        sys.exit("no route to the sandbox")
    if os.path.exists(at("no-route")):
        sys.exit("no answer from vm.example as someone")
    if args[1] not in load()["vms"] or "--reverse" not in args:
        sys.exit("no such vm")
    names = ["--local", "--remote"]
    if os.environ.get("FAKE_CLOUD_SWAPPED") == "1":
        names.reverse()
    to, port = (int(args[args.index(a) + 1]) for a in names)
    def pump(a, b):
        try:
            while data := a.recv(65536):
                b.sendall(data)
            b.shutdown(socket.SHUT_WR)
        except OSError:
            pass
    ports = os.path.join(vm_env(args[1])["HOME"], ".ports")
    os.makedirs(ports, exist_ok=True)
    kept, holder = os.path.join(ports, str(port)), os.getpid()
    door = socket.socket()
    door.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    door.bind(("127.0.0.1", int(read(kept)) if os.path.exists(kept) else 0))
    if os.path.exists(at("linger")):
        import subprocess
        old = subprocess.Popen(["/bin/sleep", "300"], pass_fds=[door.fileno()], start_new_session=True,
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        holder = old.pid
    write(at("forward.pid"), str(os.getpid()))
    write(kept, str(door.getsockname()[1]))
    write(kept + ".held", str(holder))
    door.listen()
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
    write(os.path.join(vm_env(vid)["HOME"], ".agents"), str(os.getpid()))
    os.execvpe("bash", ["bash", "-c", script], vm_env(vid))
else:
    sys.exit(2)
"#;

const AGENT: &str = r#"#!/usr/bin/env -S python3 -I -S
import json, os, pathlib, sys, time

kept = pathlib.Path(os.environ["CLOUDTEST_HOME"]) / "session"
how = {"cwd": None, "loaded": False, "args": sys.argv[1:], "env": sorted(os.environ)}
how["model"], how["effort"] = os.environ.get("CLOUDTEST_MODEL"), None
offers = os.environ.get("CLOUDTEST_OPTIONS")
if offers:
    how["model"] = "plain"
at, port = os.environ["CLOUDTEST_URL"].rsplit(":", 1)
port = (pathlib.Path.home() / ".ports" / port).read_text()

def lists():
    if not offers:
        return {}
    models = ["plain"] if (pathlib.Path.home() / "retired").exists() else ["plain", "smart"]
    efforts = {"effort": ["low", "high"]} if offers == "effort" and how["model"] == "smart" else {}
    return {"model": models, **efforts}

def options():
    of = {"model": "model", "effort": "thought_level"}
    return [{"id": k, "name": k, "category": of[k], "type": "select", "currentValue": how[k],
        "options": [{"value": v, "name": v} for v in listed]} for k, listed in lists().items()]

def pick(option, value):
    if value not in lists().get(option, []):
        return False
    how[option] = value
    if option == "model":
        how["effort"] = "low" if "effort" in lists() else None
    return True

def until(name):
    while not (pathlib.Path.home() / name).exists():
        time.sleep(0.02)

def send(msg):
    print(json.dumps({"jsonrpc": "2.0", **msg}), flush=True)

def call(path, body=None, wait=30):
    import socket
    host, key = at.rpartition("/")[2], os.environ["CLOUDTEST_KEY"]
    asked = [f"{'POST' if body else 'GET'} /v1/{path} HTTP/1.0", f"Host: {host}:{port}",
        f"Authorization: Bearer {key}", f"Content-Length: {len(body or b'')}"]
    with socket.create_connection((host, int(port)), timeout=wait) as line:
        line.sendall("\r\n".join([*asked, "", ""]).encode() + (body or b""))
        with line.makefile("rb") as got:
            status = got.readline().split()[1:2]
            if not status:
                raise ConnectionResetError("Remote end closed connection without response")
            size = -1
            while b":" in (head := got.readline().lower()):
                if head.startswith(b"content-length:"):
                    size = int(head.split(b":")[1])
            said = got.read(size).decode()
    return said if status == [b"200"] else f"{status[0].decode()} {said}"

def patient(word):
    while True:
        try:
            return call(word)
        except OSError:
            time.sleep(0.2)

def unlisted():
    login = pathlib.Path(os.environ["CLOUDTEST_HOME"]) / "auth.json"
    picked = json.loads(login.read_text())["tokens"].get("account_id") if login.exists() else None
    if picked is None:
        return False
    try:
        return picked not in [a["id"] for a in json.loads(call(os.environ["CLOUDTEST_LIST"], wait=1))["accounts"]]
    except OSError:
        return False

for line in sys.stdin:
    msg = json.loads(line)
    method, params, result = msg.get("method"), msg.get("params", {}), {}
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}, "authMethods": []}
    elif method == "session/new":
        if unlisted():
            why = {"details": "selected workspace missing from routing discovery"}
            send({"id": msg["id"], "error": {"code": -32603, "message": "Internal error", "data": why}})
            continue
        kept.write_text("s-1")
        how["cwd"], result = params["cwd"], {"sessionId": "s-1", "configOptions": options()}
        how["mcp"] = params["mcpServers"]
    elif method == "session/load":
        if kept.read_text() != params["sessionId"]:
            sys.exit("no such session")
        how.update(cwd=params["cwd"], loaded=True)
        result = {"configOptions": options()}
    elif method == "session/set_config_option":
        if not pick(params["configId"], params["value"]):
            send({"id": msg["id"], "error": {"code": -32602, "message": f"no such {params['configId']}"}})
            continue
        result = {"configOptions": options()}
    elif method == "session/prompt":
        word = params["prompt"][0]["text"].split()[0]
        with open(pathlib.Path.home() / "prompts", "a") as log:
            log.write(word + "\n")
        if word == "leave":
            sys.exit(0)
        if word == "hang":
            until("never")
        if word == "busy":
            for _ in range(3):
                call("busy", b"{}")
            until("open")
            call("hello", b"{}")
            until("end")
        if word in ("frail", "quits", "misset"):
            try:
                if (pathlib.Path.home() / "cut").exists():
                    raise ConnectionRefusedError(61, "Connection refused")
                call(word)
            except OSError as e:
                why = "invalid configuration: no such model" if word == "misset" else f"API Error: {e}"
                until(word)
                if word != "quits":
                    send({"id": msg["id"], "error": {"code": -32603, "message": why}})
                else:
                    chunk = {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": why}}
                    send({"method": "session/update", "params": {"sessionId": "s-1", "update": chunk}})
                    send({"id": msg["id"], "result": {"stopReason": "end_turn"}})
                (pathlib.Path.home() / "gave-up").touch()
                continue
        said = patient(word) if word == "patient" else call(word)
        text = said if word == "limit" else f"{said}\n{json.dumps(how)}"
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
        let mut unanswered = Vec::new();
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).to_lowercase();
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "));
            let length: usize = length.map_or(0, |n| n.parse().expect("a length"));
            stream.read_exact(&mut vec![0; length]).expect("the body");
            let token = head
                .lines()
                .find_map(|l| l.strip_prefix("authorization: bearer "));
            let token = token.unwrap_or("nothing");
            if head.starts_with("get /v1/late-list ") {
                unanswered.push(stream);
                continue;
            }
            let said = if head.starts_with("get /v1/limit ") && token == "tok-work" {
                "You've hit your limit · resets 3pm".to_owned()
            } else if head.starts_with("get /v1/list ") {
                r#"{"accounts": [{"id": "ws-real"}]}"#.to_owned()
            } else {
                format!("signed with {token}")
            };
            let (status, said) = if head.starts_with("post /v1/busy ") {
                let error = r#"{"error": {"code": 429, "status": "RESOURCE_EXHAUSTED", "message": "quota is out"}}"#;
                ("429 Too Many Requests", error.to_owned())
            } else {
                ("200 OK", said)
            };
            let size = said.len();
            write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-length: {size}\r\nconnection: close\r\n\r\n{said}"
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

const LOCALE: (&str, &str) = ("LANG", "en_US.UTF-8");

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env(LOCALE.0, LOCALE.1)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn real_git() -> &'static str {
    static AT: OnceLock<String> = OnceLock::new();
    AT.get_or_init(|| git_in(Path::new("/"), &["--exec-path"]) + "/git")
}

fn python() -> &'static str {
    static AT: OnceLock<String> = OnceLock::new();
    AT.get_or_init(|| {
        let past_its_launcher = "import os, sys
app = os.path.realpath(sys.base_prefix) + '/Resources/Python.app/Contents/MacOS/Python'
print(app if os.path.exists(app) else sys.executable, end='')";
        let out = Command::new("python3")
            .args(["-I", "-S", "-c", past_its_launcher])
            .output();
        String::from_utf8(out.expect("python3").stdout).expect("utf8")
    })
}

fn fake_provider(dir: &Path) -> PathBuf {
    let bin = dir.join("fake-provider.py");
    fs::write(&bin, format!("#!{} -IS\n{FAKE_PROVIDER}", python())).expect("write");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    bin
}

fn repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    fs::create_dir_all(&repo).expect("repo");
    git_in(&repo, &["init", "-q", "-b", "main"]);
    git_in(&repo, &["config", "user.name", "Tester"]);
    git_in(&repo, &["config", "user.email", "tester@example.com"]);
    git_in(&repo, &["config", "maintenance.auto", "false"]);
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
    root: &'a Path,
    answered: usize,
    polls: u32,
}

impl<'a> Pace<'a> {
    const STEPS: u32 = 4;
    const QUIET: u32 = 50;

    fn of(server: &'a Server, root: &'a Path) -> Self {
        Self {
            server,
            root,
            answered: 0,
            polls: 0,
        }
    }

    fn advance(&mut self) {
        let (answered, calls) = answered(self.root);
        if answered != self.answered || self.polls == Self::QUIET {
            (self.answered, self.polls) = (answered, 0);
        }
        let steps = if answered < calls { 1 } else { Self::STEPS };
        if self.polls < steps {
            self.server.1.advance(std::time::Duration::from_secs(5));
        }
        self.polls += 1;
    }
}

fn answered(root: &Path) -> (usize, usize) {
    let lines = |name: &str| fs::read_to_string(root.join(name)).unwrap_or_default();
    let ended = lines("answered.log").lines().count();
    let calls = lines("argv.log");
    let calls = calls.lines().map(serde_json::from_str::<Vec<String>>);
    let lasts = ["forward", "ssh"];
    let ends = |c: &Vec<String>| !lasts.iter().any(|l| c.iter().any(|a| a == l));
    (ended, calls.filter_map(Result::ok).filter(ends).count())
}

fn all_answered(root: &Path) {
    eventually("every call to the provider has ended", || {
        let (ended, calls) = answered(root);
        ended == calls
    });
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

fn cloud_lab(name: &str, enabled: bool, env: &[(&str, &str)]) -> (PathBuf, PathBuf, Server) {
    record_lab(name, enabled, env, ("", ""))
}

fn record_lab(
    name: &str,
    enabled: bool,
    env: &[(&str, &str)],
    (top, vm): (&str, &str),
) -> (PathBuf, PathBuf, Server) {
    let dir = temp_dir(name);
    let root = dir.join("provider-state");
    fs::create_dir_all(&root).expect("mkdir");
    let bin = fake_provider(&dir);
    let agent = dir.join("agent.py");
    fs::write(&agent, AGENT).expect("write the agent");
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).expect("chmod");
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
         {top}\n\
         [proxy]\n\
         upstream = \"http://127.0.0.1:{}\"\n\
         paths = [\"/v1/\"]\n\
         base_url_var = \"CLOUDTEST_URL\"\n\
         key_var = \"CLOUDTEST_KEY\"\n\
         auth = \"authorization: Bearer {{token}}\"\n\
         [proxy.vm]\n\
         cmd = [\"cloud-agent\"]\n\
         {vm}\n",
        upstream(),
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
         bin = \"{}\"\n",
        bin.display()
    );
    fs::write(Paths::in_dir(&dir).config, cfg).expect("write config");
    let root_s = root.to_string_lossy().into_owned();
    let agent = agent.to_string_lossy().into_owned();
    let vm = [
        ("FAKE_CLOUD_GIT", real_git()),
        ("FAKE_CLOUD_ROOT", root_s.as_str()),
        ("FAKE_CLOUD_AGENT", agent.as_str()),
        LOCALE,
    ];
    let env = [&vm, env].concat();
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
fn the_fake_provider_reads_a_program_that_fills_stderr_before_it_ends_stdout() {
    let dir = temp_dir("cloud-stderr");
    let bin = fake_provider(&dir);
    let root = dir.to_str().expect("utf8");
    let vm = serde_json::json!({"vms": {"vm": {"home": root, "programs": root}}});
    fs::write(dir.join("state.json"), vm.to_string()).expect("write");
    let script = "head -c 300000 /dev/zero | tr '\\0' e >&2; echo out";
    let out = run_timeout(
        &bin,
        ["exec", "vm", "--", "bash", "-lc", script],
        None,
        &[("FAKE_CLOUD_ROOT", root)],
        clock::PATIENCE,
    );
    let out = out.expect("both outputs were read");
    let told: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(told["exitCode"], 0);
    assert_eq!(told["stdout"], format!("out\n{}", "e".repeat(300_000)));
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
        fs::read_to_string(repo.join("vm_out.txt")).is_ok_and(|text| text == "synced\n")
    });

    assert_eq!(info["cloud"]["ended"], Value::Null);
    let killed = json_of(&dir, &["kill", "--json", "cg"]);
    let all = serde_json::json!({
        "machine": info["cloud"]["name"],
        "deleted": true,
        "commit": git_in(&vm_repo, &["rev-parse", "HEAD"]),
        "branch": "at",
        "unsaved_lost": false,
    });
    assert_eq!(killed["cloud"]["ended"], all, "{killed}");
    let listed = json_of(&dir, &["ls", "--json"]);
    assert_eq!(listed[0]["cloud"]["ended"], all, "{listed}");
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
    let bin = fake_provider(&dir);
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
fn a_killed_lane_s_commits_survive_errors_and_a_dirty_worktree() {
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
    let ledger = dir.join("cloud/machines.json");
    for broken in [&Paths::in_dir(&dir).config, &ledger] {
        let was = fs::read_to_string(broken).expect("read");
        fs::write(broken, "[broken").expect("broken");
        let killed = json_of(&dir, &["kill", "--json", "cd"]);
        fs::write(broken, was).expect("whole again");
        assert_eq!(killed["reported"]["state"], "error", "{killed}");
        let vm = &killed["cloud"]["name"];
        let unknown = serde_json::json!({"machine": vm, "deleted": false});
        assert_eq!(killed["cloud"]["ended"], unknown, "never fine: {killed}");
        assert_eq!(cloud_vm_count(&root), 1);
    }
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
    let ended = &killed["cloud"]["ended"];
    assert_eq!(
        (&ended["branch"], &ended["kept"]),
        (&"lacks".into(), &kept.as_str().into())
    );
    assert_eq!(cloud_vm_count(&root), 0);
    assert_eq!(git_in(&repo, &["show", &format!("{kept}:b.txt")]), "two");
    let mine = fs::read_to_string(repo.join("a.txt")).expect("read");
    assert_eq!(mine, "mine\n");
    fs::write(&ledger, "[broken").expect("broken");
    let removed = json_of(&dir, &["rm", "--json", "cd"]);
    assert_eq!(&removed["cloud"]["ended"], ended, "what is known stays");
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
    let effortless = "id = \"effortless\"\n[capabilities]\neffort = false\n";
    let providers = Paths::in_dir(&dir).providers();
    fs::write(providers.join("effortless.toml"), effortless).expect("write provider");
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
    let none = ["run", "--acp", "effortless", "--effort", "low", "--cloud"];
    let (refused, _) = run_cli(&dir, &none, false);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("effortless takes no effort low"), "{said}");
    assert!(!root.join("fake-vm-2").exists(), "a refused run made a VM");
    assert_eq!(live_keys(&dir).len(), 1);
    turn(&dir, taken, "hello");
    run_cli(&dir, &["kill", taken], true);
}

#[test]
fn a_run_that_needs_an_unlisted_repo_is_refused_though_it_may_fall_back() {
    let (dir, root, _server) = setup_cloud_lab("cloud-shared", true, false);
    let engine = dir.join("engine.git");
    fs::rename(repo(&dir), &engine).expect("moved");
    let engine = fs::canonicalize(engine).expect("a real path");
    let sha = git_in(&engine, &["rev-parse", "HEAD"]);
    let app = repo(&dir);
    let lock = format!(
        "[[package]]\nname = \"engine\"\nsource = \"git+ssh://my-host{}#{sha}\"\n",
        engine.display()
    );
    fs::write(app.join("Cargo.lock"), lock).expect("write");
    git_in(&app, &["add", "Cargo.lock"]);
    git_in(&app, &["commit", "-q", "-m", "lock"]);
    let app = app.to_str().expect("utf8");
    let mut run = vec!["run", "--json", "--cwd", app, "--acp", "cloudtest"];
    run.extend(["--cloud", "--fallback-local", "--account", "work"]);
    let (refused, _) = run_cli(&dir, &run, false);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && said.contains(engine.to_str().expect("utf8")),
        "{said}"
    );
    assert!(said.contains("[cloud] shared_repos"), "{said}");
    assert_eq!(cloud_vm_count(&root), 0);
    let config = Paths::in_dir(&dir).config;
    let was = fs::read_to_string(&config).expect("config");
    let listed = format!("{was}shared_repos = [\"{}\"]\n", engine.display());
    fs::write(&config, listed).expect("write config");
    let (_, info) = run_cli(&dir, &run, true);
    let info: Value = serde_json::from_str(&info).expect("json");
    assert_eq!(info["cloud"]["place"], "cloud");
    assert!(root.join("fake-vm-1/.shed-repos/0.git").is_dir());
    run_cli(
        &dir,
        &["kill", info["name"].as_str().expect("a name")],
        true,
    );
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
        info(&dir, "nt")["flow"]["state"] == "gone"
    });
    let ended = json_of(&dir, &["get", "--json", "nt"]);
    let note = ended["reported"]["note"].as_str().unwrap_or_default();
    assert!(note.contains("no route to the sandbox"), "{ended}");
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    assert!(argv.contains("forward") && !argv.contains("kill -KILL"));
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
    gated_at(name, "FAKE_CLOUD_GATE")
}

fn gated_at(name: &str, what: &str) -> (PathBuf, PathBuf, Server, PathBuf) {
    let gate = temp_dir(&format!("{name}-gate")).join("open");
    let env = [(what, gate.to_str().expect("utf8"))];
    let (dir, root, server) = cloud_lab(name, true, &env);
    (dir, root, server, gate)
}

fn started(dir: &Path, more: &[&str]) -> std::sync::mpsc::Receiver<Output> {
    started_as(dir, "same.run", more)
}

fn started_as(dir: &Path, id: &str, more: &[&str]) -> std::sync::mpsc::Receiver<Output> {
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let on = ["run", "--json", "--id", id, "--acp", "cloudtest"];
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
fn a_run_holds_its_name_and_id_while_its_vm_starts() {
    let (dir, root, _server, gate) = gated_lab("cloud-held");
    let due = clock::unix_now() + 3;
    let next = format!("{due:x}0001");
    let first = started_as(&dir, &next, &[&ON_VM[..], &["--name", "one"]].concat());
    eventually("the VM is asked for", || {
        gate.with_extension("asked").exists()
    });
    let work = dir.join("work");
    let held = |out: &Output| {
        let said = String::from_utf8_lossy(&out.stderr);
        let why = format!("one is preparing its cloud machine (run {next})");
        assert!(!out.status.success() && said.contains(&why), "{out:?}");
    };
    let other = ["--name", "one", "--id", "other", "--account", "work"];
    held(&run_lane(&dir, &work, "scratch", &other, false));
    for local in [
        ["--id", &next, "--label", "k=v"],
        ["--id", &next, "--name", "two"],
        ["--id", "other", "--name", "one"],
    ] {
        held(
            &run_cli(
                &dir,
                &[&["run"][..], &local, &["--", "true"]].concat(),
                false,
            )
            .0,
        );
    }
    eventually("the id is the next one", || clock::unix_now() >= due);
    let host = json_of(&dir, &["run", "--json", "--", "true"]);
    assert_ne!(host["id"], next.as_str());
    fs::write(&gate, "").expect("opened");
    let info = answer(&first);
    assert_eq!(info["cloud"]["place"], "cloud", "{info}");
    assert_eq!(
        (&info["name"], &info["id"]),
        (&"one".into(), &next.as_str().into())
    );
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (1, 1));
    assert!(!root.join("fake-vm-2").exists());
    run_cli(&dir, &["kill", "one"], true);
    all_answered(&root);
}

#[test]
fn a_kill_that_waits_for_its_vm_says_nothing_of_the_lane_that_replaced_it() {
    let (dir, root, _server, gate) = gated_at("cloud-replaced", "FAKE_CLOUD_DELETE_GATE");
    let run = |id| {
        started_as(
            &dir,
            id,
            &[&ON_VM[..], &["--name", "one", "--replace"]].concat(),
        )
    };
    let first = answer(&run("first"));
    let mut kill = Shed::new(crate::SHED);
    kill.arg("--dir").arg(&dir).args(["kill", "--json", "one"]);
    let killed = kill.started();
    eventually("the VM is being deleted", || {
        gate.with_extension("asked").exists()
    });
    let second = answer(&run("second"));
    fs::write(&gate, "").expect("opened");
    let killed = answer(&killed);
    let vm = &first["cloud"]["name"];
    assert_eq!(
        (&killed["id"], &killed["cloud"]["name"]),
        (&"first".into(), vm)
    );
    let ended = serde_json::json!({"machine": vm, "deleted": true});
    assert_eq!(killed["cloud"]["ended"], ended, "{killed}");
    let now = info(&dir, "one");
    assert_eq!(now["id"], "second");
    assert_eq!(now["cloud"], second["cloud"], "{now}");
    assert!(now["cloud"]["ended"].is_null(), "{now}");
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (1, 1));
    turn(&dir, "one", "hello");
    run_cli(&dir, &["kill", "one"], true);
    all_answered(&root);
}

#[test]
fn a_vm_whose_run_can_no_longer_start_is_ended_and_its_name_is_free() {
    let (dir, root, _server, gate) = gated_lab("cloud-orphan");
    run_cli(&dir, &["run", "--name", "up", "--", "sleep", "600"], true);
    let first = started(
        &dir,
        &[&ON_VM[..], &["--name", "one", "--parent", "up"]].concat(),
    );
    eventually("the VM is asked for", || {
        gate.with_extension("asked").exists()
    });
    run_cli(&dir, &["kill", "up"], true);
    fs::write(&gate, "").expect("opened");
    let out = first.recv_timeout(clock::PATIENCE).expect("an answer");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("parent up is not running"), "{out:?}");
    assert!(root.join("fake-vm-1").exists());
    assert_eq!((cloud_vm_count(&root), live_keys(&dir).len()), (0, 0));
    run_cli(&dir, &["run", "--name", "one", "--", "true"], true);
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
    server.1.jump(std::time::Duration::from_secs(61));
    let mut pace = Pace::of(&server, &root);
    for (lane, why) in [("ct", kept.as_str()), ("cs", "reached ttl_mins")] {
        eventually("the lane ends and says why", || {
            pace.advance();
            let ended = info(&dir, lane);
            let note = ended["reported"]["note"].as_str().unwrap_or_default();
            ["exited", "gone"].contains(&ended["flow"]["state"].as_str().unwrap_or_default())
                && note.contains(why)
        });
    }
    eventually("no VM and no key is left", || {
        (cloud_vm_count(&root), live_keys(&dir).len()) == (0, 0)
    });
    assert_eq!(git_in(&repo, &["show", &format!("{kept}:b.txt")]), "two");
}

fn on_scratch(dir: &Path, name: &str, more: &[&str], expect_ok: bool) -> Output {
    let cwd = dir.join("work");
    fs::create_dir_all(&cwd).expect("mkdir");
    let on = ["--name", name, "--account", "work"];
    run_lane(dir, &cwd, "scratch", &[&on, more].concat(), expect_ok)
}

fn how(said: &str) -> Value {
    serde_json::from_str(said.lines().last().expect("a last line")).expect("JSON")
}

fn info(dir: &Path, name: &str) -> Value {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let name = serde_json::json!({ "name": name });
    client.call(Method::Get, &name).expect("get")
}

fn note(dir: &Path, name: &str) -> String {
    let info = info(dir, name);
    let note = info["reported"]["note"].as_str();
    note.unwrap_or_default().to_owned()
}

#[test]
fn bug_910_two_lanes_start_when_the_provider_reads_the_tunnel_s_ports_the_other_way_round() {
    let swapped = [("FAKE_CLOUD_SWAPPED", "1")];
    let (dir, root, _server) = cloud_lab("cloud-swapped", true, &swapped);
    for name in ["one", "two"] {
        on_scratch(&dir, name, &[], true);
    }
    for name in ["one", "two"] {
        assert!(turn(&dir, name, "hello").contains("signed with tok-work"));
    }
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    let calls = argv
        .lines()
        .map(|l| serde_json::from_str::<Vec<String>>(l).expect("argv"));
    let ports: std::collections::BTreeSet<String> = calls
        .filter(|c| c.iter().any(|a| a == "forward"))
        .map(|c| c.last().expect("a port").clone())
        .collect();
    assert_eq!(ports.len(), 2, "each lane has its own port: {ports:?}");
    for name in ["one", "two"] {
        run_cli(&dir, &["kill", name], true);
    }
}

#[test]
fn bug_910_a_vm_without_the_agent_s_program_ends_the_lane_with_its_name() {
    let (dir, root, _server) = cloud_lab("cloud-no-agent", true, &[("FAKE_CLOUD_AGENT", "")]);
    on_scratch(&dir, "na", &[], true);
    eventually("the lane gives up", || {
        info(&dir, "na")["flow"]["state"] == "gone"
    });
    let why = note(&dir, "na");
    assert!(why.contains("has no `cloud-agent`"), "{why}");
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    assert!(!argv.contains("\"forward\""), "it waited for a tunnel");
    assert_eq!(cloud_vm_count(&root), 0);
}

#[test]
fn bug_910_the_picks_and_no_other_variable_of_the_host_reach_the_vm() {
    let model = ("model_env = \"CLOUDTEST_MODEL\"", "");
    let host = [("HOST_ONLY", "1")];
    let (dir, _root, _server) = record_lab("cloud-picks", true, &host, model);
    let picks = ["--model", "it's smart", "--effort", "low"];
    let more = [&picks[..], &["--env", "RUN_ONLY=1"]].concat();
    on_scratch(&dir, "cp", &more, true);
    let first = how(&turn(&dir, "cp", "hello"));
    let set = serde_json::json!({"name": "cp", "effort": "high", "confirm": true});
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let set: Value = client.call(Method::Set, &set).expect("set");
    assert_eq!(set, "restarted");
    let again = how(&turn(&dir, "cp", "hello"));
    for (seen, effort, loaded) in [(&first, "low", false), (&again, "high", true)] {
        assert_eq!(seen["model"], "it's smart", "{seen}");
        assert_eq!(seen["args"], serde_json::json!(["--effort", effort]));
        assert_eq!(seen["loaded"], loaded);
        let mut on_host: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
        on_host.extend(["HOST_ONLY", "RUN_ONLY", "FAKE_CLOUD_ROOT", "SHED"].map(str::to_owned));
        let shell = ["HOME", "PATH", "PWD", "OLDPWD", "SHLVL", "_", "LC_CTYPE"];
        on_host.retain(|k| !shell.contains(&k.as_str()) && !k.starts_with("__CF"));
        let on_vm = seen["env"].as_array().expect("names").iter();
        let leaked: Vec<_> = on_vm.filter(|k| on_host.iter().any(|h| *k == h)).collect();
        assert!(leaked.is_empty(), "{leaked:?}");
    }
    run_cli(&dir, &["kill", "cp"], true);
}

#[test]
fn a_model_the_session_sets_is_set_on_the_vm_again_after_a_restart() {
    let vm = ("", "env = { CLOUDTEST_OPTIONS = \"1\" }");
    let (dir, root, _server) = record_lab("cloud-session-pick", true, &[], vm);
    on_scratch(&dir, "sp", &["--model", "smart", "--effort", "low"], true);
    assert_eq!(how(&turn(&dir, "sp", "hello"))["model"], "smart");
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let set = serde_json::json!({"name": "sp", "effort": "high", "confirm": true});
    let set: Value = client.call(Method::Set, &set).expect("set");
    assert_eq!(set, "restarted");
    let again = how(&turn(&dir, "sp", "hello"));
    assert_eq!(
        (&again["model"], &again["loaded"]),
        (&"smart".into(), &true.into())
    );

    run_cli(&dir, &["account", "use", "cloudtest", "work"], true);
    for account in ["work", "auto"] {
        let more = ["--model", "unheard-of", "--account", account];
        let cwd = dir.join("work");
        let refused = run_lane(&dir, &cwd, "scratch", &more, false);
        let said = String::from_utf8_lossy(&refused.stderr);
        assert!(
            said.contains("lists no model unheard-of"),
            "{account}: {said}"
        );
    }
    assert!(!root.join("fake-vm-2").exists(), "a refused pick made a VM");
    run_cli(&dir, &["kill", "sp"], true);
}

#[test]
fn an_effort_the_vm_s_agent_takes_from_its_session_never_becomes_an_argument() {
    let vm = ("", "session_effort = true");
    let (dir, root, _server) = record_lab("cloud-session-effort", true, &[], vm);
    on_scratch(&dir, "se", &["--effort", "high"], true);
    eventually("the lane gives up", || {
        info(&dir, "se")["flow"]["state"] == "gone"
    });
    let why = note(&dir, "se");
    assert!(why.contains("offers no effort option to set high"), "{why}");
    assert_eq!(cloud_vm_count(&root), 0);
}

#[test]
fn a_lane_whose_calls_keep_getting_429_says_so_until_one_goes_through() {
    let (dir, root, _server) = setup_cloud_lab("cloud-429", true, false);
    on_scratch(&dir, "cb", &[], true);
    run_cli(&dir, &["send", "cb", "busy"], true);
    let state = || info(&dir, "cb")["reported"]["state"].clone();
    eventually("the lane says why it waits", || {
        note(&dir, "cb").contains("429 Too Many Requests RESOURCE_EXHAUSTED quota is out")
    });
    assert_eq!(state(), "working");
    let home = root.join("fake-vm-1");
    fs::write(home.join("open"), "").expect("opened");
    eventually("the note goes", || note(&dir, "cb").is_empty());
    assert_eq!(state(), "working");
    fs::write(home.join("end"), "").expect("ended");
    eventually("the turn ends", || state() == "done");
    run_cli(&dir, &["kill", "cb"], true);
}

fn vm_commit(vm_repo: &Path, file: &str) -> String {
    fs::write(vm_repo.join(file), "from the vm\n").expect("vm write");
    git_in(vm_repo, &["add", file]);
    git_in(vm_repo, &["commit", "-q", "-m", file]);
    let head = git_in(vm_repo, &["rev-parse", "HEAD"]);
    format!("refs/shed-cloud/{head}")
}

fn merge_between_syncs(repo: &Path, commit: &str) {
    let one_sync_at_a_time = fs::File::open(repo).expect("the worktree");
    one_sync_at_a_time.lock().expect("no sync runs");
    git_in(repo, &["merge", "-q", "--no-edit", commit]);
}

#[test]
fn bug_917_a_lane_reports_the_ref_its_commit_is_kept_in_until_the_branch_has_it() {
    let (dir, root, server) = setup_cloud_lab("cloud-kept", true, false);
    let repo = repo(&dir);
    let state = |lane: &str| info(&dir, lane)["reported"]["state"].clone();
    for lane in ["one", "two"] {
        let on = ["--name", lane, "--account", "work"];
        run_lane(&dir, &repo, "git", &on, true);
    }
    let vm = |n: u32| root.join(format!("fake-vm-{n}"));
    vm_commit(&vm(1).join("repo"), "one.txt");
    let kept = vm_commit(&vm(2).join("repo"), "two.txt");
    turn(&dir, "one", "hello");
    eventually("the first commit lands", || repo.join("one.txt").is_file());
    turn(&dir, "two", "hello");
    eventually("the second lane names the kept ref", || {
        let said = note(&dir, "two");
        said.starts_with("end_turn; cloud sync: ") && said.contains(&kept)
    });
    assert_eq!(state("two"), "done");
    assert_eq!(note(&dir, "one"), "end_turn");

    let quota = "quota is out";
    let busy = || {
        run_cli(&dir, &["send", "two", "busy"], true);
        eventually("the refusal comes first, the kept ref after it", || {
            let said = note(&dir, "two");
            (said.find(quota), said.find(&kept)) > (Some(0), Some(0))
                && said.find(quota) < said.find(&kept)
        });
        assert_eq!(state("two"), "working");
    };
    let (open, end) = (vm(2).join("open"), vm(2).join("end"));
    busy();
    fs::write(&open, "").expect("opened");
    eventually("only the refusal goes", || {
        let said = note(&dir, "two");
        said.starts_with("cloud sync: ") && said.contains(&kept)
    });
    assert_eq!(state("two"), "working");
    fs::write(&end, "").expect("ended");
    eventually("the turn ends", || state("two") == "done");
    assert!(note(&dir, "two").contains(&kept), "{}", note(&dir, "two"));

    for file in [&open, &end] {
        fs::remove_file(file).expect("closed");
    }
    busy();
    merge_between_syncs(&repo, &kept);
    server.1.jump(std::time::Duration::from_mins(5));
    eventually("only the kept ref goes", || {
        let said = note(&dir, "two");
        said.contains(quota) && !said.contains(&kept)
    });
    for file in [&open, &end] {
        fs::write(file, "").expect("opened");
    }
    eventually("the turn ends as any other", || {
        note(&dir, "two") == "end_turn"
    });

    let kept = vm_commit(&vm(1).join("repo"), "more.txt");
    turn(&dir, "one", "hello");
    eventually("the first lane's next commit is kept", || {
        note(&dir, "one").contains(&kept)
    });
    merge_between_syncs(&repo, &kept);
    let killed = json_of(&dir, &["kill", "--json", "one"]);
    assert_eq!(killed["reported"]["note"], "end_turn", "{killed}");
    let ended = &killed["cloud"]["ended"];
    assert_eq!(ended["branch"], "past", "{ended}");
    assert_eq!(ended["kept"], Value::Null, "{ended}");
    assert_eq!(git_in(&repo, &["for-each-ref", "refs/shed-cloud/"]), "");
    run_cli(&dir, &["kill", "two"], true);
}

#[test]
fn a_lane_closed_after_its_commits_landed_names_only_the_ref_of_its_uncommitted_changes() {
    let (dir, root, _server) = setup_cloud_lab("cloud-landed", true, false);
    let repo = repo(&dir);
    for (n, lane) in [(1, "killed"), (2, "left")] {
        let on = ["--name", lane, "--account", "work"];
        run_lane(&dir, &repo, "git", &on, true);
        let vm_repo = root.join(format!("fake-vm-{n}/repo"));
        let (file, draft) = (format!("{lane}.txt"), vm_repo.join("draft.txt"));
        let kept = vm_commit(&vm_repo, &file);
        fs::write(repo.join(&file), "mine\n").expect("in the way");
        turn(&dir, lane, "hello");
        eventually("the commit is kept", || note(&dir, lane).contains(&kept));
        fs::remove_file(repo.join(&file)).expect("out of the way");
        fs::write(&draft, "draft\n").expect("a draft");
        if lane == "killed" {
            run_cli(&dir, &["kill", lane], true);
        } else {
            run_cli(&dir, &["send", lane, "leave"], true);
        }
        let mark = "its uncommitted changes are kept at ";
        eventually("the lane names the ref of its draft", || {
            note(&dir, lane).contains(mark)
        });
        let said = note(&dir, lane);
        assert!(!said.contains(&kept), "{lane}: {said}");
        let mut ended = Value::Null;
        eventually("the lane is over", || {
            ended = json_of(&dir, &["get", "--json", lane])["cloud"]["ended"].clone();
            ended["deleted"] == true
        });
        assert_eq!(ended["branch"], "at", "{lane}: {ended}");
        assert_eq!(ended["unsaved_lost"], false, "{lane}: {ended}");
        let (_, unsaved) = said.split_once(mark).expect("a ref");
        assert!(repo.join(&file).is_file(), "{lane}: the commit landed");
        assert!(!repo.join("draft.txt").exists(), "{lane}: off the branch");
        let kept_draft = git_in(&repo, &["show", &format!("{unsaved}:draft.txt")]);
        assert_eq!(kept_draft, "draft");
        let refs = ["for-each-ref", "--format=%(refname)", "refs/shed-cloud/"];
        assert_eq!(git_in(&repo, &refs), unsaved);
        git_in(&repo, &["update-ref", "-d", unsaved]);
    }
    assert_eq!(cloud_vm_count(&root), 0);
}

fn restarted_by_a_cancel(dir: &Path, server: &Server, name: &str) -> Value {
    run_cli(dir, &["send", name, "hang"], true);
    run_cli(dir, &["cancel", name], true);
    eventually("the hung turn is cancelled", || {
        server.1.advance(std::time::Duration::from_secs(5));
        info(dir, name)["reported"]["state"] != "working"
    });
    let again = how(&turn(dir, name, "hello"));
    assert_eq!(again["loaded"], true, "{again}");
    again
}

#[test]
fn a_restart_sets_only_the_picks_the_agent_took_and_outlives_one_it_dropped() {
    let vm = "session_effort = true\nenv = { CLOUDTEST_OPTIONS = \"effort\" }";
    let (dir, root, server) = record_lab("cloud-repick", true, &[], ("", vm));
    on_scratch(&dir, "rp", &["--model", "smart", "--effort", "high"], true);
    let runs = |seen: &Value| (seen["model"].clone(), seen["effort"].clone());
    let smart = ("smart".into(), "high".into());
    assert_eq!(runs(&how(&turn(&dir, "rp", "hello"))), smart);

    let shown = |what: &str, secs: &str, ok: bool| {
        run_cli(
            &dir,
            &["wait", "rp", "--output", what, "--timeout", secs],
            ok,
        )
        .0
    };
    let model = || json_of(&dir, &["get", "--json", "rp"])["session"]["model"].clone();
    run_cli(&dir, &["model", "rp", "typo"], true);
    shown("no such model", "20", true);
    assert_eq!(runs(&restarted_by_a_cancel(&dir, &server, "rp")), smart);

    run_cli(&dir, &["model", "rp", "plain"], true);
    eventually("the agent takes the model", || model() == "plain");
    let plain = ("plain".into(), Value::Null);
    assert_eq!(runs(&restarted_by_a_cancel(&dir, &server, "rp")), plain);
    let told = shown("goes on without", "1", false);
    assert!(!told.status.success(), "{told:?}");

    run_cli(&dir, &["model", "rp", "smart"], true);
    eventually("the agent takes the model back", || model() == "smart");
    let set = serde_json::json!({"name": "rp", "effort": "high"});
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let set: Value = client.call(Method::Set, &set).expect("set");
    assert_eq!(set, "live");
    assert_eq!(runs(&restarted_by_a_cancel(&dir, &server, "rp")), smart);

    fs::write(root.join("fake-vm-1/retired"), "").expect("retired");
    assert_eq!(runs(&restarted_by_a_cancel(&dir, &server, "rp")), plain);
    for what in ["model", "effort"] {
        shown(&format!("goes on without its {what} pick"), "20", true);
    }
    assert_eq!(cloud_vm_count(&root), 1);
    run_cli(&dir, &["kill", "rp"], true);
}

fn signed_in_lab(name: &str, list: &str, account_id: Option<&str>) -> (PathBuf, PathBuf, Server) {
    let catalog = Catalog::built_in();
    let codex = catalog.by_agent("codex").expect("the codex record");
    let vm = codex.proxy.as_ref().and_then(|p| p.vm.as_ref());
    let mut login: Value = vm.expect("a vm").files["auth.json"].parse().expect("JSON");
    if let Some(id) = account_id {
        login["tokens"]["account_id"] = id.into();
    }
    let vm = format!("env = {{ CLOUDTEST_LIST = \"{list}\" }}\nfiles.\"auth.json\" = '{login}'");
    record_lab(name, true, &[], ("", &vm))
}

#[test]
fn bug_916_the_shipped_login_starts_a_lane_when_the_workspace_list_lacks_it_and_when_it_is_late() {
    for list in ["list", "late-list"] {
        let (dir, _root, _server) = signed_in_lab(&format!("cloud-{list}"), list, None);
        on_scratch(&dir, "ws", &[], true);
        let said = turn(&dir, "ws", "hello");
        assert!(said.contains("signed with tok-work"), "{list}: {said}");
        run_cli(&dir, &["kill", "ws"], true);
    }
}

#[test]
fn a_login_that_names_an_unlisted_workspace_ends_the_lane_with_that_reason() {
    let (dir, root, _server) = signed_in_lab("cloud-unlisted", "list", Some("ws-dummy"));
    on_scratch(&dir, "ul", &[], true);
    eventually("the lane gives up", || {
        info(&dir, "ul")["flow"]["state"] == "gone"
    });
    let why = note(&dir, "ul");
    assert!(
        why.contains("selected workspace missing from routing discovery"),
        "{why}"
    );
    assert_eq!(cloud_vm_count(&root), 0);
}

fn prepared_by(dir: &Path, repo: &Path, text: &str) {
    let script = dir.join("setup.sh");
    fs::write(&script, text).expect("write the script");
    let config = Paths::in_dir(dir).config;
    let was = fs::read_to_string(&config).expect("config");
    let was = was.split("[[cloud.setup]]").next().expect("the start");
    let (repo, script) = (repo.display(), script.display());
    let entry = format!("[[cloud.setup]]\nrepo = \"{repo}\"\nscript = \"{script}\"\n");
    fs::write(&config, format!("{was}{entry}")).expect("write config");
}

#[test]
fn a_lane_is_listed_while_its_setup_script_runs_and_then_works_as_any_other() {
    let (dir, root, _server) = setup_cloud_lab("cloud-setup", true, false);
    let repo = repo(&dir);
    let gate = dir.join("open");
    let wait = format!(
        "env > ~/variables\ntouch ~/prepared\nuntil [ -e '{}' ]; do sleep 0.02; done\n",
        gate.display()
    );
    prepared_by(&dir, &repo, &wait);
    let mut run = Shed::new(crate::SHED);
    run.arg("--dir").arg(&dir).args(["run", "--json", "--cwd"]);
    run.arg(&repo).args(["--acp", "cloudtest", "--cloud"]);
    run.args(["--account", "work", "--id", "setup.run", "--label", "k=v"]);
    let first = run.started();
    let home = root.join("fake-vm-1");
    eventually("the script runs", || home.join("prepared").exists());
    let shown = json_of(&dir, &["get", "--json", "t1"]);
    assert_eq!(shown["flow"]["state"], "starting", "{shown}");
    let note = shown["reported"]["note"].as_str().unwrap_or_default();
    assert!(note.starts_with("preparing its cloud machine"), "{shown}");
    assert_eq!(shown["cloud"]["place"], "cloud", "{shown}");
    let listed = |label: &str| json_of(&dir, &["ls", "--json", "--label", label]);
    assert_eq!(listed("k=v"), Value::Array(vec![shown.clone()]));
    assert_eq!(listed("k=other"), Value::Array(Vec::new()));
    let (_, table) = run_cli(&dir, &["ls"], true);
    let row = table.lines().nth(1).unwrap_or_default();
    assert!(row.starts_with("t1    starting "), "{table}");
    assert!(row.ends_with(&format!("({note})")), "{table}");
    for same in [["--name", "t1"], ["--id", "setup.run"]] {
        let local = [&["run"][..], &same, &["--", "true"]].concat();
        let (taken, _) = run_cli(&dir, &local, false);
        let said = String::from_utf8_lossy(&taken.stderr);
        assert!(said.contains("t1 is preparing its cloud machine"), "{said}");
    }
    let next = json_of(&dir, &["run", "--json", "--", "true"]);
    assert_eq!(next["name"], "t2");

    let variables = fs::read_to_string(home.join("variables")).expect("read");
    for secret in ["shk-", "tok-", "CLOUDTEST_", "FAKE_CLOUD_"] {
        assert!(!variables.contains(secret), "{variables}");
    }
    fs::write(&gate, "").expect("opened");
    let info = answer(&first);
    for same in ["name", "id", "labels"] {
        assert_eq!(info[same], shown[same]);
    }
    assert_eq!(info["cloud"]["name"], shown["cloud"]["name"]);
    let ran = turn(&dir, "t1", "hello");
    assert!(ran.contains("signed with tok-work"), "{ran}");
    let vm_repo = home.join("repo");
    vm_commit(&vm_repo, "vm.txt");
    run_cli(&dir, &["kill", "t1"], true);
    assert!(repo.join("vm.txt").exists(), "its commit came back");
    assert_eq!(cloud_vm_count(&root), 0);
    assert_eq!(listed("k=v").as_array().map(Vec::len), Some(1));
}

#[test]
fn a_failed_setup_ends_the_run_with_its_last_lines_or_moves_it_to_the_host() {
    let fake_acp = crate::python_agent();
    let (dir, root, _server) = setup_cloud_lab("cloud-setup-bad", true, false);
    let repo = repo(&dir);
    let gate = dir.join("open");
    let wait = format!("until [ -e '{}' ]; do sleep 0.02; done", gate.display());
    let fails = format!("touch ~/prepared\n{wait}\necho no such package >&2\nexit 7\n");
    prepared_by(&dir, &repo, &fails);
    let once_read = "echo old-output; read _";
    let old = [
        "run", "--json", "--name", "bad", "--", "sh", "-c", once_read,
    ];
    let old = json_of(&dir, &old)["id"].clone();
    eventually("its output is read", || {
        run_cli(&dir, &["read", "bad"], true)
            .1
            .contains("old-output")
    });
    run_cli(&dir, &["keys", "bad", "Enter"], true);
    run_cli(&dir, &["wait", "bad", "--until", "done"], false);
    let on = ["--name", "bad", "--account", "work", "--replace"];
    let (shown, asked, refused) = std::thread::scope(|s| {
        let run = s.spawn(|| run_lane(&dir, &repo, "git", &on, false));
        eventually("the script runs", || {
            root.join("fake-vm-1/prepared").exists()
        });
        let shown = run_cli(&dir, &["get", "--json", "bad"], false).1;
        let asked = ["read", "kill", "rm"].map(|call| run_cli(&dir, &[call, "bad"], false).0);
        fs::write(&gate, "").expect("opened");
        (shown, asked, run.join().expect("the run"))
    });
    let shown: Value = serde_json::from_str(&shown).expect("JSON");
    assert_eq!(shown["flow"]["state"], "starting", "{shown}");
    for out in asked {
        let said = String::from_utf8_lossy(&out.stderr);
        let why = "bad is preparing its cloud machine";
        assert!(!out.status.success() && said.contains(why), "{out:?}");
    }
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("exited 7: no such package"), "{said}");
    assert!(!refused.status.success() && root.join("fake-vm-1").exists());
    assert_eq!(cloud_vm_count(&root), 0);
    assert_eq!(json_of(&dir, &["get", "--json", "bad"])["id"], old);
    let (_, kept) = run_cli(&dir, &["read", "bad"], true);
    assert!(kept.contains("old-output"), "{kept}");

    let cwd = repo.to_str().expect("utf8");
    let mut run = vec!["run", "--json", "--cwd", cwd, "--acp", "cloudtest"];
    run.extend(["--cloud", "--fallback-local", "--account", "work"]);
    run.extend(["--name", "bad", "--replace"]);
    run.extend(["--", "python3", fake_acp.to_str().expect("utf8")]);
    let info = json_of(&dir, &run);
    assert_eq!(info["cloud"]["place"], "host", "{info}");
    assert_eq!(cloud_vm_count(&root), 0);
    run_cli(
        &dir,
        &["kill", info["name"].as_str().expect("a name")],
        true,
    );

    let inside = repo.join("setup.sh");
    fs::write(&inside, "true\n").expect("write");
    let config = Paths::in_dir(&dir).config;
    let was = fs::read_to_string(&config).expect("config");
    let outside = dir.join("setup.sh").display().to_string();
    fs::write(
        &config,
        was.replace(&outside, &inside.display().to_string()),
    )
    .expect("config");
    let refused = |why: &str| {
        let (refused, _) = run_cli(&dir, &run, false);
        let said = String::from_utf8_lossy(&refused.stderr);
        assert!(!refused.status.success() && said.contains(why), "{said}");
    };
    refused("its own repository");
    fs::write(&config, was).expect("config");
    git_in(&repo, &["config", "worktree.guessRemote", "neither"]);
    refused("git worktree failed");
    fs::write(repo.join(".git/HEAD"), "damaged\n").expect("write");
    refused("git rev-parse failed");
    assert!(!root.join("fake-vm-3").exists());
}

struct Broken<'a> {
    dir: &'a Path,
    root: &'a Path,
    pace: Pace<'a>,
}

impl<'a> Broken<'a> {
    fn lane(dir: &'a Path, root: &'a Path, server: &'a Server) -> Self {
        on_scratch(dir, "tl", &[], true);
        turn(dir, "tl", "hello");
        let pace = Pace::of(server, root);
        Self { dir, root, pace }
    }

    fn signal(&self, signal: rustix::process::Signal) {
        let pid = fs::read_to_string(self.root.join("forward.pid")).expect("a pid");
        let pid = rustix::process::Pid::from_raw(pid.parse().expect("a number"));
        rustix::process::kill_process(pid.expect("a pid"), signal).expect("signalled");
    }

    fn set(&self, what: &str, on: bool) {
        let at = self.root.join(what);
        if on {
            fs::write(at, "").expect("written");
        } else {
            fs::remove_file(at).expect("removed");
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        let mut lane = Value::Null;
        eventually(what, || {
            self.pace.advance();
            lane = info(self.dir, "tl");
            done(&lane)
        });
        lane
    }

    fn noted(&mut self, note: &'static str) {
        self.until(note, |lane| {
            lane["reported"]["note"].as_str().unwrap_or_default() == note
        });
    }

    fn prompts(&self) -> Vec<String> {
        let log = fs::read_to_string(self.root.join("fake-vm-1/prompts"));
        let log = log.expect("the agent's prompts");
        log.lines().map(str::to_owned).collect()
    }

    fn done(&mut self) {
        let lane = self.until("the turn ends", |lane| {
            lane["reported"]["state"] != "working"
        });
        assert_eq!(lane["reported"]["state"], "done", "{lane}");
    }

    fn told(&mut self, breaks: usize, replies: usize) -> Vec<Value> {
        let mut told = Vec::new();
        eventually("the events", || {
            self.pace.advance();
            told = self.events();
            of(&told, "tunnel").len() >= breaks && of(&told, "reply").len() >= replies
        });
        told
    }

    fn events(&self) -> Vec<Value> {
        let mut client = Conn::connect(&Paths::in_dir(self.dir).socket).expect("connect");
        let since = EventsParams {
            since: Some(0),
            ..EventsParams::default()
        };
        let _: Value = client.call(Method::Events, &since).expect("events");
        let (reader, writer) = client.split();
        let wait = Some(std::time::Duration::from_millis(500));
        reader.get_ref().set_read_timeout(wait).expect("timeout");
        let lines = reader.lines().map_while(Result::ok);
        let told = lines.map(|l| serde_json::from_str(&l).expect("event JSON"));
        let told = told.filter(|e: &Value| e["name"] == "tl").collect();
        drop(writer);
        told
    }
}

fn of<'a>(told: &'a [Value], event: &str) -> Vec<&'a Value> {
    told.iter().filter(|e| e["event"] == event).collect()
}

fn breaks(told: &[Value]) -> Vec<String> {
    let mut last = 0;
    let said = of(told, "tunnel").into_iter().map(|e| {
        let at = e["at_ms"].as_u64().expect("a time");
        assert!(at >= last, "{e}");
        last = at;
        let why = e["why"].as_str().map(|w| format!(" {w}"));
        format!(
            "{}{}",
            e["state"].as_str().unwrap_or_default(),
            why.unwrap_or_default()
        )
    });
    said.collect()
}

const BROKE: &str = "the way to the model broke; shed opens it again";

#[test]
fn bug_987_a_tunnel_that_ends_hangs_or_leaves_its_port_taken_is_opened_again_in_the_same_turn() {
    use rustix::process::Signal;
    let (dir, root, server) = cloud_lab("cloud-tunnel", true, &[("FAKE_CLOUD_ROOT_LOGIN", "1")]);
    let mut lane = Broken::lane(&dir, &root, &server);
    lane.set("linger", true);
    for (times, (how, linger)) in (1..).zip([
        (Signal::KILL, true),
        (Signal::KILL, false),
        (Signal::STOP, false),
    ]) {
        lane.signal(how);
        run_cli(&dir, &["send", "tl", "patient"], true);
        lane.done();
        lane.told(2 * times, 1 + times);
        if linger {
            lane.set("linger", false);
        }
    }
    let told = lane.told(6, 4);
    let ended = ["broken ended", "restored"];
    let all = [&ended[..], &ended, &["broken silent", "restored"]].concat();
    assert_eq!(breaks(&told), all);
    assert_eq!((of(&told, "turn").len(), of(&told, "reply").len()), (4, 4));
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    let ports = argv.lines().filter(|l| l.contains("\"forward\""));
    let ports: std::collections::BTreeSet<_> = ports.collect();
    assert_eq!(ports.len(), 1, "each on the same port: {ports:?}");
    run_cli(&dir, &["kill", "tl"], true);
}

#[test]
fn a_turn_the_broken_tunnel_ends_goes_on_once_and_one_that_another_error_ends_does_not() {
    let (dir, root, server) = cloud_lab("cloud-tunnel-turn", true, &[]);
    let mut lane = Broken::lane(&dir, &root, &server);
    let gives_up = root.join("fake-vm-1/gave-up");
    let words = ["frail", "quits", "frail", "quits", "misset"];
    for (word, late) in words.into_iter().zip([false, false, true, true, true]) {
        lane.set("no-route", true);
        lane.signal(rustix::process::Signal::KILL);
        run_cli(&dir, &["send", "tl", word], true);
        lane.noted(BROKE);
        if late {
            lane.set("no-route", false);
            lane.noted("");
        }
        let gate = format!("fake-vm-1/{word}");
        lane.set(&gate, true);
        eventually("the agent gives up", || gives_up.exists());
        fs::remove_file(&gives_up).expect("removed");
        lane.set(&gate, false);
        if !late {
            lane.set("no-route", false);
        }
        if word != "misset" {
            lane.done();
        }
    }
    let ended = lane.until("the turn ends", |lane| {
        lane["reported"]["state"] != "working"
    });
    assert_eq!(ended["reported"]["state"], "error", "{ended}");
    let note = ended["reported"]["note"].as_str().unwrap_or_default();
    assert!(note.contains("invalid configuration"), "{ended}");
    let told = lane.told(10, 5);
    assert_eq!(breaks(&told), ["broken ended", "restored"].repeat(5));
    let replies = of(&told, "reply");
    assert_eq!((of(&told, "turn").len(), replies.len()), (6, 5));
    for reply in replies {
        let text = reply["text"].as_str().unwrap_or_default();
        assert!(text.contains("signed with tok-work"), "{reply}");
        assert!(!text.contains("API Error"), "{reply}");
    }
    let resumed = ["frail", "Your", "quits", "Your"].repeat(2);
    assert_eq!(
        lane.prompts(),
        [&["hello"], &resumed[..], &["misset"]].concat()
    );
    run_cli(&dir, &["kill", "tl"], true);
}

#[test]
fn a_connection_failure_waits_for_a_slow_look_at_the_tunnel_and_the_lane_says_it_broke() {
    let (dir, root, server) = cloud_lab("cloud-tunnel-slow", true, &[]);
    let mut lane = Broken::lane(&dir, &root, &server);
    lane.set("fake-vm-1/cut", true);
    lane.set("offline", true);
    lane.set("slow", true);
    run_cli(&dir, &["send", "tl", "frail"], true);
    fs::write(root.join("fake-vm-1/frail"), "").expect("written");
    let gives_up = root.join("fake-vm-1/gave-up");
    eventually("the agent gives up", || gives_up.exists());
    for _ in 0..5 {
        server.1.jump(std::time::Duration::from_secs(9));
        let held = info(&dir, "tl");
        assert_eq!(held["reported"]["state"], "working", "{held}");
    }
    lane.set("slow", false);
    lane.noted(BROKE);
    lane.set("fake-vm-1/cut", false);
    lane.set("offline", false);
    lane.done();
    let told = lane.told(2, 2);
    assert_eq!(breaks(&told), ["broken unreachable", "restored"]);
    assert_eq!(lane.prompts(), ["hello", "frail", "Your"]);
    run_cli(&dir, &["kill", "tl"], true);
}

#[test]
fn a_turn_the_broken_tunnel_ended_can_be_cancelled_before_it_goes_on() {
    let (dir, root, server) = cloud_lab("cloud-tunnel-cancel", true, &[]);
    let mut lane = Broken::lane(&dir, &root, &server);
    lane.set("no-route", true);
    lane.signal(rustix::process::Signal::KILL);
    run_cli(&dir, &["send", "tl", "frail"], true);
    lane.noted(BROKE);
    fs::write(root.join("fake-vm-1/frail"), "").expect("written");
    let gives_up = root.join("fake-vm-1/gave-up");
    eventually("the agent gives up", || gives_up.exists());
    run_cli(&dir, &["cancel", "tl"], true);
    lane.noted("cancelled");
    lane.set("no-route", false);
    lane.told(2, 2);
    assert!(turn(&dir, "tl", "hello").contains("signed with tok-work"));
    let told = lane.told(2, 3);
    assert_eq!((of(&told, "turn").len(), of(&told, "reply").len()), (3, 3));
    run_cli(&dir, &["kill", "tl"], true);
}

#[test]
fn a_tunnel_that_stays_down_ends_the_lane_with_its_reason_and_no_address() {
    let (dir, root, server) = cloud_lab("cloud-tunnel-lost", true, &[]);
    let mut lane = Broken::lane(&dir, &root, &server);
    lane.set("no-route", true);
    lane.signal(rustix::process::Signal::KILL);
    run_cli(&dir, &["send", "tl", "patient"], true);
    lane.noted(BROKE);
    server.1.jump(std::time::Duration::from_mins(10));
    let ended = lane.until("the lane ends", |lane| lane["flow"]["state"] == "gone");
    let report = &ended["reported"];
    let why = report["note"].as_str().unwrap_or_default();
    assert_eq!(report["state"], "error", "{ended}");
    assert!(
        why.contains("lost the way to the model: the tunnel ended"),
        "{why}"
    );
    let kept = fs::read_to_string(dir.join("sessions/s-1.jsonl")).expect("the transcript");
    let told = kept
        .lines()
        .map(|l| serde_json::from_str(l).expect("event JSON"));
    let told: Vec<Value> = told.collect();
    assert_eq!(breaks(&told), ["broken ended", "lost ended"]);
    let all = format!("{kept}{ended}{:?}", lane.events());
    assert!(
        !all.contains("vm.example") && !all.contains("someone"),
        "{all}"
    );
    assert_eq!(cloud_vm_count(&root), 0);
}

#[test]
fn a_machine_that_cannot_be_asked_for_a_while_keeps_its_tunnel() {
    use rustix::process::Signal;
    let (dir, root, server) = cloud_lab("cloud-tunnel-offline", true, &[]);
    let mut lane = Broken::lane(&dir, &root, &server);
    lane.set("offline", true);
    lane.signal(Signal::STOP);
    run_cli(&dir, &["send", "tl", "patient"], true);
    lane.noted(BROKE);
    lane.signal(Signal::CONT);
    lane.set("offline", false);
    lane.done();
    let told = lane.told(2, 2);
    assert_eq!(breaks(&told), ["broken unreachable", "restored"]);
    let argv = fs::read_to_string(root.join("argv.log")).expect("the provider's calls");
    assert_eq!(argv.matches("\"forward\"").count(), 1);
    run_cli(&dir, &["kill", "tl"], true);
}
