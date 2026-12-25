mod choose;
pub mod launch;
pub mod order;
pub mod portable;
pub mod sessions;
pub mod setting;
pub mod transcript;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
pub use shed_proto::Policy;
use shed_proto::{EventKind, Question, Reported};

/// The states only an ACP lane reports, beside `working`, `done` and `error`.
pub const LANE_STATES: [&str; 4] = ["running", "waiting-approval", "rate-limited", "hibernated"];

pub const AUTH: &str = "auth: ";
pub const GO_ON: &str = "Your account hit its usage limit, so shed moved this session to another account. \
                     Go on where you left off.";

/// Where the bridge of terminal `name` lends its PTY's master to a server on `socket` that starts again.
#[must_use]
pub fn pty_socket(socket: &Path, name: &str) -> PathBuf {
    socket.with_file_name(format!("pty-{name}.sock"))
}

/// What a lane's bridge says as it lends its PTY's master to a server that starts again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// The lane's last state.
    #[serde(flatten)]
    pub reported: Option<Reported>,
    /// The form events that server may have missed, oldest first, with the `question` of every form still open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<EventKind>,
}

impl Told {
    /// The forms still open.
    #[must_use]
    pub fn open(&self) -> Vec<&Question> {
        let mut open: Vec<&Question> = Vec::new();
        for form in &self.forms {
            match form {
                EventKind::Question(question) => open.push(question),
                EventKind::QuestionClosed { id, .. } => open.retain(|q| q.id != *id),
                _ => {}
            }
        }
        open
    }

    /// Keeps only the forms still open.
    pub fn forget_closed(&mut self) {
        let open = self.open().into_iter().cloned().map(Box::new);
        self.forms = open.map(EventKind::Question).collect();
    }
}

/// The event of a form that ended without an answer.
#[must_use]
pub fn withdrawn(id: String) -> EventKind {
    EventKind::QuestionClosed {
        id,
        outcome: "withdrawn".to_owned(),
        fields: Vec::new(),
    }
}
