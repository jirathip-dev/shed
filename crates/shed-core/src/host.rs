use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

use crate::clock::Hands;
use crate::runner::stand::Stands;

type Kept = Mutex<BTreeMap<TypeId, Arc<dyn Any + Send + Sync>>>;

/// What a server or a command takes from its process; a test makes one for each, so several share a process.
pub struct Host {
    vars: BTreeMap<OsString, OsString>,
    exe: PathBuf,
    cwd: PathBuf,
    hands: Option<Hands>,
    kept: Kept,
    stands: Arc<Stands>,
    pid: Option<i32>,
    tty: Option<File>,
}

impl Host {
    /// A host of its own, on the real clock unless it is given [`Hands`].
    #[must_use]
    pub fn new(
        vars: BTreeMap<OsString, OsString>,
        (exe, cwd): (PathBuf, PathBuf),
        hands: Option<Hands>,
    ) -> Arc<Self> {
        Arc::new(Self {
            vars,
            exe,
            cwd,
            hands,
            kept: Kept::default(),
            stands: Arc::default(),
            pid: None,
            tty: None,
        })
    }

    pub(crate) fn child(
        &self,
        (vars, cwd): (BTreeMap<OsString, OsString>, PathBuf),
        pid: i32,
        tty: Option<File>,
    ) -> Arc<Self> {
        Arc::new(Self {
            vars,
            exe: self.exe.clone(),
            cwd,
            hands: self.hands.clone(),
            kept: Kept::default(),
            stands: Arc::clone(&self.stands),
            pid: Some(pid),
            tty,
        })
    }

    pub(crate) fn stands(&self) -> &Stands {
        &self.stands
    }

    /// Its process id, when it is a program's that runs on a thread.
    #[must_use]
    pub fn pid(&self) -> Option<i32> {
        self.pid
    }

    /// The terminal it runs in.
    #[must_use]
    pub fn tty(&self) -> Option<&File> {
        self.tty.as_ref()
    }

    /// Its binary.
    #[must_use]
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Its variables.
    #[must_use]
    pub fn vars(&self) -> &BTreeMap<OsString, OsString> {
        &self.vars
    }

    pub(crate) fn hands(&self) -> Option<&Hands> {
        self.hands.as_ref()
    }
}

thread_local!(static HOST: RefCell<Option<Arc<Host>>> = const { RefCell::new(None) });

/// This thread's host, when a test gave it one; none once the thread's own values are being dropped.
#[must_use]
pub fn given() -> Option<Arc<Host>> {
    HOST.try_with(|h| h.borrow().clone()).ok().flatten()
}

/// Runs `f` with `host` as this thread's host.
pub fn within<T>(host: Option<Arc<Host>>, f: impl FnOnce() -> T) -> T {
    struct Back(Option<Arc<Host>>);
    impl Drop for Back {
        fn drop(&mut self) {
            HOST.with(|h| h.replace(self.0.take()));
        }
    }
    let _back = Back(HOST.with(|h| h.replace(host)));
    f()
}

/// Starts a thread that shares this one's host.
pub fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    let host = given();
    std::thread::spawn(move || within(host, f))
}

/// Gives every thread of the runtime `builder` makes this thread's host.
pub fn share(builder: &mut tokio::runtime::Builder) -> &mut tokio::runtime::Builder {
    let host = given();
    builder.on_thread_start(move || drop(HOST.with(|h| h.replace(host.clone()))))
}

/// The one `T` this host keeps for its whole life.
#[must_use]
pub fn own<T: Default + Send + Sync + 'static>() -> Arc<T> {
    static PROCESS: OnceLock<Kept> = OnceLock::new();
    let host = given();
    let kept = match &host {
        Some(host) => &host.kept,
        None => PROCESS.get_or_init(Kept::default),
    };
    let mut kept = crate::lock(kept);
    let one = kept.entry(TypeId::of::<T>());
    let one = Arc::clone(one.or_insert_with(|| Arc::<T>::default()));
    one.downcast().unwrap_or_default()
}

/// The variable `key` of the host a test gave this thread; `None`: ask the process.
#[must_use]
pub fn var_os(key: impl AsRef<OsStr>) -> Option<Option<OsString>> {
    Some(given()?.vars.get(key.as_ref()).cloned())
}

/// The binary this runs from.
pub fn exe() -> io::Result<PathBuf> {
    let exe = given().map(|h| h.exe.clone());
    exe.map_or_else(std::env::current_exe, Ok)
}

/// The working directory.
pub fn cwd() -> io::Result<PathBuf> {
    let cwd = given().map(|h| h.cwd.clone());
    cwd.map_or_else(std::env::current_dir, Ok)
}

/// `path`, from the working directory a test gave this thread.
#[must_use]
pub fn at(path: PathBuf) -> PathBuf {
    match given() {
        Some(host) => host.cwd.join(path),
        None => path,
    }
}

/// Waits until `file` is on the disk; only a release build also empties the drive's own cache, 4 ms a file on a Mac.
pub fn settle(file: &File) -> io::Result<()> {
    if cfg!(debug_assertions) {
        return Ok(rustix::fs::fsync(file)?);
    }
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Count(Mutex<u32>);

    fn add() -> u32 {
        let count = own::<Count>();
        let mut n = count.0.lock().unwrap();
        *n += 1;
        *n
    }

    #[test]
    fn each_host_has_its_own_variables_binary_folder_and_state_on_every_thread_it_starts() {
        let host = || {
            let vars = [("NAME".into(), "one".into())].into();
            Some(Host::new(vars, ("/bin/one".into(), "/one".into()), None))
        };
        let (one, two) = (host(), host());
        let seen = || (var_os("NAME"), exe().unwrap(), cwd().unwrap(), add());
        let on_threads = move || {
            let threads = share(&mut tokio::runtime::Builder::new_multi_thread())
                .worker_threads(1)
                .build()
                .unwrap();
            let task = threads
                .block_on(threads.spawn(async move { seen() }))
                .unwrap();
            (seen(), spawn(seen).join().unwrap(), task)
        };
        let saw = |n| {
            (
                Some(Some("one".into())),
                "/bin/one".into(),
                "/one".into(),
                n,
            )
        };
        assert_eq!(within(one.clone(), on_threads), (saw(2), saw(3), saw(1)));
        assert_eq!(within(one, seen), saw(4), "its state outlives the call");
        assert_eq!(within(two, seen), saw(1));
        assert!(given().is_none() && var_os("NAME").is_none());
        assert_eq!(exe().unwrap(), std::env::current_exe().unwrap());
    }
}
