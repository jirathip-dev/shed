use crate::registry::Registry;
use shed_accounts::Store;
use shed_accounts::choice::{self, Choice};
use shed_accounts::env::Injected;
use shed_proto::{ErrorCode, RpcError, RunParams};

impl Registry {
    pub(super) fn account(&self, p: &mut RunParams) -> Result<(Option<Injected>, bool), RpcError> {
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
                let all = crate::accounts::flowed(self, provider, store.ls(provider));
                let name = choice::pick(&all, None, shed_core::clock::unix_now())?;
                p.account = Some(name.clone());
                (name, true)
            }
        };
        let injected =
            Injected::for_run(&store, provider, &name, &p.env, &crate::accounts::home())?;
        Ok((Some(injected), auto))
    }
}
