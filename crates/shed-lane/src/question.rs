use super::writer::Out;
use super::{Driver, Lane};
use serde_json::{Map, Value};
use shed_host::lane::withdrawn;
use shed_proto::{AnswerAction, EventKind, Question};

fn about(question: &Question) -> Option<String> {
    question.message.lines().next().map(str::to_owned)
}

impl Lane {
    pub(super) fn agent_left(&mut self) {
        self.asks.clear();
        self.open.clear();
        self.children.clear();
        let waited = ["blocked", "waiting-approval"].contains(&self.last.0.as_str());
        let goes_on = (self.switch.as_ref()).is_some_and(|s| s.deliver.is_some());
        if waited && goes_on {
            self.state("working", None);
        } else {
            self.settle();
        }
    }

    pub(super) fn waiting(&self) -> bool {
        !(self.asks.is_empty() && self.shown.questions.is_empty())
    }

    pub(super) fn waits(&mut self) -> bool {
        if let Some(question) = self.shown.questions.last() {
            let note = about(question);
            if self.last != ("blocked".to_owned(), note.clone()) {
                self.state("blocked", note);
            }
        } else if let Some((_, _, tool)) = self.asks.back()
            && self.last.0 == "blocked"
        {
            let tool = Some(tool.clone());
            self.state("waiting-approval", tool);
        }
        self.waiting()
    }

    pub(super) fn state_under(&mut self, state: &str, note: Option<String>) {
        match self.shown.questions.last().map(about) {
            Some(asked) => self.state("blocked", asked),
            None => self.state(state, note),
        }
    }

    pub(super) fn question(&mut self, question: Question) {
        self.emit(EventKind::Question(Box::new(question.clone())));
        self.shown.questions.push(question);
        self.show_questions();
        self.waits();
    }

    pub(super) fn answer(
        &mut self,
        request: &str,
        (action, content): (AnswerAction, Map<String, Value>),
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        let open = &self.shown.questions;
        let Some(question) = open.iter().find(|q| q.id == request) else {
            return self.say(format!("shed: no question {request:?} is waiting"));
        };
        if action == AnswerAction::Accept
            && let Err(why) = question.check(&content)
        {
            return self.say(format!("shed: question {request}: {why}"));
        }
        let given = question.fields.iter().map(|f| f.id.clone());
        let given = given.filter(|id| content.contains_key(id)).collect();
        driver.answer(request, action, content)?;
        self.shown.questions.retain(|q| q.id != request);
        self.emit(EventKind::QuestionClosed {
            id: request.to_owned(),
            outcome: action.word().to_owned(),
            fields: given,
        });
        self.show_questions();
        self.settle();
        Ok(())
    }

    pub(super) fn taken_back(&mut self, id: &str) {
        if self.withdraw(Some(id)) {
            self.settle();
        }
    }

    pub(super) fn withdraw(&mut self, only: Option<&str>) -> bool {
        let all = std::mem::take(&mut self.shown.questions);
        let (gone, kept): (Vec<_>, Vec<_>) =
            (all.into_iter()).partition(|q| only.is_none_or(|id| q.id == id));
        self.shown.questions = kept;
        for question in &gone {
            self.emit(withdrawn(question.id.clone()));
        }
        if !gone.is_empty() {
            self.show_questions();
        }
        !gone.is_empty()
    }

    pub(super) fn unask(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        for question in &self.shown.questions {
            driver.answer(&question.id, AnswerAction::Cancel, Map::new())?;
        }
        self.withdraw(None);
        Ok(())
    }

    pub(super) fn close_asked(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        let asked = self.waiting();
        for (id, ..) in std::mem::take(&mut self.asks) {
            driver.approve(&id, None)?;
        }
        self.unask(driver)?;
        if asked {
            self.settle();
        }
        Ok(())
    }

    fn show_questions(&self) {
        let shown = EventKind::Session(Box::new(self.shown.clone()));
        self.send(Out::Emit(shown)).ok();
    }
}
