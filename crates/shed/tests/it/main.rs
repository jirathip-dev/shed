#![cfg(test)]

mod account_remote;
mod account_token;
mod account_use;
mod acp;
mod agent;
mod backpressure;
mod cli;
mod cloud;
mod common;
#[path = "../common/ctl.rs"]
mod ctl;
#[path = "../common/detached.rs"]
mod detached;
mod handover;
mod lock;
mod machines;
#[path = "../common/program.rs"]
mod program;
mod reliability;
mod run_account;
mod run_auto;
mod run_deepseek;
mod run_env;
mod sandbox;
mod script;
mod secret;
mod server;
mod service;
mod spawn;
mod stale_lock;
mod stand;
#[path = "../common/steady.rs"]
mod steady;
mod stream;
mod update;
mod world;

fn python_agent() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_acp.py")
}

const SHED: &str = env!("CARGO_BIN_EXE_shed");
