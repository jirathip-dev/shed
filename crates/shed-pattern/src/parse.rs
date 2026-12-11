use crate::Error;

pub(crate) const COUNT_MAX: usize = 1000;
pub(crate) const DEPTH_MAX: usize = 100;

const DIGIT: &[(char, char)] = &[('0', '9')];
const NOT_DIGIT: &[(char, char)] = &[('\0', '/'), (':', char::MAX)];
const WORD: &[(char, char)] = &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
const NOT_WORD: &[(char, char)] = &[
    ('\0', '/'),
    (':', '@'),
    ('[', '^'),
    ('`', '`'),
    ('{', char::MAX),
];
const SPACE: &[(char, char)] = &[('\t', '\r'), (' ', ' ')];
const NOT_SPACE: &[(char, char)] = &[('\0', '\x08'), ('\x0e', '\x1f'), ('!', char::MAX)];

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Char(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Start,
    End,
    Word,
    NotWord,
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Rep(Box<Node>, usize, Option<usize>),
}

enum ClassAtom {
    Char(char),
    Ranges(Vec<(char, char)>),
}

pub(crate) fn parse(re: &str, fixed: bool) -> Result<Node, Error> {
    let chars: Vec<char> = re.chars().collect();
    if fixed {
        return Ok(Node::Cat(chars.into_iter().map(Node::Char).collect()));
    }
    let mut parser = Parser {
        re,
        chars,
        at: 0,
        depth: 0,
    };
    let node = parser.alt()?;
    if parser.peek().is_some() {
        return parser.bad("unmatched )");
    }
    Ok(node)
}

