use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use shed_cloud::{
    BridgeConfig, Cloud, CloudError, CreateOrder, Limits, Provider, Setup, SpawnSpec, Start, Tree,
    TunnelSpec, acp_authenticate, agent_command, open_provider, probe_script, render_remote_script,
};
use shed_core::clock::{PATIENCE, poll};
use shed_core::host::{Host, within};
use shed_core::runner::sync::run_timeout;
use shed_proto::{CloudWorkspace, Provider as ProviderRecord, ProxyRecord, ProxyVm};

const STEP: Duration = Duration::from_secs(30);
static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);
static NOW_CLOCK: AtomicU64 = AtomicU64::new(1_750_000_000);

fn test_clock() -> u64 {
    NOW_CLOCK.load(Ordering::SeqCst)
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "shed-cloud-test-{tag}-{}-{n}",
            shed_core::runner::pid()
        ));
        fs::create_dir_all(&dir).expect("mkdir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[derive(Default)]
struct FakeState {
    next_id: u64,
    vms: BTreeMap<String, FakeVm>,
    fail_delete: BTreeSet<String>,
    fail_create: Option<CloudError>,
    ttl: Duration,
    fail_scp: bool,
    on_copy: Option<Box<dyn FnOnce() + Send>>,
    on_look: Option<Box<dyn FnOnce() + Send>>,
    still_exists_after_delete: BTreeSet<String>,
    deleted: Vec<String>,
}

struct FakeVm {
    label: String,
    home: PathBuf,
}

#[derive(Clone)]
struct FakeProvider {
    root: PathBuf,
    state: Arc<Mutex<FakeState>>,
}

impl FakeProvider {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            state: Arc::new(Mutex::new(FakeState::default())),
        }
    }

    fn vm_home(&self, id: &str) -> PathBuf {
        self.state.lock().expect("lock").vms[id].home.clone()
    }
}

impl Provider for FakeProvider {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError> {
        let mut st = self.state.lock().expect("lock");
        if let Some(e) = st.fail_create.take() {
            return Err(e);
        }
        st.ttl = order.ttl;
        st.next_id += 1;
        let id = format!("vm-{}", st.next_id);
        let home = self.root.join(&id);
        fs::create_dir_all(&home)?;
        let config = format!("[init]\ndefaultBranch = main\n{NO_UPKEEP}");
        fs::write(home.join(".gitconfig"), config)?;
        let programs = programs(&home);
        fs::create_dir(&programs)?;
        std::os::unix::fs::symlink(real_git(), programs.join("git"))?;
        std::os::unix::fs::symlink("/usr/bin/true", programs.join("ps"))?;
        st.vms.insert(
            id.clone(),
            FakeVm {
                label: order.label.to_owned(),
                home,
            },
        );
        Ok(id)
    }

    fn exec(&self, id: &str, script: &str, timeout: Duration) -> Result<(i32, String), CloudError> {
        let home = {
            let st = self.state.lock().expect("lock");
            st.vms
                .get(id)
                .map(|v| v.home.clone())
                .ok_or_else(|| CloudError::Refusal {
                    provider: "fake".into(),
                    command: "exec".into(),
                    code: Some("not_found".into()),
                    message: "gone".into(),
                })?
        };
        if unpacks_first_commit(script) {
            return unpack_first_commit(&home, script, timeout);
        }
        let out = run_on_vm(&home, script, timeout)?;
        if script.ends_with("git rev-parse HEAD") {
            let meanwhile = self.state.lock().expect("lock").on_look.take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
        }
        Ok(said(&out))
    }

    fn scp(&self, from: &str, to: &str, _timeout: Duration) -> Result<(), CloudError> {
        if self.state.lock().expect("lock").fail_scp {
            return Err(CloudError::Other("the copy was cut off".into()));
        }
        let resolve = |spec: &str| -> Result<PathBuf, CloudError> {
            if let Some((id, rel)) = spec.split_once(':') {
                let st = self.state.lock().expect("lock");
                let vm = st.vms.get(id).ok_or_else(|| CloudError::Refusal {
                    provider: "fake".into(),
                    command: "scp".into(),
                    code: Some("not_found".into()),
                    message: "gone".into(),
                })?;
                Ok(vm.home.join(rel))
            } else {
                Ok(PathBuf::from(spec))
            }
        };
        fs::copy(resolve(from)?, resolve(to)?)?;
        let meanwhile = self.state.lock().expect("lock").on_copy.take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), CloudError> {
        let mut st = self.state.lock().expect("lock");
        if st.fail_delete.contains(id) {
            return Err(CloudError::Refusal {
                provider: "fake".into(),
                command: "delete".into(),
                code: Some("busy".into()),
                message: "temporary failure".into(),
            });
        }
        st.deleted.push(id.to_owned());
        if !st.still_exists_after_delete.contains(id) {
            st.vms.remove(id);
        }
        Ok(())
    }

    fn exists(&self, id: &str) -> Result<bool, CloudError> {
        Ok(self.state.lock().expect("lock").vms.contains_key(id))
    }

    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError> {
        Ok(self
            .state
            .lock()
            .expect("lock")
            .vms
            .iter()
            .filter(|(_, v)| v.label == label)
            .map(|(id, _)| id.clone())
            .collect())
    }

    fn ssh_command(&self, _id: &str, script: &str) -> Result<SpawnSpec, CloudError> {
        Ok((
            "bash".to_owned(),
            vec!["-c".to_owned(), script.to_owned()],
            BTreeMap::new(),
        ))
    }

    fn tunnel_command(&self, _spec: &TunnelSpec<'_>) -> SpawnSpec {
        ("true".to_owned(), Vec::new(), BTreeMap::new())
    }
}

fn run_on_vm(home: &Path, script: &str, timeout: Duration) -> std::io::Result<Output> {
    let home_str = home.to_string_lossy();
    let path = format!("{}:/usr/bin:/bin", programs(home).display());
    let envs = [
        ("HOME", &*home_str),
        ("PATH", &path),
        ("GIT_TEMPLATE_DIR", ""),
    ];
    run_timeout("bash", ["-c", script], Some(home), &envs, timeout)
}

fn said(out: &Output) -> (i32, String) {
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap_or(1), text)
}

fn unpacks_first_commit(script: &str) -> bool {
    let first = FIRST_REPO.get().map(head_in);
    script.starts_with("set -e\ngit init -q ~/repo\n")
        && script.matches("git fetch ").count() == 1
        && first.is_some_and(|commit| script.contains(&format!("= '{commit}' ]")))
}

fn unpack_first_commit(
    home: &Path,
    script: &str,
    timeout: Duration,
) -> Result<(i32, String), CloudError> {
    static UNPACKED: Mutex<BTreeMap<String, Files>> = Mutex::new(BTreeMap::new());
    let mut unpacked = UNPACKED.lock().expect("lock");
    let repo = home.join("repo");
    if let Some(files) = unpacked.get(script) {
        fs::remove_file(home.join("code.bundle"))?;
        fs::create_dir(&repo)?;
        put(&repo, files);
        return Ok((0, String::new()));
    }
    let (code, text) = said(&run_on_vm(home, script, timeout)?);
    if code == 0 {
        assert_eq!(text, "");
        let mut files = Files::new();
        read_all(&repo, &repo, &mut files);
        unpacked.insert(script.to_owned(), files);
    }
    Ok((code, text))
}

const NO_UPKEEP: &str = "[maintenance]\nauto = false\n";

fn programs(home: &Path) -> PathBuf {
    home.with_extension("bin")
}

fn real_git() -> &'static Path {
    static AT: OnceLock<PathBuf> = OnceLock::new();
    AT.get_or_init(|| {
        let out = run_timeout("git", ["--exec-path"], None, &[], STEP).expect("git");
        assert!(out.status.success(), "{out:?}");
        Path::new(String::from_utf8_lossy(&out.stdout).trim()).join("git")
    })
}

fn by_real_git<T>(run: impl FnOnce() -> T) -> T {
    static HOST: OnceLock<Arc<Host>> = OnceLock::new();
    let host = HOST.get_or_init(|| {
        let mut vars: BTreeMap<_, _> = std::env::vars_os().collect();
        let programs = real_git().parent().expect("git's folder").to_owned();
        let path = vars.get(OsStr::new("PATH")).expect("a PATH");
        let path = std::env::join_paths([programs].into_iter().chain(std::env::split_paths(path)));
        vars.insert("PATH".into(), path.expect("a PATH"));
        let at = |at: std::io::Result<PathBuf>| at.expect("a path");
        let from = (at(std::env::current_exe()), at(std::env::current_dir()));
        Host::new(vars, from, None)
    });
    within(Some(Arc::clone(host)), run)
}

struct Lanes(Cloud<FakeProvider>);

impl std::ops::Deref for Lanes {
    type Target = Cloud<FakeProvider>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Lanes {
    fn open(
        dir: &Path,
        provider: FakeProvider,
        limits: Limits,
        clock: fn() -> u64,
    ) -> Result<Self, CloudError> {
        Cloud::open(dir, provider, limits, clock).map(Self)
    }

    fn start(
        &self,
        key: &str,
        workspace: CloudWorkspace,
        folder: &Path,
        upstream: Option<&str>,
        forbid_paths: &[String],
    ) -> Start {
        by_real_git(|| self.0.start(key, workspace, folder, upstream, forbid_paths))
    }

    fn bring_back(&self, key: &str, files: &[&str]) -> Result<shed_cloud::Brought, CloudError> {
        by_real_git(|| self.0.bring_back(key, files))
    }

    fn close(&self, key: &str) -> Result<Vec<String>, CloudError> {
        by_real_git(|| self.0.close(key))
    }

    fn sweep(&self, live: impl Fn(&str) -> bool) -> Result<shed_cloud::Swept, CloudError> {
        by_real_git(|| self.0.sweep(live))
    }
}

fn fake_ps(home: &Path, script: &str) {
    let at = programs(home).join("ps");
    fs::remove_file(&at).ok();
    fs::write(&at, format!("#!/bin/sh\n{script}\n")).expect("write");
    fs::set_permissions(at, fs::Permissions::from_mode(0o755)).expect("chmod");
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = run_timeout(
        real_git(),
        ["-c", "maintenance.auto=false"].iter().chain(args),
        Some(dir),
        &[("GIT_TERMINAL_PROMPT", "0")],
        Duration::from_secs(30),
    )
    .expect("git");
    assert!(
        out.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

type Files = Vec<(PathBuf, Option<Vec<u8>>)>;

fn read_all(top: &Path, at: &Path, into: &mut Files) {
    for entry in fs::read_dir(at).expect("a folder") {
        let path = entry.expect("an entry").path();
        let name = path.strip_prefix(top).expect("inside").to_owned();
        if path.is_dir() {
            into.push((name, None));
            read_all(top, &path, into);
        } else {
            into.push((name, Some(fs::read(&path).expect("read"))));
        }
    }
}

fn head_of(repo: &Path) -> String {
    let read = |name: &str| fs::read_to_string(repo.join(".git").join(name)).expect("a ref");
    let head = read("HEAD");
    let at = head.strip_prefix("ref: ").map(|name| read(name.trim()));
    at.unwrap_or(head).trim().to_owned()
}

fn files_of(make: impl FnOnce(&Path)) -> Files {
    let tmp = TempDir::new("first");
    make(tmp.path());
    let mut files = Files::new();
    read_all(tmp.path(), tmp.path(), &mut files);
    files
}

fn put<'a>(dir: &Path, files: impl IntoIterator<Item = &'a (PathBuf, Option<Vec<u8>>)>) {
    for (name, text) in files {
        let at = dir.join(name);
        match text {
            None => fs::create_dir_all(at).expect("mkdir"),
            Some(text) => fs::write(at, text).expect("write"),
        }
    }
}

static FIRST_REPO: OnceLock<Files> = OnceLock::new();

fn init_repo(dir: &Path) {
    put(dir, FIRST_REPO.get_or_init(|| files_of(make_repo)));
}

fn head_in(files: &Files) -> String {
    let at = Path::new(".git/refs/heads/feature");
    let found = files.iter().find(|(name, _)| name == at);
    let text = found.and_then(|(_, text)| text.as_deref());
    String::from_utf8_lossy(text.expect("the branch"))
        .trim()
        .to_owned()
}

fn commit_first_work(vm_repo: &Path) -> String {
    static MADE: OnceLock<Files> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        files_of(|repo| {
            init_repo(repo);
            commit(repo, "vm.txt", "new\n");
        })
    });
    let work = ["vm.txt", ".git/index", ".git/refs/heads", ".git/objects"];
    let missing = made.iter().filter(|(name, _)| {
        let object = name.starts_with(".git/objects") && vm_repo.join(name).exists();
        !object && work.iter().any(|part| name.starts_with(part))
    });
    put(vm_repo, missing);
    head_of(vm_repo)
}

