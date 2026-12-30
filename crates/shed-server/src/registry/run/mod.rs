mod account;
mod check;
mod cloud;
mod env;
mod info;
mod name;
mod preparing;
mod sandbox;
mod spawn;
pub(crate) mod tools;

use super::{Change, Entry, Registry, log::Held, warm::recipe};
use crate::cloud::PreparedCloud;
use crate::lane::launch;
pub(super) use preparing::Reserved;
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
        self.run_cloud(p, None, source, false)
    }

    pub(crate) fn run_redacted(
        &mut self,
        p: RunParams,
        source: &str,
    ) -> Result<TerminalInfo, RpcError> {
        self.run_cloud(p, None, source, true)
    }

    pub(crate) fn run_cloud(
        &mut self,
        mut p: RunParams,
        cloud: Option<PreparedCloud>,
        source: &str,
        redacted: bool,
    ) -> Result<TerminalInfo, RpcError> {
        check::options(&p)?;
        let context = crate::lane::portable::prepare(&self.path, &mut p, redacted)?;
        if let Some(info) = self.same_run(&p) {
            return Ok(info);
        }
        let (account, auto) = match &cloud {
            Some(PreparedCloud::Cloud(ready)) => (None, ready.auto),
            _ => self.account(&mut p)?,
        };
        let account_id = account.as_ref().and_then(|a| a.id.clone());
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
        let own = self.claim(&mut p, cloud.is_some())?;
        let (name, flow) = self.new_name(own, p.replace)?;
        let id = self.free_id(p.id.take());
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
        let mut order = driver.map(|d| {
            let mut o = self.order(&p, d, (auto, wrap), source);
            o.history = context;
            o
        });
        let at = (self.path.as_path(), name.as_str(), id.as_str());
        let (cloud_info, _hold) = cloud::place(cloud, order.as_mut(), at)?;
        let mem_max_mb = p.mem_max_mb.or_else(crate::config::mem_max);
        let term = spawn::start(&p, &name, &history, &env, order.as_ref(), mem_max_mb)?;
        let flags = (redacted, auto, sandboxed);
        let mut info = info::running(p, (name.clone(), id), flow, mem_max_mb, flags, source);
        info.cloud = cloud_info;
        let mut held = Held::new(info, tools);
        held.account_id = account_id;
        self.started(held, term);
        if let (Some(entry), Some(cleared)) = (self.entries.get_mut(&name), env.cleared) {
            self.log.append(entry, Change::Emit(cleared, false));
        }
        let info = self.get(&name)?;
        Ok(self.saved(info))
    }
}
