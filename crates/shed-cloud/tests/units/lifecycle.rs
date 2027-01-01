use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use shed_cloud::provider::{CreateOrder, SpawnSpec, TunnelSpec};
use shed_cloud::{Cloud, CloudError, Limits, Machine, Provider, Record, Start, State};
use shed_proto::CloudWorkspace;

use super::{NOW_CLOCK, TempDir, test_clock};

const TTL: u64 = 3600;
const MOST: usize = 2;
const KEYS: [&str; 3] = ["a", "b", "c"];
const DAY: u64 = 24 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    Well,
    NotRun,
    Refused,
    Unclear,
    UnclearNone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Exec,
    List,
    Delete,
    Lingers,
}

#[derive(Debug, Clone)]
enum Op {
    Start(usize, Made),
    Close(usize),
    Discard(usize),
    Sweep,
    Crash(usize),
    Restart,
    Vanish,
    Wait(u64),
    Faults(Vec<Fault>),
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let key = 0..KEYS.len();
    let made = prop_oneof![
        4 => Just(Made::Well),
        1 => Just(Made::NotRun),
        1 => Just(Made::Refused),
        1 => Just(Made::Unclear),
        1 => Just(Made::UnclearNone),
    ];
    let all = vec![Fault::Exec, Fault::List, Fault::Delete, Fault::Lingers];
    let faults = prop::sample::subsequence(all, 0..=4);
    let op = prop_oneof![
        4 => (key.clone(), made).prop_map(|(key, made)| Op::Start(key, made)),
        2 => key.clone().prop_map(Op::Close),
        1 => key.clone().prop_map(Op::Discard),
        3 => Just(Op::Sweep),
        2 => key.prop_map(Op::Crash),
        1 => Just(Op::Restart),
        1 => Just(Op::Vanish),
        3 => prop_oneof![1..60_u64, 600..5_000_u64, Just(DAY)].prop_map(Op::Wait),
        2 => faults.prop_map(Op::Faults),
    ];
    vec(op, 1..30)
}

struct Cloudy {
    next: u64,
    vms: BTreeMap<String, String>,
    made: Made,
    faults: Vec<Fault>,
}

#[derive(Clone)]
struct Failing(Arc<Mutex<Cloudy>>);

fn cut() -> CloudError {
    CloudError::Other("the line was cut".into())
}

fn refusal(code: &str) -> CloudError {
    CloudError::Refusal {
        provider: "fake".into(),
        command: "fake".into(),
        code: Some(code.into()),
        message: code.into(),
    }
}

impl Failing {
    fn on<T>(&self, look: impl FnOnce(&mut Cloudy) -> T) -> T {
        look(&mut self.0.lock().expect("lock"))
    }

    fn labels(&self) -> BTreeSet<String> {
        self.on(|c| c.vms.values().cloned().collect())
    }
}

impl Provider for Failing {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError> {
        self.on(|c| {
            if matches!(c.made, Made::Well | Made::Unclear) {
                c.next += 1;
                c.vms
                    .insert(format!("vm-{}", c.next), order.label.to_owned());
            }
            match c.made {
                Made::Well => Ok(format!("vm-{}", c.next)),
                Made::NotRun => Err(CloudError::NotRun {
                    program: "fake".into(),
                    message: "not there".into(),
                }),
                Made::Refused => Err(refusal("quota_exceeded")),
                Made::Unclear | Made::UnclearNone => Err(cut()),
            }
        })
    }

    fn exec(&self, id: &str, _: &str, _: Duration) -> Result<(i32, String), CloudError> {
        self.on(|c| match c.vms.contains_key(id) {
            false => Err(refusal("not_found")),
            true if c.faults.contains(&Fault::Exec) => Err(cut()),
            true => Ok((0, "/home/vm/workspace\n".to_owned())),
        })
    }

    fn scp(&self, _: &str, _: &str, _: Duration) -> Result<(), CloudError> {
        Err(cut())
    }

    fn delete(&self, id: &str) -> Result<(), CloudError> {
        self.on(|c| {
            if c.faults.contains(&Fault::Delete) {
                return Err(cut());
            }
            if !c.faults.contains(&Fault::Lingers) {
                c.vms.remove(id);
            }
            Ok(())
        })
    }

    fn exists(&self, id: &str) -> Result<bool, CloudError> {
        self.on(|c| {
            if c.faults.contains(&Fault::List) {
                return Err(cut());
            }
            Ok(c.vms.contains_key(id))
        })
    }

    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError> {
        self.on(|c| {
            if c.faults.contains(&Fault::List) {
                return Err(cut());
            }
            let ours = c.vms.iter().filter(|(_, l)| *l == label);
            Ok(ours.map(|(id, _)| id.clone()).collect())
        })
    }

    fn ssh_command(&self, _: &str, _: &str) -> Result<SpawnSpec, CloudError> {
        Err(cut())
    }

