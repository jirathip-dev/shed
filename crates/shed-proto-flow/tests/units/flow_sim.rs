use crate::table as flows;

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::path::Path;

use shed_proto_flow::flow::{
    Flow, Step, Stuck, Table, Tracker, account, drain, key, link, machine, terminal,
};

const SEEDS: u64 = 48;
const STEPS: usize = 240;
const STARTS: [u64; 3] = [0, 1_765_000_000, u64::MAX - 400];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spec {
    Secs(u64),
    Every(u64),
    Rest,
}

fn spec(within: &str) -> Option<Spec> {
    match within {
        "=" => None,
        "rest" => Some(Spec::Rest),
        _ => Some(match within.strip_prefix("every ") {
            Some(secs) => Spec::Every(secs.parse().unwrap()),
            None => Spec::Secs(within.parse().unwrap()),
        }),
    }
}

fn is_action(act: &str) -> bool {
    !matches!(act, "-" | "never") && !act.starts_with("refuse ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    row: String,
    from: String,
    to: String,
    run: Option<String>,
    refuse: Option<String>,
    stuck: Option<String>,
    unexpected: bool,
}

struct Armed {
    row: usize,
    spec: Spec,
    due: u64,
    tries: u8,
}

struct Model<'a> {
    table: &'a flows::Flow,
    flow: Flow<String>,
    armed: Option<Armed>,
}

impl<'a> Model<'a> {
    fn new(table: &'a flows::Flow, now: u64) -> Self {
        let flow = Flow {
            state: table.start.clone(),
            since: now,
            row: String::new(),
            stuck: None,
        };
        Self {
            table,
            flow,
            armed: None,
        }
    }

    fn resume(table: &'a flows::Flow, kept: &Flow<String>) -> Self {
        let mut model = Self {
            table,
            flow: kept.clone(),
            armed: None,
        };
        if kept.stuck.is_none()
            && let Some(at) = table.rows.iter().position(|r| r.id == kept.row)
        {
            model.arm(at, kept.since);
        }
        model
    }

    fn due(&self) -> Option<u64> {
        self.armed.as_ref().map(|a| a.due)
    }

    fn find(&self, fact: &str) -> usize {
        let state = &self.flow.state;
        let mut hits = self.table.rows.iter().enumerate().filter(|(_, r)| {
            r.states.iter().any(|s| s == state) && r.facts.iter().any(|f| f == fact)
        });
        let (at, _) = hits.next().unwrap();
        assert!(hits.next().is_none(), "{state} on {fact} has two rows");
        at
    }

    fn seen(&self, at: usize, from: String, to: String) -> Seen {
        let row = &self.table.rows[at];
        Seen {
            row: row.id.clone(),
            from,
            to,
            run: is_action(&row.act).then(|| row.act.clone()),
            refuse: row.act.strip_prefix("refuse ").map(str::to_owned),
            stuck: None,
            unexpected: row.act == "never",
        }
    }

    fn on(&mut self, fact: &str, now: u64) -> Seen {
        let at = self.find(fact);
        let row = &self.table.rows[at];
        let from = self.flow.state.clone();
        let to = if row.next == "=" {
            from.clone()
        } else {
            row.next.clone()
        };
        if to != from {
            self.flow = Flow {
                state: to.clone(),
                since: now,
                row: row.id.clone(),
                stuck: None,
            };
        }
        self.arm(at, now);
        self.seen(at, from, to)
    }

    fn arm(&mut self, at: usize, now: u64) {
        let Some(spec) = spec(&self.table.rows[at].within) else {
            return;
        };
        self.armed = match spec {
            Spec::Secs(secs) | Spec::Every(secs) => Some(Armed {
                row: at,
                spec,
                due: now.saturating_add(secs),
                tries: 0,
            }),
            Spec::Rest => None,
        };
    }

    fn tick(&mut self, now: u64) -> Option<Seen> {
        let armed = self.armed.as_mut().filter(|a| a.due <= now)?;
        let at = armed.row;
        let row = &self.table.rows[at];
        let retry = row.owner == "shed" && is_action(&row.act);
        match armed.spec {
            Spec::Every(secs) => armed.due = now.saturating_add(secs),
            Spec::Secs(secs) if retry && armed.tries < 2 => {
                armed.tries += 1;
                armed.due = now.saturating_add(secs);
            }
            _ => {
                let why = row.or.clone();
                self.armed = None;
                self.flow.stuck = Some(Stuck {
                    why: why.clone(),
                    row: row.id.clone(),
                    since: now,
                });
                let mut gave_up = self.on("gave_up", now);
                gave_up.stuck = Some(why);
                return Some(gave_up);
            }
        }
        let state = self.flow.state.clone();
        Some(self.seen(at, state.clone(), state))
    }
}

