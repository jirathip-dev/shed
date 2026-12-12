use std::fs;
use std::io::Read as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::ignore::RuleSet;
use crate::needle::has_nul;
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

struct Runner<'r, Init, Work, Collect> {
    init: &'r Init,
    work: &'r Work,
    collect: &'r mut Collect,
}

struct Walk<'a, S> {
    tree: &'a Tree<'a>,
    globs: RuleSet,
    rules: RuleSet,
    files: usize,
    bytes: u64,
    pending: Vec<Candidate>,
    buf: Vec<u8>,
    scratch: S,
    threads: usize,
}

pub(crate) fn walk_parallel<S, T, Init, Work, Collect>(
    tree: &Tree<'_>,
    init: &Init,
    work: &Work,
    collect: &mut Collect,
) -> Result<usize, Error>
where
    Init: Fn() -> S + Sync,
    Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T> + Sync,
    T: Send,
    Collect: FnMut(&str, T) -> Result<(), Error>,
{
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", tree.root.display()));
    let root = fs::canonicalize(tree.root).map_err(io)?;
    let threads = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(MAX_THREADS);
    let mut w = Walk {
        tree,
        globs: RuleSet::default(),
        rules: RuleSet::default(),
        files: 0,
        bytes: 0,
        pending: Vec::new(),
        buf: Vec::new(),
        scratch: init(),
        threads,
    };
    for g in tree.globs {
        w.globs.parse(g, "");
    }
    let mut runner = Runner {
        init,
        work,
        collect,
    };
    if root.is_file() {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        w.enqueue(root.clone(), name.into_owned(), &mut runner)?;
    } else {
        let top_rel = w.above(&root);
        w.dir(&root, &top_rel, "", None, &mut runner)?;
    }
    w.flush(&mut runner)?;
    Ok(w.files)
}

impl<S> Walk<'_, S> {
    fn above(&mut self, root: &Path) -> String {
        let Some(top) = root.ancestors().find(|d| d.join(".git").exists()) else {
            return String::new();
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
        if let Ok(text) = fs::read_to_string(git_dir.join("info/exclude")) {
            self.rules.parse(&text, "");
        }
        let mut base = String::new();
        let mut dir = top.to_path_buf();
        for part in root.strip_prefix(top).unwrap_or(root).components() {
            if let Ok(text) = fs::read_to_string(dir.join(".gitignore")) {
                self.rules.parse(&text, &base);
            }
            dir.push(part);
            base.push_str(&part.as_os_str().to_string_lossy());
            base.push('/');
        }
        base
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

    fn wanted(&self, rel: &str, dir_glob: Option<usize>) -> bool {
        let file_glob = self.globs.last_idx(rel, false);
        let best = max_opt(dir_glob, file_glob);
        best.map_or(!self.globs.has_positive(), |idx| {
            !self.globs.is_negated(idx)
        })
    }

    fn dir<T, Init, Work, Collect>(
        &mut self,
        dir: &Path,
        top_rel: &str,
        rel: &str,
        dir_glob: Option<usize>,
        runner: &mut Runner<'_, Init, Work, Collect>,
    ) -> Result<(), Error>
    where
        Init: Fn() -> S + Sync,
        Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        self.check(rel)?;
        let io = |e: std::io::Error| Error::Io(format!("{}: {e}", dir.display()));
        let mut entries: Vec<_> = fs::read_dir(dir).map_err(io)?.flatten().collect();
        let kept = self.rules.len();
        if entries.iter().any(|e| e.file_name() == ".gitignore")
            && let Ok(text) = fs::read_to_string(dir.join(".gitignore"))
        {
            self.rules.parse(&text, top_rel);
        }
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let hidden = name.starts_with('.') && !self.tree.hidden;
            if name == ".git" || hidden || kind.is_symlink() {
                continue;
            }
            let (in_top, in_root) = (format!("{top_rel}{name}"), format!("{rel}{name}"));
            if self.rules.ignored(&in_top, kind.is_dir()) {
                continue;
            }
            if kind.is_dir() {
                let child_glob = max_opt(dir_glob, self.globs.last_dir_glob_idx(&in_root));
                let dropped = child_glob.is_some_and(|idx| {
                    self.globs.is_negated(idx) && !self.globs.has_positive_after(idx)
                });
                if !dropped {
                    let path = entry.path();
                    self.dir(
                        &path,
                        &format!("{in_top}/"),
                        &format!("{in_root}/"),
                        child_glob,
                        runner,
                    )?;
                }
            } else if kind.is_file() && self.wanted(&in_root, dir_glob) {
                self.enqueue(entry.path(), in_root, runner)?;
            }
        }
        self.rules.truncate(kept);
        Ok(())
    }

    fn enqueue<T, Init, Work, Collect>(
        &mut self,
        path: PathBuf,
        rel: String,
        runner: &mut Runner<'_, Init, Work, Collect>,
    ) -> Result<(), Error>
    where
        Init: Fn() -> S + Sync,
        Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T> + Sync,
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

    fn flush<T, Init, Work, Collect>(
        &mut self,
        runner: &mut Runner<'_, Init, Work, Collect>,
    ) -> Result<(), Error>
    where
        Init: Fn() -> S + Sync,
        Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T> + Sync,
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

    fn flush_seq<T, Init, Work, Collect>(
        &mut self,
        batch: Vec<Candidate>,
        runner: &mut Runner<'_, Init, Work, Collect>,
    ) -> Result<(), Error>
    where
        Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T>,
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
                let Some(item) =
                    (runner.work)(&cand.rel, &self.buf, &mut self.scratch, self.tree.expired)
                else {
                    return Err(over(Limit::Deadline, limits.deadline.as_secs(), &cand.rel));
                };
                (runner.collect)(&cand.rel, item)?;
            }
        }
        Ok(())
    }

    fn flush_par<T, Init, Work, Collect>(
        &mut self,
        batch: Vec<Candidate>,
        runner: &mut Runner<'_, Init, Work, Collect>,
    ) -> Result<(), Error>
    where
        Init: Fn() -> S + Sync,
        Work: Fn(&str, &[u8], &mut S, &dyn Fn() -> bool) -> Option<T> + Sync,
        T: Send,
        Collect: FnMut(&str, T) -> Result<(), Error>,
    {
        let limits = self.tree.limits;
        let room = limits.bytes.saturating_sub(self.bytes);
        let workers = self.threads.min(batch.len());
        let next = AtomicUsize::new(0);
        let init = runner.init;
        let work = runner.work;
        let chunks: Vec<Vec<(usize, Processed<T>)>> = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let batch_ref = &batch;
                let next_ref = &next;
                handles.push(scope.spawn(move || {
                    let mut buf = Vec::new();
                    let mut state = init();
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
                                outcome: work(&cand.rel, &buf, &mut state, &never),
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
    if has_nul(buf) {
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

fn max_opt(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn over(limit: Limit, max: u64, at: &str) -> Error {
    Error::Limit(Over {
        limit,
        max,
        at: at.to_owned(),
    })
}
