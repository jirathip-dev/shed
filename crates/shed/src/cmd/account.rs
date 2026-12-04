use std::fmt::Write as _;
use std::io::BufRead as _;
use std::path::PathBuf;

use clap::Subcommand;
use shed_client::{Calls as _, Conn};
use shed_server::proto::{
    Account, AccountAdd, AccountAnswer, AccountLogin, AccountMoves, AccountName, AccountSet,
    AccountUse, AccountsParams, Drift, Login, LoginAnswer, Method, SendParams, State,
};
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};
use crate::out;

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    Add {
        provider: String,
        name: String,
        #[arg(long, value_name = "DIR")]
        folder: Option<PathBuf>,
        #[arg(long, value_name = "FILE")]
        token_file: Option<PathBuf>,
    },
    Ls {
        provider: Option<String>,
    },
    Login {
        provider: String,
        name: String,
        #[arg(long, conflicts_with = "remote")]
        token: bool,
        #[arg(long)]
        remote: bool,
    },
    Answer {
        provider: String,
        name: String,
        answer: String,
    },
    Status {
        provider: String,
        name: String,
    },
    Rm {
        provider: String,
        name: String,
    },
    Set {
        provider: String,
        name: String,
        #[arg(long, value_name = "YYYY-MM-DD", required_unless_present = "clear_ends")]
        ends: Option<String>,
        #[arg(long, conflicts_with = "ends")]
        clear_ends: bool,
    },
    Use {
        provider: String,
        #[arg(required_unless_present = "clear", conflicts_with = "clear")]
        name: Option<String>,
        #[arg(long)]
        clear: bool,
    },
}

fn table(list: &[Account]) -> String {
    let mut out = String::from("ACCOUNT  STATE  WHO  USAGE  TOKEN  LINE\n");
    for a in list {
        let usage = a.usage.iter().flat_map(|u| &u.windows);
        let usage = usage.map(|w| format!("{} {}%", w.id, w.used_pct));
        let balance = a.balance.iter().map(|b| format!("{} {}", b.total, b.currency));
        let usage: Vec<_> = usage.chain(balance).collect();
        let token = a.token.map_or("-".to_owned(), |t| match t.expires_at {
            Some(at) => format!("until {at}"),
            None => "saved".to_owned(),
        });
        let ends = (a.ends.as_ref()).map_or(String::new(), |e| format!(" ({:?} {})", e.phase, e.on));
        let state = format!("{:?}{ends}", a.state).to_lowercase();
        let who = a.who.as_deref().unwrap_or("-");
        let preferred = if a.preferred { " (preferred)" } else { "" };
        let account = format!("{}/{}{preferred}", a.provider, a.name);
        let usage = usage.join(",");
        writeln!(out, "{account}  {state}  {who}  {usage}  {token}  {}", a.line).ok();
    }
    out
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut shed = cx.server.connect(None)?;
    let machine = cx.server.machine();
    let named = |provider, name| AccountName {
        provider,
        name,
        machine: machine.clone(),
    };
    let account = match args.action {
        Action::Ls { provider } => {
            let params = AccountsParams {
                provider,
                machine: machine.clone(),
            };
            let list: Vec<Account> = shed.call(Method::AccountLs, &params)?;
            cx.print(&list, || table(&list))?;
            return Ok(ExitCode::SUCCESS);
        }
        Action::Answer {
            provider,
            name,
            answer,
        } => {
            shed.account_answer(&AccountAnswer {
                provider,
                name,
                answer,
                machine,
            })?;
            return Ok(ExitCode::SUCCESS);
        }
        Action::Rm { provider, name } => {
            let _: serde_json::Value = shed.call(Method::AccountRm, &named(provider.clone(), name.clone()))?;
            out::line(format_args!("{provider}/{name} removed"));
            return Ok(ExitCode::SUCCESS);
        }
        Action::Use { provider, name, .. } => {
            let params = AccountUse {
                provider,
                name,
                machine,
            };
            let moves: AccountMoves = shed.call(Method::AccountUse, &params)?;
            cx.print(&moves, || {
                let mut out = String::new();
                for t in &moves.moved {
                    writeln!(out, "{t}  moved").ok();
                }
                for s in &moves.stayed {
                    writeln!(out, "{}  stayed: {}", s.terminal, s.why).ok();
                }
                out
            })?;
            return Ok(ExitCode::SUCCESS);
        }
        Action::Add {
            provider,
            name,
            folder,
            token_file,
        } => {
            let folder = folder.map(|f| cx.server.resolve(f)).transpose()?;
            let token_file = token_file.map(|f| cx.server.resolve(f)).transpose()?;
            let add = AccountAdd {
                provider,
                name,
                folder,
                token_file,
                machine,
            };
            shed.account_add(&add)?
        }
        Action::Status { provider, name } => {
            shed.call(Method::AccountStatus, &named(provider, name))?
        }
        Action::Set {
            provider,
            name,
            ends,
            ..
        } => shed.account_set(&AccountSet {
            provider,
            name,
            ends,
            machine,
        })?,
        Action::Login {
            provider,
            name,
            token,
            remote,
        } => {
            let params = AccountLogin {
                provider,
                name,
                token,
                remote,
                machine: machine.clone(),
            };
            signed_in(cx, &mut shed, &params)?
        }
    };
    cx.print(&account, || table(std::slice::from_ref(&account)))?;
    Ok(ExitCode::SUCCESS)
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
    while shed.wait_state(&started.terminal, &["done"], 2.0)?.terminal.state != State::Exited {}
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

#[cfg(test)]
fn listed(ends: serde_json::Value) -> String {
    let mut a = serde_json::json!({"provider": "fake", "name": "work", "state": "ready", "line": "in"});
    a["ends"] = ends;
    table(&[serde_json::from_value(a).expect("an account")])
}

#[test]
fn ls_shows_the_end_date_and_ending_then_ended() {
    let row = |phase| listed(serde_json::json!({"on": "2027-01-01", "phase": phase}));
    let rows = ["ends", "ending", "ended"].map(row);
    let rows = rows.iter().map(|t| t.lines().nth(1).unwrap_or_default());
    assert_eq!(
        rows.collect::<Vec<_>>(),
        [
            "fake/work  ready (ends 2027-01-01)  -    -  in",
            "fake/work  ready (ending 2027-01-01)  -    -  in",
            "fake/work  ready (ended 2027-01-01)  -    -  in",
        ]
    );
    assert!(listed(serde_json::Value::Null).contains("fake/work  ready  -"));
}
