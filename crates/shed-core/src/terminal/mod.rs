pub mod exit;
pub mod io;
pub mod status;

pub use status::Wake;

use std::ffi::OsStr;
use std::fs::File;
use std::io::{ErrorKind::BrokenPipe, Write as _};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use rustix::termios::tcgetwinsize;
use tokio::sync::{mpsc, watch};

use crate::Error;
use crate::history::{History, Log};
use crate::proctree::terminal_pid;
use crate::runner::ExitStatus;
use crate::screen::{Screen, Size, Snapshot};
use exit::{is_child, reap, runtime};
use io::{batches, feed_loop, read_loop, stage, write_loop};
use status::{Status, bump};

pub struct Terminal {
    pty: Weak<File>,
    input: mpsc::UnboundedSender<Input>,
    screen: Arc<Mutex<Screen>>,
    outputs: Arc<Outputs>,
    watch: Arc<watch::Sender<Status>>,
    pid: i32,
    released: AtomicBool,
    stop: Arc<Mutex<Option<UnixStream>>>,
    reader: Mutex<Option<std::thread::JoinHandle<()>>>,
    reaper: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// A terminal [`Terminal::detach`]ed from this process: its program runs on, and its output waits in the PTY.
pub struct Detached {
    /// The PTY's master.
    pub master: OwnedFd,
    /// [`Screen::repaint`] of its screen when it was detached.
    pub repaint: String,
}

type Outputs = Mutex<Option<Vec<mpsc::Sender<Arc<[u8]>>>>>;
type Input = (Vec<u8>, SyncSender<std::io::Result<()>>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn checked_pid(raw: i32) -> Result<Pid, Error> {
    terminal_pid(raw).ok_or_else(|| Error::Io(std::io::ErrorKind::InvalidInput.into()))
}

impl Terminal {
    pub fn spawn<S, K, V>(
        cmd: &[S],
        cwd: &Path,
        env: impl IntoIterator<Item = (K, V)>,
        size: Size,
    ) -> Result<Self, Error>
    where
        S: AsRef<OsStr>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        Self::spawn_with(cmd, cwd, env, size, &History::default(), None)
    }

    pub fn spawn_with<S, K, V>(
        cmd: &[S],
        cwd: &Path,
        env: impl IntoIterator<Item = (K, V)>,
        size: Size,
        history: &History,
        stderr: Option<OwnedFd>,
    ) -> Result<Self, Error>
    where
        S: AsRef<OsStr>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        let (program, args) = cmd.split_first().ok_or(Error::EmptyCommand)?;
        let screen = history.restore(size, None)?;
        let log = Log::open(history)?;
        let (pty, pts) = pty_process::blocking::open()?;
        pty.resize(pty_process::Size::new(size.rows.max(1), size.cols.max(1)))?;
        let child = crate::runner::pty(program, args, cwd, env, pts, stderr)?;
        let pid = i32::try_from(child.id())
            .map_err(|_| Error::Io(std::io::Error::other("pid out of range")))?;
        Self::start(
            OwnedFd::from(pty).into(),
            checked_pid(pid)?,
            true,
            screen,
            log,
        )
    }

    pub fn adopt(
        master: OwnedFd,
        pid: i32,
        history: &History,
        repaint: Option<&str>,
    ) -> Result<Self, Error> {
        let child_pid = checked_pid(pid)?;
        let ws = tcgetwinsize(&master).map_err(std::io::Error::from)?;
        let size = Size {
            rows: ws.ws_row,
            cols: ws.ws_col,
        };
        let mut screen = history.restore(size, repaint)?;
        screen.rejoin(repaint.unwrap_or_default());
        screen.take_replies();
        screen.take_reports();
        let log = Log::open(history)?;
        let child = repaint.is_some() && is_child(child_pid);
        Self::start(master.into(), child_pid, child, screen, log)
    }

