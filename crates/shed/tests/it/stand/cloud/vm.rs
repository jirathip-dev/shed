use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead as _, BufReader, Read, Write as _};
use std::net::TcpStream;
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::{Value, json};
use shed_host::runner::Run;

use crate::program::program;

use super::{Exit, Go, appended, exit, forward, is_on, until, var};

const NO_PROCESS: &str = "#!/bin/bash\n[ \"$1\" = axeww ] || exec /bin/ps \"$@\"\n";
const NO_ROOT: &str = "#!/bin/bash\nexit 1\n";
const PROFILE: &str = "echo welcome\nexport PATH=\"$HOME/login:$PATH\"\n";
const ANSWERS: Duration = Duration::from_secs(2);

/// A machine: its home and the folder of its own programs.
pub struct Vm {
    pub home: PathBuf,
    programs: PathBuf,
}

impl Vm {
    pub fn of(kept: &Value) -> Self {
        let at = |name: &str| PathBuf::from(kept[name].as_str().unwrap_or_default());
        Self {
            home: at("home"),
            programs: at("programs"),
        }
    }

    fn shell(&self, script: &str) -> Command {
        let mut path = self.programs.as_os_str().to_owned();
        path.push(":/usr/bin:/bin");
        let mut shell = Command::new("/bin/bash");
        shell
            .args(["-c", script])
            .current_dir(&self.home)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", path)
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "maintenance.auto")
            .env("GIT_CONFIG_VALUE_0", "false")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        shell
    }

    fn agent(&self, name: &str) -> bool {
        self.home.join("login").join(name).exists()
    }
}

/// Makes a machine's folders.
pub fn made(home: &Path, programs: &Path) -> Go<()> {
    let login = home.join("login");
    fs::create_dir_all(&login)?;
    fs::create_dir(programs)?;
    fs::write(home.join(".bash_profile"), PROFILE)?;
    if let Some(agent) = var("FAKE_CLOUD_AGENT") {
        symlink(agent, login.join("cloud-agent"))?;
    }
    symlink(var("FAKE_CLOUD_GIT").expect("git"), programs.join("git"))?;
    for (name, script) in [("ps", NO_PROCESS), ("sudo", NO_ROOT)] {
        program(&programs.join(name), script);
    }
    Ok(())
}

fn unquoted(word: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:".contains(c);
    let mut parts = word.split('\'').step_by(2);
    parts
        .all(|p| p.chars().all(plain))
        .then(|| word.replace('\'', ""))
}

fn drained(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.expect("a pipe").read_to_end(&mut bytes).ok();
        bytes
    })
}

fn ran(run: &Run, mut shell: Command, typed: &str) -> Go<(i32, [Vec<u8>; 2])> {
    let root = var("FAKE_CLOUD_ROOT").expect("the provider's folder");
    appended(&Path::new(&root).join("shells.log"), &format!("{shell:?}"));
    let mut child = shell.spawn()?;
    let (out, err) = (drained(child.stdout.take()), drained(child.stderr.take()));
    if let Some(mut input) = child.stdin.take() {
        input.write_all(typed.as_bytes()).ok();
    }
    let read = || out.is_finished() && err.is_finished();
    let ended = || read() && !matches!(child.try_wait(), Ok(None));
    if let Err(killed) = until(run, ended) {
        kill_process_group(Pid::from_child(&child), Signal::KILL).ok();
        child.wait()?;
        return Err(killed);
    }
    let code = child.wait()?.code().unwrap_or(-1);
    let said = [out, err].map(|said| said.join().expect("what it said"));
    Ok((code, said))
}

fn bash(run: &Run, vm: &Vm, script: &str) -> Go<(i32, String)> {
    let (code, said) = ran(run, vm.shell(script), "")?;
    Ok((code, String::from_utf8_lossy(&said.concat()).into_owned()))
}

fn entered(vm: &Vm, script: &str) -> Option<String> {
    let script = script
        .strip_prefix("mkdir -p ~/")?
        .strip_suffix(" && pwd -P")?;
    let (made, entered) = script.split_once(" && cd ~/")?;
    let at = vm.home.join(unquoted(made).filter(|_| made == entered)?);
    fs::create_dir_all(&at).ok()?;
    Some(format!("{}\n", at.canonicalize().ok()?.display()))
}

fn head(vm: &Vm) -> Option<String> {
    let git = vm.home.join("repo/.git");
    let head = fs::read_to_string(git.join("HEAD")).ok()?;
    let name = head.strip_prefix("ref: ")?.trim_end();
    fs::read_to_string(git.join(name)).ok()
}

fn finds(vm: &Vm, script: &str) -> Option<()> {
    let script = script.strip_prefix("SHED_VM_PATH=")?;
    let (rest, find) = script.rsplit_once("\ncommand -v -- ")?;
    let enter = rest.lines().last()?.strip_prefix("mkdir -p ")?;
    let (made, _) = enter.split_once(" && cd ")?;
    let named = unquoted(find.split_once(" >/dev/null")?.0)?;
    let made = unquoted(made)?;
    if !vm.agent(&named) || !made.starts_with('/') {
        return None;
    }
    fs::create_dir_all(made).ok()
}

