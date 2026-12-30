use std::fs::File;
use std::future::poll_fn;
use std::io::Write as _;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::pin::pin;
use std::sync::{Arc, Mutex, mpsc};
use std::task::Poll;
use std::time::Duration;

use shed_core::Wake;
use shed_core::clock;
use shed_core::host::{self, Host};

use crate::call::Session;
use crate::dispatch::dispatch;
use crate::proto::{self, Method, Request};
use crate::registry::Registry;
use crate::runner;

pub(crate) fn ends_before_its_words(
    program: &str,
    words: &'static str,
) -> (Arc<Host>, mpsc::Sender<()>) {
    let (say, said) = mpsc::channel();
    let said = Arc::new(Mutex::new(Some(said)));
    let ends = move |run: runner::Run| {
        let said = said.lock().unwrap().take().unwrap();
        let mut tty = File::from(OwnedFd::from(run.line));
        host::spawn(move || {
            said.recv().unwrap();
            tty.write_all(words.as_bytes()).unwrap();
        });
        0
    };
    let host = Host::new([].into(), ("".into(), "/".into()), None);
    host::within(Some(Arc::clone(&host)), || {
        runner::stand_in(program, Arc::new(ends));
    });
    (host, say)
}

async fn ended_before_its_words(test: &str) -> (Arc<Mutex<Registry>>, mpsc::Sender<()>) {
    let state = crate::temp_dir(test).join("state.json");
    let mut reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
    let (host, say) = ends_before_its_words("fails", "the reason\r\n");
    let run = serde_json::json!({"name": "t", "cwd": "/", "cmd": ["fails"]});
    let run = serde_json::from_value(run).unwrap();
    host::within(Some(host), || reg.run(run, "test")).unwrap();
    let term = Arc::clone(reg.live("t").unwrap());
    let patience = Some(clock::now() + clock::PATIENCE);
    let ended = term.wait_until(|_| false, patience).await.unwrap();
    assert_eq!(ended, Wake::Exited);
    (Arc::new(Mutex::new(reg)), say)
}

async fn waited(reg: &Arc<Mutex<Registry>>, wait: serde_json::Value) -> serde_json::Value {
    let mut session = Session {
        protocol: Some(proto::PROTOCOL),
        ..Session::default()
    };
    let request = Request::new(2, Method::Wait, wait);
    let answer = dispatch(reg, &mut session, &request).await.unwrap();
    answer["outcome"].clone()
}

#[tokio::test]
async fn bug_899_a_program_that_ends_before_its_last_output_is_read_is_matched_on_it() {
    let (reg, say) = ended_before_its_words("wait-words").await;
    let wait = serde_json::json!({"name": "t", "output": "the reason"});
    let mut waits = pin!(waited(&reg, wait));
    let early = clock::timeout(Duration::ZERO, &mut waits).await;
    assert!(early.is_err(), "it waits for the last words");
    say.send(()).unwrap();
    assert_eq!(waits.await, "matched");
}

#[tokio::test]
async fn a_wait_for_the_last_output_of_a_program_that_ended_keeps_its_own_timeout() {
    const TIMEOUT: Duration = Duration::from_millis(250);

    let (reg, say) = ended_before_its_words("wait-words-timeout").await;
    let hands = clock::Hands::default();
    let host = Host::new([].into(), ("".into(), "/".into()), Some(hands.clone()));
    let wait = serde_json::json!({
        "name": "t",
        "output": "the reason",
        "timeout": TIMEOUT.as_secs_f64(),
    });
    let mut waits = pin!(waited(&reg, wait));
    let mut timed = pin!(poll_fn(|cx| {
        host::within(Some(Arc::clone(&host)), || waits.as_mut().poll(cx))
    }));
    let early = poll_fn(|cx| Poll::Ready(timed.as_mut().poll(cx).is_ready())).await;
    let (by, reads) = (hands.now() + TIMEOUT, hands.waits());
    assert!(!early, "it reads the last words");
    assert!(reads.len() == 1 && reads[0] <= by, "{reads:?} by {by:?}");
    assert_eq!(timed.await, "exited");
    say.send(()).unwrap();
}

