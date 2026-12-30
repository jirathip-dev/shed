use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read as _, Write};
use std::iter::Peekable;
use std::num::NonZeroU16;
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::str::Chars;
use std::time::Duration;

use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcgetwinsize, tcsetattr};
use shed_host::runner::{Run, Woke, over};

use super::var;

pub const FOREVER: Duration = Duration::from_hours(24);
const KNOWN: [&str; 14] = [
    ":", "cat", "echo", "exec", "exit", "false", "printf", "read", "seq", "sleep", "stty", "touch",
    "true", "while",
];

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    Var(String),
}

type Word = Vec<Part>;

#[derive(Clone, Debug)]
struct Into(Word, bool);

#[derive(Clone, Debug)]
enum Command {
    Simple(Vec<Word>, Option<Into>),
    While(Vec<Word>, Vec<Command>),
}

struct Lexer<'a>(Peekable<Chars<'a>>);

#[derive(Debug, PartialEq)]
enum Token {
    Word(Word),
    To(bool),
    End,
}

fn push(word: &mut Word, c: char) {
    if let Some(Part::Text(text)) = word.last_mut() {
        text.push(c);
    } else {
        word.push(Part::Text(c.to_string()));
    }
}

impl Lexer<'_> {
    fn name(&mut self) -> Option<String> {
        let mut name = String::new();
        let named = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
        while let Some(c) = self.0.next_if(named) {
            name.push(c);
        }
        name.starts_with(|c: char| !c.is_ascii_digit())
            .then_some(name)
    }

    fn word(&mut self) -> Option<Word> {
        let mut word = Word::new();
        while let Some(c) = self.0.next_if(|c| !" \t\n;>".contains(*c)) {
            if "'\"".contains(c) {
                word.push(Part::Text(String::new()));
                loop {
                    match self.0.next()? {
                        end if end == c => break,
                        '$' if c == '"' => word.push(Part::Var(self.name()?)),
                        '\\' | '`' if c == '"' => return None,
                        inside => push(&mut word, inside),
                    }
                }
            } else if c.is_alphanumeric() || "_-./:=%+,@".contains(c) {
                push(&mut word, c);
            } else {
                return None;
            }
        }
        Some(word)
    }

    fn token(&mut self) -> Option<Token> {
        while self.0.next_if(|c| " \t".contains(*c)).is_some() {}
        match self.0.peek() {
            None | Some(';' | '\n') => {
                self.0.next();
                Some(Token::End)
            }
            Some('>') => {
                self.0.next();
                Some(Token::To(self.0.next_if_eq(&'>').is_some()))
            }
            Some(_) => {
                let word = self.word()?;
                let digits = |w: &str| w.chars().all(|c| c.is_ascii_digit());
                let descriptor = self.0.peek() == Some(&'>') && plain(&word).is_some_and(digits);
                (!descriptor).then_some(Token::Word(word))
            }
        }
    }

    fn command(&mut self) -> Option<Command> {
        let (mut words, mut into) = (Vec::new(), None);
        loop {
            match self.token()? {
                Token::End => return Some(Command::Simple(words, into)),
                Token::To(_) | Token::Word(_) if into.is_some() => return None,
                Token::To(after) => {
                    let Token::Word(file) = self.token()? else {
                        return None;
                    };
                    into = Some(Into(file, after));
                }
                Token::Word(word) => words.push(word),
            }
        }
    }
}

fn plain(word: &Word) -> Option<&str> {
    match word.as_slice() {
        [Part::Text(text)] => Some(text),
        _ => None,
    }
}

fn known_words(words: &[Word]) -> bool {
    let Some(name) = words.first().and_then(plain) else {
        return false;
    };
    let first = words.get(1).and_then(plain);
    let slashed = |p: &Part| matches!(p, Part::Text(text) if text.contains('\\'));
    match name {
        "printf" => first.is_some_and(|f| {
            !f.starts_with('-') && !f.replace("%s", "").contains('%') && escaped(f).is_some()
        }),
        "echo" => {
            !first.is_some_and(|f| f.starts_with('-')) && !words[1..].iter().flatten().any(slashed)
        }
        name => {
            let args = words[1..].iter().map(|w| plain(w).map(str::to_owned));
            let args: Option<Vec<String>> = args.collect();
            args.is_some_and(|args| known(name, &args))
        }
    }
}

