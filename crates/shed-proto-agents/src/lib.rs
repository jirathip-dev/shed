//! shed's agent records: what shed knows about each agent program, and the agents it has.
#![forbid(unsafe_code)]

#[cfg(doc)]
use shed_proto_acp::AcpSession;

mod calls;
mod list;
mod read;
mod record;
mod session;

pub use calls::{Action, Call, Calls, Class, McpTitle};
pub use list::*;
pub use record::{
    Cache, CommandOutput, DriverKind, ExecuteKeys, LoginShare, ModelUsed, Picked, Provider, Quota,
    StaleLock, Stream,
};
pub use session::{
    Addr, Ask, AskList, Brief, Builtin, Channel, Gap, Hide, Listed, Session, Setup, Switch,
    ToolList, Want,
};
