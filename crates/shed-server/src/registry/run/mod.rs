mod account;
mod check;
mod env;
mod info;
mod name;
mod sandbox;
mod spawn;
pub(crate) mod tools;

use super::{Entry, Registry, warm::recipe};
use crate::drivers::launch;
use shed_proto::{RpcError, RunParams, SOURCE, TerminalInfo};
pub(super) use spawn::{size, spawn};

impl Registry {
    pub(crate) fn runs(&self, id: &str, account: &str) -> u32 {
        let on = |e: &&Entry| {
            let info = &e.info;
            e.live() && info.acp.as_deref() == Some(id) && info.account.as_deref() == Some(account)
        };
        u32::try_from(self.entries.values().filter(on).count()).unwrap_or(u32::MAX)
    }

    pub(crate) fn run_counts(&self, id: &str) -> std::collections::HashMap<&str, u32> {
        let mut counts = std::collections::HashMap::new();
        for e in self.entries.values() {
            let info = &e.info;
            if e.live()
                && info.acp.as_deref() == Some(id)
                && let Some(acc) = info.account.as_deref()
            {
                let count = counts.entry(acc).or_insert(0u32);
                *count = count.saturating_add(1);
            }
        }
        counts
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

    fn start(
        &mut self,
        mut p: RunParams,
        source: &str,
        redacted: bool,
    ) -> Result<TerminalInfo, RpcError> {
        check::options(&p)?;
        let context = crate::lane::portable::prepare(&self.path, &mut p, redacted)?;
        if let Some(info) = self.same_run(&p) {
            return Ok(info);
        }
        let (account, auto) = self.account(&mut p)?;
        let recipe = p.warm.then(|| recipe(&p));
        let lane = |p: &mut RunParams| launch::lane(p, &self.path, &self.providers);
        let driver = p.acp.is_some().then(|| lane(&mut p)).transpose()?;
        check::checked(&p)?;
        p.labels.remove(SOURCE);
        if let Some(parent) = &p.fork {
            p.labels.insert("lineage.kind".into(), "fork".into());
            p.labels.insert("lineage.parent".into(), parent.clone());
        }
        self.parent(&mut p)?;
        let planned = self.tools(&mut p)?;
        let (name, flow) = self.new_name(p.name.take(), p.replace)?;
        let id = self.run_id(p.id.take());
        self.wire(&mut p, planned, &name)?;
        let tools = p.tools.clone();
        if let Some(spare) =
            recipe.and_then(|r| self.spares().find(|e| e.ready(&r, tools.as_ref())))
        {
            let spare = spare.info.name.clone();
            return self.take(&spare, (name, id), p.labels, p.parent, source);
        }
        let history = spawn::history(&self.path, &name, redacted);
        let mut env = self.env(&p, &name, account);
        let (sandboxed, wrap) = self.wrapped(&name, &mut p, &mut env.vars)?;
        let order = driver.map(|driver| {
            let mut order = self.order(&p, driver, (auto, wrap), source);
            order.history = context;
            order
        });
        let mem_max_mb = p.mem_max_mb.or_else(crate::config::mem_max);
        let term = spawn::start(&p, &name, &history, &env, order.as_ref(), mem_max_mb)?;
        let flags = (redacted, auto, sandboxed);
        let info = info::running(p, (name, id), term.pid(), mem_max_mb, flags, source);
        self.started(info.clone(), term, flow);
        if let Some(entry) = self.entries.get_mut(&info.name) {
            entry.tools = tools;
        }
        if let Some(cleared) = env.cleared {
            self.events.emit(&info, cleared);
        }
        let info = self.get(&info.name)?;
        Ok(self.saved(info))
    }
}
