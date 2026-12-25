use std::ffi::OsString;

pub mod cloud;
pub mod sessions;
pub mod terminal;
pub mod update;

pub use cloud::*;
pub use sessions::*;
pub use terminal::*;
pub use update::*;

pub const HIBERNATE_VAR: &str = "SHED_ACP_HIBERNATE_AFTER";

#[must_use]
pub fn hibernate_after() -> Option<String> {
    var(HIBERNATE_VAR)
}

/// The variable `key`, when set to UTF-8.
#[must_use]
pub fn var(key: &str) -> Option<String> {
    var_os(key)?.into_string().ok()
}

/// The variable `key`, when set.
#[must_use]
pub fn var_os(key: &str) -> Option<OsString> {
    shed_core::host::var_os(key).unwrap_or_else(|| std::env::var_os(key))
}

/// The loopback port `GET /status` answers on: `SHED_STATUS_PORT` (`0`: none), else 7870 for the user's own server.
#[must_use]
pub fn status_port(own: bool) -> Option<u16> {
    match var("SHED_STATUS_PORT") {
        Some(port) => port.parse().ok().filter(|&p| p != 0),
        None => own.then_some(7870),
    }
}
