use std::{fs, io};

use crate::history::{History, Log, tail};
use crate::screen::Size;
use crate::temp::Temp;

#[test]
fn a_tail_keeps_a_leading_continuation_byte_when_nothing_is_cut() {
    let bytes = [0x80, 0xbf, b'a'];
    assert_eq!(tail(io::Cursor::new(bytes), 8).expect("tail"), bytes);
    assert_eq!(tail(io::Cursor::new(bytes), 2).expect("tail"), b"a");
    let one = tail(io::Cursor::new(b"abcd"), 1).expect("tail");
    assert_eq!(one, b"d");
}

#[test]
fn the_log_rotates_only_past_twice_the_cap_and_keeps_the_tail() {
    let dir = Temp::new("log-rotate");
    let path = dir.0.join("t.log");
    let history = History {
        lines: 3,
        bytes: 4,
        log: Some(path.clone()),
    };
    let mut log = Log::open(&history).expect("open").expect("log");
    log.append(b"abcdefgh").expect("append");
    assert_eq!(fs::read(&path).expect("read"), b"abcdefgh");
    log.append(b"i").expect("append");
    assert_eq!(fs::read(&path).expect("read"), b"fghi");
    log.append(b"j").expect("append");
    assert_eq!(fs::read(&path).expect("read"), b"fghij");
    let mut log = Log::open(&history).expect("reopen").expect("log");
    log.append(b"klm").expect("append");
    assert_eq!(fs::read(&path).expect("read"), b"fghijklm");
    log.append(b"n").expect("append");
    assert_eq!(fs::read(&path).expect("read"), b"klmn");
}

#[test]
fn restore_skips_a_missing_log_and_fails_on_an_unreadable_one() {
    let dir = Temp::new("log-restore");
    let size = Size { rows: 2, cols: 20 };
    let missing = History {
        log: Some(dir.0.join("gone.log")),
        ..History::default()
    };
    let screen = missing.restore(size, Some("hi")).expect("missing");
    assert_eq!(screen.history(10), "hi");
    fs::write(dir.0.join("file"), "x").expect("write");
    let blocked = History {
        log: Some(dir.0.join("file").join("t.log")),
        ..History::default()
    };
    assert!(blocked.restore(size, None).is_err());
}
