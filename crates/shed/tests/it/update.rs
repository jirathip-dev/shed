use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use crate::common::{Process, Server, Shed, eventually, temp_dir};
use shed_client::{Calls as _, Conn};
use shed_host::Paths;
use shed_host::proto::{
    BUILD, Dest, ErrorCode, Install, LsParams, Method, PROTOCOL, Source, Stage, Swap, TerminalInfo,
    Tool, VERSION,
};

use crate::{SHED, ctl};

const ASSET: &str = if cfg!(target_os = "macos") {
    "apple-darwin"
} else {
    "unknown-linux-gnu"
};

struct Host {
    dir: PathBuf,
    exe: PathBuf,
    main: String,
    real: bool,
    serve: Option<Server>,
    process: Option<Process>,
}

fn run(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Output {
    Command::new(program).args(args).output().expect("runs")
}

fn asset() -> String {
    format!("shed-{}-{ASSET}", std::env::consts::ARCH)
}

impl Host {
    fn new(name: &str) -> Self {
        let host = Self::bare(name, false);
        script(&host.exe, &format!("shed {VERSION} ({BUILD})"));
        host
    }

    fn real(name: &str) -> Self {
        let host = Self::bare(name, true);
        let copied = run("cp", &[SHED, host.exe.to_str().expect("utf-8")]);
        assert!(copied.status.success(), "{copied:?}");
        host
    }

    fn bare(name: &str, real: bool) -> Self {
        let dir = temp_dir(name);
        std::fs::create_dir(dir.join("bin")).expect("bin");
        ctl::fake(&dir.join("fake-bin"), "");
        let exe = dir.join("bin/shed");
        std::fs::create_dir(dir.join("releases")).expect("releases");
        key(&dir.join("key"));
        let public = std::fs::read_to_string(dir.join("key.pub")).expect("key.pub");
        let public: Vec<&str> = public.split_whitespace().take(2).collect();
        let signers = format!("shed-release {}\n", public.join(" "));
        std::fs::write(dir.join("allowed_signers"), signers).expect("allowed_signers");
        Self {
            dir,
            exe,
            main: other("1a2b3c4", "4c3b2a1").to_owned(),
            real,
            serve: None,
            process: None,
        }
    }

    fn serve(&mut self) {
        if self.real {
            self.process = Some(Process::of(&self.exe, &self.dir, "3600", &[]));
        } else {
            self.serve = Some(Server::of(&self.exe, &self.dir, "3600", &[], None));
        }
    }

    fn socket(&self) -> PathBuf {
        Paths::in_dir(&self.dir).socket
    }

    fn command(&self, args: &[&str]) -> Shed {
        self.command_via(&self.exe, args)
    }

    fn command_via(&self, exe: &Path, args: &[&str]) -> Shed {
        let file = |name: &str| format!("file://{}", self.dir.join(name).display());
        let mut shed = Shed::new(exe);
        shed.arg("--dir").arg(&self.dir).args(args);
        shed.env("HOME", &self.dir)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env(ctl::TOOLS, self.dir.join("fake-bin"))
            .env_remove("XDG_CONFIG_HOME")
            .env("SHED_UPDATE_SIGNERS", self.dir.join("allowed_signers"))
            .env("SHED_UPDATE_RELEASES", file("releases"))
            .env("SHED_UPDATE_CRATES", file("crates"));
        shed
    }

    fn shed(&self, args: &[&str]) -> Output {
        let mut shed = self.command(args);
        let ran = if self.real {
            shed.forked()
        } else {
            shed.output()
        };
        ran.expect("shed runs")
    }

    fn release(&self, tag: &str, binary: &Path, sum: Option<&str>) {
        self.release_of(&asset(), tag, binary, sum);
        if let Some(version) = tag.strip_prefix('v') {
            self.publish(version);
        }
    }

    fn crates_dir(&self) -> PathBuf {
        self.dir.join("crates")
    }

    fn index(&self) -> PathBuf {
        self.crates_dir().join("sh/ed/shed-client")
    }

    fn publish(&self, version: &str) {
        std::fs::create_dir_all(self.crates_dir().join("sh/ed")).expect("index dir");
        let line = format!("{{\"name\":\"shed-client\",\"vers\":\"{version}\"}}\n");
        let mut index = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.index())
            .expect("index");
        index.write_all(line.as_bytes()).expect("published");
    }

    fn release_of(&self, asset: &str, tag: &str, binary: &Path, sum: Option<&str>) {
        let at = self.dir.join("releases").join(tag);
        std::fs::create_dir_all(&at).expect("release dir");
        std::fs::copy(binary, at.join(asset)).expect("asset");
        let ran = Command::new("sh")
            .args([
                "-c",
                "sha256sum \"$1\" 2>/dev/null || shasum -a 256 \"$1\"",
                "sh",
            ])
            .arg(at.join(asset))
            .output()
            .expect("sha256");
        let said = String::from_utf8_lossy(&ran.stdout);
        let got = said.split_whitespace().next().expect("a sum").to_owned();
        let sums = format!("{}  {asset}\n", sum.unwrap_or(&got));
        std::fs::write(at.join("SHA256SUMS"), sums).expect("SHA256SUMS");
        sign(&self.dir.join("key"), &at);
    }

    fn stamped(&self, version: &str) -> PathBuf {
        self.stamped_as(version, &self.main)
    }

    fn stamped_as(&self, version: &str, build: &str) -> PathBuf {
        let file = self.dir.join(format!("stamped-{version}"));
        script(&file, &format!("shed {version} ({build})"));
        file
    }

    fn version(&self) -> String {
        String::from_utf8_lossy(&run(&self.exe, &["--version"]).stdout)
            .trim()
            .to_owned()
    }

    fn serving(&self) -> String {
        Conn::connect(&self.socket())
            .expect("serve")
            .server()
            .build
            .clone()
    }

    fn terminals(&self) -> Vec<TerminalInfo> {
        let mut client = Conn::connect(&self.socket()).expect("serve");
        client.call(Method::Ls, &LsParams::default()).expect("ls")
    }
}

