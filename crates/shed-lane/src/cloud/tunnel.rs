use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use shed_accounts::relay::Front;
use shed_cloud::{SpawnSpec, TunnelSpec, probe_script};
use shed_core::clock;
use shed_core::runner::{self, Outlet, Piped};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::task::JoinHandle;

use shed_host::call::blocking;
use shed_host::cloud::CloudOrder;
use shed_host::lock;

const READY: Duration = Duration::from_secs(90);
const PROBE: Duration = Duration::from_secs(20);
const REDIAL: Duration = Duration::from_secs(2);

type Said = Arc<Mutex<String>>;

pub(super) struct Tunnel {
    task: JoinHandle<()>,
    front: Front,
}

impl Tunnel {
    pub(super) fn port(&self) -> u16 {
        self.front.port()
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Child(Piped);

impl Drop for Child {
    fn drop(&mut self) {
        self.0.kill();
    }
}

async fn read(from: Option<Outlet>, said: &Said) {
    let Some(from) = from else {
        return;
    };
    let mut lines = BufReader::new(from).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if !line.trim().is_empty() {
            line.trim().clone_into(&mut lock(said));
        }
    }
}

async fn keep((program, args, env): SpawnSpec, said: Said) {
    loop {
        match runner::piped(&program, &args, Path::new("/"), (&[], &env)) {
            Ok(child) => {
                let mut child = Child(child);
                let (out, err) = (child.0.stdout.take(), child.0.stderr.take());
                tokio::join!(read(out, &said), read(err, &said));
                child.0.wait().await.ok();
            }
            Err(e) => *lock(&said) = e.to_string(),
        }
        clock::rest(REDIAL).await;
    }
}

pub(super) async fn open(order: &CloudOrder) -> Result<Tunnel, String> {
    let front = Front::to(&order.proxy_socket)
        .await
        .map_err(|e| format!("no port for the token proxy: {e}"))?;
    let cloud = order.open_cloud().map_err(|e| e.to_string())?;
    let spec = cloud.provider().tunnel_command(&TunnelSpec {
        id: &order.machine_id,
        port: front.port(),
    });
    let said = Said::default();
    let tunnel = Tunnel {
        task: tokio::spawn(keep(spec, Arc::clone(&said))),
        front,
    };
    let port = tunnel.port();
    let until = clock::now().checked_add(READY);
    loop {
        let on = order.clone();
        let probe = move || {
            let script = probe_script(port);
            let cloud = on.open_cloud()?;
            cloud.provider().exec(&on.machine_id, &script, PROBE)
        };
        let why = match blocking(probe).await {
            Ok(Ok((0, _))) => return Ok(tunnel),
            Ok(Ok(_)) => lock(&said).clone(),
            Ok(Err(e)) => e.to_string(),
            Err(e) => e.message,
        };
        if until.is_none_or(|t| clock::now() >= t) {
            return Err(format!("the VM cannot reach the token proxy: {why}"));
        }
        clock::rest(Duration::from_secs(1)).await;
    }
}
