use super::Registry;
use crate::input::Input;
use shed_proto::{AnswerAction, AnswerParams, ErrorCode, RpcError};
use std::sync::Arc;

impl Registry {
    pub(crate) fn answer(&self, p: AnswerParams) -> Result<Input, RpcError> {
        let bad = |why: String| RpcError::new(ErrorCode::InvalidParams, why);
        let info = &self.entry(&p.name)?.info;
        let not = || bad(format!("{} is not an ACP terminal", p.name));
        info.acp.as_ref().ok_or_else(not)?;
        let open = info.session.as_ref().map(|s| s.questions.as_slice());
        let open = open.unwrap_or_default();
        let ids: Vec<&str> = open.iter().map(|q| q.id.as_str()).collect();
        let ids = if ids.is_empty() {
            "none".to_owned()
        } else {
            ids.join(", ")
        };
        let question = match (&p.request, open) {
            (Some(request), _) => open.iter().find(|q| q.id == *request),
            (None, [only]) => Some(only),
            (None, _) => None,
        };
        let question = question.ok_or_else(|| {
            let what = (p.request.as_ref()).map_or("name the question".to_owned(), |r| {
                format!("no question {r:?} is open")
            });
            bad(format!("{}: {what}; open: {ids}", p.name))
        })?;
        if p.action == AnswerAction::Accept {
            question.check(&p.content).map_err(bad)?;
        } else if !p.content.is_empty() {
            return Err(bad("only accept takes content".to_owned()));
        }
        let text = shed_proto::frame(&shed_proto::Input::Answer {
            request: question.id.clone(),
            action: p.action,
            content: p.content,
        });
        Ok(Input::Now(
            Arc::clone(self.live(&p.name)?),
            text.into_bytes(),
        ))
    }
}
