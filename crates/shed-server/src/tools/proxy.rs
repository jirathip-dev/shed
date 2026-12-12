use std::collections::BTreeSet;

use serde_json::{Value, json};
use shed_proto::Server;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc::unbounded_channel;

use super::upstream::Upstream;

struct Filter {
    server: Server,
    listing: BTreeSet<String>,
}

impl Filter {
    fn outgoing(&mut self, message: &Value) -> Option<Value> {
        let id = message.get("id")?;
        match message.get("method").and_then(Value::as_str) {
            Some("tools/list") => {
                self.listing.insert(id.to_string());
                None
            }
            Some("tools/call") => {
                let tool = message.pointer("/params/name").and_then(Value::as_str);
                let tool = tool.unwrap_or_default();
                if self.server.allows(tool) {
                    return None;
                }
                let why = format!("tool {tool} of {} is not allowed", self.server.name);
                let error = json!({"code": -32602, "message": why});
                Some(json!({"jsonrpc": "2.0", "id": id, "error": error}))
            }
            _ => None,
        }
    }

    fn incoming(&mut self, message: &mut Value) {
        let listed = message
            .get("id")
            .is_some_and(|id| self.listing.remove(&id.to_string()));
        let tools = message
            .pointer_mut("/result/tools")
            .and_then(Value::as_array_mut);
        if let Some(tools) = tools.filter(|_| listed) {
            let name = |t: &Value| {
                t.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            tools.retain(|t| self.server.allows(&name(t)));
        }
    }
}

/// Speaks MCP on stdin and stdout for `server`, whose keys it holds: only its allowed tools are listed or called.
pub fn run(server: Server) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.map_err(|e| e.to_string())?.block_on(serve(server))
}

async fn serve(server: Server) -> Result<(), String> {
    let (back, mut heard) = unbounded_channel::<Value>();
    let (done, mut ended) = unbounded_channel::<Value>();
    let mut upstream = Upstream::open(&server, back.clone(), done)?;
    let mut filter = Filter {
        server,
        listing: BTreeSet::new(),
    };
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
                match filter.outgoing(&message) {
                    Some(refused) => { back.send(refused).ok(); }
                    None => upstream.send(message).await,
                }
            }
            Some(mut message) = heard.recv() => {
                filter.incoming(&mut message);
                let line = format!("{message}\n");
                if stdout.write_all(line.as_bytes()).await.and(stdout.flush().await).is_err() {
                    break;
                }
            }
            Some(_) = ended.recv() => break,
        }
    }
    while let Ok(mut message) = heard.try_recv() {
        filter.incoming(&mut message);
        stdout
            .write_all(format!("{message}\n").as_bytes())
            .await
            .ok();
    }
    stdout.flush().await.ok();
    Ok(())
}
