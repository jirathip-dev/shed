use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use shed_host::clock;
use shed_host::runner::{Killed, Run};

use crate::spawn::Program;

const CLOSED: &str = "Connection to host closed by remote host.";
const REKEYED: &str = "Host key verification failed.";
const RETRANSMIT: Duration = Duration::from_millis(200);
const LOOK: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub enum Far {
    Shed(PathBuf),
    Says(String),
    Script(PathBuf),
}

type Found = BTreeMap<String, String>;

struct Open {
    target: String,
    reached: String,
    ended: Arc<AtomicBool>,
    killed: Killed,
    ends: Vec<UnixStream>,
    stderr: Option<File>,
}

#[derive(Default)]
struct State {
    faults: Vec<[String; 3]>,
    written: Option<Instant>,
    lost: f64,
    far: BTreeMap<String, Far>,
    open: Vec<Weak<Open>>,
    log: Vec<String>,
    sent: Vec<u8>,
}

#[derive(Default)]
pub struct Ssh(Mutex<State>, Condvar);

impl State {
    fn found(&self, target: &str) -> Found {
        let ours = self.faults.iter().filter(|f| f[0] == target || f[0] == "*");
        ours.map(|[_, fault, value]| (fault.clone(), value.clone()))
            .collect()
    }
}

fn number(value: &str, or: f64) -> f64 {
    value.parse().unwrap_or(or)
}

impl Ssh {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn joins(&self, target: &str, far: Far) {
        self.state().far.insert(target.to_owned(), far);
    }

    /// The faults from `now` on, in the lines `scripts/fake-link.py` reads: `TARGET|* FAULT [VALUE]`.
    pub fn fault(&self, faults: &str, now: Instant) {
        let mut state = self.state();
        let lines = faults.lines().map(|l| {
            let mut words = l.split_whitespace().map(str::to_owned);
            [(); 3].map(|()| words.next().unwrap_or_default())
        });
        (state.faults, state.written) = (lines.collect(), Some(now));
        for open in std::mem::take(&mut state.open) {
            let Some(link) = open.upgrade() else { continue };
            if state.found(&link.target).contains_key("cut") {
                link.stderr
                    .as_ref()
                    .map(|mut e| writeln!(e, "{CLOSED}").ok());
                link.end();
            } else {
                state.open.push(open);
            }
        }
        drop(state);
        self.1.notify_all();
    }

    /// Each call's arguments but a forward's, a line a call.
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    /// Every byte that went toward a target.
    pub fn sent(&self) -> Vec<u8> {
        self.state().sent.clone()
    }

    /// Runs as `ssh [-F file] [-o K=V]... [-R remote:local] [--] TARGET CMD...`.
    pub fn run(&self, run: Run) {
        let mut args = run.args.iter().map(String::as_str).peekable();
        let (mut options, mut spec) = (BTreeMap::new(), None);
        while let Some(flag) = args.next_if(|a| ["-F", "-o", "-R"].contains(a)) {
            let value = args.next().unwrap_or_default();
            if flag == "-R" {
                spec = value.split_once(':');
            } else if flag == "-o" {
                options.extend(value.split_once('='));
            }
        }
        let target = args.find(|a| *a != "--").unwrap_or_default().to_owned();
        let command = args.collect::<Vec<_>>().join(" ");
        if spec.is_none() {
            self.state().log.push(run.args.join(" "));
        }
        let timeout = options.get("ConnectTimeout").copied().unwrap_or("10");
        let reached = match self.connect(&target, timeout) {
            Ok(reached) => reached,
            Err(why) => {
                run.stderr.map(|mut e| writeln!(e, "{why}").ok());
                return;
            }
        };
        let ended = Arc::<AtomicBool>::default();
        let open = |ends: &[&UnixStream]| {
            let link = Arc::new(Open {
                target: target.clone(),
                reached: reached.clone(),
                ended: Arc::clone(&ended),
                killed: run.killed.clone(),
                ends: ends.iter().map(|e| e.try_clone().expect("clone")).collect(),
                stderr: run.stderr.as_ref().and_then(|e| e.try_clone().ok()),
            });
            self.state().open.push(Arc::downgrade(&link));
            link
        };
        if let Some((remote, local)) = spec {
            return self.forward(remote, local, &run.line, &open);
        }
        let Some(far) = self.far(&reached, &command, run.stderr.as_ref()) else {
            run.stderr
                .as_ref()
                .map(|mut e| writeln!(e, "no route to {reached}").ok());
            return;
        };
        self.join(&run.line, &far, &open(&[&run.line, &far]));
    }

    fn connect(&self, target: &str, timeout: &str) -> Result<String, String> {
        let found = self.state().found(target);
        let refused = |why| format!("ssh: connect to host {target} port 22: {why}");
        if found.contains_key("cut") {
            return Err(refused("Connection refused"));
        }
        if found.contains_key("rekey") {
            return Err(REKEYED.to_owned());
        }
        if let Some(secs) = found.get("gone") {
            let secs = number(secs, number(timeout, 10.0));
            clock::sleep(Duration::from_secs_f64(secs));
            return Err(refused("Operation timed out"));
        }
        Ok(found
            .get("moved")
            .cloned()
            .unwrap_or_else(|| target.to_owned()))
    }

