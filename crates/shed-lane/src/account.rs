use super::course::{Fact, Place};
use super::{Lane, MOVED};
use shed_accounts::env::Injected;
use shed_accounts::{Store, choice, session};
use shed_client::Conn;
use shed_host::call::io_error;
use shed_host::lane::GO_ON;
use shed_proto::{Account, AccountsParams, ErrorCode, EventKind, Method, RpcError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) struct Switch {
    pub(super) to: String,
    pub(super) go_on: Option<&'static str>,
    pub(super) why: &'static str,
}

impl Lane {
    pub(super) fn pick(&self, leave: bool) -> Result<String, RpcError> {
        let none = || RpcError::new(ErrorCode::NoAccount, "no auto account with session files");
        let auto = self
            .auto
            .as_ref()
            .filter(|_| !self.rules.session_files.is_empty());
        let (on, socket) = auto.ok_or_else(none)?;
        let params = AccountsParams {
            provider: Some(self.rules.agent.clone()),
            machine: None,
        };
        let all: Vec<Account> = (Conn::connect(socket).map_err(io_error)?)
            .call(Method::AccountLs, &params)
            .map_err(io_error)?;
        let leave = leave.then_some(on.as_str());
        choice::pick(&all, leave, shed_core::clock::unix_now())
    }

    pub(super) fn limited(&mut self, resets: Option<String>) {
        self.state_under("rate-limited", resets);
        match self.pick(true) {
            Ok(to) => {
                let (go_on, why) = (Some(GO_ON), "limit");
                self.moves(Switch { to, go_on, why }, false);
            }
            Err(e) if e.code == ErrorCode::AccountLimited.code() => {
                self.state_under("rate-limited", Some(e.message));
            }
            Err(_) => {}
        }
    }

    pub(super) fn elsewhere(&self) -> Option<String> {
        let (on, _) = (self.auto.as_ref()).filter(|_| self.last.0 == "rate-limited")?;
        self.pick(false).ok().filter(|to| to != on)
    }

    pub(super) fn moving(&mut self, to: String) {
        let go_on = if self.last.0 == "rate-limited" {
            Some(GO_ON)
        } else {
            (self.turns > 0).then_some(MOVED)
        };
        let why = "owner";
        self.moves(Switch { to, go_on, why }, false);
    }

    pub(super) fn stayed(&mut self, why: &str) {
        let was = self.last.0.clone();
        let state = if was == "working" { "error" } else { &was };
        let carried = self.steers.any(Place::Carried);
        self.step(Fact::Stayed, why);
        let lost = if carried {
            "; the message was not delivered"
        } else {
            ""
        };
        self.state(state, Some(format!("{why}{lost}")));
    }

    pub(super) fn switched(
        &mut self,
        sw: &Switch,
        (socket, state): (&Path, &Path),
    ) -> Result<Injected, String> {
        let (store, rules, to) = (Store::beside(state), &self.rules, sw.to.as_str());
        let home = PathBuf::from(shed_host::config::var("HOME").unwrap_or_default());
        let injected = Injected::for_run(&store, rules, to, &BTreeMap::new(), &home);
        let injected = injected.map_err(|e| e.message)?;
        let was = (self.auto.as_ref()).map_or(shed_accounts::store::DEFAULT, |a| a.0.as_str());
        let was = was.to_owned();
        let from = session::folder(&store, rules, &was, &home);
        if let (Some(from), Ok(Some(into))) = (from, store.folder(rules, to)) {
            let copied = session::copy(rules, &self.shown.id, &from, &into);
            copied.map_err(|e| format!("moving the session to {to}: {e}"))?;
        }
        self.auto = Some((to.to_owned(), socket.to_owned()));
        let (account, why) = (to.to_owned(), sw.why.to_owned());
        self.emit(EventKind::Account {
            account,
            account_id: injected.id.clone(),
            was: Some(was),
            why,
        });
        Ok(injected)
    }
}
