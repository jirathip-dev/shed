use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use rustix::io::{FdFlags, fcntl_setfd};
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer};
use rustix::net::{SendAncillaryMessage, SendFlags, recvmsg, sendmsg};

/// The most file descriptors one message carries.
pub const BATCH: usize = 64;

pub fn hand_over(to: impl AsFd, fds: &[BorrowedFd<'_>], said: &[u8]) -> io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(BATCH))];
    let mut ancillary = SendAncillaryBuffer::new(&mut space);
    if !fds.is_empty() {
        ancillary.push(SendAncillaryMessage::ScmRights(fds));
    }
    let mut sent = sendmsg(
        &to,
        &[IoSlice::new(said)],
        &mut ancillary,
        SendFlags::empty(),
    )?;
    while let Some(rest) = said.get(sent..).filter(|r| !r.is_empty()) {
        sent += rustix::net::send(&to, rest, SendFlags::empty())?;
    }
    Ok(())
}

pub fn take_over(from: impl AsFd, max: usize) -> io::Result<(Vec<OwnedFd>, Vec<u8>)> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(BATCH))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let mut said = vec![0; max];
    let got = recvmsg(
        from,
        &mut [IoSliceMut::new(&mut said)],
        &mut ancillary,
        RecvFlags::empty(),
    )?;
    said.truncate(got.bytes);
    let mut fds = Vec::new();
    for message in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(more) = message {
            fds.extend(more);
        }
    }
    for fd in &fds {
        fcntl_setfd(fd, FdFlags::CLOEXEC)?;
    }
    Ok((fds, said))
}
