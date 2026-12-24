use shed_proto::{EmitParams, EventKind, Method};

use crate::call::Session;
use crate::{Shared, handover, lock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FastTextEmit {
    name: String,
    event: String,
    text: String,
    #[serde(default)]
    parent_call: Option<String>,
    #[serde(default)]
    replay: bool,
}

pub(crate) async fn try_fast_text(registry: &Shared, session: &mut Session, line: &str) -> bool {
    if session.inside || session.protocol.is_none() || !session.readonly.is_empty() {
        return false;
    }
    let Some(params_json) = line
        .strip_prefix(r#"{"jsonrpc":"2.0","method":"emit","params":"#)
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<FastTextEmit>(params_json) else {
        return false;
    };
    if parsed.event != "text" || parsed.name.contains(':') {
        return false;
    }
    let params = EmitParams {
        name: parsed.name,
        kind: EventKind::Text {
            text: parsed.text,
            parent_call: parsed.parent_call,
        },
        replay: parsed.replay,
    };
    session.busy = handover::enter(Method::Emit.name()).await;
    let work = {
        let mut reg = lock(registry);
        reg.emit_only(params)
            .ok()
            .flatten()
            .map(|after| (after, reg.providers.clone(), reg.path.clone()))
    };
    if let Some((after, providers, path)) = work {
        after.run(&providers, &path);
    }
    session.busy = None;
    tokio::task::coop::consume_budget().await;
    true
}