struct Parser<'a> {
    re: &'a str,
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn bad<T>(&self, why: &str) -> Result<T, Error> {
        Err(Error(format!("{:?}: {why}", self.re)))
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn ahead(&self) -> Option<char> {
        self.chars.get(self.at + 1).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.at += 1;
        }
        c
    }

    fn eat(&mut self, c: char) -> bool {
        let hit = self.peek() == Some(c);
        if hit {
            self.at += 1;
        }
        hit
    }

    fn alt(&mut self) -> Result<Node, Error> {
        let mut arms = vec![self.cat()?];
        while self.eat('|') {
            arms.push(self.cat()?);
        }
        Ok(if arms.len() == 1 {
            Node::Cat(arms)
        } else {
            Node::Alt(arms)
        })
    }

    fn cat(&mut self) -> Result<Node, Error> {
        let mut seq = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            seq.push(self.repeat(atom)?);
        }
        Ok(Node::Cat(seq))
    }

    fn count(&self) -> Option<(usize, Option<usize>, usize)> {
        let slice = self.chars.get(self.at..)?;
        if slice.first() != Some(&'{') {
            return None;
        }
        let limit = slice.len().min(12);
        let window = slice.get(1..limit)?;
        let close = window.iter().position(|&c| c == '}')?;
        let body = window.get(..close)?;
        let (min, max) = match body.iter().position(|&c| c == ',') {
            None => {
                let n = parse_uint(body)?;
                (n, Some(n))
            }
            Some(comma) => {
                let a = parse_uint(body.get(..comma)?)?;
                let rest = body.get(comma + 1..)?;
                let b = if rest.is_empty() {
                    None
                } else {
                    Some(parse_uint(rest)?)
                };
                (a, b)
            }
        };
        Some((min, max, close + 2))
    }

    fn repeat(&mut self, atom: Node) -> Result<Node, Error> {
        let (min, max, len) = match self.peek() {
            Some('*') => (0, None, 1),
            Some('+') => (1, None, 1),
            Some('?') => (0, Some(1), 1),
            Some('{') => match self.count() {
                Some(count) => count,
                None => return Ok(atom),
            },
            _ => return Ok(atom),
        };
        self.at += len;
        if matches!(atom, Node::Start | Node::End | Node::Word | Node::NotWord) {
            return self.bad("nothing to repeat");
        }
        if min > COUNT_MAX || max.is_some_and(|max| max < min || max > COUNT_MAX) {
            return self.bad("a count over 1000 or out of order");
        }
        self.eat('?');
        if matches!(self.peek(), Some('*' | '+' | '?'))
            || (self.peek() == Some('{') && self.count().is_some())
        {
            return self.bad("nothing to repeat");
        }
        Ok(Node::Rep(Box::new(atom), min, max))
    }

    fn atom(&mut self) -> Result<Node, Error> {
        let Some(c) = self.next() else {
            return self.bad("unexpected end");
        };
        Ok(match c {
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '*' | '+' | '?' => return self.bad("nothing to repeat"),
            '(' => self.group()?,
            '[' => self.class()?,
            '\\' => match self.next() {
                None => return self.bad("trailing \\"),
                Some('b') => Node::Word,
                Some('B') => Node::NotWord,
                Some(e) => self.escape(e)?,
            },
            c => Node::Char(c),
        })
    }

    fn group(&mut self) -> Result<Node, Error> {
        if self.eat('?') && !self.eat(':') {
            let why = match (self.peek(), self.ahead()) {
                (Some('=' | '!'), _) => "lookahead (?= (?! is not supported",
                (Some('<'), Some('=' | '!')) => "lookbehind (?<= (?<! is not supported",
                (Some('<' | 'P'), _) => "named groups (?<name> are not supported",
                _ => "inline flags (?i) are not supported",
            };
            return self.bad(why);
        }
        self.depth += 1;
        if self.depth > DEPTH_MAX {
            return self.bad("groups nested over 100 deep");
        }
        let inner = self.alt()?;
        self.depth -= 1;
        if !self.eat(')') {
            return self.bad("unclosed (");
        }
        Ok(inner)
    }

    fn hex(&mut self, digits: usize) -> Result<u32, Error> {
        let mut val = 0u32;
        for _ in 0..digits {
            let Some(c) = self.next() else {
                return self.bad("incomplete hex escape");
            };
            let Some(d) = c.to_digit(16) else {
                return self.bad("invalid hex escape");
            };
            val = (val << 4) | d;
        }
        Ok(val)
    }

    fn escape(&mut self, e: char) -> Result<Node, Error> {
        let class = |ranges: &[(char, char)], negated| Node::Class(ranges.to_vec(), negated);
        Ok(match e {
            'd' => class(DIGIT, false),
            'D' => class(DIGIT, true),
            'w' => class(WORD, false),
            'W' => class(WORD, true),
            's' => class(SPACE, false),
            'S' => class(SPACE, true),
            'n' => Node::Char('\n'),
            't' => Node::Char('\t'),
            'r' => Node::Char('\r'),
            'f' => Node::Char('\x0c'),
            'v' => Node::Char('\x0b'),
            '0' => Node::Char('\0'),
            'x' => {
                let val = self.hex(2)?;
                let c = char::from_u32(val)
                    .ok_or_else(|| Error(format!("{:?}: invalid \\x", self.re)))?;
                Node::Char(c)
            }
            'u' => {
                let val = self.hex(4)?;
                let c = char::from_u32(val)
                    .ok_or_else(|| Error(format!("{:?}: invalid \\u escape", self.re)))?;
                Node::Char(c)
            }
            '1'..='9' => return self.bad("backreferences \\1 are not supported"),
            e if e.is_ascii_alphanumeric() => {
                return self.bad(&format!("the escape \\{e} is not supported"));
            }
            e => Node::Char(e),
        })
    }

    fn class_atom(&mut self) -> Result<ClassAtom, Error> {
        let Some(a) = self.next() else {
            return self.bad("unclosed [");
        };
        if a != '\\' {
            return Ok(ClassAtom::Char(a));
        }
        let Some(e) = self.next() else {
            return self.bad("unclosed [");
        };
        match e {
            'd' => Ok(ClassAtom::Ranges(DIGIT.to_vec())),
            'D' => Ok(ClassAtom::Ranges(NOT_DIGIT.to_vec())),
            'w' => Ok(ClassAtom::Ranges(WORD.to_vec())),
            'W' => Ok(ClassAtom::Ranges(NOT_WORD.to_vec())),
            's' => Ok(ClassAtom::Ranges(SPACE.to_vec())),
            'S' => Ok(ClassAtom::Ranges(NOT_SPACE.to_vec())),
            'b' | 'B' => self.bad(&format!("\\{e} inside [ ] is not supported")),
            _ => match self.escape(e)? {
                Node::Char(c) => Ok(ClassAtom::Char(c)),
                Node::Class(more, false) => Ok(ClassAtom::Ranges(more)),
                _ => self.bad(&format!("\\{e} inside [ ] is not supported")),
            },
        }
    }

    fn class(&mut self) -> Result<Node, Error> {
        let negated = self.eat('^');
        let mut ranges = Vec::new();
        loop {
            match self.peek() {
                None => return self.bad("unclosed ["),
                Some(']') if !ranges.is_empty() => {
                    self.at += 1;
                    break;
                }
                Some('[') if self.ahead() == Some(':') => {
                    return self.bad("POSIX classes [:name:] are not supported");
                }
                _ => {}
            }
            match self.class_atom()? {
                ClassAtom::Ranges(more) => ranges.extend(more),
                ClassAtom::Char(a) => {
                    if self.peek() == Some('-') && self.ahead().is_some_and(|c| c != ']') {
                        self.at += 1;
                        match self.class_atom()? {
                            ClassAtom::Char(b) => {
                                if b < a {
                                    return self.bad(&format!("the range {a}-{b} is out of order"));
                                }
                                ranges.push((a, b));
                            }
                            ClassAtom::Ranges(_) => return self.bad("invalid range in [ ]"),
                        }
                    } else {
                        ranges.push((a, a));
                    }
                }
            }
        }
        Ok(Node::Class(ranges, negated))
    }
}

