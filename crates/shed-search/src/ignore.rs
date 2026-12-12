use std::collections::HashMap;

enum MatchKind {
    Literal(String),
    Ext(String),
    EndsWith(String),
    Wild(String),
    AnchoredLiteral(String),
    Anchored(Vec<String>),
}

pub(crate) struct Rule {
    base: String,
    pub(crate) negated: bool,
    pub(crate) dir_only: bool,
    kind: MatchKind,
}

#[derive(Default)]
pub(crate) struct RuleSet {
    rules: Vec<Rule>,
    literals: HashMap<String, Vec<usize>>,
    suffixes: HashMap<String, Vec<usize>>,
    other: Vec<usize>,
    positive_count: usize,
    last_positive: Option<usize>,
}

impl RuleSet {
    pub(crate) fn len(&self) -> usize {
        self.rules.len()
    }

    pub(crate) fn has_positive(&self) -> bool {
        self.positive_count > 0
    }

    pub(crate) fn has_positive_after(&self, idx: usize) -> bool {
        self.last_positive.is_some_and(|last| last > idx)
    }

    pub(crate) fn is_negated(&self, idx: usize) -> bool {
        self.rules.get(idx).is_some_and(|r| r.negated)
    }

    pub(crate) fn parse(&mut self, text: &str, base: &str) {
        for raw in text.lines() {
            let Some(rule) = parse_line(raw, base) else {
                continue;
            };
            let idx = self.rules.len();
            if !rule.negated {
                self.positive_count += 1;
                self.last_positive = Some(idx);
            }
            match &rule.kind {
                MatchKind::Literal(lit) => {
                    self.literals.entry(lit.clone()).or_default().push(idx);
                }
                MatchKind::Ext(ext) => {
                    self.suffixes.entry(ext.clone()).or_default().push(idx);
                }
                MatchKind::EndsWith(_)
                | MatchKind::Wild(_)
                | MatchKind::AnchoredLiteral(_)
                | MatchKind::Anchored(_) => {
                    self.other.push(idx);
                }
            }
            self.rules.push(rule);
        }
    }

    pub(crate) fn truncate(&mut self, kept: usize) {
        while self.rules.len() > kept {
            let idx = self.rules.len() - 1;
            let Some(rule) = self.rules.pop() else {
                break;
            };
            if !rule.negated {
                self.positive_count = self.positive_count.saturating_sub(1);
            }
            match &rule.kind {
                MatchKind::Literal(lit) => pop_index(&mut self.literals, lit, idx),
                MatchKind::Ext(ext) => pop_index(&mut self.suffixes, ext, idx),
                MatchKind::EndsWith(_)
                | MatchKind::Wild(_)
                | MatchKind::AnchoredLiteral(_)
                | MatchKind::Anchored(_) => {
                    if self.other.last() == Some(&idx) {
                        self.other.pop();
                    }
                }
            }
        }
        if self.last_positive.is_some_and(|last| last >= kept) {
            self.last_positive = self.rules.iter().rposition(|r| !r.negated);
        }
    }

    pub(crate) fn ignored(&self, rel: &str, is_dir: bool) -> bool {
        self.last_idx(rel, is_dir)
            .is_some_and(|idx| !self.is_negated(idx))
    }

    pub(crate) fn last_idx(&self, rel: &str, is_dir: bool) -> Option<usize> {
        self.find_last(rel, is_dir, false)
    }

    pub(crate) fn last_dir_glob_idx(&self, rel: &str) -> Option<usize> {
        self.find_last(rel, true, true)
    }

