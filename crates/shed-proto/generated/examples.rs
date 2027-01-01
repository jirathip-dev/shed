#[path = "../tests/protocol_doc/examples/account_add.rs"]
mod account_add;
#[path = "../tests/protocol_doc/examples/account_answer.rs"]
mod account_answer;
#[path = "../tests/protocol_doc/examples/account_login.rs"]
mod account_login;
#[path = "../tests/protocol_doc/examples/account_ls.rs"]
mod account_ls;
#[path = "../tests/protocol_doc/examples/account_rm.rs"]
mod account_rm;
#[path = "../tests/protocol_doc/examples/account_set.rs"]
mod account_set;
#[path = "../tests/protocol_doc/examples/account_status.rs"]
mod account_status;
#[path = "../tests/protocol_doc/examples/account_usage.rs"]
mod account_usage;
#[path = "../tests/protocol_doc/examples/account_use.rs"]
mod account_use;
#[path = "../tests/protocol_doc/examples/answer.rs"]
mod answer;
#[path = "../tests/protocol_doc/examples/mode.rs"]
mod mode;
#[path = "../tests/protocol_doc/examples/model.rs"]
mod model;
#[path = "../tests/protocol_doc/examples/set.rs"]
mod set;
#[path = "../tests/protocol_doc/examples/agents.rs"]
mod agents;
#[path = "../tests/protocol_doc/examples/agents_install.rs"]
mod agents_install;
#[path = "../tests/protocol_doc/examples/agents_match.rs"]
mod agents_match;
#[path = "../tests/protocol_doc/examples/attach.rs"]
mod attach;
#[path = "../tests/protocol_doc/examples/changes.rs"]
mod changes;
#[path = "../tests/protocol_doc/examples/code_find.rs"]
mod code_find;
#[path = "../tests/protocol_doc/examples/code_grep.rs"]
mod code_grep;
#[path = "../tests/protocol_doc/examples/code_outline.rs"]
mod code_outline;
#[path = "../tests/protocol_doc/examples/doctor.rs"]
mod doctor;
#[path = "../tests/protocol_doc/examples/emit.rs"]
mod emit;
#[path = "../tests/protocol_doc/examples/events.rs"]
mod events;
#[path = "../tests/protocol_doc/examples/exec.rs"]
mod exec;
#[path = "../tests/protocol_doc/examples/file_read.rs"]
mod file_read;
#[path = "../tests/protocol_doc/examples/file_write.rs"]
mod file_write;
#[path = "../tests/protocol_doc/examples/flow_report.rs"]
mod flow_report;
#[path = "../tests/protocol_doc/examples/get.rs"]
mod get;
#[path = "../tests/protocol_doc/examples/handover.rs"]
mod handover;
#[path = "../tests/protocol_doc/examples/handover_check.rs"]
mod handover_check;
#[path = "../tests/protocol_doc/examples/heartbeat.rs"]
mod heartbeat;
#[path = "../tests/protocol_doc/examples/hello.rs"]
mod hello;
#[path = "../tests/protocol_doc/examples/install_back.rs"]
mod install_back;
#[path = "../tests/protocol_doc/examples/install_find.rs"]
mod install_find;
#[path = "../tests/protocol_doc/examples/install_ls.rs"]
mod install_ls;
#[path = "../tests/protocol_doc/examples/install_stage.rs"]
mod install_stage;
#[path = "../tests/protocol_doc/examples/install_swap.rs"]
mod install_swap;
#[path = "../tests/protocol_doc/examples/keys.rs"]
mod keys;
#[path = "../tests/protocol_doc/examples/kill.rs"]
mod kill;
#[path = "../tests/protocol_doc/examples/label_set.rs"]
mod label_set;
#[path = "../tests/protocol_doc/examples/ls.rs"]
mod ls;
#[path = "../tests/protocol_doc/examples/machine_add.rs"]
mod machine_add;
#[path = "../tests/protocol_doc/examples/machine_ls.rs"]
mod machine_ls;
#[path = "../tests/protocol_doc/examples/machine_rm.rs"]
mod machine_rm;
#[path = "../tests/protocol_doc/examples/machine_stats.rs"]
mod machine_stats;
#[path = "../tests/protocol_doc/examples/mcp_enable.rs"]
mod mcp_enable;
#[path = "../tests/protocol_doc/examples/mcp_list.rs"]
mod mcp_list;
#[path = "../tests/protocol_doc/examples/mcp_remove.rs"]
mod mcp_remove;
#[path = "../tests/protocol_doc/examples/mcp_set.rs"]
mod mcp_set;
#[path = "../tests/protocol_doc/examples/models_ls.rs"]
mod models_ls;
#[path = "../tests/protocol_doc/examples/proxy_keys.rs"]
mod proxy_keys;
#[path = "../tests/protocol_doc/examples/proxy_relay.rs"]
mod proxy_relay;
#[path = "../tests/protocol_doc/examples/proxy_revoke.rs"]
mod proxy_revoke;
#[path = "../tests/protocol_doc/examples/read.rs"]
mod read;
#[path = "../tests/protocol_doc/examples/resize.rs"]
mod resize;
#[path = "../tests/protocol_doc/examples/rm.rs"]
mod rm;
#[path = "../tests/protocol_doc/examples/discover.rs"]
mod discover;
#[path = "../tests/protocol_doc/examples/run.rs"]
mod run;
#[path = "../tests/protocol_doc/examples/screen_watch.rs"]
mod screen_watch;
#[path = "../tests/protocol_doc/examples/script.rs"]
mod script;
#[path = "../tests/protocol_doc/examples/secret_ls.rs"]
mod secret_ls;
#[path = "../tests/protocol_doc/examples/secret_rm.rs"]
mod secret_rm;
#[path = "../tests/protocol_doc/examples/secret_set.rs"]
mod secret_set;
#[path = "../tests/protocol_doc/examples/send.rs"]
mod send;
#[path = "../tests/protocol_doc/examples/sessions_ls.rs"]
mod sessions_ls;
#[path = "../tests/protocol_doc/examples/slot_free.rs"]
mod slot_free;
#[path = "../tests/protocol_doc/examples/slot_limits.rs"]
mod slot_limits;
#[path = "../tests/protocol_doc/examples/slot_ls.rs"]
mod slot_ls;
#[path = "../tests/protocol_doc/examples/slot_take.rs"]
mod slot_take;
#[path = "../tests/protocol_doc/examples/state.rs"]
mod state;
#[path = "../tests/protocol_doc/examples/input.rs"]
mod input;
#[path = "../tests/protocol_doc/examples/terminal_keys.rs"]
mod terminal_keys;
#[path = "../tests/protocol_doc/examples/terminal_procs.rs"]
mod terminal_procs;
#[path = "../tests/protocol_doc/examples/read_only.rs"]
mod read_only;
#[path = "../tests/protocol_doc/examples/terminal_resize.rs"]
mod terminal_resize;
#[path = "../tests/protocol_doc/examples/tools_check.rs"]
mod tools_check;
#[path = "../tests/protocol_doc/examples/tools_proxy.rs"]
mod tools_proxy;
#[path = "../tests/protocol_doc/examples/upload.rs"]
mod upload;
#[path = "../tests/protocol_doc/examples/wait.rs"]
mod wait;