/// Whether [`one`] can run the program `name` with `args`.
pub fn known(name: &str, args: &[String]) -> bool {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let digits = |n: &str| n.chars().all(|c| c.is_ascii_digit());
    match (name, words.as_slice()) {
        (":" | "true" | "false" | "cat" | "echo", [])
        | ("stty", ["size" | "-echo"] | ["raw", "-echo"]) => true,
        ("sleep", [n]) => digits(&n.replacen('.', "", 1)) && n.parse::<f64>().is_ok(),
        ("exit", [n]) => digits(n) && n.parse::<u8>().is_ok(),
        ("seq", [n]) => digits(n) && n.parse::<NonZeroU16>().is_ok(),
        ("read", [name]) => name.chars().all(|c| c.is_ascii_alphabetic() || c == '_'),
        ("exec", [name @ ("cat" | "sleep"), ..]) => known(name, &args[1..]),
        ("touch", [file]) => !file.starts_with('-'),
        ("echo", [first, ..]) => !first.starts_with('-') && args.iter().all(|a| !a.contains('\\')),
        _ => false,
    }
}

fn commands(lexer: &mut Lexer<'_>, ends: Option<&str>) -> Option<Vec<Command>> {
    let mut all = Vec::new();
    loop {
        if ends.is_none() && lexer.0.peek().is_none() {
            return Some(all);
        }
        let mut command = lexer.command()?;
        let Command::Simple(words, into) = &mut command else {
            return None;
        };
        let name = words.first().and_then(plain).map(str::to_owned);
        match (name.as_deref(), ends) {
            (None, _) if words.is_empty() && into.is_none() && lexer.0.peek().is_some() => {}
            (None, _) => return None,
            (done, Some(_)) if done == ends => {
                return (words.len() == 1 && into.is_none()).then_some(all);
            }
            (Some("while"), _) if into.is_none() => {
                let test = words.split_off(1);
                let Command::Simple(mut first, to) = lexer.command()? else {
                    return None;
                };
                let does = !first.is_empty() && plain(&first.remove(0)) == Some("do");
                let (true, true) = (does && known_words(&test), known_words(&first)) else {
                    return None;
                };
                let mut body = vec![Command::Simple(first, to)];
                body.extend(commands(lexer, Some("done"))?);
                all.push(Command::While(test, body));
            }
            (Some(name), _) if KNOWN.contains(&name) && known_words(words) => all.push(command),
            _ => return None,
        }
    }
}

fn parsed(args: &[String]) -> Option<Vec<Command>> {
    match args {
        [c, script] if c == "-c" => commands(&mut Lexer(script.chars().peekable()), None),
        _ => None,
    }
}

/// Whether [`sh`] can run these arguments; only the real one can run any other.
pub fn reads(args: &[String]) -> bool {
    parsed(args).is_some()
}

struct Exit(i32);

struct Shell<'a> {
    run: &'a Run,
    line: File,
    cwd: PathBuf,
    vars: BTreeMap<String, String>,
    unread: Vec<u8>,
}

fn escaped(format: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.extend(c.to_string().bytes());
            continue;
        }
        match chars.next() {
            Some('n') => out.push(b'\n'),
            Some('r') => out.push(b'\r'),
            Some('t') => out.push(b'\t'),
            Some(first @ '0'..='7') => {
                let mut octal = first.to_string();
                while let Some(c) = chars.next_if(|c| octal.len() < 3 && c.is_digit(8)) {
                    octal.push(c);
                }
                out.push(u8::from_str_radix(&octal, 8).ok()?);
            }
            Some('\\') => out.push(b'\\'),
            _ => return None,
        }
    }
    Some(out)
}

fn printed(args: &[String]) -> Vec<u8> {
    let (format, mut rest) = (&args[0], args[1..].iter().peekable());
    let mut out = Vec::new();
    loop {
        for (n, part) in format.split("%s").enumerate() {
            if n > 0 {
                out.extend(rest.next().map(String::as_bytes).unwrap_or_default());
            }
            out.extend(escaped(part).unwrap_or_default());
        }
        if rest.peek().is_none() || !format.contains("%s") {
            return out;
        }
    }
}

fn set_tty(line: &File, raw: bool) -> i32 {
    let Ok(mut termios) = tcgetattr(line) else {
        return 1;
    };
    if raw {
        termios.make_raw();
    }
    termios.local_modes -= LocalModes::ECHO;
    i32::from(tcsetattr(line, OptionalActions::Now, &termios).is_err())
}