fn make_repo(dir: &Path) {
    git_in(dir, &["init", "-q", "--template=", "-b", "feature"]);
    let mut config = fs::OpenOptions::new()
        .append(true)
        .open(dir.join(".git/config"))
        .expect("the config");
    let user = "[user]\nname = Tester\nemail = tester@example.com\n";
    write!(config, "{user}{NO_UPKEEP}").expect("write");
    fs::write(dir.join("hello.txt"), "base\n").expect("write");
    git_in(dir, &["add", "hello.txt"]);
    git_in(dir, &["commit", "-q", "-m", "initial"]);
}

fn default_limits() -> Limits {
    Limits {
        size: "default".into(),
        ttl: Duration::from_hours(1),
        max_machines: 2,
    }
}

#[test]
fn git_mode_bundles_fast_forwards_protects_dirty_tree_and_rejects_symlinks() {
    let tmp = TempDir::new("git-mode");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    init_repo(&repo);
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let cloud = Lanes::open(
        &tmp.path().join("ledger"),
        provider.clone(),
        default_limits(),
        test_clock,
    )
    .expect("open");

    fs::write(repo.join("hello.txt"), "dirty\n").expect("dirty");
    assert!(matches!(
        cloud.start("lane-a", CloudWorkspace::Git, &repo, None, &[]),
        Start::Fallback(CloudError::DirtyWorktree)
    ));
    git_in(&repo, &["checkout", "--", "hello.txt"]);

    let machine = match cloud.start("lane-a", CloudWorkspace::Git, &repo, None, &[]) {
        Start::Ready(m) => m,
        Start::Fallback(e) => panic!("expected Ready, got {e}"),
    };
    let vm_repo = provider.vm_home(&machine.id).join("repo");
    assert!(git_in(&vm_repo, &["remote"]).is_empty());

    fs::write(vm_repo.join("from-vm.txt"), "hello from vm\n").expect("write");
    git_in(&vm_repo, &["add", "from-vm.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "vm commit"]);
    let brought = cloud.bring_back("lane-a", &[]).expect("bring_back");
    assert_eq!(brought.commits, 1);
    assert_eq!(
        fs::read_to_string(repo.join("from-vm.txt")).expect("read"),
        "hello from vm\n"
    );

    let tree = Tree(&repo);
    assert!(matches!(
        tree.place("../escape.txt", "bad"),
        Err(CloudError::UnsafePath(_))
    ));
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside).expect("mkdir");
    std::os::unix::fs::symlink(&outside, repo.join("link")).expect("symlink");
    assert!(matches!(
        tree.place("link/pwn.txt", "bad"),
        Err(CloudError::UnsafePath(_))
    ));

    drop(machine);
    cloud.discard("lane-a").expect("discard");
    assert!(!provider.exists("vm-1").expect("exists"));
}

#[test]
fn scratch_mode_machine_limits_and_orphan_sweep_work() {
    let tmp = TempDir::new("scratch-sweep");
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let limits = Limits {
        size: "large".into(),
        ttl: Duration::from_hours(2),
        max_machines: 1,
    };
    let cloud = Lanes::open(
        &tmp.path().join("ledger"),
        provider.clone(),
        limits,
        test_clock,
    )
    .expect("open");

    let empty = tmp.path().join("scratch-local");
    fs::create_dir_all(&empty).expect("mkdir");
    let m1 = match cloud.start("lane-s1", CloudWorkspace::Scratch, &empty, None, &[]) {
        Start::Ready(m) => m,
        Start::Fallback(e) => panic!("expected Ready, got {e}"),
    };
    let brought = cloud.bring_back("lane-s1", &[]).expect("noop");
    assert_eq!(brought.commits, 0);

    assert!(matches!(
        cloud.start("lane-s2", CloudWorkspace::Scratch, &empty, None, &[]),
        Start::Fallback(CloudError::MachineLimit {
            in_use: 1,
            limit: 1
        })
    ));

    let swept = cloud.sweep(|_| false).expect("sweep");
    assert!(swept.gone.is_empty());
    assert!(provider.exists(&m1.id).expect("still alive"));

    let vm_id = m1.id.clone();
    drop(m1);
    let swept = cloud.sweep(|_| false).expect("sweep after drop");
    assert_eq!(swept.gone.len(), 1);
    assert!(!provider.exists(&vm_id).expect("deleted"));
}

#[test]
fn sweep_refuses_to_mark_gone_until_provider_confirms_not_found() {
    let tmp = TempDir::new("sweep-confirm");
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let cloud = Lanes::open(
        &tmp.path().join("ledger"),
        provider.clone(),
        default_limits(),
        test_clock,
    )
    .expect("open");
    let empty = tmp.path().join("dir");
    fs::create_dir_all(&empty).expect("mkdir");
    let m = match cloud.start("lane-c", CloudWorkspace::Scratch, &empty, None, &[]) {
        Start::Ready(m) => m,
        Start::Fallback(e) => panic!("{e}"),
    };
    let id = m.id.clone();
    drop(m);
    provider
        .state
        .lock()
        .expect("lock")
        .still_exists_after_delete
        .insert(id.clone());
    let first = cloud.sweep(|_| false).expect("first sweep");
    assert!(first.gone.is_empty() && first.left.len() == 1, "{first:?}");

    provider
        .state
        .lock()
        .expect("lock")
        .still_exists_after_delete
        .remove(&id);
    let second = cloud.sweep(|_| false).expect("second sweep");
    assert_eq!(second.gone.len(), 1);
    assert!(second.left.is_empty());
}

#[test]
fn the_agent_s_script_renders_its_templates_and_keeps_its_config_folder() {
    let tmp = TempDir::new("bridge-test");
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let rec = ProviderRecord {
        id: "gw-agent".into(),
        agent: "gw-agent".into(),
        config_dir_var: Some("GW_HOME".into()),
        proxy: Some(ProxyRecord {
            upstream: "https://example.invalid".into(),
            paths: vec!["/v1/".into()],
            base_url_var: "GW_BASE_URL".into(),
            key_var: "GW_KEY".into(),
            auth: "authorization: Bearer {token}".into(),
            vm: Some(ProxyVm {
                cmd: vec!["sh".into(), "-c".into(), "read -r l; echo $l-on-$GW_BASE_URL; echo $GW_CACHE; echo $GW_MODEL; cat $GW_HOME/cfg.json".into()],
                env: BTreeMap::from([
                    ("GW_GATEWAY".into(), "1".into()),
                    ("GW_CACHE".into(), "{config_dir}/it's a cache".into()),
                ]),
                files: BTreeMap::from([(
                    "cfg.json".into(),
                    r#"{"jwt":"{jwt}","port":{port},"at":"{config_dir}"}"#.into(),
                )]),
                session_effort: false,
                acp_auth_method: Some("gateway".into()),
                acp_auth_meta: Some(
                    r#"{"gateway":{"baseUrl":"http://127.0.0.1:{port}","headers":{"Authorization":"Bearer {key}"}}}"#
                        .into(),
                ),
            }),
            ..ProxyRecord::default()
        }),
        ..ProviderRecord::default()
    };
    let cfg = BridgeConfig {
        machine_id: "vm-1".into(),
        workdir: tmp.path().join("work 'space"),
        port: 18765,
        proxy_secret: "shk-deadbeef".into(),
        provider: rec,
        remote_cmd: Vec::new(),
        picks: vec![("GW_MODEL".into(), "it's one".into())],
    };
    let script = render_remote_script(&cfg).expect("script");
    assert!(
        script.contains("GW_BASE_URL=http://127.0.0.1:18765"),
        "{script}"
    );
    assert!(script.contains("GW_KEY='shk-deadbeef'"), "{script}");
    assert!(script.contains("GW_GATEWAY='1'"), "{script}");
    let (method, meta) = acp_authenticate(&cfg).expect("auth");
    assert_eq!(method, "gateway");
    let meta = meta.expect("meta");
    assert_eq!(
        meta["gateway"]["baseUrl"].as_str(),
        Some("http://127.0.0.1:18765")
    );
    let ((program, args, env), first) = agent_command(&provider, &cfg).expect("a command");
    let listed = format!("{program} {args:?} {env:?}");
    assert!(
        !listed.contains("shk-") && first.contains("shk-deadbeef"),
        "{listed}"
    );
    let home = tmp.path().to_string_lossy().into_owned();
    let start = || {
        let mut child = std::process::Command::new(&program);
        child.args(&args).env("HOME", &home).stdin(Stdio::piped());
        let mut child = child.stdout(Stdio::piped()).spawn().expect("ran");
        let mut typed = child.stdin.take().expect("stdin");
        writeln!(typed, "{first}ready").expect("written");
        drop(typed);
        let out = child.wait_with_output().expect("ended");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let ran = start();
    assert!(ran.contains("ready-on-http://127.0.0.1:18765"), "{ran}");
    assert!(ran.contains("\nit's one\n"), "{ran}");
    let at = format!("{home}/.shed-agent");
    assert!(ran.contains(&format!("{at}/it's a cache\n")), "{ran}");
    assert!(ran.contains(&format!("\"at\":\"{at}\"")), "{ran}");
    let session = tmp.path().join(".shed-agent/session");
    fs::write(&session, "kept").expect("a session file");
    assert_eq!(start(), ran);
    assert!(session.is_file(), "a restarted agent finds its sessions");
}

#[test]
fn the_tunnel_command_has_one_port_at_both_ends() {
    let boat = open_provider("boat", "/opt/boat".into(), Some("key".into())).expect("boat");
    let spec = TunnelSpec {
        id: "vm-1",
        port: 4000,
    };
    let (program, args, env) = boat.tunnel_command(&spec);
    assert_eq!(program, "/opt/boat");
    let line = "forward vm-1 --reverse --local 4000 --remote 4000";
    assert_eq!(args.join(" "), line);
    assert_eq!(env["BOAT_API_KEY"], "key");
}

#[test]
fn the_probe_passes_only_when_an_http_server_answers() {
    use std::io::Read as _;
    let probe = |answer: Option<&'static str>| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
        let port = listener.local_addr().expect("addr").port();
        let server = answer.map(|answer| {
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().expect("a request");
                let (mut asked, mut byte) = (Vec::new(), [0]);
                while !asked.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).expect("read");
                    asked.push(byte[0]);
                }
                stream.write_all(answer.as_bytes()).expect("answered");
                asked
            })
        });
        let script = probe_script(port);
        let limit = Duration::from_secs(30);
        let out = run_timeout("bash", ["-c", &script], None, &[], limit).expect("ran");
        if let Some(server) = server {
            let asked = server.join().expect("served");
            assert!(asked.starts_with(b"GET / HTTP/1.1\r\n"), "{asked:?}");
        }
        out.status.success()
    };
    assert!(probe(Some("HTTP/1.1 401 Refused\r\n\r\n")));
    assert!(!probe(Some("SSH-2.0\r\n")));
    assert!(!probe(None));
}

