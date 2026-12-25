use serde_json::Value;
use shed_proto::Provider;

use super::tool;
use crate::Heard;
use crate::output::Tail;

pub(super) fn results(line: &Value, provider: &Provider) -> Vec<Heard> {
    let content = line.pointer("/message/content").and_then(Value::as_array).into_iter().flatten();
    let results = content.filter(|c| c["type"] == "tool_result");
    let shell = &line["tool_use_result"];
    let ran = shell["stdout"].is_string() && shell["interrupted"] != true;
    let heard = |c: &Value| {
        let failed = c["is_error"] == true;
        let mut call = tool(&c["tool_use_id"], if failed { "failed" } else { "completed" });
        let said = said(&c["content"]);
        let record = provider.command_output.as_ref().filter(|_| failed);
        if let Some((code, text)) = record.and_then(|r| r.exit(&said)) {
            (call.exit_code, call.output) = (Some(code), Some(text.into()));
        } else {
            call.exit_code = (!failed && ran).then_some(0);
            let shell = printed(shell).filter(|_| !failed);
            call.output = Some(shell.unwrap_or_else(|| said.into()));
        }
        Heard::Tool(call)
    };
    results.map(heard).collect()
}

fn said(content: &Value) -> String {
    let blocks = content.as_array().into_iter().flatten();
    let texts: Vec<_> = blocks.filter_map(|b| b["text"].as_str()).collect();
    content.as_str().map_or_else(|| texts.join("\n"), str::to_owned)
}

fn printed(shell: &Value) -> Option<Tail> {
    let (out, err) = (shell["stdout"].as_str()?, shell["stderr"].as_str()?);
    if shell["isImage"] == true || shell["backgroundTaskId"].is_string() {
        return None;
    }
    let aborted = (shell["interrupted"] == true).then(|| "[Command was aborted before completion]".to_owned());
    let saved = shell["persistedOutputPath"].as_str().map(|path| {
        let size = shell["persistedOutputSize"].as_u64();
        let size = size.map_or_else(String::new, |s| format!(" ({s} bytes total)"));
        format!("[Output truncated{size}: full output saved to {path}]")
    });
    let mut tail = Tail::default();
    let parts = [Some(out), Some(err), aborted.as_deref(), saved.as_deref()];
    for (n, part) in parts.into_iter().flatten().filter(|p| !p.is_empty()).enumerate() {
        if n > 0 {
            tail.push("\n");
        }
        tail.push(part);
    }
    Some(tail)
}
