use std::io::BufRead as _;

use shed_client::{Calls as _, Conn};
use shed_server::proto::{
    Account, AccountAnswer, AccountLogin, AccountName, Drift, Login, LoginAnswer, Method,
    SendParams, State,
};
use shed_server::runner::ExitCode;

use crate::cx::Cx;
use crate::out;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
    #[arg(long, conflicts_with = "remote")]
    token: bool,
    #[arg(long)]
    remote: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut shed = cx.server.connect(None)?;
    let params = AccountLogin {
        provider: args.provider,
        name: args.name,
        token: args.token,
        remote: args.remote,
        machine: cx.server.machine(),
    };
    let account = signed_in(cx, &mut shed, &params)?;
    crate::account::shown(cx, &account)
}

fn signed_in(cx: &Cx<'_>, shed: &mut Conn, params: &AccountLogin) -> anyhow::Result<Account> {
    let started = shed.account_login(params)?;
    match &started.link {
        Some(link) => remote_login(cx, params, &started, link)?,
        None => login(cx, &started.terminal)?,
    }
    let status = AccountName {
        provider: params.provider.clone(),
        name: params.name.clone(),
        machine: params.machine.clone(),
    };
    let account: Account = shed.call(Method::AccountStatus, &status)?;
    if account.drift == Some(Drift::Drifted) && !params.token {
        let file = (account.line.strip_prefix("keychain and "))
            .and_then(|l| l.split_once(" disagree"))
            .map_or("the credentials file", |(f, _)| f);
        anyhow::bail!(
            "login failed: login wrote {file} but the keychain item still differs: the keychain \
             is not writable from shed serve's session; {}",
            account.line
        );
    }
    Ok(account)
}

fn remote_login(
    cx: &Cx<'_>,
    params: &AccountLogin,
    started: &Login,
    link: &str,
) -> anyhow::Result<()> {
    let shed = cx.server.connect(None)?;
    out::line(format_args!("Open on any device: {link}"));
    if let Some(code) = &started.code {
        out::line(format_args!("Enter this code there: {code}"));
    }
    let ask = match started.answer {
        Some(LoginAnswer::Paste) => Some("Paste the code it shows: "),
        Some(LoginAnswer::Callback) => Some("Paste the address the browser could not open: "),
        Some(LoginAnswer::None) | None => None,
    };
    if let Some(ask) = ask {
        out::line(format_args!("{ask}"));
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        let answer = AccountAnswer {
            provider: params.provider.clone(),
            name: params.name.clone(),
            answer,
            machine: params.machine.clone(),
        };
        shed.account_answer(&answer)?;
    }
    while shed
        .wait_state(&started.terminal, &["done"], 2.0)?
        .terminal
        .state
        != State::Exited
    {}
    Ok(())
}

fn login(cx: &Cx<'_>, terminal: &str) -> anyhow::Result<()> {
    let typing = cx.server.connect(None)?;
    let name = terminal.to_owned();
    std::thread::spawn(move || {
        for text in std::io::stdin().lock().lines().map_while(Result::ok) {
            let name = name.clone();
            let send = SendParams {
                name,
                text,
                ..SendParams::default()
            };
            if typing.send(&send).is_err() {
                return;
            }
        }
    });
    let shed = cx.server.connect(None)?;
    let mut shown = String::new();
    loop {
        let waited = shed.wait_state(terminal, &["done"], 2.0)?;
        let screen = shed.screen(terminal)?;
        if screen != shown {
            out::line(format_args!("\x1b[H\x1b[2J{screen}"));
            shown = screen;
        }
        if waited.terminal.state == State::Exited {
            return match waited.terminal.exit {
                Some(code) if code != 0 => anyhow::bail!("login failed: it exited {code}"),
                _ => Ok(()),
            };
        }
    }
}
