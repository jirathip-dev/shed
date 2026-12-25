//! shed's machine types: exec, files, code search, slots, installs, screens, scripts and secrets.
#![forbid(unsafe_code)]

pub mod code;
mod doctor;
mod exec;
pub mod handover;
pub mod install;
mod link;
pub mod screen;
pub mod script;
pub mod secret;
pub mod slot;
mod stats;

pub use code::*;
pub use doctor::*;
pub use exec::*;
pub use handover::*;
pub use install::*;
pub use link::*;
pub use screen::*;
pub use script::*;
pub use secret::*;
pub use slot::*;
pub use stats::*;
