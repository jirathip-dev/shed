use std::ffi::OsString;

pub mod sessions;
pub mod terminal;
pub mod update;

pub use sessions::*;
pub use terminal::*;
pub use update::*;

pub(crate) const HIBERNATE_VAR: &str = "SHED_ACP_HIBERNATE_AFTER";

#[must_use]
pub(crate) fn hibernate_after() -> Option<String> {
    var(HIBERNATE_VAR)
}

/// The variable `key`, when set to UTF-8.
#[must_use]
pub fn var(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

/// The variable `key`, when set.
#[must_use]
pub fn var_os(key: &str) -> Option<OsString> {
    std::env::var_os(key)
}
