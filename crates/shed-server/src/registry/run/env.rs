use crate::registry::Registry;
use shed_accounts::env::Injected;
use shed_proto::{EventKind, RunParams};

pub(super) struct Env {
    pub(super) vars: Vec<(String, String)>,
    pub(super) unset: Vec<String>,
    pub(super) cleared: Option<EventKind>,
}

impl Registry {
    pub(super) fn env(&self, p: &RunParams, name: &str, account: Option<Injected>) -> Env {
        let mut vars: Vec<_> = p.env.clone().into_iter().collect();
        vars.push(("SHED".to_owned(), name.to_owned()));
        let Injected { set, unset, .. } = account.unwrap_or_default();
        vars.extend(set);
        let cleared = self.clear_stale_lock(p.acp.as_deref(), &vars);
        Env {
            vars,
            unset,
            cleared,
        }
    }

    fn clear_stale_lock(&self, acp: Option<&str>, vars: &[(String, String)]) -> Option<EventKind> {
        let catalog = crate::providers::Catalog::load(&self.providers).0;
        let record = catalog.by_id(acp?)?;
        let folder = crate::providers::config_folder(record, vars)?;
        crate::stale_lock::clear(record, &folder)
    }
}
