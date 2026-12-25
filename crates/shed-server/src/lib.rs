#![forbid(unsafe_code)]

mod accounts;
mod call;
mod cloud;
mod code;
mod dispatch;
mod fast_text;
mod files;
mod flows;
pub mod guest;
pub mod handover;
mod input;
mod inside;
#[cfg(test)]
mod late;
mod links;
mod probe;
mod proxy;
mod registry;
mod script;
mod secrets;
pub mod serve;
#[cfg(test)]
mod temp;

use std::sync::{Arc, Mutex};

use registry::Registry;
pub use serve::{Hooks, serve};
use shed_host::{
    Error, HEARTBEAT, Paths, WRITE_TIMEOUT, agents, changes, clock, config, events, install, lane,
    limit, lock, machines, mcp, models, ops, proctree, proto, providers, runner, sandbox, screen,
    search, send, slots, stale_lock, stats, tools, uploads,
};
#[cfg(test)]
use temp::temp_dir;

type Shared = Arc<Mutex<Registry>>;
