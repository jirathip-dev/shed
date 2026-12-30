use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use shed_accounts::choice::{self, Choice};
use shed_accounts::keys::Keys;
use shed_accounts::proxy::Proxy;
use shed_accounts::relay::Relay;
use shed_accounts::signers::Signers;
use shed_accounts::{Store, check, store::DEFAULT};
use shed_host::cloud::split_kept;
use tokio::sync::OnceCell;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::call::{io_error, json};
use crate::links::{Held, Links};
use crate::machines::Machine;
use crate::proto::{
    Account, ErrorCode, Event, EventKind, Input, Method, Provider, ProxyKey, ProxyRecord, RpcError,
    RunParams,
};
use crate::{Shared, accounts, lock, providers};

pub(crate) fn socket(control: &Path) -> PathBuf {
    control.join("proxy.sock")
}

fn state(registry: &Shared) -> PathBuf {
    lock(registry).path.clone()
}

pub(crate) fn record(registry: &Shared, agent: &str) -> Option<Provider> {
    let dir = lock(registry).providers.clone();
    accounts::records_in(&dir)
        .into_iter()
        .find(|p| p.agent == agent)
}

pub(crate) fn start(
    registry: &Shared,
    watched: UnboundedReceiver<Event>,
    listener: tokio::net::UnixListener,
) {
    let held = Arc::clone(registry);
    let home = crate::accounts::home();
    let proxy =
        Proxy::beside_with_home(&state(registry), &home, Box::new(move |a| record(&held, a)));
    let held = Arc::clone(registry);
    let proxy = proxy.telling(Box::new(move |key, why| {
        lock(&held).refused(&key.run, why);
    }));
    tokio::spawn(Arc::new(proxy).serve(listener));
    tokio::spawn(watch(Arc::clone(registry), watched));
}

pub(crate) async fn relay(registry: &Shared) -> Result<crate::proto::Relay, RpcError> {
    let state = state(registry);
    let dir = state.parent().unwrap_or(Path::new("/")).to_owned();
    let held = shed_core::host::own::<OnceCell<Relay>>();
    let relay = held.get_or_try_init(|| Relay::start(&state, &dir)).await;
    let relay = relay.map_err(io_error)?;
    let (port, socket) = (relay.addr().port(), relay.next()?);
    Ok(crate::proto::Relay { port, socket })
}

fn local_only(provider: &Provider, name: &str) -> RpcError {
    let why = format!(
        "{}/{name} has no live login or the record no [proxy] with its variables: it runs on the main host only; \
         `shed account login {} {name} --token`",
        provider.agent, provider.agent
    );
    RpcError::new(ErrorCode::AccountLocalOnly, why)
}

pub(crate) fn pick(
    registry: &Shared,
    store: &Store,
    provider: &Provider,
    except: Option<&str>,
) -> Result<String, RpcError> {
    let home = crate::accounts::home();
    let has_auth =
        |a: &Account| shed_accounts::oauth::has_credentials(store, provider, &a.name, &home);
    let named_all: Vec<Account> = store
        .ls(provider)
        .into_iter()
        .filter(|a| a.name != DEFAULT && has_auth(a))
        .collect();
    let named_flowed = accounts::flowed(&lock(registry), provider, named_all);
    if !named_flowed.is_empty() {
        return choice::pick(&named_flowed, except, shed_core::clock::unix_now());
    }
    let default_ok = except != Some(DEFAULT)
        && provider.proxy.as_ref().is_some_and(|p| p.oauth.is_some())
        && shed_accounts::oauth::has_credentials(store, provider, DEFAULT, &home);
    if default_ok {
        return Ok(DEFAULT.to_owned());
    }
    Err(local_only(provider, "auto"))
}

pub(crate) fn named(store: &Store, provider: &Provider, name: &str) -> Result<(), RpcError> {
    let account = store.account(provider, name)?;
    let home = crate::accounts::home();
    let has_auth = shed_accounts::oauth::has_credentials(store, provider, name, &home);
    if !has_auth || provider.proxy.is_none() {
        return Err(local_only(provider, name));
    }
    let limited = |at| {
        format!(
            "{}/{name} is limited until {at} (unix seconds)",
            provider.agent
        )
    };
    let limited = account.limited_until.map(limited);
    limited.map_or(Ok(()), |why| {
        Err(RpcError::new(ErrorCode::AccountLimited, why))
    })
}

