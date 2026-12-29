use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use shed_accounts::proxy::NO_KEY;
use shed_accounts::relay::Front;
use shed_cloud::{SpawnSpec, TunnelSpec, free_port_script, probe_script, tunnel_ends};
use shed_core::clock;
use shed_core::runner::{self, Outlet, Piped};
use shed_proto::{EventKind, TunnelBreak, TunnelState};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use shed_host::call::blocking;
use shed_host::cloud::CloudOrder;
use shed_host::lock;

use super::Tell;
use crate::writer::Out;

const READY: Duration = Duration::from_secs(90);
const PROBE: Duration = Duration::from_secs(20);
const REDIAL: Duration = Duration::from_secs(2);
const SLOWEST: Duration = Duration::from_secs(16);
const EVERY: Duration = Duration::from_secs(30);
const AGAIN: Duration = Duration::from_secs(1);
const UNREACHED: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_secs(30);
const FAILS: u32 = 2;
const SPARE: Duration = Duration::from_secs(10);
const GIVE_UP: Duration = Duration::from_mins(10);

type Said = Arc<Mutex<String>>;

#[derive(Clone, Copy, Default)]
struct Seen {
    up: bool,
    broke: Option<(Instant, TunnelBreak)>,
    breaks: u32,
    worked: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Health {
    Works,
    Broken,
    Unknown,
}

#[derive(Clone)]
pub(crate) struct Way {
    seen: watch::Receiver<Seen>,
    asked: Arc<Notify>,
    port: u16,
    budget: Duration,
}

impl Way {
    fn broke(&self) -> Option<TunnelBreak> {
        self.seen.borrow().broke.map(|(_, why)| why)
    }

    pub(crate) fn broken(&self) -> bool {
        self.broke().is_some()
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn breaks(&self) -> u32 {
        self.seen.borrow().breaks
    }

    pub(crate) fn ask(&self) -> Instant {
        let asked = clock::tokio_now();
        self.asked.notify_one();
        asked
    }

    pub(crate) async fn ruled(&mut self, asked: Instant, breaks: u32) -> Health {
        let broke = |s: &Seen| s.broke.is_some() || s.breaks != breaks;
        let worked = |s: &Seen| s.worked.is_some_and(|at| at >= asked);
        let ruled = async {
            let seen = self.seen.wait_for(|s| broke(s) || worked(s)).await;
            seen.map(|s| broke(&s))
        };
        match clock::timeout_at(asked + self.budget, ruled).await {
            Ok(Ok(true)) => Health::Broken,
            Ok(Ok(false)) => Health::Works,
            Ok(Err(_)) | Err(_) => Health::Unknown,
        }
    }

    pub(crate) async fn check(&mut self) -> Health {
        let breaks = self.breaks();
        self.ruled(self.ask(), breaks).await
    }

    pub(crate) async fn turned(&mut self, from: bool) -> Health {
        let turned = self.seen.wait_for(|s| s.broke.is_some() != from).await;
        if turned.is_err() {
            drop(turned);
            return std::future::pending().await;
        }
        if from { Health::Works } else { Health::Broken }
    }
}

pub(super) struct Tunnel {
    task: JoinHandle<()>,
    front: Front,
    way: Way,
    tell: Tell,
}

impl Tunnel {
    pub(super) fn port(&self) -> u16 {
        self.front.port()
    }

    pub(super) fn way(&self) -> Way {
        self.way.clone()
    }

    pub(super) async fn lost(&self) -> String {
        let mut seen = self.way.seen.clone();
        loop {
            let broke = seen.wait_for(|s| s.broke.is_some()).await;
            let Some((at, _)) = broke.ok().and_then(|s| s.broke) else {
                return std::future::pending().await;
            };
            let back = seen.wait_for(|s| s.broke.is_none_or(|(b, _)| b != at));
            if clock::timeout_at(at + GIVE_UP, back).await.is_err() {
                let mins = GIVE_UP.as_secs() / 60;
                return self.gave_up(&format!("shed could not open it again for {mins} minutes"));
            }
        }
    }

