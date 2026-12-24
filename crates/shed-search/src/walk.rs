use std::fs;
use std::io::Read as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::{Error, Limit, Limits, Over};

const BINARY_PROBE: usize = 8192;
const PARALLEL_MIN: usize = 16;
const BATCH_SIZE: usize = 128;
const MAX_THREADS: usize = 8;
const MAX_RESERVE: usize = 16 << 20;

pub(crate) fn read(path: &Path, max: u64) -> Result<Vec<u8>, Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
    let file = fs::File::open(path).map_err(io)?;
    let size = file.metadata().map_err(io)?.len();
    if size > max {
        let at = path.display().to_string();
        return Err(Error::Limit(Over {
            limit: Limit::Bytes,
            max,
            at,
        }));
    }
    let cap = usize::try_from(size).unwrap_or(0).min(MAX_RESERVE);
    let mut bytes = Vec::with_capacity(cap);
    file.take(max).read_to_end(&mut bytes).map_err(io)?;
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

enum FileRead {
    Skip(u64),
    OverBytes(u64),
    Text(u64),
}

struct Processed<T> {
    size: u64,
    outcome: Option<T>,
}

struct Runner<'r, Work, Collect> {
    work: &'r Work,
    collect: &'r mut Collect,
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

struct Walk<'a> {
    tree: &'a Tree<'a>,
    globs: Vec<PathGlob>,
    rules: Vec<Gitignore>,
    files: usize,
    bytes: u64,
    pending: Vec<Candidate>,
    buf: Vec<u8>,
    threads: usize,
}

pub(crate) fn walk_parallel<T, Work, Collect>(
    tree: &Tree<'_>,
    work: &Work,
    collect: &mut Collect,
) -> Result<usize, Error>
where
    Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync,
    T: Send,
    Collect: FnMut(&str, T) -> Result<(), Error>,
{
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
        globs,
        rules: Vec::new(),
        files: 0,
        bytes: 0,
        pending: Vec::new(),
        buf: Vec::new(),
        threads,
    };
    let mut runner = Runner { work, collect };
    if root.is_file() {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        w.enqueue(root.clone(), name.into_owned(), &mut runner)?;
    } else {
        w.above(&root);
        w.dir(&root, "", None, &mut runner)?;
    }
    w.flush(&mut runner)?;
    Ok(w.files)
}