fn other(build: &'static str, or: &'static str) -> &'static str {
    if BUILD == build { or } else { build }
}

fn next(main: &str) -> &'static Path {
    static NEXT: OnceLock<PathBuf> = OnceLock::new();
    NEXT.get_or_init(|| {
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let file = format!("shed-{profile}-{}-{main}", newer(2));
        let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
        let made = |file: &Path| file.metadata().and_then(|m| m.modified());
        let live = made(Path::new(SHED)).expect("the binary");
        if made(&file).is_ok_and(|at| at > live) {
            return file;
        }
        let mut bytes = std::fs::read(SHED).expect("the binary");
        let digits = other("5f43bb6", "6b34f57");
        stamp(&mut bytes, (VERSION, VERSION), (BUILD, digits));
        stamp(&mut bytes, (VERSION, &newer(2)), (digits, main));
        let part = file.with_extension(std::process::id().to_string());
        std::fs::write(&part, bytes).expect("stamped copy");
        codesign(&part);
        std::fs::rename(&part, &file).expect("stamped copy in place");
        file
    })
}

fn stamp(bytes: &mut [u8], version: (&str, &str), build: (&str, &str)) {
    for (from, to) in [version, build] {
        let (from, to) = (from.as_bytes(), to.as_bytes());
        assert_eq!(from.len(), to.len());
        let first = *from.first().expect("not empty");
        let (mut at, mut found) = (0, Vec::new());
        while at < bytes.len() {
            let skipped = (&bytes[at..]).skip_until(first).expect("in memory");
            let start = at + skipped - 1;
            at = if bytes[start..].starts_with(from) {
                found.push(start);
                start + from.len()
            } else {
                start + 1
            };
        }
        for start in found {
            bytes[start..start + from.len()].copy_from_slice(to);
        }
    }
}

fn codesign(file: &Path) {
    if cfg!(target_os = "macos") {
        let signed = run(
            "codesign",
            &["-f", "-s", "-", file.to_str().expect("utf-8")],
        );
        assert!(signed.status.success(), "{signed:?}");
    }
}

fn says(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn key(path: &Path) {
    let path = path.to_str().expect("utf-8");
    let made = run(
        "ssh-keygen",
        &["-q", "-t", "ed25519", "-N", "", "-C", "t", "-f", path],
    );
    assert!(made.status.success(), "{made:?}");
}

fn sign(key: &Path, release: &Path) {
    let sums = release.join("SHA256SUMS");
    std::fs::remove_file(release.join("SHA256SUMS.sig")).ok();
    let (key, sums) = (key.to_str().expect("utf-8"), sums.to_str().expect("utf-8"));
    let signed = run(
        "ssh-keygen",
        &["-Y", "sign", "-q", "-f", key, "-n", "shed-release", sums],
    );
    assert!(signed.status.success(), "{signed:?}");
}

fn newer(by: u8) -> String {
    let (first, rest) = VERSION.split_at(1);
    let first = first.as_bytes().first().expect("a digit") + by;
    assert!(first.is_ascii_digit(), "{VERSION} has room above it");
    format!("{}{rest}", char::from(first))
}

#[test]
fn unsigned_wrongly_signed_checksum_bad_and_other_build_releases_change_nothing() {
    let mut host = Host::new("update-refused");
    host.serve = Some(Server::start(&host.dir));
    let before = host.version();
    let unchanged = |host: &Host| {
        assert_eq!(host.version(), before, "the live binary stays");
        assert_eq!(host.serving(), BUILD, "serve stays");
        let left: Vec<_> = std::fs::read_dir(host.dir.join("bin"))
            .expect("bin")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(left, ["shed"], "nothing staged, swapped or left beside it");
    };
    let up_to_date = format!("up to date on {VERSION} ({BUILD})");

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(says(&out).contains(&up_to_date), "{out:?}");
    unchanged(&host);

    let stamped = host.stamped(&newer(1));
    host.release(&format!("build-{}", host.main), &stamped, None);
    host.release(&format!("build-staging-{}", host.main), &stamped, None);
    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let status = std::fs::read_to_string(host.dir.join("update/status.json")).expect("status");
    assert!(
        status.contains(&up_to_date),
        "main's build is no release: {status}"
    );
    unchanged(&host);

    let tag = format!("v{}", newer(1));
    std::fs::create_dir(host.dir.join("releases").join(&tag)).expect("a release on its way");
    host.publish(&newer(1));
    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        says(&out).contains(&format!("waiting for {tag}")),
        "{out:?}"
    );
    unchanged(&host);

    let at = host.dir.join("releases").join(&tag);
    let rejected = |host: &Host, check: &str| {
        let out = host.shed(&["self-update"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let line = format!("rejected: {tag}: UNSTAGED: {check}");
        assert!(says(&out).contains(&line), "{out:?}");
        unchanged(host);
    };
    host.release(&tag, &stamped, None);
    std::fs::remove_file(at.join("SHA256SUMS.sig")).expect("unsigned");
    rejected(&host, "signature: SHA256SUMS.sig");

    key(&host.dir.join("other"));
    sign(&host.dir.join("other"), &at);
    rejected(&host, "signature");

    host.release(&tag, &stamped, Some(&"0".repeat(64)));
    rejected(&host, "checksum");

    host.release(&tag, &host.exe, None);
    rejected(&host, "version");
}

#[test]
fn off_installs_no_job_and_a_pass_says_so() {
    let host = Host::new("update-off");
    let stamped = host.stamped(&newer(1));
    host.release(&format!("v{}", newer(1)), &stamped, None);
    let config = host.dir.join("config.toml");
    std::fs::write(&config, "[update]\nenabled = false\n").expect("config");

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let off = format!("off: [update] enabled = false in {}", config.display());
    assert!(says(&out).contains(&off), "{out:?}");
    assert!(
        host.version().ends_with(&format!("({BUILD})")),
        "nothing swapped"
    );

    let installed = host.shed(&["install"]);
    assert!(installed.status.success(), "{installed:?}");
    assert!(
        update_jobs(&host.dir, "dev.shed.serve")
            .iter()
            .any(|f| f.exists()),
        "{installed:?}"
    );
    for file in update_jobs(&host.dir, "dev.shed.update") {
        assert!(!file.exists(), "{} written", file.display());
    }
}

#[test]
fn a_pin_holds_the_channel_at_its_version() {
    let host = Host::real("update-pin");
    let pin = newer(2);
    host.release(&format!("v{pin}"), next(&host.main), None);
    host.release(&format!("v{}", newer(3)), &host.stamped(&newer(3)), None);
    let config = format!("[update]\npin = \"{pin}\"\n");
    std::fs::write(host.dir.join("config.toml"), config).expect("config");

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let line = format!("updated {VERSION} ({BUILD}) -> {pin} ({})", host.main);
    assert!(says(&out).contains(&line), "{out:?}");
    assert!(
        host.version().contains(&format!("{pin} (")),
        "{}",
        host.version()
    );

    let again = host.shed(&["self-update"]);
    let held = format!("pinned to {pin}");
    assert!(says(&again).contains(&held), "{again:?}");
    assert!(
        host.version().contains(&format!("{pin} (")),
        "{}",
        host.version()
    );
}

#[test]
fn an_unreachable_source_is_one_line_naming_its_url() {
    let host = Host::new("update-unreachable");
    let gone = format!("file://{}", host.dir.join("gone").display());
    let config = format!("[update]\nsource = \"{gone}\"\n");
    std::fs::write(host.dir.join("config.toml"), config).expect("config");
    let mut from_config = host.command(&["self-update"]);
    from_config.env_remove("SHED_UPDATE_RELEASES");
    let out = from_config.output().expect("runs");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(
        err.starts_with(&format!("shed: update source {gone}: ")),
        "{err}"
    );

    let mut dry = host.command(&["self-update", "--dry-run"]);
    dry.env_remove("SHED_UPDATE_RELEASES");
    let dry = dry.output().expect("runs");
    assert!(says(&dry).contains(&format!("source   {gone}")), "{dry:?}");

    let elsewhere = format!("file://{}", host.dir.join("elsewhere").display());
    let mut overridden = host.command(&["self-update"]);
    overridden.env("SHED_UPDATE_RELEASES", &elsewhere);
    let out = overridden.output().expect("runs");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!("shed: update source {elsewhere}: ")),
        "{err}"
    );
}