fn parse_uint(digits: &[char]) -> Option<usize> {
    if digits.is_empty() {
        return None;
    }
    let mut val = 0usize;
    for &c in digits {
        let d = usize::try_from(c.to_digit(10)?).ok()?;
        val = val.checked_mul(10)?.checked_add(d)?;
    }
    Some(val)
}

fn flatten<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    match node {
        Node::Cat(seq) => seq.iter().for_each(|n| flatten(n, out)),
        node => out.push(node),
    }
}

fn update_best(best: &mut String, run: &mut String) {
    if run.chars().count() > best.chars().count() {
        *best = std::mem::take(run);
    } else {
        run.clear();
    }
}

fn literal_text(node: &Node) -> Option<String> {
    let mut seq = Vec::new();
    flatten(node, &mut seq);
    let mut out = String::new();
    for n in seq {
        match n {
            Node::Char(c) => out.push(*c),
            _ => return None,
        }
    }
    Some(out)
}

pub(crate) fn needle(node: &Node) -> Option<String> {
    let mut seq = Vec::new();
    flatten(node, &mut seq);
    let mut best = String::new();
    let mut run = String::new();
    for n in seq {
        match n {
            Node::Char(c) => run.push(*c),
            Node::Rep(inner, min, max) if *min >= 1 => {
                if let Some(lit) = literal_text(inner)
                    && !lit.is_empty()
                {
                    let reps = (*min).min(64);
                    if *max == Some(*min) {
                        for _ in 0..reps {
                            run.push_str(&lit);
                        }
                    } else {
                        for _ in 0..reps {
                            run.push_str(&lit);
                        }
                        update_best(&mut best, &mut run);
                        for _ in 0..reps {
                            run.push_str(&lit);
                        }
                    }
                } else {
                    update_best(&mut best, &mut run);
                    if let Some(inner_best) = needle(inner)
                        && inner_best.chars().count() > best.chars().count()
                    {
                        best = inner_best;
                    }
                }
            }
            _ => update_best(&mut best, &mut run),
        }
    }
    update_best(&mut best, &mut run);
    (!best.is_empty()).then_some(best)
}

pub(crate) fn needles(node: &Node) -> Vec<String> {
    if let Some(single) = needle(node) {
        return vec![single];
    }
    let mut seq = Vec::new();
    flatten(node, &mut seq);
    let mut best: Vec<String> = Vec::new();
    let mut best_min_len = 0usize;
    for n in seq {
        let candidate = match n {
            Node::Alt(arms) => arms
                .iter()
                .map(needle)
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default(),
            Node::Rep(inner, min, _) if *min >= 1 => needles(inner),
            _ => Vec::new(),
        };
        if candidate.is_empty() || candidate.len() > 16 {
            continue;
        }
        let min_len = candidate
            .iter()
            .map(|s| s.chars().count())
            .min()
            .unwrap_or(0);
        if min_len > best_min_len
            || (min_len == best_min_len && !best.is_empty() && candidate.len() < best.len())
        {
            best = candidate;
            best_min_len = min_len;
        }
    }
    best
}

pub(crate) fn plain(node: &Node) -> bool {
    let mut seq = Vec::new();
    flatten(node, &mut seq);
    seq.iter().all(|n| matches!(n, Node::Char(_)))
}

pub(crate) fn is_start_anchored(node: &Node) -> bool {
    match node {
        Node::Start => true,
        Node::Cat(seq) => {
            for n in seq {
                if is_start_anchored(n) {
                    return true;
                }
                if !matches!(n, Node::Word | Node::NotWord) {
                    if let Node::Cat(inner) = n
                        && inner.is_empty()
                    {
                        continue;
                    }
                    return false;
                }
            }
            false
        }
        Node::Alt(arms) => !arms.is_empty() && arms.iter().all(is_start_anchored),
        Node::Rep(inner, min, _) => *min >= 1 && is_start_anchored(inner),
        _ => false,
    }
}
