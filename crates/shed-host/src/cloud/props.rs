use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use shed_cloud::ledger::{Ledger, State};
use shed_cloud::{
    Cloud, CloudError, CreateOrder, Limits, Machine, Provider, SpawnSpec, Start, TunnelSpec,
};
use shed_proto::CloudWorkspace;

use super::CloudOrder;
use crate::temp::temp_dir;

type Opened = Result<Cloud<Box<dyn Provider>>, CloudError>;
const _: fn(&CloudOrder) -> Opened = CloudOrder::open_cloud;

const KEYS: [&str; 3] = ["a", "b", "c"];
const MOST: usize = 2;
const TTL: u64 = 3_600;
const APPEARS: u64 = 20 * 60;
const DAY: u64 = 24 * 3_600;

thread_local!(static NOW: Cell<u64> = const { Cell::new(0) });

#[derive(Debug, Clone, Copy)]
enum Made {
    Ready,
    Broken,
    Refused,
    NotRun,
    Unclear(Option<u64>),
}

#[derive(Debug, Clone)]
enum Op {
    Wait(u64),
    Start(usize, Made),
    Crash(usize),
    Close(usize),
    Discard(usize),
    Vanish(usize),
    Fault(bool, bool),
    Sweep,
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let key = 0..KEYS.len();
    let made = prop_oneof![
        3 => Just(Made::Ready),
        1 => select(&[Made::Broken, Made::Refused, Made::NotRun][..]),
        2 => proptest::option::of(0..APPEARS).prop_map(Made::Unclear),
    ];
    let wait = prop_oneof![4 => 1..APPEARS, 2 => 1..TTL + 60, 1 => 1..2 * DAY];
    vec(
        prop_oneof![
            3 => wait.prop_map(Op::Wait),
            4 => (key.clone(), made).prop_map(|(key, made)| Op::Start(key, made)),
            1 => key.clone().prop_map(Op::Crash),
            1 => key.clone().prop_map(Op::Close),
            1 => key.clone().prop_map(Op::Discard),
            1 => key.prop_map(Op::Vanish),
            1 => (any::<bool>(), any::<bool>()).prop_map(|(delete, list)| Op::Fault(delete, list)),
            3 => Just(Op::Sweep),
        ],
        1..14,
    )
}

struct Vm {
    label: String,
    from: u64,
    until: u64,
}

struct Site {
    made: Made,
    keeps: bool,
    silent: bool,
    count: u64,
    vms: BTreeMap<String, Vm>,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<Site>>);

fn refusal(code: &str) -> CloudError {
    CloudError::Refusal {
        provider: "fake".to_owned(),
        command: "vm".to_owned(),
        code: Some(code.to_owned()),
        message: code.to_owned(),
    }
}

impl Fake {
    fn at<T>(&self, f: impl FnOnce(&mut Site) -> T) -> T {
        let mut site = self.0.lock().expect("lock");
        site.vms.retain(|_, vm| NOW.get() < vm.until);
        f(&mut site)
    }

    fn up(&self, id: &str) -> bool {
        self.at(|site| site.vms.get(id).is_some_and(|vm| vm.from <= NOW.get()))
    }

    fn labels(&self) -> BTreeSet<String> {
        self.at(|site| site.vms.values().map(|vm| vm.label.clone()).collect())
    }
}

impl Provider for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError> {
        self.at(|site| {
            let late = match site.made {
                Made::Ready | Made::Broken => 0,
                Made::Unclear(Some(late)) => late,
                Made::Unclear(None) => return Err(refusal("timeout")),
                Made::Refused => return Err(refusal("quota")),
                Made::NotRun => {
                    return Err(CloudError::NotRun {
                        program: "vm".to_owned(),
                        message: "not found".to_owned(),
                    });
                }
            };
            site.count += 1;
            let id = format!("vm-{}", site.count);
            let vm = Vm {
                label: order.label.to_owned(),
                from: NOW.get() + late,
                until: NOW.get() + late + order.ttl.as_secs(),
            };
            site.vms.insert(id.clone(), vm);
            match site.made {
                Made::Unclear(_) => Err(refusal("timeout")),
                _ => Ok(id),
            }
        })
    }

    fn exec(&self, id: &str, _: &str, _: Duration) -> Result<(i32, String), CloudError> {
        if !self.up(id) {
            return Err(refusal("not_found"));
        }
        let broken = self.at(|site| matches!(site.made, Made::Broken));
        Ok((i32::from(broken), "/root\n".to_owned()))
    }

    fn scp(&self, _: &str, _: &str, _: Duration) -> Result<(), CloudError> {
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), CloudError> {
        self.at(|site| {
            if site.keeps {
                return Err(refusal("busy"));
            }
            site.vms.remove(id);
            Ok(())
        })
    }

    fn exists(&self, id: &str) -> Result<bool, CloudError> {
        Ok(self.up(id))
    }

    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError> {
        self.at(|site| {
            if site.silent {
                return Err(refusal("network"));
            }
            let mine = |vm: &Vm| vm.label == label && vm.from <= NOW.get();
            let ids = site.vms.iter().filter(|(_, vm)| mine(vm));
            Ok(ids.map(|(id, _)| id.clone()).collect())
        })
    }

    fn ssh_command(&self, _: &str, _: &str) -> Result<SpawnSpec, CloudError> {
        Err(refusal("unused"))
    }

    fn tunnel_command(&self, _: &TunnelSpec<'_>) -> SpawnSpec {
        SpawnSpec::default()
    }
}