#[test]
fn one_pass_installs_the_newest_tagged_release_and_hands_serve_over_keeping_the_terminals() {
    let mut host = Host::real("update-pass");
    host.serve();
    let ran = host.shed(&["run", "--name", "sh", "--", "sh"]);
    assert!(ran.status.success(), "{ran:?}");
    host.shed(&["send", "sh", "printf 'mark-%s\\n' one"]);
    host.shed(&["wait", "sh", "--output", "mark-one", "--timeout", "60"]);
    let pid = host.terminals().first().and_then(|t| t.pid);
    let older = host.stamped_as(&newer(1), "0ld0000");
    host.release(&format!("v{}", newer(1)), &older, None);
    let main = host.stamped_as(&newer(3), "3a1b000");
    host.release("build-3a1b000", &main, None);
    let to = newer(2);
    host.release(&format!("v{to}"), next(&host.main), None);

    let dry = host.shed(&["self-update", "--dry-run"]);
    assert!(dry.status.success(), "{dry:?}");
    let dry = says(&dry);
    assert!(
        dry.contains(&format!("current  {BUILD}, serve {BUILD}")),
        "{dry}"
    );
    let source = format!("source   file://{}", host.dir.join("releases").display());
    assert!(dry.contains(&source), "{dry}");
    assert!(dry.contains(&format!("target   v{to}\n")), "{dry}");
    assert!(
        dry.contains(&format!("would    fetch {}", asset())),
        "{dry}"
    );
    assert_eq!(host.serving(), BUILD, "a dry run changes nothing");

    assert!(host.shed(&["self-update", "--pause"]).status.success());
    let paused = host.shed(&["self-update"]);
    assert!(says(&paused).contains("paused since"), "{paused:?}");
    assert!(host.version().ends_with(&format!("({BUILD})")));
    assert!(host.shed(&["self-update", "--resume"]).status.success());

    let waiting = host.command(&["wait", "sh", "--output", "mark-two", "--timeout", "120"]);
    let waiting = std::thread::spawn(move || waiting.forked());
    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let line = format!(
        "updated {VERSION} ({BUILD}) -> {to} ({}); serve handed over",
        host.main
    );
    assert!(says(&out).contains(&line), "{out:?}");
    assert!(host.version().ends_with(&format!("({})", host.main)));
    eventually("serve on the new build", || {
        Conn::connect(&host.socket()).is_ok_and(|c| c.server().build == host.main)
    });
    assert_eq!(
        host.process.as_mut().map(|s| s.0.try_wait().ok().flatten()),
        Some(None)
    );
    let sh = host.terminals();
    assert_eq!(sh.first().and_then(|t| t.pid), pid, "the shell runs on");
    let read = says(&host.shed(&["read", "sh"]));
    assert!(read.contains("mark-one"), "{read}");
    let sent = host.shed(&["send", "sh", "printf 'mark-%s\\n' two"]);
    assert!(sent.status.success(), "{sent:?}");
    let waited = waiting.join().expect("joined").expect("the wait ends");
    assert!(
        waited.status.success(),
        "the wait reconnected: {waited:?} {}",
        says(&host.shed(&["read", "sh"]))
    );

    let again = host.shed(&["self-update"]);
    assert!(again.status.success(), "{again:?}");
    assert!(
        says(&again).contains(&format!("up to date on {to} ({})", host.main)),
        "{again:?}"
    );
}