    fn far(&self, reached: &str, command: &str, stderr: Option<&File>) -> Option<UnixStream> {
        let far = self.state().far.get(reached).cloned()?;
        if let Far::Shed(dir) = &far {
            return UnixStream::connect(shed_host::Paths::in_dir(dir).socket).ok();
        }
        let (ours, theirs) = UnixStream::pair().expect("a pair");
        let stdio = |s: &UnixStream| OwnedFd::from(s.try_clone().expect("clone"));
        match far {
            Far::Says(line) => {
                std::thread::spawn(move || {
                    BufReader::new(&theirs).read_line(&mut String::new()).ok();
                    writeln!(&theirs, "{line}").ok();
                });
            }
            Far::Script(dir) => {
                let mut sh = Program::new("sh");
                sh.args(["-c", command])
                    .env("PATH", crate::common::path_from(&[&dir]))
                    .stdin(stdio(&theirs))
                    .stdout(stdio(&theirs));
                if let Some(stderr) = stderr {
                    sh.stderr(stderr.try_clone().expect("clone"));
                }
                let mut sh = sh.spawn().expect("sh");
                std::thread::spawn(move || sh.wait());
            }
            Far::Shed(_) => {}
        }
        Some(ours)
    }

    fn join(&self, near: &UnixStream, far: &UnixStream, link: &Open) {
        std::thread::scope(|s| {
            let clock = shed_host::host::given();
            s.spawn(|| shed_host::host::within(clock, || self.pump(near, far, link, true)));
            self.pump(far, near, link, false);
            link.end();
        });
    }

    fn pump(&self, from: &UnixStream, to: &UnixStream, link: &Open, toward: bool) {
        let (mut from, mut to) = (from, to);
        let mut bytes = vec![0; 1 << 16];
        while let Ok(n @ 1..) = from.read(&mut bytes) {
            if !self.passes(link) {
                break;
            }
            if toward {
                self.state().sent.extend(&bytes[..n]);
            }
            if to.write_all(&bytes[..n]).is_err() {
                break;
            }
        }
        if link.over() {
            link.end();
        }
        to.shutdown(Shutdown::Write).ok();
    }

    fn passes(&self, link: &Open) -> bool {
        let mut state = self.state();
        loop {
            let found = state.found(&link.target);
            if found.contains_key("cut") || link.over() {
                return false;
            }
            let there = found.get("moved").unwrap_or(&link.target);
            let mut held = ["hang", "gone"].iter().any(|f| found.contains_key(*f));
            held |= *there != link.reached;
            if let (Some(secs), Some(written)) = (found.get("stall"), state.written) {
                held |= clock::now() < written + Duration::from_secs_f64(number(secs, 0.0));
            }
            if held {
                let waited = self.1.wait_timeout(state, LOOK);
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
                continue;
            }
            let waits = |f: &str| found.get(f).map_or(0.0, |v| number(v, 0.0));
            let mut delay = Duration::from_secs_f64(waits("latency") / 1000.0);
            state.lost += waits("loss") / 100.0;
            if state.lost >= 1.0 {
                state.lost -= 1.0;
                delay += RETRANSMIT;
            }
            drop(state);
            if !delay.is_zero() {
                clock::sleep(delay);
            }
            return true;
        }
    }

    fn forward(
        &self,
        remote: &str,
        local: &str,
        tunnel: &UnixStream,
        open: &(dyn Fn(&[&UnixStream]) -> Arc<Open> + Sync),
    ) {
        let listener = UnixListener::bind(remote).expect("the forward's socket");
        let over = AtomicBool::new(false);
        let clock = shed_host::host::given();
        std::thread::scope(|s| {
            s.spawn(|| {
                for conn in listener.incoming().map_while(Result::ok) {
                    if over.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(up) = UnixStream::connect(local) else {
                        continue;
                    };
                    let (link, clock) = (open(&[&conn, &up]), clock.clone());
                    s.spawn(move || {
                        shed_host::host::within(clock, || self.join(&up, &conn, &link));
                    });
                }
            });
            let link = open(&[tunnel]);
            let mut tunnel = tunnel;
            while matches!(tunnel.read(&mut [0; 512]), Ok(1..)) {}
            over.store(true, Ordering::SeqCst);
            link.ended.store(true, Ordering::SeqCst);
            for open in self.state().open.iter().filter_map(Weak::upgrade) {
                if Arc::ptr_eq(&open.ended, &link.ended) {
                    open.end();
                }
            }
            UnixStream::connect(remote).ok();
        });
        std::fs::remove_file(Path::new(remote)).ok();
    }
}

impl Open {
    fn over(&self) -> bool {
        self.ended.load(Ordering::SeqCst) || self.killed.get()
    }

    fn end(&self) {
        for end in &self.ends {
            end.shutdown(Shutdown::Both).ok();
        }
    }
}
