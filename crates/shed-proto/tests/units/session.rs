use std::collections::BTreeMap;

use serde_json::{Value, json};
use shed_proto::{
    Addr, Ask, AskList, Brief, Builtin, Channel, Class, Gap, Hide, Listed, Provider, Session,
    Setup, Switch, ToolList, Want,
};

fn addr(text: &str) -> Addr {
    Addr::try_from(text.to_owned()).unwrap()
}

fn set(pairs: &[(&str, Value)]) -> BTreeMap<Addr, Value> {
    pairs.iter().map(|(a, v)| (addr(a), v.clone())).collect()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn an_addr_is_meta_or_env_and_prints_as_it_reads() {
    for good in ["meta.a", "meta.a.b", "env.X", "env.X.a.b"] {
        let parsed = addr(good);
        assert_eq!(parsed.to_string(), good);
        assert_eq!(String::from(parsed), good);
    }
    assert_eq!(addr("meta.a.b"), Addr::Meta(strings(&["a", "b"])));
    assert_eq!(
        addr("env.X.a"),
        Addr::Env {
            var: "X".into(),
            path: strings(&["a"])
        }
    );
    for bad in ["meta", "env", "other.x", "meta..a", ""] {
        assert!(Addr::try_from(bad.to_owned()).is_err(), "{bad}");
    }
}

fn session() -> Session {
    Session {
        brief: Some(Brief {
            at: addr("meta.systemPrompt"),
            set: set(&[("meta.x.y", json!(1)), ("meta.x.z", json!(2))]),
        }),
        hide: Some(Hide {
            set: set(&[
                ("env.FAKE_HIDE", json!(true)),
                ("meta.n", json!(1)),
                ("meta.n.deep", json!(2)),
            ]),
        }),
        tools: Some(ToolList {
            at: addr("env.TOOLS.list"),
            list: Listed::Dropped,
            always: Vec::new(),
        }),
        builtins: BTreeMap::from([
            (Builtin::Web, Switch::Flag(addr("meta.web"))),
            (Builtin::Browser, Switch::Tools(strings(&["browse"]))),
            (Builtin::Memory, Switch::Tools(strings(&["mem"]))),
            (Builtin::SubAgents, Switch::With(Builtin::Memory)),
            (Builtin::Skills, Switch::Absent),
        ]),
        ask: Some(Ask {
            set: set(&[("meta.ask", json!(true))]),
            list: Some(AskList {
                at: addr("meta.askTools"),
                tools: strings(&["mem", "browse", "bash"]),
            }),
            silent: vec![Class::Read],
            silent_with: BTreeMap::from([(Builtin::Web, vec![Class::Fetch])]),
        }),
        settings: None,
    }
}

fn provider(session: Option<Session>) -> Provider {
    Provider {
        session,
        ..Provider::default()
    }
}

#[test]
fn every_wish_lands_where_the_record_says() {
    let off = [Builtin::Web, Builtin::Memory];
    let want = Want {
        brief: Some("be brief"),
        off: Some(&off),
        hide: true,
        ask: true,
    };
    let setup = provider(Some(session())).session(&want);
    let meta = json!({
        "systemPrompt": "be brief",
        "x": {"y": 1, "z": 2},
        "n": {"deep": 2},
        "web": false,
        "ask": true,
        "askTools": ["browse", "bash"],
    });
    assert_eq!(
        setup,
        Setup {
            meta: Some(meta),
            env: vec![
                ("FAKE_HIDE".into(), "true".into()),
                ("TOOLS".into(), r#"{"list":["mem"]}"#.into()),
            ],
            brief: Channel::System,
            gaps: vec![Gap::Silent(Class::Read)],
        }
    );
}

#[test]
fn a_kept_list_and_a_linked_builtin_report_what_stays_on() {
    let mut s = session();
    s.tools = Some(ToolList {
        at: addr("meta.tools"),
        list: Listed::Kept,
        always: strings(&["bash"]),
    });
    let off = [Builtin::SubAgents];
    let want = Want {
        off: Some(&off),
        ask: true,
        ..Want::default()
    };
    let setup = provider(Some(s)).session(&want);
    let meta = setup.meta.unwrap();
    assert_eq!(meta["tools"], json!(["bash", "browse", "mem"]));
    assert_eq!(meta["web"], json!(true));
    assert_eq!(meta["askTools"], json!(["mem", "browse", "bash"]));
    assert_eq!(
        setup.gaps,
        [
            Gap::StillOn(Builtin::SubAgents),
            Gap::Silent(Class::Read),
            Gap::Silent(Class::Fetch)
        ]
    );
}

#[test]
fn a_record_with_no_session_table_reports_every_gap() {
    let off = [Builtin::Web];
    let want = Want {
        brief: Some("b"),
        off: Some(&off),
        hide: true,
        ask: true,
    };
    let setup = provider(None).session(&want);
    let mut gaps = vec![Gap::PersonalSetup, Gap::StillOn(Builtin::Web)];
    gaps.extend(Class::ALL.map(Gap::Silent));
    assert_eq!(
        setup,
        Setup {
            meta: None,
            env: Vec::new(),
            brief: Channel::FirstPrompt,
            gaps,
        }
    );
    let quiet = provider(Some(session())).session(&Want::default());
    assert_eq!(
        (quiet.meta, quiet.env, quiet.gaps),
        (None, Vec::new(), Vec::new())
    );
}
