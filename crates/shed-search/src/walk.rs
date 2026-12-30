use std::fs;
use std::io::Read as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::{Error, Limit, Limits};

const BINARY_PROBE: usize = 8192;
const PARALLEL_MIN: usize = 16;
const BATCH_SIZE: usize = 128;
const MAX_THREADS: usize = 8;
const MAX_RESERVE: usize = 16 << 20;

pub(crate) fn read(path: &Path, limits: &Limits) -> Result<Vec<u8>, Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
    let file = fs::File::open(path).map_err(io)?;
    let size = file.metadata().map_err(io)?.len();
    if size > limits.bytes {
        return Err(limits.over(Limit::Bytes, &path.display().to_string()));
    }
    let cap = usize::try_from(size).unwrap_or(0).min(MAX_RESERVE);
    let mut bytes = Vec::with_capacity(cap);
    file.take(limits.bytes)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    Ok(bytes)
}

pub(crate) struct Tree<'a> {
    pub(crate) root: &'a Path,
    pub(crate) hidden: bool,
    pub(crate) globs: &'a [String],
    pub(crate) limits: &'a Limits,
    pub(crate) expired: &'a dyn Fn() -> bool,
}

struct Candidate {
    path: PathBuf,
    rel: String,
}

type Work<'a, T> = dyn Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync + 'a;
type Collect<'a, T> = dyn FnMut(&str, T) -> Result<(), Error> + 'a;

enum Outcome<T> {
    Skipped,
    Expired,
    Found(T),
}

struct PathGlob {
    drops: bool,
    dirs: bool,
    rule: Gitignore,
}

impl PathGlob {
    fn read(glob: &str, root: &Path) -> Result<Self, Error> {
        let mut rule = GitignoreBuilder::new(root);
        let rule = rule
            .add_line(None, &as_git_reads(glob))
            .and_then(|rule| rule.build())
            .map_err(|e| Error::Query(format!("bad glob {glob:?}: {e}")))?;
        let drops = rule.num_whitelists() > 0;
        Ok(Self {
            drops,
            dirs: drops || glob.trim_end().ends_with('/'),
            rule,
        })
    }
}

fn ignore_file(file: &Path, root: &Path) -> Gitignore {
    let mut rules = GitignoreBuilder::new(root);
    let bytes = fs::read(file).unwrap_or_default();
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    for line in text.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Ok(line) = str::from_utf8(line) {
            rules.add_line(None, &as_git_reads(line)).ok();
        }
    }
    rules.build().unwrap_or_else(|_| Gitignore::empty())
}

fn as_git_reads(rule: &str) -> String {
    let mut out = String::with_capacity(rule.len());
    let mut rest = rule;
    let mut sets = true;
    while let Some(c) = rest.chars().next() {
        let (plain, len) = match c {
            '\\' if rest.starts_with(r"\\") => (Some(r"[\]"), 2),
            '\\' if rest.trim_end_matches(' ') == r"\/" => (Some(r"[\]"), 1),
            '\\' => (None, 1 + rest.chars().nth(1).map_or(0, char::len_utf8)),
            '{' => (Some(r"\{"), 1),
            '}' => (Some(r"\}"), 1),
            '[' => {
                let set = if sets { set_len(rest) } else { None };
                sets = set.is_some();
                set.map_or((Some(r"\["), 1), |len| (None, len))
            }
            _ => (None, c.len_utf8()),
        };
        let (read, after) = rest.split_at(len);
        out.push_str(plain.unwrap_or(read));
        rest = after;
    }
    out
}

fn set_len(rule: &str) -> Option<usize> {
    let body = rule.strip_prefix('[')?;
    let body = body.strip_prefix(['!', '^']).unwrap_or(body);
    let mut rest = body;
    loop {
        let c = rest.chars().next()?;
        if c == ']' && rest.len() < body.len() {
            return Some(rule.len() - rest.len() + 1);
        }
        let class = rest.strip_prefix("[:").and_then(|name| {
            let end = name.trim_start_matches(|c: char| c.is_ascii_lowercase());
            end.strip_prefix(":]")
        });
        rest = class.or_else(|| rest.get(c.len_utf8()..))?;
    }
}

struct Walk<'a, T> {
    tree: &'a Tree<'a>,
    work: &'a Work<'a, T>,
    collect: &'a mut Collect<'a, T>,
    globs: Vec<PathGlob>,
    rules: Vec<Gitignore>,
    files: usize,
    bytes: u64,
    pending: Vec<Candidate>,
    buf: Vec<u8>,
    threads: usize,
}

