use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use shed_client::fake::Server;
use shed_client::proto::flow::Life;
use shed_client::proto::{
    CheckParams, CheckReply, ErrorCode, Event, EventKind, EventsParams, ExecParams, ExecResult,
    FileParams, Hello, LsParams, Method, Reported, RpcError, RunParams, ScreenUpdate, SendParams,
    SteerOutcome, TerminalInfo, WaitOutcome, WaitParams, WaitResult,
};
use shed_client::{Calls as _, Error, Shed, Streamed};

fn terminal(name: &str) -> Value {
    json!({"name": name, "labels": {}, "cwd": "/", "cmd": ["sh"], "keep": false,
        "flow": {"state": "running", "since": 0, "row": "T4"}, "exit": null, "pid": 7})
}

#[test]
fn an_answer_comes_back_typed_and_the_call_is_seen_with_its_params() {
    let fake = Server::start().unwrap();
    fake.answer(Method::Get, terminal("t1"));
    let shed = Shed::at(fake.socket());
    let info = shed.get("t1").unwrap();
    assert_eq!(
        (info.name.as_str(), info.flow.state, info.pid),
        ("t1", Life::Running, Some(7))
    );
    assert_eq!(shed.hello().unwrap(), Hello::ours());
    shed.keys("t1", &["Enter"]).ok();
    assert_eq!(
        fake.seen(),
        [
            (Method::Get, json!({"name": "t1"})),
            (Method::Keys, json!({"name": "t1", "keys": ["Enter"]}))
        ]
    );
}

#[test]
fn a_failure_is_the_servers_own_error_and_a_method_not_given_is_a_version_error_naming_it() {
    let fake = Server::start().unwrap();
    fake.fail(Method::Get, RpcError::new(ErrorCode::NoSuchTerminal, "t1"));
    let shed = Shed::at(fake.socket());
    let gone = shed.get("t1").unwrap_err();
    assert_eq!(gone.code(), Some(ErrorCode::NoSuchTerminal));
    let unknown = shed.agents().unwrap_err();
    assert!(
        matches!(&unknown, Error::Version { needs: Some(n), .. } if n == "agents"),
        "{unknown:?}"
    );
    fake.answer(Method::Get, terminal("t1"));
    assert_eq!(shed.get("t1").unwrap().name, "t1");
}

#[test]
fn a_hello_answer_replaces_shed_s_so_a_test_can_play_an_old_server() {
    let fake = Server::start().unwrap();
    fake.answer(
        Method::Hello,
        json!({"product": "shed", "version": "0.0.1", "build": "abc1234", "protocol": 2}),
    );
    let refused = Shed::at(fake.socket()).hello().unwrap_err();
    assert!(matches!(refused, Error::Version { .. }), "{refused:?}");
    assert_eq!(fake.seen(), []);
}

#[test]
fn a_streamed_answer_is_its_items_then_the_end() {
    let fake = Server::start().unwrap();
    let event = json!({"seq": 4, "name": "t1", "labels": {}, "event": "started"});
    fake.answer(
        Method::Events,
        json!([event, {"jsonrpc": "2.0", "method": "reset", "params": {"seq": 9}}]),
    );
    let stream = Shed::at(fake.socket())
        .events(&EventsParams::default())
        .unwrap();
    let items: Vec<_> = stream.collect();
    assert!(
        matches!(&items[..], [Streamed::Item(e), Streamed::Reset(9)] if e.seq == 4),
        "{items:?}"
    );
}

#[test]
fn dropping_it_removes_its_folder_and_two_at_once_get_their_own() {
    let (one, two) = (Server::start().unwrap(), Server::start().unwrap());
    let dir = one.socket().parent().unwrap().to_owned();
    assert_ne!(dir, two.socket().parent().unwrap());
    assert!(one.socket().exists());
    drop(one);
    assert!(!dir.exists());
    assert!(Shed::at(two.socket()).hello().is_ok());
}

fn events(shed: &Shed, since: Option<u64>) -> shed_client::Stream<Event> {
    let params = EventsParams {
        since,
        ..EventsParams::default()
    };
    shed.events(&params).unwrap()
}

fn next(stream: &mut shed_client::Stream<Event>) -> Event {
    match stream.next() {
        Some(Streamed::Item(e)) => e,
        other => panic!("{other:?}"),
    }
}

