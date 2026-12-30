#![forbid(unsafe_code)]

mod find;
mod grep;
pub mod lang;
mod matcher;
pub mod text;
mod walk;

use std::fmt;
use std::time::Duration;

use shed_proto_machine::{
    FileMatches, FindParams, FindResult, GrepParams, GrepResult, OutlineParams, OutlineResult,
};

use crate::matcher::Matcher;
use crate::walk::{Tree, walk_parallel};

/// The fixed limits a query may not go over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Files read, after the ignore rules and globs.
    pub files: usize,
    /// Rows in a grep result: matched lines, or files with `count`.
    pub matches: usize,
    /// Symbols in one outline.
    pub symbols: usize,
    /// Bytes of the files read, by their size, before each read.
    pub bytes: u64,
    /// Bytes of a matched line returned; a longer one comes back clipped.
    pub line: usize,
    /// Wall time; the caller's `expired` reads the clock.
    pub deadline: Duration,
}

/// The limits the server applies.
pub const LIMITS: Limits = Limits {
    files: 20_000,
    matches: 250,
    symbols: 2000,
    bytes: 256 << 20,
    line: 4096,
    deadline: Duration::from_secs(10),
};

impl Limits {
    fn over(&self, limit: Limit, at: &str) -> Error {
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        let max = match limit {
            Limit::Files => count(self.files),
            Limit::Matches => count(self.matches),
            Limit::Symbols => count(self.symbols),
            Limit::Bytes => self.bytes,
            Limit::Deadline => self.deadline.as_secs(),
        };
        let at = at.to_owned();
        Error::Limit(Over { limit, max, at })
    }
}

/// Why a query has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Query(String),
    Limit(Over),
    Io(String),
}

/// The limit a query went over, its value and where it stood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Over {
    /// The limit.
    pub limit: Limit,
    /// Its value.
    pub max: u64,
    /// The file the query was at.
    pub at: String,
}

/// A limit, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Files,
    Matches,
    Symbols,
    Bytes,
    Deadline,
}

impl fmt::Display for Over {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.limit {
            Limit::Files => "files",
            Limit::Matches => "matches",
            Limit::Symbols => "symbols",
            Limit::Bytes => "bytes",
            Limit::Deadline => "deadline",
        };
        write!(f, "{name} over {} at {}", self.max, self.at)?;
        if self.limit != Limit::Symbols {
            f.write_str("; narrow the path, add a glob, or ask for a count")?;
        }
        Ok(())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limit(over) => over.fmt(f),
            Self::Query(why) | Self::Io(why) => f.write_str(why),
        }
    }
}

/// Outlines the symbols of a single file within `limits`.
pub fn outline(p: &OutlineParams, limits: &Limits) -> Result<OutlineResult, Error> {
    let path = p.path.display().to_string();
    let bytes = walk::read(&p.path, limits)?;
    let text = String::from_utf8_lossy(&bytes);
    let lang = lang::of(&path);
    let symbols = lang::outline(lang, &text);
    if symbols.len() > limits.symbols {
        return Err(limits.over(Limit::Symbols, &path));
    }
    Ok(OutlineResult {
        lines: text.lines().count(),
        path,
        lang,
        symbols,
    })
}

/// Searches a file or directory tree for lines matching `p.pattern`.
pub fn grep(
    p: &GrepParams,
    limits: &Limits,
    expired: &dyn Fn() -> bool,
) -> Result<GrepResult, Error> {
    let matcher = Matcher::new(p)?;
    let (mut files, mut rows) = (Vec::new(), 0usize);
    let tree = Tree {
        root: &p.root,
        hidden: p.hidden,
        globs: &p.glob,
        limits,
        expired,
    };
    let count_only = p.count;
    let max_line = limits.line;
    let searched = walk_parallel(
        &tree,
        &|rel, hay, check_expired| {
            let hits = matcher.lines(hay, check_expired)?;
            if hits.is_empty() {
                return Some(None);
            }
            let lang = lang::of(rel);
            let count = hits.len();
            let groups = if count_only {
                Vec::new()
            } else {
                let symbols = lang::outline(lang, &String::from_utf8_lossy(hay));
                grep::group(&symbols, hay, hits, max_line)
            };
            Some(Some(FileMatches {
                path: rel.to_owned(),
                lang,
                count,
                groups,
            }))
        },
        &mut |rel, maybe| {
            let Some(file) = maybe else {
                return Ok(());
            };
            rows += if count_only { 1 } else { file.count };
            if rows > limits.matches {
                return Err(limits.over(Limit::Matches, rel));
            }
            files.push(file);
            Ok(())
        },
    )?;
    Ok(GrepResult {
        matches: files.iter().map(|f| f.count).sum(),
        files,
        searched,
    })
}

/// Ranks files in a tree matching the words in `p.query`.
pub fn find(
    p: &FindParams,
    limits: &Limits,
    expired: &dyn Fn() -> bool,
) -> Result<FindResult, Error> {
    let words = find::words(&p.query)?;
    if words.is_empty() {
        return Err(Error::Query("a find needs at least one word".into()));
    }
    let mut files = Vec::new();
    let tree = Tree {
        root: &p.root,
        hidden: p.hidden,
        globs: &p.glob,
        limits,
        expired,
    };
    let searched = walk_parallel(
        &tree,
        &|rel, hay, _| Some(find::rank(&words, rel, hay)),
        &mut |_, found| {
            files.extend(found);
            Ok(())
        },
    )?;
    files.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    let total = files.len();
    files.truncate(p.top.unwrap_or(10).min(50));
    Ok(FindResult {
        files,
        total,
        searched,
    })
}
