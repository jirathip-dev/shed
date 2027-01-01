#[path = "../src/doctor/10_job.rs"]
mod job;
#[path = "../src/doctor/20_loaded.rs"]
mod loaded;
#[path = "../src/doctor/30_socket.rs"]
mod socket;
#[path = "../src/doctor/40_version.rs"]
mod version;
#[path = "../src/doctor/50_update.rs"]
mod update;
#[path = "../src/doctor/60_log.rs"]
mod log;
#[path = "../src/doctor/70_memory.rs"]
mod memory;
#[path = "../src/doctor/80_provider.rs"]
mod provider;
#[path = "../src/doctor/85_accounts.rs"]
mod accounts;
#[path = "../src/doctor/87_secrets.rs"]
mod secrets;
#[path = "../src/doctor/95_flows.rs"]
mod flows;

const ROWS: &[fn(&Checks<'_>) -> Vec<Row>] = &[job::rows, loaded::rows, socket::rows, version::rows, update::rows, log::rows, memory::rows, provider::rows, accounts::rows, secrets::rows, flows::rows];
