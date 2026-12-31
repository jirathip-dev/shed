use super::Registry;
use crate::call::invalid;
use crate::input::Input;
use shed_proto::{Applied, ModeParams, ModelParams, RpcError, SetParams, Setting};

impl Registry {
    pub(crate) fn model(&self, p: ModelParams) -> Result<Input, RpcError> {
        let (_, info) = self.acp(&p.name)?;
        let can = info.session.as_ref().and_then(|s| s.capabilities.model);
        if can == Some(false) {
            let why = format!("{}'s agent cannot switch models (capability model)", p.name);
            return Err(invalid(why));
        }
        let to = shed_proto::Input::Model(p.model);
        Ok(Input::framed(self.live(&p.name)?, &to))
    }

    pub(crate) fn mode(&self, p: ModeParams) -> Result<Input, RpcError> {
        let (_, info) = self.acp(&p.name)?;
        let modes = info.session.as_ref().map(|s| s.modes.as_slice());
        let ids: Vec<&str> = (modes.unwrap_or_default().iter())
            .map(|[id, ..]| id.as_str())
            .collect();
        if ids.is_empty() {
            let why = format!("{}'s agent offers no modes (capability mode)", p.name);
            return Err(invalid(why));
        }
        if !ids.contains(&p.mode.as_str()) {
            let why = format!("{} offers no mode {}: {}", p.name, p.mode, ids.join(", "));
            return Err(invalid(why));
        }
        let to = shed_proto::Input::Mode(p.mode);
        Ok(Input::framed(self.live(&p.name)?, &to))
    }

    pub(crate) fn set(&self, p: SetParams) -> Result<(Applied, Option<Input>), RpcError> {
        let (id, info) = self.acp(&p.name)?;
        let unready = || invalid(format!("{}'s ACP session is not ready", p.name));
        let session = info.session.as_ref().ok_or_else(unready)?;
        if p.to == Setting::default() {
            return Err(invalid("acp.set needs an effort or a policy"));
        }
        let effort = (p.to.effort.as_ref()).is_some_and(|e| session.effort.as_ref() != Some(e));
        let policy = p.to.policy.is_some_and(|p| session.policy != Some(p));
        let restart = (effort && !session.effort_live) || (policy && !session.policy_live);
        if restart {
            let catalog = self.catalog();
            let mut record = catalog.by_id(id).cloned().unwrap_or_default();
            if crate::cloud::on_vm(info) {
                record = record.on_vm();
            }
            let was = Setting {
                effort: session.effort.clone(),
                policy: session.policy,
            };
            let stream = session.driver == "stream";
            crate::lane::setting::relaunch(&info.cmd, &record, stream, (&was, &p.to))
                .map_err(invalid)?;
            if !p.confirm {
                return Ok((Applied::RestartNeeded, None));
            }
        }
        let to = shed_proto::Input::Set { to: p.to, restart };
        let input = Input::framed(self.live(&p.name)?, &to);
        let applied = if restart {
            Applied::Restarted
        } else {
            Applied::Live
        };
        Ok((applied, Some(input)))
    }
}
