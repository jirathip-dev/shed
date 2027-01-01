use super::{Change, Entry};
use crate::call::invalid;
use crate::lane::sessions;
use crate::registry::{On, Registry, not_found};
use shed_accounts::store::DEFAULT;
use shed_proto::flow::terminal::Fact;
use shed_proto::{AcpSession, AcpUsage, EmitParams, EventKind, Phase, RpcError, Usage};
use std::path::Path;
use std::time::Instant;

impl Registry {
    pub(crate) fn emit_only(&mut self, mut p: EmitParams) -> Result<Option<After>, RpcError> {
        accepted(&p.kind)?;
        shed_host::older::unzero(shed_host::older::usage(&mut p.kind));
        p.name = self.named(&p.name);
        self.live(&p.name)?;
        let entry = self
            .entries
            .get_mut(&p.name)
            .ok_or_else(|| not_found(&p.name))?;
        let named = entry.unstamped && matches!(p.kind, EventKind::Session(_));
        let ready = !p.replay
            && matches!(
                p.kind,
                EventKind::Phase {
                    phase: Phase::Ready,
                    ..
                }
            );
        let after = self.log.append(entry, Change::Emit(p.kind, p.replay));
        if ready {
            self.fact(&p.name, Fact::Ready)?;
        }
        if named {
            self.stamp_session(&p.name, sessions::BRIEF);
        }
        Ok(after)
    }

    #[cfg(test)]
    pub(crate) fn emit(&mut self, p: EmitParams) -> Result<(), RpcError> {
        if let Some(after) = self.emit_only(p)? {
            after.run(&self.providers, &self.path);
        }
        Ok(())
    }
}

pub(super) type Noted = (bool, Option<After>);

pub(crate) enum After {
    Timed {
        agent: String,
        ready_ms: u64,
        first_token_ms: u64,
    },
    Spent {
        on: On,
        was: Option<Box<AcpUsage>>,
        now: Box<AcpUsage>,
    },
    Quota {
        on: On,
        usage: Usage,
    },
    Models {
        on: (String, String),
        models: Vec<[String; 2]>,
    },
}

impl After {
    pub(crate) fn run(self, providers: &Path, path: &Path) {
        match self {
            Self::Timed {
                agent,
                ready_ms,
                first_token_ms,
            } => {
                crate::providers::record_timing(path, &agent, ready_ms, first_token_ms).ok();
            }
            Self::Spent { on, was, now } => {
                let id = on.id(path);
                let on = (on.acp.as_str(), on.name.as_str(), id.as_deref());
                crate::accounts::spent(
                    providers,
                    path,
                    on,
                    was.as_deref(),
                    &now,
                    &shed_accounts::check::today(),
                )
                .ok();
            }
            Self::Quota { on, usage } => {
                let id = on.id(path);
                let on = (on.acp.as_str(), on.name.as_str(), id.as_deref());
                crate::accounts::quota(providers, path, on, usage).ok();
            }
            Self::Models {
                on: (acp, name),
                models,
            } => {
                let seen = shed_core::clock::unix_ms();
                crate::models::record(path, (&acp, &name), &models, seen).ok();
            }
        }
    }
}

fn accepted(kind: &EventKind) -> Result<(), RpcError> {
    if !kind.is_acp() && !matches!(kind, EventKind::Account { .. }) {
        return Err(invalid("emit takes only ACP events"));
    }
    Ok(())
}

fn ms(since: Instant, now: Instant) -> u64 {
    let took = now.saturating_duration_since(since).as_millis();
    u64::try_from(took).unwrap_or(u64::MAX)
}

pub(super) fn known(entry: &Entry, kind: &EventKind) -> bool {
    let open = |id: &str| {
        let session = entry.info.session.as_ref();
        session.is_some_and(|s| s.questions.iter().any(|q| q.id == id))
    };
    match kind {
        EventKind::Question(q) => open(&q.id) || entry.closed.contains(&q.id),
        EventKind::QuestionClosed { id, .. } => !open(id),
        _ => false,
    }
}

