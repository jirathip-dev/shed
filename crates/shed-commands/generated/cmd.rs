#[path = "../src/cmd/account.rs"]
mod account;
#[path = "../src/cmd/acp_bridge.rs"]
mod acp_bridge;
#[path = "../src/cmd/agents.rs"]
mod agents;
#[path = "../src/cmd/answer.rs"]
mod answer;
#[path = "../src/cmd/approve.rs"]
mod approve;
#[path = "../src/cmd/attach.rs"]
mod attach;
#[path = "../src/cmd/cancel.rs"]
mod cancel;
#[path = "../src/cmd/code.rs"]
mod code;
#[path = "../src/cmd/connect.rs"]
mod connect;
#[path = "../src/cmd/doctor.rs"]
mod doctor;
#[path = "../src/cmd/events.rs"]
mod events;
#[path = "../src/cmd/exec.rs"]
mod exec;
#[path = "../src/cmd/file.rs"]
mod file;
#[path = "../src/cmd/flow.rs"]
mod flow;
#[path = "../src/cmd/get.rs"]
mod get;
#[path = "../src/cmd/hello.rs"]
mod hello;
#[path = "../src/cmd/install.rs"]
mod install;
#[path = "../src/cmd/keys.rs"]
mod keys;
#[path = "../src/cmd/kill.rs"]
mod kill;
#[path = "../src/cmd/ls.rs"]
mod ls;
#[path = "../src/cmd/machine.rs"]
mod machine;
#[path = "../src/cmd/mcp.rs"]
mod mcp;
#[path = "../src/cmd/mode.rs"]
mod mode;
#[path = "../src/cmd/model.rs"]
mod model;
#[path = "../src/cmd/models.rs"]
mod models;
#[path = "../src/cmd/proxy.rs"]
mod proxy;
#[path = "../src/cmd/read.rs"]
mod read;
#[path = "../src/cmd/rm.rs"]
mod rm;
#[path = "../src/cmd/run.rs"]
mod run;
#[path = "../src/cmd/schema.rs"]
mod schema;
#[path = "../src/cmd/script.rs"]
mod script;
#[path = "../src/cmd/secret.rs"]
mod secret;
#[path = "../src/cmd/self_update.rs"]
mod self_update;
#[path = "../src/cmd/send.rs"]
mod send;
#[path = "../src/cmd/serve.rs"]
mod serve;
#[path = "../src/cmd/skill.rs"]
mod skill;
#[path = "../src/cmd/slot.rs"]
mod slot;
#[path = "../src/cmd/state.rs"]
mod state;
#[path = "../src/cmd/tools.rs"]
mod tools;
#[path = "../src/cmd/top.rs"]
mod top;
#[path = "../src/cmd/uninstall.rs"]
mod uninstall;
#[path = "../src/cmd/wait.rs"]
mod wait;
#[path = "../src/cmd/watch.rs"]
mod watch;

#[derive(clap::Subcommand)]
pub enum Command {
    Account(Box<account::Args>),
    AcpBridge(Box<acp_bridge::Args>),
    Agents(Box<agents::Args>),
    Answer(Box<answer::Args>),
    Approve(Box<approve::Args>),
    Attach(Box<attach::Args>),
    Cancel(Box<cancel::Args>),
    #[command(subcommand)]
    Code(Box<code::Args>),
    Connect(Box<connect::Args>),
    Doctor(Box<doctor::Args>),
    Events(Box<events::Args>),
    Exec(Box<exec::Args>),
    File(Box<file::Args>),
    #[command(subcommand)]
    Flow(Box<flow::Args>),
    Get(Box<get::Args>),
    Hello(Box<hello::Args>),
    Install(Box<install::Args>),
    Keys(Box<keys::Args>),
    Kill(Box<kill::Args>),
    Ls(Box<ls::Args>),
    #[command(subcommand)]
    Machine(Box<machine::Args>),
    #[command(subcommand)]
    Mcp(Box<mcp::Args>),
    Mode(Box<mode::Args>),
    Model(Box<model::Args>),
    #[command(subcommand)]
    Models(Box<models::Args>),
    #[command(subcommand)]
    Proxy(Box<proxy::Args>),
    Read(Box<read::Args>),
    Rm(Box<rm::Args>),
    Run(Box<run::Args>),
    Schema(Box<schema::Args>),
    Script(Box<script::Args>),
    #[command(subcommand)]
    Secret(Box<secret::Args>),
    SelfUpdate(Box<self_update::Args>),
    Send(Box<send::Args>),
    Serve(Box<serve::Args>),
    Skill(Box<skill::Args>),
    #[command(subcommand)]
    Slot(Box<slot::Args>),
    State(Box<state::Args>),
    #[command(subcommand)]
    Tools(Box<tools::Args>),
    Top(Box<top::Args>),
    Uninstall(Box<uninstall::Args>),
    Wait(Box<wait::Args>),
    Watch(Box<watch::Args>),
}

