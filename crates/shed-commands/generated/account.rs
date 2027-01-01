#[path = "../src/cmd/account/add.rs"]
mod add;
#[path = "../src/cmd/account/answer.rs"]
mod answer;
#[path = "../src/cmd/account/login.rs"]
mod login;
#[path = "../src/cmd/account/ls.rs"]
mod ls;
#[path = "../src/cmd/account/rm.rs"]
mod rm;
#[path = "../src/cmd/account/set.rs"]
mod set;
#[path = "../src/cmd/account/status.rs"]
mod status;
#[path = "../src/cmd/account/use_.rs"]
mod use_;

#[derive(clap::Subcommand)]
enum Action {
    Add(add::Args),
    Answer(answer::Args),
    Login(login::Args),
    Ls(ls::Args),
    Rm(rm::Args),
    Set(set::Args),
    Status(status::Args),
    Use(use_::Args),
}

fn act(cx: &crate::cx::Cx<'_>, action: Action) -> anyhow::Result<()> {
    match action {
        Action::Add(a) => add::run(cx, a),
        Action::Answer(a) => answer::run(cx, a),
        Action::Login(a) => login::run(cx, a),
        Action::Ls(a) => ls::run(cx, a),
        Action::Rm(a) => rm::run(cx, a),
        Action::Set(a) => set::run(cx, a),
        Action::Status(a) => status::run(cx, a),
        Action::Use(a) => use_::run(cx, a),
    }
}
