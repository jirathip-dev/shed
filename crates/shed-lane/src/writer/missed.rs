use super::push_emit;
use shed_host::lane::Told;
use shed_proto::{EventKind, Method, Reported, StateParams};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const SURE: u8 = 2;

#[derive(Default)]
pub(crate) struct Missed {
    pub(crate) told: Arc<Mutex<Told>>,
    calls: Vec<u8>,
    beats: u8,
    fresh: bool,
    taken: Arc<AtomicBool>,
}

pub(super) fn push_state(calls: &mut Vec<u8>, name: &str, report: Reported) {
    let name = name.to_owned();
    let params = StateParams { name, report };
    calls.extend(shed_client::notification(Method::State, &params).unwrap_or_default());
}

impl Missed {
    pub(super) fn teller(&self) -> impl Fn() -> Vec<u8> + Send + use<> {
        let (told, taken) = (Arc::clone(&self.told), Arc::clone(&self.taken));
        move || {
            let told = crate::lock(&told);
            taken.store(true, Ordering::SeqCst);
            serde_json::to_vec(&*told).unwrap_or_default()
        }
    }

    pub(super) fn taken(&self) -> bool {
        self.taken.swap(false, Ordering::SeqCst)
    }

    pub(super) fn emitted(&mut self, kind: &EventKind) {
        if matches!(
            kind,
            EventKind::Question(_) | EventKind::QuestionClosed { .. }
        ) {
            crate::lock(&self.told).forms.push(kind.clone());
            (self.beats, self.fresh) = (0, true);
        }
    }

    pub(super) fn reported(&mut self, report: Reported) {
        let mut told = crate::lock(&self.told);
        told.reported = Some(report);
        self.fresh |= !told.forms.is_empty();
    }

    pub(super) fn on_connect(&mut self) -> &[u8] {
        self.beats = 0;
        &self.calls
    }

    pub(super) fn keep(&mut self, name: &str) {
        if !std::mem::take(&mut self.fresh) {
            return;
        }
        self.calls.clear();
        let told = crate::lock(&self.told);
        for form in &told.forms {
            if let Ok(json) = serde_json::to_vec(form) {
                push_emit(&mut self.calls, name, &json, false);
            }
        }
        if let Some(report) = told.reported.clone().filter(|_| !told.forms.is_empty()) {
            push_state(&mut self.calls, name, report);
        }
    }

    pub(super) fn beat(&mut self, name: &str) {
        self.beats = self.beats.saturating_add(1);
        if self.beats == SURE {
            crate::lock(&self.told).forget_closed();
            self.fresh = true;
            self.keep(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shed_host::lane::withdrawn;
    use shed_proto::Question;

    fn asked(id: &str) -> EventKind {
        EventKind::Question(Box::new(Question {
            id: id.to_owned(),
            ..Question::default()
        }))
    }

    fn again(missed: &mut Missed) -> Vec<String> {
        let calls = String::from_utf8(missed.on_connect().to_vec()).unwrap();
        let calls = calls.lines().map(|line| {
            let call: serde_json::Value = serde_json::from_str(line).unwrap();
            let of = |key: &str| call["params"][key].as_str().unwrap_or("-").to_owned();
            format!("{} {} {}", of("event"), of("id"), of("state"))
        });
        calls.collect()
    }

    #[test]
    fn a_new_connection_gets_the_forms_and_the_state_until_two_beats_have_passed() {
        let mut missed = Missed::default();
        let state = |state: &str| Reported {
            state: state.to_owned(),
            ..Reported::default()
        };
        missed.reported(state("working"));
        missed.keep("t");
        assert_eq!(again(&mut missed), Vec::<String>::new(), "no form, no call");
        for kind in [asked("q1"), asked("q2"), withdrawn("q1".to_owned())] {
            missed.emitted(&kind);
        }
        missed.reported(state("blocked"));
        assert_eq!(again(&mut missed), Vec::<String>::new(), "not sent yet");
        missed.keep("t");
        let all = [
            "question q1 -",
            "question q2 -",
            "question_closed q1 -",
            "- - blocked",
        ];
        assert_eq!(again(&mut missed), all);
        missed.beat("t");
        assert_eq!(again(&mut missed), all, "a new connection counts anew");
        missed.beat("t");
        missed.beat("t");
        assert_eq!(again(&mut missed), ["question q2 -", "- - blocked"]);
    }
}