#[test]
fn crash_recovery_sweep_deletes_unrecorded_starting_vm_by_label() {
    let tmp = TempDir::new("crash-recovery");
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let ledger_dir = tmp.path().join("ledger");
    let cloud =
        Lanes::open(&ledger_dir, provider.clone(), default_limits(), test_clock).expect("open");
    let name = format!("lane-crash-{}", test_clock());
    let label = format!("shed-cloud={name}");
    let created_id = provider
        .create(&CreateOrder {
            name: &name,
            label: &label,
            size: "default",
            ttl: Duration::from_hours(1),
        })
        .expect("provider create");
    let ledger = shed_cloud::Ledger::open(&ledger_dir).expect("ledger");
    ledger
        .change(test_clock(), |records| {
            records.push(shed_cloud::Record {
                name: name.clone(),
                key: "lane-crash".into(),
                provider: "fake".into(),
                workspace: CloudWorkspace::Scratch,
                state: shed_cloud::State::Starting,
                id: None,
                created: test_clock(),
                ended: None,
                base: None,
                head: None,
                local: None,
                worktree: None,
                setup_secs: None,
                refused: false,
                note: None,
                landed: false,
                unsaved: Vec::new(),
            });
            Ok(())
        })
        .expect("record");
    let swept = cloud.sweep(|_| false).expect("sweep");
    assert_eq!(swept.gone, vec![name]);
    assert!(!provider.exists(&created_id).expect("exists"));
    let kept_after = |secs| {
        let changed = ledger.change(test_clock() + secs, |_| Ok(()));
        changed.expect("changed");
        ledger.read().expect("read").len()
    };
    assert_eq!([kept_after(24 * 3600 - 1), kept_after(24 * 3600)], [1, 0]);
}

