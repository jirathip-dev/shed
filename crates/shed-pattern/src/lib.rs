mod compile;
mod dfa;
mod parse;

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::compile::{ByteClasses, Inst, PROGRAM_MAX, emit, is_word, is_word_byte};
use crate::dfa::{DfaCache, DfaSpec};
use crate::parse::{Node, is_start_anchored, needles, parse, plain};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A pattern that does not compile, or a construct shed lacks, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad pattern {}", self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Default)]
struct Threads {
    pcs: Vec<usize>,
    seen: Vec<u32>,
    starts: Vec<usize>,
    epoch: u32,
    stack: Vec<usize>,
}

impl Threads {
    fn prepare(&mut self, len: usize) {
        if self.seen.len() < len {
            self.seen.resize(len, 0);
        }
        self.clear();
    }

    fn prepare_find(&mut self, len: usize) {
        if self.seen.len() < len {
            self.seen.resize(len, 0);
        }
        if self.starts.len() < len {
            self.starts.resize(len, 0);
        }
        self.clear();
    }

    fn clear(&mut self) {
        self.pcs.clear();
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.seen.fill(0);
            self.epoch = 1;
        }
    }
}

/// Reusable working memory and lazy DFA cache for repeated pattern matching.
#[derive(Default)]
pub struct Scratch {
    now: Threads,
    then: Threads,
    dfa: DfaCache,
}

impl Scratch {
    /// Creates an empty reusable scratch buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for Scratch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scratch").finish_non_exhaustive()
    }
}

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

enum LiteralMatch {
    NotLiteral,
    Miss,
    Hit(usize, usize),
}

/// A compiled pattern; it matches a line when it matches anywhere in it.
#[derive(Debug, Clone)]
pub struct Pattern {
    id: u64,
    prog: Vec<Inst>,
    classes: ByteClasses,
    needles: Vec<String>,
    flags: Flags,
    literal: bool,
    start_anchored: bool,
}

impl Pattern {
    /// Compiles a regex pattern with default flags.
    pub fn new(re: &str) -> Result<Self, Error> {
        Self::with(re, Flags::default())
    }

