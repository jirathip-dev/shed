#![forbid(unsafe_code)]

pub mod conn;
#[cfg(feature = "fake")]
pub mod fake;
pub mod shed;
pub mod stream;

use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Map, Value};
pub use shed_proto as proto;
use shed_proto::{
    Account, AccountAdd, AccountAnswer, AccountLogin, AccountMoves, AccountName, AccountSet,
    AccountUse, AccountsParams, AcpSession, AgentInfo, Dest, EmitParams, ErrorCode, ExecParams,
    ExecResult, FileParams, Handover, HandoverCheckParams, HandoverParams, Input, Install, KeyId,
    KeysParams, LabelSetParams, Link, Login, LsParams, MachineParams, MachineStats, MatchParams,
    Matched, Method, ModelParams, Proc, ProxyKey, ReadParams, ReadResult, Release, Report,
    ReportParams, Reported, ResizeParams, RunParams, SavedSecret, SecretName, SecretSet,
    SendParams, Source, Stage, StateParams, StatsParams, Swap, Target, TerminalInfo, Upload,
    UploadParams, WaitParams, WaitResult, frame,
};

pub use conn::{Conn, Error, notification, once};
pub use shed::Shed;
pub use stream::{Stream, Streamed};

/// The oldest server protocol this client works against; what `hello` carries as `oldest`.
pub const MIN_PROTOCOL: u32 = 3;

fn typed<C, P, R>(calls: &C, method: Method, params: &P) -> Result<R, Error>
where
    C: Calls + ?Sized,
    P: Serialize,
    R: DeserializeOwned,
{
    conn::decode(calls.call_raw(method, conn::encode(params)?)?)
}

fn unit<C: Calls + ?Sized>(
    calls: &C,
    method: Method,
    params: &impl Serialize,
) -> Result<(), Error> {
    typed::<_, _, IgnoredAny>(calls, method, params).map(drop)
}

fn target(name: &str) -> Target {
    let name = name.to_owned();
    Target { name }
}