pub(super) fn note(entry: &mut Entry, kind: &mut EventKind, replay: bool, now: Instant) -> Noted {
    match kind {
        EventKind::Turn { agent, .. } => turn(entry, std::mem::take(agent), replay, now),
        EventKind::Session(s) if !replay => session(entry, s, now),
        EventKind::Reply { .. } if !replay => reply(entry),
        EventKind::Account {
            account: to,
            account_id,
            ..
        } if !replay => account(entry, to, account_id.clone()),
        EventKind::Mode { mode } => {
            let session = entry.held.info.session.get_or_insert_default();
            let save = session.mode.as_ref() != Some(mode);
            session.mode = Some(mode.clone());
            (save, None)
        }
        EventKind::Usage(u) => usage(entry, u, replay),
        EventKind::Quota(u) => quota(entry, u, replay),
        EventKind::Text { .. } if !replay => text(entry, now),
        EventKind::Question(question) if !replay => {
            let session = entry.held.info.session.get_or_insert_default();
            session.questions.push((**question).clone());
            (true, None)
        }
        EventKind::QuestionClosed { id, .. } if !replay => {
            let session = entry.held.info.session.get_or_insert_default();
            session.questions.retain(|q| q.id != *id);
            entry.closed.insert(id.clone());
            (true, None)
        }
        _ => (false, None),
    }
}

fn turn(entry: &mut Entry, agent: Vec<i32>, replay: bool, now: Instant) -> Noted {
    if !replay {
        entry.agent = Some(agent.into_iter().collect());
        entry.prompted = entry.prompted.or(Some(now));
    }
    (false, None)
}

fn session(entry: &mut Entry, s: &AcpSession, now: Instant) -> Noted {
    let old = entry.held.info.session.clone().unwrap_or_default();
    let new = AcpSession {
        turn_ended: old.turn_ended,
        ready_ms: (old.ready_ms).or_else(|| entry.started.map(|since| ms(since, now))),
        first_token_ms: old.first_token_ms,
        ..s.clone()
    };
    let save = (entry.held.info.session)
        .replace(new.clone())
        .is_none_or(|old| old != new);
    let reported = (s.driver == "acp" && !s.models.is_empty()).then_some(());
    let after = (entry.held.info.acp.clone())
        .zip(reported)
        .map(|(acp, ())| {
            let account = (entry.held.info.account.clone()).unwrap_or_else(|| DEFAULT.to_owned());
            After::Models {
                on: (acp, account),
                models: s.models.clone(),
            }
        });
    (save, after)
}

fn reply(entry: &mut Entry) -> Noted {
    entry.held.info.session.get_or_insert_default().turn_ended = Some(shed_core::clock::unix_now());
    (true, None)
}

fn account(entry: &mut Entry, account: &str, id: Option<String>) -> Noted {
    entry.held.info.account = Some(account.to_owned());
    entry.held.account_id = id;
    (true, None)
}

fn usage(entry: &mut Entry, u: &AcpUsage, replay: bool) -> Noted {
    let on = (On::of(entry)).filter(|_| !replay && entry.info.account.is_some());
    let was = (entry.held.info)
        .session
        .get_or_insert_default()
        .usage
        .replace(u.clone());
    let after = on.map(|on| After::Spent {
        on,
        was: was.map(Box::new),
        now: Box::new(u.clone()),
    });
    (!replay, after)
}

fn quota(entry: &Entry, u: &Usage, replay: bool) -> Noted {
    let after = (On::of(entry)).filter(|_| !replay).map(|on| After::Quota {
        on,
        usage: u.clone(),
    });
    (false, after)
}