fn of_port(script: &str) -> Option<(u16, &str)> {
    let rest = script.strip_prefix("PORT=")?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    Some((rest[..digits].parse().ok()?, &rest[digits..]))
}

fn probed(vm: &Vm, script: &str) -> Option<(i32, String)> {
    let (port, script) = of_port(script)?;
    let answer = script.split_once("case \"$line\" in *")?.1;
    let answer = unquoted(answer.split_once("*)")?.0)?;
    let end = || forward::holder(&vm.home, port).map(|(end, _)| end);
    let Some((before, at)) = forward::holder(&vm.home, port) else {
        return Some((1, String::new()));
    };
    let answers = || {
        let mut line = TcpStream::connect(("127.0.0.1", at)).ok()?;
        line.set_read_timeout(Some(ANSWERS)).ok()?;
        line.write_all(b"GET / HTTP/1.1\r\nhost: localhost\r\n\r\n")
            .ok()?;
        let mut lines = BufReader::new(line).lines().map_while(Result::ok);
        lines.find(|l| l.contains(&answer))
    };
    if answers().is_none() {
        return Some((1, String::new()));
    }
    let named = is_on("FAKE_CLOUD_ROOT_LOGIN").then(|| format!("shed-tunnel-end {before}\n"));
    let said = match (end() == Some(before), named) {
        (false, _) => String::new(),
        (true, named) => named.unwrap_or_else(|| "\n".to_owned()),
    };
    Some((0, said))
}

fn freed(vm: &Vm, script: &str) -> Option<i32> {
    let (port, script) = of_port(script)?;
    let ours = script.split_once(" OURS='")?.1.split_once('\'')?.0;
    let Some((end, _)) = forward::holder(&vm.home, port) else {
        return Some(0);
    };
    if !is_on("FAKE_CLOUD_ROOT_LOGIN") || !ours.split(' ').any(|o| o == end) {
        return Some(1);
    }
    forward::free(&vm.home, port);
    Some(0)
}

fn known(vm: &Vm, script: &str) -> Option<(i32, String)> {
    let said = |said: String| (0, said);
    if script == "cd ~/repo && git rev-parse HEAD" {
        return head(vm).map(said);
    }
    if script.starts_with("VM_MARK=SHED_VM\nset -e\n") && script.ends_with("\n}\nfreeze\n") {
        return Some(said(String::new()));
    }
    (entered(vm, script).map(said))
        .or_else(|| finds(vm, script).map(|()| said(String::new())))
        .or_else(|| freed(vm, script).map(|code| (code, String::new())))
        .or_else(|| probed(vm, script))
}

/// Runs `script` as a login shell on `vm` does; its exit code and what it said.
pub fn runs(run: &Run, vm: &Vm, script: &str) -> Go<(i32, String)> {
    let Some(answer) = known(vm, script) else {
        return bash(run, vm, script);
    };
    if is_on("FAKE_CLOUD_HELD") && !script.contains(" OURS='") {
        let held = json!([script, unmoved(run, vm, script)?]).to_string();
        appended(&vm.home.with_file_name("held"), &held);
    }
    Ok(answer)
}

fn unmoved(run: &Run, vm: &Vm, script: &str) -> Go<[(i32, String); 2]> {
    loop {
        let before = known(vm, script);
        let mut same = script.to_owned();
        if let Some((port, _)) = of_port(script) {
            let at = forward::holder(&vm.home, port).map_or(1, |(_, at)| at);
            same = script.replace(&port.to_string(), &at.to_string());
        }
        let real = bash(run, vm, &same)?;
        if let Some(after) = known(vm, script)
            && before.as_ref() == Some(&after)
        {
            return Ok([after, real]);
        }
    }
}

/// The agent's arguments and variables, once the shell that `reads` it has made its files on `vm` from `script`.
pub fn starts(
    run: &Run,
    vm: &Vm,
    (reads, script): (&str, &str),
) -> Go<(Vec<String>, BTreeMap<String, String>)> {
    let (sets, exec) = script.rsplit_once("\nexec ").expect("an agent to run");
    let (exec, mark) = exec.trim_end().rsplit_once('\n').expect("its end");
    let words = exec.split("' '").map(|w| w.trim_matches('\''));
    let mut words = words.map(|w| w.replace(r"'\''", "'"));
    if !words.next().is_some_and(|name| vm.agent(&name)) {
        return exit(127);
    }
    let mut shell = vm.shell(reads);
    shell.stdin(Stdio::piped());
    let typed = format!("{sets}\nexec env -0\n{mark}\n");
    let (code, [set, why]) = ran(run, shell, &typed)?;
    if code != 0 {
        return Err(Exit(code, String::from_utf8_lossy(&why).into_owned()));
    }
    let set = String::from_utf8(set).expect("utf8");
    let vars = set.split('\0').filter_map(|v| v.split_once('='));
    let vars = vars.map(|(k, v)| (k.to_owned(), v.to_owned()));
    Ok((words.collect(), vars.collect()))
}