struct World {
    dir: PathBuf,
    site: Fake,
    cloud: Cloud<Fake>,
    ledger: Ledger,
    lanes: BTreeMap<usize, (Machine, u64)>,
    seen: BTreeMap<String, (State, Option<u64>)>,
}

fn rank(state: State) -> u8 {
    match state {
        State::Starting => 0,
        State::Up => 1,
        State::Doomed => 2,
        State::Gone => 3,
    }
}

impl World {
    fn new() -> Self {
        NOW.set(1_000_000);
        let dir = temp_dir("cloud-props");
        let site = Fake(Arc::new(Mutex::new(Site {
            made: Made::Ready,
            keeps: false,
            silent: false,
            count: 0,
            vms: BTreeMap::new(),
        })));
        let limits = Limits {
            size: "small".to_owned(),
            ttl: Duration::from_secs(TTL),
            max_machines: MOST,
        };
        let ledger = dir.join("ledger");
        Self {
            cloud: Cloud::open(&ledger, site.clone(), limits, || NOW.get()).expect("open"),
            ledger: Ledger::open(&ledger).expect("ledger"),
            site,
            dir,
            lanes: BTreeMap::new(),
            seen: BTreeMap::new(),
        }
    }

    fn start(&mut self, key: usize, made: Made) {
        self.site.at(|site| site.made = made);
        let scratch = CloudWorkspace::Scratch;
        let started = self.cloud.start(KEYS[key], scratch, &self.dir, None, &[]);
        if let Start::Ready(machine) = started {
            self.lanes.insert(key, (machine, NOW.get()));
        }
        self.site.at(|site| site.made = Made::Ready);
    }

    fn sweep(&mut self) -> Result<(), TestCaseError> {
        let young = |from: u64| NOW.get() - from < TTL;
        let held: Vec<String> = (self.lanes.values())
            .filter(|(machine, from)| young(*from) && self.site.up(&machine.id))
            .map(|(machine, _)| machine.id.clone())
            .collect();
        self.cloud.sweep(|_| false).expect("swept");
        for id in held {
            prop_assert!(self.site.up(&id), "a sweep took {} from its lane", id);
        }
        Ok(())
    }

    fn step(&mut self, op: &Op) -> Result<(), TestCaseError> {
        match *op {
            Op::Wait(secs) => NOW.set(NOW.get() + secs),
            Op::Start(key, made) => self.start(key, made),
            Op::Crash(key) => drop(self.lanes.remove(&key)),
            Op::Close(key) => {
                self.cloud.close(KEYS[key]).ok();
                self.lanes.remove(&key);
            }
            Op::Discard(key) => {
                self.cloud.discard(KEYS[key]).ok();
                self.lanes.remove(&key);
            }
            Op::Vanish(key) => {
                if let Some((machine, _)) = self.lanes.get(&key) {
                    self.site.at(|site| site.vms.remove(&machine.id));
                }
            }
            Op::Fault(keeps, silent) => {
                self.site
                    .at(|site| (site.keeps, site.silent) = (keeps, silent));
            }
            Op::Sweep => self.sweep()?,
        }
        self.holds()
    }

    fn holds(&mut self) -> Result<(), TestCaseError> {
        let records = self.ledger.read().expect("read");
        let left: Vec<_> = records.iter().filter(|r| r.state != State::Gone).collect();
        prop_assert!(left.len() <= MOST, "{} machines in use", left.len());
        for label in self.site.labels() {
            let known = left
                .iter()
                .any(|r| label.ends_with(&format!("={}", r.name)));
            prop_assert!(known, "{} runs and no record says so", label);
        }
        for key in KEYS {
            let live = left.iter().filter(|r| r.key == key && r.live()).count();
            prop_assert!(live <= 1, "{} live machines for {}", live, key);
        }
        let now: BTreeMap<_, _> = (records.iter())
            .map(|r| (r.name.clone(), (r.state, r.ended)))
            .collect();
        prop_assert_eq!(now.len(), records.len(), "a name is used twice");
        for (name, (was, ended)) in &self.seen {
            match now.get(name) {
                Some((state, _)) => prop_assert!(rank(*state) >= rank(*was), "{} came back", name),
                None => prop_assert!(
                    *was == State::Gone && ended.is_some_and(|t| NOW.get() - t >= DAY),
                    "{} was forgotten",
                    name
                ),
            }
        }
        self.seen = now;
        Ok(())
    }
}

proptest! {
    #[test]
    fn prop_no_cloud_machine_is_ever_lost_from_the_ledger_or_outlives_its_ttl(ops in ops()) {
        let mut world = World::new();
        for op in ops {
            world.step(&op)?;
        }
        world.step(&Op::Fault(false, false))?;
        world.step(&Op::Wait(TTL))?;
        world.step(&Op::Sweep)?;
        prop_assert!(world.site.labels().is_empty(), "a machine outlived its TTL");
        let records = world.ledger.read().expect("read");
        prop_assert!(records.iter().all(|r| r.state == State::Gone));
    }
}