    fn find_last(&self, rel: &str, is_dir: bool, dir_glob_only: bool) -> Option<usize> {
        if self.rules.is_empty() {
            return None;
        }
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let mut best: Option<usize> = None;
        let applies = |r: &Rule| -> bool {
            if r.dir_only && !is_dir {
                return false;
            }
            if dir_glob_only && !r.negated && !r.dir_only {
                return false;
            }
            rel.starts_with(&r.base)
        };
        if let Some(indices) = self.literals.get(name) {
            for &idx in indices.iter().rev() {
                if self.rules.get(idx).is_some_and(&applies) {
                    best = Some(idx);
                    break;
                }
            }
        }
        if let Some((_, ext)) = name.rsplit_once('.')
            && let Some(indices) = self.suffixes.get(ext)
        {
            for &idx in indices.iter().rev() {
                if best.is_some_and(|b| idx <= b) {
                    break;
                }
                if self.rules.get(idx).is_some_and(&applies) {
                    best = Some(idx);
                    break;
                }
            }
        }
        for &idx in self.other.iter().rev() {
            if best.is_some_and(|b| idx <= b) {
                break;
            }
            if let Some(rule) = self.rules.get(idx)
                && applies(rule)
                && rule.matches_tail(rel, name)
            {
                best = Some(idx);
                break;
            }
        }
        best
    }
}

fn pop_index(map: &mut HashMap<String, Vec<usize>>, key: &str, idx: usize) {
    let empty = if let Some(list) = map.get_mut(key) {
        if list.last() == Some(&idx) {
            list.pop();
        }
        list.is_empty()
    } else {
        false
    };
    if empty {
        map.remove(key);
    }
}

fn trim_trailing_spaces(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes.get(end - 1) == Some(&b' ') {
        end -= 1;
    }
    if end == bytes.len() {
        return line;
    }
    let mut slashes = 0usize;
    let mut i = end;
    while i > 0 && bytes.get(i - 1) == Some(&b'\\') {
        slashes += 1;
        i -= 1;
    }
    let keep = if slashes % 2 == 1 { end + 1 } else { end };
    line.get(..keep).unwrap_or(line)
}

