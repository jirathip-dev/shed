#![cfg(test)]

#[path = "../../build/collect.rs"]
mod collect;
#[path = "../../build/flows.rs"]
mod table;

mod agents;
mod envelope;
mod flow_sim;
mod flows;
mod money;
mod rows;
mod session;
mod values;
