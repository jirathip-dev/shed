use super::Registry;
use crate::input::{DRAFT_WAIT, Sent};
use shed_core::Terminal;
use shed_proto::{ErrorCode, RpcError, SendParams};
use std::sync::Arc;

fn frames(text: String) -> Result<(String, bool), RpcError> {
    if !text.starts_with('\x1e') {
        return Ok((shed_proto::frame(&shed_proto::Input::Prompt(text)), true));
    }
    let inputs = shed_proto::unframe(&text)
        .ok_or_else(|| RpcError::new(ErrorCode::InvalidParams, "text is not whole frames"))?;
    let turn = (inputs.iter()).any(|i| matches!(i, shed_proto::Input::Prompt(_)));
    Ok((inputs.iter().map(shed_proto::frame).collect(), turn))
}

impl Registry {
    pub(crate) fn send(&mut self, mut p: SendParams) -> Result<Sent, RpcError> {
        let term = (self.live(&p.name).map(Arc::clone)).or_else(|_| self.input(&p.name))?;
        let acp = self.entry(&p.name)?.info.acp.is_some();
        let mut turn = false;
        if acp {
            (p.text, turn) = frames(std::mem::take(&mut p.text))?;
        }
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
            self.input(&p.name)?;
        }
        Ok(Sent {
            name: p.name,
            term,
            bytes,
            draft,
            wait,
            turn,
            admitted,
        })
    }

    pub(crate) fn admitted(&mut self, name: &str, term: &Arc<Terminal>) -> Result<(), RpcError> {
        self.refresh()?;
        if self.live(name).is_ok_and(|now| !Arc::ptr_eq(now, term)) {
            let why = format!("{name}: the run this send was for has ended");
            return Err(RpcError::new(ErrorCode::NoSuchTerminal, why));
        }
        self.input(name).map(drop)
    }
}
