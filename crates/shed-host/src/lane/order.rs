use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use shed_proto::RunParams;

use crate::Error;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    pub run: RunParams,
    pub history: Option<String>,
    pub socket: PathBuf,
    pub state: PathBuf,
    pub providers: PathBuf,
    pub driver: Driver,
    pub auto: bool,
    pub wrap: Vec<String>,
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<crate::cloud::CloudOrder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    Stream,
    Acp { why: Option<String> },
}

impl Default for Driver {
    fn default() -> Self {
        Self::Acp { why: None }
    }
}

impl Order {
    pub fn hand(&self, to: &UnixStream, pty: BorrowedFd<'_>) -> io::Result<()> {
        let bytes = serde_json::to_vec(self)?;
        to.set_write_timeout(Some(Duration::from_secs(5)))?;
        crate::fds::hand_over(to, &[pty], &bytes)
    }

    pub fn take(from: impl AsFd) -> Result<(OwnedFd, Self), Error> {
        let (fds, mut said) = crate::fds::take_over(&from, 1 << 16)?;
        let pty = fds.into_iter().next();
        let mut chunk = vec![0; 1 << 16];
        loop {
            let got = rustix::io::read(&from, &mut chunk).map_err(io::Error::from)?;
            match chunk.get(..got) {
                Some([]) | None => break,
                Some(more) => said.extend_from_slice(more),
            }
        }
        let pty = pty.ok_or_else(|| Error::Acp("no terminal from shed serve".to_owned()))?;
        let order = serde_json::from_slice::<Option<Self>>(&said).ok().flatten();
        let order = order.ok_or_else(|| Error::Acp("no order from shed serve".to_owned()))?;
        Ok((pty, order))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(said: &[u8]) -> Result<Order, String> {
        let (ours, theirs) = UnixStream::pair().expect("a pair");
        let (pty, _other) = UnixStream::pair().expect("a pty stand-in");
        crate::fds::hand_over(&ours, &[pty.as_fd()], said).expect("sent");
        drop(ours);
        Order::take(&theirs)
            .map(|(_, o)| o)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn an_order_with_an_unknown_field_and_no_wrap_reads() {
        let order = sent(br#"{"run": {"cwd": "/", "cmd": [], "acp": "fake"}, "later": 1}"#);
        let order = order.expect("an order");
        assert_eq!(order.run.acp.as_deref(), Some("fake"));
        assert!(order.wrap.is_empty());
        assert_eq!(order.driver, Driver::Acp { why: None });
    }

    #[test]
    fn null_is_no_order() {
        let refused = sent(b"null").expect_err("refused");
        assert!(refused.contains("no order from shed serve"), "{refused}");
    }

    #[test]
    fn an_order_over_the_socket_buffer_arrives_whole() {
        let order = Order {
            wrap: vec!["x".repeat(300 << 10)],
            ..Order::default()
        };
        let (ours, theirs) = UnixStream::pair().expect("a pair");
        let (pty, _other) = UnixStream::pair().expect("a pty stand-in");
        let reader = std::thread::spawn(move || Order::take(&theirs).map(|(_, o)| o));
        order.hand(&ours, pty.as_fd()).expect("handed");
        drop(ours);
        let got = reader.join().expect("joined").expect("an order");
        assert_eq!(got, order);
    }
}
