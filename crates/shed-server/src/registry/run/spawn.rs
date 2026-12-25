use super::env::Env;
use crate::lane::launch;
use crate::lane::order::{Driver, Order};
use crate::registry::{Registry, load};
use shed_core::{History, Size, Terminal};
use shed_proto::{ErrorCode, RpcError, RunParams};
use std::fs;
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub(in crate::registry) fn size(rows: Option<u16>, cols: Option<u16>) -> Size {
    let (r, c) = crate::config::default_size();
    Size {
        rows: rows.unwrap_or(r),
        cols: cols.unwrap_or(c),
    }
}

pub(in crate::registry) fn spawn(
    size: Size,
    cmd: &[String],
    cwd: &Path,
    idle_after: Option<u64>,
    history: &History,
    env: &[(String, String)],
    order: Option<&Order>,
) -> Result<Terminal, shed_core::Error> {
    let env = env.iter().map(|(k, v)| (k, v));
    let pair = order.map(|_| UnixStream::pair());
    let (ours, theirs) = pair.transpose()?.unzip();
    let term = Terminal::spawn_with(cmd, cwd, env, size, history, theirs.map(Into::into))?;
    if let (Some(ours), Some(order)) = (ours, order) {
        let master = term.master()?;
        let mut mode = rustix::termios::tcgetattr(&master).map_err(std::io::Error::from)?;
        mode.make_raw();
        rustix::termios::tcsetattr(&master, rustix::termios::OptionalActions::Now, &mode)
            .map_err(std::io::Error::from)?;
        order.hand(&ours, master.as_fd())?;
    }
    term.set_idle_after(idle_after.map(Duration::from_secs));
    Ok(term)
}

fn command(cmd: &[String], unset: &[String], mem_max_mb: Option<u64>) -> Vec<String> {
    let gone = unset.iter().flat_map(|v| ["-u".to_owned(), v.clone()]);
    let env = (!unset.is_empty()).then(|| "env".to_owned());
    let cmd: Vec<_> = env
        .into_iter()
        .chain(gone)
        .chain(cmd.iter().cloned())
        .collect();
    let scoped = mem_max_mb.filter(|_| crate::limit::scoped());
    scoped.map_or_else(|| cmd.clone(), |mb| crate::limit::in_scope(&cmd, mb))
}

pub(super) fn history(state: &Path, name: &str, redacted: bool) -> History {
    let mut history = load::history(state, name);
    if let Some(log) = &history.log {
        fs::remove_file(log).ok();
    }
    if redacted {
        history.log = None;
    }
    history
}

pub(super) fn start(
    p: &RunParams,
    name: &str,
    history: &History,
    env: &Env,
    order: Option<&Order>,
    mem_max_mb: Option<u64>,
) -> Result<Terminal, RpcError> {
    let cmd = command(&p.cmd, &env.unset, mem_max_mb);
    spawn(
        size(p.rows, p.cols),
        &cmd,
        &p.cwd,
        p.idle_after,
        history,
        &env.vars,
        order,
    )
    .map_err(|e| RpcError::new(ErrorCode::SpawnFailed, format!("{name}: {e}")))
}

impl Registry {
    pub(super) fn order(
        &self,
        p: &RunParams,
        driver: Driver,
        (auto, wrap): (bool, Vec<String>),
        source: &str,
    ) -> Order {
        Order {
            run: launch::sent(p),
            history: None,
            socket: self.socket.clone(),
            state: self.path.clone(),
            providers: self.providers.clone(),
            driver,
            auto,
            wrap,
            source: Some(source.to_owned()),
            cloud: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn bug_844_first_prompt_arrives_before_bridge_setup()
    -> Result<(), Box<dyn std::error::Error>> {
        let seed: toml::Table = toml::from_str(include_str!("../../../tests/seeds/bug-844.toml"))?;
        for bytes in seed["prompt_bytes"].as_array().ok_or("a list")? {
            arrives_whole(usize::try_from(bytes.as_integer().ok_or("a count")?)?).await?;
        }
        Ok(())
    }

    async fn arrives_whole(bytes: usize) -> Result<(), Box<dyn std::error::Error>> {
        let cmd = [
            "sh",
            "-c",
            r#"IFS= read -r frame && printf 'received %s' "${#frame}" && exec cat"#,
        ]
        .map(String::from);
        let term = spawn(
            size(None, None),
            &cmd,
            Path::new("/"),
            None,
            &History::default(),
            &[],
            Some(&Order::default()),
        )?;
        let frame = shed_proto::frame(&shed_proto::Input::Prompt("x".repeat(bytes)));
        let expected = format!("received {}", frame.len() - 1);
        let wrote = term.write(frame.as_bytes());
        assert!(
            matches!(wrote, Ok(()) | Err(shed_core::Error::Stuck)),
            "a prompt not taken yet stays queued, got {wrote:?}"
        );
        let deadline = shed_core::clock::now() + shed_core::clock::PATIENCE;
        let wake = term
            .wait_until(|t| t.screen().contains(&expected), Some(deadline))
            .await;
        assert!(
            matches!(wake, Ok(shed_core::Wake::Matched)),
            "expected {expected}, got {wake:?}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn ordinary_terminals_keep_line_editing() -> Result<(), Box<dyn std::error::Error>> {
        let term = spawn(
            size(None, None),
            &["cat".into()],
            Path::new("/"),
            None,
            &History::default(),
            &[],
            None,
        )?;
        let mode = rustix::termios::tcgetattr(term.master()?)?;
        assert!(
            mode.local_modes
                .contains(rustix::termios::LocalModes::ICANON)
        );
        Ok(())
    }
}