    pub(super) fn gave_up(&self, then: &str) -> String {
        let why = self.way.broke();
        tell(&self.tell, TunnelState::Lost, why);
        let why = why.map_or("the tunnel broke", words);
        format!("lost the way to the model: {why}, and {then}")
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn words(why: TunnelBreak) -> &'static str {
    match why {
        TunnelBreak::Ended => "the tunnel ended",
        TunnelBreak::Silent => "the tunnel carried nothing",
        TunnelBreak::Unreachable => "the cloud machine did not answer",
    }
}

fn tell(to: &Tell, state: TunnelState, why: Option<TunnelBreak>) {
    let at_ms = clock::unix_ms();
    to(Out::Emit(EventKind::Tunnel { state, why, at_ms }));
}

struct Child(Option<Piped>);

impl Drop for Child {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            child.kill();
        }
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

struct Keeper {
    order: CloudOrder,
    spec: SpawnSpec,
    port: u16,
    said: Said,
    ends: Mutex<Vec<String>>,
    seen: watch::Sender<Seen>,
    asked: Arc<Notify>,
    tell: Tell,
}

impl Keeper {
    async fn keep(self) {
        let (program, args, env) = &self.spec;
        let (mut pause, mut breaks) = (REDIAL, 0);
        loop {
            match runner::piped(program, args, Path::new("/"), (&[], env)) {
                Ok(child) => self.mind(Child(Some(child))).await,
                Err(e) => {
                    *lock(&self.said) = e.to_string();
                    self.broke(TunnelBreak::Ended);
                }
            }
            let seen = *self.seen.borrow();
            let same = seen.broke.is_some() && seen.breaks == breaks;
            pause = if same {
                (pause * 2).min(SLOWEST)
            } else {
                REDIAL
            };
            breaks = seen.breaks;
            clock::rest(pause).await;
            let ends = lock(&self.ends).clone();
            if !ends.is_empty() {
                self.on_vm(free_port_script(self.port, &ends)).await.ok();
            }
        }
    }

    async fn mind(&self, mut child: Child) {
        let Some(piped) = &mut child.0 else {
            return;
        };
        let (out, err) = (piped.stdout.take(), piped.stderr.take());
        let ended = async {
            tokio::join!(read(out, &self.said), read(err, &self.said));
            piped.wait().await.ok();
        };
        tokio::select! {
            () = ended => self.broke(TunnelBreak::Ended),
            () = self.fails() => {
                let child = child.0.take();
                blocking(move || child.map(crate::stop)).await.ok();
            }
        }
    }

    async fn fails(&self) {
        let (dialed, mut failed) = (clock::tokio_now(), 0);
        loop {
            let was_up = self.seen.borrow().up;
            let began = clock::tokio_now();
            let look = self.look().await;
            let pause = match look {
                None => {
                    failed = 0;
                    self.up(began);
                    EVERY
                }
                Some(why) => {
                    failed += 1;
                    let broke = was_up && failed >= FAILS;
                    if broke || !was_up {
                        self.broke(why);
                    }
                    let late = !was_up && clock::tokio_now() - dialed >= SETTLE;
                    if why == TunnelBreak::Silent && (broke || late) {
                        return;
                    }
                    if why == TunnelBreak::Silent || was_up {
                        AGAIN
                    } else {
                        UNREACHED
                    }
                }
            };
            tokio::select! {
                () = clock::rest(pause) => {}
                () = self.asked.notified() => {}
            }
        }
    }

    async fn on_vm(&self, script: String) -> Result<(i32, String), String> {
        let on = self.order.clone();
        let ran = blocking(move || {
            let cloud = on.open_cloud()?;
            cloud.provider().exec(&on.machine_id, &script, PROBE)
        });
        match ran.await {
            Ok(Ok(answer)) => Ok(answer),
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => Err(e.message),
        }
    }

