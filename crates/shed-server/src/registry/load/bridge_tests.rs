use super::*;
use crate::registry::tests;
use crate::registry::{GRACE, adopt::borrow};
use shed_proto::Reported;
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;

#[test]
fn bug_408_a_bridge_that_hung_up_once_it_lent_its_pty_is_still_adopted() {
    let seed: toml::Table =
        toml::from_str(include_str!("../../../tests/seeds/bug-408.toml")).unwrap();
    for bytes in seed["said_bytes"].as_array().unwrap() {
        let said = vec![b'x'; usize::try_from(bytes.as_integer().unwrap()).unwrap()];
        let (ours, bridge) = UnixStream::pair().unwrap();
        let (pty, _peer) = UnixStream::pair().unwrap();
        crate::handover::hand_over(&bridge, &[pty.as_fd()], &said).unwrap();
        drop(bridge);
        let (fds, heard) = borrow(&ours).unwrap();
        assert_eq!((fds.len(), heard.len()), (1, said.len()));
        assert_eq!(heard, said);
    }
}

#[test]
fn a_report_longer_than_one_read_is_taken_whole() {
    let said = vec![b'x'; 300_000];
    let (ours, bridge) = UnixStream::pair().unwrap();
    let (pty, _peer) = UnixStream::pair().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            let bridge = bridge;
            crate::handover::hand_over(&bridge, &[pty.as_fd()], &said).unwrap();
        });
        let (fds, heard) = borrow(&ours).unwrap();
        assert_eq!((fds.len(), heard.len()), (1, said.len()));
    });
}

#[test]
fn a_report_keeps_its_children_whole_across_a_handover() {
    let path = tests::dir("children").join("state.json");
    let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
    tests::sleeper(&mut registry, "lane");
    let child = |pid, ppid| shed_proto::ChildProc {
        pid,
        ppid,
        elapsed_s: 5,
        command: "make test ".repeat(40),
    };
    let children = vec![child(20, 10), child(21, 20)];
    let report = Reported {
        state: "working".into(),
        children: children.clone(),
        ..Reported::default()
    };
    let name = "lane".to_owned();
    let told = registry.state(shed_proto::StateParams { name, report });
    assert_eq!(told.unwrap().reported.unwrap().children, children);
    let (frozen, saved, _) = registry.freeze();
    saved.unwrap();
    let back = registry.thaw(frozen);
    let after = registry.refresh().unwrap().get("lane").unwrap().reported;
    assert_eq!(after.unwrap().children, children);
    for (_, term) in back {
        term.kill(GRACE).unwrap();
    }
}
