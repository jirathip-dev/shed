use crate::registry::Registry;
use crate::sandbox::{self, Own, Wrap};
use shed_proto::{ErrorCode, RpcError, RunParams, Sandbox};

impl Registry {
    pub(super) fn wrapped(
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
}
