use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use shed_accounts::Store;
use shed_accounts::choice::Choice;
use shed_cloud::{Cloud, CloudError, Ledger, Provider as CloudProvider, Start, Swept};
use shed_core::clock;
use shed_proto::{
    CloudEnded, CloudInfo, CloudPlace, CloudWorkspace, ErrorCode, Provider, Reported, RpcError,
    RunParams, TerminalInfo,
};

pub(crate) use shed_host::cloud::on_vm;
use shed_host::cloud::{Closed, CloudOrder, TOLD, close, split_kept, vm_key, with_kept};
use tokio::sync::OwnedMutexGuard;

use crate::call::blocking;
use crate::config::{self, CloudConfig};
use crate::{Shared, lock, providers, proxy};

const SWEEP_EVERY: Duration = Duration::from_mins(1);

pub(crate) enum PreparedCloud {
    Cloud(Box<Ready>),
    FallbackHost(CloudInfo),
}

pub(crate) struct Ready {
    info: CloudInfo,
    order: CloudOrder,
    agent: String,
    account: String,
    pub(crate) auto: bool,
    hold: shed_cloud::Machine,
}

impl Ready {
    pub(crate) fn sign(
        self,
        state: &Path,
        (name, run): (&str, &str),
    ) -> Result<(CloudInfo, CloudOrder, shed_cloud::Machine), RpcError> {
        let (mut info, mut order) = (self.info, self.order);
        let who = (self.agent.as_str(), self.account.as_str());
        let (secret, key) = crate::flows::key::issue_local(state, (name, run), who, self.auto)?;
        (info.key_id, order.proxy_secret) = (Some(key.id), secret);
        Ok((info, order, self.hold))
    }
}

pub(crate) struct Reservation(Shared, String);

impl Reservation {
    pub(crate) fn of(registry: &Shared, run: &str) -> Self {
        Self(Arc::clone(registry), run.to_owned())
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        lock(&self.0).release(&self.1);
    }
}

pub(crate) struct Undo {
    order: CloudOrder,
    state: PathBuf,
    run: String,
}

impl Undo {
    pub(crate) fn of(prepared: Option<&PreparedCloud>, state: &Path, run: &str) -> Option<Self> {
        match prepared? {
            PreparedCloud::Cloud(ready) => Some(Self {
                order: ready.order.clone(),
                state: state.to_owned(),
                run: run.to_owned(),
            }),
            PreparedCloud::FallbackHost(_) => None,
        }
    }

    pub(crate) fn unless_on(self, ran: &Result<TerminalInfo, RpcError>) -> Option<Self> {
        let on = ran.as_ref().ok().and_then(|info| info.cloud.as_ref());
        let took = on.is_some_and(|c| c.place == CloudPlace::Cloud && c.name == self.order.vm_name);
        (!took).then_some(self)
    }

    pub(crate) async fn run(self) {
        let undone = blocking(move || {
            crate::flows::key::end_local(&self.state, &self.run);
            let cloud = self.order.open_cloud();
            cloud.and_then(|c| c.discard(&self.order.vm_key))
        });
        if let Ok(Err(e)) = undone.await {
            tell(&format!("the VM of a run that did not take it: {e}"));
        }
    }
}

#[derive(Default)]
struct Starting(Mutex<BTreeMap<String, Weak<tokio::sync::Mutex<()>>>>);

pub(crate) async fn turn(run: &str) -> OwnedMutexGuard<()> {
    let starting: Arc<Starting> = shed_core::host::own();
    let one = {
        let mut held = lock(&starting.0);
        held.retain(|_, one| one.strong_count() > 0);
        let one = held.get(run).and_then(Weak::upgrade).unwrap_or_default();
        held.insert(run.to_owned(), Arc::downgrade(&one));
        one
    };
    one.lock_owned().await
}

fn tell(what: &str) {
    writeln!(io::stderr(), "shed serve: cloud: {what}").ok();
}

pub(crate) fn last(was: Option<Reported>, closed: Closed) -> Option<Reported> {
    let note = was.as_ref().and_then(|r| r.note.clone());
    let (own, kept) = split_kept(note.as_deref());
    let kept = kept.filter(|_| !closed.landed);
    match closed.told {
        Some(told) => Some(Reported {
            state: "error".to_owned(),
            note: with_kept(Some(told), kept),
            ..Reported::default()
        }),
        None => was.map(|r| Reported {
            note: with_kept(own.map(str::to_owned), kept),
            ..r
        }),
    }
}

