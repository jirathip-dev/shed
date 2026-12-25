use std::future::pending;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use tokio::io::{Interest, Ready};
use tokio::net::unix::OwnedWriteHalf;

use crate::call::Session;
use crate::proto::Method;

const LOOK: Duration = Duration::from_secs(1);

pub(super) enum Ends {
    Never,
    Always,
    InLine(Arc<AtomicBool>),
}

impl Ends {
    pub(super) fn of(method: &str, session: &Session) -> Self {
        match Method::parse(method) {
            Some(Method::Script | Method::SlotTake) => Self::Always,
            Some(Method::Exec) => Self::InLine(Arc::clone(&session.in_line)),
            _ => Self::Never,
        }
    }

    fn now(&self) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::InLine(waiting) => waiting.load(Relaxed),
        }
    }

    pub(super) async fn gone(&self, out: Option<&OwnedWriteHalf>) {
        let Some(out) = out.filter(|_| !matches!(self, Self::Never)) else {
            return pending().await;
        };
        loop {
            let ready = out.ready(Interest::WRITABLE).await;
            if ready.map_or(true, Ready::is_write_closed) && self.now() {
                return;
            }
            shed_core::clock::rest(LOOK).await;
        }
    }
}
