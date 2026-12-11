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