fn account(provider: &str, name: &str) -> AccountName {
    let (provider, name) = (provider.to_owned(), name.to_owned());
    AccountName {
        provider,
        name,
        machine: None,
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// The typed calls, written once over [`Calls::call_raw`]; every error is one [`Error`].
pub trait Calls {
    fn call_raw(&self, method: Method, params: Value) -> Result<Value, Error>;

    fn run(&self, params: &RunParams) -> Result<TerminalInfo, Error> {
        typed(self, Method::Run, params)
    }

    fn ls(&self, params: &LsParams) -> Result<Vec<TerminalInfo>, Error> {
        typed(self, Method::Ls, params)
    }

    fn get(&self, name: &str) -> Result<TerminalInfo, Error> {
        typed(self, Method::Get, &target(name))
    }

    fn read(&self, params: &ReadParams) -> Result<ReadResult, Error> {
        typed(self, Method::Read, params)
    }

    fn screen(&self, name: &str) -> Result<String, Error> {
        let name = name.to_owned();
        let params = ReadParams {
            name,
            ..ReadParams::default()
        };
        Ok(self.read(&params)?.text)
    }

    fn send(&self, params: &SendParams) -> Result<(), Error> {
        unit(self, Method::Send, params)
    }

    fn upload(&self, params: &UploadParams) -> Result<Upload, Error> {
        typed(self, Method::Upload, params)
    }

    fn keys(&self, name: &str, keys: &[&str]) -> Result<(), Error> {
        let (name, keys) = (name.to_owned(), names(keys));
        unit(self, Method::Keys, &KeysParams { name, keys })
    }

    fn resize(&self, name: &str, rows: u16, cols: u16) -> Result<(), Error> {
        let name = name.to_owned();
        unit(self, Method::Resize, &ResizeParams { name, rows, cols })
    }

    fn state(&self, name: &str, report: &Reported) -> Result<TerminalInfo, Error> {
        let (name, report) = (name.to_owned(), report.clone());
        typed(self, Method::State, &StateParams { name, report })
    }

    fn kill(&self, name: &str) -> Result<TerminalInfo, Error> {
        typed(self, Method::Kill, &target(name))
    }

    fn label_set(&self, name: &str, labels: &[&str]) -> Result<TerminalInfo, Error> {
        let (name, labels) = (name.to_owned(), names(labels));
        typed(self, Method::LabelSet, &LabelSetParams { name, labels })
    }

    fn rm(&self, name: &str) -> Result<TerminalInfo, Error> {
        typed(self, Method::Rm, &target(name))
    }

    fn close(&self, name: &str) -> Result<(), Error> {
        for method in [Method::Kill, Method::Rm] {
            match unit(self, method, &target(name)) {
                Err(e) if e.code() == Some(ErrorCode::NoSuchTerminal) => return Ok(()),
                done => done?,
            }
        }
        Ok(())
    }

    fn wait(&self, params: &WaitParams) -> Result<WaitResult, Error> {
        typed(self, Method::Wait, params)
    }

    fn wait_state(&self, name: &str, until: &[&str], secs: f64) -> Result<WaitResult, Error> {
        let (name, until) = (name.to_owned(), names(until));
        let timeout = Some(secs);
        self.wait(&WaitParams {
            name,
            until,
            timeout,
            ..WaitParams::default()
        })
    }

    fn wait_output(&self, name: &str, pattern: &str, secs: f64) -> Result<WaitResult, Error> {
        let (name, output) = (name.to_owned(), Some(pattern.to_owned()));
        let timeout = Some(secs);
        self.wait(&WaitParams {
            name,
            output,
            timeout,
            ..WaitParams::default()
        })
    }

    fn ready(&self, name: &str, secs: f64) -> Result<AcpSession, Error> {
        let done = self.wait_output(name, "ACP session ready", secs)?;
        let outcome = done.outcome;
        let why = || Error::Bad(format!("{name}: no ACP session ({outcome:?})"));
        done.terminal.session.ok_or_else(why)
    }

    fn prompt(&self, name: &str, text: &str) -> Result<(), Error> {
        let state = "working".to_owned();
        self.state(
            name,
            &Reported {
                state,
                ..Reported::default()
            },
        )?;
        to_bridge(self, name, &Input::Prompt(text.to_owned()))
    }

    fn approve(&self, name: &str, option: &str, request: Option<&str>) -> Result<(), Error> {
        let (option, request) = (option.to_owned(), request.map(str::to_owned));
        to_bridge(self, name, &Input::Approve { option, request })
    }

    fn cancel(&self, name: &str) -> Result<(), Error> {
        to_bridge(self, name, &Input::Cancel)
    }

    fn model(&self, name: &str, model: &str) -> Result<(), Error> {
        let (name, model) = (name.to_owned(), model.to_owned());
        unit(self, Method::Model, &ModelParams { name, model })
    }

    fn agents(&self) -> Result<Vec<AgentInfo>, Error> {
        typed(self, Method::Agents, &Map::new())
    }

    fn matched(&self, id: &str, text: &str) -> Result<Matched, Error> {
        let (id, text) = (id.to_owned(), text.to_owned());
        typed(
            self,
            Method::AgentsMatch,
            &MatchParams {
                id,
                text,
                machine: None,
            },
        )
    }

    fn links(&self) -> Result<BTreeMap<String, Link>, Error> {
        typed(self, Method::MachineLinks, &Map::new())
    }

    fn machine_add(&self, name: &str, target: &str) -> Result<(), Error> {
        let (name, target) = (name.to_owned(), target.to_owned());
        unit(self, Method::MachineAdd, &MachineParams { name, target })
    }

    fn machine_rm(&self, name: &str) -> Result<(), Error> {
        unit(self, Method::MachineRm, &target(name))
    }

    fn procs(&self, name: &str) -> Result<Vec<Proc>, Error> {
        typed(self, Method::TerminalProcs, &target(name))
    }

    fn exec(&self, params: &ExecParams) -> Result<ExecResult, Error> {
        typed(self, Method::Exec, params)
    }

    fn stats(&self, params: &StatsParams) -> Result<MachineStats, Error> {
        typed(self, Method::MachineStats, params)
    }

    fn flow_report(&self, params: &ReportParams) -> Result<Report, Error> {
        typed(self, Method::FlowReport, params)
    }

    fn file_read(&self, params: &FileParams) -> Result<Vec<u8>, Error> {
        typed(self, Method::FileRead, params)
    }

    fn file_write(&self, params: &FileParams) -> Result<(), Error> {
        unit(self, Method::FileWrite, params)
    }

    fn accounts(&self, provider: Option<&str>) -> Result<Vec<Account>, Error> {
        let provider = provider.map(str::to_owned);
        typed(
            self,
            Method::AccountLs,
            &AccountsParams {
                provider,
                machine: None,
            },
        )
    }

    fn account_add(&self, params: &AccountAdd) -> Result<Account, Error> {
        typed(self, Method::AccountAdd, params)
    }

    fn account_login(&self, params: &AccountLogin) -> Result<Login, Error> {
        typed(self, Method::AccountLogin, params)
    }

    fn account_answer(&self, params: &AccountAnswer) -> Result<(), Error> {
        unit(self, Method::AccountAnswer, params)
    }

    fn proxy_keys(&self) -> Result<Vec<ProxyKey>, Error> {
        typed(self, Method::ProxyKeys, &serde_json::json!({}))
    }

    fn proxy_revoke(&self, id: &str) -> Result<(), Error> {
        unit(self, Method::ProxyRevoke, &KeyId { id: id.to_owned() })
    }

    fn secret_set(&self, name: &str, value: String) -> Result<(), Error> {
        unit(
            self,
            Method::SecretSet,
            &SecretSet {
                name: name.to_owned(),
                value,
            },
        )
    }

    fn secrets(&self) -> Result<Vec<SavedSecret>, Error> {
        typed(self, Method::SecretLs, &serde_json::json!({}))
    }

    fn secret_rm(&self, name: &str) -> Result<(), Error> {
        unit(
            self,
            Method::SecretRm,
            &SecretName {
                name: name.to_owned(),
            },
        )
    }

    fn account_status(&self, provider: &str, name: &str) -> Result<Account, Error> {
        typed(self, Method::AccountStatus, &account(provider, name))
    }

    fn account_rm(&self, provider: &str, name: &str) -> Result<(), Error> {
        unit(self, Method::AccountRm, &account(provider, name))
    }

    fn account_set(&self, params: &AccountSet) -> Result<Account, Error> {
        typed(self, Method::AccountSet, params)
    }

    fn account_use(&self, provider: &str, name: Option<&str>) -> Result<AccountMoves, Error> {
        let (provider, name) = (provider.to_owned(), name.map(str::to_owned));
        typed(
            self,
            Method::AccountUse,
            &AccountUse {
                provider,
                name,
                machine: None,
            },
        )
    }

    fn emit(&self, params: &EmitParams) -> Result<(), Error> {
        unit(self, Method::Emit, params)
    }

    fn handover_check(&self, params: &HandoverCheckParams) -> Result<Handover, Error> {
        typed(self, Method::HandoverCheck, params)
    }

    fn handover(&self, params: &HandoverParams) -> Result<Handover, Error> {
        typed(self, Method::Handover, params)
    }

    fn install_find(&self, params: &Source) -> Result<Release, Error> {
        typed(self, Method::InstallFind, params)
    }

    fn install_ls(&self, params: &Dest) -> Result<Install, Error> {
        typed(self, Method::InstallLs, params)
    }

    fn install_stage(&self, params: &Stage) -> Result<Install, Error> {
        typed(self, Method::InstallStage, params)
    }

    fn install_swap(&self, params: &Swap) -> Result<Install, Error> {
        typed(self, Method::InstallSwap, params)
    }

    fn install_back(&self, params: &Dest) -> Result<Install, Error> {
        typed(self, Method::InstallBack, params)
    }
}

fn to_bridge<C: Calls + ?Sized>(calls: &C, name: &str, input: &Input) -> Result<(), Error> {
    let (name, text) = (name.to_owned(), frame(input));
    calls.send(&SendParams {
        name,
        text,
        ..SendParams::default()
    })
}