#[tokio::test]
async fn a_wait_for_a_state_alone_answers_as_soon_as_the_program_ended() {
    let (reg, say) = ended_before_its_words("wait-words-state").await;
    let wait = serde_json::json!({"name": "t", "until": ["done"]});
    let mut waits = pin!(waited(&reg, wait));
    let first = poll_fn(|cx| Poll::Ready(waits.as_mut().poll(cx))).await;
    assert_eq!(first, Poll::Ready("exited".into()), "it reads nothing");
    say.send(()).unwrap();
}

async fn asked(
    reg: &Arc<Mutex<Registry>>,
    method: Method,
) -> Result<serde_json::Value, proto::RpcError> {
    let mut session = Session {
        protocol: Some(proto::PROTOCOL),
        ..Session::default()
    };
    let work = serde_json::json!({"provider": "key", "name": "work"});
    dispatch(reg, &mut session, &Request::new(2, method, work)).await
}

#[tokio::test]
async fn a_removal_whose_logout_ends_late_leaves_the_account_added_meanwhile() {
    let dir = crate::temp_dir("rm-late");
    let (began, go) = (dir.join("began"), dir.join("go"));
    let logout = format!(
        "echo x >> '{}'; until test -e '{}'; do sleep 0.01; done; rm -f \\\"$KEY_HOME/login\\\"",
        began.display(),
        go.display()
    );
    let reg = Registry::load(&dir.join("state.json"), Path::new("shed.sock"), Vec::new()).unwrap();
    std::fs::create_dir_all(&reg.providers).unwrap();
    let record = format!(
        "id = \"key\"\nagent = \"key\"\nconfig_dir_var = \"KEY_HOME\"\nlogout = \"{logout}\"\n\
         login = \"echo in > \\\"$KEY_HOME/login\\\"\"\n"
    );
    std::fs::write(reg.providers.join("key.toml"), record).unwrap();
    let mut records = crate::accounts::records_in(&reg.providers).into_iter();
    let provider = records.find(|p| p.id == "key").unwrap();
    let store = shed_accounts::Store::beside(&reg.path);
    let reg = Arc::new(Mutex::new(reg));
    let id = || store.reading(&provider, "work").id;
    asked(&reg, Method::AccountAdd).await.unwrap();
    let first = id();
    let login = dir.join("accounts/key/work/login");
    let mut rm = pin!(asked(&reg, Method::AccountRm));
    let there = {
        let began = began.clone();
        move || clock::poll(clock::PATIENCE, || began.exists())
    };
    let there = tokio::task::spawn_blocking(there);
    tokio::select! {
        _ = &mut rm => panic!("it waits for its logout"),
        there = there => assert!(there.unwrap()),
    }
    let mut again = pin!(asked(&reg, Method::AccountRm));
    let mut add = pin!(asked(&reg, Method::AccountAdd));
    let mut signs_in = pin!(asked(&reg, Method::AccountLogin));
    for other in [&mut again, &mut add, &mut signs_in] {
        let early = clock::timeout(Duration::from_millis(50), other.as_mut()).await;
        assert!(early.is_err(), "it waits for the removal under way");
    }
    std::fs::write(&go, "").unwrap();
    let (rm, again, add, signs_in) = tokio::join!(rm, again, add, signs_in);
    rm.unwrap();
    assert_eq!(again.unwrap_err().code, proto::ErrorCode::NoAccount.code());
    add.unwrap();
    signs_in.unwrap();
    assert!(id().is_some() && id() != first, "it is another account");
    let signed_in = move || clock::poll(clock::PATIENCE, || login.exists());
    assert!(tokio::task::spawn_blocking(signed_in).await.unwrap());
    let logouts = std::fs::read_to_string(&began).unwrap();
    assert_eq!(logouts.lines().count(), 1, "one logout, of the first");
}