#[test]
fn bug_395_a_pass_through_a_symlink_swaps_its_target_and_keeps_the_symlink() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-395.toml"
    ))
    .expect("seed");
    let mut host = Host::real("update-symlink");
    host.serve();
    host.release(&format!("v{}", newer(2)), next(&host.main), None);
    let link = host.dir.join(seed["link"].as_str().expect("a path"));
    std::fs::create_dir(link.parent().expect("its folder")).expect("link dir");
    std::os::unix::fs::symlink(&host.exe, &link).expect("symlink");

    let out = host
        .command_via(&link, &["self-update"])
        .forked()
        .expect("runs");
    assert!(out.status.success(), "{out:?}");
    let handed = format!("-> {} ({}); serve handed over", newer(2), host.main);
    assert!(says(&out).contains(&handed), "{out:?}");
    assert_eq!(
        std::fs::read_link(&link).expect("still a symlink"),
        host.exe
    );
    assert!(host.version().ends_with(&format!("({})", host.main)));
    let prev = host.exe.with_extension("prev");
    let prev_meta = std::fs::symlink_metadata(&prev).expect("prev kept");
    assert!(prev_meta.is_file(), "prev is the old binary, not a symlink");
    assert!(
        !link.with_extension("prev").exists(),
        "nothing beside the link"
    );
    eventually("serve on the new build", || {
        Conn::connect(&host.socket()).is_ok_and(|c| c.server().build == host.main)
    });
}

#[test]
fn a_pass_from_another_binary_than_serves_names_both_and_swaps_nothing() {
    let mut host = Host::new("update-other");
    host.serve = Some(Server::start(&host.dir));
    let stamped = host.stamped(&newer(1));
    host.release(&format!("v{}", newer(1)), &stamped, None);
    let before = host.version();

    let out = host.shed(&["self-update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let said = says(&out);
    let serve = std::fs::canonicalize(SHED).expect("serve's binary");
    assert!(said.contains(&serve.display().to_string()), "{said}");
    assert!(said.contains(&host.exe.display().to_string()), "{said}");
    assert!(!said.contains("pending"), "{said}");
    assert_eq!(host.version(), before, "the live binary stays");
    assert_eq!(host.serving(), BUILD, "serve stays");
}

fn update_jobs(dir: &Path, label: &str) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![dir.join(format!("Library/LaunchAgents/{label}.plist"))]
    } else {
        let units = dir.join(".config/systemd/user");
        ["service", "timer"]
            .map(|ext| units.join(format!("{label}.{ext}")))
            .into()
    }
}

#[test]
fn a_pass_from_a_build_with_the_old_job_names_leaves_only_the_dev_shed_update_job() {
    let host = Host::new("update-jobs");
    let old = update_jobs(&host.dir, "shed-update");
    std::fs::create_dir_all(old.first().and_then(|f| f.parent()).expect("dir")).expect("job dir");
    for file in &old {
        std::fs::write(file, "old\n").expect("old job");
    }
    let stamped = host.stamped(&newer(1));
    host.release(&format!("v{}", newer(1)), &stamped, None);

    let decoy = host.dir.join("host-tools");
    ctl::fake(&decoy, "");
    let mut pass = host.command(&["self-update"]);
    pass.env("PATH", ctl::before_path(&[&decoy]))
        .env_remove(ctl::TOOLS);
    let out = pass.output().expect("shed runs");
    assert!(says(&out).contains("rejected: "), "{out:?}");
    assert!(says(&out).contains("$SHED_SERVICE_TOOLS"), "{out:?}");
    assert_eq!(ctl::log(&decoy), "", "PATH's tool stays unused");
    let jobs = update_jobs(&host.dir, "dev.shed.update");
    assert!(
        !jobs.iter().any(|f| f.exists()),
        "a refused pass writes no job"
    );
    assert!(old.iter().all(|f| f.exists()), "nor drops the old one");

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let line = format!("updated {VERSION} ({BUILD}) -> {}", newer(1));
    assert!(says(&out).contains(&line), "{out:?}");
    for file in &old {
        assert!(!file.exists(), "{} removed", file.display());
    }
    let exe = host.exe.display();
    for file in update_jobs(&host.dir, "dev.shed.update") {
        let text = std::fs::read_to_string(&file).expect("the dev.shed.update job");
        assert!(
            text.contains(&format!("{exe}</string>\n    <string>self-update<"))
                || text.contains(&format!("ExecStart={exe} self-update\n"))
                || text.contains("OnUnitActiveSec=300\n"),
            "{text}"
        );
    }
    assert!(
        !update_jobs(&host.dir, "dev.shed.serve")
            .iter()
            .any(|f| f.exists()),
        "a pass leaves the serve job alone"
    );
}

