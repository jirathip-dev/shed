use crate::call::{Call, Reply};
use crate::proto::Method;
#[path = "../src/methods/account_add.rs"]
mod account_add;
#[path = "../src/methods/account_answer.rs"]
mod account_answer;
#[path = "../src/methods/account_login.rs"]
mod account_login;
#[path = "../src/methods/account_ls.rs"]
mod account_ls;
#[path = "../src/methods/account_rm.rs"]
mod account_rm;
#[path = "../src/methods/account_set.rs"]
mod account_set;
#[path = "../src/methods/account_status.rs"]
mod account_status;
#[path = "../src/methods/account_usage.rs"]
mod account_usage;
#[path = "../src/methods/account_use.rs"]
mod account_use;
#[path = "../src/methods/agents.rs"]
mod agents;
#[path = "../src/methods/agents_install.rs"]
mod agents_install;
#[path = "../src/methods/agents_match.rs"]
mod agents_match;
#[path = "../src/methods/answer.rs"]
mod answer;
#[path = "../src/methods/attach.rs"]
mod attach;
#[path = "../src/methods/changes.rs"]
mod changes;
#[path = "../src/methods/code_find.rs"]
mod code_find;
#[path = "../src/methods/code_grep.rs"]
mod code_grep;
#[path = "../src/methods/code_outline.rs"]
mod code_outline;
#[path = "../src/methods/discover.rs"]
mod discover;
#[path = "../src/methods/doctor.rs"]
mod doctor;
#[path = "../src/methods/emit.rs"]
mod emit;
#[path = "../src/methods/events.rs"]
mod events;
#[path = "../src/methods/exec.rs"]
mod exec;
#[path = "../src/methods/file_read.rs"]
mod file_read;
#[path = "../src/methods/file_write.rs"]
mod file_write;
#[path = "../src/methods/flow_report.rs"]
mod flow_report;
#[path = "../src/methods/get.rs"]
mod get;
#[path = "../src/methods/handover.rs"]
mod handover;
#[path = "../src/methods/handover_check.rs"]
mod handover_check;
#[path = "../src/methods/heartbeat.rs"]
mod heartbeat;
#[path = "../src/methods/hello.rs"]
mod hello;
#[path = "../src/methods/input.rs"]
mod input;
#[path = "../src/methods/install_back.rs"]
mod install_back;
#[path = "../src/methods/install_find.rs"]
mod install_find;
#[path = "../src/methods/install_ls.rs"]
mod install_ls;
#[path = "../src/methods/install_stage.rs"]
mod install_stage;
#[path = "../src/methods/install_swap.rs"]
mod install_swap;
#[path = "../src/methods/keys.rs"]
mod keys;
#[path = "../src/methods/kill.rs"]
mod kill;
#[path = "../src/methods/label_set.rs"]
mod label_set;
#[path = "../src/methods/ls.rs"]
mod ls;
#[path = "../src/methods/machine_add.rs"]
mod machine_add;
#[path = "../src/methods/machine_ls.rs"]
mod machine_ls;
#[path = "../src/methods/machine_rm.rs"]
mod machine_rm;
#[path = "../src/methods/machine_stats.rs"]
mod machine_stats;
#[path = "../src/methods/mcp_enable.rs"]
mod mcp_enable;
#[path = "../src/methods/mcp_list.rs"]
mod mcp_list;
#[path = "../src/methods/mcp_remove.rs"]
mod mcp_remove;
#[path = "../src/methods/mcp_set.rs"]
mod mcp_set;
#[path = "../src/methods/mode.rs"]
mod mode;
#[path = "../src/methods/model.rs"]
mod model;
#[path = "../src/methods/models_ls.rs"]
mod models_ls;
#[path = "../src/methods/proxy_keys.rs"]
mod proxy_keys;
#[path = "../src/methods/proxy_relay.rs"]
mod proxy_relay;
#[path = "../src/methods/proxy_revoke.rs"]
mod proxy_revoke;
#[path = "../src/methods/read.rs"]
mod read;
#[path = "../src/methods/read_only.rs"]
mod read_only;
#[path = "../src/methods/resize.rs"]
mod resize;
#[path = "../src/methods/rm.rs"]
mod rm;
#[path = "../src/methods/run.rs"]
mod run;
#[path = "../src/methods/screen_watch.rs"]
mod screen_watch;
#[path = "../src/methods/script.rs"]
mod script;
#[path = "../src/methods/secret_ls.rs"]
mod secret_ls;
#[path = "../src/methods/secret_rm.rs"]
mod secret_rm;
#[path = "../src/methods/secret_set.rs"]
mod secret_set;
#[path = "../src/methods/send.rs"]
mod send;
#[path = "../src/methods/sessions_ls.rs"]
mod sessions_ls;
#[path = "../src/methods/set.rs"]
mod set;
#[path = "../src/methods/slot_free.rs"]
mod slot_free;
#[path = "../src/methods/slot_limits.rs"]
mod slot_limits;
#[path = "../src/methods/slot_ls.rs"]
mod slot_ls;
#[path = "../src/methods/slot_take.rs"]
mod slot_take;
#[path = "../src/methods/state.rs"]
mod state;
#[path = "../src/methods/terminal_keys.rs"]
mod terminal_keys;
#[path = "../src/methods/terminal_procs.rs"]
mod terminal_procs;
#[path = "../src/methods/terminal_resize.rs"]
mod terminal_resize;
#[path = "../src/methods/tools_check.rs"]
mod tools_check;
#[path = "../src/methods/tools_proxy.rs"]
mod tools_proxy;
#[path = "../src/methods/upload.rs"]
mod upload;
#[path = "../src/methods/wait.rs"]
mod wait;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    match cx.method {
        Method::AccountAdd => account_add::call(cx).await,
        Method::AccountAnswer => account_answer::call(cx).await,
        Method::AccountLogin => account_login::call(cx).await,
        Method::AccountLs => account_ls::call(cx).await,
        Method::AccountRm => account_rm::call(cx).await,
        Method::AccountSet => account_set::call(cx).await,
        Method::AccountStatus => account_status::call(cx).await,
        Method::AccountUsage => account_usage::call(cx).await,
        Method::AccountUse => account_use::call(cx).await,
        Method::Agents => agents::call(cx).await,
        Method::AgentsInstall => agents_install::call(cx),
        Method::AgentsMatch => agents_match::call(cx).await,
        Method::Answer => answer::call(cx).await,
        Method::Attach => attach::call(cx),
        Method::Changes => Ok(changes::call(cx)),
        Method::CodeFind => code_find::call(cx).await,
        Method::CodeGrep => code_grep::call(cx).await,
        Method::CodeOutline => code_outline::call(cx).await,
        Method::Discover => Ok(discover::call(cx)),
        Method::Doctor => doctor::call(cx).await,
        Method::Emit => emit::call(cx),
        Method::Events => events::call(cx),
        Method::Exec => exec::call(cx).await,
        Method::FileRead => file_read::call(cx).await,
        Method::FileWrite => file_write::call(cx).await,
        Method::FlowReport => flow_report::call(cx).await,
        Method::Get => get::call(cx),
        Method::Handover => handover::call(cx).await,
        Method::HandoverCheck => handover_check::call(cx).await,
        Method::Heartbeat => Ok(heartbeat::call(cx)),
        Method::Hello => hello::call(cx),
        Method::Input => input::call(cx).await,
        Method::InstallBack => install_back::call(cx).await,
        Method::InstallFind => install_find::call(cx).await,
        Method::InstallLs => install_ls::call(cx).await,
        Method::InstallStage => install_stage::call(cx).await,
        Method::InstallSwap => install_swap::call(cx).await,
        Method::Keys => keys::call(cx).await,
        Method::Kill => kill::call(cx).await,
        Method::LabelSet => label_set::call(cx),
        Method::Ls => ls::call(cx).await,
        Method::MachineAdd => machine_add::call(cx),
        Method::MachineLs => machine_ls::call(cx),
        Method::MachineRm => machine_rm::call(cx),
        Method::MachineStats => machine_stats::call(cx).await,
        Method::McpEnable => mcp_enable::call(cx).await,
        Method::McpList => mcp_list::call(cx).await,
        Method::McpRemove => mcp_remove::call(cx).await,
        Method::McpSet => mcp_set::call(cx).await,
        Method::Mode => mode::call(cx).await,
        Method::Model => model::call(cx).await,
        Method::ModelsLs => models_ls::call(cx).await,
        Method::ProxyKeys => proxy_keys::call(cx),
        Method::ProxyRelay => proxy_relay::call(cx).await,
        Method::ProxyRevoke => proxy_revoke::call(cx),
        Method::Read => read::call(cx).await,
        Method::ReadOnly => read_only::call(cx),
        Method::Resize => resize::call(cx),
        Method::Rm => rm::call(cx).await,
        Method::Run => run::call(cx).await,
        Method::ScreenWatch => screen_watch::call(cx),
        Method::Script => script::call(cx).await,
        Method::SecretLs => secret_ls::call(cx).await,
        Method::SecretRm => secret_rm::call(cx).await,
        Method::SecretSet => secret_set::call(cx).await,
        Method::Send => send::call(cx).await,
        Method::SessionsLs => sessions_ls::call(cx).await,
        Method::Set => set::call(cx).await,
        Method::SlotFree => Ok(slot_free::call(cx)),
        Method::SlotLimits => slot_limits::call(cx),
        Method::SlotLs => slot_ls::call(cx),
        Method::SlotTake => slot_take::call(cx).await,
        Method::State => state::call(cx),
        Method::TerminalKeys => terminal_keys::call(cx).await,
        Method::TerminalProcs => terminal_procs::call(cx).await,
        Method::TerminalResize => terminal_resize::call(cx),
        Method::ToolsCheck => tools_check::call(cx).await,
        Method::ToolsProxy => tools_proxy::call(cx).await,
        Method::Upload => upload::call(cx).await,
        Method::Wait => wait::call(cx).await,
    }
}