impl Walk<'_> {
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
            return Err(over(
                Limit::Deadline,
                self.tree.limits.deadline.as_secs(),
                at,
            ));
        }
        Ok(())
    }

    fn wanted(&self, path: &Path, dir_glob: Option<usize>) -> bool {
        match dir_glob.max(self.last_glob(path, false)) {
            Some(glob) => !self.drops(glob),
            None => self.globs.iter().all(|g| g.drops),
        }
    }

    fn dir<T, Work, Collect>(
        &mut self,
        dir: &Path,
        rel: &str,
        dir_glob: Option<usize>,
        runner: &mut Runner<'_, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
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
                    self.dir(&path, &format!("{rel}{name}/"), glob, runner)?;
                }
            } else if kind.is_file() && self.wanted(&path, dir_glob) {
                self.enqueue(path, format!("{rel}{name}"), runner)?;
            }
        }
        self.rules.truncate(kept);
        Ok(())
    }

    fn enqueue<T, Work, Collect>(
        &mut self,
        path: PathBuf,
        rel: String,
        runner: &mut Runner<'_, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        self.check(&rel)?;
        self.pending.push(Candidate { path, rel });
        let remaining = self.tree.limits.files.saturating_sub(self.files);
        let cap = BATCH_SIZE.min(remaining.max(1));
        if self.pending.len() >= cap {
            self.flush(runner)?;
        }
        Ok(())
    }

    fn flush<T, Work, Collect>(
        &mut self,
        runner: &mut Runner<'_, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        if self.pending.is_empty() {
            return Ok(());
        }
        let batch = std::mem::take(&mut self.pending);
        if batch.len() <= PARALLEL_MIN || self.threads <= 1 {
            return self.flush_seq(batch, runner);
        }
        self.flush_par(batch, runner)
    }

    fn flush_seq<T, Work, Collect>(
        &mut self,
        batch: Vec<Candidate>,
        runner: &mut Runner<'_, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T>,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        let limits = self.tree.limits;
        for cand in batch {
            self.files += 1;
            if self.files > limits.files {
                let max = u64::try_from(limits.files).unwrap_or(u64::MAX);
                return Err(over(Limit::Files, max, &cand.rel));
            }
            let room = limits.bytes.saturating_sub(self.bytes);
            let read = read_text_file(&cand.path, room, &mut self.buf);
            let size = match read {
                FileRead::Skip(s) | FileRead::OverBytes(s) | FileRead::Text(s) => s,
            };
            self.bytes = self.bytes.saturating_add(size);
            if self.bytes > limits.bytes {
                return Err(over(Limit::Bytes, limits.bytes, &cand.rel));
            }
            if matches!(read, FileRead::Text(_)) {
                let Some(item) = (runner.work)(&cand.rel, &self.buf, self.tree.expired) else {
                    return Err(over(Limit::Deadline, limits.deadline.as_secs(), &cand.rel));
                };
                (runner.collect)(&cand.rel, item)?;
            }
        }
        Ok(())
    }

    fn flush_par<T, Work, Collect>(
        &mut self,
        batch: Vec<Candidate>,
        runner: &mut Runner<'_, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        let limits = self.tree.limits;
        let room = limits.bytes.saturating_sub(self.bytes);
        let workers = self.threads.min(batch.len());
        let next = AtomicUsize::new(0);
        let work = runner.work;
        let chunks: Vec<Vec<(usize, Processed<T>)>> = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let batch_ref = &batch;
                let next_ref = &next;
                handles.push(scope.spawn(move || {
                    let mut buf = Vec::new();
                    let mut out = Vec::new();
                    let never = || false;
                    loop {
                        let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                        let Some(cand) = batch_ref.get(idx) else {
                            break;
                        };
                        let read = read_text_file(&cand.path, room, &mut buf);
                        let processed = match read {
                            FileRead::Skip(size) | FileRead::OverBytes(size) => Processed {
                                size,
                                outcome: None,
                            },
                            FileRead::Text(size) => Processed {
                                size,
                                outcome: work(&cand.rel, &buf, &never),
                            },
                        };
                        out.push((idx, processed));
                    }
                    out
                }));
            }
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut slots: Vec<Option<Processed<T>>> = (0..batch.len()).map(|_| None).collect();
        for chunk in chunks {
            for (idx, processed) in chunk {
                if let Some(slot) = slots.get_mut(idx) {
                    *slot = Some(processed);
                }
            }
        }
        for (cand, slot) in batch.into_iter().zip(slots) {
            self.files += 1;
            if self.files > limits.files {
                let max = u64::try_from(limits.files).unwrap_or(u64::MAX);
                return Err(over(Limit::Files, max, &cand.rel));
            }
            let Some(processed) = slot else {
                continue;
            };
            self.bytes = self.bytes.saturating_add(processed.size);
            if self.bytes > limits.bytes {
                return Err(over(Limit::Bytes, limits.bytes, &cand.rel));
            }
            if let Some(item) = processed.outcome {
                (runner.collect)(&cand.rel, item)?;
            }
        }
        Ok(())
    }
}

fn read_text_file(path: &Path, max_bytes: u64, buf: &mut Vec<u8>) -> FileRead {
    let Ok(mut file) = fs::File::open(path) else {
        return FileRead::Skip(0);
    };
    let size = file.metadata().map_or(0, |m| m.len());
    if size > max_bytes {
        return FileRead::OverBytes(size);
    }
    buf.clear();
    let probe = usize::try_from(size)
        .unwrap_or(BINARY_PROBE)
        .min(BINARY_PROBE);
    buf.reserve(probe);
    let probe_u64 = u64::try_from(BINARY_PROBE).unwrap_or(8192);
    if file.by_ref().take(probe_u64).read_to_end(buf).is_err() {
        return FileRead::Skip(size);
    }
    if memchr::memchr(0, buf).is_some() {
        return FileRead::Skip(size);
    }
    if buf.len() >= BINARY_PROBE {
        let rem = usize::try_from(size)
            .unwrap_or(0)
            .saturating_sub(buf.len())
            .min(MAX_RESERVE);
        buf.reserve(rem);
        if file.read_to_end(buf).is_err() {
            return FileRead::Skip(size);
        }
    }
    FileRead::Text(size)
}

fn over(limit: Limit, max: u64, at: &str) -> Error {
    Error::Limit(Over {
        limit,
        max,
        at: at.to_owned(),
    })
}