fn script(path: &Path, says: &str) {
    std::fs::write(path, format!("#!/bin/sh\necho '{says}'\n")).expect("script");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

const OLD: &str = "drover 1.0 (0ld1234)";
const NEW: &str = "drover 1.1 (9e45678)";

struct Tools {
    host: Host,
    _serve: Server,
    exe: PathBuf,
    other: PathBuf,
    asset: String,
    caller: Conn,
}

impl Tools {
    fn new(name: &str) -> Self {
        let host = Host::new(name);
        let serve = Server::start(&host.dir);
        std::fs::create_dir(host.dir.join("tools")).expect("tools");
        let (exe, other) = (host.dir.join("tools/drover"), host.dir.join("tools/cooee"));
        script(&exe, OLD);
        script(&other, "cooee 1.0");
        let (made, mute) = (host.dir.join("made"), host.dir.join("mute"));
        script(&made, NEW);
        std::fs::write(&mute, "#!/bin/sh\nexit 1\n").expect("mute");
        std::fs::set_permissions(&mute, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let asset = format!("drover-{}-{ASSET}", std::env::consts::ARCH);
        host.release_of(&asset, "build-9e45678", &made, None);
        host.release_of(&asset, "build-bad", &made, Some(&"0".repeat(64)));
        host.release_of(&asset, "build-mute", &mute, None);
        let tool = Tool {
            name: "drover".into(),
            exe: exe.clone(),
        };
        let caller = Conn::connect_as(&host.socket(), tool).expect("hello naming drover");
        Self {
            host,
            _serve: serve,
            exe,
            other,
            asset,
            caller,
        }
    }

    fn source(&self, tool: &str, tag: &str) -> Source {
        let releases = format!("file://{}", self.host.dir.join("releases").display());
        Source {
            tool: tool.into(),
            releases,
            tag: tag.into(),
        }
    }

    fn stage(&self, tag: &str, dest: &Path) -> Stage {
        let source = self.source("drover", tag);
        Stage {
            source,
            build: "9e45678".into(),
            dest: dest.to_owned(),
        }
    }

    fn dest(&self) -> Dest {
        Dest {
            dest: self.exe.clone(),
        }
    }
}

#[test]
fn install_refuses_any_binary_but_sheds_own_and_the_callers_named_tool() {
    let t = Tools::new("install-refused");
    let refused =
        |e: shed_client::Error| assert_eq!(e.code(), Some(ErrorCode::NotOwnBinary), "{e}");
    let cooee = Dest {
        dest: t.other.clone(),
    };
    refused(t.caller.install_ls(&cooee).expect_err("cooee is not ours"));
    refused(t.caller.install_back(&cooee).expect_err("nor to put back"));
    let theirs = t.source("cooee", "build-9e45678");
    refused(t.caller.install_find(&theirs).expect_err("nor its release"));
    let over = t.stage("build-9e45678", &t.other);
    refused(
        t.caller
            .install_stage(&over)
            .expect_err("drover's release over cooee"),
    );
    let anonymous = Conn::connect(&t.host.socket()).expect("hello");
    refused(
        anonymous
            .install_ls(&t.dest())
            .expect_err("a client that named no tool"),
    );
    assert_eq!(
        std::fs::read_dir(t.host.dir.join("tools"))
            .expect("tools")
            .count(),
        2
    );

    let found = t
        .caller
        .install_find(&t.source("drover", "build-9e45678"))
        .expect("find");
    assert!(found.assets.contains_key(&t.asset), "{found:?}");
    let missing = t.caller.install_find(&t.source("drover", "build-none"));
    let missing = missing.expect_err("no release");
    assert_eq!(missing.code(), Some(ErrorCode::NoRelease), "{missing}");

    let ls = t.host.shed(&["install", "ls"]);
    assert!(ls.status.success(), "{ls:?}");
    let said = says(&ls);
    assert!(
        said.contains(&format!("live    {}", t.host.version())),
        "{said}"
    );
    assert!(
        said.contains("staged  -") && said.contains("prev    -"),
        "{said}"
    );
}

#[test]
fn stage_swap_and_back_keep_the_old_binary_until_the_new_one_answers() {
    let t = Tools::new("install-tool");
    let only_live = Install {
        live: Some(OLD.into()),
        ..Install::default()
    };
    for (tag, check) in [("build-bad", "checksum"), ("build-mute", "version")] {
        let e = t
            .caller
            .install_stage(&t.stage(tag, &t.exe))
            .expect_err(tag);
        assert_eq!(e.code(), Some(ErrorCode::Unstaged), "{e}");
        assert!(e.to_string().contains(&format!("UNSTAGED: {check}")), "{e}");
        assert_eq!(t.caller.install_ls(&t.dest()).expect("ls"), only_live);
        assert!(
            !t.host.dir.join("tools/drover.new.part").exists(),
            "no part file left"
        );
    }
    let staged = t
        .caller
        .install_stage(&t.stage("build-9e45678", &t.exe))
        .expect("stage");
    assert_eq!(
        staged,
        Install {
            staged: Some(NEW.into()),
            ..only_live.clone()
        }
    );

    let wrong = Swap {
        dest: t.exe.clone(),
        build: "abcdef0".into(),
    };
    let wrong = t.caller.install_swap(&wrong).expect_err("another build");
    assert_eq!(wrong.code(), Some(ErrorCode::Unstaged), "{wrong}");
    assert_eq!(
        t.caller.install_ls(&t.dest()).expect("ls"),
        staged,
        "nothing moved"
    );
    let swap = Swap {
        dest: t.exe.clone(),
        build: "9e45678".into(),
    };
    let swapped = t.caller.install_swap(&swap).expect("swap");
    let want = Install {
        live: Some(NEW.into()),
        staged: None,
        prev: Some(OLD.into()),
    };
    assert_eq!(swapped, want);
    assert_eq!(t.caller.install_back(&t.dest()).expect("back"), only_live);
    let again = t.caller.install_back(&t.dest()).expect_err("no prev left");
    assert_eq!(again.code(), Some(ErrorCode::Unstaged), "{again}");
}

fn gitlab_answer(releases: &Path, path: &str) -> Option<Vec<u8>> {
    if path == "/api/v4/projects/guyjrt%2Fshed/releases?per_page=100" {
        let tags: Vec<serde_json::Value> = std::fs::read_dir(releases)
            .expect("releases")
            .map(|e| e.expect("entry").file_name().into_string().expect("utf-8"))
            .map(|tag| serde_json::json!({"tag_name": tag, "name": tag}))
            .collect();
        return Some(serde_json::to_vec(&tags).expect("JSON"));
    }
    let rest = path.strip_prefix("/guyjrt/shed/-/releases/")?;
    let (tag, file) = rest.split_once("/downloads/")?;
    std::fs::read(releases.join(tag).join(file)).ok()
}

fn feed(answer: impl Fn(&str) -> (String, Vec<u8>) + Send + 'static) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for mut conn in listener.incoming().map_while(Result::ok) {
            let mut reader = BufReader::new(conn.try_clone().expect("clone"));
            let mut request = String::new();
            reader.read_line(&mut request).expect("request line");
            let mut header = String::from("-");
            while !header.trim().is_empty() {
                header.clear();
                reader.read_line(&mut header).expect("a header");
            }
            let (status, body) = answer(request.split_whitespace().nth(1).unwrap_or_default());
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            conn.write_all(head.as_bytes()).expect("head");
            conn.write_all(&body).expect("body");
        }
    });
    port
}

