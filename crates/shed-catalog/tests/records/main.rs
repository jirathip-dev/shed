mod addresses;
mod app_row;
mod balance;
mod built_in;
mod calls;
mod command_output;
mod config_dir;
mod env;
mod execute;
mod host_file;
mod limit;
mod login;
mod login_share;
mod model_used;
mod pick;
mod probe;
mod proxy;
mod session;
mod setup;
mod stale_lock;
mod status;
mod token;
mod usage;

use std::path::{Path, PathBuf};

use shed_catalog::Catalog;
use shed_proto::{ExecuteKeys, Provider};

fn record(agent: &str) -> Provider {
    Catalog::built_in()
        .by_agent(agent)
        .cloned()
        .unwrap_or_default()
}

fn host() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/host")
}

fn words(text: &[&str]) -> Vec<String> {
    text.iter().map(|&w| w.to_owned()).collect()
}

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

fn keys(command: &[&str], cwd: &[&str]) -> ExecuteKeys {
    ExecuteKeys {
        command_keys: words(command),
        cwd_keys: words(cwd),
    }
}
