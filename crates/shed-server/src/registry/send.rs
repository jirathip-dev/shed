use super::Registry;
use crate::call::{internal, invalid};
use crate::input::{DRAFT_WAIT, Sent, Turn};
use shed_core::Terminal;
use shed_proto::{ErrorCode, Input, RpcError, SendParams, TerminalInfo};
use std::sync::Arc;

fn inputs(p: &mut SendParams) -> Result<Vec<Input>, RpcError> {
    let text = std::mem::take(&mut p.text);
    let mut inputs = if text.starts_with('\x1e') {
        shed_proto::unframe(&text).ok_or_else(|| invalid("text is not whole frames"))?
    } else {
        vec![Input::Prompt(text)]
    };
    for input in inputs.iter_mut().filter(|_| p.steer) {
        if let Input::Prompt(text) = input {
            *input = Input::Steer {
                text: std::mem::take(text),
                id: p.id.clone(),
            };
        }
    }
    Ok(inputs)
}

fn steerable(info: &TerminalInfo) -> Result<(), RpcError> {
    let name = &info.name;
    if info.acp.is_none() {
        let why = format!("{name} is not an ACP terminal, so it has no turn to join");
        return Err(invalid(why));
    }
    let session = info.session.as_ref().filter(|s| !s.id.is_empty());
    let session = session.ok_or_else(|| invalid(format!("{name}'s ACP session is not ready")))?;
    if session.driver == "stream" || session.capabilities.steer != Some(true) {
        let why = format!("{name}'s agent takes no message into a running turn (capability steer)");
        return Err(invalid(why));
    }
    Ok(())
}

fn turn(inputs: &[Input]) -> Turn {
    if inputs.iter().any(|i| matches!(i, Input::Prompt(_))) {
        Turn::New
    } else if inputs.iter().any(|i| matches!(i, Input::Steer { .. })) {
        Turn::Join
    } else {
        Turn::None
    }
}

impl Registry {
    pub(crate) fn send(&mut self, mut p: SendParams) -> Result<Sent, RpcError> {
        let info = &self.entry(&p.name)?.info;
        let mut makes = Turn::None;
        let acp = info.acp.is_some();
        if p.steer {
            steerable(info)?;
        }
        if acp {
            let inputs = inputs(&mut p)?;
            makes = turn(&inputs);
            if inputs.iter().any(|i| matches!(i, Input::Steer { .. })) {
                steerable(info)?;
            }
            p.text = inputs.iter().map(shed_proto::frame).collect();
        }
        let term = (self.live(&p.name).map(Arc::clone)).or_else(|_| self.input(&p.name))?;
        self.with_attachments(&mut p)?;
        let mut bytes = p.text.into_bytes();
        if !acp && !p.no_paste && term.bracketed_paste() {
            bytes = [b"\x1b[200~".as_slice(), &bytes, b"\x1b[201~"].concat();
        }
        if !acp && !p.no_enter {
            bytes.push(b'\r');
        }
        let draft = Arc::clone(&self.entry(&p.name)?.draft);
        let wait = p.draft_wait.unwrap_or(DRAFT_WAIT);
        let admitted = draft.admit(wait);
        if admitted.is_some() {
            self.admits(&p.name, &term, makes)?;
        }
        Ok(Sent {
            name: p.name,
            term,
            bytes,
            draft,
            wait,
            turn: makes,
            admitted,
        })
    }

    pub(crate) fn admitted(
        &mut self,
        name: &str,
        term: &Arc<Terminal>,
        turn: Turn,
    ) -> Result<(), RpcError> {
        self.refresh()?;
        if self.live(name).is_ok_and(|now| !Arc::ptr_eq(now, term)) {
            let why = format!("{name}: the run this send was for has ended");
            return Err(RpcError::new(ErrorCode::NoSuchTerminal, why));
        }
        self.admits(name, term, turn)
    }

    fn admits(&mut self, name: &str, term: &Arc<Terminal>, turn: Turn) -> Result<(), RpcError> {
        if turn == Turn::None {
            return self.input(name).map(drop);
        }
        term.try_wait().map_err(internal)?;
        self.input(name)?;
        crate::input::working(term, turn);
        if let Some(entry) = self.entries.get_mut(name) {
            self.log.hear(entry, term);
        }
        Ok(())
    }
}