fn found(body: Option<Vec<u8>>, missing: &str) -> (String, Vec<u8>) {
    match body {
        Some(body) => ("200 OK".to_owned(), body),
        None => (
            "404 Not Found".to_owned(),
            serde_json::json!({"message": missing})
                .to_string()
                .into_bytes(),
        ),
    }
}

fn gitlab(releases: PathBuf, private: bool) -> String {
    let port = feed(move |path| {
        let body = (!private).then(|| gitlab_answer(&releases, path)).flatten();
        found(body, "404 Project Not Found")
    });
    format!("http://127.0.0.1:{port}/guyjrt/shed/-/releases")
}

#[test]
fn a_gitlab_feed_takes_v_tags_from_its_api_never_a_build_and_honours_the_pin() {
    let host = Host::new("update-gitlab");
    let feed = gitlab(host.dir.join("releases"), false);
    for by in [1, 2] {
        let stamped = host.stamped(&newer(by));
        host.release(&format!("v{}", newer(by)), &stamped, None);
    }
    let main = host.stamped_as(&newer(3), "3a1b000");
    host.release("build-3a1b000", &main, None);
    let gitlab = |args: &[&str]| {
        let mut shed = host.command(args);
        shed.env("SHED_UPDATE_RELEASES", &feed);
        shed.output().expect("runs")
    };

    let dry = gitlab(&["self-update", "--dry-run"]);
    assert!(dry.status.success(), "{dry:?}");
    let dry = says(&dry);
    assert!(dry.contains(&format!("source   {feed}\n")), "{dry}");
    assert!(dry.contains(&format!("target   v{}\n", newer(2))), "{dry}");

    let pin = newer(1);
    let config = format!("[update]\npin = \"{pin}\"\n");
    std::fs::write(host.dir.join("config.toml"), config).expect("config");
    let out = gitlab(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let line = format!("updated {VERSION} ({BUILD}) -> {pin} ({})", host.main);
    assert!(says(&out).contains(&line), "{out:?}");
    assert!(
        host.version().contains(&format!("{pin} (")),
        "{}",
        host.version()
    );
}

#[test]
fn a_gitlab_release_without_its_signature_is_refused() {
    let host = Host::new("update-gitlab-unsigned");
    let feed = gitlab(host.dir.join("releases"), false);
    let tag = format!("v{}", newer(1));
    host.release(&tag, &host.stamped(&newer(1)), None);
    let at = host.dir.join("releases").join(&tag);
    std::fs::remove_file(at.join("SHA256SUMS.sig")).expect("unsigned");
    let before = host.version();

    let mut shed = host.command(&["self-update"]);
    let out = shed
        .env("SHED_UPDATE_RELEASES", &feed)
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let line = format!("rejected: {tag}: UNSTAGED: signature: SHA256SUMS.sig");
    assert!(says(&out).contains(&line), "{out:?}");
    assert_eq!(host.version(), before, "the live binary stays");
}

#[test]
fn doctor_names_an_unreachable_gitlab_feed_and_its_error() {
    let host = Host::new("update-gitlab-private");
    let feed = gitlab(host.dir.join("releases"), true);
    let installed = host.shed(&["install"]);
    assert!(installed.status.success(), "{installed:?}");
    let with_feed = |args: &[&str]| {
        let mut shed = host.command(args);
        shed.env("SHED_UPDATE_RELEASES", &feed);
        shed.output().expect("runs")
    };

    let out = with_feed(&["self-update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let api = feed.replace(
        "/guyjrt/shed/-/releases",
        "/api/v4/projects/guyjrt%2Fshed/releases?per_page=100",
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!("shed: update source {api}: ")),
        "{err}"
    );

    let report = says(&with_feed(&["doctor"]));
    let row = report
        .lines()
        .find(|l| l.contains(" update "))
        .unwrap_or_default();
    assert!(
        row.starts_with(&format!(
            "FAIL  update   unreachable: update source {api}: "
        )),
        "{report}"
    );
    assert!(row.contains("404"), "{row}");
    assert!(row.contains(&format!("; source {feed};")), "{row}");
}

#[derive(serde::Deserialize)]
struct Seed876 {
    source: String,
    api: String,
}

fn seed_876() -> Seed876 {
    toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-876.toml"
    ))
    .expect("seed")
}

fn listed(tag: &str, draft: bool, prerelease: bool) -> serde_json::Value {
    serde_json::json!({"tag_name": tag, "draft": draft, "prerelease": prerelease})
}

