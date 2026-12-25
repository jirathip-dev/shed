use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use shed_cloud::{
    BridgeConfig, Cloud, CloudError, CreateOrder, Limits, Provider, SpawnSpec, Start, Tree,
    TunnelSpec, acp_authenticate, agent_command, open_provider, probe_script, render_remote_script,
};
use shed_core::clock::{PATIENCE, poll};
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
        fs::write(home.join(".gitconfig"), "[init]\ndefaultBranch = main\n")?;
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
        let home_str = home.to_string_lossy().into_owned();
        let out = run_timeout(
            "bash",
            ["-c", script],
            Some(&home),
            &[("HOME", &home_str), ("PATH", "/usr/bin:/bin")],
            timeout,
        )?;
        Ok((
            out.status.code().unwrap_or(1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ))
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

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = run_timeout(
        "git",
        args,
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

fn init_repo(dir: &Path) {
    git_in(dir, &["init", "-q", "-b", "feature"]);
    git_in(dir, &["config", "user.name", "Tester"]);
    git_in(dir, &["config", "user.email", "tester@example.com"]);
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
    let cloud = Cloud::open(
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
    assert!(!brought.unsaved);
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
    let cloud = Cloud::open(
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
    let cloud = Cloud::open(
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
        Cloud::open(&ledger_dir, provider.clone(), default_limits(), test_clock).expect("open");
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
                base: None,
                head: None,
                local: None,
                worktree: None,
                refused: false,
                note: None,
                landed: false,
            });
            Ok(())
        })
        .expect("record");
    let swept = cloud.sweep(|_| false).expect("sweep");
    assert_eq!(swept.gone, vec![name]);
    assert!(!provider.exists(&created_id).expect("exists"));
}

#[test]
fn git_mode_refuses_non_fast_forward_and_preserves_dirty_local_edits_on_sync() {
    let tmp = TempDir::new("git-safety");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    init_repo(&repo);
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let cloud = Cloud::open(
        &tmp.path().join("ledger"),
        provider.clone(),
        default_limits(),
        test_clock,
    )
    .expect("open");
    let machine = match cloud.start("lane-ff", CloudWorkspace::Git, &repo, None, &[]) {
        Start::Ready(m) => m,
        Start::Fallback(e) => panic!("{e}"),
    };
    let vm_repo = provider.vm_home(&machine.id).join("repo");
    fs::write(vm_repo.join("vm.txt"), "new\n").expect("write");
    git_in(&vm_repo, &["add", "vm.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "vm work"]);
    fs::write(repo.join("hello.txt"), "local-edit\n").expect("dirty local");
    let work = git_in(&vm_repo, &["rev-parse", "HEAD"]);
    let err = cloud.bring_back("lane-ff", &[]).expect_err("a dirty tree");
    let kept = format!("refs/shed-cloud/{work}");
    assert!(err.to_string().contains(&kept), "{err}");
    assert_eq!(git_in(&repo, &["show", &format!("{kept}:vm.txt")]), "new");
    assert_eq!(
        fs::read_to_string(repo.join("hello.txt")).expect("kept"),
        "local-edit\n"
    );
    git_in(&repo, &["checkout", "--", "hello.txt"]);
    let brought = cloud.bring_back("lane-ff", &[]).expect("clean now");
    assert_eq!(brought.head, work);
    assert_eq!(git_in(&repo, &["for-each-ref", "refs/shed-cloud"]), "");

    git_in(&vm_repo, &["checkout", "-q", "--orphan", "rewritten"]);
    fs::write(vm_repo.join("orphan.txt"), "rewritten\n").expect("write");
    git_in(&vm_repo, &["add", "orphan.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "orphan"]);
    let err = cloud
        .bring_back("lane-ff", &[])
        .expect_err("non-ff refused");
    assert!(
        err.to_string().contains("fast-forward") || err.to_string().contains("bundle"),
        "{err}"
    );
    drop(machine);
    cloud.discard("lane-ff").expect("discard");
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
        let cloud = Cloud::open(&ledger, provider.clone(), limits, test_clock).expect("open");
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
    let old = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["branch", "main"]);
    git_in(&repo, &["update-ref", "refs/remotes/origin/main", &old]);
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let ledger = tmp.path().join("ledger");
    let limits = Limits {
        max_machines: 9,
        ..default_limits()
    };
    let cloud = Cloud::open(&ledger, provider.clone(), limits, test_clock).expect("open");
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
    git_in(repo, &["rev-parse", "HEAD"])
}

struct GitLab {
    tmp: TempDir,
    repo: PathBuf,
    provider: FakeProvider,
    cloud: Cloud<FakeProvider>,
}

fn git_lab(tag: &str) -> (GitLab, shed_cloud::Machine, String) {
    git_lab_in(tag, "")
}

fn git_lab_in(tag: &str, inside: &str) -> (GitLab, shed_cloud::Machine, String) {
    let tmp = TempDir::new(tag);
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    init_repo(&repo);
    let folder = repo.join(inside);
    if !inside.is_empty() {
        write(&folder, "README", "a part\n");
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-q", "-m", "a subfolder"]);
    }
    let provider = FakeProvider::new(&tmp.path().join("vms"));
    let ledger = tmp.path().join("ledger");
    let cloud = Cloud::open(&ledger, provider.clone(), default_limits(), test_clock).expect("open");
    let machine = match cloud.start("lane", CloudWorkspace::Git, &folder, None, &[]) {
        Start::Ready(m) => m,
        Start::Fallback(e) => panic!("{e}"),
    };
    let vm_repo = provider.vm_home(&machine.id).join("repo");
    let at = vm_repo.join(inside).canonicalize().expect("a folder");
    assert_eq!(machine.workdir, at);
    fs::write(vm_repo.join("vm.txt"), "new\n").expect("write");
    git_in(&vm_repo, &["add", "vm.txt"]);
    git_in(&vm_repo, &["commit", "-q", "-m", "vm work"]);
    let work = git_in(&vm_repo, &["rev-parse", "HEAD"]);
    let lab = GitLab {
        tmp,
        repo,
        provider,
        cloud,
    };
    (lab, machine, work)
}

#[test]
fn closing_a_vm_brings_its_commits_back_before_it_is_deleted() {
    let (lab, machine, work) = git_lab("close-clean");
    assert!(!lab.cloud.landed("lane").expect("open"));
    assert_eq!(lab.cloud.close("lane").expect("closed"), [""; 0]);
    assert_eq!(git_in(&lab.repo, &["rev-parse", "HEAD"]), work);
    assert!(!lab.provider.exists(&machine.id).expect("exists"));
    assert_eq!(lab.cloud.close("lane").expect("closed twice"), [""; 0]);
    assert!(lab.cloud.landed("lane").expect("closed"));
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

#[test]
fn uncommitted_work_on_a_closed_vm_is_told_though_its_commits_landed() {
    let (lab, machine, work) = git_lab("close-unsaved");
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::write(vm_repo.join("draft.txt"), "draft\n").expect("write");
    let notes = lab.cloud.close("lane").expect("closed");
    assert!(
        notes.len() == 1 && notes[0].contains("uncommitted"),
        "{notes:?}"
    );
    assert_eq!(git_in(&lab.repo, &["rev-parse", "HEAD"]), work);
    assert_eq!(lab.cloud.close("lane").expect("closed twice"), notes);
    assert!(lab.cloud.landed("lane").expect("closed"));
}

#[test]
fn a_vm_whose_commits_cannot_be_copied_stays_until_its_ttl() {
    let (lab, machine, work) = git_lab("close-cut");
    let cut = |on| lab.provider.state.lock().expect("lock").fail_scp = on;
    cut(true);
    let err = lab.cloud.close("lane").expect_err("not copied");
    assert!(err.to_string().contains("stays up"), "{err}");
    let id = machine.id.clone();
    drop(machine);
    let swept = lab.cloud.sweep(|_| false).expect("swept");
    assert!(swept.gone.is_empty() && swept.left.len() == 1, "{swept:?}");
    assert!(lab.provider.exists(&id).expect("exists"));
    let expired = Limits {
        ttl: Duration::ZERO,
        ..default_limits()
    };
    let ledger = lab.tmp.path().join("ledger");
    let late = Cloud::open(&ledger, lab.provider.clone(), expired, test_clock).expect("open");
    let swept = late.sweep(|_| true).expect("swept at its TTL");
    assert!(swept.notes.len() == 1 && swept.left.is_empty(), "{swept:?}");
    assert!(!lab.cloud.landed("lane").expect("lost"));
    assert!(!lab.provider.exists(&id).expect("exists"));
    assert_ne!(git_in(&lab.repo, &["rev-parse", "HEAD"]), work);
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
    assert_eq!(git_in(&lab.repo, &["rev-parse", "HEAD"]), work);
    assert!(!lab.provider.exists(&id).expect("exists"));
}

fn refuses_to_replace_untracked(inside: &str) {
    let (lab, machine, _) = git_lab_in("ignored", inside);
    let vm_repo = lab.provider.vm_home(&machine.id).join("repo");
    fs::write(lab.repo.join(".git/info/exclude"), ".env\n*cache\n").expect("exclude");
    for (local, theirs) in [
        (".env", ".env"),
        (" a-cache", " a-cache"),
        ("a-cache", "a-cache/entry"),
        ("b-cache/entry", "b-cache"),
    ] {
        write(&lab.repo, local, "mine\n");
        let work = commit(&vm_repo, theirs, "theirs\n");
        let sync = || lab.cloud.bring_back("lane", &[]);
        let err = sync().expect_err("in the way").to_string();
        assert!(err.contains(&work) && err.contains("in the way"), "{err}");
        let mine = fs::read_to_string(lab.repo.join(local)).expect("kept");
        assert_eq!(mine, "mine\n");
        let top = local.split('/').next().expect("a name");
        fs::rename(lab.repo.join(top), lab.tmp.path().join(top)).expect("moved");
        assert_eq!(sync().expect("free now").head, work);
    }
    let work = commit(&vm_repo, "README", "of the root\n");
    let brought = lab.cloud.bring_back("lane", &[]);
    assert_eq!(brought.expect("nothing in the way").head, work);
    let text = fs::read_to_string(lab.repo.join("README")).expect("read");
    assert_eq!(text, "of the root\n");
}

#[test]
fn a_sync_never_replaces_a_local_file_git_does_not_track() {
    refuses_to_replace_untracked("");
}

#[test]
fn a_sync_of_a_subfolder_s_lane_checks_the_whole_worktree() {
    refuses_to_replace_untracked("sub/it's deep");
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
    assert_eq!(git_in(&lab.repo, &["rev-parse", "HEAD"]), work);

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
    let here = || git_in(&lab.repo, &["rev-parse", "HEAD"]);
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
    fn during_copy(&self, act: impl FnOnce() + Send + 'static) {
        self.provider.state.lock().expect("lock").on_copy = Some(Box::new(act));
    }

    fn keeps_mine(&self, sync: Result<shed_cloud::Brought, CloudError>, mine: &str, theirs: &str) {
        let Err(CloudError::Kept { reference, why, .. }) = sync else {
            panic!("{sync:?}");
        };
        assert!(why.contains("moved independently"), "{why}");
        assert_eq!(git_in(&self.repo, &["rev-parse", &reference]), theirs);
        assert_eq!(git_in(&self.repo, &["rev-parse", "HEAD"]), mine);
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
        assert_eq!(git_in(&lab.repo, &["rev-parse", "HEAD"]), theirs);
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
        let there = || Tree(&lab.repo).keeps(&theirs);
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
        let cloud = Cloud::open(&ledger, provider, default_limits(), test_clock).expect("open");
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
    let base = git_in(&lab.repo, &["rev-parse", "HEAD"]);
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
    let expired = Limits {
        ttl: Duration::ZERO,
        ..default_limits()
    };
    let ledger = lab.tmp.path().join("ledger");
    let late = Cloud::open(&ledger, lab.provider.clone(), expired, test_clock).expect("open");
    let swept = late.sweep(|_| true).expect("swept at its TTL");
    let note = swept.notes.first().expect("a note");
    assert!(
        note.contains(&work) && note.contains("uncommitted"),
        "{note}"
    );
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
    git_in(repo, &["add", "-A"]);
    commit(repo, "Cargo.toml", &manifest)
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
    fn start(&self, listed: &[&Path]) -> (Cloud<FakeProvider>, Start) {
        let at = self.tmp.path().join("ledger");
        let cloud = Cloud::open(&at, self.provider.clone(), default_limits(), test_clock);
        let listed = listed.iter().map(|p| (*p).to_owned()).collect();
        let cloud = cloud.expect("open").sharing(listed);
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
    let cloud = Cloud::open(&ledger, provider.clone(), default_limits(), test_clock);
    let cloud = cloud.expect("open");
    let Start::Ready(machine) = cloud.start("lane", CloudWorkspace::Git, &repo, None, &[]) else {
        panic!("no VM");
    };
    let home = provider.vm_home(&machine.id);
    assert!(!home.join(".shed-repos").exists());
    let config = fs::read_to_string(home.join(".gitconfig")).expect("read");
    assert!(!config.contains("insteadOf"), "{config}");
}