pub(crate) async fn run_on(
    registry: &Shared,
    links: &Links,
    machine: &str,
    params: Value,
) -> Result<Value, RpcError> {
    let bad = |why: String| RpcError::new(ErrorCode::InvalidParams, why);
    let mut p: RunParams = serde_json::from_value(params).map_err(|e| bad(e.to_string()))?;
    let asked = p.account.take().unwrap_or_default();
    let id = (p.acp.clone()).ok_or_else(|| bad("account needs acp".to_owned()))?;
    let catalog = providers::Catalog::load(&lock(registry).providers).0;
    let provider = catalog
        .by_id(&id)
        .filter(|p| p.config_dir_var.is_some() || p.balance.is_some());
    let why = format!("{id} has no provider record with a config folder variable or balance probe");
    let provider = provider
        .cloned()
        .ok_or_else(|| RpcError::new(ErrorCode::NoAccount, why))?;
    let signs = |p: &ProxyRecord| !p.base_url_var.is_empty() && !p.key_var.is_empty();
    let Some(proxy) = provider.proxy.clone().filter(signs) else {
        return Err(local_only(&provider, &asked));
    };
    let store = Store::beside(&state(registry));
    let (name, auto) = match Choice::from(asked.as_str()) {
        Choice::Named(name) => (name, false),
        Choice::Auto => (pick(registry, &store, &provider, None)?, true),
    };
    named(&store, &provider, &name)?;
    if let Some(var) = [&proxy.base_url_var, &proxy.key_var]
        .into_iter()
        .find(|v| p.env.contains_key(*v))
    {
        return Err(bad(format!(
            "env sets {var}, which a run on an account gets from shed"
        )));
    }
    let link = links.report().remove(machine);
    let Some(port) = link.and_then(|l| l.proxy) else {
        let why = format!(
            "{machine} has no forward to the token proxy: its link is down or its shed under protocol 5"
        );
        return Err(RpcError::new(ErrorCode::NoProxy, why));
    };
    let run = match p.id.clone() {
        Some(run) => run,
        None => shed_accounts::keys::random_hex(8)?,
    };
    p.id = Some(run.clone());
    let at = (machine, p.name.as_deref().unwrap_or_default(), run.as_str());
    let state = state(registry);
    let (secret, key) = crate::flows::key::issue(&state, at, (&provider.agent, &name), auto)?;
    p.env
        .insert(proxy.base_url_var, format!("http://127.0.0.1:{port}"));
    p.env.insert(proxy.key_var, secret);
    let answer = links.call(machine, Method::Run, json(&p)?).await;
    crate::flows::key::answered(&state, &key, &answer);
    answer
}

async fn watch(registry: Shared, mut watched: UnboundedReceiver<Event>) {
    let mut last = BTreeMap::new();
    while let Some(e) = watched.recv().await {
        match &e.kind {
            EventKind::Flow { .. } => crate::flows::key::moved(&state(&registry), &e),
            EventKind::State(r) => {
                let was = last.insert(e.name.clone(), r.state.clone());
                if r.state == "rate-limited" && was.as_deref() != Some("rate-limited") {
                    let (own, _) = split_kept(r.note.as_deref());
                    limited(&registry, &e.name, own).await;
                }
            }
            _ => {}
        }
    }
}

async fn limited(registry: &Shared, terminal: &str, note: Option<&str>) {
    let keys = Keys::beside(&state(registry)).ls();
    let live = |k: &&ProxyKey| {
        k.terminal == terminal
            && k.flow
                .as_ref()
                .is_some_and(|f| f.state != shed_proto::flow::key::State::Ended)
    };
    let Some(key) = keys.iter().find(live) else {
        return;
    };
    let Some(provider) = record(registry, &key.provider) else {
        return;
    };
    let store = Store::beside(&state(registry));
    let resets = note.and_then(|n| crate::proto::when(n, shed_core::clock::unix_now()));
    let id = Signers::beside(&state(registry)).of(&key.id);
    let on = (key.account.as_str(), id.as_deref());
    if let Ok(account) = check::limit(&store, &provider, on, resets, note).await {
        accounts::flowed(&lock(registry), &provider, vec![account]);
    }
}

