use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use shed_accounts::{Store, Token, check, store};
use shed_core::{Wake, clock, runner};

use super::{home, login_running, open};
use crate::Shared;
use crate::call::{Call, blocking};
use crate::lock;
use crate::proto::{
    Account, AccountAnswer, AccountLogin, ErrorCode, Login, LoginAnswer, Provider, RemoteLogin,
    RpcError, RunParams, SendParams,
};

const LOGIN: Duration = Duration::from_mins(10);
const LINK: Duration = Duration::from_secs(30);
const CALLBACK: Duration = Duration::from_secs(15);
const LAST_WORDS: Duration = Duration::from_secs(10);

pub(crate) async fn login(cx: &Call<'_>, p: AccountLogin) -> Result<Login, RpcError> {
    let (store, provider) = open(cx, &p.provider).await?;
    let alone = super::alone(&p.provider, &p.name).await;
    let (folder, id) = store.whose(&provider, &p.name)?;
    let token = provider.token.as_ref().filter(|_| p.token);
    let remote = provider.remote_login.clone().filter(|_| p.remote);
    let line = match (&remote, token) {
        (Some(r), None) => r.command.as_ref().or(provider.login.as_ref()),
        (None, Some(t)) if !p.remote => Some(&t.command),
        (None, None) if !p.remote && !p.token => provider.login.as_ref(),
        _ => None,
    };
    let Some(line) = line else {
        let why = format!("{} has no login command for that", provider.agent);
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    };
    let prefix = token.map(|t| t.prefix.clone());
    let registry = lock(cx.registry).path.clone();
    let env = match remote {
        Some(_) => no_browser(&registry, provider.env.get("PATH").map(String::as_str)).await?,
        None => BTreeMap::new(),
    };
    let (terminal, term, file_at, fresh) = {
        let mut reg = cx.reg()?;
        if let Some(terminal) = login_running(&reg, &p.provider, &p.name) {
            let term = reg.live(&terminal).ok().map(Arc::clone);
            let file_at = reg.login_file_at(&terminal);
            (terminal, term, file_at, false)
        } else {
            let terminal = store::login_terminal(&p.provider, &p.name);
            if reg.get(&terminal).is_ok() {
                let (_, files) = reg.rm(&terminal)?;
                files();
            }
            let mut cmd = check::command(&provider, folder.as_deref(), line, &env, &[]);
            let installed = crate::agents::list(&reg.path).unwrap_or_default();
            if let Some(agent) = installed.into_iter().find(|a| a.id == provider.id) {
                cmd.push("sh".to_owned());
                cmd.extend(agent.cmd);
            }
            let file_at = check::file_at(&provider, folder.as_deref(), &home());
            let cwd = folder.unwrap_or_else(|| PathBuf::from("/"));
            let run = RunParams {
                name: Some(terminal.clone()),
                cmd,
                cwd,
                cols: (prefix.is_some() || remote.is_some()).then_some(1000),
                ..RunParams::default()
            };
            reg.run_redacted(run, &cx.session.source)?;
            reg.login_began(&terminal, file_at);
            let term = reg.fresh(&terminal);
            (terminal, term, file_at, true)
        }
    };
    drop(alone);
    if let Some(term) = term.as_ref().filter(|_| fresh) {
        crate::serve::watch(cx.registry, Arc::clone(term));
        let (registry, name) = (Arc::clone(cx.registry), terminal.clone());
        let account = (store, provider, p.name, id);
        let before = file_at.filter(|_| prefix.is_none());
        tokio::spawn(checked(
            registry,
            name,
            Arc::clone(term),
            account,
            prefix,
            before,
        ));
    }
    let login = linked(terminal, term, remote.as_ref()).await;
    Ok(Login { file_at, ..login })
}

async fn linked(
    terminal: String,
    term: Option<Arc<shed_core::Terminal>>,
    remote: Option<&RemoteLogin>,
) -> Login {
    let mut login = Login {
        terminal,
        link: None,
        code: None,
        answer: remote.map(|r| r.answer),
        file_at: None,
    };
    let (Some(term), Some(remote)) = (term, remote) else {
        return login;
    };
    let shown = |t: &shed_core::Terminal| {
        let read = remote.read(&t.screen());
        read.is_some_and(|(_, code)| code.is_some() || remote.code.is_none())
    };
    term.wait_until(shown, Some(clock::now() + LINK)).await.ok();
    if let Some((link, code)) = remote.read(&term.screen()) {
        (login.link, login.code) = (Some(link), code);
    }
    login
}

