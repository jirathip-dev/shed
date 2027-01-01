pub struct Source {
    plain: String,
    bare: String,
}

impl Source {
    pub fn new(text: &str) -> Self {
        let (mut plain, mut bare) = (String::new(), String::new());
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let (comment, literal) = (comment(rest), literal(&bare, rest));
            let len = comment.or(literal).unwrap_or(c.len_utf8());
            let (piece, after) = rest.split_at(len);
            if comment.is_some() {
                let blank = " ".repeat(len);
                plain.push_str(&blank);
                bare.push_str(&blank);
            } else {
                plain.push_str(piece);
                match literal {
                    Some(len) => bare.push_str(&"\"".repeat(len)),
                    None => bare.push_str(piece),
                }
            }
            rest = after;
        }
        Self { plain, bare }
    }

    pub fn whole(&self) -> Part<'_> {
        Part {
            at: 0,
            plain: &self.plain,
            bare: &self.bare,
        }
    }
}

fn comment(rest: &str) -> Option<usize> {
    if rest.starts_with("//") {
        return Some(rest.find('\n').unwrap_or(rest.len()));
    }
    let (mut depth, mut tail) = (1_usize, rest.strip_prefix("/*")?);
    while depth > 0 && !tail.is_empty() {
        tail = if let Some(after) = tail.strip_prefix("/*") {
            depth += 1;
            after
        } else if let Some(after) = tail.strip_prefix("*/") {
            depth -= 1;
            after
        } else {
            let mut chars = tail.chars();
            chars.next();
            chars.as_str()
        };
    }
    Some(rest.len() - tail.len())
}

fn literal(before: &str, rest: &str) -> Option<usize> {
    if let Some(body) = rest.strip_prefix('"') {
        let prefix = before.trim_end_matches('#');
        if prefix.ends_with('r') {
            let end = format!("\"{}", "#".repeat(before.len() - prefix.len()));
            let len = body.find(&end).map_or(body.len(), |at| at + end.len());
            return Some(1 + len);
        }
        return Some(1 + quoted(body, '"'));
    }
    let body = rest.strip_prefix('\'')?;
    let mut chars = body.chars();
    let (first, second) = (chars.next(), chars.next());
    (first == Some('\\') || second == Some('\'')).then(|| 1 + quoted(body, '\''))
}

fn quoted(body: &str, quote: char) -> usize {
    let mut escaped = false;
    let end = body.char_indices().find_map(|(at, c)| {
        let end = c == quote && !escaped;
        escaped = c == '\\' && !escaped;
        end.then_some(at + 1)
    });
    end.unwrap_or(body.len())
}

#[derive(Default)]
struct Depth {
    open: Vec<char>,
    last: Option<char>,
}

impl Depth {
    fn step(&mut self, c: char) {
        match c {
            '(' | '[' | '{' | '<' => self.open.push(c),
            '>' if self.last != Some('-') => {
                self.open.pop_if(|open| *open == '<');
            }
            ')' | ']' | '}' => while self.open.pop() == Some('<') {},
            _ => {}
        }
        self.last = Some(c);
    }
}

#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub at: usize,
    pub plain: &'a str,
    pub bare: &'a str,
}

impl<'a> Part<'a> {
    pub fn split_at(self, at: usize) -> (Self, Self) {
        let (plain, plain_after) = self.plain.split_at(at);
        let (bare, bare_after) = self.bare.split_at(at);
        let after = Self {
            at: self.at + at,
            plain: plain_after,
            bare: bare_after,
        };
        (
            Self {
                plain,
                bare,
                ..self
            },
            after,
        )
    }

    pub fn trim(self) -> Self {
        let from = self.bare.len() - self.bare.trim_start().len();
        let (_, part) = self.split_at(from);
        part.split_at(part.bare.trim_end().len()).0
    }

    pub fn after(self, prefix: &str) -> Option<Self> {
        let found = self.bare.starts_with(prefix);
        found.then(|| self.split_at(prefix.len()).1.trim())
    }

    pub fn word(self) -> (&'a str, Self) {
        let end = self.bare.find(|c: char| !c.is_alphanumeric() && c != '_');
        let (word, after) = self.split_at(end.unwrap_or(self.bare.len()));
        (word.bare, after.trim())
    }

    pub fn words(self) -> String {
        let (mut words, mut rest) = (Vec::new(), self.trim());
        while !rest.bare.is_empty() {
            let end = rest.bare.find(char::is_whitespace);
            let (word, after) = rest.split_at(end.unwrap_or(rest.bare.len()));
            words.push(word.plain);
            rest = after.trim();
        }
        words.join(" ")
    }

    pub fn inside(self, name: &str) -> Option<Self> {
        let args = self.after(name)?.after("(")?;
        let end = args.bare.strip_suffix(')')?.len();
        Some(args.split_at(end).0.trim())
    }

    pub fn find(self, any: &[char]) -> Option<usize> {
        let mut depth = Depth::default();
        self.bare.char_indices().find_map(|(at, c)| {
            let found = depth.open.is_empty() && any.contains(&c);
            depth.step(c);
            found.then_some(at)
        })
    }

    pub fn split(self) -> Vec<Self> {
        let (mut parts, mut rest) = (Vec::new(), self);
        while let Some(at) = rest.find(&[',']) {
            let (part, after) = rest.split_at(at);
            parts.push(part.trim());
            rest = after.split_at(1).1;
        }
        parts.push(rest.trim());
        parts.retain(|part| !part.bare.is_empty());
        parts
    }

    pub fn body(self) -> Result<Option<Self>, String> {
        let open = self.find(&['{', ';']).map(|at| self.split_at(at).1);
        let Some(body) = open.and_then(|open| open.after("{")) else {
            return Ok(None);
        };
        let end = body.find(&['}']).ok_or("a `{` has no end")?;
        Ok(Some(body.split_at(end).0.trim()))
    }
}