    fn start(
        master: File,
        child_pid: Pid,
        child: bool,
        screen: Screen,
        log: Option<Log>,
    ) -> Result<Self, Error> {
        let runtime = runtime()?;
        let (input, inputs) = mpsc::unbounded_channel();
        let screen = Arc::new(Mutex::new(screen));
        let reader = Arc::new(master);
        let pty = Arc::downgrade(&reader);
        let outputs = Arc::new(Mutex::new(Some(Vec::new())));
        let watch = Arc::new(watch::Sender::new(Status {
            changes: 0,
            ended: false,
            last_output: crate::clock::now(),
            report: None,
            records: Vec::new(),
            idle_after: None,
            stuck: false,
            exit: None,
        }));
        let (sink, subs) = (Arc::clone(&screen), Arc::clone(&outputs));
        let watcher = Arc::clone(&watch);
        let adopted = !child;
        let replies = input.clone();
        let (stop, stopped) = UnixStream::pair()?;
        let stop = Arc::new(Mutex::new(Some(stop)));
        let held = Arc::clone(&stop);
        let reader = std::thread::spawn(move || {
            let (screen, outputs) = (Arc::clone(&sink), Arc::clone(&subs));
            let watch = Arc::clone(&watcher);
            let (logs, logger) = match log {
                Some(mut log) => {
                    let (tx, handle) = stage(move |rx: Receiver<Vec<u8>>| {
                        batches(&rx).try_for_each(|bytes| log.append(&bytes).ok())
                    });
                    (Some(tx), Some(handle))
                }
                None => (None, None),
            };
            let (chunks, feeder) =
                stage(move |rx| feed_loop(&rx, &replies, &screen, &outputs, &watch, logs));
            let detached = read_loop(&reader, &stopped, &chunks);
            drop(chunks);
            *lock(&held) = None;
            feeder.join().ok();
            if let Some(logger) = logger {
                logger.join().ok();
            }
            drop(reader);
            *lock(&subs) = None;
            if detached {
                return;
            }
            bump(&watcher, |s| {
                if adopted {
                    s.exit.get_or_insert(Ok(ExitStatus::from_raw(0)));
                }
                s.end(true);
            });
        });
        let reaping = child.then(|| runtime.spawn(reap(child_pid, Arc::clone(&watch))));
        runtime.spawn(write_loop(Weak::clone(&pty), inputs, Arc::clone(&watch)));
        Ok(Self {
            pty,
            input,
            screen,
            outputs,
            watch,
            pid: child_pid.as_raw_nonzero().get(),
            released: AtomicBool::new(false),
            stop,
            reader: Mutex::new(Some(reader)),
            reaper: Mutex::new(reaping),
        })
    }

    pub fn detach(&self) -> Result<Detached, Error> {
        let master = self.master()?;
        self.release();
        let stop = lock(&self.stop).as_ref().map(UnixStream::try_clone);
        stop.ok_or_else(|| Error::Io(BrokenPipe.into()))??
            .write_all(b"x")?;
        if let Some(reader) = lock(&self.reader).take() {
            reader.join().ok();
        }
        if let Some(reaper) = lock(&self.reaper).take() {
            reaper.abort();
            while !reaper.is_finished() {
                crate::clock::sleep(Duration::from_millis(1));
            }
        }
        let repaint = lock(&self.screen).repaint();
        Ok(Detached { master, repaint })
    }

    pub fn master(&self) -> Result<OwnedFd, Error> {
        Ok(self.open_pty()?.try_clone()?.into())
    }

    /// Leaves the program running when the terminal is dropped.
    pub fn release(&self) {
        self.released.store(true, Ordering::Relaxed);
    }

    /// The program's process id; it also leads the terminal's session and process group.
    #[must_use]
    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// The visible screen as plain text.
    #[must_use]
    pub fn screen(&self) -> String {
        lock(&self.screen).text()
    }

    #[must_use]
    pub fn snapshot(&self) -> (u64, Snapshot) {
        let screen = lock(&self.screen);
        (self.changes(), screen.snapshot())
    }

    /// Counts up on every output chunk, report, resize and PTY close; the screen changes only with it.
    #[must_use]
    pub fn changes(&self) -> u64 {
        self.watch.borrow().changes
    }

    /// Whether the program has turned bracketed paste on.
    #[must_use]
    pub fn bracketed_paste(&self) -> bool {
        lock(&self.screen).bracketed_paste()
    }

    /// `f` of the screen, locked while it runs.
    pub fn with_screen<T>(&self, f: impl FnOnce(&Screen) -> T) -> T {
        f(&lock(&self.screen))
    }

    fn open_pty(&self) -> Result<Arc<File>, Error> {
        (self.pty.upgrade()).ok_or_else(|| Error::Io(std::io::ErrorKind::BrokenPipe.into()))
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if !self.released.load(Ordering::Relaxed)
            && matches!(self.try_wait(), Ok(None))
            && let Some(group) = terminal_pid(self.pid)
        {
            kill_process_group(group, Signal::KILL).ok();
        }
    }
}
