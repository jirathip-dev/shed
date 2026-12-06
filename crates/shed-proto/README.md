# shed-proto

shed's API types and JSON-RPC method list: the requests, results, events and error codes a shed server and its
clients exchange over the Unix socket. Most callers want [`shed-client`](https://crates.io/crates/shed-client),
which re-exports this crate as `shed_client::proto`.

The crate's version is its Rust API's SemVer; `PROTOCOL` is the wire protocol's number and moves on its own. The
compatibility rule is in shed-client's README.

Licensed under MIT or Apache-2.0, at your option.