async fn no_browser(
    registry: &Path,
    base: Option<&str>,
) -> Result<BTreeMap<String, String>, RpcError> {
    let dir = registry.with_file_name("browser");
    let fallback = crate::config::var_os("PATH").unwrap_or_default();
    let path = base.map_or_else(|| fallback.to_string_lossy().into_owned(), str::to_owned);
    let env = BTreeMap::from([
        (
            "BROWSER".to_owned(),
            dir.join("xdg-open").display().to_string(),
        ),
        ("PATH".to_owned(), format!("{}:{path}", dir.display())),
    ]);
    blocking(move || {
        std::fs::create_dir_all(&dir)?;
        for name in ["open", "xdg-open"] {
            let file = dir.join(name);
            std::fs::write(&file, "#!/bin/sh\nprintf '%s\\n' \"$*\"\n")?;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok::<_, std::io::Error>(())
    })
    .await?
    .map_err(|e| RpcError::new(ErrorCode::Io, e.to_string()))?;
    Ok(env)
}

pub(crate) async fn answer(cx: &Call<'_>, p: AccountAnswer) -> Result<(), RpcError> {
    let (_, provider) = open(cx, &p.provider).await?;
    let Some(remote) = provider.remote_login else {
        let why = format!("{} has no remote login", provider.agent);
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    };
    let text = p.answer.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        let why = "the answer is one line of text";
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    }
    let Some(terminal) = login_running(&*cx.reg()?, &p.provider, &p.name) else {
        let why = format!("no login runs for {}/{}", p.provider, p.name);
        return Err(RpcError::new(ErrorCode::NoSuchTerminal, why));
    };
    match remote.answer {
        LoginAnswer::Paste => {
            let text = text.to_owned();
            let send = SendParams {
                name: terminal,
                text,
                ..SendParams::default()
            };
            let input = cx.reg()?.send(send)?;
            input.write(cx.registry).await
        }
        LoginAnswer::Callback => callback(text).await,
        LoginAnswer::None => {
            let why = format!(
                "{}'s login takes no answer: finish the link's page",
                provider.agent
            );
            Err(RpcError::new(ErrorCode::InvalidParams, why))
        }
    }
}

async fn callback(address: &str) -> Result<(), RpcError> {
    let local = ["http://localhost:", "http://127.0.0.1:"];
    if !local.iter().any(|l| address.starts_with(l)) {
        let why = "a callback is a http://localhost: or http://127.0.0.1: address";
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    }
    let cmd = [
        "curl",
        "-sS",
        "-o",
        "/dev/null",
        "--max-time",
        "10",
        "--",
        address,
    ];
    let cmd: Vec<String> = cmd.iter().map(|&w| w.to_owned()).collect();
    let none = BTreeMap::new();
    let ran = runner::exec(&cmd, Path::new("/"), &none, Vec::new(), CALLBACK, 4096).await;
    match ran {
        Ok((status, _, _)) if status.success() => Ok(()),
        Ok((_, _, err)) => {
            let why = format!(
                "the login took no callback: {}",
                String::from_utf8_lossy(&err).trim()
            );
            Err(RpcError::new(ErrorCode::InvalidParams, why))
        }
        Err(e) => Err(RpcError::new(ErrorCode::Io, e.to_string())),
    }
}

