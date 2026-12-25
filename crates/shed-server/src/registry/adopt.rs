use super::{GRACE, io::to_children, load::history};
use shed_core::{Report, Terminal};
use shed_host::lane::Told;
use shed_proto::TerminalInfo;
use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub(super) fn adopt(socket: &Path, state: &Path, info: &TerminalInfo) -> Option<(Terminal, Told)> {
    let lent = crate::lane::pty_socket(socket, &info.name);
    let taken = UnixStream::connect(&lent).and_then(|bridge| borrow(&bridge));
    let Ok((Some(master), said)) = taken.map(|(fds, said)| (fds.into_iter().next(), said)) else {
        fs::remove_file(lent).ok();
        return None;
    };
    let term = Terminal::adopt(master, info.pid?, &history(state, &info.name), None).ok()?;
    term.set_idle_after(info.idle_after.map(Duration::from_secs));
    let said: Option<Told> = serde_json::from_slice(&said).unwrap_or_default();
    let mut told = said.unwrap_or_default();
    if let Some(r) = told.reported.take() {
        term.set_report(Report {
            state: r.state,
            note: r.note,
            kind: r.kind,
            children: to_children(r.children),
            ..Report::default()
        });
    }
    Some((term, told))
}

pub(super) fn borrow(bridge: &UnixStream) -> io::Result<(Vec<OwnedFd>, Vec<u8>)> {
    bridge.set_read_timeout(Some(GRACE)).ok();
    let (fds, mut said) = crate::handover::take_over(bridge, 4096)?;
    io::Read::read_to_end(&mut &*bridge, &mut said).ok();
    Ok((fds, said))
}