    /// Compiles a pattern with explicit matching flags.
    pub fn with(re: &str, flags: Flags) -> Result<Self, Error> {
        let mut node = parse(re, flags.fixed)?;
        let needles = needles(&node);
        let literal = needles.len() == 1 && plain(&node);
        if flags.word {
            node = Node::Cat(vec![Node::Word, node, Node::Word]);
        }
        let start_anchored = is_start_anchored(&node);
        let mut prog = Vec::new();
        emit(&node, flags.ignore_case, &mut prog);
        prog.push(Inst::Match);
        if prog.len() > PROGRAM_MAX {
            return Err(Error(format!(
                "{re:?}: over 4000 steps once its counts are expanded"
            )));
        }
        let classes = ByteClasses::build(&prog, flags.ignore_case);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            id,
            prog,
            classes,
            needles,
            flags,
            literal,
            start_anchored,
        })
    }

    /// Whether the pattern is its one needle and nothing else, so a line holding it matches.
    #[must_use]
    pub fn is_literal(&self) -> bool {
        self.literal
    }

    /// The fixed text every match holds one of; empty when none is known.
    #[must_use]
    pub fn needles(&self) -> &[String] {
        &self.needles
    }

    /// Whether the pattern matches anywhere in `text`, in time linear in its length.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        match self.find_literal(text) {
            LiteralMatch::Hit(_, _) => return true,
            LiteralMatch::Miss => return false,
            LiteralMatch::NotLiteral => {}
        }
        if text.len() >= 128 {
            let mut scratch = Scratch::new();
            return self.is_match_with(text, &mut scratch);
        }
        let mut now = Threads::default();
        let mut then = Threads::default();
        self.vm_is_match(text, &mut now, &mut then)
    }

    /// Whether the pattern matches anywhere in `text`, reusing `scratch` and its lazy DFA cache.
    #[must_use]
    pub fn is_match_with(&self, text: &str, scratch: &mut Scratch) -> bool {
        match self.find_literal(text) {
            LiteralMatch::Hit(_, _) => return true,
            LiteralMatch::Miss => return false,
            LiteralMatch::NotLiteral => {}
        }
        let spec = self.dfa_spec();
        if let Some(hit) = scratch.dfa.is_match(&spec, text.as_bytes()) {
            return hit;
        }
        self.vm_is_match(text, &mut scratch.now, &mut scratch.then)
    }

    /// Finds the leftmost match byte span `(start, end)` in `text`.
    #[must_use]
    pub fn find(&self, text: &str) -> Option<(usize, usize)> {
        match self.find_literal(text) {
            LiteralMatch::Hit(a, b) => return Some((a, b)),
            LiteralMatch::Miss => return None,
            LiteralMatch::NotLiteral => {}
        }
        let mut now = Threads::default();
        let mut then = Threads::default();
        self.vm_find(text, &mut now, &mut then)
    }

    /// Finds the leftmost match byte span `(start, end)` in `text`, reusing `scratch`.
    #[must_use]
    pub fn find_with(&self, text: &str, scratch: &mut Scratch) -> Option<(usize, usize)> {
        match self.find_literal(text) {
            LiteralMatch::Hit(a, b) => return Some((a, b)),
            LiteralMatch::Miss => return None,
            LiteralMatch::NotLiteral => {}
        }
        self.vm_find(text, &mut scratch.now, &mut scratch.then)
    }

    fn dfa_spec(&self) -> DfaSpec<'_> {
        DfaSpec {
            id: self.id,
            prog: &self.prog,
            classes: &self.classes,
            fold: self.flags.ignore_case,
            start_anchored: self.start_anchored,
        }
    }

    fn find_literal(&self, text: &str) -> LiteralMatch {
        if !self.literal {
            return LiteralMatch::NotLiteral;
        }
        let Some(lit) = self.needles.first() else {
            return LiteralMatch::NotLiteral;
        };
        let fold = self.flags.ignore_case;
        if fold && !lit.is_ascii() {
            return LiteralMatch::NotLiteral;
        }
        if !self.flags.word {
            let found = if fold {
                find_ascii_ci(text.as_bytes(), lit.as_bytes())
            } else {
                text.find(lit.as_str())
            };
            return match found {
                Some(s) => LiteralMatch::Hit(s, s + lit.len()),
                None => LiteralMatch::Miss,
            };
        }
        let hay = text.as_bytes();
        let needle = lit.as_bytes();
        let first_word = needle.first().is_some_and(|&b| is_word_byte(b));
        let last_word = needle.last().is_some_and(|&b| is_word_byte(b));
        let mut from = 0;
        while from + needle.len() <= hay.len() {
            let rel = if fold {
                hay.get(from..).and_then(|s| find_ascii_ci(s, needle))
            } else {
                text.get(from..).and_then(|s| s.find(lit.as_str()))
            };
            let Some(rel) = rel else {
                break;
            };
            let start = from + rel;
            let end = start + needle.len();
            let prev_word = start > 0 && hay.get(start - 1).is_some_and(|&b| is_word_byte(b));
            let next_word = hay.get(end).is_some_and(|&b| is_word_byte(b));
            if prev_word != first_word && last_word != next_word {
                return LiteralMatch::Hit(start, end);
            }
            let step = text
                .get(start..)
                .and_then(|s| s.chars().next())
                .map_or(1, char::len_utf8);
            from = start + step;
        }
        LiteralMatch::Miss
    }

    fn vm_is_match(&self, text: &str, now: &mut Threads, then: &mut Threads) -> bool {
        let match_pc = self.prog.len().saturating_sub(1);
        now.prepare(self.prog.len());
        then.prepare(self.prog.len());
        let mut chars = text.chars().peekable();
        let mut prev = None;
        loop {
            let cur = chars.next();
            if !self.start_anchored || prev.is_none() {
                self.add(now, 0, prev, cur);
            }
            if now.seen.get(match_pc) == Some(&now.epoch) {
                return true;
            }
            let Some(c) = cur else {
                return false;
            };
            if self.start_anchored && now.pcs.is_empty() {
                return false;
            }
            let after = chars.peek().copied();
            then.clear();
            for &pc in &now.pcs {
                if self
                    .prog
                    .get(pc)
                    .is_some_and(|i| i.matches_char(c, self.flags.ignore_case))
                {
                    self.add(then, pc + 1, Some(c), after);
                }
            }
            std::mem::swap(now, then);
            prev = Some(c);
        }
    }

    fn vm_find(&self, text: &str, now: &mut Threads, then: &mut Threads) -> Option<(usize, usize)> {
        let match_pc = self.prog.len().saturating_sub(1);
        now.prepare_find(self.prog.len());
        then.prepare_find(self.prog.len());
        let mut chars = text.char_indices().peekable();
        let mut prev = None;
        let mut best: Option<(usize, usize)> = None;
        loop {
            let next = chars.next();
            let (at, cur) = match next {
                Some((i, c)) => (i, Some(c)),
                None => (text.len(), None),
            };
            if best.is_none() && (!self.start_anchored || prev.is_none()) {
                self.add_find(now, 0, at, prev, cur);
            }
            if now.seen.get(match_pc) == Some(&now.epoch) {
                let start = now.starts.get(match_pc).copied().unwrap_or(at);
                if best.is_none_or(|(bs, _)| start <= bs) {
                    best = Some((start, at));
                }
            }
            let Some(c) = cur else {
                return best;
            };
            if now.pcs.is_empty() && (best.is_some() || self.start_anchored) {
                return best;
            }
            let after = chars.peek().map(|&(_, ch)| ch);
            then.clear();
            for &pc in &now.pcs {
                let start = now.starts.get(pc).copied().unwrap_or(at);
                if best.is_some_and(|(bs, _)| start > bs) {
                    continue;
                }
                if self
                    .prog
                    .get(pc)
                    .is_some_and(|i| i.matches_char(c, self.flags.ignore_case))
                {
                    self.add_find(then, pc + 1, start, Some(c), after);
                }
            }
            std::mem::swap(now, then);
            prev = Some(c);
        }
    }

    fn epsilon_step(
        &self,
        to: &mut Threads,
        pc: usize,
        prev: Option<char>,
        next: Option<char>,
    ) -> Option<bool> {
        let holds = match self.prog.get(pc) {
            Some(Inst::Jmp(target)) => {
                to.stack.push(*target);
                return None;
            }
            Some(Inst::Split(a, b)) => {
                to.stack.extend([*b, *a]);
                return None;
            }
            Some(Inst::Start) => prev.is_none(),
            Some(Inst::End) => next.is_none(),
            Some(Inst::Word) => prev.is_some_and(is_word) != next.is_some_and(is_word),
            Some(Inst::NotWord) => prev.is_some_and(is_word) == next.is_some_and(is_word),
            Some(Inst::Match) => return Some(true),
            _ => return Some(false),
        };
        if holds {
            to.stack.push(pc + 1);
        }
        None
    }

    fn add(&self, to: &mut Threads, pc: usize, prev: Option<char>, next: Option<char>) {
        to.stack.push(pc);
        while let Some(pc) = to.stack.pop() {
            match to.seen.get_mut(pc) {
                Some(seen) if *seen != to.epoch => *seen = to.epoch,
                _ => continue,
            }
            if self.epsilon_step(to, pc, prev, next).is_some() {
                to.pcs.push(pc);
            }
        }
    }

    fn add_find(
        &self,
        to: &mut Threads,
        pc: usize,
        start: usize,
        prev: Option<char>,
        next: Option<char>,
    ) {
        to.stack.push(pc);
        while let Some(pc) = to.stack.pop() {
            let (Some(seen), Some(slot)) = (to.seen.get_mut(pc), to.starts.get_mut(pc)) else {
                continue;
            };
            let fresh = *seen != to.epoch;
            if !fresh && *slot <= start {
                continue;
            }
            *seen = to.epoch;
            *slot = start;
            if self.epsilon_step(to, pc, prev, next) == Some(false) && fresh {
                to.pcs.push(pc);
            }
        }
    }
}