fn run(shed: &Shed, name: &str, labels: &[(&str, &str)]) -> TerminalInfo {
    let labels = labels.iter().map(|(k, v)| ((*k).into(), (*v).into()));
    shed.run(&RunParams {
        name: Some(name.into()),
        labels: labels.collect(),
        cmd: vec!["agent".into()],
        ..RunParams::default()
    })
    .unwrap()
}

#[test]
fn a_handler_answers_from_the_shared_state_over_the_built_in_answer() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    fake.handle(Method::Agents, |world, _| {
        let names: Vec<_> = world.terminals.keys().map(|n| json!({"id": n})).collect();
        Ok(json!(names))
    });
    fake.handle(Method::Get, |world, params| {
        let name = params["name"].as_str().unwrap_or_default();
        let info = world.terminal(name)?;
        info.labels.insert("seen".into(), "1".into());
        Ok(json!(info))
    });
    assert_eq!(shed.agents().unwrap()[0].id, "t1");
    assert_eq!(shed.get("t1").unwrap().labels["seen"], "1");
    assert_eq!(
        shed.ls(&LsParams::default()).unwrap()[0].labels["seen"],
        "1"
    );
    let gone = shed.get("t2").unwrap_err();
    assert_eq!(gone.code(), Some(ErrorCode::NoSuchTerminal));
}

#[test]
fn the_run_lifecycle_is_shed_s_run_state_kill_rm_with_its_events() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    let mut stream = events(&shed, None);
    let info = run(&shed, "t1", &[("fleet", "a")]);
    assert_eq!((info.flow.state, info.pid), (Life::Running, Some(1)));
    let taken = shed.run(&RunParams {
        name: Some("t1".into()),
        ..RunParams::default()
    });
    assert_eq!(taken.unwrap_err().code(), Some(ErrorCode::NameTaken));
    let started = next(&mut stream);
    assert_eq!((started.seq, started.kind), (1, EventKind::Started));
    assert_eq!(started.labels["fleet"], "a");
    let mut only = LsParams::default();
    only.labels.insert("fleet".into(), "b".into());
    assert_eq!(shed.ls(&only).unwrap(), []);
    let still = shed.rm("t1").unwrap_err();
    assert_eq!(still.code(), Some(ErrorCode::StillRunning));
    let killed = shed.kill("t1").unwrap();
    assert_eq!((killed.flow.state, killed.pid), (Life::Gone, None));
    assert_eq!(next(&mut stream).kind, EventKind::Killed);
    shed.close("t1").unwrap();
    assert_eq!(shed.ls(&LsParams::default()).unwrap(), []);
}

#[derive(Debug, PartialEq, Eq)]
enum Lane {
    Running,
    Asleep,
    Done,
    Exited,
    Gone,
    Free,
    Unknown(String),
}

fn lane(shed: &Shed, name: &str) -> Lane {
    match shed.get(name) {
        Ok(t) => match t.flow.state {
            Life::Starting | Life::Running => Lane::Running,
            Life::Asleep => Lane::Asleep,
            Life::Done => Lane::Done,
            Life::Exited => Lane::Exited,
            Life::Gone => Lane::Gone,
            Life::Free => Lane::Free,
        },
        Err(e) if e.is(ErrorCode::NoSuchTerminal) => Lane::Free,
        Err(e) => Lane::Unknown(e.to_string()),
    }
}

