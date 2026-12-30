use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::fd::AsFd as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use rustix::process::Signal;
use shed_host::clock;
use shed_host::runner::Woke;

use super::{Call, Go, is_on, says, until};

const TICK: Duration = Duration::from_millis(20);

struct Door {
    holder: String,
    forward: Arc<AtomicI32>,
    listener: Arc<TcpListener>,
}

#[derive(Default)]
struct Doors {
    by_port: BTreeMap<PathBuf, Door>,
    last: BTreeMap<PathBuf, Arc<AtomicI32>>,
}

fn doors() -> MutexGuard<'static, Doors> {
    static DOORS: LazyLock<Mutex<Doors>> = LazyLock::new(Mutex::default);
    DOORS.lock().unwrap_or_else(PoisonError::into_inner)
}

const KILLED: i32 = Signal::KILL.as_raw();
const STOPPED: i32 = Signal::STOP.as_raw();

/// Sends `signal` to the last tunnel of the provider in `root`.
pub fn signal(root: &Path, signal: Signal) {
    let last = doors().last.get(root).cloned();
    last.expect("a tunnel")
        .store(signal.as_raw(), Ordering::Relaxed);
}

fn kept(home: &Path, port: u16) -> PathBuf {
    home.join(".ports").join(port.to_string())
}

/// What holds `port` on the machine at `home`, and the loopback port that stands for it.
pub fn holder(home: &Path, port: u16) -> Option<(String, u16)> {
    let doors = doors();
    let door = doors.by_port.get(&kept(home, port))?;
    let at = door.listener.local_addr().ok()?;
    Some((door.holder.clone(), at.port()))
}

/// Ends what holds `port` on the machine at `home`.
pub fn free(home: &Path, port: u16) {
    if let Some(door) = doors().by_port.remove(&kept(home, port)) {
        door.forward.store(KILLED, Ordering::Relaxed);
    }
}

fn pump(mut from: TcpStream, mut to: TcpStream, state: &AtomicI32) {
    let mut bytes = [0; 8192];
    while let Ok(n @ 1..) = from.read(&mut bytes) {
        clock::poll(clock::PATIENCE, || state.load(Ordering::Relaxed) != STOPPED);
        if to.write_all(&bytes[..n]).is_err() {
            break;
        }
    }
    to.shutdown(Shutdown::Write).ok();
}

#[derive(Default)]
struct Joined(Vec<([TcpStream; 2], [JoinHandle<()>; 2])>);

impl Joined {
    fn join(&mut self, ends: [TcpStream; 2], state: &Arc<AtomicI32>) -> io::Result<()> {
        self.0
            .retain(|(_, pumps)| !pumps.iter().all(JoinHandle::is_finished));
        let [far, near] = &ends;
        let pumps = [
            (far.try_clone()?, near.try_clone()?),
            (near.try_clone()?, far.try_clone()?),
        ];
        let pumps = pumps.map(|(from, to)| {
            let state = Arc::clone(state);
            std::thread::spawn(move || pump(from, to, &state))
        });
        self.0.push((ends, pumps));
        Ok(())
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        for line in self.0.iter().flat_map(|(ends, _)| ends) {
            line.shutdown(Shutdown::Both).ok();
        }
    }
}

pub fn holds(call: &Call<'_>, id: &str) -> Go<()> {
    if is_on("FAKE_CLOUD_NO_TUNNEL") {
        return says("no route to the sandbox");
    }
    if call.root.join("no-route").exists() {
        return says("no answer from vm.example as someone");
    }
    let home = call.home(id).filter(|_| call.flag("--reverse").is_some());
    let Some(home) = home else {
        return says("no such vm");
    };
    let mut names = ["--local", "--remote"];
    if is_on("FAKE_CLOUD_SWAPPED") {
        names.reverse();
    }
    let port = |name: &str| call.flag(name).and_then(|p| p.parse::<u16>().ok());
    let (Some(to), Some(port)) = (port(names[0]), port(names[1])) else {
        return says("no port");
    };
    let kept = kept(&home, port);
    fs::create_dir_all(home.join(".ports"))?;
    let again = fs::read_to_string(&kept).ok();
    let at: u16 = again.map_or(0, |p| p.parse().expect("a port"));
    let listener = Arc::new(TcpListener::bind(("127.0.0.1", at))?);
    listener.set_nonblocking(true)?;
    fs::write(&kept, listener.local_addr()?.port().to_string())?;
    let state = Arc::new(AtomicI32::new(0));
    let lingers = call.root.join("linger").exists();
    let host = shed_host::host::given().expect("a stand-in has a host");
    let pid = host.pid().unwrap_or_default();
    let door = Door {
        holder: format!("{pid}:thread"),
        forward: Arc::clone(&state),
        listener: Arc::clone(&listener),
    };
    let mut all = doors();
    all.by_port.insert(kept.clone(), door);
    all.last.insert(call.root.clone(), Arc::clone(&state));
    drop(all);
    let mut open = Joined::default();
    loop {
        let woke = call.run.wait(Some(listener.as_fd()), TICK);
        let told = state.load(Ordering::Relaxed);
        if woke == Woke::End || told == KILLED {
            break;
        }
        if told == STOPPED {
            let goes_on = || state.load(Ordering::Relaxed) != STOPPED;
            if until(call.run, goes_on).is_err() {
                break;
            }
            continue;
        }
        let Ok((far, _)) = listener.accept() else {
            continue;
        };
        far.set_nonblocking(false)?;
        let Ok(near) = TcpStream::connect(("127.0.0.1", to)) else {
            continue;
        };
        open.join([far, near], &state)?;
    }
    state.store(KILLED, Ordering::Relaxed);
    drop(open);
    let mut all = doors();
    let ours = |door: &Door| Arc::ptr_eq(&door.forward, &state);
    if !lingers && all.by_port.get(&kept).is_some_and(ours) {
        all.by_port.remove(&kept);
    }
    Ok(())
}

#[test]
fn a_tunnel_lets_go_of_a_connection_that_ended_and_ends_the_rest_with_it() {
    let door = TcpListener::bind("127.0.0.1:0").expect("a port");
    let pair = || {
        let ours = TcpStream::connect(door.local_addr().expect("its port")).expect("connected");
        (ours, door.accept().expect("accepted").0)
    };
    let join = |open: &mut Joined| {
        let ((client, far), (server, near)) = (pair(), pair());
        open.join([far, near], &Arc::default()).expect("joined");
        [client, server]
    };
    let mut open = Joined::default();
    let [mut client, mut server] = join(&mut open);
    drop(join(&mut open));
    let ended = || open.0[1].1.iter().all(JoinHandle::is_finished);
    assert!(clock::poll(clock::PATIENCE, ended));
    let _third = join(&mut open);
    assert_eq!(open.0.len(), 2, "the one that ended is gone");
    server.write_all(b"on").expect("sent");
    client.read_exact(&mut [0; 2]).expect("the first goes on");
    drop(open);
    assert_eq!(client.read(&mut [0]).expect("its end"), 0);
}