use serde_json::Value;
use shed_proto::Method;

pub(crate) fn example(method: Method) -> (Value, Value) {
    match method {
        Method::AccountAdd => account_add::example(),
        Method::AccountAnswer => account_answer::example(),
        Method::AccountLogin => account_login::example(),
        Method::AccountLs => account_ls::example(),
        Method::AccountRm => account_rm::example(),
        Method::AccountSet => account_set::example(),
        Method::AccountStatus => account_status::example(),
        Method::AccountUsage => account_usage::example(),
        Method::AccountUse => account_use::example(),
        Method::Answer => answer::example(),
        Method::Mode => mode::example(),
        Method::Model => model::example(),
        Method::Set => set::example(),
        Method::Agents => agents::example(),
        Method::AgentsInstall => agents_install::example(),
        Method::AgentsMatch => agents_match::example(),
        Method::Attach => attach::example(),
        Method::Changes => changes::example(),
        Method::CodeFind => code_find::example(),
        Method::CodeGrep => code_grep::example(),
        Method::CodeOutline => code_outline::example(),
        Method::Doctor => doctor::example(),
        Method::Emit => emit::example(),
        Method::Events => events::example(),
        Method::Exec => exec::example(),
        Method::FileRead => file_read::example(),
        Method::FileWrite => file_write::example(),
        Method::FlowReport => flow_report::example(),
        Method::Get => get::example(),
        Method::Handover => handover::example(),
        Method::HandoverCheck => handover_check::example(),
        Method::Heartbeat => heartbeat::example(),
        Method::Hello => hello::example(),
        Method::InstallBack => install_back::example(),
        Method::InstallFind => install_find::example(),
        Method::InstallLs => install_ls::example(),
        Method::InstallStage => install_stage::example(),
        Method::InstallSwap => install_swap::example(),
        Method::Keys => keys::example(),
        Method::Kill => kill::example(),
        Method::LabelSet => label_set::example(),
        Method::Ls => ls::example(),
        Method::MachineAdd => machine_add::example(),
        Method::MachineLs => machine_ls::example(),
        Method::MachineRm => machine_rm::example(),
        Method::MachineStats => machine_stats::example(),
        Method::McpEnable => mcp_enable::example(),
        Method::McpList => mcp_list::example(),
        Method::McpRemove => mcp_remove::example(),
        Method::McpSet => mcp_set::example(),
        Method::ModelsLs => models_ls::example(),
        Method::ProxyKeys => proxy_keys::example(),
        Method::ProxyRelay => proxy_relay::example(),
        Method::ProxyRevoke => proxy_revoke::example(),
        Method::Read => read::example(),
        Method::Resize => resize::example(),
        Method::Rm => rm::example(),
        Method::Discover => discover::example(),
        Method::Run => run::example(),
        Method::ScreenWatch => screen_watch::example(),
        Method::Script => script::example(),
        Method::SecretLs => secret_ls::example(),
        Method::SecretRm => secret_rm::example(),
        Method::SecretSet => secret_set::example(),
        Method::Send => send::example(),
        Method::SessionsLs => sessions_ls::example(),
        Method::SlotFree => slot_free::example(),
        Method::SlotLimits => slot_limits::example(),
        Method::SlotLs => slot_ls::example(),
        Method::SlotTake => slot_take::example(),
        Method::State => state::example(),
        Method::Input => input::example(),
        Method::TerminalKeys => terminal_keys::example(),
        Method::TerminalProcs => terminal_procs::example(),
        Method::ReadOnly => read_only::example(),
        Method::TerminalResize => terminal_resize::example(),
        Method::ToolsCheck => tools_check::example(),
        Method::ToolsProxy => tools_proxy::example(),
        Method::Upload => upload::example(),
        Method::Wait => wait::example(),
    }
}