struct GitHub {
    path: String,
    asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl GitHub {
    fn new(host: &Host, list: Vec<serde_json::Value>) -> Self {
        let releases = host.dir.join("releases");
        Self::answering(host, move |path| {
            if let Some(query) = path.strip_prefix("/api/repos/jirathip-dev/shed/releases?") {
                let page = query.strip_prefix("per_page=100").expect("full pages");
                let page = page
                    .strip_prefix("&page=")
                    .map_or(1, |p| p.parse().expect("page"));
                let page: Vec<_> = list.iter().skip((page - 1) * 100).take(100).collect();
                return found(serde_json::to_vec(&page).ok(), "");
            }
            let file = path.strip_prefix("/jirathip-dev/shed/releases/download/");
            found(
                file.and_then(|f| std::fs::read(releases.join(f)).ok()),
                "Not Found",
            )
        })
    }

    fn answering(host: &Host, answer: impl Fn(&str) -> (String, Vec<u8>) + Send + 'static) -> Self {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&asked);
        let port = feed(move |path| {
            if let Some(api) = path.strip_prefix("/api/") {
                log.lock().expect("log").push(api.to_owned());
            }
            answer(path)
        });
        let bin = host.dir.join("github-bin");
        std::fs::create_dir_all(&bin).expect("github-bin");
        let real = std::env::var("PATH").expect("PATH");
        let curl = format!(
            r#"#!/bin/sh
PATH='{real}'
for a do
  shift
  case $a in
    https://api.github.com/*) a="http://127.0.0.1:{port}/api/${{a#https://api.github.com/}}" ;;
    https://github.com/*) a="http://127.0.0.1:{port}/${{a#https://github.com/}}" ;;
  esac
  set -- "$@" "$a"
done
exec curl "$@"
"#
        );
        std::fs::write(bin.join("curl"), curl).expect("curl");
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(bin.join("curl"), runs).expect("chmod");
        Self {
            path: ctl::before_path(&[&bin]),
            asked,
        }
    }

    fn shed(&self, host: &Host, args: &[&str]) -> Output {
        let mut shed = host.command(args);
        shed.env("PATH", &self.path)
            .env_remove("SHED_UPDATE_RELEASES");
        shed.output().expect("runs")
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().expect("log"))
    }
}

