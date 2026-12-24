use crate::TerminalInfo;
use shed_proto_flow::flow::{Flow, Life};

impl TerminalInfo {
    /// Whether its program runs: `flow.state` is `starting`, `running`, `asleep` or `done`.
    #[must_use]
    pub fn live(&self) -> bool {
        matches!(
            self.flow.state,
            Life::Starting | Life::Running | Life::Asleep | Life::Done
        )
    }
}

pub(crate) fn free() -> Flow<Life> {
    Flow {
        state: Life::Free,
        since: 0,
        row: String::new(),
        stuck: None,
    }
}