fn text(entry: &mut Entry, now: Instant) -> Noted {
    let session = entry.held.info.session.get_or_insert_default();
    if session.first_token_ms.is_some() {
        return (false, None);
    }
    let first = entry.prompted.map(|since| ms(since, now));
    session.first_token_ms = first;
    let after = (entry.held.info.acp.clone())
        .zip(session.ready_ms.zip(first))
        .map(|(agent, (ready_ms, first_token_ms))| After::Timed {
            agent,
            ready_ms,
            first_token_ms,
        });
    (first.is_some(), after)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use serde_json::{Value, json};
    use shed_accounts::Store;
    use shed_core::Terminal;
    use shed_proto::{
        AccountAdd, AcpSession, AcpUsage, EmitParams, EventKind, ModelsParams, Tokens,
    };

    use super::{Registry, sessions};
    use crate::registry::tests::{dir, sleeper};

    const PRICED: &str = "id = \"key\"\nagent = \"key\"\ntoken_var = \"KEY_API_KEY\"\n[price]\n\
                          currency = \"USD\"\ninput = 2.0\ncache_read = 0.5\ncache_write = 1.0\noutput = 8.0\n";

    fn registry(name: &str, record: &str) -> (Registry, Store) {
        let path = dir(name).join("state.json");
        let reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        fs::create_dir_all(&reg.providers).unwrap();
        fs::write(reg.providers.join("key.toml"), record).unwrap();
        (reg, Store::beside(&path))
    }

    fn account(reg: &mut Registry, store: &Store, name: &str) -> Arc<Terminal> {
        let key = reg.path.with_file_name(format!("{name}.key"));
        fs::write(&key, "sk-test").unwrap();
        fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
        let catalog = reg.catalog();
        let add = AccountAdd {
            provider: "key".into(),
            name: name.into(),
            folder: None,
            token_file: Some(key),
            machine: None,
        };
        let key = catalog.by_id("key").unwrap();
        store.add(key, &add).unwrap();
        let lane = format!("lane-{name}");
        let term = sleeper(reg, &lane);
        let entry = reg.entries.get_mut(&lane).unwrap();
        (entry.held.info.acp, entry.held.info.account) = (Some("key".into()), Some(name.into()));
        entry.held.account_id = store.reading(key, name).id;
        term
    }

    fn used(reg: &mut Registry, name: &str, input: u64, output: u64, cost: Option<f64>) {
        let usage = AcpUsage {
            used: None,
            size: None,
            cost: cost.map(|c| json!({"amount": c, "currency": "USD"})),
            turn: None,
            total: Some(Tokens {
                input,
                output,
                ..Tokens::default()
            }),
        };
        let kind = EventKind::Usage(usage);
        let p = EmitParams {
            name: format!("lane-{name}"),
            kind,
            replay: false,
        };
        reg.emit(p).unwrap();
    }

    fn spend(reg: &Registry, store: &Store, name: &str) -> Value {
        let catalog = reg.catalog();
        let account = store.account(catalog.by_id("key").unwrap(), name).unwrap();
        let shown = crate::accounts::shown(reg, "key", account);
        serde_json::to_value(shown.spend).unwrap()
    }

    #[tokio::test]
    async fn each_account_totals_its_lanes_usage_this_month_only_and_a_restart_keeps_them() {
        let (mut reg, store) = registry("spend-month", PRICED);
        let lanes: Vec<_> = (["a", "b", "c"].iter())
            .map(|name| account(&mut reg, &store, name))
            .collect();
        let catalog = reg.catalog();
        let key = catalog.by_id("key").unwrap();
        let last = Tokens {
            input: 1_000_000,
            ..Tokens::default()
        };
        for name in ["a", "c"] {
            let id = store.reading(key, name).id;
            store
                .spent(key, name, id.as_deref(), ("key", "1999-12-31"), last, None)
                .unwrap();
        }
        used(&mut reg, "a", 100_000, 10_000, None);
        used(&mut reg, "a", 250_000, 30_000, None);
        used(&mut reg, "b", 1_000, 1_000, Some(0.5));
        used(&mut reg, "b", 3_000, 2_000, Some(0.75));
        let month = shed_accounts::check::month();
        let tokens = |input, output| json!({"input": input, "cache_read": 0, "cache_write": 0, "output": output});
        let a = json!({"month": month, "tokens": tokens(250_000, 30_000), "cost": {"amount": 0.74, "currency": "USD"}, "source": "usage"});
        let b = json!({"month": month, "tokens": tokens(3_000, 2_000), "cost": {"amount": 0.75, "currency": "USD"}, "source": "usage"});
        assert_eq!(spend(&reg, &store, "a"), a);
        assert_eq!(spend(&reg, &store, "b"), b);
        assert_eq!(spend(&reg, &store, "c"), Value::Null);
        let today = shed_accounts::check::today();
        let days = store.days(&shed_proto::UsageParams {
            from: today.clone(),
            to: today.clone(),
            ..shed_proto::UsageParams::default()
        });
        let day = |account: &str, spend: &Value| json!({"day": today, "provider": "key", "account": account, "agent": "key", "tokens": spend["tokens"], "cost": spend["cost"]});
        assert_eq!(
            serde_json::to_value(days).unwrap(),
            json!([day("a", &a), day("b", &b)])
        );
        let path = reg.path.clone();
        drop(reg);
        let reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        assert_eq!(spend(&reg, &store, "a"), a);
        assert_eq!(spend(&reg, &store, "b"), b);
        for t in lanes {
            t.kill(Duration::ZERO).unwrap();
        }
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    fn reported(reg: &mut Registry, lane: &str, (driver, models): (&str, &[&str]), replay: bool) {
        let models = (models.iter())
            .map(|id| [(*id).to_owned(), id.to_uppercase()])
            .collect();
        let session = AcpSession {
            id: "s".into(),
            driver: driver.into(),
            models,
            ..AcpSession::default()
        };
        let kind = EventKind::Session(Box::new(session));
        let p = EmitParams {
            name: lane.into(),
            kind,
            replay,
        };
        reg.emit(p).unwrap();
    }

    #[tokio::test]
    async fn an_older_lane_s_window_of_zeros_is_kept_as_none_reported() {
        let (mut reg, store) = registry("older-window", PRICED);
        let lane = account(&mut reg, &store, "a");
        for (used, size, want) in [
            (0, 0, (None, None)),
            (7, 0, (Some(7), None)),
            (0, 9, (Some(0), Some(9))),
        ] {
            let usage = AcpUsage {
                used: Some(used),
                size: Some(size),
                ..AcpUsage::default()
            };
            let p = EmitParams {
                name: "lane-a".into(),
                kind: EventKind::Usage(usage),
                replay: false,
            };
            reg.emit(p).unwrap();
            let kept = reg.get("lane-a").unwrap().session.unwrap().usage.unwrap();
            assert_eq!((kept.used, kept.size), want);
        }
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn labels_set_before_the_session_is_known_reach_its_record() {
        let (mut reg, store) = registry("labels-early", PRICED);
        let lane = account(&mut reg, &store, "a");
        let record = shed_proto::SessionRecord {
            id: "s".into(),
            ..shed_proto::SessionRecord::default()
        };
        sessions::write(&reg.path, &record).unwrap();
        reg.set_labels("lane-a", &["title=early".to_owned()])
            .unwrap();
        reported(&mut reg, "lane-a", ("acp", &[]), false);
        let kept = sessions::read(&reg.path, "s").unwrap();
        assert_eq!(kept.labels.get("title").map(String::as_str), Some("early"));
        assert_eq!(kept.source, reg.get("lane-a").unwrap().source);
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    fn labelled(reg: &Registry) -> shed_proto::SessionRecord {
        let record = shed_proto::SessionRecord {
            id: "s".into(),
            labels: [("title".to_owned(), "mine".to_owned())].into(),
            source: Some("desktop".into()),
            ..shed_proto::SessionRecord::default()
        };
        sessions::write(&reg.path, &record).unwrap();
        record
    }

    #[tokio::test]
    async fn a_resumed_session_keeps_its_record_s_labels_and_source() {
        let (mut reg, store) = registry("labels-resumed", PRICED);
        let lane = account(&mut reg, &store, "a");
        let record = labelled(&reg);
        for replay in [true, false] {
            reported(&mut reg, "lane-a", ("acp", &[]), replay);
            assert_eq!(sessions::read(&reg.path, "s").as_ref(), Some(&record));
        }
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn a_replayed_session_never_shows_as_the_one_that_runs() {
        let (mut reg, store) = registry("session-replayed", PRICED);
        let lane = account(&mut reg, &store, "a");
        let mut tell = |id: &str, model_used: Option<&str>, replay| {
            let session = AcpSession {
                id: id.into(),
                model_used: model_used.map(str::to_owned),
                ..AcpSession::default()
            };
            let kind = EventKind::Session(Box::new(session));
            let name = "lane-a".into();
            reg.emit(EmitParams { name, kind, replay }).unwrap();
            let shown = reg.get("lane-a").unwrap().session;
            shown.map(|s| (s.id, s.model_used))
        };
        assert_eq!(tell("s", Some("old"), true), None);
        let live = Some(("s".to_owned(), None));
        assert_eq!(tell("s", None, false), live);
        assert_eq!(tell("s", Some("old"), true), live);
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn a_label_waits_for_a_record_its_bridge_holds_and_outlives_the_server() {
        let (mut reg, store) = registry("labels-held", PRICED);
        let lane = account(&mut reg, &store, "a");
        let record = labelled(&reg);
        let own = sessions::create(&sessions::transcript(&reg.path, "s"), true).unwrap();
        own.lock().unwrap();
        reg.set_labels("lane-a", &["title=early".to_owned()])
            .unwrap();
        reported(&mut reg, "lane-a", ("acp", &[]), false);
        reg.stamp_late();
        assert_eq!(sessions::read(&reg.path, "s"), Some(record));
        let path = reg.path.clone();
        crate::registry::log::write_state(&path, &reg.state_file()).unwrap();
        drop(reg);
        let reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let reg = Arc::new(std::sync::Mutex::new(reg));
        own.unlock().unwrap();
        crate::flows::terminal::drive(&reg, 0, false).await;
        let kept = sessions::read(&path, "s").unwrap();
        assert_eq!(kept.labels.get("title").map(String::as_str), Some("early"));
        assert!(!crate::lock(&reg).entries.get("lane-a").unwrap().unstamped);
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn an_acp_session_s_models_are_kept_per_agent_and_account_and_the_next_report_replaces_them()
     {
        let (mut reg, store) = registry("models-kept", PRICED);
        let lane = account(&mut reg, &store, "a");
        let bare = sleeper(&mut reg, "bare");
        reg.entries.get_mut("bare").unwrap().held.info.acp = Some("key".into());
        let rows = |reg: &Registry| {
            let now = shed_core::clock::unix_ms();
            crate::models::ls(&reg.path, &ModelsParams::default(), now)
        };
        let before = shed_core::clock::unix_ms();
        reported(&mut reg, "lane-a", ("acp", &["fast", "smart"]), false);
        let first = rows(&reg);
        let pairs = |ids: &[&str]| -> Vec<[String; 2]> {
            (ids.iter())
                .map(|id| [(*id).to_owned(), id.to_uppercase()])
                .collect()
        };
        assert_eq!(first.len(), 1, "{first:?}");
        let row = first.first().unwrap();
        assert_eq!((row.agent.as_str(), row.account.as_str()), ("key", "a"));
        assert_eq!(row.models, pairs(&["fast", "smart"]));
        assert!(row.seen >= before && row.seen <= shed_core::clock::unix_ms());
        reported(
            &mut reg,
            "lane-a",
            ("acp", &["smart", "fast", "slow"]),
            false,
        );
        reported(&mut reg, "lane-a", ("acp", &["replayed"]), true);
        reported(&mut reg, "lane-a", ("stream", &["opus"]), false);
        reported(&mut reg, "bare", ("acp", &["solo"]), false);
        let kept: Vec<_> = (rows(&reg).into_iter())
            .map(|r| (r.agent, r.account, r.models))
            .collect();
        let want = [
            ("key".into(), "a".into(), pairs(&["smart", "fast", "slow"])),
            ("key".into(), "default".into(), pairs(&["solo"])),
        ];
        assert_eq!(kept, want);
        for t in [lane, bare] {
            t.kill(Duration::ZERO).unwrap();
        }
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn a_lane_s_usage_goes_to_the_account_it_runs_on_and_to_no_later_one_of_that_name() {
        let (mut reg, store) = registry("spend-replaced", PRICED);
        let lane = account(&mut reg, &store, "a");
        used(&mut reg, "a", 100, 0, None);
        assert_eq!(spend(&reg, &store, "a")["tokens"]["input"], 100);
        let catalog = reg.catalog();
        let key = catalog.by_id("key").unwrap();
        let id = || store.reading(key, "a").id;
        let first = id();
        store.remove(key, "a", first.as_deref()).unwrap();
        let add = AccountAdd {
            provider: "key".into(),
            name: "a".into(),
            token_file: Some(reg.path.with_file_name("a.key")),
            ..AccountAdd::default()
        };
        store.add(key, &add).unwrap();
        reg.save_now().unwrap();
        let path = reg.path.clone();
        let kept = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        assert_eq!(kept.account_id("lane-a"), first, "after a restart");
        used(&mut reg, "a", 300, 0, None);
        assert_eq!(spend(&reg, &store, "a"), Value::Null);
        let moved = EmitParams {
            name: "lane-a".into(),
            kind: EventKind::Account {
                account: "a".into(),
                account_id: id(),
                was: None,
                why: "owner".into(),
            },
            replay: false,
        };
        reg.emit(moved).unwrap();
        used(&mut reg, "a", 350, 0, None);
        assert_eq!(spend(&reg, &store, "a")["tokens"]["input"], 50);
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn a_lane_on_a_vm_reports_for_the_account_that_signs_its_calls() {
        let (mut reg, store) = registry("spend-vm", PRICED);
        let lane = account(&mut reg, &store, "a");
        let signers = shed_accounts::signers::Signers::beside(&reg.path);
        let id = reg.account_id("lane-a");
        let entry = reg.entries.get_mut("lane-a").unwrap();
        entry.held.account_id = None;
        let cloud = json!({"place": "cloud", "name": "vm", "key_id": "k1"});
        entry.held.info.cloud = Some(serde_json::from_value(cloud).unwrap());
        signers.signed("k1", Some("another"));
        used(&mut reg, "a", 100, 0, None);
        assert_eq!(spend(&reg, &store, "a"), Value::Null);
        signers.signed("k1", id.as_deref());
        used(&mut reg, "a", 300, 0, None);
        assert_eq!(spend(&reg, &store, "a")["tokens"]["input"], 200);
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn usage_with_no_cost_and_no_price_gives_tokens_and_an_unknown_cost() {
        let record = "id = \"key\"\nagent = \"key\"\ntoken_var = \"KEY_API_KEY\"\n";
        let (mut reg, store) = registry("spend-unknown", record);
        let lane = account(&mut reg, &store, "a");
        used(&mut reg, "a", 400, 20, None);
        let spent = spend(&reg, &store, "a");
        assert_eq!(spent["tokens"]["input"], 400);
        assert_eq!(spent["tokens"]["output"], 20);
        assert_eq!(spent["cost"], "unknown");
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(reg.path.parent().unwrap()).ok();
    }

    #[tokio::test]
    async fn config_dir_account_without_cost_records_daily_rollup_without_double_counting() {
        let record = "id = \"plan-acp\"\nagent = \"plan-acp\"\nconfig_dir_var = \"PLAN_HOME\"\n";
        let path = dir("spend-plan-daily").join("state.json");
        let mut reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        fs::create_dir_all(&reg.providers).unwrap();
        fs::write(reg.providers.join("plan-acp.toml"), record).unwrap();
        let store = Store::beside(&path);
        let catalog = reg.catalog();
        let provider = catalog.by_id("plan-acp").unwrap();
        let add = AccountAdd {
            provider: "plan-acp".into(),
            name: "work".into(),
            folder: None,
            token_file: None,
            machine: None,
        };
        store.add(provider, &add).unwrap();
        let lane = sleeper(&mut reg, "lane-work");
        let entry = reg.entries.get_mut("lane-work").unwrap();
        (entry.held.info.acp, entry.held.info.account) =
            (Some("plan-acp".into()), Some("work".into()));
        entry.held.account_id = store.reading(provider, "work").id;
        let emit_usage = |reg: &mut Registry, used: u64, total: Option<Tokens>| {
            reg.emit(EmitParams {
                name: "lane-work".into(),
                kind: EventKind::Usage(AcpUsage {
                    used: Some(used),
                    size: Some(1_048_576),
                    cost: None,
                    turn: total,
                    total,
                }),
                replay: false,
            })
            .unwrap();
        };
        let t1 = Tokens {
            input: 1_200,
            cache_read: 48_000,
            cache_write: 0,
            output: 800,
        };
        let t2 = Tokens {
            input: 1_500,
            cache_read: 48_500,
            cache_write: 100,
            output: 900,
        };
        emit_usage(&mut reg, 50_000, None);
        emit_usage(&mut reg, 50_000, Some(t1));
        emit_usage(&mut reg, 60_000, Some(t1));
        emit_usage(&mut reg, 60_000, Some(t2));
        let today = shed_accounts::check::today();
        let days = store.days(&shed_proto::UsageParams {
            from: today.clone(),
            to: today.clone(),
            account: Some("work".into()),
            agent: Some("plan-acp".into()),
        });
        assert_eq!(
            serde_json::to_value(days).unwrap(),
            json!([{
                "day": today,
                "provider": "plan-acp",
                "account": "work",
                "agent": "plan-acp",
                "tokens": {"input": 1_500, "cache_read": 48_500, "cache_write": 100, "output": 900},
                "cost": "unknown"
            }])
        );
        lane.kill(Duration::ZERO).unwrap();
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
