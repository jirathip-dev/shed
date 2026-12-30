use std::sync::Arc;
use std::time::Duration;

use shed_core::clock::tokio_now;
use shed_core::{Report, Terminal};
use shed_proto::{ErrorCode, RpcError};
use tokio::sync::{Mutex, OwnedMutexGuard, watch};
use tokio::time::Instant;

use crate::call::internal;
use crate::{Shared, lock};

pub(crate) const DRAFT_WAIT: u64 = 60;
const ENDS_LINE: [u8; 4] = [b'\r', b'\n', 0x03, 0x15];

pub(crate) struct Draft {
    last_key: watch::Sender<Option<Instant>>,
    sends: Arc<Mutex<()>>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            last_key: watch::Sender::new(None),
            sends: Arc::default(),
        }
    }
}

impl Draft {
    pub(crate) fn admit(&self, wait: u64) -> Option<OwnedMutexGuard<()>> {
        let turn = Arc::clone(&self.sends).try_lock_owned().ok()?;
        (wait == 0 || self.last_key.borrow().is_none()).then_some(turn)
    }

    async fn cleared(&self, wait: Duration) -> bool {
        if wait.is_zero() {
            return true;
        }
        let mut last_key = self.last_key.subscribe();
        loop {
            let Some(at) = *last_key.borrow_and_update() else {
                return true;
            };
            let until = at + wait;
            if tokio_now() >= until {
                return false;
            }
            tokio::select! {
                _ = last_key.changed() => {}
                () = shed_core::clock::rest_until(until) => {}
            }
        }
    }
}

pub(crate) enum Input {
    Now(Arc<Terminal>, Vec<u8>),
    Typed(Arc<Terminal>, Vec<u8>, Arc<Draft>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    None,
    New,
    Join,
}

pub(crate) struct Sent {
    pub(crate) name: String,
    pub(crate) term: Arc<Terminal>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) draft: Arc<Draft>,
    pub(crate) wait: u64,
    pub(crate) turn: Turn,
    pub(crate) admitted: Option<OwnedMutexGuard<()>>,
}

pub(crate) fn working(term: &Terminal, turn: Turn) {
    let in_turn: &[&str] = match turn {
        Turn::None => return,
        Turn::New => &["working"],
        Turn::Join => &["working", "running", "waiting-approval"],
    };
    let asks = |r: &Report| r.state == "blocked" && r.kind.as_deref() == Some("question");
    if (term.report()).is_none_or(|r| !in_turn.contains(&r.state.as_str()) && !asks(&r)) {
        term.set_report(Report {
            state: "working".to_owned(),
            ..Report::default()
        });
    }
}

async fn write(term: Arc<Terminal>, bytes: Vec<u8>) -> Result<(), RpcError> {
    let wrote = crate::call::blocking(move || term.write(&bytes)).await?;
    wrote.map_err(internal)
}

impl Input {
    pub(crate) fn framed(term: &Arc<Terminal>, input: &shed_proto::Input) -> Self {
        Self::Now(Arc::clone(term), shed_proto::frame(input).into_bytes())
    }

    pub(crate) async fn write(self) -> Result<(), RpcError> {
        match self {
            Self::Now(term, bytes) => write(term, bytes).await,
            Self::Typed(term, bytes, draft) => {
                let sent = bytes.last().is_some_and(|b| ENDS_LINE.contains(b));
                if !sent {
                    draft.last_key.send_replace(Some(tokio_now()));
                }
                write(term, bytes).await?;
                if sent {
                    draft.last_key.send_replace(None);
                }
                Ok(())
            }
        }
    }
}

impl Sent {
    async fn admit(&mut self, registry: &Shared) -> Result<(), RpcError> {
        let turn = Arc::clone(&self.draft.sends).lock_owned().await;
        if !self.draft.cleared(Duration::from_secs(self.wait)).await {
            let why = format!(
                "{}: a person's unsent line held this send for {} s; nothing was written",
                self.name, self.wait
            );
            return Err(RpcError::new(ErrorCode::DraftHeld, why));
        }
        lock(registry).admitted(&self.name, &self.term)?;
        self.admitted = Some(turn);
        Ok(())
    }