#[test]
fn git_mode_refuses_non_fast_forward_and_preserves_dirty_local_edits_on_sync() {
    let (lab, machine, work) = git_lab("git-safety");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let GitLab { repo, cloud, .. } = &lab;
    fs::write(repo.join("hello.txt"), "local-edit\n").expect("dirty local");
    let err = cloud.bring_back("lane", &[]).expect_err("a dirty tree");
    let kept = format!("refs/shed-cloud/{work}");
    assert!(err.to_string().contains(&kept), "{err}");
    assert_eq!(git_in(repo, &["show", &format!("{kept}:vm.txt")]), "new");
    assert_eq!(
        fs::read_to_string(repo.join("hello.txt")).expect("kept"),
        "local-edit\n"
    );
    git_in(repo, &["checkout", "--", "hello.txt"]);
    let brought = cloud.bring_back("lane", &[]).expect("clean now");
    assert_eq!(brought.head, work);
    assert_eq!(git_in(repo, &["for-each-ref", "refs/shed-cloud"]), "");

    git_in(&vm_repo, &["checkout", "-q", "--orphan", "rewritten"]);
    fs::write(vm_repo.join("orphan.txt"), "rewritten\n").expect("write");
    git_in(&vm_repo, &["add", "orphan.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "orphan"]);
    let err = cloud.bring_back("lane", &[]).expect_err("non-ff refused");
    assert!(
        err.to_string().contains("fast-forward") || err.to_string().contains("bundle"),
        "{err}"
    );
    drop(machine);
    cloud.discard("lane").expect("discard");
}

fn refusal(code: &str) -> CloudError {
    CloudError::Refusal {
        provider: "fake".into(),
        command: "new".into(),
        code: Some(code.into()),
        message: "refused".into(),
    }
}

#[test]
fn a_definite_refusal_frees_its_slot_and_an_unclear_one_waits() {
    let not_run = || CloudError::NotRun {
        program: "boat".into(),
        message: "no such file".into(),
    };
    let unclear = || CloudError::CommandFailed {
        command: "new".into(),
        message: "timed out".into(),
    };
    for (fail, free) in [
        (refusal("limit_reached"), true),
        (not_run(), true),
        (refusal("request_timeout"), false),
        (unclear(), false),
    ] {
        let tmp = TempDir::new("refused");
        let provider = FakeProvider::new(&tmp.path().join("vms"));
        let limits = Limits {
            max_machines: 1,
            ..default_limits()
        };
        let ledger = tmp.path().join("ledger");
        let cloud = Lanes::open(&ledger, provider.clone(), limits, test_clock).expect("open");
        let start = |key| cloud.start(key, CloudWorkspace::Scratch, tmp.path(), None, &[]);
        let why = fail.to_string();
        provider.state.lock().expect("lock").fail_create = Some(fail);
        assert!(matches!(start("lane-1"), Start::Fallback(_)), "{why}");
        let next = start("lane-2");
        assert_eq!(matches!(next, Start::Ready(_)), free, "{why}: {next:?}");
    }
}

#[test]
fn an_upstream_ref_keeps_its_name_on_the_vm() {
    let tmp = TempDir::new("upstream");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    init_repo(&repo);
    let old = head_of(&repo);
    git_in(&repo, &["branch", "main"]);
    git_in(&repo, &["update-ref", "refs/remotes/origin/main", &old]);
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    let head = head_of(&repo);
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let ledger = tmp.path().join("ledger");
    let limits = Limits {
        max_machines: 9,
        ..default_limits()
    };
    let cloud = Lanes::open(&ledger, provider.clone(), limits, test_clock).expect("open");
    let start = |key: &str, up| cloud.start(key, CloudWorkspace::Git, &repo, Some(up), &[]);
    for bad in ["no-such-ref", "--all", old.as_str()] {
        assert!(matches!(start("lane", bad), Start::Fallback(_)), "{bad}");
    }
    assert_eq!(provider.state.lock().expect("lock").next_id, 0);
    let there = |key, upstream, (branch, at): (&str, &str)| {
        let machine = match start(key, upstream) {
            Start::Ready(m) => m,
            Start::Fallback(e) => panic!("{upstream} for {branch}: {e}"),
        };
        let vm_repo = provider.vm_home(&machine.id).join("repo");
        assert_eq!(
            git_in(&vm_repo, &["rev-parse", branch, "HEAD"]),
            format!("{at}\n{at}")
        );
        git_in(
            &vm_repo,
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        )
    };
    let (feature, main) = (
        format!("refs/heads/feature {head}"),
        format!("refs/heads/main {old}"),
    );
    let on = ("feature", head.as_str());
    assert_eq!(there("own", "feature", on), feature);
    assert_eq!(there("main", "main", on), format!("{feature}\n{main}"));
    let remote = format!("{feature}\nrefs/remotes/origin/main {old}");
    assert_eq!(there("remote", "origin/main", on), remote);
    git_in(&repo, &["checkout", "-q", "main"]);
    assert_eq!(there("default", "main", ("main", &old)), main);
}

fn write(root: &Path, path: &str, text: &str) {
    let at = root.join(path);
    fs::create_dir_all(at.parent().expect("a folder")).expect("mkdir");
    fs::write(at, text).expect("write");
}

fn commit(repo: &Path, path: &str, text: &str) -> String {
    write(repo, path, text);
    git_in(repo, &["add", "-f", path]);
    git_in(repo, &["commit", "-q", "-m", path]);
    head_of(repo)
}

struct GitLab {
    tmp: TempDir,
    repo: PathBuf,
    provider: FakeProvider,
    cloud: Lanes,
}

fn git_lab(tag: &str) -> (GitLab, shed_cloud::Machine, String) {
    git_lab_in(tag, "")
}

fn git_lab_in(tag: &str, inside: &str) -> (GitLab, shed_cloud::Machine, String) {
    if inside.is_empty() {
        let (lab, machine) = ready_lab(tag);
        let work = commit_first_work(&lab.provider.vm_home(&machine.id).join("repo"));
        return (lab, machine, work);
    }
    let (lab, machine) = started_lab(tag, inside, |repo| {
        write(&repo.join(inside), "README", "a part\n");
        git_in(repo, &["add", "."]);
        git_in(repo, &["commit", "-q", "-m", "a subfolder"]);
    });
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let work = commit(&vm_repo, "vm.txt", "new\n");
    (lab, machine, work)
}

fn started_lab(
    tag: &str,
    inside: &str,
    prepare: impl FnOnce(&Path),
) -> (GitLab, shed_cloud::Machine) {
    let lab = GitLab::new(tag);
    prepare(&lab.repo);
    let machine = lab.start(CloudWorkspace::Git, &lab.repo.join(inside));
    let at = lab.provider.vm_home(&machine.id).join("repo").join(inside);
    assert_eq!(machine.workdir, at.canonicalize().expect("a folder"));
    (lab, machine)
}

fn ready_lab(tag: &str) -> (GitLab, shed_cloud::Machine) {
    static REAL: OnceLock<(shed_cloud::Record, Files)> = OnceLock::new();
    let (real, files) = REAL.get_or_init(|| {
        let (lab, machine) = started_lab("real", "", |_| {});
        let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
        let mut files = Files::new();
        read_all(&vm_repo, &vm_repo, &mut files);
        let records = lab.ledger().read().expect("read");
        (records.into_iter().next().expect("its record"), files)
    });
    let lab = GitLab::new(tag);
    let mut machine = lab.start(CloudWorkspace::Scratch, &lab.repo);
    fs::remove_dir(&machine.workdir).expect("an empty folder");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::create_dir(&vm_repo).expect("mkdir");
    put(&vm_repo, files);
    machine.workspace = CloudWorkspace::Git;
    machine.workdir = vm_repo.canonicalize().expect("a folder");
    let as_real = |r: &mut shed_cloud::Record| {
        *r = shed_cloud::Record {
            name: r.name.clone(),
            id: r.id.clone(),
            created: r.created,
            worktree: Some(lab.repo.canonicalize().expect("a folder")),
            ..real.clone()
        };
    };
    let changed = lab.ledger().update(test_clock(), &machine.name, as_real);
    changed.expect("changed");
    (lab, machine)
}

#[test]
fn closing_a_vm_brings_its_commits_back_before_it_is_deleted() {
    let (lab, machine, work) = git_lab("close-clean");
    assert!(!lab.cloud.landed("lane").expect("open"));
    assert_eq!(lab.cloud.close("lane").expect("closed"), [""; 0]);
    assert_eq!(head_of(&lab.repo), work);
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
    assert_eq!(lab.cloud.close("lane").expect("closed twice"), [""; 0]);
    assert!(lab.cloud.landed("lane").expect("closed"));
    assert_eq!(git_in(&lab.repo, &["for-each-ref", "refs/shed-cloud"]), "");
}

#[test]
fn closing_a_vm_over_a_dirty_worktree_keeps_its_commits_in_a_named_ref() {
    let (lab, machine, work) = git_lab("close-dirty");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::write(lab.repo.join("hello.txt"), "local-edit\n").expect("dirty");
    let notes = lab.cloud.close("lane").expect("closed");
    let kept = format!("refs/shed-cloud/{work}");
    assert!(notes.len() == 1 && notes[0].contains(&kept), "{notes:?}");
    assert!(!lab.cloud.landed("lane").expect("closed"));
    assert_eq!(git_in(&lab.repo, &["rev-parse", &kept]), work);
    let mine = fs::read_to_string(lab.repo.join("hello.txt")).expect("read");
    assert_eq!(mine, "local-edit\n");
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
    assert!(vm_repo.exists(), "the fake keeps the folder");
}

fn unsaved_ref(note: &str) -> &str {
    let (_, at) = note
        .split_once("uncommitted changes are kept at ")
        .expect("a ref of uncommitted changes");
    assert!(at.starts_with("refs/shed-cloud/"), "{note}");
    at
}

fn hide_and_refuse(vm_repo: &Path, ran: &Path) {
    let hook = format!("#!/bin/sh\ntouch '{}'\nexit 1\n", ran.display());
    for name in ["reference-transaction", "post-index-change", "watch"] {
        let at = vm_repo.join(".git/hooks").join(name);
        write(vm_repo, &format!(".git/hooks/{name}"), &hook);
        fs::set_permissions(at, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let config = vm_repo.join(".git/config");
    let set = fs::read_to_string(&config).expect("config");
    let more = "[core]\n\tfsmonitor = .git/hooks/watch\n[status]\n\tshowUntrackedFiles = no\n";
    fs::write(&config, set + more).expect("set");
}

fn ignore_when(home: &Path, config: &str, condition: &str, name: &str) {
    let (rules, include) = (format!("{name}.rules"), format!("{name}.config"));
    write(home, &rules, &format!("{name}\n"));
    let at = home.join(&rules);
    let set = format!("[core]\n\texcludesFile = {}\n", at.display());
    write(home, &include, &set);
    let at = home.join(&include);
    let when = format!("[includeIf \"{condition}\"]\n\tpath = {}\n", at.display());
    let was = fs::read_to_string(home.join(config)).expect("config");
    write(home, config, &(was + &when));
}

#[test]
fn uncommitted_work_on_a_closed_vm_is_kept_in_a_ref_and_never_on_the_branch() {
    let (lab, machine, _) = git_lab("close-unsaved");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    commit(&vm_repo, ".gitignore", "*.log\n");
    let work = commit(&vm_repo, "gone.txt", "gone\n");
    write(&vm_repo, "vm.txt", "changed\n");
    write(&vm_repo, "new it's/draft.txt", "draft\n");
    write(&vm_repo, "staged.txt", "staged\n");
    git_in(&vm_repo, &["add", "staged.txt"]);
    fs::remove_file(vm_repo.join("gone.txt")).expect("removed");
    write(&vm_repo, "build.log", "ignored\n");
    write(&vm_repo, "shut.log/entry", "ignored\n");
    let _shut = Locked::new(vm_repo.join("shut.log"), 0o000);
    write(&vm_repo, ".git/index.lock", "");
    let ran = lab.tmp.path().join("ran");
    hide_and_refuse(&vm_repo, &ran);
    let home = lab.provider.vm_home(&machine.id);
    write(&vm_repo, "secret.key", "ignored\n");
    ignore_when(&home, "repo/.git/config", "onbranch:feature", "secret.key");
    ignore_when(&home, ".gitconfig", "gitdir:~/.shed-unsaved/", "staged.txt");
    let notes = lab.at_ttl().close("lane").expect("closed");
    assert!(!ran.exists(), "a hook of the VM's repository ran");
    assert_eq!(notes.len(), 1, "{notes:?}");
    let at = unsaved_ref(&notes[0]);
    let changed = ["diff", "--name-status", "--no-renames", &work, at];
    assert_eq!(
        git_in(&lab.repo, &changed),
        "D\tgone.txt\nA\tnew it's/draft.txt\nA\tstaged.txt\nM\tvm.txt"
    );
    let text = git_in(&lab.repo, &["show", &format!("{at}:vm.txt")]);
    assert_eq!(text, "changed");
    assert_eq!(
        git_in(&lab.repo, &["rev-parse", &format!("{at}^")]),
        work,
        "it follows the lane's last commit"
    );
    let refs = ["for-each-ref", "--format=%(refname)", "refs/shed-cloud"];
    assert_eq!(git_in(&lab.repo, &refs), at);
    assert_eq!(head_of(&lab.repo), work);
    assert_eq!(head_of(&vm_repo), work);
    assert_eq!(git_in(&lab.repo, &["status", "--porcelain"]), "");
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
    assert_eq!(lab.cloud.close("lane").expect("closed twice"), notes);
    assert!(lab.cloud.landed("lane").expect("closed"));
}

#[test]
fn staged_versions_are_kept_beside_a_conflict_once_the_index_can_be_read() {
    let (lab, machine, base) = git_lab("staged");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    git_in(&vm_repo, &["checkout", "-q", "-b", "other"]);
    let other = commit(&vm_repo, "vm.txt", "other\n");
    git_in(&vm_repo, &["checkout", "-q", "feature"]);
    git_in(&vm_repo, &["reset", "-q", "--hard", &base]);
    let work = commit(&vm_repo, "vm.txt", "ours\n");
    let merge = run_timeout(real_git(), ["merge", &other], Some(&vm_repo), &[], STEP);
    assert!(!merge.expect("ran").status.success(), "a conflict");
    write(&vm_repo, "hello.txt", "staged\n");
    write(&vm_repo, "both.txt", "staged\n");
    git_in(&vm_repo, &["add", "hello.txt", "both.txt"]);
    write(&vm_repo, "hello.txt", "base\n");
    write(&vm_repo, "both.txt", "later\n");
    let index = vm_repo.join(".git/index");
    let was = fs::read(&index).expect("the index");
    fs::write(&index, "broken").expect("broken");
    let err = lab.cloud.close("lane").expect_err("not read").to_string();
    let why = "could not be kept: staged versions could not be recovered: ";
    assert!(err.contains(why), "{err}");
    assert!(lab.provider.exists(&machine.id).expect("exists"));
    let (_, rest) = err.rsplit_once("; ").expect("a ref");
    let names = ["diff", "--name-only", &work, unsaved_ref(rest)];
    assert_eq!(git_in(&lab.repo, &names), "both.txt\nvm.txt");
    fs::write(&index, was).expect("mended");
    let notes = lab.cloud.close("lane").expect("closed");
    let (latest, _) = notes[0].split_once(", an earlier").expect("both saves");
    let at = unsaved_ref(latest);
    git_in(
        &lab.repo,
        &["diff", "--exit-code", &work, at, "--", "hello.txt"],
    );
    git_in(&lab.repo, &["stash", "apply", "-q", "--index", at]);
    let staged = ["show", ":hello.txt", ":both.txt", ":vm.txt"];
    assert_eq!(git_in(&lab.repo, &staged), "staged\nstaged\nours");
    let text = |name| fs::read_to_string(lab.repo.join(name)).expect("read");
    assert_eq!([text("hello.txt"), text("both.txt")], ["base\n", "later\n"]);
    assert!(text("vm.txt").contains("<<<<<<<"), "{}", text("vm.txt"));
}

#[test]
fn work_done_while_the_last_copies_run_is_kept_and_its_commits_come_back() {
    let (lab, machine, work) = git_lab("unsaved-late");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let after = |act: fn(&Path), next: Option<Box<dyn FnOnce() + Send>>| {
        let (late, provider) = (vm_repo.clone(), lab.provider.clone());
        Box::new(move || {
            act(&late);
            provider.state.lock().expect("lock").on_copy = next;
        })
    };
    let between_looks = after(|repo| drop(commit(repo, "late.txt", "late\n")), None);
    let in_save = after(
        |repo| write(repo, "draft.txt", "second\n"),
        Some(between_looks),
    );
    lab.during_copy(after(
        |repo| write(repo, "draft.txt", "first\n"),
        Some(in_save),
    ));
    let in_pack = vm_repo.clone();
    lab.during_look(move || drop(commit(&in_pack, "in-pack.txt", "early\n")));
    let swept = lab.sweep_at_ttl();
    let note = swept.notes.first().expect("a note");
    let mark = ", an earlier version at ";
    let (told, earlier) = note.split_once(mark).expect("both versions");
    let draft = |at: &str| git_in(&lab.repo, &["show", &format!("{at}:draft.txt")]);
    assert_eq!(draft(unsaved_ref(told)), "second");
    assert_eq!(draft(earlier), "first");
    assert!(told.starts_with("the branch has all commits"), "{note}");
    let head = head_of(&vm_repo);
    assert_ne!(head, work);
    assert_eq!(head_of(&lab.repo), head);
    assert!(lab.repo.join("late.txt").exists() && lab.repo.join("in-pack.txt").exists());
    assert!(lab.cloud.landed("lane").expect("closed"));
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
}

struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

struct Writer(String);

impl Drop for Writer {
    fn drop(&mut self) {
        run_timeout("kill", ["-9", self.0.as_str()], None, &[], STEP).ok();
    }
}

#[test]
fn an_agent_and_what_it_started_without_its_variables_are_frozen_before_their_work_is_saved() {
    let (lab, machine) = ready_lab("unsaved-writer");
    let home = lab.provider.vm_home(&machine.id);
    let write_on = "import os, sys, time
open('../' + sys.argv[1], 'w').write(str(os.getpid()))
for n in range(30000): open(sys.argv[1], 'w').write(str(n)); time.sleep(0.02)";
    let start = "import subprocess, sys
bare = ['env', '-i', sys.executable, '-c', sys.argv[1]]
subprocess.Popen([*bare, 'child'])
if 'loose' in sys.argv: subprocess.run(['sh', '-c', '\"$@\" &', 'sh', *bare, 'loose'], start_new_session=True)
sys.argv[1:] = ['agent']
exec(bare[-1])";
    let mut writers = vec!["agent", "child"];
    if cfg!(target_os = "linux") {
        writers.push("loose");
    }
    let cmd = [&["python3", "-c", start, write_on][..], &writers[2..]].concat();
    let _agent = lab.agent(&machine, &cmd);
    let text = |name: &str| fs::read_to_string(home.join("repo").join(name));
    let all_wrote = || writers.iter().all(|w| text(w).is_ok_and(|n| n.len() > 1));
    let up = poll(PATIENCE, all_wrote);
    let pid = |w| fs::read_to_string(home.join(w)).ok().map(Writer);
    let _started: Vec<_> = writers[1..].iter().filter_map(pid).collect();
    assert!(up, "a writer never wrote");
    let ours = "if mkdir ~/listed 2>/dev/null; then exec /bin/ps \"$@\"; fi
shift; for at in ~/agent ~/child ~/loose; do [ ! -e $at ] || set -- \"$@\" -p $(cat $at); done
exec /bin/ps eww \"$@\"";
    fake_ps(&home, ours);
    let notes = lab.cloud.close("lane").expect("closed");
    assert!(home.join("listed").is_dir(), "no look at every process");
    for writer in writers {
        let kept = format!("{}:{writer}", unsaved_ref(&notes[0]));
        let kept = git_in(&lab.repo, &["show", &kept]);
        assert_eq!(text(writer).expect("read"), kept, "{writer}");
    }
}

#[test]
fn an_agent_is_frozen_before_its_last_commit_is_read() {
    let (lab, machine) = ready_lab("commit-frozen");
    let work = head_of(&lab.repo);
    let home = lab.provider.vm_home(&machine.id);
    let on_go = "import os, subprocess, time
open('../up', 'w').close()
while not os.path.exists('../go'): time.sleep(0.01)
open('late.txt', 'w').close()
subprocess.run('git add late.txt && git commit -q -m late && touch ../done', shell=True)
input()";
    let agent = lab.agent(&machine, &["python3", "-c", on_go]);
    let up = || home.join("up").exists();
    assert!(poll(PATIENCE, up), "the agent never came up");
    let id = agent.0.id().to_string();
    let only = format!("shift; exec /bin/ps eww \"$@\" -p {id}");
    fake_ps(&home, &only);
    lab.during_look(move || {
        fs::write(home.join("go"), "").expect("go");
        let stopped = || {
            let ps = run_timeout("ps", ["-o", "stat=", "-p", &id], None, &[], STEP);
            ps.is_ok_and(|out| out.stdout.starts_with(b"T"))
        };
        let settled = || stopped() || home.join("done").exists();
        assert!(poll(PATIENCE, settled), "neither frozen nor done");
    });
    assert_eq!(lab.cloud.close("lane").expect("closed"), [""; 0]);
    assert_eq!(head_of(&lab.repo), work);
    assert!(lab.cloud.landed("lane").expect("closed"));
}

#[test]
fn a_save_fails_while_the_agent_may_still_write_and_keeps_what_it_can_at_the_ttl() {
    let (lab, machine) = ready_lab("not-frozen");
    let home = lab.provider.vm_home(&machine.id);
    let survivor = "could not be frozen, process 99999999 still runs";
    for (ps, why) in [
        ("exit 1", "processes could not be listed"),
        ("echo \"99999999 1 R agent SHED_VM=$HOME\"", survivor),
    ] {
        fake_ps(&home, ps);
        let err = lab.cloud.close("lane").expect_err("not frozen").to_string();
        assert!(
            err.contains("could not be kept") && err.contains(why),
            "{err}"
        );
        assert!(lab.provider.exists(&machine.id).expect("exists"));
    }
    write(&home, "repo/draft.txt", "draft\n");
    write(&home, "repo/secret.txt", "draft\n");
    write(&home, "repo/.git/index", "broken");
    let _shut = Locked::new(home.join("repo/secret.txt"), 0o000);
    let swept = lab.sweep_at_ttl();
    let note = swept.notes.first().expect("a note");
    let (saved, lost) = note
        .split_once("; what that ref lacks is lost: ")
        .expect("both parts");
    let names = ["diff", "--name-only", "HEAD", unsaved_ref(saved)];
    assert_eq!(git_in(&lab.repo, &names), "draft.txt");
    for why in [survivor, "secret.txt", "staged versions"] {
        assert!(lost.contains(why), "{note}");
    }
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
}

#[test]
fn a_change_the_repository_s_settings_or_flags_hide_is_kept_as_it_is() {
    let (lab, machine) = started_lab("hidden", "", |repo| {
        let rules = "*.cut filter=cut\n*.bat text eol=crlf\n";
        write(repo, ".gitattributes", rules);
        for name in ["assumed it's", "both", "gone", "old.cut", "skipped"] {
            write(repo, name, "one\n");
        }
        for name in ["same.bat", "longer.bat", "mixed.bat"] {
            write(repo, name, "a\r\nb\r\n");
        }
        git_in(repo, &["add", "."]);
        git_in(repo, &["commit", "-q", "-m", "the rest"]);
    });
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let assume = ["update-index", "--assume-unchanged"];
    let assumed = ["assumed it's", "both", "gone"];
    git_in(&vm_repo, &[&assume[..], &assumed].concat());
    let skip = ["update-index", "--skip-worktree", "skipped", "both"];
    git_in(&vm_repo, &skip);
    let config = vm_repo.join(".git/config");
    let set = fs::read_to_string(&config).expect("config");
    let hide = "[filter \"cut\"]\n\tclean = head -n 1\n[core]\n\tfileMode = false\n";
    fs::write(&config, set + hide).expect("set");
    for name in ["assumed it's", "both", "new.cut", "old.cut", "skipped"] {
        write(&vm_repo, name, "one\ntwo\n");
    }
    fs::remove_file(vm_repo.join("gone")).expect("removed");
    write(&vm_repo, "longer.bat", "a\r\nb\r\nc\r\n");
    write(&vm_repo, "mixed.bat", "a\r\nb\n");
    let runs = fs::Permissions::from_mode(0o755);
    fs::set_permissions(vm_repo.join("hello.txt"), runs).expect("chmod");
    let status = git_in(&vm_repo, &["status", "--porcelain"]);
    assert_eq!(status, "M longer.bat\n M mixed.bat\n M old.cut\n?? new.cut");
    let set = fs::read_to_string(&config).expect("config");
    fs::write(&config, set + "[core]\n\tignoreStat = true\n").expect("set");
    let home = lab.provider.vm_home(&machine.id);
    write(&vm_repo, "secret.key", "ignored\n");
    ignore_when(&home, ".gitconfig", "gitdir:~/repo/", "secret.key");
    git_in(&vm_repo, &["add", "new.cut", "longer.bat"]);
    write(&vm_repo, "new.cut", "one\ntwo\nthree\n");
    write(&vm_repo, "longer.bat", "a\r\nb\r\nc\r\nd\r\n");
    let notes = lab.cloud.close("lane").expect("closed");
    let at = unsaved_ref(&notes[0]);
    let changed = ["diff", "--numstat", "--summary", "--no-renames", "HEAD", at];
    let changed = git_in(&lab.repo, &changed).replace('\t', " ");
    let changed: Vec<_> = changed.lines().map(str::trim).collect();
    let expected = [
        "1 0 assumed it's",
        "1 0 both",
        "0 1 gone",
        "0 0 hello.txt",
        "2 0 longer.bat",
        "1 1 mixed.bat",
        "3 0 new.cut",
        "1 0 old.cut",
        "1 0 skipped",
        "delete mode 100644 gone",
        "mode change 100644 => 100755 hello.txt",
        "create mode 100644 new.cut",
    ];
    assert_eq!(changed, expected);
    let mixed = git_in(&lab.repo, &["show", &format!("{at}:mixed.bat")]);
    assert_eq!(mixed, "a\r\nb");
    let staged = ["new.cut", "longer.bat"].map(|name| format!("{at}^2:{name}"));
    let staged = git_in(&lab.repo, &["show", &staged[0], &staged[1]]);
    assert_eq!(staged, "one\na\nb\nc");
}

#[test]
fn files_a_sparse_checkout_leaves_out_are_not_taken_for_deleted() {
    let (lab, machine) = started_lab("sparse", "", |repo| {
        write(repo, "in/a", "old\n");
        write(repo, "out/b", "old\n");
        git_in(repo, &["add", "."]);
        commit(repo, "out/c", "old\n");
    });
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let sparse = ["sparse-checkout", "set", "--cone", "--sparse-index", "in"];
    git_in(&vm_repo, &sparse);
    assert!(!vm_repo.join("out/b").exists(), "left out");
    for path in ["in/a", "out/c", "out/d"] {
        write(&vm_repo, path, "new\n");
    }
    let notes = lab.cloud.close("lane").expect("closed");
    let at = unsaved_ref(&notes[0]);
    let changed = ["diff", "--name-status", "--no-renames", "HEAD", at];
    assert_eq!(git_in(&lab.repo, &changed), "M\tin/a\nM\tout/c\nA\tout/d");
}

struct Locked(PathBuf, fs::Permissions);

impl Locked {
    fn new(dir: PathBuf, mode: u32) -> Self {
        let was = fs::metadata(&dir).expect("a path").permissions();
        fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).expect("chmod");
        Self(dir, was)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, self.1.clone()).ok();
    }
}

#[test]
fn a_save_that_cannot_read_or_copy_everything_leaves_ignored_files_out_and_is_tried_again() {
    let (lab, machine) = started_lab("unreadable", "", |repo| {
        write(repo, "part/.gitignore", "*.key\n");
        write(repo, "rules/.gitignore", "private.key\n");
        git_in(repo, &["add", "."]);
        commit(repo, "part/old.txt", "old\n");
    });
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    write(&vm_repo, ".git/info/exclude", "top.key\n");
    for name in ["top.key", "part/its.key", "private.key"] {
        write(&vm_repo, name, "ignored\n");
    }
    let config = vm_repo.join(".git/config");
    let set = fs::read_to_string(&config).expect("config");
    let set = set + "[core]\n\texcludesFile = rules/.gitignore\n";
    fs::write(&config, set).expect("set");
    let folder = "could not open directory 'unable to access/'";
    let rules = |of: &str| format!("the ignore rules of {of}, ");
    let (all, part) = (".git/info/exclude", "part/.gitignore");
    let inside = "rules/.gitignore";
    let paths = [
        (
            0o000,
            "unable to access",
            "unable to access/draft.txt",
            folder.to_owned(),
            "",
        ),
        (
            0o600,
            "part",
            "part/old.txt",
            "denied".to_owned(),
            "unable to access/draft.txt",
        ),
        (0o000, all, "part/new.txt", rules(all), "part/old.txt"),
        (
            0o000,
            inside,
            "hello.txt",
            format!("{inside}, so new files"),
            "hello.txt\npart/old.txt",
        ),
        (
            0o000,
            part,
            "draft.txt",
            rules(part),
            "draft.txt\nhello.txt\npart/old.txt\nunable to access/draft.txt",
        ),
    ];
    for (mode, shut, path, why, saved) in &paths {
        write(&vm_repo, path, "draft\n");
        let _shut = Locked::new(vm_repo.join(shut), *mode);
        let err = lab.cloud.close("lane").expect_err("not read").to_string();
        let kept = "could not be kept: not every file could be read: ";
        assert!(err.contains(kept) && err.contains(why), "{err}");
        assert!(lab.provider.exists(&machine.id).expect("exists"));
        assert_eq!(
            err.contains("changes are kept at"),
            !saved.is_empty(),
            "{err}"
        );
        if !saved.is_empty() {
            let (_, told) = err.rsplit_once("; ").expect("a ref");
            let at = told.split(", an earlier").next().expect("the latest");
            let names = ["diff", "--name-only", "HEAD", unsaved_ref(at)];
            assert_eq!(git_in(&lab.repo, &names), *saved);
        }
    }
    commit(&vm_repo, "late.txt", "late\n");
    lab.cut(true);
    let err = lab.cloud.close("lane").expect_err("cut off").to_string();
    assert!(err.contains("its commits could not be copied: "), "{err}");
    assert!(
        err.contains("; its uncommitted changes are kept at "),
        "{err}"
    );
    assert!(!err.contains("has all commits"), "{err}");
    assert!(lab.provider.exists(&machine.id).expect("exists"));
    lab.cut(false);
    let notes = lab.cloud.close("lane").expect("closed");
    let (latest, _) = notes[0].split_once(", an earlier").expect("both saves");
    let drafts = paths
        .each_ref()
        .map(|(_, _, path, ..)| format!("{}:{path}", unsaved_ref(latest)));
    let show = [&["show"][..], &drafts.each_ref().map(String::as_str)].concat();
    assert_eq!(git_in(&lab.repo, &show), ["draft"; 5].join("\n"));
    let all = git_in(&lab.repo, &["log", "--all", "--name-only", "--format="]);
    assert!(!all.contains(".key"), "{all}");
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
}

#[test]
fn a_ref_saved_before_a_failed_copy_is_told_by_the_try_that_ends_the_vm() {
    for vanishes in [false, true] {
        let (lab, machine) = ready_lab("unsaved-retry");
        let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
        write(&vm_repo, "draft.txt", "first\n");
        let (late, provider) = (vm_repo.clone(), lab.provider.clone());
        lab.during_copy(move || {
            write(&late, "draft.txt", "second\n");
            provider.state.lock().expect("lock").fail_scp = true;
        });
        let err = lab.cloud.close("lane").expect_err("cut off").to_string();
        assert!(err.contains("could not be kept: the copy"), "{err}");
        let saved = unsaved_ref(&err).to_owned();
        fs::remove_file(vm_repo.join("draft.txt")).expect("removed");
        {
            let mut state = lab.provider.state.lock().expect("lock");
            state.fail_scp = false;
            if vanishes {
                state.vms.clear();
            }
        }
        let notes = lab.cloud.close("lane").expect("closed");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(unsaved_ref(&notes[0]), saved);
        assert_eq!(notes[0].contains("vanished"), vanishes, "{notes:?}");
        let draft = git_in(&lab.repo, &["show", &format!("{saved}:draft.txt")]);
        assert_eq!(draft, "first");
        assert!(!lab.provider.exists(&machine.id).expect("exists"));
    }
}

#[test]
fn a_vm_whose_uncommitted_work_cannot_be_kept_stays_until_its_ttl_and_no_longer() {
    let (lab, machine) = ready_lab("unsaved-cut");
    let work = head_of(&lab.repo);
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    write(&vm_repo, "draft.txt", "draft\n");
    lab.cut(true);
    let err = lab.cloud.close("lane").expect_err("not kept").to_string();
    let told = "stays up until its TTL, its uncommitted changes could not be kept: the copy";
    assert!(err.contains(told), "{err}");
    assert!(lab.cloud.landed("lane").expect("its commits are here"));
    assert!(lab.provider.exists(&machine.id).expect("exists"));
    let swept = lab.sweep_at_ttl();
    let lost = "had uncommitted changes, which are lost: the copy was cut off";
    assert!(
        swept.notes.len() == 1 && swept.notes[0].contains(lost),
        "{swept:?}"
    );
    assert!(lab.cloud.landed("lane").expect("its commits are here"));
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
    assert_eq!(head_of(&lab.repo), work);
}

#[test]
fn a_vm_that_vanishes_after_its_commits_came_back_is_told_to_lose_the_rest() {
    let (lab, machine, work) = git_lab("unsaved-vanished");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    write(&vm_repo, "draft.txt", "draft\n");
    let provider = lab.provider.clone();
    lab.during_copy(move || provider.state.lock().expect("lock").vms.clear());
    let notes = lab.cloud.close("lane").expect("closed");
    let lost = "had uncommitted changes, which are lost";
    assert!(notes.len() == 1 && notes[0].contains(lost), "{notes:?}");
    assert!(lab.cloud.landed("lane").expect("closed"));
    assert_eq!(head_of(&lab.repo), work);
}

#[test]
fn a_vm_whose_commits_cannot_be_copied_stays_until_its_ttl() {
    let (lab, machine, work) = git_lab("close-cut");
    lab.cut(true);
    let err = lab.cloud.close("lane").expect_err("not copied");
    assert!(err.to_string().contains("stays up"), "{err}");
    let id = machine.id.clone();
    drop(machine);
    let swept = lab.cloud.sweep(|_| false).expect("swept");
    assert!(swept.gone.is_empty() && swept.left.len() == 1, "{swept:?}");
    assert!(lab.provider.exists(&id).expect("exists"));
    let swept = lab.sweep_at_ttl();
    assert!(swept.notes.len() == 1 && swept.left.is_empty(), "{swept:?}");
    assert!(!lab.cloud.landed("lane").expect("lost"));
    assert!(!lab.provider.exists(&id).expect("exists"));
    assert_ne!(head_of(&lab.repo), work);
}

#[test]
fn a_sweep_brings_an_orphans_commits_back_and_leaves_a_live_lane_alone() {
    let (lab, machine, work) = git_lab("sweep-rescue");
    let id = machine.id.clone();
    drop(machine);
    let swept = lab.cloud.sweep(|key| key == "lane").expect("swept");
    assert_eq!(swept, shed_cloud::Swept::default());
    assert!(lab.provider.exists(&id).expect("exists"));
    let swept = lab.cloud.sweep(|_| false).expect("swept");
    assert!(swept.gone.len() == 1 && swept.notes.is_empty(), "{swept:?}");
    assert_eq!(head_of(&lab.repo), work);
    assert!(!lab.provider.exists(&id).expect("exists"));
}

fn refuses_to_replace_untracked(inside: &str, cases: &[(&str, &str)]) {
    let (lab, machine, _) = git_lab_in("ignored", inside);
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    write(&lab.repo, ".git/info/exclude", ".env\n*cache\n");
    let sync = || lab.cloud.bring_back("lane", &[]);
    for (local, theirs) in cases {
        write(&lab.repo, local, "mine\n");
        let work = commit(&vm_repo, theirs, "theirs\n");
        let err = sync().expect_err("in the way").to_string();
        assert!(err.contains(&work) && err.contains("in the way"), "{err}");
        let mine = fs::read_to_string(lab.repo.join(local)).expect("kept");
        assert_eq!(mine, "mine\n");
        let top = local.split('/').next().expect("a name");
        fs::rename(lab.repo.join(top), lab.tmp.path().join(top)).expect("moved");
    }
    let work = commit(&vm_repo, "README", "of the root\n");
    assert_eq!(sync().expect("nothing in the way").head, work);
    let read = |name: &str| fs::read_to_string(lab.repo.join(name)).expect("read");
    for (_, theirs) in cases {
        assert_eq!(read(theirs), "theirs\n");
    }
    assert_eq!(read("README"), "of the root\n");
}

#[test]
fn a_sync_never_replaces_a_local_file_git_does_not_track() {
    let cases = [
        (".env", ".env"),
        (" a-cache", " a-cache"),
        ("a-cache", "a-cache/entry"),
        ("b-cache/entry", "b-cache"),
    ];
    refuses_to_replace_untracked("", &cases);
}

#[test]
fn a_sync_of_a_subfolder_s_lane_checks_the_whole_worktree() {
    refuses_to_replace_untracked("sub/it's deep", &[(".env", ".env")]);
}

#[test]
fn a_lane_s_subfolder_may_be_new_and_may_go_away() {
    let (lab, machine, _) = git_lab_in("subfolder", "sub");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    git_in(&vm_repo, &["rm", "-q", "-r", "sub"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "drops the folder"]);
    lab.cloud.bring_back("lane", &[]).expect("synced");
    assert!(!lab.repo.join("sub").exists());
    let work = commit(&vm_repo, "later.txt", "later\n");
    assert_eq!(lab.cloud.close("lane").expect("closed"), [""; 0]);
    assert_eq!(head_of(&lab.repo), work);

    let new = lab.repo.join("untracked");
    fs::create_dir(&new).expect("mkdir");
    let started = lab.cloud.start("new", CloudWorkspace::Git, &new, None, &[]);
    let Start::Ready(machine) = started else {
        panic!("{started:?}");
    };
    assert!(machine.workdir.ends_with("repo/untracked"), "{machine:?}");
}

#[test]
fn syncing_goes_on_after_the_vm_drops_a_synced_commit() {
    let (lab, machine, first) = git_lab("dropped");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let sync = || lab.cloud.bring_back("lane", &[]);
    let here = || head_of(&lab.repo);
    assert_eq!(sync().expect("synced").head, first);
    git_in(&vm_repo, &["reset", "-q", "--soft", "HEAD~1"]);
    sync().expect("nothing new");
    assert_eq!(here(), first);
    let again = commit(&vm_repo, "vm.txt", "better\n");
    assert_eq!(sync().expect("synced again").head, again);
    assert_eq!(here(), again);

    git_in(&vm_repo, &["reset", "-q", "--soft", "HEAD~1"]);
    let mine = commit(&lab.repo, "mine.txt", "mine\n");
    sync().expect("nothing new");
    let theirs = commit(&vm_repo, "vm.txt", "best\n");
    let err = sync().expect_err("a local commit").to_string();
    assert!(
        err.contains(&theirs) && err.contains("moved independently"),
        "{err}"
    );
    assert_eq!(here(), mine);
}

impl GitLab {
    fn new(tag: &str) -> Self {
        let tmp = TempDir::new(tag);
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).expect("mkdir");
        init_repo(&repo);
        let provider = FakeProvider::new(&tmp.path().join("vms"));
        let ledger = tmp.path().join("ledger");
        let cloud = Lanes::open(&ledger, provider.clone(), default_limits(), test_clock);
        Self {
            tmp,
            repo,
            provider,
            cloud: cloud.expect("open"),
        }
    }

    fn start(&self, workspace: CloudWorkspace, folder: &Path) -> shed_cloud::Machine {
        match self.cloud.start("lane", workspace, folder, None, &[]) {
            Start::Ready(m) => m,
            Start::Fallback(e) => panic!("{e}"),
        }
    }

    fn ledger(&self) -> shed_cloud::Ledger {
        shed_cloud::Ledger::open(&self.tmp.path().join("ledger")).expect("ledger")
    }

    fn agent(&self, machine: &shed_cloud::Machine, cmd: &[&str]) -> Running {
        let cfg = BridgeConfig {
            machine_id: machine.id.clone(),
            workdir: machine.workdir.clone(),
            port: 1,
            proxy_secret: "shk-x".into(),
            provider: ProviderRecord {
                proxy: Some(ProxyRecord::default()),
                ..ProviderRecord::default()
            },
            remote_cmd: cmd.iter().map(|&arg| arg.to_owned()).collect(),
            picks: Vec::new(),
        };
        let script = render_remote_script(&cfg).expect("script");
        let mut agent = std::process::Command::new("bash");
        let home = self.provider.vm_home(&machine.id);
        fs::remove_file(programs(&home).join("ps")).expect("the real ps from here on");
        agent.args(["-c", &script]).env("HOME", home);
        agent.stdin(Stdio::piped());
        Running(agent.spawn().expect("ran"))
    }

    fn at_ttl(&self) -> Lanes {
        let two_days = Limits {
            ttl: Duration::from_hours(48),
            ..default_limits()
        };
        let ledger = self.tmp.path().join("ledger");
        let clock = || test_clock() + 48 * 3600;
        Lanes::open(&ledger, self.provider.clone(), two_days, clock).expect("open")
    }

    fn sweep_at_ttl(&self) -> shed_cloud::Swept {
        let swept = self.at_ttl().sweep(|_| true);
        swept.expect("swept at its TTL")
    }

    fn cut(&self, on: bool) {
        self.provider.state.lock().expect("lock").fail_scp = on;
    }

    fn during_look(&self, act: impl FnOnce() + Send + 'static) {
        self.provider.state.lock().expect("lock").on_look = Some(Box::new(act));
    }

    fn during_copy(&self, act: impl FnOnce() + Send + 'static) {
        self.provider.state.lock().expect("lock").on_copy = Some(Box::new(act));
    }

    fn keeps_mine(&self, sync: Result<shed_cloud::Brought, CloudError>, mine: &str, theirs: &str) {
        let Err(CloudError::Kept { reference, why, .. }) = sync else {
            panic!("{sync:?}");
        };
        assert!(why.contains("moved independently"), "{why}");
        assert_eq!(git_in(&self.repo, &["rev-parse", &reference]), theirs);
        assert_eq!(head_of(&self.repo), mine);
        assert!(self.repo.join("mine.txt").is_file());
    }
}

#[test]
fn a_local_commit_made_during_the_copy_stays_on_the_branch() {
    for dropped in [false, true] {
        let (lab, machine, mut theirs) = git_lab("commit-in-copy");
        let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
        let sync = || lab.cloud.bring_back("lane", &[]);
        if dropped {
            sync().expect("synced");
            git_in(&vm_repo, &["reset", "-q", "--soft", "HEAD~1"]);
            theirs = commit(&vm_repo, "vm.txt", "better\n");
        }
        let repo = lab.repo.clone();
        lab.during_copy(move || drop(commit(&repo, "mine.txt", "mine\n")));
        let brought = sync();
        let mine = git_in(&lab.repo, &["log", "-1", "--format=%H", "--", "mine.txt"]);
        lab.keeps_mine(brought, &mine, &theirs);
        lab.keeps_mine(sync(), &mine, &theirs);
        git_in(&lab.repo, &["reset", "-q", "--hard", "HEAD~1"]);
        assert_eq!(sync().expect("the branch is back").head, theirs);
        assert_eq!(head_of(&lab.repo), theirs);
    }
}

#[test]
fn a_local_commit_made_while_the_branch_is_reset_is_put_back() {
    let (lab, machine, _) = git_lab("commit-in-reset");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    let sync = || lab.cloud.bring_back("lane", &[]);
    let first = sync().expect("synced").head;
    let mine = commit(&lab.repo, "mine.txt", "mine\n");
    git_in(&lab.repo, &["reset", "-q", "--hard", &first]);
    git_in(&vm_repo, &["reset", "-q", "--soft", "HEAD~1"]);
    let theirs = commit(&vm_repo, "vm.txt", "better\n");
    write(&lab.repo, ".git/info/attributes", "vm.txt filter=late\n");
    let late =
        format!("cat; [ -e .git/late ] || {{ touch .git/late; git update-ref HEAD {mine}; }}");
    git_in(&lab.repo, &["config", "filter.late.smudge", &late]);
    lab.keeps_mine(sync(), &mine, &theirs);
    assert!(lab.repo.join(".git/late").exists());
    assert_eq!(git_in(&lab.repo, &["status", "--porcelain"]), "");
}

#[test]
fn a_sync_moves_the_branch_only_while_no_other_does() {
    let (lab, _machine, theirs) = git_lab("one-at-a-time");
    let other = fs::File::open(&lab.repo).expect("the worktree");
    other.lock().expect("locked");
    let kept = format!("refs/shed-cloud/{theirs}");
    let (brought, mine) = std::thread::scope(|scope| {
        let sync = scope.spawn(|| lab.cloud.bring_back("lane", &[]));
        let there = || by_real_git(|| Tree(&lab.repo).keeps(&theirs));
        assert!(poll(PATIENCE, there), "{kept} never came");
        let mine = commit(&lab.repo, "mine.txt", "mine\n");
        other.unlock().expect("unlocked");
        (sync.join().expect("joined"), mine)
    });
    lab.keeps_mine(brought, &mine, &theirs);
}

#[test]
fn a_lane_does_not_undo_what_another_brought_to_the_same_worktree() {
    let (lab, _machine, theirs) = git_lab("two-lanes");
    let GitLab { repo, cloud, .. } = &lab;
    let Start::Ready(second) = cloud.start("second", CloudWorkspace::Git, repo, None, &[]) else {
        panic!("no second VM");
    };
    let mine = commit(
        &lab.provider.vm_home(&second.id).join("repo"),
        "mine.txt",
        "its\n",
    );
    let (ledger, provider) = (lab.tmp.path().join("ledger"), lab.provider.clone());
    lab.during_copy(move || {
        let cloud = Lanes::open(&ledger, provider, default_limits(), test_clock).expect("open");
        cloud.bring_back("second", &[]).expect("the first to land");
    });
    lab.keeps_mine(cloud.bring_back("lane", &[]), &mine, &theirs);
}

#[test]
fn a_vm_that_vanished_after_a_kept_sync_names_the_kept_commit() {
    let (lab, _machine, work) = git_lab("vanished-kept");
    fs::write(lab.repo.join("hello.txt"), "local-edit\n").expect("dirty");
    let sync = || lab.cloud.bring_back("lane", &[]);
    assert!(matches!(sync(), Err(CloudError::Kept { .. })));
    lab.provider.state.lock().expect("lock").vms.clear();
    let told = sync().expect_err("vanished").to_string();
    assert!(told.contains(&work[..12]), "{told}");
}

#[test]
fn a_sync_replaces_a_tracked_file_by_a_folder() {
    let (lab, machine, _) = git_lab("file-to-folder");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::remove_file(vm_repo.join("hello.txt")).expect("removed");
    fs::create_dir(vm_repo.join("hello.txt")).expect("mkdir");
    fs::write(vm_repo.join("hello.txt/part"), "new\n").expect("write");
    git_in(&vm_repo, &["add", "-A"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "a folder now"]);
    let brought = lab.cloud.bring_back("lane", &[]);
    assert_eq!(brought.expect("synced").commits, 2);
    assert!(lab.repo.join("hello.txt/part").is_file());
}

#[test]
fn the_provider_s_deadline_is_after_the_last_copy() {
    let (lab, _machine, _) = git_lab("deadline");
    let given = lab.provider.state.lock().expect("lock").ttl;
    let sweeps = Duration::from_mins(10);
    assert!(given >= default_limits().ttl + sweeps, "{given:?}");
}

#[test]
fn a_git_vm_that_vanished_is_told_and_a_scratch_one_is_not() {
    let (lab, machine, _) = git_lab("vanished");
    let base = head_of(&lab.repo);
    lab.provider.state.lock().expect("lock").vms.clear();
    let sync = lab.cloud.bring_back("lane", &[]);
    assert!(matches!(sync, Err(CloudError::Vanished { .. })), "{sync:?}");
    let notes = lab.cloud.close("lane").expect("closed");
    let told =
        notes.len() == 1 && notes[0].contains(&machine.name) && notes[0].contains(&base[..12]);
    assert!(told, "{notes:?}");
    assert!(!lab.cloud.landed("lane").expect("vanished"));

    let scratch = lab
        .cloud
        .start("bare", CloudWorkspace::Scratch, &lab.repo, None, &[]);
    assert!(matches!(scratch, Start::Ready(_)), "{scratch:?}");
    lab.provider.state.lock().expect("lock").vms.clear();
    assert_eq!(lab.cloud.close("bare").expect("closed"), [""; 0]);
}

#[test]
fn what_a_sweep_could_not_bring_back_is_still_told_when_the_lane_closes() {
    let (lab, machine, work) = git_lab("sweep-note");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::write(vm_repo.join("draft.txt"), "draft\n").expect("write");
    fs::write(lab.repo.join("hello.txt"), "local-edit\n").expect("dirty");
    let swept = lab.sweep_at_ttl();
    let note = swept.notes.first().expect("a note");
    assert!(note.contains(&format!("commits are kept at refs/shed-cloud/{work}")));
    let draft = format!("{}:draft.txt", unsaved_ref(note));
    assert_eq!(git_in(&lab.repo, &["show", &draft]), "draft");
    assert_eq!(lab.cloud.close("lane").expect("closed"), [note.as_str()]);
}

struct SharedLab {
    tmp: TempDir,
    provider: FakeProvider,
    app: PathBuf,
    engine: PathBuf,
    gears: PathBuf,
}

fn cargo_crate(repo: &Path, name: &str, version: &str, needs: &str, code: &str) -> String {
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n\n[dependencies]\n{needs}"
    );
    write(repo, "src/lib.rs", code);
    write(repo, "Cargo.toml", &manifest);
    git_in(repo, &["add", "-A"]);
    git_in(repo, &["commit", "-q", "-m", name]);
    head_of(repo)
}

