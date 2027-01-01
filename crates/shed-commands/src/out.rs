use std::cell::RefCell;
use std::fmt::Display;
use std::io::{self, BufRead, Cursor, IsTerminal as _, Write as _};

struct Caught {
    stdin: Cursor<Vec<u8>>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

thread_local!(static CAUGHT: RefCell<Option<Caught>> = const { RefCell::new(None) });

fn catch<T>(f: impl FnOnce(&mut Caught) -> T) -> Option<T> {
    CAUGHT.with(|c| c.borrow_mut().as_mut().map(f))
}

pub fn caught<T>(stdin: Vec<u8>, f: impl FnOnce() -> T) -> (T, Vec<u8>, Vec<u8>) {
    let fresh = Caught {
        stdin: Cursor::new(stdin),
        stdout: Vec::new(),
        stderr: Vec::new(),
    };
    let outer = CAUGHT.with(|c| c.replace(Some(fresh)));
    let done = f();
    let said = CAUGHT.with(|c| c.replace(outer));
    let (stdout, stderr) = said.map(|s| (s.stdout, s.stderr)).unwrap_or_default();
    (done, stdout, stderr)
}

pub fn stdin() -> Box<dyn BufRead> {
    match catch(|c| std::mem::take(&mut c.stdin)) {
        Some(given) => Box::new(given),
        None => Box::new(io::stdin().lock()),
    }
}

pub fn is_terminal() -> bool {
    catch(|_| ()).is_none() && io::stdout().is_terminal()
}

pub fn bytes(bytes: &[u8]) -> io::Result<()> {
    if catch(|c| c.stdout.extend_from_slice(bytes)).is_some() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

fn err_bytes(bytes: &[u8]) -> io::Result<()> {
    if catch(|c| c.stderr.extend_from_slice(bytes)).is_some() {
        return Ok(());
    }
    io::stderr().write_all(bytes)
}

#[expect(clippy::print_stdout, reason = "the CLI's one stdout writer")]
pub fn text(s: impl Display) {
    if catch(|c| write!(c.stdout, "{s}")).is_none() {
        print!("{s}");
    }
}

pub fn line(s: impl Display) {
    text(format_args!("{s}\n"));
}

#[expect(clippy::print_stderr, reason = "the CLI's one stderr writer")]
pub fn err_text(s: impl Display) {
    if catch(|c| write!(c.stderr, "{s}")).is_none() {
        eprint!("{s}");
    }
}

pub fn err(s: impl Display) {
    err_text(format_args!("{s}\n"));
}

pub fn print<T: serde::Serialize>(
    json: bool,
    value: &T,
    text: impl FnOnce() -> String,
) -> anyhow::Result<()> {
    if json {
        line(serde_json::to_string(value)?);
    } else {
        self::text(text());
    }
    Ok(())
}

pub fn raw<T: serde::Serialize>(
    json: bool,
    value: &T,
    stdout: &[u8],
    stderr: &[u8],
) -> anyhow::Result<()> {
    if json {
        line(serde_json::to_string(value)?);
        return Ok(());
    }
    bytes(stdout)?;
    Ok(err_bytes(stderr)?)
}

const BANNER: &str = concat!(
    "\x1b[1m =(o)\x1b[0m\n",
    "\x1b[36m _/\x1b[1m_)\x1b[0m\x1b[36m\\_\x1b[0m     \x1b[1mshed\x1b[0m\n",
    "\x1b[36m/______\\\x1b[0m    \x1b[2ma shed out back for your agents\x1b[0m\n",
    "\x1b[33m | \x1b[1;34m[]\x1b[0m\x1b[33m | |\x1b[0m\n",
    "\x1b[33m |____|_|\x1b[0m\n",
);

pub fn banner() {
    let no_color = shed_host::config::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if is_terminal() && !no_color {
        text(BANNER);
    }
}

pub fn age(secs: u64) -> String {
    match secs {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}m", s / 60),
        s @ 3600..86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}
