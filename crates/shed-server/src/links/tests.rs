use std::path::Path;

use shed_proto::flow::link::{Fact, State};

use super::*;
use crate::flows::link::line;
use crate::registry::Registry;

pub(crate) fn held(links: &Links, name: &str, now: u64) -> Arc<Held> {
    let state = crate::temp_dir(name).join("state.json");
    let registry = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
    let machine = Machine {
        name: "box".into(),
        target: "box.example".into(),
        ssh_config: None,
    };
    let held = Arc::new(Held::new(
        links,
        machine,
        &Arc::new(Mutex::new(registry)),
        now,
    ));
    lock(&links.held).insert("box".into(), Arc::clone(&held));
    held
}

fn at(held: &Held) -> (State, String) {
    let flow = held.flow.kept();
    (flow.state, flow.row)
}

#[test]
fn a_line_past_twenty_seconds_slows_the_link_and_four_beats_in_a_row_make_it_up_again() {
    let links = Links::default();
    let held = held(&links, "links-late", 0);
    held.fact(Fact::Dialed, 0);
    for now in [10, 30] {
        line(&held, now);
    }
    assert_eq!(at(&held), (State::Up, "L1".into()), "20 s is not late");
    line(&held, 51);
    assert_eq!(at(&held), (State::Slow, "L10".into()));
    assert_eq!(links.up(), ["box"], "a slow link still takes calls");
    for now in 52..55 {
        line(&held, now);
        assert_eq!(held.flow.kept().state, State::Slow, "at {now}");
    }
    line(&held, 80);
    line(&held, 81);
    assert_eq!(
        held.flow.kept().state,
        State::Slow,
        "a late line restarts the count"
    );
    for now in 82..85 {
        line(&held, now);
    }
    assert_eq!(at(&held), (State::Up, "L15".into()));
}

#[test]
fn thirty_quiet_seconds_on_the_clock_hang_the_link_and_only_while_it_is_up() {
    let links = Links::default();
    let held = held(&links, "links-silent", 0);
    links.tick(100);
    assert_eq!(held.flow.kept().state, State::Down, "no silence while down");
    held.fact(Fact::Dialed, 100);
    line(&held, 110);
    links.tick(139);
    assert_eq!(held.flow.kept().state, State::Up, "29 s quiet");
    links.tick(140);
    assert_eq!(at(&held), (State::Hung, "L12".into()));
    assert!(links.up().is_empty());
    links.tick(141);
    assert_eq!(held.flow.kept().since, 140, "silent once, not each tick");
}

#[test]
fn a_relay_from_an_older_dial_never_forwards_or_clears_the_newer_proxy() {
    let links = Links::default();
    let held = held(&links, "links-stale-dial", 0);
    held.fact(Fact::Dialed, 0);
    assert!(held.up());
    held.dials.store(2, Ordering::Relaxed);
    lock(&held.link).proxy = Some(7);
    let relay = crate::proto::Relay {
        port: 9,
        socket: "/nowhere".into(),
    };
    let local = Path::new("/nowhere.sock");
    crate::proxy::forward(&held, &held.machine, local, Some(relay), 1);
    assert_eq!(
        lock(&held.link).proxy,
        Some(7),
        "the newer dial's forward stays"
    );
}

#[test]
fn closing_all_links_shuts_their_lines_and_forgets_them() {
    use std::io::Read as _;
    let links = Links::default();
    let held = held(&links, "links-close-all", 0);
    held.fact(Fact::Dialed, 0);
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    lock(&held.lines).push(ours);
    links.close_all();
    assert!(links.report().is_empty());
    let mut buf = [0u8; 1];
    assert_eq!(theirs.read(&mut buf).unwrap(), 0, "the line was shut down");
    held.fact(Fact::Dialed, 1);
    assert!(links.up().is_empty(), "a closed link takes no more facts");
}

fn sent(rx: &mut tokio::sync::broadcast::Receiver<crate::events::Line>) -> Vec<Value> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .map(|line| {
            assert_eq!(line.last(), Some(&b'\n'), "one change a line");
            serde_json::from_slice(&line).unwrap()
        })
        .collect()
}

