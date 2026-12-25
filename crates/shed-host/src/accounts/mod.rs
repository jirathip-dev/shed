pub mod cli;
mod usage;

use std::path::{Path, PathBuf};

pub use usage::{quota, spent};

use crate::proto::Provider;
use crate::providers;

pub fn home() -> PathBuf {
    crate::config::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

#[must_use]
pub fn records_in(dir: &Path) -> Vec<Provider> {
    let catalog = providers::Catalog::load(dir).0;
    let held = catalog.iter().map(|e| &e.provider);
    let held = held.filter(|p| p.config_dir_var.is_some() || p.balance.is_some());
    held.cloned()
        .map(|mut p| {
            cli::discover(&p.agent, &mut p.env);
            p
        })
        .collect()
}
