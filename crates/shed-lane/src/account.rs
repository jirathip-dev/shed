use super::{Lane, MOVED};
use shed_accounts::env::Injected;
use shed_accounts::{Store, choice, session};
use shed_client::Conn;
use shed_host::lane::GO_ON;
use shed_proto::{Account, AccountsParams, ErrorCode, EventKind, Input, Method, RpcError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) struct Switch {
    pub(super) to: String,
    pub(super) deliver: Option<Input>,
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
        let io = |e: shed_client::Error| RpcError::new(ErrorCode::Io, e.to_string());
        let params = AccountsParams {
            provider: Some(self.rules.agent.clone()),
            machine: None,
        };
        let all: Vec<Account> = (Conn::connect(socket).map_err(io)?)
            .call(Method::AccountLs, &params)
            .map_err(io)?;
        let leave = leave.then_some(on.as_str());
        choice::pick(&all, leave, shed_core::clock::unix_now())
    }

    pub(super) fn limited(&mut self, resets: Option<String>) {
        self.state_under("rate-limited", resets);
        match self.pick(true) {
            Ok(to) => {
                let deliver = Some(Input::Prompt(GO_ON.to_owned()));
                self.switch = Some(Switch {
                    to,
                    deliver,
                    why: "limit",
                });
            }
            Err(e) if e.code == ErrorCode::AccountLimited.code() => {
                self.state_under("rate-limited", Some(e.message));
            }
            Err(_) => {}
        }
    }

    pub(super) fn moving(&mut self, to: String) {
        let deliver = if self.last.0 == "rate-limited" {
            Some(GO_ON)
        } else {
            (self.turns > 0).then_some(MOVED)
        };
        let deliver = deliver.map(|text| Input::Prompt(text.to_owned()));
        self.switch = Some(Switch {
            to,
            deliver,
            why: "owner",
        });
    }

    pub(super) fn stayed(&mut self, why: String) {
        let was = self.last.0.clone();
        let state = if was == "working" { "error" } else { &was };
        self.state(state, Some(why));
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
        self.last = ("idle".to_owned(), None);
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
