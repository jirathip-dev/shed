//! shed's API types and JSON-RPC method list.
//!
//! The wire format is newline-delimited JSON-RPC 2.0 over a Unix socket: one [`Request`] per line, one
//! [`Response`] per line. Every connection starts with [`Method::Hello`]; a client and server of
//! different products or of protocol ranges that don't overlap are refused with [`ErrorCode::Version`]. `docs/protocol.md` is generated
//! from these types (`SHED_BLESS=1 cargo test -p shed-proto --features schema`); CI fails when it drifts.
#![forbid(unsafe_code)]

pub use shed_proto_accounts as accounts;
pub use shed_proto_accounts::*;
pub use shed_proto_acp as acp;
pub use shed_proto_acp::*;
pub use shed_proto_agents as agents;
pub use shed_proto_agents::*;
pub use shed_proto_events::*;
pub use shed_proto_flow::flow::{self, Report, ReportParams};
pub use shed_proto_flow::*;
pub use shed_proto_machine as machine;
pub use shed_proto_machine::*;
pub use shed_proto_terminal as terminal;
pub use shed_proto_terminal::*;

pub mod envelope;
pub use envelope::*;
mod machines;
pub use machines::*;
pub mod method;
pub use method::*;

/// The shed version: the workspace's in shed's own build, this crate's in a packaged one.
pub const VERSION: &str = env!("SHED_VERSION");

/// The git commit this build was made from, or `unknown` outside a git checkout.
pub const BUILD: &str = env!("SHED_BUILD");

/// `<semver> (<sha>)`, as `shed --version`, `shed hello` and the server's ready line print it.
pub const LONG_VERSION: &str = concat!(env!("SHED_VERSION"), " (", env!("SHED_BUILD"), ")");

/// The wire protocol version; raise it only to drop or retype a method, field or type (`just protocol`), or to add a key to a record an older client refuses unless it knows every key. From 3 a server refuses a request field the method does not document.
pub const PROTOCOL: u32 = 14;

/// The oldest protocol this build still speaks: a server answers a client on it in its shapes, a client accepts a server on it.
pub const OLDEST_PROTOCOL: u32 = 1;

/// The JSON-RPC version string every message carries.
pub const JSONRPC: &str = "2.0";
