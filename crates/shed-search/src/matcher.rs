use std::borrow::Cow;
use std::ops::Range;

use shed_pattern::{Flags, Pattern, Scratch};
use shed_proto::GrepParams;

use crate::Error;
use crate::needle::{Needle, count_byte, find_byte, rfind_byte};

const CHECK_EVERY: usize = 1024;

enum MatchMode {
    Literal,
    LiteralWord { first_word: bool, last_word: bool },
    Pattern,
}

pub(crate) struct Matcher {
    pattern: Pattern,
    needles: Vec<Needle>,
    mode: MatchMode,
}

pub(crate) struct Hit {
    pub(crate) n: usize,
    pub(crate) bytes: Range<usize>,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

impl Matcher {
    pub(crate) fn new(p: &GrepParams) -> Result<Self, Error> {
        if p.pattern.is_empty() {
            return Err(Error::Query("an empty pattern matches every line".into()));
        }
        let flags = Flags {
            ignore_case: p.ignore_case,
            word: p.word,
            fixed: p.fixed,
        };
        let pattern = Pattern::with(&p.pattern, flags).map_err(|e| Error::Query(e.to_string()))?;
        let texts = pattern.needles();
        let usable = !p.ignore_case || texts.iter().all(|t| t.is_ascii());
        let needles: Vec<Needle> = if usable {
            texts
                .iter()
                .map(|t| Needle::new(t, p.ignore_case))
                .collect()
        } else {
            Vec::new()
        };
        let mode = if pattern.is_literal() && usable {
            if p.word {
                let first_word = needles
                    .first()
                    .and_then(Needle::first_byte)
                    .is_some_and(is_word_byte);
                let last_word = needles
                    .first()
                    .and_then(Needle::last_byte)
                    .is_some_and(is_word_byte);
                MatchMode::LiteralWord {
                    first_word,
                    last_word,
                }
            } else {
                MatchMode::Literal
            }
        } else {
            MatchMode::Pattern
        };
        Ok(Self {
            pattern,
            needles,
            mode,
        })
    }

    pub(crate) fn lines_with(
        &self,
        hay: &[u8],
        scratch: &mut Scratch,
        expired: &dyn Fn() -> bool,
    ) -> Option<Vec<Hit>> {
        match self.needles.as_slice() {
            [] => self.scan_lines(hay, scratch, expired),
            [needle] => self.scan_single_needle(hay, needle, scratch, expired),
            needles => self.scan_multi_needle(hay, needles, scratch, expired),
        }
    }

    fn scan_lines(
        &self,
        hay: &[u8],
        scratch: &mut Scratch,
        expired: &dyn Fn() -> bool,
    ) -> Option<Vec<Hit>> {
        let mut hits = Vec::new();
        let mut start = 0usize;
        let mut n = 1usize;
        while start < hay.len() {
            if (n - 1) % CHECK_EVERY == CHECK_EVERY - 1 && expired() {
                return None;
            }
            let rest = hay.get(start..).unwrap_or_default();
            let len = find_byte(rest, b'\n').unwrap_or(rest.len());
            let bytes = trim_cr(hay, start..start + len);
            if self.pattern.is_match_with(&text(hay, &bytes), scratch) {
                hits.push(Hit { n, bytes });
            }
            start += len + 1;
            n += 1;
        }
        Some(hits)
    }

    fn scan_single_needle(
        &self,
        hay: &[u8],
        needle: &Needle,
        scratch: &mut Scratch,
        expired: &dyn Fn() -> bool,
    ) -> Option<Vec<Hit>> {
        let mut hits = Vec::new();
        let (mut from, mut n, mut counted, mut seen) = (0usize, 1usize, 0usize, 0usize);
        while let Some(at) = needle.find(hay, from) {
            if seen % CHECK_EVERY == CHECK_EVERY - 1 && expired() {
                return None;
            }
            seen += 1;
            let line = bounds(hay, at);
            let bytes = trim_cr(hay, line.clone());
            if at + needle.len() > bytes.end {
                from = line.end + 1;
                continue;
            }
            match self.mode {
                MatchMode::Literal => {
                    from = line.end + 1;
                }
                MatchMode::LiteralWord {
                    first_word,
                    last_word,
                } => {
                    let prev_word =
                        at > bytes.start && hay.get(at - 1).is_some_and(|&b| is_word_byte(b));
                    let next_word = at + needle.len() < bytes.end
                        && hay.get(at + needle.len()).is_some_and(|&b| is_word_byte(b));
                    if prev_word != first_word && last_word != next_word {
                        from = line.end + 1;
                    } else {
                        from = at + 1;
                        continue;
                    }
                }
                MatchMode::Pattern => {
                    from = line.end + 1;
                    if !self.pattern.is_match_with(&text(hay, &bytes), scratch) {
                        continue;
                    }
                }
            }
            n += hay
                .get(counted..bytes.start)
                .map_or(0, |gap| count_byte(gap, b'\n'));
            counted = bytes.start;
            hits.push(Hit { n, bytes });
        }
        Some(hits)
    }

    fn scan_multi_needle(
        &self,
        hay: &[u8],
        needles: &[Needle],
        scratch: &mut Scratch,
        expired: &dyn Fn() -> bool,
    ) -> Option<Vec<Hit>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        for needle in needles {
            let mut from = 0;
            while let Some(at) = needle.find(hay, from) {
                let line = bounds(hay, at);
                from = line.end + 1;
                if at + needle.len() <= line.end {
                    found.push(line);
                }
            }
        }
        found.sort_unstable_by_key(|r| r.start);
        found.dedup();
        let mut hits = Vec::new();
        let (mut n, mut counted) = (1usize, 0usize);
        for (i, line) in found.into_iter().enumerate() {
            if i % CHECK_EVERY == CHECK_EVERY - 1 && expired() {
                return None;
            }
            let bytes = trim_cr(hay, line);
            if !self.pattern.is_match_with(&text(hay, &bytes), scratch) {
                continue;
            }
            n += hay
                .get(counted..bytes.start)
                .map_or(0, |gap| count_byte(gap, b'\n'));
            counted = bytes.start;
            hits.push(Hit { n, bytes });
        }
        Some(hits)
    }
}

pub(crate) fn text<'h>(hay: &'h [u8], bytes: &Range<usize>) -> Cow<'h, str> {
    String::from_utf8_lossy(hay.get(bytes.clone()).unwrap_or_default())
}

fn bounds(hay: &[u8], at: usize) -> Range<usize> {
    let before = hay.get(..at).unwrap_or_default();
    let after = hay.get(at..).unwrap_or_default();
    let start = rfind_byte(before, b'\n').map_or(0, |i| i + 1);
    let end = find_byte(after, b'\n').map_or(hay.len(), |i| at + i);
    start..end
}

fn trim_cr(hay: &[u8], line: Range<usize>) -> Range<usize> {
    let cr = line.end > line.start && hay.get(line.end - 1) == Some(&b'\r');
    line.start..line.end - usize::from(cr)
}