pub(crate) fn walk_parallel<'a, T: Send>(
    tree: &'a Tree<'a>,
    work: &'a Work<'a, T>,
    collect: &'a mut Collect<'a, T>,
) -> Result<usize, Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", tree.root.display()));
    let root = fs::canonicalize(tree.root).map_err(io)?;
    let threads = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(MAX_THREADS);
    let lines = tree.globs.iter().flat_map(|g| g.lines());
    let mut globs = lines
        .map(|g| PathGlob::read(g, &root))
        .collect::<Result<Vec<_>, _>>()?;
    globs.retain(|g| !g.rule.is_empty());
    let mut w = Walk {
        tree,
        work,
        collect,
        globs,
        rules: Vec::new(),
        files: 0,
        bytes: 0,
        pending: Vec::new(),
        buf: Vec::new(),
        threads,
    };
    if root.is_file() {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        w.enqueue(root.clone(), name.into_owned())?;
    } else {
        w.above(&root);
        w.dir(&root, "", None)?;
    }
    w.flush()?;
    Ok(w.files)
}

impl<T: Send> Walk<'_, T> {
    fn above(&mut self, root: &Path) {
        let Some(top) = root.ancestors().find(|d| d.join(".git").exists()) else {
            return;
        };
        let git = top.join(".git");
        let git_dir = match fs::read_to_string(&git) {
            Ok(file) => {
                let dir = top.join(file.trim().strip_prefix("gitdir: ").unwrap_or_default());
                let common = fs::read_to_string(dir.join("commondir")).unwrap_or_default();
                dir.join(common.trim())
            }
            Err(_) => git,
        };
        self.rules
            .push(ignore_file(&git_dir.join("info/exclude"), top));
        let mut above: Vec<_> = root.ancestors().skip(1).collect();
        above.retain(|dir| dir.starts_with(top));
        let above = above.iter().rev();
        self.rules
            .extend(above.map(|dir| ignore_file(&dir.join(".gitignore"), dir)));
    }

    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        let mut verdicts = self.rules.iter().rev().map(|r| r.matched(path, is_dir));
        verdicts
            .find(|m| !m.is_none())
            .is_some_and(|m| m.is_ignore())
    }

    fn last_glob(&self, path: &Path, is_dir: bool) -> Option<usize> {
        self.globs
            .iter()
            .rposition(|g| (g.dirs || !is_dir) && !g.rule.matched(path, is_dir).is_none())
    }

    fn drops(&self, glob: usize) -> bool {
        self.globs.get(glob).is_some_and(|g| g.drops)
    }

    fn check(&self, at: &str) -> Result<(), Error> {
        if (self.tree.expired)() {
            return Err(self.tree.limits.over(Limit::Deadline, at));
        }
        Ok(())
    }

    fn wanted(&self, path: &Path, dir_glob: Option<usize>) -> bool {
        match dir_glob.max(self.last_glob(path, false)) {
            Some(glob) => !self.drops(glob),
            None => self.globs.iter().all(|g| g.drops),
        }
    }

    fn dir(&mut self, dir: &Path, rel: &str, dir_glob: Option<usize>) -> Result<(), Error> {
        self.check(rel)?;
        let io = |e: std::io::Error| Error::Io(format!("{}: {e}", dir.display()));
        let mut entries: Vec<_> = fs::read_dir(dir).map_err(io)?.flatten().collect();
        let kept = self.rules.len();
        if entries.iter().any(|e| e.file_name() == ".gitignore") {
            self.rules.push(ignore_file(&dir.join(".gitignore"), dir));
        }
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let hidden = name.starts_with('.') && !self.tree.hidden;
            let path = entry.path();
            if name == ".git" || hidden || kind.is_symlink() || self.ignored(&path, kind.is_dir()) {
                continue;
            }
            if kind.is_dir() {
                let glob = dir_glob.max(self.last_glob(&path, true));
                let dropped = glob.is_some_and(|at| {
                    self.drops(at) && self.globs.iter().skip(at).all(|g| g.drops)
                });
                if !dropped {
                    self.dir(&path, &format!("{rel}{name}/"), glob)?;
                }
            } else if kind.is_file() && self.wanted(&path, dir_glob) {
                self.enqueue(path, format!("{rel}{name}"))?;
            }
        }
        self.rules.truncate(kept);
        Ok(())
    }

    fn enqueue(&mut self, path: PathBuf, rel: String) -> Result<(), Error> {
        self.check(&rel)?;
        self.pending.push(Candidate { path, rel });
        let remaining = self.tree.limits.files.saturating_sub(self.files);
        let cap = BATCH_SIZE.min(remaining.max(1));
        if self.pending.len() >= cap {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Error> {
        let batch = std::mem::take(&mut self.pending);
        if batch.len() <= PARALLEL_MIN || self.threads <= 1 {
            return self.flush_seq(&batch);
        }
        self.flush_par(&batch)
    }

    fn flush_seq(&mut self, batch: &[Candidate]) -> Result<(), Error> {
        for cand in batch {
            self.count(&cand.rel)?;
            let (room, expired) = (self.room(), self.tree.expired);
            let (size, outcome) = look(self.work, cand, room, &mut self.buf, expired);
            self.settle(&cand.rel, size, outcome)?;
        }
        Ok(())
    }

    fn flush_par(&mut self, batch: &[Candidate]) -> Result<(), Error> {
        let (work, room, next) = (self.work, self.room(), AtomicUsize::new(0));
        let worker = || {
            let (mut buf, mut done) = (Vec::new(), Vec::new());
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(cand) = batch.get(at) else {
                    return done;
                };
                done.push((at, look(work, cand, room, &mut buf, &|| false)));
            }
        };
        let mut slots: Vec<_> = batch.iter().map(|_| None).collect();
        thread::scope(|scope| {
            let workers = 0..self.threads.min(batch.len());
            let workers: Vec<_> = workers.map(|_| scope.spawn(worker)).collect();
            for (at, done) in workers.into_iter().filter_map(|w| w.join().ok()).flatten() {
                if let Some(slot) = slots.get_mut(at) {
                    *slot = Some(done);
                }
            }
        });
        for (cand, slot) in batch.iter().zip(slots) {
            self.count(&cand.rel)?;
            if let Some((size, outcome)) = slot {
                self.settle(&cand.rel, size, outcome)?;
            }
        }
        Ok(())
    }

    fn room(&self) -> u64 {
        self.tree.limits.bytes.saturating_sub(self.bytes)
    }

    fn count(&mut self, rel: &str) -> Result<(), Error> {
        self.files += 1;
        if self.files > self.tree.limits.files {
            return Err(self.tree.limits.over(Limit::Files, rel));
        }
        Ok(())
    }

    fn settle(&mut self, rel: &str, size: u64, outcome: Outcome<T>) -> Result<(), Error> {
        let limits = self.tree.limits;
        self.bytes = self.bytes.saturating_add(size);
        if self.bytes > limits.bytes {
            return Err(limits.over(Limit::Bytes, rel));
        }
        match outcome {
            Outcome::Skipped => Ok(()),
            Outcome::Expired => Err(limits.over(Limit::Deadline, rel)),
            Outcome::Found(item) => (self.collect)(rel, item),
        }
    }
}