#[test]
fn a_client_reads_one_lane_from_its_flow_state_in_get_and_ls() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    assert_eq!(lane(&shed, "t1"), Lane::Running);
    let report = |state: &str| Reported {
        state: state.into(),
        ..Reported::default()
    };
    fake.with(|world| world.report("t1", report("done")))
        .unwrap();
    assert_eq!(lane(&shed, "t1"), Lane::Done);
    fake.with(|world| world.report("t1", report("hibernated")))
        .unwrap();
    let listed = shed.ls(&LsParams::default()).unwrap();
    assert_eq!(listed[0].flow.state, Life::Asleep);
    fake.with(|world| world.exit("t1", 0)).unwrap();
    assert_eq!(lane(&shed, "t1"), Lane::Gone);
    let taken = shed.run(&RunParams {
        name: Some("t1".into()),
        ..RunParams::default()
    });
    let taken = taken.unwrap_err();
    assert!(taken.is(ErrorCode::NameTaken), "{taken}");
    let Error::Rpc(RpcError {
        data: Some(holder), ..
    }) = taken
    else {
        panic!("NAME_TAKEN names its holder: {taken:?}");
    };
    assert_eq!(
        (holder["id"].as_str(), &holder["flow"]["state"]),
        (Some("r1"), &json!("gone"))
    );
    let replaced = shed.run(&RunParams {
        name: Some("t1".into()),
        id: Some("lane-2".into()),
        replace: true,
        ..RunParams::default()
    });
    assert_eq!(replaced.unwrap().id, "lane-2");
    assert_eq!(lane(&shed, "t1"), Lane::Running);
    assert_eq!(lane(&shed, "t2"), Lane::Free);
}

#[test]
fn a_cued_agent_replies_to_each_prompt_in_turn_repeating_its_last() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    fake.with(|world| world.cue("t1", &["one", "two"]));
    let mut stream = events(&shed, Some(1));
    let mut turn = |prompt: &str| {
        shed.prompt("t1", prompt).unwrap();
        let kinds: Vec<_> = (0..5).map(|_| next(&mut stream).kind).collect();
        kinds
    };
    let reply = |text: &str| EventKind::Reply {
        text: text.into(),
        stop_reason: "end_turn".into(),
    };
    for (prompt, text) in [("hi", "one"), ("and", "two"), ("again", "two")] {
        let kinds = turn(prompt);
        assert!(
            matches!(&kinds[..], [EventKind::State(working), EventKind::Turn { prompt: said, .. },
                EventKind::Text { text: chunk, .. }, whole, EventKind::State(done)]
                if working.state == "working" && said == prompt && chunk == text
                    && *whole == reply(text) && done.state == "done"),
            "{kinds:?}"
        );
    }
    assert_eq!(shed.get("t1").unwrap().reported.unwrap().state, "done");
    let steered = SendParams {
        name: "t1".into(),
        text: "join".into(),
        steer: true,
        id: Some("m1".into()),
        ..SendParams::default()
    };
    shed.send(&steered).unwrap();
    next(&mut stream);
    let steer = EventKind::Steer {
        prompt: "join".into(),
        id: Some("m1".into()),
        outcome: SteerOutcome::NewTurn,
        reason: None,
    };
    assert_eq!(next(&mut stream).kind, steer);
    assert!(matches!(next(&mut stream).kind, EventKind::Turn { prompt, .. } if prompt == "join"));
}

#[test]
fn a_live_stream_gets_what_the_test_pushes_until_the_run_ends_and_the_test_closes_it() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[("fleet", "a")]);
    run(&shed, "t2", &[]);
    let wanted = EventsParams {
        labels: [("fleet".into(), "a".into())].into(),
        since: Some(0),
    };
    let mut stream = shed.events(&wanted).unwrap();
    assert_eq!(next(&mut stream).name, "t1");
    fake.with(|world| world.emit("t2", EventKind::Killed));
    let text = EventKind::Text {
        text: "hi".into(),
        parent_call: None,
    };
    let seq = fake.with(|world| world.emit("t1", text.clone()));
    let pushed = next(&mut stream);
    assert_eq!((pushed.seq, pushed.kind), (seq, text));
    fake.with(|world| world.exit("t1", 0)).unwrap();
    assert_eq!(next(&mut stream).kind, EventKind::Exited { code: Some(0) });
    assert_eq!(shed.get("t1").unwrap().exit, Some(0));
    fake.with(shed_client::fake::World::close_streams);
    assert_eq!(stream.next(), None);
}

#[test]
fn a_restart_ends_streams_but_keeps_terminals_and_a_forgotten_ring_resets_old_resumes() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    let mut stream = events(&shed, None);
    fake.restart();
    assert_eq!(stream.next(), None);
    assert_eq!(shed.get("t1").unwrap().flow.state, Life::Running);
    let floor = fake.with(|world| world.forget(10));
    assert_eq!(floor, 11);
    let mut resumed = events(&shed, Some(1));
    assert_eq!(resumed.next(), Some(Streamed::Reset(11)));
    fake.with(|world| world.emit("t1", EventKind::Killed));
    assert_eq!(next(&mut resumed).seq, 12);
    assert!(
        fake.seen()
            .contains(&(Method::Events, json!({"labels": {}, "since": 1})))
    );
}

