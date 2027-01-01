use super::account::Switch;
use super::course::{Course, Fact, Next, Place};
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

pub(super) struct Message {
    text: String,
    id: Option<String>,
    files: Vec<PathBuf>,
    prompt: bool,
}

#[derive(Default)]
pub(crate) struct Steers {
    next: u64,
    books: BTreeMap<u64, (Place, Message)>,
    held: Vec<Heard>,
    pub(super) by: Option<Instant>,
}

impl Steers {
    pub(super) fn hold(&mut self, heard: Heard) -> Option<Heard> {
        let ended = !self.held.is_empty() || matches!(heard, Heard::TurnEnd { .. });
        if !self.any(Place::Sent) || !ended || matches!(heard, Heard::Steered(..)) {
            return Some(heard);
        }
        self.by.get_or_insert_with(|| tokio_now() + ANSWER_WITHIN);
        self.held.push(heard);
        None
    }

    pub(super) fn any(&self, place: Place) -> bool {
        self.books.values().any(|(at, _)| *at == place)
    }

    pub(super) fn step(&mut self, next: Course, fact: Fact) -> Vec<(Message, SteerOutcome)> {
        let mut told = Vec::new();
        for (n, (place, message)) in std::mem::take(&mut self.books) {
            match place.after(next, fact) {
                Next::Waits(place) => _ = self.books.insert(n, (place, message)),
                Next::Told(outcome) => told.push((message, outcome)),
            }
        }
        told
    }

    fn keep(&mut self, place: Place, message: Message) {
        self.books.insert(self.next, (place, message));
        self.next += 1;
    }

    fn first_later(&mut self) -> Option<Message> {
        let mut later = self.books.iter().filter(|(_, (at, _))| *at == Place::Later);
        let n = later.next().map(|(n, _)| *n)?;
        self.books.remove(&n).map(|(_, message)| message)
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
        start: Start,
    ) -> Result<bool, Failed> {
        let drove = self.converse(driver, inputs, cwd, start).await;
        let why = "the agent stopped before it said whether it took the message";
        self.unanswered(why, driver).await.ok();
        self.withdraw(None);
        if matches!(drove, Ok(true)) {
            self.agent_left();
        }
        drove
    }

    pub(super) async fn between(
        &mut self,
        inputs: &mut UnboundedReceiver<Input>,
        relaunched: bool,
        go: impl FnOnce(&mut Self, &Switch) -> Result<(), String>,
    ) -> ControlFlow<(), Option<Input>> {
        let mut deliver = None;
        if relaunched {
            self.step(Fact::Relaunched, "");
        } else if self.switch.is_none() {
            match self.asleep(inputs).await? {
                Some(Input::Account(to)) => self.moving(to),
                input => deliver = input.and_then(|input| self.keep(input)),
            }
        }
        if let Some(sw) = self.switch.take() {
            match go(self, &sw) {
                Ok(()) => {
                    (self.last, self.go_on) = (("idle".to_owned(), None), sw.go_on);
                    self.step(Fact::Moved, "");
                }
                Err(why) => self.stayed(&why),
            }
        }
        ControlFlow::Continue(deliver)
    }

    pub(super) async fn asleep(
        &mut self,
        inputs: &mut UnboundedReceiver<Input>,
    ) -> ControlFlow<(), Option<Input>> {
        let woken = |input: Option<Input>| match input {
            Some(input) => ControlFlow::Continue(Some(input)),
            None => ControlFlow::Break(()),
        };
        let restarts = self.restart;
        self.step(Fact::Relaunched, "");
        if restarts {
            if !self.resumable && self.ended.as_deref() == Some("cancelled") {
                return ControlFlow::Break(());
            }
            if self.steers.any(Place::Later) {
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

    pub(super) fn tell(&self, message: &Message, outcome: SteerOutcome, reason: Option<String>) {
        if message.prompt && outcome == SteerOutcome::NewTurn {
            return;
        }
        self.emit(EventKind::Steer {
            prompt: message.text.clone(),
            id: message.id.clone(),
            outcome,
            reason,
        });
    }

    fn message(&mut self, text: String, id: Option<String>, prompt: bool) -> Message {
        let files = std::mem::take(&mut self.attached);
        Message {
            text,
            id,
            files,
            prompt,
        }
    }

    pub(super) fn prompt_later(&mut self, text: String) {
        let message = self.message(text, None, true);
        self.steers.keep(Place::Later, message);
    }

    fn keep(&mut self, input: Input) -> Option<Input> {
        let message = match input {
            Input::Prompt(text) => self.message(text, None, true),
            Input::Steer { text, id } => self.message(text, id, false),
            input => return Some(input),
        };
        self.steers.keep(Place::Later, message);
        None
    }

    pub(super) fn unread(&mut self, inputs: &mut UnboundedReceiver<Input>) {
        inputs.close();
        while let Ok(input) = inputs.try_recv() {
            self.keep(input);
        }
    }

    pub(super) fn steer(&mut self, text: String, id: Option<String>, driver: &mut impl Driver) {
        let message = self.message(text, id, false);
        let place = self.steers_to();
        if place == Place::Sent {
            let sent = if self.shown.capabilities.steer == Some(true) {
                driver.steer(self.steers.next, &message.text, &message.files)
            } else {
                Err("the agent takes no message into a running turn (capability steer)".to_owned())
            };
            if let Err(why) = sent {
                self.tell(&message, SteerOutcome::Failed, Some(why));
                return;
            }
        }
        self.steers.keep(place, message);
    }

    pub(super) async fn steered(
        &mut self,
        (n, answer): (u64, Steered),
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        let sent = self
            .steers
            .books
            .get(&n)
            .is_some_and(|m| m.0 == Place::Sent);
        let Some((_, message)) = self.steers.books.remove(&n).filter(|_| sent) else {
            return Ok(());
        };
        match answer {
            Steered::Joined => self.tell(&message, SteerOutcome::Joined, None),
            Steered::Failed(why) => self.tell(&message, SteerOutcome::Failed, Some(why)),
            Steered::Idle => _ = self.steers.books.insert(n, (Place::Later, message)),
        }
        self.release(driver).await
    }

    async fn release(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        if !self.steers.any(Place::Sent) {
            self.steers.by = None;
            for heard in std::mem::take(&mut self.steers.held) {
                Box::pin(self.hear(heard, driver)).await?;
            }
        }
        Ok(())
    }

    pub(super) async fn unanswered(
        &mut self,
        why: &str,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        self.step(Fact::Unsaid, why);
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
        while self.free() && self.steers.any(Place::Later) {
            if let Some(to) = self.elsewhere() {
                let (go_on, why) = (None, "limit");
                self.moves(Switch { to, go_on, why }, true);
                return Ok(());
            }
            if let Some(message) = self.steers.first_later() {
                if let Err(why) = self.submit(&message.text, &message.files, driver) {
                    self.tell(&message, SteerOutcome::Failed, Some(why.clone()));
                    return Err(why);
                }
                self.tell(&message, SteerOutcome::NewTurn, None);
                self.submitted(message.text);
            }
        }
        Ok(())
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.step(Fact::Ended, "the agent ended before the message was sent");
    }
}