pub(crate) fn ended(info: &TerminalInfo, state: &Path) -> Option<CloudInfo> {
    let on = info.cloud.as_ref().filter(|_| on_vm(info))?;
    if on.ended.as_ref().is_some_and(|e| e.deleted) {
        return Some(on.clone());
    }
    let records = Ledger::open(&ledger_dir(state)).and_then(|l| l.read());
    let records = records.unwrap_or_default();
    let known = records.iter().find(|r| r.name == on.name);
    let unknown = || CloudEnded {
        machine: on.name.clone(),
        ..CloudEnded::default()
    };
    Some(CloudInfo {
        ended: Some(known.map_or_else(unknown, shed_cloud::Record::ended)),
        ..on.clone()
    })
}

#[must_use]
pub(crate) fn ledger_dir(state: &Path) -> PathBuf {
    state.with_file_name("cloud")
}

fn forbid_paths(provider: &Provider) -> Vec<String> {
    let mut out = Vec::new();
    let Some(base) = provider.default_folder.as_deref() else {
        return out;
    };
    let trimmed = base.trim_end_matches('/');
    if let Some(file) = provider
        .proxy
        .as_ref()
        .and_then(|p| p.oauth.as_ref())
        .map(|o| &o.file)
    {
        out.push(format!("{trimmed}/{file}"));
    }
    if let Some(file) = provider.credentials.as_ref().map(|c| &c.file) {
        let entry = format!("{trimmed}/{file}");
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out
}

fn open_from_config(
    state: &Path,
    cfg: &CloudConfig,
) -> Result<Cloud<Box<dyn CloudProvider>>, RpcError> {
    shed_cloud::open_cloud(
        &ledger_dir(state),
        &cfg.provider,
        cfg.provider_bin(),
        cfg.provider_api_key(),
        cfg.limits(),
        clock::unix_now,
    )
    .map(|cloud| cloud.sharing(cfg.shared_repos.clone()))
    .map_err(|e| RpcError::new(ErrorCode::Internal, format!("cloud ledger: {e}")))
}

fn host_fallback(cfg: &CloudConfig, p: &mut RunParams) -> PreparedCloud {
    p.cloud = None;
    PreparedCloud::FallbackHost(CloudInfo {
        place: CloudPlace::Host,
        name: cfg.host_display_name(),
        provider: None,
        workspace: None,
        key_id: None,
        ended: None,
    })
}

fn resolve_provider_and_account(
    registry: &Shared,
    state: &Path,
    providers_dir: &Path,
    p: &RunParams,
) -> Result<(Provider, String, bool), RpcError> {
    let Some(acp_id) = p.acp.as_deref() else {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            "cloud requires acp",
        ));
    };
    let catalog = providers::Catalog::load(providers_dir).0;
    let Some(provider) = catalog.by_id(acp_id).cloned() else {
        return Err(RpcError::new(
            ErrorCode::NoAccount,
            format!("{acp_id} has no provider record"),
        ));
    };
    if provider.proxy.is_none() {
        return Err(RpcError::new(
            ErrorCode::AccountLocalOnly,
            format!("{acp_id} has no [proxy] record for cloud runs"),
        ));
    }
    let store = Store::beside(state);
    let asked = p.account.clone().unwrap_or_else(|| "auto".to_owned());
    let (account, auto) = match Choice::from(asked.as_str()) {
        Choice::Named(name) => {
            proxy::named(&store, &provider, &name)?;
            (name, false)
        }
        Choice::Auto => (proxy::pick(registry, &store, &provider, None)?, true),
    };
    Ok((provider, account, auto))
}

fn build_ready(
    cfg: &CloudConfig,
    (state, control_dir): (&Path, &Path),
    machine: shed_cloud::Machine,
    key: String,
    (agent, account, auto): (String, String, bool),
) -> PreparedCloud {
    let info = CloudInfo {
        place: CloudPlace::Cloud,
        name: machine.name.clone(),
        provider: Some(cfg.provider.clone()),
        workspace: Some(machine.workspace),
        key_id: None,
        ended: None,
    };
    let order = CloudOrder {
        provider_name: cfg.provider.clone(),
        machine_id: machine.id.clone(),
        vm_name: machine.name.clone(),
        vm_key: key,
        workspace: machine.workspace,
        workdir: machine.workdir.clone(),
        proxy_socket: proxy::socket(control_dir),
        proxy_secret: String::new(),
        ledger_dir: ledger_dir(state),
        bin: cfg.provider_bin(),
        api_key: cfg.provider_api_key(),
        size: cfg.size.clone(),
        ttl_secs: cfg.ttl_mins.saturating_mul(60),
        max_machines: cfg.max_machines,
    };
    PreparedCloud::Cloud(Box::new(Ready {
        info,
        order,
        agent,
        account,
        auto,
        hold: machine,
    }))
}

