use agent_client_protocol::v1::schema::{McpServer, McpServerHttp, McpServerSse};
use serde_json::Value;
use shed_proto::tools::{masked_arg, masked_url};

pub fn mcp_servers(entries: &[Value]) -> Result<Vec<McpServer>, String> {
    let parse = |(i, e): (usize, &Value)| {
        let known = (e.get("type")).is_none_or(|t| ["stdio", "http", "sse"].iter().any(|k| t == k));
        let server = serde_json::from_value(e.clone()).ok().filter(|_| known);
        let name = e.get("name").unwrap_or(&Value::Null);
        server
            .ok_or_else(|| format!("mcp_servers[{i}] {name}: not an ACP stdio, http or sse server"))
    };
    entries.iter().enumerate().map(parse).collect()
}

#[must_use]
pub fn redacted(servers: &[McpServer]) -> Vec<Value> {
    let mut shown = servers.to_vec();
    for server in &mut shown {
        let values: Vec<&mut String> = match server {
            McpServer::Stdio(s) => {
                for arg in &mut s.args {
                    *arg = masked_arg(arg);
                }
                s.env.iter_mut().map(|e| &mut e.value).collect()
            }
            McpServer::Http(McpServerHttp { url, headers, .. })
            | McpServer::Sse(McpServerSse { url, headers, .. }) => {
                *url = masked_url(url);
                headers.iter_mut().map(|h| &mut h.value).collect()
            }
            _ => Vec::new(),
        };
        for value in values {
            "***".clone_into(value);
        }
    }
    let shown = serde_json::to_value(shown).unwrap_or_default();
    serde_json::from_value(shown).unwrap_or_default()
}