    async fn look(&self) -> Option<TunnelBreak> {
        match self.on_vm(probe_script(self.port, NO_KEY)).await {
            Ok((0, said)) => {
                *lock(&self.ends) = tunnel_ends(&said);
                None
            }
            Ok(_) => Some(TunnelBreak::Silent),
            Err(why) => {
                *lock(&self.said) = why;
                Some(TunnelBreak::Unreachable)
            }
        }
    }

    fn up(&self, began: Instant) {
        let was = self.seen.borrow().broke;
        self.seen.send_modify(|s| {
            (s.up, s.broke) = (true, None);
            s.worked = Some(began);
        });
        if was.is_some() {
            tell(&self.tell, TunnelState::Restored, None);
            let line = "shed: the way to the model works again";
            (self.tell)(Out::Say(line.to_owned()));
        }
    }

    fn broke(&self, why: TunnelBreak) {
        if !self.seen.borrow().up {
            return self.seen.send_modify(|s| {
                if let Some((_, was @ TunnelBreak::Unreachable)) = &mut s.broke {
                    *was = why;
                }
            });
        }
        self.seen.send_modify(|s| {
            (s.up, s.broke) = (false, Some((clock::tokio_now(), why)));
            s.breaks = s.breaks.wrapping_add(1);
        });
        tell(&self.tell, TunnelState::Broken, Some(why));
        let why = words(why);
        let line = format!("shed: the way to the model broke ({why}); shed opens it again");
        (self.tell)(Out::Say(line));
    }
}

pub(super) async fn open(order: &CloudOrder, tell: Tell) -> Result<Tunnel, String> {
    let front = Front::to(&order.proxy_socket)
        .await
        .map_err(|e| format!("no port for the token proxy: {e}"))?;
    let cloud = order.open_cloud().map_err(|e| e.to_string())?;
    let port = front.port();
    let spec = cloud.provider().tunnel_command(&TunnelSpec {
        id: &order.machine_id,
        port,
    });
    let budget = cloud.provider().exec_limit(PROBE) * (FAILS + 1) + AGAIN + SPARE;
    let (said, asked) = (Said::default(), Arc::<Notify>::default());
    let (seen, shown) = watch::channel(Seen::default());
    let keeper = Keeper {
        order: order.clone(),
        spec,
        port,
        said: Arc::clone(&said),
        ends: Mutex::default(),
        seen,
        asked: Arc::clone(&asked),
        tell: Arc::clone(&tell),
    };
    let tunnel = Tunnel {
        task: tokio::spawn(keeper.keep()),
        front,
        way: Way {
            seen: shown,
            asked,
            port,
            budget,
        },
        tell,
    };
    let mut seen = tunnel.way.seen.clone();
    if clock::timeout(READY, seen.wait_for(|s| s.up)).await.is_ok() {
        return Ok(tunnel);
    }
    let why = lock(&said).clone();
    Err(format!("the VM cannot reach the token proxy: {why}"))
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;

    pub(crate) struct Looks(watch::Sender<Seen>);

    impl Looks {
        pub(crate) fn way(budget: Duration) -> (Way, Self) {
            let (seen, shown) = watch::channel(Seen::default());
            let way = Way {
                seen: shown,
                asked: Arc::default(),
                port: 4000,
                budget,
            };
            (way, Self(seen))
        }

        pub(crate) fn worked(&self, began: Instant) {
            self.0
                .send_modify(|s| (s.up, s.broke, s.worked) = (true, None, Some(began)));
        }

        pub(crate) fn broke(&self) {
            self.0.send_modify(|s| {
                (s.up, s.broke) = (false, Some((clock::tokio_now(), TunnelBreak::Silent)));
                s.breaks += 1;
            });
        }
    }
}