async fn checked(
    registry: Shared,
    terminal: String,
    term: Arc<shed_core::Terminal>,
    (store, provider, name, id): (Store, Provider, String, Option<String>),
    prefix: Option<String>,
    file_at: Option<u64>,
) {
    let ended = term.wait_until(|_| false, Some(clock::now() + LOGIN)).await;
    if !matches!(ended, Ok(Wake::Exited)) {
        crate::serve::kill(&registry, &terminal).await.ok();
    }
    if prefix.is_some() {
        term.read_out(LAST_WORDS).await;
    }
    let token = prefix.and_then(|p| Token::on_screen(&term.screen(), &p));
    let id = id.as_deref();
    if let Some(token) = token {
        store.save_token(&provider, &name, id, &token).ok();
    }
    if !(store.whose(&provider, &name)).is_ok_and(|(_, now)| now.as_deref() == id) {
        return;
    }
    let read = check::status(&store, &provider, &name, &home()).await;
    let landed =
        |a: &Account| file_at.is_none_or(|t| check::landed(&provider, a, &home(), t).is_ok());
    if read.is_ok_and(|a| {
        landed(&a)
            && a.flow
                .is_some_and(|f| f.state == shed_proto::flow::account::State::SignedIn)
    }) {
        (store.signed_in(&provider, &name, id, clock::unix_now())).ok();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;

    use shed_core::host;
    use shed_core::{Size, Terminal};

    use super::*;
    use crate::registry::Registry;

    const RECORD: &str = "id = \"key\"\nagent = \"key\"\nconfig_dir_var = \"KEY_HOME\"\n";

    async fn ends_late(
        test: &str,
        meanwhile: impl FnOnce(&Store, &Provider, &Path),
    ) -> (Store, Provider, PathBuf) {
        let state = crate::temp_dir(test).join("state.json");
        let reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
        fs::create_dir_all(&reg.providers).unwrap();
        fs::write(reg.providers.join("key.toml"), RECORD).unwrap();
        let mut records = super::super::records_in(&reg.providers).into_iter();
        let provider = records.find(|p| p.id == "key").unwrap();
        let store = Store::beside(&state);
        store.add(&provider, &work(None)).unwrap();
        let (_, id) = store.whose(&provider, "work").unwrap();
        let (host, say) = crate::late::ends_before_its_words("login", "sk-test-last-words");
        let term = host::within(Some(host), || {
            let (env, size): ([(&str, &str); 0], _) = ([], Size { rows: 24, cols: 80 });
            Terminal::spawn(&["login"], Path::new("/"), env, size).unwrap()
        });
        let term = Arc::new(term);
        let patience = Some(clock::now() + clock::PATIENCE);
        let ended = term.wait_until(|_| false, patience).await;
        assert!(matches!(ended, Ok(Wake::Exited)), "{ended:?}");
        let on = (Store::beside(&state), provider.clone(), "work".into(), id);
        let reg = Arc::new(Mutex::new(reg));
        let login = checked(reg, "login".into(), term, on, Some("sk-test-".into()), None);
        let mut login = std::pin::pin!(login);
        let early = clock::timeout(Duration::ZERO, &mut login).await;
        assert!(early.is_err(), "it waits for the last words");
        meanwhile(&store, &provider, &state);
        say.send(()).unwrap();
        login.await;
        (store, provider, state)
    }

    fn work(token_file: Option<PathBuf>) -> shed_proto::AccountAdd {
        shed_proto::AccountAdd {
            provider: "key".into(),
            name: "work".into(),
            token_file,
            ..shed_proto::AccountAdd::default()
        }
    }

    fn token(state: &Path) -> String {
        fs::read_to_string(state.with_file_name("accounts/key/work.token")).unwrap()
    }

    #[tokio::test]
    async fn a_login_that_ends_before_its_last_output_is_read_has_its_token_saved() {
        let (.., state) = ends_late("login-token", |_, _, _| ()).await;
        assert_eq!(token(&state), "sk-test-last-words");
    }

    #[tokio::test]
    async fn a_login_whose_account_is_replaced_before_its_last_output_changes_nothing() {
        let replace = |store: &Store, provider: &Provider, state: &Path| {
            let id = store.reading(provider, "work").id;
            store.remove(provider, "work", id.as_deref()).unwrap();
            let own = state.with_file_name("own");
            fs::write(&own, "sk-test-its-own").unwrap();
            fs::set_permissions(&own, fs::Permissions::from_mode(0o600)).unwrap();
            store.add(provider, &work(Some(own))).unwrap();
            store
                .set_ends(provider, "work", Some("2026-01-01"))
                .unwrap();
        };
        let (store, provider, state) = ends_late("login-replaced", replace).await;
        assert_eq!(token(&state), "sk-test-its-own");
        let ends = store.reading(&provider, "work").ends;
        assert_eq!(ends.map(|e| e.on).as_deref(), Some("2026-01-01"));
    }

    #[tokio::test]
    async fn a_device_login_whose_code_comes_after_its_link_answers_with_both() {
        let (say, said) = std::sync::mpsc::channel::<&str>();
        let said = Mutex::new(Some(said));
        let says = move |run: runner::Run| {
            let mut tty = fs::File::from(std::os::fd::OwnedFd::from(run.line));
            for words in said.lock().unwrap().take().unwrap() {
                std::io::Write::write_all(&mut tty, words.as_bytes()).unwrap();
            }
            0
        };
        let host = host::Host::new([].into(), ("".into(), "/".into()), None);
        let term = host::within(Some(host), || {
            runner::stand_in("login", Arc::new(says));
            let (env, size): ([(&str, &str); 0], _) = ([], Size { rows: 24, cols: 80 });
            Arc::new(Terminal::spawn(&["login"], Path::new("/"), env, size).unwrap())
        });
        let remote = RemoteLogin {
            command: None,
            link: "https://fake.example/device".into(),
            code: Some("one-time code".into()),
            answer: LoginAnswer::None,
        };
        say.send("Open https://fake.example/device\r\n").unwrap();
        let link = |t: &Terminal| t.screen().contains(&remote.link);
        let patience = Some(clock::now() + clock::PATIENCE);
        let woke = term.wait_until(link, patience).await;
        assert!(matches!(woke, Ok(Wake::Matched)), "{woke:?}");
        let login = linked("login".into(), Some(Arc::clone(&term)), Some(&remote));
        let mut login = std::pin::pin!(login);
        let early = clock::timeout(Duration::ZERO, &mut login).await;
        assert!(early.is_err(), "it waits for the code");
        say.send("Enter this one-time code\r\n   ABCD-1234\r\n")
            .unwrap();
        let login = login.await;
        assert_eq!(login.link.as_ref(), Some(&remote.link));
        assert_eq!(login.code.as_deref(), Some("ABCD-1234"));
    }
}