fn snake(debug: &str, sep: char) -> String {
    let mut out = String::new();
    for c in debug.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(sep);
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn wire<S: serde::Serialize>(state: S) -> String {
    serde_json::to_value(state)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn fact_name<F: Debug>(fact: F) -> String {
    snake(&format!("{fact:?}"), '_')
}

fn observe<T: Table>(step: &Step<T>) -> Seen {
    Seen {
        row: step.row.id.to_owned(),
        from: wire(step.from),
        to: wire(step.to),
        run: step.run.map(|a| snake(&format!("{a:?}"), '-')),
        refuse: step.refuse.map(|e| e.name().to_owned()),
        stuck: step.stuck.map(str::to_owned),
        unexpected: step.unexpected,
    }
}

fn kept<T: Table>(tracker: &Tracker<T>) -> Flow<String> {
    let flow = tracker.kept();
    Flow {
        state: wire(flow.state),
        since: flow.since,
        row: flow.row,
        stuck: flow.stuck,
    }
}

#[derive(Default)]
struct Cover {
    rows: BTreeSet<String>,
    stuck: BTreeSet<String>,
    retries: u64,
    resumes: u64,
}

fn check<T: Table>(model: &Model, real: &Tracker<T>, at: &str) {
    assert_eq!(kept(real), model.flow, "{at}: kept");
    assert_eq!(real.due(), model.due(), "{at}: due");
    assert_eq!(wire(real.state()), model.flow.state, "{at}: state");
}

fn tick_at(rng: &mut Rng, now: u64, due: Option<u64>) -> u64 {
    let near = u64::try_from(rng.below(3)).unwrap();
    let at = match due {
        Some(due) => match rng.below(4) {
            0 => due.saturating_sub(1),
            1 => due,
            _ => due.saturating_add(near),
        },
        None => now.saturating_add(near),
    };
    at.max(now)
}

fn walk<T: Table>(table: &flows::Flow, seed: u64, start: u64, cover: &mut Cover) {
    let mut rng = Rng::new(seed);
    let mut now = start;
    let mut real = Tracker::<T>::new(now);
    let mut model = Model::new(table, now);
    check(&model, &real, &format!("{} seed {seed} new", table.name));
    for n in 0..STEPS {
        let at = format!("{} seed {seed} start {start} step {n}", table.name);
        match rng.below(10) {
            0..=5 => {
                let fact = T::FACTS[rng.below(T::FACTS.len())];
                now = now.saturating_add(u64::try_from(rng.below(40)).unwrap());
                let got = observe(&real.on(fact, now));
                let want = model.on(&fact_name(fact), now);
                assert_eq!(got, want, "{at}: on {fact:?} at {now}");
                cover.rows.insert(got.row);
            }
            6..=8 => {
                now = tick_at(&mut rng, now, real.due());
                let got = real.tick(now).as_ref().map(observe);
                let want = model.tick(now);
                assert_eq!(got, want, "{at}: tick at {now}");
                if let Some(got) = got {
                    match got.stuck {
                        Some(why) => cover.stuck.insert(format!("{}:{why}", table.name)),
                        None => cover.rows.insert(got.row),
                    };
                    cover.retries += u64::from(got.run.is_some());
                }
            }
            _ => {
                real = Tracker::<T>::resume(&real.kept());
                model = Model::resume(table, &model.flow);
                cover.resumes += 1;
            }
        }
        check(&model, &real, &at);
    }
}

fn simulate<T: Table>(tables: &[flows::Flow]) -> Cover {
    let name = wire(T::NAME);
    let table = tables.iter().find(|t| t.name == name).unwrap();
    assert_eq!(wire(T::START), table.start);
    let facts: Vec<String> = T::FACTS.iter().map(|f| fact_name(*f)).collect();
    let md: Vec<&str> = table.facts.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(facts, md, "{name}: facts");
    assert_eq!(fact_name(T::GAVE_UP), "gave_up");
    let ids: Vec<&str> = T::ROWS.iter().map(|r| r.id).collect();
    let md_ids: Vec<&str> = table.rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, md_ids, "{name}: rows");
    let mut cover = Cover::default();
    for seed in 1..=SEEDS {
        for start in STARTS {
            walk::<T>(table, seed, start, &mut cover);
        }
    }
    let never: Vec<&str> = md_ids
        .iter()
        .copied()
        .filter(|id| !cover.rows.contains(*id))
        .collect();
    assert!(never.is_empty(), "{name}: rows no walk fired: {never:?}");
    cover
}

#[test]
fn bug_837_every_flow_table_matches_its_md_on_seeded_schedules() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("flows");
    let tables = flows::load(&dir).unwrap();
    let covers = [
        simulate::<terminal::Terminal>(&tables),
        simulate::<link::Link>(&tables),
        simulate::<machine::Machine>(&tables),
        simulate::<drain::Drain>(&tables),
        simulate::<account::Account>(&tables),
        simulate::<key::Key>(&tables),
    ];
    let stuck: BTreeSet<&str> = covers
        .iter()
        .flat_map(|c| c.stuck.iter().map(String::as_str))
        .collect();
    for want in [
        "terminal:start-slow",
        "terminal:tree-left",
        "link:cut-stuck",
    ] {
        assert!(stuck.contains(want), "no walk gave up on {want}: {stuck:?}");
    }
    assert!(covers.iter().all(|c| c.resumes > 0));
    assert!(covers.iter().map(|c| c.retries).sum::<u64>() > 0);
}