#[test]
fn exec_answers_the_program_it_was_given_and_files_are_written_then_read() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    let done = ExecResult {
        code: 0,
        stdout: b"main\n".to_vec(),
        stderr: Vec::new(),
    };
    fake.with(|world| world.on_exec(&["git", "branch"], done.clone()));
    let exec = |cmd: &[&str]| {
        shed.exec(&ExecParams {
            cmd: cmd.iter().map(|c| (*c).into()).collect(),
            ..ExecParams::default()
        })
    };
    assert_eq!(exec(&["git", "branch"]).unwrap(), done);
    let failed = exec(&["git", "log"]).unwrap_err();
    assert_eq!(failed.code(), Some(ErrorCode::SpawnFailed));
    let file = |data: Option<&[u8]>| FileParams {
        path: "/w/a.txt".into(),
        data: data.map(<[u8]>::to_vec),
        ..FileParams::default()
    };
    let missing = shed.file_read(&file(None)).unwrap_err();
    assert_eq!(missing.code(), Some(ErrorCode::Io));
    shed.file_write(&file(Some(b"hi"))).unwrap();
    assert_eq!(shed.file_read(&file(None)).unwrap(), b"hi");
    assert_eq!(fake.with(|world| world.files.len()), 1);
}

fn arrived(fake: &Server, method: Method) {
    while !fake.seen().iter().any(|(m, _)| *m == method) {
        std::thread::yield_now();
    }
}

fn wait_exit(shed: &Shed, name: &str) -> WaitResult {
    shed.wait(&WaitParams {
        name: name.into(),
        ..WaitParams::default()
    })
    .unwrap()
}

#[test]
fn a_held_call_waits_for_its_release_while_other_calls_and_the_tests_emits_go_on() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    fake.hold(Method::Send, Some("t1"));
    let held = std::thread::spawn({
        let shed = shed.clone();
        move || {
            shed.send(&SendParams {
                name: "t1".into(),
                text: "hi".into(),
                ..SendParams::default()
            })
        }
    });
    arrived(&fake, Method::Send);
    let mut stream = events(&shed, None);
    fake.with(|world| world.emit("t1", EventKind::Killed));
    assert_eq!(next(&mut stream).kind, EventKind::Killed);
    assert_eq!(shed.get("t1").unwrap().name, "t1");
    run(&shed, "t2", &[]);
    assert!(!held.is_finished());
    fake.release(Method::Send, Some("t1"));
    held.join().unwrap().unwrap();
}

#[test]
fn a_run_handler_holds_wait_before_its_reply_leaves_until_release() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    let wait_calls = Arc::new(AtomicUsize::new(0));
    fake.handle(Method::Run, |world, p| {
        let params: RunParams =
            serde_json::from_value(p).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
        let info = world.run(params)?;
        world.hold(Method::Wait, Some(&info.name));
        world.exit(&info.name, 0)?;
        Ok(json!(info))
    });
    fake.handle(Method::Wait, {
        let wait_calls = Arc::clone(&wait_calls);
        move |world, p| {
            wait_calls.fetch_add(1, Ordering::SeqCst);
            let params: WaitParams = serde_json::from_value(p)
                .map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
            let terminal = world.terminal(&params.name)?.clone();
            Ok(json!(WaitResult {
                outcome: WaitOutcome::Exited,
                terminal,
            }))
        }
    });
    run(&shed, "t1", &[]);
    let waiting = std::thread::spawn({
        let shed = shed.clone();
        move || wait_exit(&shed, "t1")
    });
    arrived(&fake, Method::Wait);
    assert_eq!(shed.get("t1").unwrap().exit, Some(0));
    assert_eq!(wait_calls.load(Ordering::SeqCst), 0);
    assert!(!waiting.is_finished());
    fake.release(Method::Wait, Some("t1"));
    let done = waiting.join().unwrap();
    assert_eq!(
        (
            done.outcome,
            done.terminal.exit,
            wait_calls.load(Ordering::SeqCst),
        ),
        (WaitOutcome::Exited, Some(0), 1)
    );
}

