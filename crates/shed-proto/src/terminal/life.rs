use crate::flow::{Flow, Life};
use crate::{State, TerminalInfo};

impl TerminalInfo {
    /// Whether its program runs: `flow.state` is `starting`, `running`, `asleep` or `done`; from a server before the flow, `state` is `running`.
    #[must_use]
    pub fn live(&self) -> bool {
        match self.flow.state {
            Life::Free => self.state == State::Running,
            Life::Starting | Life::Running | Life::Asleep | Life::Done => true,
            Life::Exited | Life::Gone => false,
        }
    }
}

pub(super) fn free() -> Flow<Life> {
    Flow {
        state: Life::Free,
        since: 0,
        row: String::new(),
        stuck: None,
    }
}
