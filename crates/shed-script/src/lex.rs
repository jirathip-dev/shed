use crate::ScriptError;
use crate::ast::Pos;
use crate::syntax;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Name(String),
    Num(f64),
    Str(String),
    Template(String, bool),
    Punct(&'static str),
    Eof,
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub(crate) tok: Tok,
    pub(crate) pos: Pos,
    pub(crate) newline_before: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    at: usize,
    line: u32,
    column: u32,
}

const PUNCTS: [&str; 57] = [
    "(", ")", ";", ",", "{", "}", "[", "]", ":", "~", "...", ".", "===", "==", "=>", "=", ">>>=",
    ">>>", ">>=", ">>", ">=", ">", "<<=", "<<", "<=", "<", "!==", "!=", "!", "**=", "**", "*=",
    "*", "&&=", "&&", "&=", "&", "||=", "||", "|=", "|", "??=", "??", "?.", "?", "++", "+=", "+",
    "--", "-=", "-", "/=", "/", "%=", "%", "^=", "^",
];

fn is_name_start(c: char) -> bool {
    c == '$' || c == '_' || c.is_alphabetic()
}

fn is_name_part(c: char) -> bool {
    is_name_start(c) || c.is_alphanumeric()
}

fn is_newline(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            at: 0,
            line: 1,
            column: 1,
        }
    }

    fn pos(&self) -> Pos {
        Pos {
            line: self.line,
            column: self.column,
        }
    }

    #[inline]
    fn byte_at(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    #[inline]
    fn peek(&self) -> Option<char> {
        let b = self.byte_at(0)?;
        if b < 0x80 {
            Some(char::from(b))
        } else {
            self.src.get(self.at..)?.chars().next()
        }
    }

    #[inline]
    fn bump_ascii(&mut self, n: usize) {
        self.at += n;
        self.column += u32::try_from(n).unwrap_or(0);
    }

    fn bump(&mut self) -> Option<char> {
        let b = self.byte_at(0)?;
        if b < 0x80 {
            self.at += 1;
            let c = char::from(b);
            if b == b'\n' || (b == b'\r' && self.byte_at(0) != Some(b'\n')) {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
            return Some(c);
        }
        let c = self.src.get(self.at..)?.chars().next()?;
        self.at += c.len_utf8();
        if is_newline(c) {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    fn skip_space(&mut self) -> Result<bool, ScriptError> {
        let mut newline = false;
        loop {
            let Some(b) = self.byte_at(0) else {
                return Ok(newline);
            };
            match b {
                b' ' | b'\t' | 0x0b | 0x0c => self.bump_ascii(1),
                b'\n' | b'\r' => {
                    newline = true;
                    self.bump();
                }
                b'/' if self.byte_at(1) == Some(b'/') => {
                    self.bump_ascii(2);
                    while self.peek().is_some_and(|c| !is_newline(c)) {
                        self.bump();
                    }
                }
                b'/' if self.byte_at(1) == Some(b'*') => {
                    let start = self.pos();
                    self.bump_ascii(2);
                    loop {
                        if self.byte_at(0) == Some(b'*') && self.byte_at(1) == Some(b'/') {
                            self.bump_ascii(2);
                            break;
                        }
                        match self.bump() {
                            Some(c) if is_newline(c) => newline = true,
                            Some(_) => {}
                            None => return syntax(start, "a /* comment is not closed"),
                        }
                    }
                }
                b if b >= 0x80 => match self.peek() {
                    Some(c) if is_newline(c) => {
                        newline = true;
                        self.bump();
                    }
                    Some(c) if c.is_whitespace() || c == '\u{feff}' => {
                        self.bump();
                    }
                    _ => return Ok(newline),
                },
                _ => return Ok(newline),
            }
        }
    }

    pub(crate) fn next(&mut self) -> Result<Token, ScriptError> {
        let newline_before = self.skip_space()?;
        let pos = self.pos();
        let tok = match self.byte_at(0) {
            None => Tok::Eof,
            Some(_) if self.peek().is_some_and(is_name_start) => self.ident(),
            Some(b) if b.is_ascii_digit() => self.number(pos)?,
            Some(b'.') if self.byte_at(1).is_some_and(|d| d.is_ascii_digit()) => {
                self.number(pos)?
            }
            Some(q @ (b'"' | b'\'')) => {
                self.bump_ascii(1);
                Tok::Str(self.text(pos, q)?)
            }
            Some(b'`') => {
                self.bump_ascii(1);
                self.template_chunk(pos)?
            }
            Some(_) => self.punct(pos)?,
        };
        Ok(Token {
            tok,
            pos,
            newline_before,
        })
    }

    pub(crate) fn template_rest(&mut self) -> Result<Token, ScriptError> {
        let pos = self.pos();
        let tok = self.template_chunk(pos)?;
        Ok(Token {
            tok,
            pos,
            newline_before: false,
        })
    }

    fn ident(&mut self) -> Tok {
        let start = self.at;
        while self.peek().is_some_and(is_name_part) {
            self.bump();
            self.span(|b| b.is_ascii_alphanumeric());
        }
        Tok::Name(self.src.get(start..self.at).unwrap_or("").to_owned())
    }

    fn punct(&mut self, pos: Pos) -> Result<Tok, ScriptError> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let found = PUNCTS
            .iter()
            .find(|p| p.as_bytes().first() == rest.first() && rest.starts_with(p.as_bytes()));
        let p = match found {
            Some(&"?.") if self.byte_at(2).is_some_and(|d| d.is_ascii_digit()) => "?",
            Some(p) => p,
            None => {
                let c = self.peek().unwrap_or_default();
                return syntax(pos, format!("{c:?} is not in the subset"));
            }
        };
        self.bump_ascii(p.len());
        Ok(Tok::Punct(p))
    }

    fn number(&mut self, pos: Pos) -> Result<Tok, ScriptError> {
        let radix = match (
            self.byte_at(0),
            self.byte_at(1).map(|b| b.to_ascii_lowercase()),
        ) {
            (Some(b'0'), Some(b'x')) => 16,
            (Some(b'0'), Some(b'o')) => 8,
            (Some(b'0'), Some(b'b')) => 2,
            _ => 10,
        };
        let mut has_sep = false;
        let (start, value) = if radix == 10 {
            let start = self.at;
            let mut prev = 0_u8;
            while let Some(b) = self.byte_at(0) {
                let exp_sign = matches!(b, b'+' | b'-') && matches!(prev, b'e' | b'E');
                if !(b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'_') || exp_sign) {
                    break;
                }
                if b == b'_' {
                    has_sep = true;
                } else {
                    prev = b;
                }
                self.bump_ascii(1);
            }
            let raw = self.src.get(start..self.at).unwrap_or("");
            if matches!(raw.as_bytes(), [b'0', b'0'..=b'9' | b'_', ..]) {
                return syntax(pos, "a number may not start with 0: write 0o10 for octal");
            }
            let clean = raw.replace('_', "");
            let val = clean.parse::<f64>();
            let val = val.or_else(|_| syntax(pos, format!("{clean} is not a number")))?;
            (start, val)
        } else {
            self.bump_ascii(2);
            let start = self.at;
            let mut value = None;
            while let Some(b) = self.byte_at(0) {
                if b == b'_' {
                    has_sep = true;
                } else {
                    let Some(digit) = char::from(b).to_digit(radix) else {
                        break;
                    };
                    value = Some(value.unwrap_or(0.0) * f64::from(radix) + f64::from(digit));
                }
                self.bump_ascii(1);
            }
            let Some(value) = value else {
                return syntax(pos, "a number has no digits after its 0x, 0o or 0b");
            };
            (start, value)
        };
        if has_sep {
            let raw = self.bytes.get(start..self.at).unwrap_or_default();
            let digit = |at: Option<usize>| {
                at.and_then(|at| raw.get(at))
                    .is_some_and(|&b| char::from(b).is_digit(radix))
            };
            if (0..raw.len()).any(|at| {
                raw.get(at) == Some(&b'_') && !(digit(at.checked_sub(1)) && digit(Some(at + 1)))
            }) {
                return syntax(pos, "a _ in a number goes between two digits");
            }
        }
        match self.peek() {
            Some('n') => syntax(
                pos,
                "a BigInt literal (1n) is not in the subset: use a number",
            ),
            Some(c) if is_name_part(c) => {
                syntax(self.pos(), format!("{c:?} cannot follow a number"))
            }
            _ => Ok(Tok::Num(value)),
        }
    }

    fn text(&mut self, start: Pos, quote: u8) -> Result<String, ScriptError> {
        let mut text = String::new();
        loop {
            text.push_str(self.span(|b| b < 0x80 && b != quote && !b"\\\n\r".contains(&b)));
            match self.byte_at(0) {
                None => return syntax(start, "a string is not closed"),
                Some(b) if b == quote => {
                    self.bump_ascii(1);
                    return Ok(text);
                }
                Some(b'\n' | b'\r') => {
                    return syntax(
                        start,
                        "a string is not closed on its line: use a template string for several lines",
                    );
                }
                Some(b'\\') => self.escape(&mut text)?,
                Some(_) => text.extend(self.bump()),
            }
        }
    }

    fn span(&mut self, take: impl Fn(u8) -> bool) -> &'a str {
        let from = self.at;
        while self.byte_at(0).is_some_and(&take) {
            self.bump_ascii(1);
        }
        self.src.get(from..self.at).unwrap_or("")
    }

    fn template_chunk(&mut self, start: Pos) -> Result<Tok, ScriptError> {
        let mut text = String::new();
        loop {
            text.push_str(self.span(|b| b < 0x80 && !b"`$\\\r\n".contains(&b)));
            match self.byte_at(0) {
                None => return syntax(start, "a template string is not closed"),
                Some(b'`') => {
                    self.bump_ascii(1);
                    return Ok(Tok::Template(text, true));
                }
                Some(b'$') if self.byte_at(1) == Some(b'{') => {
                    self.bump_ascii(2);
                    return Ok(Tok::Template(text, false));
                }
                Some(b'\\') => self.escape(&mut text)?,
                Some(b'\r') if self.byte_at(1) == Some(b'\n') => self.at += 1,
                Some(b'\r') => {
                    self.bump();
                    text.push('\n');
                }
                Some(_) => text.extend(self.bump()),
            }
        }
    }

    fn escape(&mut self, text: &mut String) -> Result<(), ScriptError> {
        let pos = self.pos();
        self.bump_ascii(1);
        let Some(c) = self.bump() else {
            return syntax(pos, "an escape at the end of the code");
        };
        let decoded = match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0' if !self.byte_at(0).is_some_and(|d| d.is_ascii_digit()) => '\0',
            'x' => self.hex(pos, 2)?,
            'u' if self.byte_at(0) == Some(b'{') => {
                self.bump_ascii(1);
                let mut code = 0u32;
                while let Some(d) = self.peek().and_then(|d| d.to_digit(16)) {
                    self.bump_ascii(1);
                    code = code.saturating_mul(16).saturating_add(d);
                }
                if self.bump() != Some('}') {
                    return syntax(pos, "a \\u{…} escape is not closed");
                }
                Self::code_point(pos, code)?
            }
            'u' => self.hex(pos, 4)?,
            '\r' => {
                if self.byte_at(0) == Some(b'\n') {
                    self.bump();
                }
                return Ok(());
            }
            c if is_newline(c) => return Ok(()),
            c if c.is_ascii_digit() => {
                return syntax(pos, "an octal escape is not in the subset: use \\x or \\u");
            }
            c => c,
        };
        text.push(decoded);
        Ok(())
    }

    fn hex(&mut self, pos: Pos, digits: usize) -> Result<char, ScriptError> {
        let mut code = 0;
        for _ in 0..digits {
            let Some(d) = self.peek().and_then(|d| d.to_digit(16)) else {
                return syntax(pos, "an escape needs hex digits");
            };
            self.bump_ascii(1);
            code = code * 16 + d;
        }
        Self::code_point(pos, code)
    }

    fn code_point(pos: Pos, code: u32) -> Result<char, ScriptError> {
        let why = "an escape names no character (a lone surrogate or past 10FFFF)";
        char::from_u32(code).map_or_else(|| syntax(pos, why), Ok)
    }
}
