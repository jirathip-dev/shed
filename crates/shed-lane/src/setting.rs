use super::{Driver, Lane, Policy};
use crate::drivers::stream;
use shed_proto::{EventKind, Setting};

impl Lane {
    pub(super) fn set_model(&mut self, model: String) -> Result<(), String> {
        let models = Some(self.shown.models.clone());
        self.session(Some(model), models, None)
    }

    pub(super) fn set(
        &mut self,
        to: Setting,
        restart: bool,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        if to.policy == Some(Policy::Judge) && self.judge.cmd.is_empty() {
            return self.say("shed: policy judge needs a judge command".to_owned());
        }
        if restart && !self.resumable {
            return self.say(
                "shed: the agent cannot load a session (capability resume), so shed does not restart it".to_owned(),
            );
        }
        if restart {
            (self.relaunch, self.restart) = (Some(to), true);
            return Ok(());
        }
        if let Some(policy) = to.policy {
            (self.policy, self.shown.policy) = (policy, Some(policy));
        }
        let changed = |e: &String| self.shown.effort_live && self.shown.effort.as_ref() != Some(e);
        if let Some(effort) = to.effort.filter(changed) {
            driver.effort(&effort)?;
        }
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
        Ok(())
    }

    pub(super) fn relaunched(&mut self, to: Setting, cmd: &mut Vec<String>) {
        let was = Setting {
            effort: self.shown.effort.clone(),
            policy: self.shown.policy,
        };
        let stream = self.shown.driver == stream::Agent::NAME;
        match shed_host::lane::setting::relaunch(cmd, &self.rules, stream, (&was, &to)) {
            Ok(new) => *cmd = new,
            Err(why) => {
                self.say(format!("shed: no restart: {why}")).ok();
                return;
            }
        }
        self.shown.effort = to.effort.or(was.effort);
        if let Some(policy) = to.policy {
            (self.policy, self.shown.policy) = (policy, Some(policy));
        }
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
    }
}