fn shows_setup(
    registry: &Shared,
    p: RunParams,
    (cfg, workspace): (&CloudConfig, CloudWorkspace),
    source: &str,
) -> impl Fn(&str) + Send + Sync + 'static {
    let (registry, source) = (Arc::clone(registry), source.to_owned());
    let provider = cfg.provider.clone();
    move |vm| {
        let on = CloudInfo {
            place: CloudPlace::Cloud,
            name: vm.to_owned(),
            provider: Some(provider.clone()),
            workspace: Some(workspace),
            key_id: None,
            ended: None,
        };
        lock(&registry).prepare(p.clone(), on, &source);
    }
}

pub(crate) async fn prepare_run(
    registry: &Shared,
    p: &mut RunParams,
    source: &str,
) -> Result<Option<PreparedCloud>, RpcError> {
    let Some(cloud_run) = p.cloud.clone() else {
        return Ok(None);
    };
    let (state, config_path, providers_dir, control_dir) = {
        let reg = lock(registry);
        let control = reg
            .socket_path()
            .parent()
            .unwrap_or(Path::new("."))
            .to_owned();
        (
            reg.path.clone(),
            reg.config.clone(),
            reg.providers.clone(),
            control,
        )
    };
    let cfg =
        config::cloud(&config_path).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
    let fallback = cloud_run.fallback_local.unwrap_or(cfg.fallback_local);
    if !cfg.enabled {
        return if fallback {
            Ok(Some(host_fallback(&cfg, p)))
        } else {
            Err(RpcError::new(
                ErrorCode::InvalidParams,
                "cloud lanes are disabled; set [cloud] enabled = true in config.toml",
            ))
        };
    }
    let (provider, account_name, auto) =
        resolve_provider_and_account(registry, &state, &providers_dir, p)?;
    let mut on_account = p.clone();
    on_account.account = Some(account_name.clone());
    crate::lane::launch::lane(&mut on_account, &state, &providers_dir)?;
    let run_id = match p.id.clone() {
        Some(id) => id,
        None => shed_accounts::keys::random_hex(8)?,
    };
    p.id = Some(run_id.clone());
    let key = vm_key(&run_id);
    let forbid = forbid_paths(&provider);
    let (cwd, workspace, upstream) = (p.cwd.clone(), cloud_run.workspace, cloud_run.upstream);
    let (cfg_c, state_c, key_c) = (cfg.clone(), state.clone(), key.clone());
    let show = shows_setup(registry, on_account, (&cfg, workspace), source);
    let started = blocking(move || -> Result<Start, RpcError> {
        let cloud = open_from_config(&state_c, &cfg_c)?.preparing(cfg_c.setup.clone(), show);
        Ok(cloud.start(&key_c, workspace, &cwd, upstream.as_deref(), &forbid))
    })
    .await??;
    match started {
        Start::Ready(machine) => {
            p.account = Some(account_name.clone());
            let who = (provider.agent, account_name, auto);
            let at = (state.as_path(), control_dir.as_path());
            Ok(Some(build_ready(&cfg, at, machine, key, who)))
        }
        Start::Fallback(CloudError::AlreadyActive(_)) => Err(RpcError::new(
            ErrorCode::Internal,
            format!("run {run_id} still has a cloud VM; try again once it is deleted"),
        )),
        Start::Fallback(err @ (CloudError::Shared(_) | CloudError::Setup(_))) => {
            Err(RpcError::new(ErrorCode::InvalidParams, err))
        }
        Start::Fallback(err) if fallback => {
            tell(&format!(
                "run {run_id} is on this host, its VM did not start: {err}"
            ));
            Ok(Some(host_fallback(&cfg, p)))
        }
        Start::Fallback(err) => Err(RpcError::new(
            ErrorCode::Internal,
            format!("cloud VM start failed: {err}"),
        )),
    }
}

