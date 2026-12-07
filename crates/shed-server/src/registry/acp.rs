use super::Registry;
use crate::input::Input;
use shed_accounts::store::DEFAULT;
use shed_proto::{
    Applied, ErrorCode, ModeParams, ModelParams, Provider, RpcError, SetParams, Setting, State,
};
use std::sync::Arc;

impl Registry {
    pub(crate) fn model(&self, p: ModelParams) -> Result<Input, RpcError> {
        let bad = |why: String| RpcError::new(ErrorCode::InvalidParams, why);
        let info = &self.entry(&p.name)?.info;
        let not = || bad(format!("{} is not an ACP terminal", p.name));
        info.acp.as_ref().ok_or_else(not)?;
        let can = info.session.as_ref().and_then(|s| s.capabilities.model);
        if can == Some(false) {
            let why = format!("{}'s agent cannot switch models (capability model)", p.name);
            return Err(bad(why));
        }
        let text = shed_proto::frame(&shed_proto::Input::Model(p.model));
        Ok(Input::Now(
            Arc::clone(self.live(&p.name)?),
            text.into_bytes(),
        ))
    }

    pub(crate) fn mode(&self, p: ModeParams) -> Result<Input, RpcError> {
        let bad = |why: String| RpcError::new(ErrorCode::InvalidParams, why);
        let info = &self.entry(&p.name)?.info;
        let not = || bad(format!("{} is not an ACP terminal", p.name));
        info.acp.as_ref().ok_or_else(not)?;
        let modes = info.session.as_ref().map(|s| s.modes.as_slice());
        let ids: Vec<&str> = (modes.unwrap_or_default().iter())
            .map(|[id, ..]| id.as_str())
            .collect();
        if ids.is_empty() {
            let why = format!("{}'s agent offers no modes (capability mode)", p.name);
            return Err(bad(why));
        }
        if !ids.contains(&p.mode.as_str()) {
            let why = format!("{} offers no mode {}: {}", p.name, p.mode, ids.join(", "));
            return Err(bad(why));
        }
        let text = shed_proto::frame(&shed_proto::Input::Mode(p.mode));
        Ok(Input::Now(
            Arc::clone(self.live(&p.name)?),
            text.into_bytes(),
        ))
    }

    pub(crate) fn set(&self, p: SetParams) -> Result<(Applied, Option<Input>), RpcError> {
        let bad = |what: String| RpcError::new(ErrorCode::InvalidParams, what);
        let info = &self.entry(&p.name)?.info;
        let not = || bad(format!("{} is not an ACP terminal", p.name));
        let id = info.acp.as_deref().ok_or_else(not)?;
        let unready = || bad(format!("{}'s ACP session is not ready", p.name));
        let session = info.session.as_ref().ok_or_else(unready)?;
        if p.to == Setting::default() {
            return Err(bad("acp.set needs an effort or a policy".to_owned()));
        }
        let effort = (p.to.effort.as_ref()).is_some_and(|e| session.effort.as_ref() != Some(e));
        let policy = p.to.policy.is_some_and(|p| session.policy != Some(p));
        let restart = (effort && !session.effort_live) || (policy && !session.policy_live);
        if restart {
            let catalog = crate::providers::Catalog::load(&self.providers).0;
            let record = catalog.by_id(id).cloned().unwrap_or_default();
            let was = Setting {
                effort: session.effort.clone(),
                policy: session.policy,
            };
            let stream = session.driver == "stream";
            crate::drivers::setting::relaunch(&info.cmd, &record, stream, (&was, &p.to))
                .map_err(bad)?;
            if !p.confirm {
                return Ok((Applied::RestartNeeded, None));
            }
        }
        let text = shed_proto::frame(&shed_proto::Input::Set { to: p.to, restart });
        let input = Input::Now(Arc::clone(self.live(&p.name)?), text.into_bytes());
        let applied = if restart {
            Applied::Restarted
        } else {
            Applied::Live
        };
        Ok((applied, Some(input)))
    }

    pub(crate) fn use_account(
        &mut self,
        provider: &Provider,
        to: &str,
    ) -> Vec<(String, Result<Input, String>)> {
        let text = shed_proto::frame(&shed_proto::Input::Account(to.to_owned()));
        let mut told = Vec::new();
        for entry in self.entries.values_mut() {
            let info = &mut entry.info;
            let lane = info.acp.as_deref() == Some(provider.id.as_str());
            let on = info.account.clone().unwrap_or_else(|| DEFAULT.to_owned());
            let why = match &entry.term {
                _ if info.state != State::Running || !lane => continue,
                _ if provider.session_files.is_empty() => "no session files to copy".to_owned(),
                _ if on == to => format!("already on {to}"),
                _ if on != DEFAULT && !info.auto => format!("on named account {on}"),
                None => continue,
                Some(term) => {
                    info.auto = true;
                    let input = Input::Now(Arc::clone(term), text.clone().into_bytes());
                    told.push((info.name.clone(), Ok(input)));
                    continue;
                }
            };
            told.push((info.name.clone(), Err(why)));
        }
        self.save();
        told
    }
}