#[test]
fn a_handler_can_release_a_held_wait_while_another_terminal_goes_on() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    fake.handle(Method::Run, |world, p| {
        let params: RunParams =
            serde_json::from_value(p).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
        let info = world.run(params)?;
        if info.name == "t1" {
            world.hold(Method::Wait, Some(&info.name));
        }
        world.exit(&info.name, 0)?;
        Ok(json!(info))
    });
    fake.handle(Method::Keys, |world, p| {
        let name = p["name"].as_str().unwrap_or_default();
        world.release(Method::Wait, Some(name));
        Ok(json!({}))
    });
    run(&shed, "t1", &[]);
    run(&shed, "t2", &[]);
    let waiting = std::thread::spawn({
        let shed = shed.clone();
        move || wait_exit(&shed, "t1")
    });
    arrived(&fake, Method::Wait);
    let other = wait_exit(&shed, "t2");
    assert_eq!(
        (other.outcome, other.terminal.exit),
        (WaitOutcome::Exited, Some(0))
    );
    assert!(!waiting.is_finished());
    shed.keys("t1", &["Enter"]).unwrap();
    let done = waiting.join().unwrap();
    assert_eq!(
        (done.outcome, done.terminal.exit),
        (WaitOutcome::Exited, Some(0))
    );
}

#[test]
fn shared_world_can_release_a_wait_held_by_a_run_handler() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    let shared = fake.shared();
    fake.handle(Method::Run, |world, p| {
        let params: RunParams =
            serde_json::from_value(p).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
        let info = world.run(params)?;
        world.hold(Method::Wait, Some(&info.name));
        world.exit(&info.name, 7)?;
        Ok(json!(info))
    });
    run(&shed, "t1", &[]);
    let waiting = std::thread::spawn({
        let shed = shed.clone();
        move || wait_exit(&shed, "t1")
    });
    arrived(&fake, Method::Wait);
    assert!(!waiting.is_finished());
    shared.with(|world| world.release(Method::Wait, Some("t1")));
    let done = waiting.join().unwrap();
    assert_eq!(
        (done.outcome, done.terminal.exit),
        (WaitOutcome::Exited, Some(7))
    );
}

#[test]
fn a_wait_for_exit_is_answered_once_the_terminal_exits() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    run(&shed, "t1", &[]);
    let waiting = std::thread::spawn({
        let shed = shed.clone();
        move || wait_exit(&shed, "t1")
    });
    arrived(&fake, Method::Wait);
    assert_eq!(shed.get("t1").unwrap().flow.state, Life::Running);
    assert!(!waiting.is_finished());
    fake.with(|world| world.exit("t1", 3)).unwrap();
    let done = waiting.join().unwrap();
    assert_eq!(
        (done.outcome, done.terminal.exit),
        (WaitOutcome::Exited, Some(3))
    );
}

fn child(fake: &Server) {
    let inputs: Arc<Mutex<BTreeMap<String, ChildStdin>>> = Arc::default();
    let (shared, stdins) = (fake.shared(), Arc::clone(&inputs));
    fake.handle(Method::Run, move |world, p| {
        let params: RunParams =
            serde_json::from_value(p).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
        let mut proc = Command::new(&params.cmd[0])
            .args(&params.cmd[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| RpcError::new(ErrorCode::SpawnFailed, e))?;
        let info = world.run(params)?;
        stdins
            .lock()
            .unwrap()
            .insert(info.name.clone(), proc.stdin.take().unwrap());
        let (shared, name, mut out) = (
            shared.clone(),
            info.name.clone(),
            proc.stdout.take().unwrap(),
        );
        std::thread::spawn(move || {
            let mut buf = [0; 256];
            while let Ok(len @ 1..) = out.read(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..len]).into_owned();
                shared.with(|world| world.write(&name, &text));
            }
            let code = proc.wait().unwrap().code().unwrap_or(143);
            shared.with(|world| world.exit(&name, code)).unwrap();
        });
        Ok(json!(info))
    });
    fake.handle(Method::Input, move |_, p| {
        let mut stdins = inputs.lock().unwrap();
        let stdin = stdins.get_mut(p["terminal"].as_str().unwrap_or_default());
        stdin.map(|s| s.write_all(p["text"].as_str().unwrap_or_default().as_bytes()));
        Ok(json!({}))
    });
}

