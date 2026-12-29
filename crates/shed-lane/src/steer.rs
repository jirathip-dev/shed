use super::input::next_wake;
use super::{Driver, Failed, Heard, Lane, Start};
use serde::Deserialize;
use shed_core::clock::tokio_now;
use shed_proto::{EventKind, Input, SteerOutcome};
use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;

const ANSWER_WITHIN: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Steered {
    Joined,
    Idle,
    Failed(String),
}

struct Message {
    text: String,
    id: Option<String>,
    files: Vec<PathBuf>,
    prompt: bool,
}

#[derive(Default)]
pub(crate) struct Steers {
    next: u64,
    sent: BTreeMap<u64, Message>,
    later: BTreeMap<u64, Message>,
    held: Vec<Heard>,
    pub(super) by: Option<Instant>,
}

impl Steers {
    pub(super) fn hold(&mut self, heard: Heard) -> Option<Heard> {
        let ended = !self.held.is_empty() || matches!(heard, Heard::TurnEnd { .. });
        if self.sent.is_empty() || !ended || matches!(heard, Heard::Steered(..)) {
            return Some(heard);
        }
        self.by.get_or_insert_with(|| tokio_now() + ANSWER_WITHIN);
        self.held.push(heard);
        None
    }

    fn next(&mut self) -> u64 {
        let n = self.next;
        self.next += 1;
        n
    }

    pub(super) fn drop_held(&mut self) {
        (self.held, self.by) = (Vec::new(), None);
    }
}

impl Lane {
    pub(crate) async fn drive<D: Driver>(
        &mut self,
        driver: &mut D,
        inputs: &mut UnboundedReceiver<Input>,
        cwd: &Path,
        mut start: Start,
    ) -> Result<bool, Failed> {
        let steers = |i: &mut Input| matches!(i, Input::Steer { .. });
        if let Some(Input::Steer { text, id }) = start.deliver.take_if(steers) {
            self.steer(text, id, driver);
        }
        let drove = self.converse(driver, inputs, cwd, start).await;
        let why = "the agent stopped before it said whether it took the message";
        self.unanswered(why, driver).await.ok();
        self.withdraw(None);
        if matches!(drove, Ok(true)) {
            self.agent_left();
        }
        drove
    }

    pub(super) async fn asleep(
        &mut self,
        inputs: &mut UnboundedReceiver<Input>,
    ) -> ControlFlow<(), Option<Input>> {
        let woken = |input: Option<Input>| match input {
            Some(input) => ControlFlow::Continue(Some(input)),
            None => ControlFlow::Break(()),
        };
        if std::mem::take(&mut self.restart) {
            if !self.resumable && self.ended.as_deref() == Some("cancelled") {
                return ControlFlow::Break(());
            }
            if !self.steers.later.is_empty() {
                return ControlFlow::Continue(None);
            }
            let after = self.sleep_after.unwrap_or(Duration::MAX);
            if let Ok(input) = shed_core::clock::timeout(after, next_wake(inputs)).await {
                return woken(input);
            }
        }
        self.state("hibernated", None);
        woken(next_wake(inputs).await)
    }

    fn tell(&self, message: &Message, outcome: SteerOutcome, reason: Option<String>) {
        if message.prompt {
            if let Some(why) = reason {
                self.say(format!("shed: a prompt was not sent: {why}")).ok();
            }
            return;
        }
        self.emit(EventKind::Steer {
            prompt: message.text.clone(),
            id: message.id.clone(),
            outcome,
            reason,
        });
    }

    pub(super) fn prompt_later(&mut self, text: String) {
        let message = Message {
            text,
            id: None,
            files: std::mem::take(&mut self.attached),
            prompt: true,
        };
        let n = self.steers.next();
        self.steers.later.insert(n, message);
    }

    pub(super) fn steer(&mut self, text: String, id: Option<String>, driver: &mut impl Driver) {
        let files = std::mem::take(&mut self.attached);
        let prompt = false;
        let message = Message {
            text,
            id,
            files,
            prompt,
        };
        let n = self.steers.next();
        if self.turns == 0 || self.restart || self.switch.is_some() || self.way.holds() {
            self.steers.later.insert(n, message);
            return;
        }
        let sent = if self.shown.capabilities.steer == Some(true) {
            driver.steer(n, &message.text, &message.files)
        } else {
            Err("the agent takes no message into a running turn (capability steer)".to_owned())
        };
        match sent {
            Ok(()) => _ = self.steers.sent.insert(n, message),
            Err(why) => self.tell(&message, SteerOutcome::Failed, Some(why)),
        }
    }

    pub(super) async fn steered(
        &mut self,
        (n, answer): (u64, Steered),
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        let Some(message) = self.steers.sent.remove(&n) else {
            return Ok(());
        };
        match answer {
            Steered::Joined => self.tell(&message, SteerOutcome::Joined, None),
            Steered::Failed(why) => self.tell(&message, SteerOutcome::Failed, Some(why)),
            Steered::Idle => _ = self.steers.later.insert(n, message),
        }
        self.release(driver).await
    }

    async fn release(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        if self.steers.sent.is_empty() {
            self.steers.by = None;
            for heard in std::mem::take(&mut self.steers.held) {
                Box::pin(self.hear(heard, driver)).await?;
            }
        }
        Ok(())
    }

    pub(super) fn undelivered(&mut self, why: &str) {
        for message in std::mem::take(&mut self.steers.sent).into_values() {
            self.tell(&message, SteerOutcome::Failed, Some(why.to_owned()));
        }
    }

    pub(super) async fn unanswered(
        &mut self,
        why: &str,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        self.undelivered(why);
        self.release(driver).await
    }

    pub(super) async fn overdue(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        if self.steers.by.is_none_or(|by| by > tokio_now()) {
            return Ok(());
        }
        let why = "the turn ended and the agent did not say whether it took the message";
        self.unanswered(why, driver).await
    }

    pub(super) fn start_later(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        while self.cancel_by.is_none()
            && !self.restart
            && self.switch.is_none()
            && !self.way.holds()
            && let Some((_, message)) = self.steers.later.pop_first()
        {
            self.tell(&message, SteerOutcome::NewTurn, None);
            let next = std::mem::replace(&mut self.attached, message.files);
            self.input(Input::Prompt(message.text), driver)?;
            if self.attached.is_empty() {
                self.attached = next;
            }
        }
        Ok(())
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        for message in std::mem::take(&mut self.steers.later).into_values() {
            let why = "the agent ended before the message was sent".to_owned();
            self.tell(&message, SteerOutcome::Failed, Some(why));
        }
    }
}