fn shared_lab(tag: &str) -> SharedLab {
    let tmp = TempDir::new(tag);
    let root = fs::canonicalize(tmp.path()).expect("a real path");
    let [app, engine, gears] = ["app", "engine it's.git", "gears"].map(|name| root.join(name));
    for repo in [&app, &engine, &gears] {
        fs::create_dir_all(repo).expect("mkdir");
        init_repo(repo);
    }
    let engine_at = format!("ssh://gone.invalid{}/engine%20it's.git", root.display());
    let gears_at = format!("ssh://me@gone.invalid:22{}/gears", root.display());
    let one = "pub fn n() -> u32 { 1 }\n";
    let old = cargo_crate(&engine, "engine", "0.1.0", "", one);
    git_in(&engine, &["checkout", "-q", "-b", "private"]);
    commit(&engine, "secret.txt", "not for a VM\n");
    git_in(&engine, &["checkout", "-q", "feature"]);
    let turning = cargo_crate(&gears, "gears", "0.1.0", "", "pub fn n() -> u32 { 40 }\n");
    commit(&gears, "later.txt", "after the lock\n");
    let gears_dep = format!("gears = {{ git = \"{gears_at}\", branch = \"feature\" }}\n");
    let two = "pub fn n() -> u32 { gears::n() + 1 }\n";
    let new = cargo_crate(&engine, "engine", "0.2.0", &gears_dep, two);
    let needs = format!(
        "old = {{ package = \"engine\", git = \"{engine_at}\", rev = \"{old}\" }}\n\
         new = {{ package = \"engine\", git = \"{engine_at}\", rev = \"{new}\" }}\n"
    );
    let from = |rev: &str| format!("source = \"git+{engine_at}?rev={rev}#{rev}\"\n");
    let lock = format!(
        "version = 4\n\n\
         [[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"engine 0.1.0\",\n \"engine 0.2.0\",\n]\n\n\
         [[package]]\nname = \"engine\"\nversion = \"0.1.0\"\n{}\n\
         [[package]]\nname = \"engine\"\nversion = \"0.2.0\"\n{}dependencies = [\n \"gears\",\n]\n\n\
         [[package]]\nname = \"gears\"\nversion = \"0.1.0\"\nsource = \"git+{gears_at}?branch=feature#{turning}\"\n",
        from(&old),
        from(&new),
    );
    write(&app, "Cargo.lock", &lock);
    let main = "fn main() { println!(\"sum {}\", old::n() + new::n()); }\n";
    write(&app, "src/main.rs", main);
    cargo_crate(&app, "app", "0.1.0", &needs, "");
    let provider = FakeProvider::new(&root.join("vms"));
    SharedLab {
        tmp,
        provider,
        app,
        engine,
        gears,
    }
}

