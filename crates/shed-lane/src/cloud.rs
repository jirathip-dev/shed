mod tunnel;

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value};
use shed_accounts::env::Injected;
use shed_cloud::{BridgeConfig, CloudError};
use shed_core::clock;
use shed_proto::{CloudWorkspace, Provider};
use tokio::task::JoinHandle;

use shed_host::call::blocking;
use shed_host::cloud::{self, Closed, CloudOrder, kept_note};
use shed_host::lock;
use tunnel::Tunnel;
#[cfg(test)]
pub(crate) use tunnel::fake;
pub(crate) use tunnel::{Health, Way};

use crate::writer::Out;

const SYNC_EVERY: Duration = Duration::from_mins(5);
const LOOK: Duration = Duration::from_secs(30);

pub(crate) type Tell = Arc<dyn Fn(Out) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Syncer {
    order: CloudOrder,
    said: Arc<Mutex<String>>,
    tell: Tell,
}

impl Syncer {
    pub(crate) fn new(order: &CloudOrder, tell: &Tell) -> Option<Self> {
        (order.workspace == CloudWorkspace::Git).then(|| Self {
            order: order.clone(),
            said: Arc::default(),
            tell: Arc::clone(tell),
        })
    }

    pub(crate) async fn sync(self) {
        let brought = blocking(move || {
            let cloud = self.order.open_cloud();
            let brought = cloud.and_then(|c| c.bring_back(&self.order.vm_key, &[]));
            (self, brought)
        });
        let Ok((this, brought)) = brought.await else {
            return;
        };
        let kept = brought.as_ref().map_or_else(kept_note, |_| None);
        if brought.is_ok() || kept.is_some() {
            (this.tell)(Out::Kept(kept));
        }
        let why = match brought {
            Ok(_) | Err(CloudError::Lost) => String::new(),
            Err(e) => format!("shed: cloud sync: {e}"),
        };
        let was = std::mem::replace(&mut *lock(&this.said), why.clone());
        if !why.is_empty() && was != why {
            (this.tell)(Out::Say(why));
        }
    }

    async fn repeat(self) {
        loop {
            clock::rest(SYNC_EVERY).await;
            self.clone().sync().await;
        }
    }
}

pub(crate) struct Vm {
    order: CloudOrder,
    cfg: BridgeConfig,
    tunnel: Tunnel,
    syncing: Option<JoinHandle<()>>,
}

impl Drop for Vm {
    fn drop(&mut self) {
        if let Some(task) = &self.syncing {
            task.abort();
        }
    }
}

impl Vm {
    pub(crate) async fn open(
        order: &CloudOrder,
        (rules, program): (&Provider, Option<&String>),
        (tell, syncer): (Tell, Option<Syncer>),
    ) -> Result<Self, String> {
        if let Some(program) = program.cloned() {
            let on = order.clone();
            let found = blocking(move || {
                let at = (program.as_str(), on.workdir.as_path());
                let cloud = on.open_cloud()?;
                shed_cloud::find_program(cloud.provider(), &on.machine_id, at, LOOK)
            });
            if let Ok(Err(e @ CloudError::NoProgram(_))) = found.await {
                return Err(e.to_string());
            }
        }
        let tunnel = tunnel::open(order, tell).await?;
        let cfg = BridgeConfig {
            machine_id: order.machine_id.clone(),
            workdir: order.workdir.clone(),
            port: tunnel.port(),
            proxy_secret: order.proxy_secret.clone(),
            provider: rules.clone(),
            remote_cmd: Vec::new(),
            picks: Vec::new(),
        };
        Ok(Self {
            order: order.clone(),
            cfg,
            tunnel,
            syncing: syncer.map(|s| tokio::spawn(s.repeat())),
        })
    }

    pub(crate) fn agent(
        &self,
        cmd: &[String],
        picks: &[(String, String)],
    ) -> Result<(Vec<String>, Injected, String), String> {
        let cfg = BridgeConfig {
            remote_cmd: cmd.to_vec(),
            picks: picks.to_vec(),
            ..self.cfg.clone()
        };
        let cloud = self.order.open_cloud().map_err(|e| e.to_string())?;
        let ((program, args, set), first) = shed_cloud::agent_command(cloud.provider(), &cfg)
            .map_err(|e| format!("the VM's agent: {e}"))?;
        let line = [vec![program], args].concat();
        let set: BTreeMap<String, String> = set;
        let account = Injected {
            set,
            ..Injected::default()
        };
        Ok((line, account, first))
    }

    pub(crate) fn way(&self) -> Way {
        self.tunnel.way()
    }

    pub(crate) async fn lost(&self) -> String {
        self.tunnel.lost().await
    }

    pub(crate) async fn cut_off(&self) -> Option<String> {
        if self.way().check().await != Health::Broken {
            return None;
        }
        let order = self.order.clone();
        let there = blocking(move || {
            let cloud = order.open_cloud()?;
            cloud.provider().exists(&order.machine_id)
        });
        let gone = matches!(there.await, Ok(Ok(false)));
        (!gone).then(|| self.tunnel.gave_up("the agent's connection ended"))
    }

    pub(crate) fn auth(&self) -> Option<(String, Option<Map<String, Value>>)> {
        shed_cloud::acp_authenticate(&self.cfg)
    }

    pub(crate) fn workdir(&self) -> &Path {
        &self.order.workdir
    }

    pub(crate) fn local_dir(&self) -> &Path {
        &self.order.ledger_dir
    }
}

pub(crate) fn hold(order: &CloudOrder) -> Option<File> {
    let cloud = order.open_cloud().ok()?;
    for _ in 0..50 {
        if let Ok(Some(file)) = cloud.acquire_hold(&order.vm_name) {
            return Some(file);
        }
        clock::sleep(Duration::from_millis(20));
    }
    None
}

pub(crate) async fn finish(order: &CloudOrder, hold: Option<File>) -> Closed {
    let order = order.clone();
    let closed = blocking(move || {
        let closed = cloud::close(order.open_cloud(), &order.vm_key);
        drop(hold);
        closed
    });
    closed.await.unwrap_or_else(|e| Closed::failed(e.message))
}
