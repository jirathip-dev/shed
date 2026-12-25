use super::Acp;
use crate::output::Tail;
use agent_client_protocol::v1::schema::{
    ContentBlock, ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
};
use serde_json::Value;

const OPEN: usize = 64;

#[derive(Default)]
pub(super) struct Printed {
    pub output: Option<Tail>,
    pub code: Option<i32>,
    pub only: bool,
}

impl Acp {
    pub(super) fn printed(&mut self, call: &ToolCallUpdate) -> Printed {
        let record = &self.launch.command_output;
        let data = |key: &String| call.meta.as_ref()?.get(key)?.get("data")?.as_str();
        let whole = record.whole.iter().find_map(data);
        let piece = record.pieces.iter().find_map(data);
        let id = &*call.tool_call_id.0;
        let at = self.outputs.iter().position(|(open, _)| open == id);
        let mut tail = at
            .and_then(|at| self.outputs.remove(at))
            .map(|(_, tail)| tail);
        if let Some(whole) = whole {
            tail = Some(whole.into());
        }
        if let Some(piece) = piece {
            tail.get_or_insert_default().push(piece);
        }
        let failed = call.fields.status == Some(ToolCallStatus::Failed);
        if !failed && call.fields.status != Some(ToolCallStatus::Completed) {
            if let Some(tail) = tail {
                if self.outputs.len() >= OPEN {
                    self.outputs.pop_front();
                }
                self.outputs.push_back((id.to_owned(), tail));
            }
            let said = whole.or(piece).is_some();
            let only = said && call.fields == ToolCallUpdateFields::default();
            return Printed {
                only,
                ..Printed::default()
            };
        }
        let exit = |text| record.exit(text).filter(|_| failed);
        let mut code = None;
        let output = if let Some(tail) = tail {
            let own = tail.uncut().and_then(exit);
            let own = own.map(|(own, printed)| (own, Tail::from(printed)));
            own.map_or(tail, |(own, printed)| {
                code = Some(own);
                printed
            })
        } else {
            let mut tail = Tail::default();
            let blocks = call.fields.content.iter().flatten();
            for (n, text) in blocks.filter_map(text).enumerate() {
                let mut text = record.unfenced(text);
                if n > 0 {
                    tail.push("\n");
                } else if let Some((own, printed)) = exit(text) {
                    (code, text) = (Some(own), printed);
                }
                tail.push(text);
            }
            tail
        };
        Printed {
            output: Some(output),
            code,
            only: false,
        }
    }
}

fn text(block: &ToolCallContent) -> Option<&str> {
    match block {
        ToolCallContent::Content(c) => match &c.content {
            ContentBlock::Text(t) => Some(&t.text),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn exit_code(call: &ToolCallUpdate) -> Option<i32> {
    let code = |v: &Value| v["exit_code"].as_i64();
    let terminal = call.meta.as_ref().and_then(|m| m.get("terminal_exit"));
    let raw = call.fields.raw_output.as_ref().and_then(code);
    let code = raw.or_else(|| terminal.and_then(code));
    code.and_then(|c| i32::try_from(c).ok())
}