    fn tunnel_command(&self, _: &TunnelSpec<'_>) -> SpawnSpec {
        ("true".to_owned(), Vec::new(), BTreeMap::new())
    }
}

struct Lab {
    dir: TempDir,
    provider: Failing,
    cloud: Cloud<Failing>,
    held: BTreeMap<usize, Machine>,
}

fn opened(dir: &TempDir, provider: &Failing) -> Cloud<Failing> {
    let limits = Limits {
        size: "small".into(),
        ttl: Duration::from_secs(TTL),
        max_machines: MOST,
    };
    let at = dir.path().join("ledger");
    Cloud::open(&at, provider.clone(), limits, test_clock).expect("open")
}

impl Lab {
    fn new() -> Self {
        let (dir, faults) = (TempDir::new("lifecycle"), Vec::new());
        let provider = Failing(Arc::new(Mutex::new(Cloudy {
            next: 0,
            vms: BTreeMap::new(),
            made: Made::Well,
            faults,
        })));
        Self {
            cloud: opened(&dir, &provider),
            held: BTreeMap::new(),
            dir,
            provider,
        }
    }

    fn records(&self) -> Vec<Record> {
        let ledger = shed_cloud::Ledger::open(&self.dir.path().join("ledger"));
        ledger.expect("ledger").read().expect("read")
    }

    fn sweep(&self) -> shed_cloud::Swept {
        let live = |key: &str| self.held.keys().any(|k| KEYS[*k] == key);
        self.cloud.sweep(live).expect("sweep")
    }

    fn play(&mut self, op: &Op) {
        match op {
            Op::Start(key, made) => {
                self.provider.on(|c| c.made = *made);
                let folder = self.dir.path();
                let how = CloudWorkspace::Scratch;
                if let Start::Ready(machine) = self.cloud.start(KEYS[*key], how, folder, None, &[])
                {
                    self.held.insert(*key, machine);
                }
            }
            Op::Close(key) => {
                self.held.remove(key);
                self.cloud.close(KEYS[*key]).ok();
            }
            Op::Discard(key) => {
                self.held.remove(key);
                self.cloud.discard(KEYS[*key]).ok();
            }
            Op::Sweep => drop(self.sweep()),
            Op::Crash(key) => drop(self.held.remove(key)),
            Op::Restart => self.cloud = opened(&self.dir, &self.provider),
            Op::Vanish => drop(self.provider.on(|c| c.vms.pop_first())),
            Op::Wait(secs) => NOW_CLOCK.set(test_clock() + *secs),
            Op::Faults(faults) => self.provider.on(|c| c.faults.clone_from(faults)),
        }
    }
}

fn ended(records: &[Record]) -> BTreeSet<String> {
    let gone = records.iter().filter(|r| r.state == State::Gone);
    gone.map(|r| r.name.clone()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn prop_a_vm_that_may_cost_money_is_in_the_ledger_until_the_provider_has_none(ops in ops()) {
        let mut lab = Lab::new();
        let mut gone = BTreeSet::new();
        for op in ops {
            let up: Vec<_> = lab.held.iter().map(|(k, m)| (*k, m.id.clone())).collect();
            let sweeps = matches!(op, Op::Sweep);
            let there = lab.provider.labels();
            lab.play(&op);
            let records = lab.records();
            let known: BTreeSet<_> = records.iter()
                .filter(|r| r.state.held())
                .map(|r| format!("shed-cloud={}", r.name))
                .collect();
            let runs = lab.provider.labels();
            prop_assert!(runs.is_subset(&known), "{runs:?} runs, the ledger has {records:?}");
            prop_assert!(known.len() <= MOST, "{records:?}");
            for key in KEYS {
                let live = records.iter().filter(|r| r.key == key && r.live()).count();
                prop_assert!(live <= 1, "{key} has {live}: {records:?}");
            }
            let back = records.iter().find(|r| r.state.held() && gone.contains(&r.name));
            prop_assert!(back.is_none(), "{back:?} came back");
            gone.extend(ended(&records));
            for (key, id) in up.iter().filter(|_| sweeps) {
                let runs = lab.provider.on(|c| c.vms.contains_key(id));
                let Some(record) = records.iter().find(|r| r.id.as_ref() == Some(id)) else {
                    prop_assert!(!runs, "{key} runs with no record");
                    continue;
                };
                let young = test_clock() - record.created < TTL;
                let was = there.contains(&format!("shed-cloud={}", record.name));
                prop_assert!(!(young && was) || runs, "a sweep ended the live lane {key}");
            }
        }
        lab.held.clear();
        lab.provider.on(|c| c.faults.clear());
        for _ in 0..2 {
            lab.sweep();
            NOW_CLOCK.set(test_clock() + TTL);
        }
        prop_assert!(lab.provider.labels().is_empty(), "a sweep left a VM");
        let held: Vec<_> = lab.records().into_iter().filter(|r| r.state.held()).collect();
        prop_assert!(held.is_empty(), "{held:?}");
    }
}