fn unescape_literal(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '*' | '?' | '[' => return None,
            '\\' => match chars.next() {
                Some(next) => out.push(next),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    Some(out)
}

fn parse_line(raw: &str, base: &str) -> Option<Rule> {
    let line = trim_trailing_spaces(raw);
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let negated = line.starts_with('!');
    let line = line.strip_prefix('!').unwrap_or(line);
    let line = line
        .strip_prefix('\\')
        .filter(|l| l.starts_with(['#', '!']))
        .unwrap_or(line);
    let dir_only = line.ends_with('/');
    let line = line.strip_suffix('/').unwrap_or(line);
    if line.is_empty() {
        return None;
    }
    let anchored = line.contains('/');
    let line = line.strip_prefix('/').unwrap_or(line);
    let kind = if anchored {
        if let Some(lit) = unescape_literal(line) {
            MatchKind::AnchoredLiteral(lit)
        } else {
            let mut segs: Vec<String> = Vec::new();
            for seg in line.split('/') {
                if seg == "**" && segs.last().is_some_and(|p| p == "**") {
                    continue;
                }
                segs.push(seg.to_owned());
            }
            MatchKind::Anchored(segs)
        }
    } else if let Some(lit) = unescape_literal(line) {
        MatchKind::Literal(lit)
    } else if let Some(rest) = line.strip_prefix("*.")
        && !rest.contains(['.', '*', '?', '[', '\\'])
    {
        MatchKind::Ext(rest.to_owned())
    } else if let Some(rest) = line.strip_prefix('*')
        && let Some(tail) = unescape_literal(rest)
    {
        MatchKind::EndsWith(tail)
    } else {
        MatchKind::Wild(line.to_owned())
    };
    Some(Rule {
        base: base.to_owned(),
        negated,
        dir_only,
        kind,
    })
}

impl Rule {
    fn matches_tail(&self, rel: &str, name: &str) -> bool {
        let Some(rest) = rel.strip_prefix(&self.base) else {
            return false;
        };
        match &self.kind {
            MatchKind::Literal(lit) => name == lit,
            MatchKind::Ext(ext) => name.rsplit_once('.').is_some_and(|(_, e)| e == ext),
            MatchKind::EndsWith(tail) => name.ends_with(tail.as_str()),
            MatchKind::Wild(pat) => wild(pat, name),
            MatchKind::AnchoredLiteral(lit) => rest == lit,
            MatchKind::Anchored(segs) => match_path(segs, rest),
        }
    }
}

fn match_path(segments: &[String], rest: &str) -> bool {
    let has_ds = segments.iter().any(|s| s == "**");
    if !has_ds {
        let mut parts = rest.split('/');
        for seg in segments {
            let Some(part) = parts.next() else {
                return false;
            };
            if !wild(seg, part) {
                return false;
            }
        }
        return parts.next().is_none();
    }
    let parts: Vec<&str> = rest.split('/').collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while let Some(&part) = parts.get(ti) {
        if let Some(seg) = segments.get(pi) {
            if seg == "**" {
                if pi + 1 == segments.len() {
                    return true;
                }
                star = Some((pi, ti));
                pi += 1;
                continue;
            }
            if wild(seg, part) {
                pi += 1;
                ti += 1;
                continue;
            }
        }
        let Some((sp, st)) = star else {
            return false;
        };
        pi = sp + 1;
        ti = st + 1;
        star = Some((sp, st + 1));
    }
    pi == segments.len()
}

fn wild(pat: &str, text: &str) -> bool {
    if pat.is_ascii() && text.is_ascii() {
        return wild_ascii(pat.as_bytes(), text.as_bytes());
    }
    wild_unicode(pat, text)
}

fn wild_ascii(pat: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while let Some(&c) = text.get(t) {
        let step = match pat.get(p) {
            Some(&b'*') => {
                star = Some((p, t));
                p += 1;
                continue;
            }
            Some(&b'?') => Some(p + 1),
            Some(&b'[') => match set_ascii(pat.get(p..).unwrap_or_default(), c) {
                Some((hit, used)) => hit.then_some(p + used),
                None => (c == b'[').then_some(p + 1),
            },
            Some(&b'\\') if pat.get(p + 1).is_some() => {
                (pat.get(p + 1) == Some(&c)).then_some(p + 2)
            }
            Some(&w) => (w == c).then_some(p + 1),
            None => None,
        };
        match (step, star) {
            (Some(next), _) => (p, t) = (next, t + 1),
            (None, Some((sp, st))) => {
                (p, t) = (sp + 1, st + 1);
                star = Some((sp, st + 1));
            }
            (None, None) => return false,
        }
    }
    pat.get(p..).unwrap_or_default().iter().all(|&b| b == b'*')
}

fn set_ascii(pat: &[u8], c: u8) -> Option<(bool, usize)> {
    let negated = matches!(pat.get(1), Some(b'!' | b'^'));
    let first = 1 + usize::from(negated);
    let (mut i, mut hit) = (first, false);
    loop {
        let a = *pat.get(i)?;
        if a == b']' && i > first {
            return Some((hit != negated, i + 1));
        }
        match (pat.get(i + 1), pat.get(i + 2)) {
            (Some(&b'-'), Some(&b)) if b != b']' => {
                hit |= (a..=b).contains(&c);
                i += 3;
            }
            _ => {
                hit |= a == c;
                i += 1;
            }
        }
    }
}

fn next_char_at(s: &str, at: usize) -> Option<(char, usize)> {
    let c = s.get(at..)?.chars().next()?;
    Some((c, at + c.len_utf8()))
}

fn wild_unicode(pat: &str, text: &str) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while let Some((c, next_t)) = next_char_at(text, t) {
        let step = match next_char_at(pat, p) {
            Some(('*', next_p)) => {
                star = Some((p, t));
                p = next_p;
                continue;
            }
            Some(('?', next_p)) => Some(next_p),
            Some(('[', _)) => match set_unicode(pat.get(p..).unwrap_or_default(), c) {
                Some((hit, used)) => hit.then_some(p + used),
                None => (c == '[').then_some(p + 1),
            },
            Some(('\\', next_p)) => match next_char_at(pat, next_p) {
                Some((esc, after_esc)) => (esc == c).then_some(after_esc),
                None => (c == '\\').then_some(next_p),
            },
            Some((w, next_p)) => (w == c).then_some(next_p),
            None => None,
        };
        match (step, star) {
            (Some(next_p), _) => (p, t) = (next_p, next_t),
            (None, Some((sp, st))) => {
                let (_, after_st) = next_char_at(text, st).unwrap_or(('\0', text.len()));
                p = sp + 1;
                t = after_st;
                star = Some((sp, after_st));
            }
            (None, None) => return false,
        }
    }
    pat.get(p..).unwrap_or_default().chars().all(|c| c == '*')
}