pub(crate) async fn end(registry: &Shared, info: &TerminalInfo) -> Closed {
    if !on_vm(info) {
        return Closed::default();
    }
    let (config, state) = {
        let reg = lock(registry);
        (reg.config.clone(), reg.path.clone())
    };
    let run = info.id.clone();
    let ended = blocking(move || {
        crate::flows::key::end_local(&state, &run);
        let cloud = match config::cloud(&config) {
            Ok(cfg) => open_from_config(&state, &cfg),
            Err(e) => return Closed::failed(e),
        };
        match cloud {
            Ok(cloud) => close(Ok(cloud), &vm_key(&run)),
            Err(e) => Closed::failed(e.message),
        }
    });
    let closed = ended.await.unwrap_or_else(|e| Closed::failed(e.message));
    if let Some(note) = &closed.told {
        tell(&format!("{}: {note}", info.name));
    }
    closed
}

pub(crate) fn spawn_sweeper(registry: &Shared) {
    let registry = Arc::clone(registry);
    tokio::spawn(async move {
        let mut last = Vec::new();
        loop {
            let held = Arc::clone(&registry);
            let swept = blocking(move || sweep(&held)).await.unwrap_or_default();
            for (name, why) in swept.left.iter().filter(|l| !last.contains(*l)) {
                tell(&format!("{name}: {why}"));
            }
            for note in &swept.notes {
                tell(note);
            }
            end_lanes_without(&registry, &swept).await;
            lock(&registry).vms_ended();
            last = swept.left;
            clock::rest(SWEEP_EVERY).await;
        }
    });
}

async fn end_lanes_without(registry: &Shared, swept: &Swept) {
    let lanes = lock(registry).lanes_without(swept);
    for (lane, live) in lanes {
        let ended = crate::serve::kill_run(registry, &lane.name, Some(&lane.id)).await;
        let info = ended.unwrap_or(lane);
        let note = info.reported.as_ref().and_then(|r| r.note.as_ref());
        if live && !note.is_some_and(|n| n.contains(TOLD)) {
            let why = format!("{TOLD}its VM reached ttl_mins and was deleted");
            lock(registry).left_behind(info, Closed::failed(why));
        }
    }
}

fn sweep(registry: &Shared) -> Swept {
    let (config, state) = {
        let reg = lock(registry);
        (reg.config.clone(), reg.path.clone())
    };
    let ledger = ledger_dir(&state);
    if !ledger.is_dir() {
        return Swept::default();
    }
    let runs = |run: &str| lock(registry).lane_on_vm(|id| id == run);
    crate::flows::key::end_lost(&state, runs);
    let swept = config::cloud(&config)
        .and_then(|cfg| open_from_config(&state, &cfg).map_err(|e| e.message))
        .and_then(|cloud| {
            let live = |key: &str| lock(registry).lane_on_vm(|id| vm_key(id) == key);
            cloud.sweep(live).map_err(|e| e.to_string())
        });
    swept.unwrap_or_else(|e| Swept {
        left: vec![("sweep".to_owned(), e)],
        ..Swept::default()
    })
}

#[cfg(test)]
mod tests {
    use super::{Closed, last};
    use shed_proto::Reported;

    #[test]
    fn a_closed_vm_leaves_no_kept_ref_the_branch_took_and_none_said_twice() {
        let said = |state: &str, note: Option<&str>| {
            Some(Reported {
                state: state.to_owned(),
                note: note.map(str::to_owned),
                ..Reported::default()
            })
        };
        let kept = "cloud sync: kept at refs/shed-cloud/abc";
        let was = || said("done", Some(&format!("end_turn; {kept}")));
        let closed = |told: Option<&str>, landed| Closed {
            told: told.map(str::to_owned),
            landed,
        };
        let landed = || closed(None, true);
        assert_eq!(last(was(), landed()), said("done", Some("end_turn")));
        assert_eq!(last(said("done", Some(kept)), landed()), said("done", None));
        assert_eq!(last(None, landed()), None);
        assert_eq!(last(was(), Closed::default()), was());
        let unsaved = "cloud: vm had uncommitted changes, which are lost";
        assert_eq!(
            last(was(), closed(Some(unsaved), true)),
            said("error", Some(unsaved))
        );
        let other = "cloud: kept at refs/shed-cloud/def";
        assert_eq!(
            last(was(), closed(Some(other), false)),
            said("error", Some(other))
        );
        let stuck = last(was(), closed(Some("cloud: it stays up"), false));
        assert_eq!(
            stuck,
            said("error", Some(&format!("cloud: it stays up; {kept}")))
        );
    }
}
