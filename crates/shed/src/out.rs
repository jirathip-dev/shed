use std::fmt::Display;

#[expect(clippy::print_stdout, reason = "the CLI's one stdout writer")]
pub fn text(s: impl Display) {
    print!("{s}");
}

pub fn line(s: impl Display) {
    text(format_args!("{s}\n"));
}

#[expect(clippy::print_stderr, reason = "the CLI's one stderr writer")]
pub fn err(s: impl Display) {
    eprintln!("{s}");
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
    use std::io::Write as _;
    if json {
        line(serde_json::to_string(value)?);
        return Ok(());
    }
    std::io::stdout().write_all(stdout)?;
    std::io::stdout().flush()?;
    std::io::stderr().write_all(stderr)?;
    Ok(())
}

const BANNER: &str = concat!(
    "\x1b[1m =(o)\x1b[0m\n",
    "\x1b[36m _/\x1b[1m_)\x1b[0m\x1b[36m\\_\x1b[0m     \x1b[1mshed\x1b[0m\n",
    "\x1b[36m/______\\\x1b[0m    \x1b[2ma shed out back for your agents\x1b[0m\n",
    "\x1b[33m | \x1b[1;34m[]\x1b[0m\x1b[33m | |\x1b[0m\n",
    "\x1b[33m |____|_|\x1b[0m\n",
);

pub fn banner() {
    use std::io::IsTerminal as _;
    let no_color = shed_server::config::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if std::io::stdout().is_terminal() && !no_color {
        text(BANNER);
    }
}
