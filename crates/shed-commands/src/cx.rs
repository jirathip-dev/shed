use std::fmt;
use std::io::{self, BufRead as _, Read as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context as _, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use shed_client::{Calls as _, Conn, Shed};
use shed_host::Paths;
use shed_host::machines::{self, Machine};
use shed_host::proto::TerminalInfo;
use shed_host::proto::flow::Link;

use crate::{out, service};

pub enum On {
    No,
    Ssh,
    Link,
}

#[derive(Debug)]
pub struct Exit(pub u8);

impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "exit code {}", self.0)
    }
}

pub fn exit(code: i32) -> anyhow::Result<()> {
    match u8::try_from(code).unwrap_or(1) {
        0 => Ok(()),
        code => Err(anyhow::Error::msg(Exit(code))),
    }
}

/// The `shed serve` an invocation asks for.
#[derive(Debug, Clone, Copy)]
pub struct Serving<'a> {
    /// Where it keeps its state and its socket.
    pub paths: &'a Paths,
    /// `--dir`.
    pub dir: Option<&'a Path>,
    /// `--sample`, seconds.
    pub sample: f64,
    /// `--sample`.
    pub every: Duration,
    /// Whether it takes over from the server on its stdin.
    pub inherit: bool,
}

/// `shed serve` itself, from the crate that links the server, so the commands build without it.
#[derive(Debug, Clone, Copy)]
pub struct Serve {
    /// Serves until it is told to stop.
    pub run: fn(&Serving<'_>) -> anyhow::Result<()>,
    /// Whether this binary can take over the server of these paths, as the line that server reads.
    pub preflight: fn(&Paths) -> anyhow::Result<String>,
}

pub struct Cx<'a> {
    pub paths: &'a Paths,
    pub dir: Option<&'a Path>,
    pub json: bool,
    pub server: Server<'a>,
    pub serve: Serve,
}

impl Cx<'_> {
    pub fn print<T: Serialize>(
        &self,
        value: &T,
        text: impl FnOnce() -> String,
    ) -> anyhow::Result<()> {
        out::print(self.json, value, text)
    }

    pub fn done(&self) -> anyhow::Result<()> {
        self.print(&json!({}), String::new)
    }

    pub fn acp(&self, name: &str) -> anyhow::Result<(Conn, TerminalInfo)> {
        let client = self.server.connect(None)?;
        let info = client.get(name)?;
        if info.acp.is_none() {
            bail!("{name} is not an ACP terminal (shed run --acp)");
        }
        Ok((client, info))
    }

    pub fn to_acp(
        &self,
        name: &str,
        input: impl FnOnce(&Conn) -> Result<(), shed_client::Error>,
    ) -> anyhow::Result<()> {
        let (client, _) = self.acp(name)?;
        input(&client)?;
        self.done()
    }
}

pub struct Server<'a> {
    pub paths: &'a Paths,
    dir: Option<&'a Path>,
    pub on: Option<Machine>,
    pub linked: bool,
}

impl Server<'_> {
    pub fn new<'a>(
        paths: &'a Paths,
        dir: Option<&'a Path>,
        on: Option<String>,
        reach: &On,
    ) -> anyhow::Result<Server<'a>> {
        if matches!(reach, On::No) && on.is_some() {
            bail!(
                "--on takes the terminal commands (run, ls, read, …), not hello, serve, connect, machine, install or doctor"
            );
        }
        let on = on
            .map(|name| machines::find(&paths.config, &name))
            .transpose()?;
        let up = |m: &Machine| {
            let list = Shed::at(&paths.socket).machines().unwrap_or_default();
            list.into_iter().any(|info| {
                info.name == m.name
                    && info
                        .link
                        .is_some_and(|l| matches!(l.flow.state, Link::Up | Link::Slow))
            })
        };
        let linked = matches!(reach, On::Link) && on.as_ref().is_some_and(up);
        Ok(Server {
            paths,
            dir,
            on,
            linked,
        })
    }

    pub fn name(&self, name: String) -> String {
        match &self.on {
            Some(m) if self.linked => format!("{}/{name}", m.name),
            _ => name,
        }
    }

    pub fn machine(&self) -> Option<String> {
        let on = self.on.as_ref().filter(|_| self.linked);
        on.map(|m| m.name.clone())
    }

    pub fn resolve(&self, path: PathBuf) -> anyhow::Result<PathBuf> {
        match &self.on {
            None => Ok(shed_host::host::cwd()
                .context("current directory")?
                .join(path)),
            Some(_) if path.is_absolute() => Ok(path),
            Some(m) => bail!(
                "with --on, pass {} as an absolute path on {}",
                path.display(),
                m.name
            ),
        }
    }

    pub fn connect(&self, autostart: Option<bool>) -> anyhow::Result<Conn> {
        self.connect_within(autostart, None)
    }

    pub fn connect_within(
        &self,
        autostart: Option<bool>,
        deadline: Option<Duration>,
    ) -> anyhow::Result<Conn> {
        match &self.on {
            Some(machine) if !self.linked => {
                let control = self.paths.socket.parent().unwrap_or(Path::new("."));
                Ok(machines::connect(
                    machine,
                    control,
                    autostart == Some(true),
                )?)
            }
            _ => connect(self.paths, self.dir, autostart, deadline),
        }
    }

    pub fn again<T>(
        &self,
        mut call: impl FnMut(&Conn) -> Result<T, shed_client::Error>,
    ) -> anyhow::Result<T> {
        let mut client = self.connect(None)?;
        for _ in 0..100 {
            match call(&client) {
                Err(shed_client::Error::Bad(_) | shed_client::Error::Io { .. }) => {
                    shed_host::clock::sleep(Duration::from_millis(100));
                    client = self.connect(None).unwrap_or(client);
                }
                done => return Ok(done?),
            }
        }
        Ok(call(&client)?)
    }
}