pub fn on(command: &Command) -> crate::cx::On {
    match command {
        Command::Account(_) => account::ON,
        Command::AcpBridge(_) => acp_bridge::ON,
        Command::Agents(_) => agents::ON,
        Command::Answer(_) => answer::ON,
        Command::Approve(_) => approve::ON,
        Command::Attach(_) => attach::ON,
        Command::Cancel(_) => cancel::ON,
        Command::Code(_) => code::ON,
        Command::Connect(_) => connect::ON,
        Command::Doctor(_) => doctor::ON,
        Command::Events(_) => events::ON,
        Command::Exec(_) => exec::ON,
        Command::File(_) => file::ON,
        Command::Flow(_) => flow::ON,
        Command::Get(_) => get::ON,
        Command::Hello(_) => hello::ON,
        Command::Install(_) => install::ON,
        Command::Keys(_) => keys::ON,
        Command::Kill(_) => kill::ON,
        Command::Ls(_) => ls::ON,
        Command::Machine(a) => machine::on(a),
        Command::Mcp(_) => mcp::ON,
        Command::Mode(_) => mode::ON,
        Command::Model(_) => model::ON,
        Command::Models(_) => models::ON,
        Command::Proxy(_) => proxy::ON,
        Command::Read(_) => read::ON,
        Command::Rm(_) => rm::ON,
        Command::Run(_) => run::ON,
        Command::Schema(_) => schema::ON,
        Command::Script(_) => script::ON,
        Command::Secret(_) => secret::ON,
        Command::SelfUpdate(_) => self_update::ON,
        Command::Send(_) => send::ON,
        Command::Serve(_) => serve::ON,
        Command::Skill(_) => skill::ON,
        Command::Slot(a) => slot::on(a),
        Command::State(_) => state::ON,
        Command::Tools(_) => tools::ON,
        Command::Top(_) => top::ON,
        Command::Uninstall(_) => uninstall::ON,
        Command::Wait(_) => wait::ON,
        Command::Watch(_) => watch::ON,
    }
}

pub fn run(cx: &crate::cx::Cx<'_>, command: Command) -> anyhow::Result<()> {
    match command {
        Command::Account(a) => account::run(cx, *a),
        Command::AcpBridge(a) => acp_bridge::run(cx, *a),
        Command::Agents(a) => agents::run(cx, *a),
        Command::Answer(a) => answer::run(cx, *a),
        Command::Approve(a) => approve::run(cx, *a),
        Command::Attach(a) => attach::run(cx, *a),
        Command::Cancel(a) => cancel::run(cx, *a),
        Command::Code(a) => code::run(cx, *a),
        Command::Connect(a) => connect::run(cx, *a),
        Command::Doctor(a) => doctor::run(cx, *a),
        Command::Events(a) => events::run(cx, *a),
        Command::Exec(a) => exec::run(cx, *a),
        Command::File(a) => file::run(cx, *a),
        Command::Flow(a) => flow::run(cx, *a),
        Command::Get(a) => get::run(cx, *a),
        Command::Hello(a) => hello::run(cx, *a),
        Command::Install(a) => install::run(cx, *a),
        Command::Keys(a) => keys::run(cx, *a),
        Command::Kill(a) => kill::run(cx, *a),
        Command::Ls(a) => ls::run(cx, *a),
        Command::Machine(a) => machine::run(cx, *a),
        Command::Mcp(a) => mcp::run(cx, *a),
        Command::Mode(a) => mode::run(cx, *a),
        Command::Model(a) => model::run(cx, *a),
        Command::Models(a) => models::run(cx, *a),
        Command::Proxy(a) => proxy::run(cx, *a),
        Command::Read(a) => read::run(cx, *a),
        Command::Rm(a) => rm::run(cx, *a),
        Command::Run(a) => run::run(cx, *a),
        Command::Schema(a) => schema::run(cx, *a),
        Command::Script(a) => script::run(cx, *a),
        Command::Secret(a) => secret::run(cx, *a),
        Command::SelfUpdate(a) => self_update::run(cx, *a),
        Command::Send(a) => send::run(cx, *a),
        Command::Serve(a) => serve::run(cx, *a),
        Command::Skill(a) => skill::run(cx, *a),
        Command::Slot(a) => slot::run(cx, *a),
        Command::State(a) => state::run(cx, *a),
        Command::Tools(a) => tools::run(cx, *a),
        Command::Top(a) => top::run(cx, *a),
        Command::Uninstall(a) => uninstall::run(cx, *a),
        Command::Wait(a) => wait::run(cx, *a),
        Command::Watch(a) => watch::run(cx, *a),
    }
}
