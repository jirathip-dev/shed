#[cfg(test)]
pub(crate) mod fixture;

use serde_json::Value;
pub(crate) use shed_host::tools::*;
use shed_proto::Provider;

/// The MCP servers in the form the agent of `record` reads.
#[must_use]
pub fn config(record: &Provider, servers: &[Value]) -> String {
    let stream =
        (record.stream.as_ref()).filter(|_| record.driver == shed_proto::DriverKind::Stream);
    match stream.and_then(|s| crate::providers::wire(&s.wire)) {
        Some(wire) => wire.mcp(servers),
        None => Value::from(servers.to_vec()).to_string(),
    }
}
