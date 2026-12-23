use super::*;
use std::os::fd::AsFd as _;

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