#[test]
fn the_default_github_feed_takes_the_newest_published_v_release_and_honours_the_pin() {
    let host = Host::new("update-github");
    for by in [1, 2] {
        host.release(&format!("v{}", newer(by)), &host.stamped(&newer(by)), None);
    }
    let mut list = vec![
        listed(&format!("v{}", newer(5)), true, false),
        listed(&format!("v{}", newer(4)), false, true),
        listed(&format!("client-v{}", newer(3)), false, false),
        listed("build-3a1b000", false, false),
    ];
    let build = |n: usize| listed(&format!("build-staging-{n:07x}"), false, true);
    list.extend((list.len()..100).map(build));
    list.extend([1, 2].map(|by| listed(&format!("v{}", newer(by)), false, false)));
    list.extend((list.len()..250).map(build));
    let github = GitHub::new(&host, list);
    let seed = seed_876();
    let page = |n| match n {
        1 => "repos/jirathip-dev/shed/releases?per_page=100".to_owned(),
        n => format!("repos/jirathip-dev/shed/releases?per_page=100&page={n}"),
    };

    let dry = github.shed(&host, &["self-update", "--dry-run"]);
    assert!(dry.status.success(), "{dry:?}");
    let dry = says(&dry);
    assert!(
        dry.contains(&format!("source   {}\n", seed.source)),
        "{dry}"
    );
    assert!(dry.contains(&format!("target   v{}\n", newer(2))), "{dry}");
    let asked = github.asked();
    assert_eq!(asked, [page(1), page(2)], "no page past the first release");

    let pin = newer(1);
    let config = format!("[update]\npin = \"{pin}\"\n");
    std::fs::write(host.dir.join("config.toml"), config).expect("config");
    let out = github.shed(&host, &["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let line = format!("updated {VERSION} ({BUILD}) -> {pin} ({})", host.main);
    assert!(says(&out).contains(&line), "{out:?}");
    assert!(
        host.version().contains(&format!("{pin} (")),
        "{}",
        host.version()
    );
}

#[test]
fn an_up_to_date_pass_asks_github_once() {
    let host = Host::new("update-github-once");
    let mut list = vec![listed(&format!("v{VERSION}"), false, false)];
    list.extend((0..150).map(|n| listed(&format!("build-staging-{n:07x}"), false, true)));
    let github = GitHub::new(&host, list);
    let out = github.shed(&host, &["self-update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        says(&out).contains(&format!("up to date on {VERSION} ({BUILD})")),
        "{out:?}"
    );
    assert_eq!(github.asked().len(), 1);
}

#[test]
fn a_github_release_without_its_signature_is_refused() {
    let host = Host::new("update-github-unsigned");
    let tag = format!("v{}", newer(1));
    host.release(&tag, &host.stamped(&newer(1)), None);
    let at = host.dir.join("releases").join(&tag);
    std::fs::remove_file(at.join("SHA256SUMS.sig")).expect("unsigned");
    let github = GitHub::new(&host, vec![listed(&tag, false, false)]);
    let before = host.version();

    let out = github.shed(&host, &["self-update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let line = format!("rejected: {tag}: UNSTAGED: signature: SHA256SUMS.sig");
    assert!(says(&out).contains(&line), "{out:?}");
    assert_eq!(host.version(), before, "the live binary stays");
}

#[test]
fn doctor_names_a_rate_limited_or_missing_github_feed_and_its_reason() {
    let host = Host::new("update-github-unreachable");
    let installed = host.shed(&["install"]);
    assert!(installed.status.success(), "{installed:?}");
    let seed = seed_876();
    let limit = "API rate limit exceeded for 192.0.2.1. (But here's the good news)";
    for (status, message, why) in [
        ("403 Forbidden", limit, "rate limited (HTTP 403): "),
        ("429 Too Many Requests", "", "rate limited (HTTP 429): "),
        ("404 Not Found", "Not Found", "HTTP 404: Not Found"),
    ] {
        let github = GitHub::answering(&host, move |_| {
            let body = serde_json::json!({"message": message}).to_string();
            (status.to_owned(), body.into_bytes())
        });
        let out = github.shed(&host, &["self-update"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let line = format!("update source {}: {why}", seed.api);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with(&format!("shed: {line}")), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(!says(&out).contains("up to date"), "{out:?}");

        let report = says(&github.shed(&host, &["doctor"]));
        let row = (report.lines().find(|l| l.contains(" update "))).unwrap_or_default();
        let fails = format!("FAIL  update   unreachable: {line}");
        assert!(row.starts_with(&fails), "{report}");
        assert!(row.contains(&format!("; source {};", seed.source)), "{row}");
    }
}

#[test]
fn a_release_whose_shed_client_is_not_on_crates_io_is_held_until_forced() {
    let host = Host::new("update-crates");
    let to = newer(1);
    let tag = format!("v{to}");
    host.release(&tag, &host.stamped(&to), None);
    std::fs::write(
        host.index(),
        "{\"name\":\"shed-client\",\"vers\":\"0.0.1\"}\n",
    )
    .expect("index");
    let installed = host.shed(&["install"]);
    assert!(installed.status.success(), "{installed:?}");
    let before = host.version();

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let held = format!("held: crates not published: {tag}: shed-client {to} is not in ");
    assert!(says(&out).contains(&held), "{out:?}");
    assert_eq!(host.version(), before, "the live binary stays");
    let report = says(&host.shed(&["doctor"]));
    let row = report
        .lines()
        .find(|l| l.contains(" update "))
        .unwrap_or_default();
    assert!(row.contains("held: crates not published"), "{report}");

    let forced = host.shed(&["self-update", "--force"]);
    assert!(forced.status.success(), "{forced:?}");
    let line = format!("updated {VERSION} ({BUILD}) -> {to} ({})", host.main);
    assert!(says(&forced).contains(&line), "{forced:?}");
    assert!(
        host.version().contains(&format!("{to} (")),
        "{}",
        host.version()
    );
}

#[test]
fn a_release_above_a_recent_clients_protocol_is_deferred_naming_it_until_forced() {
    let mut host = Host::new("update-protocol");
    host.serve();
    let to = newer(1);
    let candidate = host.dir.join("candidate");
    let preflight = format!(
        r#"{{"build":"{}","oldest":{},"inherits":[1]}}"#,
        host.main,
        PROTOCOL + 1
    );
    let body = format!(
        "#!/bin/sh\ncase \"$*\" in *--preflight*) echo '{preflight}' ;; *) echo 'shed {to} ({})' ;; esac\n",
        host.main
    );
    std::fs::write(&candidate, body).expect("candidate");
    std::fs::set_permissions(&candidate, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let tag = format!("v{to}");
    host.release(&tag, &candidate, None);
    let mut drover = std::os::unix::net::UnixStream::connect(host.socket()).expect("socket");
    let hello = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"hello","params":{{"product":"shed","version":"0.0.1","build":"d0e1234","protocol":{PROTOCOL},"client":"drover"}}}}"#
    );
    writeln!(drover, "{hello}").expect("hello");
    let mut answer = String::new();
    BufReader::new(&drover)
        .read_line(&mut answer)
        .expect("answer");
    assert!(answer.contains("\"result\""), "{answer}");
    let before = host.version();

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    let why = format!(
        "deferred {tag}: HANDOVER_REFUSED: client drover (d0e1234), connected in the last day, speaks protocol {PROTOCOL}, the binary {} up",
        PROTOCOL + 1
    );
    assert!(says(&out).contains(&why), "{out:?}");
    assert_eq!(host.version(), before, "the live binary stays");

    let forced = host.shed(&["self-update", "--force"]);
    assert!(forced.status.success(), "{forced:?}");
    assert!(
        says(&forced).contains(&format!("-> {to} ({})", host.main)),
        "{forced:?}"
    );
    assert_eq!(host.version(), format!("shed {to} ({})", host.main));
}

#[derive(serde::Deserialize)]
struct Seed822 {
    from_version: String,
    to_version: String,
    from_build: String,
    to_build: String,
    neighbor_bytes: Vec<String>,
}

#[test]
fn stamping_replaces_version_and_build_whatever_bytes_border_them() {
    let s: Seed822 = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-822.toml"
    ))
    .expect("seed");
    for left in &s.neighbor_bytes {
        for right in &s.neighbor_bytes {
            let mut blob = format!("{left}{}{}{right}", s.from_version, s.from_build).into_bytes();
            let version = (s.from_version.as_str(), s.to_version.as_str());
            stamp(&mut blob, version, (&s.from_build, &s.to_build));
            let want = format!("{left}{}{}{right}", s.to_version, s.to_build);
            assert_eq!(blob, want.into_bytes(), "left={left:?} right={right:?}");
        }
    }
}

#[test]
fn stamping_updates_version_when_build_starts_and_ends_with_digits() {
    let pin = newer(1);
    let mut rodata =
        format!("tag_name5f43bb6{VERSION}build{VERSION}5f43bb6.{VERSION}.unknown").into_bytes();
    stamp(&mut rodata, (VERSION, &pin), ("5f43bb6", "1a2b3c4"));
    assert_eq!(
        String::from_utf8(rodata).expect("utf-8"),
        format!("tag_name1a2b3c4{pin}build{pin}1a2b3c4.{pin}.unknown")
    );

    let mut host = Host::real("update-digit-build");
    let pin = newer(2);
    host.release(&format!("v{pin}"), next(&host.main), None);
    let config = format!("[update]\npin = \"{pin}\"\n");
    std::fs::write(host.dir.join("config.toml"), config).expect("config");

    let out = host.shed(&["self-update"]);
    assert!(out.status.success(), "{out:?}");
    host.serve();
    assert_eq!(
        Conn::connect(&host.socket())
            .expect("serve")
            .server()
            .version,
        pin
    );
    let again = host.shed(&["self-update"]);
    assert!(again.status.success(), "{again:?}");
    let held = format!("up to date on {pin} ({}), pinned to {pin}", host.main);
    assert!(says(&again).contains(&held), "{again:?}");
}
