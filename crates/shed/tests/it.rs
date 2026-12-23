#![cfg(test)]

mod account_remote;
mod account_token;
mod account_use;
#[path = "acp/main.rs"]
mod acp;
mod backpressure;
#[path = "cli/main.rs"]
mod cli;
mod common;
#[path = "common/ctl.rs"]
mod ctl;
#[path = "common/detached.rs"]
mod detached;
mod handover;
mod lock;
#[path = "machines/main.rs"]
mod machines;
#[path = "reliability/main.rs"]
mod reliability;
mod run_account;
mod run_auto;
mod run_deepseek;
mod run_env;
mod sandbox;
#[path = "script/main.rs"]
mod script;
mod secret;
#[path = "server/main.rs"]
mod server;
#[path = "service/main.rs"]
mod service;
mod stale_lock;
#[path = "common/steady.rs"]
mod steady;
mod stream;
#[path = "common/turn.rs"]
mod turn;
mod update;

const SHED: &str = env!("CARGO_BIN_EXE_shed");