pub(crate) async fn go_on(registry: &Shared, links: &Links, terminal: &str) {
    let Some((machine, name)) = terminal.split_once('/') else {
        let text = crate::proto::frame(&Input::Prompt(crate::lane::GO_ON.to_owned()));
        let send = crate::proto::SendParams {
            name: terminal.to_owned(),
            text,
            ..crate::proto::SendParams::default()
        };
        let input = lock(registry).send(send);
        if let Ok(input) = input {
            input.write(registry).await.ok();
        }
        return;
    };
    let text = crate::proto::frame(&Input::Prompt(crate::lane::GO_ON.to_owned()));
    let send = serde_json::json!({"name": name, "text": text});
    links.call(machine, Method::Send, send).await.ok();
}

pub(crate) fn forward(
    held: &Held,
    machine: &Machine,
    local: &Path,
    mut relay: Option<crate::proto::Relay>,
    dial: u64,
) {
    let current = || held.up() && held.dials.load(std::sync::atomic::Ordering::Relaxed) == dial;
    while let Some(r) = relay.take().filter(|_| current()) {
        let spec = format!("{}:{}", r.socket.display(), local.display());
        let Ok(mut args) = machine.picks() else {
            return;
        };
        for option in [
            "BatchMode=yes",
            "ControlPath=none",
            "ExitOnForwardFailure=yes",
            "ServerAliveInterval=15",
            "StreamLocalBindMask=0177",
        ] {
            args.extend(["-o", option].map(str::to_owned));
        }
        args.extend(["-R", &spec, "--", &machine.target, "cat"].map(str::to_owned));
        let Ok((ours, theirs)) = UnixStream::pair() else {
            return;
        };
        let Ok(mut ssh) = shed_core::runner::over("ssh", args, OwnedFd::from(theirs), None) else {
            return;
        };
        lock(&held.link).proxy = Some(r.port);
        while current() && ssh.runs() {
            shed_core::clock::sleep(Duration::from_secs(1));
        }
        ssh.kill();
        ssh.wait();
        drop(ours);
        if held.dials.load(std::sync::atomic::Ordering::Relaxed) == dial {
            lock(&held.link).proxy = None;
        }
        if !current() {
            return;
        }
        shed_core::clock::sleep(Duration::from_secs(5));
        if !current() {
            return;
        }
        let mut calls = lock(&held.calls);
        relay =
            (calls.as_mut()).and_then(|c| c.call(Method::ProxyRelay, &serde_json::json!({})).ok());
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;
    use crate::registry::Registry;

    async fn refused(name: &str, record: &str) -> RpcError {
        let dir = crate::temp_dir(name);
        let providers = dir.join("providers");
        std::fs::create_dir_all(&providers).unwrap();
        std::fs::write(providers.join("keyonly.toml"), record).unwrap();
        let reg = Registry::load(&dir.join("state.json"), Path::new("shed.sock"), Vec::new());
        let registry = Arc::new(Mutex::new(reg.unwrap()));
        let params =
            serde_json::json!({"cwd": "/", "cmd": ["true"], "acp": "keyonly", "account": "work"});
        run_on(&registry, &Links::default(), "box", params)
            .await
            .unwrap_err()
    }

    #[tokio::test]
    async fn a_key_only_provider_with_a_balance_probe_is_known_to_a_run_on_a_machine() {
        let record = "id = \"keyonly\"\nagent = \"keyonly\"\n[balance]\nurl = \"http://127.0.0.1:9/b\"\n\
                      auth = \"Authorization: Bearer {token}\"\ncurrency = [\"c\"]\ntotal = [\"t\"]\nfresh = 600\n";
        let err = refused("proxy-key-only", record).await;
        assert_eq!(err.code, ErrorCode::AccountLocalOnly.code(), "{err}");
    }

    #[tokio::test]
    async fn a_proxy_that_no_environment_variable_reaches_refuses_a_run_on_a_machine() {
        for (n, vars) in [("", ""), ("K_URL", ""), ("", "K_KEY")].iter().enumerate() {
            let record = format!(
                "id = \"keyonly\"\nagent = \"keyonly\"\nconfig_dir_var = \"K_HOME\"\n[proxy]\n\
                 upstream = \"http://127.0.0.1:9\"\npaths = [\"/v1/\"]\nbase_url_var = \"{}\"\n\
                 key_var = \"{}\"\nauth = \"authorization: Bearer {{token}}\"\n",
                vars.0, vars.1
            );
            let err = refused(&format!("proxy-no-vars-{n}"), &record).await;
            assert_eq!(err.code, ErrorCode::AccountLocalOnly.code(), "{err}");
        }
    }
}