fn look<T>(
    work: &Work<'_, T>,
    cand: &Candidate,
    room: u64,
    buf: &mut Vec<u8>,
    expired: &dyn Fn() -> bool,
) -> (u64, Outcome<T>) {
    let (size, text) = read_text_file(&cand.path, room, buf);
    if !text {
        return (size, Outcome::Skipped);
    }
    let found = work(&cand.rel, buf, expired);
    (size, found.map_or(Outcome::Expired, Outcome::Found))
}

fn read_text_file(path: &Path, max_bytes: u64, buf: &mut Vec<u8>) -> (u64, bool) {
    let Ok(mut file) = fs::File::open(path) else {
        return (0, false);
    };
    let size = file.metadata().map_or(0, |m| m.len());
    if size > max_bytes {
        return (size, false);
    }
    buf.clear();
    let probe = usize::try_from(size)
        .unwrap_or(BINARY_PROBE)
        .min(BINARY_PROBE);
    buf.reserve(probe);
    let probe_u64 = u64::try_from(BINARY_PROBE).unwrap_or(8192);
    if file.by_ref().take(probe_u64).read_to_end(buf).is_err() {
        return (size, false);
    }
    if memchr::memchr(0, buf).is_some() {
        return (size, false);
    }
    if buf.len() >= BINARY_PROBE {
        let rem = usize::try_from(size)
            .unwrap_or(0)
            .saturating_sub(buf.len())
            .min(MAX_RESERVE);
        buf.reserve(rem);
        if file.read_to_end(buf).is_err() {
            return (size, false);
        }
    }
    (size, true)
}