fn find_ascii_ci(hay: &[u8], needle: &[u8]) -> Option<usize> {
    let Some(&first) = needle.first() else {
        return Some(0);
    };
    let m = needle.len();
    if m > hay.len() {
        return None;
    }
    let lo = first.to_ascii_lowercase();
    let hi = first.to_ascii_uppercase();
    let limit = hay.len() - m + 1;
    let mut i = 0;
    while i < limit {
        let Some(&b) = hay.get(i) else {
            break;
        };
        if (b == lo || b == hi)
            && hay
                .get(i..i + m)
                .is_some_and(|w| w.eq_ignore_ascii_case(needle))
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod props;

#[cfg(test)]
mod tests {
    use super::{Flags, Pattern, Scratch, Threads};
    use std::sync::mpsc;
    use std::time::Duration;

    fn m(re: &str, text: &str) -> bool {
        let p = Pattern::new(re).expect("valid pattern");
        let mut scratch = Scratch::new();
        let a = p.is_match(text);
        let b = p.is_match_with(text, &mut scratch);
        let c = p.find(text).is_some();
        assert_eq!(a, b, "is_match vs is_match_with for {re:?} on {text:?}");
        assert_eq!(a, c, "is_match vs find for {re:?} on {text:?}");
        a
    }

    #[test]
    fn matches_the_supported_subset() {
        assert!(m("ok", "all ok here"));
        assert!(!m("^ok", "all ok"));
        assert!(m("^ok \\d+ tests$", "ok 12 tests"));
        assert!(!m("^ok \\d+ tests$", "ok 12 tests!"));
        assert!(m("a.c", "abc") && !m("a.c", "ac"));
        assert!(m("colou?r", "color") && m("colou?r", "colour"));
        assert!(m("x*y", "y") && m("^\\$ $", "$ "));
        assert!(m("[a-c]+[^0-9]$", "zzbcax"));
        assert!(!m("[a-c]+[^0-9]$", "bca1"));
        assert!(m("[-a]", "-") && m("[a-]", "-") && m("\\[x\\]", "[x]"));
        assert!(m("", "anything"));
    }

    #[test]
    fn rejects_broken_patterns() {
        for re in ["*a", "a\\", "[ab", "a**"] {
            assert!(Pattern::new(re).is_err(), "{re}");
        }
    }

    #[test]
    fn matches_the_new_constructs() {
        assert!(m("TODO|FIXME|HACK", "a FIXME here") && !m("TODO|FIXME", "done"));
        assert!(m("Method::(Exec|FileRead)\\b", "Method::FileRead)"));
        assert!(!m("Method::(Exec|FileRead)\\b", "Method::FileReader"));
        assert!(m(
            "^\\s*pub (async )?fn [a-z_]+\\(&mut self",
            "    pub async fn go(&mut self)"
        ));
        assert!(m("(?:ab)+c", "xababc") && !m("^(?:ab)+c", "ac"));
        assert!(m("\\d{2,}\\.\\d+", "v10.2") && !m("\\d{2,}\\.\\d+", "v1.2"));
        assert!(m("^[0-9a-f]{4}$", "beef") && !m("^[0-9a-f]{4}$", "beefs"));
        assert!(m("^a{2,3}$", "aaa") && !m("^a{2,3}$", "aaaa") && m("^a{2}x{1,}", "aax"));
        assert!(m("[\\d_]+", "_") && m("\\D\\W\\S", "a b") && !m("\\bcat\\b", "concat"));
        assert!(m("a(b|^c)", "ab") && !m("a(b|^c)", "ac") && m("x$|^y", "yz"));
        assert!(m("a{", "a{") && m("a{x}", "a{x}") && m("a}", "a}"));
        assert!(m("a+?b", "aab") && m("(a*)*b", "b") && m("(|x)y", "y"));
    }

    #[test]
    fn names_what_it_refuses() {
        for (re, why) in [
            ("(a)\\1", "backreferences"),
            ("a(?=b)", "lookahead"),
            ("(?<=a)b", "lookbehind"),
            ("(?<x>a)", "named groups"),
            ("(?i)a", "inline flags"),
            ("[[:alpha:]]", "POSIX classes"),
            ("\\p{L}", "the escape \\p"),
            ("[\\b]", "\\b inside [ ]"),
            ("[z-a]", "out of order"),
            ("a{1001}", "over 1000"),
            ("(a{1000}){5}", "over 4000 steps"),
            ("(a", "unclosed ("),
            ("a)", "unmatched )"),
            ("a{2}{3}", "nothing to repeat"),
        ] {
            let err = Pattern::new(re).expect_err(re).to_string();
            assert!(err.contains(why), "{re}: {err}");
        }
        let deep = format!("{}a{}", "(".repeat(101), ")".repeat(101));
        let err = Pattern::new(&deep).expect_err("too deep").to_string();
        assert!(err.contains("nested over 100"), "{err}");
    }

    #[test]
    fn a_nested_count_returns_within_a_second() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let text = format!("{}b", "a".repeat(10_000));
            let hit = Pattern::new("(a+)+$").map(|p| p.is_match(&text));
            tx.send(hit).ok();
        });
        let hit = rx.recv_timeout(Duration::from_secs(1));
        assert_eq!(hit, Ok(Ok(false)));
    }

    #[test]
    fn needles_are_the_fixed_text_every_match_holds() {
        for (re, want) in [
            ("Pattern::new", &["Pattern::new"][..]),
            ("fn \\w+_limit", &["_limit"]),
            ("TODO|FIXME|HACK", &["TODO", "FIXME", "HACK"]),
            ("(TODO|FIXME)", &["TODO", "FIXME"]),
            ("Method::(Exec|FileRead)\\b", &["Method::"]),
            ("^\\s*pub (async )?fn [a-z_]+", &["pub "]),
            ("a(bc)d", &["abcd"]),
            ("TODO|\\d+", &[]),
            ("[0-9a-f]{40}", &[]),
            ("", &[]),
            ("^\\s*(TODO|FIXME)", &["TODO", "FIXME"]),
            ("(foo)+", &["foo"]),
            ("a{3}", &["aaa"]),
            ("x+y", &["xy"]),
            ("(foo|bar)+", &["foo", "bar"]),
        ] {
            let p = Pattern::new(re).expect("valid pattern");
            assert_eq!(p.needles(), want, "{re}");
        }
    }

    #[test]
    fn flags_fold_case_bound_words_and_read_plain_text() {
        let m = |re: &str, ignore_case, word, fixed, text: &str| {
            let flags = Flags {
                ignore_case,
                word,
                fixed,
            };
            let p = Pattern::with(re, flags).expect("valid");
            let mut scratch = Scratch::new();
            let a = p.is_match(text);
            let b = p.is_match_with(text, &mut scratch);
            assert_eq!(a, b);
            assert_eq!(a, p.find(text).is_some());
            a
        };
        assert!(m(
            "handover_refused",
            true,
            false,
            false,
            "HANDOVER_REFUSED"
        ));
        assert!(m("[a-c]x", true, false, false, "BX") && !m("[a-c]x", false, false, false, "BX"));
        assert!(
            m("wait", false, true, false, "a wait(") && !m("wait", false, true, false, "waits")
        );
        assert!(m("a(b", false, false, true, "xa(by") && !m("a.b", false, false, true, "axb"));
        let fixed = Flags {
            fixed: true,
            ..Flags::default()
        };
        let p = Pattern::with("a(b|c", fixed).expect("plain text");
        assert_eq!(
            (p.needles(), p.is_literal()),
            (&["a(b|c".to_owned()][..], true)
        );
        assert!(Pattern::new("ab").expect("valid").is_literal());
        assert!(!Pattern::new("a.b").expect("valid").is_literal());
        assert!(!Pattern::new("a|b").expect("valid").is_literal());
    }

    #[test]
    fn supports_extended_escapes_and_class_ranges() {
        assert!(m("\\r\\f\\v\\0", "\r\x0c\x0b\0"));
        assert!(m("\\x41\\x7a", "Az"));
        assert!(m("\\u00e9", "é"));
        assert!(m("\\Bcat\\B", "scatx") && !m("\\Bcat\\B", "catx") && !m("\\Bcat\\B", "scat"));
        assert!(m("\\B", "") && !m("\\b", ""));
        assert!(m("[\\D]", "a") && !m("[\\D]", "5"));
        assert!(m("[^\\D]", "5") && !m("[^\\D]", "a"));
        assert!(m("[\\W]", " ") && !m("[\\W]", "a"));
        assert!(m("[\\S]", "a") && !m("[\\S]", " "));
        assert!(m("[A-\\]]", "]") && m("[A-\\]]", "Z") && !m("[A-\\]]", "a"));
        assert!(m("[\\x20-\\x7e]+", "hello ~!"));
        assert!(m("[a-\\}]", "}") && m("[a-\\}]", "z"));
        let err = Pattern::new("[a-\\]]").expect_err("a-] out of order");
        assert!(err.to_string().contains("out of order"));
        assert!(Pattern::new("\\xZZ").is_err());
        assert!(Pattern::new("\\u12").is_err());
    }

    #[test]
    fn unicode_multi_char_case_fold_does_not_falsely_match() {
        let fold = Flags {
            ignore_case: true,
            ..Flags::default()
        };
        let cls = Pattern::with("[s]", fold).expect("valid");
        assert!(!cls.is_match("ß"));
        assert!(cls.is_match("s") && cls.is_match("S"));
        let neg = Pattern::with("[^s]", fold).expect("valid");
        assert!(neg.is_match("ß"));
        let ch = Pattern::with("s", fold).expect("valid");
        assert!(!ch.is_match("ß"));
        let umlaut = Pattern::with("[ä]", fold).expect("valid");
        assert!(umlaut.is_match("Ä") && umlaut.is_match("ä"));
    }

    #[test]
    fn find_returns_exact_byte_spans() {
        let p = Pattern::new("\\d+").expect("valid");
        assert_eq!(p.find("abc 1234 xyz 56"), Some((4, 8)));
        assert_eq!(p.find("no digits"), None);
        let p = Pattern::new("é+").expect("valid");
        assert_eq!(p.find("aééb"), Some((1, 5)));
        let p = Pattern::new("foo").expect("valid");
        assert_eq!(p.find("xxfooyy"), Some((2, 5)));
        let p = Pattern::with(
            "wait",
            Flags {
                word: true,
                ..Flags::default()
            },
        )
        .expect("valid");
        assert_eq!(p.find("waits wait!"), Some((6, 10)));
        let p = Pattern::new("").expect("valid");
        assert_eq!(p.find("abc"), Some((0, 0)));
    }

    #[test]
    fn dfa_agrees_with_pike_vm_across_patterns() {
        let patterns = [
            "[0-9a-f]{40}",
            "^ok \\d+ tests$",
            "^\\s*pub (async )?fn [a-z_]+\\(&mut self",
            "Method::(Exec|FileRead)\\b",
            "\\Bcat\\B",
            "\\bcat\\b",
            "a(b|^c)",
            "x$|^y",
            "^$",
            "",
            "a*",
            "a+",
            "(?:ab)+c",
            "\\d{2,}\\.\\d+\\.\\d+",
            "TODO|FIXME|HACK",
            "[A-\\]]+",
            "[^0-9]+$",
            "(a+)+$",
        ];
        let inputs = [
            "",
            "a",
            "ok 12 tests",
            "ok 12 tests!",
            "    pub async fn go(&mut self)",
            "Method::FileRead)",
            "Method::FileReader",
            "Method::FileRead",
            "scatx",
            "catx",
            "cat",
            "ab",
            "ac",
            "yz",
            "x",
            "xababc",
            "v10.2.3",
            "0123456789abcdef0123456789abcdef01234567",
            "0123456789abcdef0123456789abcdef0123456g",
            "a FIXME here",
            "hello world",
            "aaaaaaaaaab",
            "A]Z",
        ];
        let mut scratch = Scratch::new();
        let mut now = Threads::default();
        let mut then = Threads::default();
        for re in patterns {
            for ignore_case in [false, true] {
                let flags = Flags {
                    ignore_case,
                    ..Flags::default()
                };
                let p = Pattern::with(re, flags).expect("valid");
                for text in inputs {
                    let vm = p.vm_is_match(text, &mut now, &mut then);
                    let dfa = scratch
                        .dfa
                        .is_match(&p.dfa_spec(), text.as_bytes())
                        .expect("ascii input fits in dfa");
                    assert_eq!(
                        dfa, vm,
                        "DFA mismatch for {re:?} (fold={ignore_case}) on {text:?}"
                    );
                    assert_eq!(p.is_match_with(text, &mut scratch), vm);
                    assert_eq!(p.find(text).is_some(), vm);
                }
            }
        }
    }

    #[test]
    fn dfa_handles_sha1_bulk_scan_and_state_overflow_fallback() {
        let sha = Pattern::new("[0-9a-f]{40}").expect("valid");
        let mut scratch = Scratch::new();
        let miss = "fn some_rust_code_without_hashes(x: usize) -> usize { x + 0xdeadbeef }";
        let hit = "commit 0123456789abcdef0123456789abcdef01234567 merged";
        for i in 0..2000 {
            let line = if i % 100 == 0 { hit } else { miss };
            assert_eq!(sha.is_match_with(line, &mut scratch), i % 100 == 0);
        }

        let big = Pattern::new("a[ab]{11}").expect("valid");
        let mut s = Scratch::new();
        let mut now = Threads::default();
        let mut then = Threads::default();
        for bits in 0u32..1600 {
            let mut text = String::with_capacity(14);
            for shift in 0..14 {
                text.push(if ((bits >> shift) & 1) == 0 { 'a' } else { 'b' });
            }
            let vm = big.vm_is_match(&text, &mut now, &mut then);
            assert_eq!(big.is_match_with(&text, &mut s), vm, "{text}");
        }
    }
}
