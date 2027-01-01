//! shed's error codes, and its flow tables with their engine.
#![forbid(unsafe_code)]

pub mod flow;
#[cfg(kani)]
mod flow_laws;

include!("../generated/errors.rs");
