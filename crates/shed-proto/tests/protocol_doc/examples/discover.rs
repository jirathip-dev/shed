use serde_json::{Value, json};
use shed_proto::openrpc;

pub(crate) fn example() -> (Value, Value) {
    let doc = openrpc();
    (
        json!({}),
        json!({"openrpc": doc["openrpc"], "info": doc["info"]}),
    )
}