fn told(changes: &[crate::proto::Change]) -> Vec<Value> {
    changes
        .iter()
        .map(|c| serde_json::to_value(c).unwrap())
        .collect()
}

#[test]
fn account_changes_tell_only_what_moved_since_the_first_look() {
    use crate::proto::Change;
    use shed_proto::flow::account::State as Account;
    let changes = crate::changes::Changes::default();
    let mut rx = changes.subscribe();
    let look = |rows: &[(&str, Account)]| {
        let rows = rows
            .iter()
            .map(|(name, state)| (("p".to_owned(), (*name).to_owned()), *state));
        changes.accounts(rows.collect());
    };
    let (provider, name) = ("p".to_owned(), str::to_owned);
    look(&[("a", Account::SignedIn), ("b", Account::SignedIn)]);
    assert!(sent(&mut rx).is_empty(), "the first look is no change");
    look(&[("a", Account::SignedIn), ("b", Account::SignedIn)]);
    assert!(sent(&mut rx).is_empty(), "nothing moved");
    look(&[("b", Account::AtLimit), ("c", Account::SignedOut)]);
    let want = [
        Change::AccountState {
            provider: provider.clone(),
            name: name("b"),
            state: Account::AtLimit,
        },
        Change::AccountAdded {
            provider: provider.clone(),
            name: name("c"),
            state: Account::SignedOut,
        },
        Change::AccountRemoved {
            provider,
            name: name("a"),
        },
    ];
    assert_eq!(sent(&mut rx), told(&want));
}

#[test]
fn link_changes_tell_added_and_removed_machines_and_no_state_of_an_unknown_one() {
    use crate::proto::Change;
    let changes = crate::changes::Changes::default();
    let mut rx = changes.subscribe();
    let machine = |name: &str| Machine {
        name: name.into(),
        target: "box.example".into(),
        ssh_config: None,
    };
    changes.link("box", State::Up);
    assert!(sent(&mut rx).is_empty(), "no such machine yet");
    changes.links(&[machine("box"), machine("old")]);
    changes.links(&[machine("box"), machine("old")]);
    changes.link("box", State::Up);
    changes.links(&[machine("box")]);
    changes.link("old", State::Up);
    let added = |machine: &str| Change::LinkAdded {
        machine: machine.into(),
        state: State::Down,
    };
    let want = [
        added("box"),
        added("old"),
        Change::LinkState {
            machine: "box".into(),
            state: State::Up,
        },
        Change::LinkRemoved {
            machine: "old".into(),
        },
    ];
    assert_eq!(sent(&mut rx), told(&want));
}

#[tokio::test(start_paused = true)]
async fn a_change_stream_beats_in_quiet_sends_changes_whole_and_ends_on_a_lag() {
    use tokio::io::{AsyncBufReadExt as _, BufReader};
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let (tx, rx) = tokio::sync::broadcast::channel::<crate::events::Line>(2);
    let line = |s: &str| crate::events::Line::from(s.as_bytes());
    let serve = async move {
        let (_read, mut write) = theirs.into_split();
        crate::changes::stream(rx, &mut write, true).await;
    };
    let hear = async {
        let mut lines = BufReader::new(ours).lines();
        let mut heard = Vec::new();
        while let Some(got) = lines.next_line().await.unwrap() {
            if heard.last() == Some(&got) {
                continue;
            }
            match got.as_str() {
                "one" => (0..4).for_each(|_| drop(tx.send(line("late\n")))),
                _ if heard.is_empty() => drop(tx.send(line("one\n"))),
                _ => {}
            }
            heard.push(got);
        }
        heard
    };
    let ((), heard) = tokio::join!(serve, hear);
    let notice = |method: &str| format!(r#"{{"jsonrpc":"2.0","method":"{method}"}}"#);
    assert_eq!(
        heard,
        [notice("heartbeat"), "one".to_owned(), notice("lagged")]
    );
}