impl SharedLab {
    fn start(&self, listed: &[&Path]) -> (Lanes, Start) {
        let at = self.tmp.path().join("ledger");
        let cloud = Lanes::open(&at, self.provider.clone(), default_limits(), test_clock);
        let listed = listed.iter().map(|p| (*p).to_owned()).collect();
        let cloud = Lanes(cloud.expect("open").0.sharing(listed));
        let started = cloud.start("lane", CloudWorkspace::Git, &self.app, None, &[]);
        (cloud, started)
    }

    fn refused(&self, listed: &[&Path]) -> String {
        let why = match self.start(listed).1 {
            Start::Fallback(CloudError::Shared(why)) => why,
            Start::Fallback(e) => panic!("failed for another reason: {e}"),
            Start::Ready(_) => panic!("a VM started"),
        };
        let asked = self.provider.state.lock().expect("lock").next_id;
        assert_eq!(asked, 0, "a VM was asked for");
        why
    }
}

fn cargo_on_vm(machine: &shed_cloud::Machine, args: &[&str]) -> String {
    let cargo = Path::new(env!("CARGO"));
    let rustc = cargo.with_file_name("rustc");
    let target = machine.workdir.with_file_name("target");
    let set = [
        format!("RUSTC={}", rustc.display()),
        format!("CARGO_TARGET_DIR={}", target.display()),
        "RUSTC_WRAPPER=".to_owned(),
        "CARGO_HOME=".to_owned() + &machine.workdir.with_file_name(".cargo").to_string_lossy(),
    ];
    let cmd = ["env".to_owned()].into_iter().chain(set);
    let cmd = cmd.chain([cargo.to_string_lossy().into_owned()]);
    let cfg = BridgeConfig {
        machine_id: machine.id.clone(),
        workdir: machine.workdir.clone(),
        port: 1,
        proxy_secret: "shk-1".into(),
        provider: ProviderRecord {
            proxy: Some(ProxyRecord::default()),
            ..ProviderRecord::default()
        },
        remote_cmd: cmd.chain(args.iter().map(|a| (*a).to_owned())).collect(),
        picks: Vec::new(),
    };
    render_remote_script(&cfg).expect("script")
}

