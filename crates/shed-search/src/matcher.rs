use std::borrow::Cow;
use std::ops::Range;

use memchr::{memchr, memchr_iter, memrchr};
use shed_pattern::{Finder, Flags, Pattern};
use shed_proto_machine::GrepParams;

use crate::Error;

const CHECK_EVERY: usize = 1024;

pub(crate) struct Matcher {
    pattern: Pattern,
    finder: Option<Finder>,
}

pub(crate) struct Hit {
    pub(crate) n: usize,
    pub(crate) bytes: Range<usize>,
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
        let finder = Finder::new(pattern.needles(), p.ignore_case);
        Ok(Self { pattern, finder })
    }

    pub(crate) fn lines(&self, hay: &[u8], expired: &dyn Fn() -> bool) -> Option<Vec<Hit>> {
        let mut hits = Vec::new();
        let (mut from, mut n, mut counted, mut seen) = (0usize, 1usize, 0usize, 0usize);
        while from < hay.len() {
            let found = match &self.finder {
                Some(finder) => finder.find(hay, from),
                None => Some(from..from),
            };
            let Some(found) = found else {
                break;
            };
            seen += 1;
            if seen.is_multiple_of(CHECK_EVERY) && expired() {
                return None;
            }
            let line = bounds(hay, found.start);
            from = line.end + 1;
            let bytes = trim_cr(hay, line);
            if self.pattern.is_match(&text(hay, &bytes)) {
                n += hay
                    .get(counted..bytes.start)
                    .map_or(0, |gap| memchr_iter(b'\n', gap).count());
                counted = bytes.start;
                hits.push(Hit { n, bytes });
            }
        }
        Some(hits)
    }
}

pub(crate) fn text<'h>(hay: &'h [u8], bytes: &Range<usize>) -> Cow<'h, str> {
    String::from_utf8_lossy(hay.get(bytes.clone()).unwrap_or_default())
}

fn bounds(hay: &[u8], at: usize) -> Range<usize> {
    let (before, after) = hay.split_at_checked(at).unwrap_or((hay, &[]));
    let start = memrchr(b'\n', before).map_or(0, |i| i + 1);
    let end = memchr(b'\n', after).map_or(hay.len(), |i| at + i);
    start..end
}

fn trim_cr(hay: &[u8], line: Range<usize>) -> Range<usize> {
    let cr = line.end > line.start && hay.get(line.end - 1) == Some(&b'\r');
    line.start..line.end - usize::from(cr)
}