impl Shell<'_> {
    fn waits(&self, seconds: &str) -> Result<i32, Exit> {
        let within = Duration::try_from_secs_f64(seconds.parse().unwrap_or(0.0));
        match self.run.wait(None, within.unwrap_or(FOREVER)) {
            Woke::End => Err(Exit(1)),
            Woke::Input | Woke::Late => Ok(0),
        }
    }

    fn fills(&mut self) -> Result<bool, Exit> {
        if self.run.wait(Some(self.line.as_fd()), FOREVER) == Woke::End && self.run.killed.get() {
            return Err(Exit(1));
        }
        let mut bytes = [0; 8192];
        let n = (&self.line).read(&mut bytes).unwrap_or(0);
        self.unread.extend(&bytes[..n]);
        Ok(n > 0)
    }

    fn reads(&mut self, name: &str) -> Result<i32, Exit> {
        loop {
            if let Some(end) = self.unread.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.unread.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line[..end]).trim().to_owned();
                self.vars.insert(name.to_owned(), line);
                return Ok(0);
            }
            if !self.fills()? {
                return Ok(1);
            }
        }
    }

    fn text(&self, word: &Word) -> String {
        let part = |part: &Part| match part {
            Part::Text(text) => text.clone(),
            Part::Var(name) => (self.vars.get(name).cloned())
                .or_else(|| var(name))
                .unwrap_or_default(),
        };
        word.iter().map(part).collect()
    }

    fn cats(&mut self, out: &mut dyn Write) -> Result<i32, Exit> {
        loop {
            out.write_all(&std::mem::take(&mut self.unread)).ok();
            if !self.fills()? {
                return Ok(0);
            }
        }
    }

    fn runs(&mut self, args: &[String], out: &mut dyn Write) -> Result<i32, Exit> {
        let rest = &args[1..];
        let wrote = |ran: std::io::Result<()>| Ok(i32::from(ran.is_err()));
        match args[0].as_str() {
            "exec" => Err(Exit(self.runs(rest, out)?)),
            "exit" => Err(Exit(rest[0].parse().unwrap_or(2))),
            "false" => Ok(1),
            "cat" => self.cats(out),
            "sleep" => self.waits(&rest[0]),
            "read" => self.reads(&rest[0]),
            "echo" => wrote(out.write_all(format!("{}\n", rest.join(" ")).as_bytes())),
            "printf" => wrote(out.write_all(&printed(rest))),
            "seq" => {
                let last = rest[0].parse().unwrap_or(0);
                wrote((1..=last).try_for_each(|n: u16| writeln!(out, "{n}")))
            }
            "touch" => {
                let mut file = File::options();
                file.append(true).create(true);
                wrote(file.open(self.cwd.join(&rest[0])).map(|_| ()))
            }
            "stty" if rest[0] == "size" => match tcgetwinsize(&self.line) {
                Ok(size) => wrote(writeln!(out, "{} {}", size.ws_row, size.ws_col)),
                Err(_) => Ok(1),
            },
            "stty" => Ok(set_tty(&self.line, rest[0] == "raw")),
            _ => Ok(0),
        }
    }

    fn simple(&mut self, words: &[Word], into: Option<&Into>, last: bool) -> Result<i32, Exit> {
        if self.run.wait(None, Duration::ZERO) == Woke::End {
            return Err(Exit(1));
        }
        let args: Vec<String> = words.iter().map(|w| self.text(w)).collect();
        if args[0] == "sleep" && !last {
            let (_line, theirs) = UnixStream::pair().map_err(|_| Exit(1))?;
            let child = over("sleep", &args[1..], theirs.into(), None);
            let mut child = child.map_err(|_| Exit(1))?;
            let slept = self.waits(&args[1]);
            child.kill();
            return slept;
        }
        let Some(Into(file, after)) = into else {
            let mut line = self.line.try_clone().map_err(|_| Exit(1))?;
            return self.runs(&args, &mut line);
        };
        let file = self.cwd.join(self.text(file));
        let mut to = File::options();
        to.create(true).append(*after).truncate(!after).write(true);
        let mut to = to.open(file).map_err(|_| Exit(1))?;
        self.runs(&args, &mut to)
    }

    fn all(&mut self, script: &[Command], last: bool) -> Result<i32, Exit> {
        let mut code = 0;
        for (n, command) in script.iter().enumerate() {
            code = match command {
                Command::Simple(words, into) => {
                    let last = last && n + 1 == script.len();
                    self.simple(words, into.as_ref(), last)?
                }
                Command::While(test, does) => {
                    while self.simple(test, None, false)? == 0 {
                        self.all(does, false)?;
                    }
                    0
                }
            };
        }
        Ok(code)
    }
}

fn does(run: &Run, script: &[Command]) -> i32 {
    let mut shell = Shell {
        run,
        line: File::from(OwnedFd::from(run.line.try_clone().expect("its line"))),
        cwd: shed_host::host::cwd().unwrap_or_else(|_| Path::new("/").to_owned()),
        vars: BTreeMap::new(),
        unread: Vec::new(),
    };
    shell.all(script, true).unwrap_or_else(|Exit(code)| code)
}

/// `sh -c` of a script it [`reads`].
pub fn sh(run: &Run) -> i32 {
    does(run, &parsed(&run.args).expect("a script it takes"))
}

/// The program `name` by itself.
pub fn one(name: &str, run: &Run) -> i32 {
    let words = std::iter::once(name).chain(run.args.iter().map(String::as_str));
    let words = words.map(|w| vec![Part::Text(w.to_owned())]).collect();
    does(run, &[Command::Simple(words, None)])
}
