use super::{Entry, Registry, load::history, warm::recipe};
use crate::drivers::launch;
use crate::lane::order::Order;
use crate::sandbox::{self, Own, Wrap};
use shed_accounts::Store;
use shed_accounts::choice::{self, Choice};
use shed_accounts::env::Injected;
use shed_core::{History, Size, Terminal};
use shed_proto::Sandbox;
use shed_proto::{ErrorCode, EventKind, RpcError, RunParams, SOURCE, State, TerminalInfo};
use std::fs;
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub(super) fn size(rows: Option<u16>, cols: Option<u16>) -> Size {
    let (r, c) = crate::config::default_size();
    Size {
        rows: rows.unwrap_or(r),
        cols: cols.unwrap_or(c),
    }
}

pub(super) fn spawn(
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
        order.hand(&ours, term.master()?.as_fd())?;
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

fn checked(p: &RunParams) -> Result<(), RpcError> {
    let bad = |what: &str| RpcError::new(ErrorCode::InvalidParams, what);
    if p.cmd.is_empty() {
        return Err(bad("empty cmd"));
    }
    if !p.cwd.is_absolute() {
        return Err(bad("cwd must be absolute"));
    }
    if p.rows == Some(0) || p.cols == Some(0) || p.mem_max_mb == Some(0) {
        return Err(bad("rows, cols and mem_max_mb must be at least 1"));
    }
    if p.labels.keys().any(|k| k.is_empty() || k.contains('=')) {
        return Err(bad("label keys must be non-empty and have no '='"));
    }
    crate::drivers::acp::mcp_servers(&p.mcp_servers).map_err(|e| bad(&e))?;
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Registry {
    pub(crate) fn runs(&self, id: &str, account: &str) -> u32 {
        let on = |e: &&Entry| {
            let info = &e.info;
            info.state == State::Running
                && info.acp.as_deref() == Some(id)
                && info.account.as_deref() == Some(account)
        };
        u32::try_from(self.entries.values().filter(on).count()).unwrap_or(u32::MAX)
    }

    fn account(&self, p: &mut RunParams) -> Result<(Option<Injected>, bool), RpcError> {
        let Some(asked) = p.account.clone() else {
            return Ok((None, false));
        };
        let id = p
            .acp
            .as_deref()
            .ok_or_else(|| RpcError::new(ErrorCode::InvalidParams, "account needs acp"))?;
        let catalog = crate::providers::Catalog::load(&self.providers).0;
        let why = format!("{id} has no provider record");
        let provider = catalog
            .by_id(id)
            .ok_or_else(|| RpcError::new(ErrorCode::NoAccount, why))?;
        let store = Store::beside(&self.path);
        let (name, auto) = match Choice::from(asked.as_str()) {
            Choice::Named(name) => (name, false),
            Choice::Auto => {
                let mut all = store.ls(provider);
                for a in &mut all {
                    a.runs = self.runs(&provider.id, &a.name);
                }
                let name = choice::pick(&all, None, shed_core::clock::unix_now())?;
                p.account = Some(name.clone());
                (name, true)
            }
        };
        let injected = Injected::for_run(&store, provider, &name, &p.env)?;
        Ok((Some(injected), auto))
    }

    pub(crate) fn run(&mut self, p: RunParams, source: &str) -> Result<TerminalInfo, RpcError> {
        self.start(p, source, false)
    }

    pub(crate) fn run_redacted(
        &mut self,
        p: RunParams,
        source: &str,
    ) -> Result<TerminalInfo, RpcError> {
        self.start(p, source, true)
    }

    fn new_name(&self, name: Option<String>) -> Result<String, RpcError> {
        match name {
            Some(name) if !valid_name(&name) => Err(RpcError::new(
                ErrorCode::InvalidParams,
                "name must match [A-Za-z0-9._-]+",
            )),
            Some(name) if self.entries.contains_key(&name) => {
                Err(RpcError::new(ErrorCode::NameTaken, name))
            }
            Some(name) => Ok(name),
            None => Ok((1..=self.entries.len() + 1)
                .map(|n| format!("t{n}"))
                .find(|n| !self.entries.contains_key(n))
                .unwrap_or_default()),
        }
    }

    fn start(
        &mut self,
        mut p: RunParams,
        source: &str,
        redacted: bool,
    ) -> Result<TerminalInfo, RpcError> {
        let bad = |what: &str| RpcError::new(ErrorCode::InvalidParams, what);
        if p.warm
            && (p.acp.is_none() || p.resume.is_some() || !p.env.is_empty() || p.sandbox.is_some())
        {
            return Err(bad("warm needs acp and takes no resume, env or sandbox"));
        }
        if p.acp.is_none() && (p.model.is_some() || p.effort.is_some()) {
            return Err(bad("model and effort need acp"));
        }
        let (account, auto) = self.account(&mut p)?;
        let recipe = p.warm.then(|| recipe(&p));
        let lane = |p: &mut RunParams| launch::lane(p, &self.path, &self.providers);
        let driver = p.acp.is_some().then(|| lane(&mut p)).transpose()?;
        checked(&p)?;
        p.labels.remove(SOURCE);
        if let Some(parent) = &mut p.parent {
            parent.name = self.named(&parent.name);
        }
        if let Some(parent) = p.parent.as_ref().map(|p| &p.name) {
            let gone = |_| {
                RpcError::new(
                    ErrorCode::NoSuchTerminal,
                    format!("parent {parent} is not running"),
                )
            };
            self.live(parent).map_err(gone)?;
        }
        let name = self.new_name(p.name.take())?;
        if let Some(spare) = recipe.and_then(|r| self.spares().find(|e| e.ready(&r))) {
            let spare = spare.info.name.clone();
            return self.take(&spare, name, p.labels, p.parent, source);
        }
        let mut history = history(&self.path, &name);
        if let Some(log) = &history.log {
            fs::remove_file(log).ok();
        }
        if redacted {
            history.log = None;
        }
        let mut vars: Vec<_> = p.env.clone().into_iter().collect();
        vars.push(("SHED".to_owned(), name.clone()));
        let Injected { set, unset } = account.unwrap_or_default();
        vars.extend(set);
        let cleared = self.clear_stale_lock(p.acp.as_deref(), &vars);
        let (sandboxed, wrap) = self.wrapped(&name, &mut p, &mut vars)?;
        let order = driver.map(|driver| Order {
            run: launch::sent(&p),
            socket: self.socket.clone(),
            state: self.path.clone(),
            providers: self.providers.clone(),
            driver,
            auto,
            wrap,
            source: Some(source.to_owned()),
        });
        let mem_max_mb = p.mem_max_mb.or_else(crate::config::mem_max);
        let cmd = command(&p.cmd, &unset, mem_max_mb);
        let term = spawn(
            size(p.rows, p.cols),
            &cmd,
            &p.cwd,
            p.idle_after,
            &history,
            &vars,
            order.as_ref(),
        )
        .map_err(|e| RpcError::new(ErrorCode::SpawnFailed, format!("{name}: {e}")))?;
        let info = TerminalInfo {
            name: name.clone(),
            labels: p.labels,
            cwd: p.cwd,
            cmd: p.cmd,
            keep: p.keep,
            state: State::Running,
            exit: None,
            pid: Some(term.pid()),
            reported: None,
            records: Vec::new(),
            idle_after: p.idle_after,
            resources: None,
            acp: p.acp,
            session: None,
            parent: p.parent,
            mem_max_mb,
            redacted,
            auto,
            account: p.account,
            sandboxed,
            source: Some(source.to_owned()),
        };
        self.started(info.clone(), term);
        if let Some(cleared) = cleared {
            self.events.emit(&info, cleared);
        }
        Ok(self.saved(info))
    }

    fn wrapped(
        &self,
        name: &str,
        p: &mut RunParams,
        vars: &mut Vec<(String, String)>,
    ) -> Result<(bool, Vec<String>), RpcError> {
        let Some(sandbox) = &p.sandbox else {
            return Ok((false, Vec::new()));
        };
        if p.keep {
            return Err(RpcError::new(
                ErrorCode::InvalidParams,
                "sandbox takes no keep",
            ));
        }
        let wrap = self.sandbox(name, sandbox, p.acp.as_ref(), vars)?;
        vars.extend(wrap.env.iter().cloned());
        if p.acp.is_some() {
            return Ok((true, wrap.prefix));
        }
        p.cmd = wrap.around(&p.cmd);
        Ok((true, Vec::new()))
    }

    fn clear_stale_lock(&self, acp: Option<&str>, vars: &[(String, String)]) -> Option<EventKind> {
        let catalog = crate::providers::Catalog::load(&self.providers).0;
        let record = catalog.by_id(acp?)?;
        let folder = crate::providers::config_folder(record, vars)?;
        crate::stale_lock::clear(record, &folder)
    }

    pub(crate) fn sandbox(
        &self,
        name: &str,
        sandbox: &Sandbox,
        acp: Option<&String>,
        vars: &[(String, String)],
    ) -> Result<Wrap, RpcError> {
        let catalog = crate::providers::Catalog::load(&self.providers).0;
        let record = acp.and_then(|id| catalog.by_id(id));
        let config = record.and_then(|r| crate::providers::config_folder(r, vars));
        let own = Own {
            state: &self.path,
            providers: &self.providers,
            socket: &self.socket,
        };
        let needs = record.and_then(|r| r.sandbox.as_deref());
        let mut sandbox = sandbox.clone();
        let adapter = acp.map(|id| self.path.with_file_name("agents").join(id));
        sandbox.read.extend(adapter);
        sandbox::prepare(&own, name, &sandbox, (needs, config.as_deref()))
    }

    fn started(&mut self, info: TerminalInfo, term: Terminal) {
        self.events.emit(&info, EventKind::Started);
        if let Some(account) = info.account.clone() {
            let (was, why) = (None, "start".to_owned());
            self.events
                .emit(&info, EventKind::Account { account, was, why });
        }
        let entry = Entry {
            started: Some(shed_core::clock::now()),
            ..Entry::new(info, Some(Arc::new(term)))
        };
        self.entries.insert(entry.info.name.clone(), entry);
    }
}