fn set_unicode(pat: &str, c: char) -> Option<(bool, usize)> {
    let rest = pat.get(1..)?;
    let negated = rest.starts_with(['!', '^']);
    let first = 1 + usize::from(negated);
    let (mut i, mut hit) = (first, false);
    loop {
        let (a, after_a) = next_char_at(pat, i)?;
        if a == ']' && i > first {
            return Some((hit != negated, after_a));
        }
        if let Some(('-', after_dash)) = next_char_at(pat, after_a)
            && let Some((b, after_b)) = next_char_at(pat, after_dash)
            && b != ']'
        {
            hit |= (a..=b).contains(&c);
            i = after_b;
        } else {
            hit |= a == c;
            i = after_a;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RuleSet;

    fn rules(text: &str, base: &str) -> RuleSet {
        let mut out = RuleSet::default();
        out.parse(text, base);
        out
    }

    #[test]
    fn rules_follow_the_gitignore_manual() {
        for (rule, path, dir, want) in [
            ("*.o", "a/b/c.o", false, true),
            ("*.o", "c.oo", false, false),
            ("/build", "build", true, true),
            ("/build", "src/build", true, false),
            ("build/", "src/build", true, true),
            ("build/", "build", false, false),
            ("doc/frotz", "doc/frotz", true, true),
            ("doc/frotz", "a/doc/frotz", true, false),
            ("**/foo", "a/b/foo", false, true),
            ("**/foo", "foo", false, true),
            ("abc/**", "abc/x/y", false, true),
            ("abc/**", "abc", true, false),
            ("a/**/b", "a/b", false, true),
            ("a/**/b", "a/x/y/b", false, true),
            ("a?c", "abc", false, true),
            ("[a-c]x", "bx", false, true),
            ("[!a-c]x", "bx", false, false),
            ("\\#hash", "#hash", false, true),
            ("# comment", "# comment", false, false),
            ("\\!bang", "!bang", false, true),
            ("x\\*", "x*", false, true),
            ("x\\*", "xy", false, false),
            ("foo   ", "foo", false, true),
            ("foo\\ ", "foo ", false, true),
            ("foo\\ ", "foo", false, false),
            ("foo\\   ", "foo ", false, true),
            ("foo\\\\ ", "foo\\", false, true),
            ("café", "a/café", false, true),
            ("caf?", "a/café", false, true),
        ] {
            assert_eq!(rules(rule, "").ignored(path, dir), want, "{rule} {path}");
        }
    }

    #[test]
    fn the_last_match_wins_and_negation_keeps_again() {
        let r = rules("*.log\n!keep.log\n", "");
        assert!(r.ignored("a.log", false));
        assert!(!r.ignored("keep.log", false));
        let mut r = rules("*.log\n", "");
        let kept = r.len();
        r.parse("!*.log\n", "sub/");
        assert!(!r.ignored("sub/a.log", false) && r.ignored("a.log", false));
        r.truncate(kept);
        assert!(r.ignored("sub/a.log", false));
        assert!(!rules("/x", "sub/").ignored("x", false));
        assert!(rules("/x", "sub/").ignored("sub/x", false));
    }

    #[test]
    fn repeated_double_star_does_not_backtrack_exponentially() {
        let rule = "a/**/**/**/**/**/**/**/**/b";
        let path = format!("a/{}c", "x/".repeat(40));
        assert!(!rules(rule, "").ignored(&path, false));
        let hit = format!("a/{}b", "x/".repeat(40));
        assert!(rules(rule, "").ignored(&hit, false));
    }
}