pub fn stdin_bytes() -> anyhow::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    out::stdin().read_to_end(&mut bytes).context("stdin")?;
    Ok(bytes)
}

pub fn json_file<T: DeserializeOwned>(file: &Path, what: &str) -> anyhow::Result<T> {
    serde_json::from_slice(&std::fs::read(file)?)
        .with_context(|| format!("{}: not {what}", file.display()))
}

pub fn terminal(given: Option<String>) -> anyhow::Result<String> {
    given
        .or_else(|| shed_host::config::var("SHED"))
        .context("no terminal given and $SHED is unset (it is set inside a terminal)")
}

pub fn connect(
    paths: &Paths,
    dir: Option<&Path>,
    autostart: Option<bool>,
    deadline: Option<Duration>,
) -> anyhow::Result<Conn> {
    let dial = || {
        let stream = UnixStream::connect(&paths.socket)?;
        stream.set_read_timeout(deadline)?;
        Ok::<_, io::Error>(stream)
    };
    match dial() {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            if autostart == Some(true) {
                let started = start_server(paths, dir);
                for _ in 0..50 {
                    if let Ok(stream) = dial()
                        && let Ok(client) = Conn::over(stream)
                    {
                        return Ok(client);
                    }
                    shed_host::clock::sleep(Duration::from_millis(100));
                }
                started?;
                return Ok(Conn::over(dial()?)?);
            }
            let hint = if autostart.is_some() {
                " (or pass --autostart)"
            } else {
                ""
            };
            bail!(
                "no shed server on {}; start one with `shed serve --detach`{hint}",
                paths.socket.display()
            )
        }
        stream => Ok(Conn::over(stream?)?),
    }
}

fn start_server(paths: &Paths, dir: Option<&Path>) -> anyhow::Result<()> {
    if dir.is_some() || !service::start_job()? {
        return serve_detached(paths, dir, None);
    }
    Ok(())
}

/// The arguments of the `shed serve` that serves `dir`.
#[must_use]
pub fn serve_args(dir: Option<&Path>, sample: Option<f64>) -> Vec<std::ffi::OsString> {
    let mut args = vec!["serve".into()];
    if let Some(dir) = dir {
        args.extend(["--dir".into(), dir.into()]);
    }
    if let Some(sample) = sample {
        args.extend(["--sample".into(), sample.to_string().into()]);
    }
    args
}

pub fn serve_detached(
    paths: &Paths,
    dir: Option<&Path>,
    sample: Option<f64>,
) -> anyhow::Result<()> {
    if UnixStream::connect(&paths.socket).is_ok() {
        bail!("a shed server already runs on {}", paths.socket.display());
    }
    let args = serve_args(dir, sample);
    let mut child = shed_host::runner::detached(&shed_host::host::exe()?, args)
        .context("starting shed serve")?;
    let stdout = child.stdout.take().context("shed serve stdout")?;
    let (tx, rx) = mpsc::channel();
    shed_host::host::spawn(move || {
        let mut line = String::new();
        io::BufReader::new(stdout).read_line(&mut line).ok();
        tx.send(line).ok();
    });
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(line) => match line.trim_end().strip_prefix("shed ready ") {
            Some(ready) => out::err(format_args!(
                "shed: server {} started",
                ready.replacen(") ", ") on ", 1)
            )),
            None => bail!("shed serve exited ({}) before it was ready", child.wait()?),
        },
        Err(_) => bail!("shed serve was not ready within 10 s (still running, its stdout silent)"),
    }
    Ok(())
}