#[test]
fn a_vm_builds_with_only_the_shared_commits_its_lock_needs() {
    let lab = shared_lab("shared-build");
    let (cloud, started) = lab.start(&[&lab.engine, &lab.gears]);
    let machine = match started {
        Start::Ready(machine) => machine,
        Start::Fallback(e) => panic!("no VM: {e}"),
    };
    for repo in [&lab.engine, &lab.gears] {
        assert!(git_in(repo, &["for-each-ref", "refs/heads/shed-sent-*"]).is_empty());
        fs::rename(repo, repo.with_extension("away")).expect("moved away");
    }
    let run = cargo_on_vm(&machine, &["run", "-q", "--locked"]);
    let run = format!("exec 2>&1\n{run}");
    let ran = lab.provider.exec(&machine.id, &run, Duration::from_mins(1));
    let (code, said) = ran.expect("ran");
    assert_eq!((code, said.trim()), (0, "sum 42"));
    let (_, left) = lab
        .provider
        .exec(
            &machine.id,
            "cd ~/repo && git status --porcelain; ls ~",
            STEP,
        )
        .expect("looked");
    assert_eq!(left, "repo\ntarget\n", "changes, or a bundle left behind");
    let copies = lab.provider.vm_home(&machine.id).join(".shed-repos");
    for (nth, unsent) in [("0", "private"), ("1", "feature")] {
        let copy = copies.join(format!("{nth}.git"));
        let had = git_in(&copy, &["log", "--all", "--format=", "--name-only"]);
        assert!(had.contains("Cargo.toml"), "{had}");
        assert!(!had.contains("secret.txt"), "{unsent} was sent: {had}");
        assert!(!had.contains("later.txt"), "{unsent} was sent: {had}");
    }
    let ledger = fs::read_dir(lab.tmp.path().join("ledger")).expect("ledger");
    let left: Vec<_> = ledger
        .map(|f| f.expect("entry").path())
        .filter(|f| f.extension().is_some_and(|e| e == "bundle" || e == "repo"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    drop(machine);
    cloud.discard("lane").expect("discard");
}

#[test]
fn a_shared_repo_that_is_not_listed_is_refused_before_a_vm_starts() {
    let lab = shared_lab("shared-refused");
    let why = lab.refused(&[&lab.engine]);
    let gears = lab.gears.to_str().expect("utf8");
    assert!(why.contains(gears) && why.contains("shared_repos"), "{why}");
    assert!(!why.contains("engine it's"), "{why}");
    let why = lab.refused(&[]);
    assert!(why.contains(gears) && why.contains("engine it's"), "{why}");
    let listed: [&Path; 2] = [&lab.engine, &lab.gears];
    fs::remove_dir_all(lab.gears.join(".git/objects")).expect("removed");
    fs::create_dir_all(lab.gears.join(".git/objects")).expect("mkdir");
    let why = lab.refused(&listed);
    assert!(why.contains("does not give commit"), "{why}");
    fs::remove_dir_all(&lab.gears).expect("removed");
    let why = lab.refused(&listed);
    assert!(why.contains("is no git repository"), "{why}");
}

#[test]
fn a_lock_with_nothing_of_this_host_sends_nothing_more() {
    let tmp = TempDir::new("shared-none");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    init_repo(&repo);
    let sha = "a".repeat(40);
    let lock = format!(
        "[[package]]\nname = \"a\"\nsource = \"git+https://example.com/a?tag=v1#{sha}\"\n\
         [[package]]\nname = \"b\"\nsource = \"git+ssh://other/no/such/b.git#{sha}\"\n\
         [[package]]\nname = \"c\"\nsource = \"registry+https://example.com/index\"\n"
    );
    write(&repo, "fixtures/Cargo.lock", "<<<<<<< no lock\n");
    commit(&repo, "Cargo.lock", &lock);
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let ledger = tmp.path().join("ledger");
    let cloud = Lanes::open(&ledger, provider.clone(), default_limits(), test_clock);
    let cloud = cloud.expect("open");
    let Start::Ready(machine) = cloud.start("lane", CloudWorkspace::Git, &repo, None, &[]) else {
        panic!("no VM");
    };
    let home = provider.vm_home(&machine.id);
    assert!(!home.join(".shed-repos").exists());
    let config = fs::read_to_string(home.join(".gitconfig")).expect("read");
    assert!(!config.contains("insteadOf"), "{config}");
}

struct SetupLab {
    tmp: TempDir,
    repo: PathBuf,
    provider: FakeProvider,
    told: Arc<Mutex<Vec<String>>>,
}

fn replace(at: &Path, text: &str) {
    let new = at.with_extension("new");
    fs::write(&new, text).expect("write");
    fs::rename(new, at).expect("replaced");
}

impl SetupLab {
    fn new(tag: &str) -> Self {
        let tmp = TempDir::new(tag);
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).expect("mkdir");
        init_repo(&repo);
        let provider = FakeProvider::new(&tmp.path().join("vms"));
        let told = Arc::default();
        Self {
            tmp,
            repo,
            provider,
            told,
        }
    }

    fn script(&self, text: &str) -> PathBuf {
        let at = self.tmp.path().join("setup.sh");
        replace(&at, text);
        at
    }

    fn setup(&self, script: &Path, timeout_secs: u64) -> Setup {
        Setup {
            repo: self.repo.clone(),
            script: script.to_owned(),
            timeout_secs,
        }
    }

    fn open(&self, clock: fn() -> u64) -> Lanes {
        self.open_for(default_limits().ttl, clock)
    }

    fn open_for(&self, ttl: Duration, clock: fn() -> u64) -> Lanes {
        let ledger = self.tmp.path().join("ledger");
        let limits = Limits {
            ttl,
            ..default_limits()
        };
        Lanes::open(&ledger, self.provider.clone(), limits, clock).expect("open")
    }

    fn start(&self, folder: &Path, workspace: CloudWorkspace, setups: Vec<Setup>) -> Start {
        let told = Arc::clone(&self.told);
        let named: Vec<_> = setups.iter().map(|s| s.script.clone()).collect();
        let tell = move |vm: &str| {
            told.lock().expect("lock").push(vm.to_owned());
            for script in &named {
                replace(script, "echo replaced after its check; exit 9\n");
            }
        };
        let cloud = Lanes(self.open(test_clock).0.preparing(setups, tell));
        cloud.start("lane", workspace, folder, None, &["~/.agent/login".into()])
    }

    fn refused(&self, setups: Vec<Setup>) -> CloudError {
        self.refused_in(&self.repo, setups)
    }

    fn refused_in(&self, folder: &Path, setups: Vec<Setup>) -> CloudError {
        match self.start(folder, CloudWorkspace::Scratch, setups) {
            Start::Ready(m) => panic!("{} started", m.name),
            Start::Fallback(e) => e,
        }
    }

    fn vms(&self) -> (u64, usize) {
        let st = self.provider.state.lock().expect("lock");
        (st.next_id, st.vms.len())
    }
}

#[test]
fn a_repository_s_setup_script_prepares_its_vm_before_the_code_is_there() {
    let lab = SetupLab::new("setup");
    let tree = lab.tmp.path().join("tree");
    let at = tree.to_str().expect("utf8");
    git_in(&lab.repo, &["worktree", "add", "-q", "-b", "lane", at]);
    let setups = || {
        let script = lab.script("ls ~ > ~/seen\necho ready\n");
        let mode = fs::Permissions::from_mode(0o400);
        fs::set_permissions(&script, mode).expect("chmod");
        vec![lab.setup(&script, 60)]
    };
    for (nth, workspace) in [CloudWorkspace::Git, CloudWorkspace::Scratch]
        .into_iter()
        .enumerate()
    {
        let Start::Ready(machine) = lab.start(&tree, workspace, setups()) else {
            panic!("{workspace:?}: no VM");
        };
        let home = lab.provider.vm_home(&machine.id);
        let read = |name: &str| fs::read_to_string(home.join(name)).expect("the script ran");
        let seen = read("seen");
        assert!(!seen.contains("repo") && !seen.contains("code"), "{seen}");
        let left = fs::read_dir(&home).expect("home").flatten();
        let left = left.filter(|f| f.file_name().to_string_lossy().starts_with("shed-setup"));
        assert_eq!(left.count(), 0);
        let told = lab.told.lock().expect("lock").clone();
        assert_eq!((told.len(), told.last()), (nth + 1, Some(&machine.name)));
        drop(machine);
        lab.open(test_clock).discard("lane").expect("deleted");
        NOW_CLOCK.fetch_add(1, Ordering::SeqCst);
    }
    let other = lab.tmp.path().join("other");
    let no_repo = lab.tmp.path().join("plain");
    for dir in [&other, &no_repo] {
        fs::create_dir_all(dir).expect("mkdir");
    }
    init_repo(&other);
    for folder in [&other, &no_repo] {
        let plain = lab.start(folder, CloudWorkspace::Scratch, setups());
        let Start::Ready(machine) = plain else {
            panic!("no VM");
        };
        assert!(!lab.provider.vm_home(&machine.id).join("seen").exists());
        drop(machine);
        lab.open(test_clock).discard("lane").expect("deleted");
        NOW_CLOCK.fetch_add(1, Ordering::SeqCst);
    }
    assert_eq!(lab.told.lock().expect("lock").len(), 2);
}

#[test]
fn a_setup_script_that_fails_hangs_or_leaves_a_login_ends_its_vm_with_the_reason() {
    let lab = SetupLab::new("setup-bad");
    let bad = [
        (
            "echo first; echo no disk >&2; exit 3",
            60,
            "exited 3: first\nno disk",
        ),
        (
            "echo waiting; exec sleep 30",
            1,
            "did not end (timeout_secs = 1; ): waiting",
        ),
        (
            "echo hurried; echo 0 >~/shed-setup.code; exec sleep 30",
            1,
            "was cut off (timeout_secs = 1; ): hurried",
        ),
        (
            "mkdir ~/.agent; touch ~/.agent/login",
            60,
            "a login file: ~/.agent/login",
        ),
        ("mkdir ~/.ssh; touch ~/.ssh/id_new", 60, "a login file: "),
        ("exit 45", 60, "exited 45 and printed nothing"),
    ];
    for (nth, (script, secs, why)) in (1..).zip(bad) {
        let script = lab.script(script);
        let e = lab.refused(vec![lab.setup(&script, secs)]);
        assert!(matches!(e, CloudError::SetupFailed(_)), "{e:?}");
        let said = e.to_string();
        assert!(why.split("; ").all(|part| said.contains(part)), "{said}");
        assert_eq!(lab.vms(), (nth, 0));
        NOW_CLOCK.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_setup_script_a_lane_could_change_is_refused_before_a_vm_starts() {
    use std::os::unix::fs::symlink;
    let lab = SetupLab::new("setup-own");
    let host = lab.script("true\n");
    let dir = lab.tmp.path();
    let tree = dir.join("tree");
    let at = tree.to_str().expect("utf8");
    git_in(&lab.repo, &["worktree", "add", "-q", "-b", "lane", at]);
    for own in [&lab.repo, &tree] {
        fs::write(own.join("setup.sh"), "true\n").expect("write");
        symlink(&host, own.join("out")).expect("link");
    }
    symlink(tree.join("setup.sh"), dir.join("in")).expect("link");
    symlink("tree/out", dir.join("through")).expect("link");
    symlink("loop", dir.join("loop")).expect("link");
    fs::write(dir.join("linked"), "true\n").expect("write");
    fs::hard_link(dir.join("linked"), tree.join("copy")).expect("link");
    let cases = [
        (lab.repo.join("setup.sh"), "its own repository"),
        (lab.repo.join(".git/config"), "its own repository"),
        (tree.join("setup.sh"), "its own repository"),
        (tree.join("out"), "its own repository"),
        (tree.join("../setup.sh"), "its own repository"),
        (dir.join("in"), "its own repository"),
        (dir.join("through"), "its own repository"),
        (dir.join("loop"), "too many symbolic links"),
        (dir.join("linked"), "has another hard link"),
        (dir.join("missing"), "cannot be read"),
        (dir.to_owned(), "is no file"),
    ];
    for (script, why) in cases {
        let e = lab.refused(vec![lab.setup(&script, 60)]);
        assert!(matches!(e, CloudError::Setup(_)), "{e:?}");
        assert!(e.to_string().contains(why), "{}: {e}", script.display());
    }
    let twice = lab.refused(vec![lab.setup(&host, 60), lab.setup(&host, 60)]);
    assert!(twice.to_string().contains("more than once"), "{twice}");
    let mut gone = lab.setup(&host, 60);
    gone.repo = dir.join("no-repo");
    let gone = lab.refused(vec![gone]);
    assert!(gone.to_string().contains("no git repository"), "{gone}");
    assert_eq!(lab.vms(), (0, 0));
}

#[test]
fn a_setup_script_in_a_checkout_git_does_not_list_or_cannot_read_is_refused() {
    let lab = SetupLab::new("setup-apart");
    let dir = lab.tmp.path();
    let (admin, tree) = (dir.join("admin"), dir.join("tree"));
    let at = admin.to_str().expect("utf8");
    git_in(&lab.repo, &["init", "-q", "--separate-git-dir", at]);
    let at = tree.to_str().expect("utf8");
    git_in(&lab.repo, &["worktree", "add", "-q", "-b", "lane", at]);
    let listed = git_in(&lab.repo, &["worktree", "list", "--porcelain"]);
    assert!(!listed.contains("/repo\n"), "{listed}");
    let inside = lab.repo.join("setup.sh");
    fs::write(&inside, "true\n").expect("write");
    for folder in [&lab.repo, &tree] {
        let e = lab.refused_in(folder, vec![lab.setup(&inside, 60)]);
        assert!(e.to_string().contains("its own repository"), "{e}");
    }

    let host = lab.script("true\n");
    let unread = |why: &str| {
        let e = lab.refused(vec![lab.setup(&host, 60)]);
        assert!(matches!(e, CloudError::Setup(_)), "{e:?}");
        assert!(e.to_string().contains(why), "{e}");
    };
    git_in(&lab.repo, &["config", "worktree.guessRemote", "neither"]);
    unread("git worktree failed");
    fs::write(admin.join("HEAD"), "damaged\n").expect("write");
    unread("git rev-parse failed");
    assert_eq!(lab.vms(), (0, 0));
}

#[test]
fn a_sweep_gives_a_starting_vm_the_time_of_its_setup_script_up_to_the_ttl() {
    let hour = Duration::from_hours(1);
    let clocks: [fn() -> u64; 2] = [|| test_clock() + 25 * 60, || test_clock() + 3600];
    swept_while_set_up("setup-sweep", hour, 3000, clocks);
    let short = Duration::from_mins(5);
    let clocks: [fn() -> u64; 2] = [|| test_clock() + 4 * 60, || test_clock() + 5 * 60];
    swept_while_set_up("setup-short", short, 240, clocks);
}

fn swept_while_set_up(tag: &str, ttl: Duration, secs: u64, clocks: [fn() -> u64; 2]) {
    let lab = SetupLab::new(tag);
    let script = lab.script("true\n");
    let [early, late] = clocks.map(|clock| lab.open_for(ttl, clock));
    let swept: Arc<Mutex<Vec<usize>>> = Arc::default();
    let seen = Arc::clone(&swept);
    let sweep = move |_: &str| {
        for cloud in [&early, &late] {
            let gone = cloud.sweep(|_| false).expect("swept").gone.len();
            seen.lock().expect("lock").push(gone);
        }
    };
    let setups = vec![lab.setup(&script, secs)];
    let cloud = Lanes(lab.open_for(ttl, test_clock).0.preparing(setups, sweep));
    let started = cloud.start("lane", CloudWorkspace::Scratch, &lab.repo, None, &[]);
    assert!(matches!(started, Start::Fallback(_)), "it reached its TTL");
    assert_eq!(*swept.lock().expect("lock"), [0, 1]);
    assert_eq!(lab.vms(), (1, 0));
}