    pub(crate) async fn write(mut self, registry: &Shared) -> Result<(), RpcError> {
        if self.admitted.is_none() {
            self.admit(registry).await?;
        }
        working(&self.term, self.turn);
        write(self.term, self.bytes).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::{Value, json};
    use shed_proto::{Method, Request};

    use super::*;
    use crate::registry::Registry;

    async fn call(
        registry: &crate::Shared,
        method: Method,
        params: Value,
    ) -> Result<Value, RpcError> {
        let mut session = crate::call::Session {
            protocol: Some(shed_proto::PROTOCOL),
            ..crate::call::Session::default()
        };
        let request = Request::new(1, method, params);
        crate::dispatch::dispatch(registry, &mut session, &request).await
    }

    async fn shows(term: &Terminal, text: &str) {
        let shown = term.wait_until(|t| t.screen().contains(text), None).await;
        assert!(
            matches!(shown, Ok(shed_core::Wake::Matched)),
            "{}",
            term.screen()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_send_waits_for_a_persons_unsent_line_and_times_out_when_they_stay_silent() {
        let dir = crate::temp_dir("draft");
        let registry =
            Registry::load(&dir.join("state.json"), &dir.join("shed.sock"), Vec::new()).unwrap();
        let registry = Arc::new(Mutex::new(registry));
        let cmd = ["sh", "-c", "stty -echo; echo ready; exec cat"];
        let run = json!({"name": "t", "cwd": dir, "cmd": cmd});
        let term = {
            let mut reg = crate::lock(&registry);
            reg.run(serde_json::from_value(run).unwrap(), "test")
                .unwrap();
            Arc::clone(reg.live("t").unwrap())
        };
        shows(&term, "ready").await;
        let typed = |text: &str| {
            call(
                &registry,
                Method::Input,
                json!({"terminal": "t", "text": text}),
            )
        };
        let send = |text: &str| {
            let (registry, params) = (Arc::clone(&registry), json!({"name": "t", "text": text}));
            tokio::spawn(async move { call(&registry, Method::Send, params).await })
        };

        typed("half").await.unwrap();
        let held = send("agent");
        tokio::time::sleep(Duration::from_secs(59)).await;
        assert!(!held.is_finished());
        typed(" line\r").await.unwrap();
        assert_eq!(held.await.unwrap().unwrap(), json!({}));
        shows(&term, "ready\nhalf line\nagent").await;

        typed("draft").await.unwrap();
        let held = send("dropped");
        tokio::time::sleep(Duration::from_secs(61)).await;
        let e = held.await.unwrap().unwrap_err();
        assert_eq!(e.code, ErrorCode::DraftHeld.code());
        assert!(e.message.ends_with("for 60 s; nothing was written"), "{e}");
        let late = send("late").await.unwrap().unwrap_err();
        assert_eq!(late.code, ErrorCode::DraftHeld.code());
        typed("\r").await.unwrap();
        send("marker").await.unwrap().unwrap();
        shows(&term, "ready\nhalf line\nagent\ndraft\nmarker").await;
        assert!(!term.screen().contains("dropped"), "{}", term.screen());
        assert!(!term.screen().contains("late"), "{}", term.screen());
    }

    #[tokio::test]
    async fn bug_927_a_held_send_moves_the_flow_only_once_it_is_let_through() {
        let dir = crate::temp_dir("draft-flow");
        let reg = Registry::load(&dir.join("state.json"), &dir.join("shed.sock"), Vec::new());
        let registry = Arc::new(Mutex::new(reg.unwrap()));
        let run = |id: &str| {
            let run = json!({"name": "t", "id": id, "replace": true, "cwd": "/", "cmd": ["sleep", "100"]});
            let mut reg = crate::lock(&registry);
            reg.run(serde_json::from_value(run).unwrap(), "test")
                .unwrap();
            Arc::clone(reg.live("t").unwrap())
        };
        let term = run("one");
        let typed = |text: &str| {
            let params = json!({"terminal": "t", "text": text});
            call(&registry, Method::Input, params)
        };
        let send = || {
            let params = serde_json::from_value(json!({"name": "t", "text": "go"})).unwrap();
            crate::lock(&registry).send(params)
        };
        let row = || {
            let mut reg = crate::lock(&registry);
            reg.refresh().unwrap();
            reg.get("t").unwrap().flow.row
        };
        typed("half").await.unwrap();
        term.set_report(Report {
            state: "done".to_owned(),
            ..Report::default()
        });
        assert_eq!(row(), "T16");
        let held = send().unwrap();
        assert_eq!((held.admitted.is_none(), row().as_str()), (true, "T16"));
        typed("\u{15}").await.unwrap();
        held.write(&registry).await.unwrap();
        assert_eq!(row(), "T19");

        for id in ["one", "two"] {
            let term = Arc::clone(crate::lock(&registry).live("t").unwrap());
            typed("half").await.unwrap();
            let held = send().unwrap();
            assert!(held.admitted.is_none());
            term.kill(crate::registry::GRACE).unwrap();
            crate::lock(&registry).refresh().unwrap();
            if id == "one" {
                run("two");
            }
            let before = row();
            held.draft.last_key.send_replace(None);
            let ended = held.write(&registry).await.unwrap_err();
            assert_eq!(ended.code, ErrorCode::NoSuchTerminal.code(), "{ended}");
            assert_eq!(row(), before);
        }
        let ended = send().err().unwrap();
        assert_eq!(ended.code, ErrorCode::NoSuchTerminal.code());
    }
}
