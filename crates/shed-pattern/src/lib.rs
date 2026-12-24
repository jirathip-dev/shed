mod syntax;

use std::fmt;
use std::ops::Range;

use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, Hir, HirKind};

/// A pattern that does not compile, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad pattern {}", self.0)
    }
}

impl std::error::Error for Error {}

/// How a pattern reads its text and what counts as a match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// Letters match in either case.
    pub ignore_case: bool,
    /// A match starts and ends at a word boundary.
    pub word: bool,
    /// The pattern is plain text, every character itself.
    pub fixed: bool,
}

/// A compiled pattern; it matches a line when it matches anywhere in it.
#[derive(Debug, Clone)]
pub struct Pattern {
    regex: regex::Regex,
    needles: Vec<String>,
}

impl Pattern {
    /// Compiles a pattern with default flags.
    pub fn new(re: &str) -> Result<Self, Error> {
        Self::with(re, Flags::default())
    }

    /// Compiles a pattern with explicit matching flags.
    pub fn with(re: &str, flags: Flags) -> Result<Self, Error> {
        let bad = |why: String| match re.char_indices().nth(SHOWN_MAX) {
            Some((at, _)) => Error(format!("{:?}…: {why}", re.get(..at).unwrap_or_default())),
            None => Error(format!("{re:?}: {why}")),
        };
        if re.len() > syntax::SOURCE_MAX {
            return Err(bad(format!("over {} bytes", syntax::SOURCE_MAX)));
        }
        let escaped = flags.fixed.then(|| regex_syntax::escape(re));
        let source = escaped.as_deref().unwrap_or(re);
        let (source, hir) = syntax::read(source, flags.word, flags.ignore_case).map_err(bad)?;
        let regex = regex::RegexBuilder::new(&source)
            .case_insensitive(flags.ignore_case)
            .dot_matches_new_line(true)
            .nest_limit(syntax::NEST_MAX * 2)
            .size_limit(syntax::SIZE_MAX)
            .build()
            .map_err(|e| bad(e.to_string()))?;
        let needles = needles(&hir, flags.ignore_case);
        Ok(Self { regex, needles })
    }

    /// The fixed text every match holds one of, in any case with `ignore_case`; empty when none is known.
    #[must_use]
    pub fn needles(&self) -> &[String] {
        &self.needles
    }

    /// Whether the pattern matches anywhere in `text`, in time linear in its length.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.find(text).is_some()
    }
}

/// Finds fixed texts in raw bytes, for the lines worth a pattern's time.
#[derive(Debug, Clone)]
pub struct Finder(regex::bytes::Regex);

impl Finder {
    /// Reads `texts` as plain text; none when there is no text to find, or it is too long.
    #[must_use]
    pub fn new(texts: &[String], ignore_case: bool) -> Option<Self> {
        if texts.is_empty() {
            return None;
        }
        let texts: Vec<_> = texts.iter().map(|t| regex_syntax::escape(t)).collect();
        regex::bytes::RegexBuilder::new(&texts.join("|"))
            .case_insensitive(ignore_case)
            .build()
            .ok()
            .map(Self)
    }

    /// The first of the texts in `hay` at or after `from`.
    #[must_use]
    pub fn find(&self, hay: &[u8], from: usize) -> Option<Range<usize>> {
        let found = self.0.find(hay.get(from..)?)?;
        Some(from + found.start()..from + found.end())
    }
}

const SHOWN_MAX: usize = 200;
const NEEDLES_MAX: usize = 16;
const REPEAT_MAX: u32 = 64;

fn better(best: &mut Vec<String>, found: Vec<String>) {
    let shortest = |all: &[String]| all.iter().map(|n| n.chars().count()).min().unwrap_or(0);
    let (old, new) = (shortest(best), shortest(&found));
    if new > old || (new == old && new > 0 && found.len() < best.len()) {
        *best = found;
    }
}

fn plain(hir: &Hir, fold: bool) -> Option<String> {
    match hir.kind() {
        HirKind::Literal(text) => str::from_utf8(&text.0).ok().map(str::to_owned),
        HirKind::Class(Class::Unicode(class)) if fold => {
            let c = class.ranges().first()?.start();
            let mut cases = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
            cases.try_case_fold_simple().ok()?;
            (cases == *class).then(|| c.to_string())
        }
        HirKind::Concat(parts) => parts.iter().map(|part| plain(part, fold)).collect(),
        _ => None,
    }
}

fn needles(hir: &Hir, fold: bool) -> Vec<String> {
    let parts = match hir.kind() {
        HirKind::Concat(parts) => parts.as_slice(),
        _ => std::slice::from_ref(hir),
    };
    let (mut best, mut run) = (Vec::new(), String::new());
    for part in parts {
        let (text, again) = match part.kind() {
            HirKind::Repetition(rep) if rep.min > 0 => (plain(&rep.sub, fold), Some(rep)),
            _ => (plain(part, fold), None),
        };
        if let Some(text) = text {
            let times = again.map_or(1, |rep| rep.min.min(REPEAT_MAX));
            let text = text.repeat(usize::try_from(times).unwrap_or(1));
            run.push_str(&text);
            if again.is_some_and(|rep| rep.max != Some(times)) {
                better(&mut best, vec![std::mem::replace(&mut run, text)]);
            }
            continue;
        }
        better(&mut best, vec![std::mem::take(&mut run)]);
        let found = match part.kind() {
            HirKind::Capture(group) => needles(&group.sub, fold),
            HirKind::Repetition(rep) if rep.min > 0 => needles(&rep.sub, fold),
            HirKind::Alternation(arms) => {
                let arms: Vec<_> = arms.iter().map(|arm| needles(arm, fold)).collect();
                if arms.iter().any(Vec::is_empty) {
                    Vec::new()
                } else {
                    arms.concat()
                }
            }
            _ => Vec::new(),
        };
        if found.len() <= NEEDLES_MAX {
            better(&mut best, found);
        }
    }
    better(&mut best, vec![run]);
    best
}

#[cfg(test)]
mod props;
#[cfg(test)]
mod tests;