fn row_with(stream: &mut shed_client::Stream<ScreenUpdate>, text: &str) -> ScreenUpdate {
    loop {
        match stream.next() {
            Some(Streamed::Item(u))
                if u.lines
                    .iter()
                    .any(|l| l.runs.iter().any(|r| r.text == text)) =>
            {
                return u;
            }
            Some(Streamed::Item(_)) => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn screen_watch_shows_a_real_child_live_until_it_exits() {
    let fake = Server::start().unwrap();
    child(&fake);
    let shed = Shed::at(fake.socket());
    let script = "echo one; read x; echo \"got $x\"";
    shed.run(&RunParams {
        name: Some("t1".into()),
        cmd: vec!["sh".into(), "-c".into(), script.into()],
        ..RunParams::default()
    })
    .unwrap();
    let mut stream = shed.watch("t1", None).unwrap();
    row_with(&mut stream, "one");
    shed.call_raw(Method::Input, json!({"terminal": "t1", "text": "hi\n"}))
        .unwrap();
    let got = row_with(&mut stream, "got hi");
    assert!(!got.full && got.lines.iter().all(|l| l.row == 1), "{got:?}");
    assert_eq!(stream.next(), None);
    let done = wait_exit(&shed, "t1");
    assert_eq!(
        (done.outcome, done.terminal.exit),
        (WaitOutcome::Exited, Some(0))
    );
    assert_eq!(shed.screen("t1").unwrap(), "one\ngot hi");
}

#[test]
fn a_hang_up_records_the_call_then_closes_its_connection_unanswered() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    fake.hang_up(Method::Get);
    assert!(shed.get("t1").is_err());
    assert_eq!(fake.seen(), [(Method::Get, json!({"name": "t1"}))]);
    fake.answer(Method::Get, terminal("t1"));
    assert_eq!(shed.get("t1").unwrap().name, "t1");
}

#[test]
fn stop_closes_every_connection_and_removes_the_socket() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    let mut stream = events(&shed, None);
    assert!(fake.connections() >= 1);
    fake.stop();
    assert_eq!(fake.connections(), 0);
    assert!(!fake.socket().exists());
    assert_eq!(stream.next(), None);
    assert!(Shed::at(fake.socket()).hello().is_err());
}

#[test]
fn a_churning_ring_loses_one_more_seq_on_each_reset() {
    let fake = Server::start().unwrap();
    let shed = Shed::at(fake.socket());
    fake.with(|world| {
        world.forget(10);
        world.churn();
    });
    assert_eq!(events(&shed, Some(1)).next(), Some(Streamed::Reset(10)));
    assert_eq!(events(&shed, Some(1)).next(), Some(Streamed::Reset(11)));
}

#[test]
fn the_fake_cli_prints_the_answer_to_the_longest_given_start_of_its_args() {
    let fake = Server::start().unwrap();
    fake.on_cli(&["machine", "ls"], "[]\n", 0).unwrap();
    fake.on_cli(
        &["--on", "m", "machine", "stats"],
        "{\"online\":false}\n",
        1,
    )
    .unwrap();
    let cli = |args: &[&str]| Command::new(fake.cli()).args(args).output().unwrap();
    let ls = cli(&["machine", "ls"]);
    assert_eq!((ls.status.code(), &ls.stdout[..]), (Some(0), &b"[]\n"[..]));
    let stats = cli(&["--on", "m", "machine", "stats", "--since", "5"]);
    assert_eq!(
        (stats.status.code(), &stats.stdout[..]),
        (Some(1), &b"{\"online\":false}\n"[..])
    );
    assert_eq!(cli(&["agents"]).status.code(), Some(2));
    assert_eq!(
        fake.cli_runs(),
        ["machine ls", "--on m machine stats --since 5", "agents"]
    );
}

fn sample_tool_plan() -> (CheckParams, CheckReply) {
    let plan = serde_json::from_value(json!({
        "agent": "sample",
        "tools": {
            "servers": [{
                "name": "docs",
                "type": "http",
                "url": "https://example.invalid/mcp",
                "tools": ["read"]
            }]
        }
    }))
    .unwrap();
    let reply = serde_json::from_value(json!({
        "servers": [{"name": "docs", "via": "proxy"}],
        "missing": []
    }))
    .unwrap();
    (plan, reply)
}

#[test]
fn a_tool_plan_is_opt_in_accepts_matching_calls_and_leaves_ordinary_runs_usable() {
    let fake = Server::start().unwrap();
    let client = Shed::at(fake.socket());
    let (plan, reply) = sample_tool_plan();
    let before = client.tools_check(&plan).unwrap_err();
    assert!(
        matches!(&before, Error::Version { needs: Some(n), .. } if n == "tools.check"),
        "{before:?}"
    );
    fake.tool_plan(plan.clone(), reply.clone());
    assert_eq!(client.tools_check(&plan).unwrap(), reply);
    let launched = client
        .run(&RunParams {
            name: Some("with-tools".into()),
            acp: Some(plan.agent),
            tools: Some(plan.tools),
            ..RunParams::default()
        })
        .unwrap();
    assert_eq!(
        (launched.name.as_str(), launched.acp.as_deref()),
        ("with-tools", Some("sample"))
    );
    let ordinary = client
        .run(&RunParams {
            name: Some("ordinary".into()),
            ..RunParams::default()
        })
        .unwrap();
    assert_eq!(
        (ordinary.name.as_str(), ordinary.acp.as_deref()),
        ("ordinary", None)
    );
    let acp = client
        .run(&RunParams {
            name: Some("ordinary-acp".into()),
            acp: Some("other".into()),
            ..RunParams::default()
        })
        .unwrap();
    assert_eq!(
        (acp.name.as_str(), acp.acp.as_deref()),
        ("ordinary-acp", Some("other"))
    );
    assert_eq!(
        fake.with(|world| world.terminals.keys().cloned().collect::<Vec<_>>()),
        ["ordinary", "ordinary-acp", "with-tools"]
    );
}

#[test]
fn a_tool_plan_refuses_mismatches_invalid_combinations_and_missing_tools_before_creating_a_terminal()
 {
    let fake = Server::start().unwrap();
    let client = Shed::at(fake.socket());
    let (plan, reply) = sample_tool_plan();
    fake.tool_plan(plan.clone(), reply);
    let mut wrong_agent = plan.clone();
    wrong_agent.agent = "other".into();
    assert!(
        client
            .tools_check(&wrong_agent)
            .unwrap_err()
            .is(ErrorCode::InvalidParams)
    );
    let mut wrong_tools = plan.clone();
    wrong_tools.tools.servers.clear();
    assert!(
        client
            .tools_check(&wrong_tools)
            .unwrap_err()
            .is(ErrorCode::InvalidParams)
    );
    let base = RunParams {
        name: Some("refused".into()),
        acp: Some(plan.agent.clone()),
        tools: Some(plan.tools.clone()),
        ..RunParams::default()
    };
    let invalid = [
        RunParams {
            warm: true,
            ..base.clone()
        },
        RunParams {
            mcp_servers: vec![json!({"name": "raw"})],
            ..base.clone()
        },
        RunParams {
            acp: None,
            ..base.clone()
        },
        RunParams {
            acp: Some("other".into()),
            ..base.clone()
        },
        RunParams {
            tools: Some(wrong_tools.tools),
            ..base.clone()
        },
    ];
    for request in &invalid {
        assert!(
            client
                .run(request)
                .unwrap_err()
                .is(ErrorCode::InvalidParams)
        );
    }
    let missing: CheckReply = serde_json::from_value(json!({
        "servers": [],
        "missing": [{"kind": "server", "name": "docs", "why": {"code": "agent_takes_none"}}]
    }))
    .unwrap();
    fake.tool_plan(plan.clone(), missing.clone());
    assert_eq!(client.tools_check(&plan).unwrap(), missing);
    let refused = client.run(&base).unwrap_err();
    assert!(refused.is(ErrorCode::ToolsMissing));
    assert!(
        refused
            .to_string()
            .contains("server docs: the agent loads no MCP servers"),
        "{refused}"
    );
    assert!(fake.with(|world| world.terminals.is_empty()));
}
