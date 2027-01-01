use super::*;
use crate::bridge::still_kept;
use serde_json::{Map, Value, json};
use shed_host::cloud::{Closed, with_kept};
use shed_proto::{AcpStats, AnswerAction, Capabilities, Quota};
use std::ops::ControlFlow;
use tokio::sync::mpsc::unbounded_channel;

macro_rules! takes_all {
    () => {
        fn gone(&self) -> impl Future<Output = ()> + 'static {
            std::future::pending()
        }

        fn cancel(&mut self) -> Result<Stop, String> {
            Ok(Stop::No)
        }

        fn model(&mut self, _: &str) -> Result<Stop, String> {
            Ok(Stop::No)
        }

        fn mode(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }

        fn effort(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
    };
}
pub(crate) use takes_all;

enum Step {
    Wait(u64),
    Hear(Box<Heard>),
    Type(Input),
    Stir,
    Approved,
}

fn hear(heard: Heard) -> Step {
    Step::Hear(Box::new(heard))
}

struct Scripted {
    typed: UnboundedSender<Input>,
    turns: VecDeque<Vec<Step>>,
    steps: VecDeque<Step>,
    at: Option<Instant>,
    approved: bool,
    resumable: bool,
    stirred: Arc<AtomicBool>,
}

impl Driver for Scripted {
    const NAME: &'static str = "scripted";

    takes_all!();

    async fn open(&mut self, _: &Path, _: &Start) -> Result<Opened, Failed> {
        Ok(Opened {
            id: "s".into(),
            resumable: self.resumable,
            mcp: Vec::new(),
            session: Heard::Prompted,
            capabilities: Capabilities {
                steer: Some(true),
                ..Capabilities::default()
            },
            pid: None,
            stirred: Arc::clone(&self.stirred),
        })
    }

    async fn heard(&mut self) -> Option<Heard> {
        loop {
            match self.steps.pop_front() {
                None if self.turns.is_empty() => return None,
                None => std::future::pending().await,
                Some(Step::Wait(secs)) => {
                    let at = *(self.at)
                        .get_or_insert(shed_core::clock::tokio_now() + Duration::from_secs(secs));
                    self.steps.push_front(Step::Wait(secs));
                    tokio::time::sleep_until(at).await;
                    self.steps.pop_front();
                    self.at = None;
                }
                Some(Step::Hear(heard)) => return Some(*heard),
                Some(Step::Stir) => self.stirred.store(true, Ordering::Relaxed),
                Some(Step::Type(input)) => self.typed.send(input).expect("the lane reads"),
                Some(Step::Approved) if self.approved => {}
                Some(Step::Approved) => {
                    self.steps.push_front(Step::Approved);
                    std::future::pending::<()>().await;
                }
            }
        }
    }

    fn prompt(&mut self, _: &str, _: &[PathBuf]) -> Result<(), String> {
        let turn = self.turns.pop_front();
        self.steps = turn.ok_or("the agent's stdin is closed")?.into();
        Ok(())
    }

    fn steer(&mut self, _: u64, _: &str, _: &[PathBuf]) -> Result<(), String> {
        Ok(())
    }

    fn approve(&mut self, _: &str, _: Option<&str>) -> Result<(), String> {
        self.approved = true;
        Ok(())
    }

    fn answer(&mut self, _: &str, _: AnswerAction, _: Map<String, Value>) -> Result<(), String> {
        Ok(())
    }

    fn forget(&mut self) {}
}

fn end(output: u64) -> Step {
    let meta = json!({"t": {"i": 10, "r": 0, "w": 0, "o": output}});
    hear(Heard::TurnEnd {
        stop: "end_turn".into(),
        error: None,
        tokens: None,
        meta: meta.as_object().cloned(),
    })
}

fn tool(status: &str) -> Step {
    hear(Heard::Tool(Tool {
        id: "call-1".into(),
        title: Some("Write notes.txt".into()),
        kind: Some("edit".into()),
        status: Some(status.into()),
        locations: Vec::new(),
        raw_input: None,
        parent: None,
        exit_code: None,
        output: None,
    }))
}

fn text(text: &str) -> Step {
    hear(Heard::Text {
        text: text.into(),
        parent: None,
    })
}

fn harness(
    prompt: &str,
    turns: Vec<Vec<Step>>,
    rules: Provider,
    resumable: bool,
) -> (
    Lane,
    Scripted,
    UnboundedReceiver<Input>,
    UnboundedReceiver<Out>,
) {
    let (typed, inputs) = unbounded_channel();
    typed.send(Input::Prompt(prompt.into())).expect("open");
    let driver = Scripted {
        typed,
        turns: turns.into(),
        steps: VecDeque::new(),
        at: None,
        approved: false,
        resumable,
        stirred: Arc::default(),
    };
    let (out, outs) = unbounded_channel();
    let lane = Lane::new(out, Policy::Ask, rules, Duration::from_hours(1));
    (lane, driver, inputs, outs)
}

#[tokio::test(start_paused = true)]
async fn a_scripted_session_counts_its_turns_and_splits_and_rates_their_time() {
    let ask = hear(Heard::Ask(Ask {
        id: "a".into(),
        title: None,
        tool_call: "call-1".into(),
        options: vec![ApprovalOption {
            id: "allow".into(),
            name: "Allow".into(),
            kind: "allow_once".into(),
        }],
        call: None,
        parent: None,
    }));
    let approve = Input::Approve {
        option: "allow".into(),
        request: None,
    };
    let two = vec![
        Step::Wait(1),
        tool("pending"),
        Step::Wait(2),
        ask,
        Step::Wait(3),
        Step::Type(approve),
        Step::Approved,
        Step::Wait(4),
        tool("completed"),
        Step::Wait(1),
        text("wrote notes.txt"),
        end(60),
    ];
    let one = vec![
        Step::Wait(1),
        text("hi"),
        Step::Wait(1),
        text(" there"),
        end(40),
        Step::Type(Input::Prompt("two".into())),
    ];
    let quota = Quota {
        path: vec!["t".into()],
        input: "i".into(),
        cache_read: "r".into(),
        cache_write: "w".into(),
        output: "o".into(),
    };
    let rules = Provider {
        quota: Some(quota),
        ..Provider::default()
    };
    let (mut lane, mut driver, mut inputs, mut outs) = harness("one", vec![one, two], rules, false);
    let ended = lane
        .drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
        .await;
    assert_eq!(ended, Ok(false));
    let mut stats = Vec::new();
    while let Ok(out) = outs.try_recv() {
        if let Out::Emit(EventKind::Session(s)) = out {
            stats.extend(s.stats);
        }
    }
    let time = |generating_ms, tools_ms, waiting_ms, output_rate| TurnTime {
        generating_ms,
        tools_ms,
        waiting_ms,
        output_rate: Some(output_rate),
    };
    let first = time(2000, 0, 0, 20);
    let last = time(2000, 6000, 3000, 30);
    let sheet = |turns, turn, total| AcpStats { turns, turn, total };
    assert_eq!(
        stats,
        [
            sheet(1, first, first),
            sheet(2, last, time(4000, 6000, 3000, 25))
        ]
    );
}

#[test]
fn the_hibernate_delay_fits_a_shorter_cache_and_the_variable_overrides_it() {
    let secs = |set: Option<&str>, cache| {
        hibernate_after(set.map(str::to_owned), cache).map(|d| d.as_secs())
    };
    assert_eq!(secs(None, None), Some(600));
    assert_eq!(secs(None, Some(3600)), Some(600));
    assert_eq!(secs(None, Some(300)), Some(300));
    assert_eq!(secs(Some("2"), Some(300)), Some(2));
    assert_eq!(secs(Some("900"), Some(300)), Some(900));
    assert_eq!(secs(Some("junk"), Some(300)), Some(600));
    assert_eq!(secs(Some("0"), Some(300)), None);
}

#[tokio::test(start_paused = true)]
async fn a_command_carries_its_exit_code_and_output_on_its_final_update_and_other_tools_carry_none()
{
    let call = |id: &str, kind: &str, status: &str, exit_code: Option<i32>| {
        hear(Heard::Tool(Tool {
            id: id.into(),
            title: Some(id.into()),
            kind: Some(kind.into()),
            status: Some(status.into()),
            locations: Vec::new(),
            raw_input: None,
            parent: None,
            exit_code,
            output: exit_code.map(|code| format!("{id} exits {code}\n").into()),
        }))
    };
    let turn = vec![
        call("ok", "execute", "in_progress", Some(0)),
        call("ok", "execute", "completed", Some(0)),
        call("bad", "execute", "failed", Some(2)),
        call("find", "search", "failed", Some(1)),
        end(10),
    ];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![turn], Provider::default(), false);
    let ended = lane
        .drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
        .await;
    assert_eq!(ended, Ok(false));
    let mut calls = Vec::new();
    while let Ok(out) = outs.try_recv() {
        if let Out::Emit(EventKind::ToolCall {
            id,
            status,
            exit_code,
            output,
            ..
        }) = out
        {
            let said = exit_code.map(|code| format!("{id} exits {code}"));
            assert_eq!(output.map(|o| o.text), said);
            calls.push((id, status, exit_code));
        }
    }
    let call = |id: &str, status: &str, code| (id.to_owned(), status.to_owned(), code);
    assert_eq!(
        calls,
        [
            call("ok", "in_progress", None),
            call("ok", "completed", Some(0)),
            call("bad", "failed", Some(2)),
            call("find", "failed", None),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn cancel_timeout_bounds_a_stalled_tool_and_retains_partial_text() {
    let steps = vec![
        text("partial"),
        tool("pending"),
        Step::Type(Input::Cancel),
        Step::Wait(2),
        Step::Type(Input::Prompt("next".into())),
        Step::Wait(60),
    ];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![steps], Provider::default(), false);
    let before = shed_core::clock::tokio_now();
    assert_eq!(
        lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
            .await,
        Ok(true)
    );
    assert_eq!(before.elapsed(), Duration::from_secs(5));
    assert!(lane.asleep(&mut inputs).await.is_break());
    assert!(matches!(inputs.try_recv(), Ok(Input::Prompt(next)) if next == "next"));
    assert_eq!(lane.turns, 0);
    assert!(lane.open.is_empty());
    assert_eq!(lane.last.0, "done");
    let emitted: Vec<_> = std::iter::from_fn(|| outs.try_recv().ok()).collect();
    assert!(emitted.iter().any(|out| matches!(
        out,
        Out::Emit(EventKind::ToolCall { id, status, .. }) if id == "call-1" && status == "failed"
    )));
    assert!(emitted.iter().any(|out| matches!(
        out,
        Out::Emit(EventKind::Reply { text, stop_reason })
            if text == "partial" && stop_reason == "cancelled"
    )));
}

#[tokio::test(start_paused = true)]
async fn a_prompt_sent_as_a_turn_ends_leaves_that_turn_its_reply() {
    let first = vec![text("one"), Step::Type(Input::Prompt("next".into()))];
    let second = vec![end(1), text("two"), end(1)];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![first, second], Provider::default(), false);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(false));
    let replies: Vec<_> = std::iter::from_fn(|| outs.try_recv().ok())
        .filter_map(|out| match out {
            Out::Emit(EventKind::Reply { text, .. }) => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(replies, ["one", "two"]);
}

#[tokio::test(start_paused = true)]
async fn resumable_cancel_timeout_recovers_on_the_next_prompt_and_ignores_extra_cancel() {
    let stalled = vec![
        text("before"),
        tool("pending"),
        Step::Type(Input::Cancel),
        Step::Wait(1),
        Step::Type(Input::Cancel),
        Step::Type(Input::Prompt("second".into())),
        Step::Wait(60),
    ];
    let recovered = vec![text("after"), end(5)];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("first", vec![stalled, recovered], Provider::default(), true);
    let before = shed_core::clock::tokio_now();
    assert_eq!(
        lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
            .await,
        Ok(true)
    );
    assert_eq!(before.elapsed(), Duration::from_secs(5));
    let ControlFlow::Continue(deliver) = lane.asleep(&mut inputs).await else {
        panic!("the lane goes on");
    };
    assert!(matches!(&deliver, Some(Input::Prompt(text)) if text == "second"));
    driver.steps.clear();
    driver.at = None;
    let resume = Start {
        session: lane.shown.id.clone(),
        resumed: true,
        deliver,
    };
    assert_eq!(
        lane.drive(&mut driver, &mut inputs, Path::new("/"), resume)
            .await,
        Ok(false)
    );
    let replies: Vec<_> = std::iter::from_fn(|| outs.try_recv().ok())
        .filter_map(|out| match out {
            Out::Emit(EventKind::Reply { text, stop_reason }) => Some((text, stop_reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        replies,
        [
            ("before".to_owned(), "cancelled".to_owned()),
            ("after".to_owned(), "end_turn".to_owned()),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn limit_hit_error_emits_rate_limited_reply_and_state() {
    let turn = vec![
        text("half"),
        hear(Heard::TurnEnd {
            stop: "error".into(),
            error: Some(
                "usage limit reached, try again at Dec 23 at 8am (UTC+7)"
                    .to_owned()
                    .into(),
            ),
            tokens: None,
            meta: None,
        }),
    ];
    let rules = Provider {
        limit: vec!["usage limit".into()],
        resets: vec!["try again at ".into()],
        ..Provider::default()
    };
    let (mut lane, mut driver, mut inputs, mut outs) = harness("go", vec![turn], rules, false);
    assert_eq!(
        lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
            .await,
        Ok(false)
    );
    let emitted: Vec<_> = std::iter::from_fn(|| outs.try_recv().ok()).collect();
    assert!(emitted.iter().any(|out| matches!(
        out,
        Out::Emit(EventKind::Reply { text, stop_reason })
            if text == "half" && stop_reason == "rate_limited"
    )));
    assert!(emitted.iter().any(|out| matches!(
        out,
        Out::State(report)
            if report.state == "rate-limited"
                && report.note.as_deref() == Some("Dec 23 at 8am (UTC+7)")
    )));
}

#[derive(serde::Deserialize)]
struct IdleSeed {
    idle: u64,
    turn: Vec<IdleTurn>,
}

#[derive(serde::Deserialize)]
struct IdleTurn {
    name: String,
    steps: Vec<IdleStep>,
    ends_at: Option<u64>,
}

#[derive(serde::Deserialize)]
struct IdleStep {
    after: u64,
    does: String,
}

#[tokio::test(start_paused = true)]
async fn bug_90_any_traffic_restarts_the_idle_window_and_only_silence_ends_a_turn() {
    let seed: IdleSeed =
        toml::from_str(include_str!("../../shed-server/tests/seeds/bug-90.toml")).expect("seed");
    if shed_host::config::var("SHED_TURN_IDLE_TIMEOUT").is_none() {
        assert_eq!(turn_idle_timeout(), Duration::from_secs(seed.idle));
    }
    for turn in seed.turn {
        let mut steps = Vec::new();
        for step in turn.steps {
            steps.push(Step::Wait(step.after));
            steps.push(Step::Stir);
            match step.does.as_str() {
                "text" => steps.push(text("still here")),
                "stderr" => {}
                "tool_open" => steps.push(tool("in_progress")),
                "tool_done" => steps.push(tool("completed")),
                other => panic!("no step {other}"),
            }
        }
        if turn.ends_at.is_some() {
            steps.push(Step::Wait(1_000_000));
        }
        steps.push(end(1));
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("go", vec![steps], Provider::default(), false);
        lane.idle = Duration::from_secs(seed.idle);
        let started = shed_core::clock::tokio_now();
        let failed = async {
            while let Some(out) = outs.recv().await {
                if let Out::State(r) = out
                    && r.state == "error"
                {
                    return Some((started.elapsed().as_secs(), r.note));
                }
            }
            None
        };
        let drive = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
        let got = tokio::select! {
            biased;
            got = failed => got,
            done = drive => {
                assert_eq!(done, Ok(false), "{}", turn.name);
                None
            }
        };
        let want = turn.ends_at.map(|at| (at, Some("no response".to_owned())));
        assert_eq!(got, want, "{}", turn.name);
    }
}

#[tokio::test]
async fn a_raw_input_shows_up_to_4096_bytes_of_json() {
    let (mut lane, _driver, _inputs, mut outs) = harness("go", vec![], Provider::default(), false);
    for (bytes, shown) in [(2, true), (4096, true), (4097, false)] {
        let input = json!("x".repeat(bytes - 2));
        lane.tool(Tool {
            id: "call-1".into(),
            title: None,
            kind: None,
            status: None,
            locations: Vec::new(),
            raw_input: Some(input.clone()),
            parent: None,
            exit_code: None,
            output: None,
        });
        let Ok(Out::Emit(EventKind::ToolCall { raw_input, .. })) = outs.try_recv() else {
            panic!("no tool call at {bytes}");
        };
        assert_eq!(raw_input, shown.then_some(input), "{bytes} bytes");
    }
}

#[test]
fn a_change_of_the_processes_left_running_is_told_once_even_under_the_same_note() {
    let (mut lane, _, _, mut outs) = harness("go", Vec::new(), Provider::default(), false);
    let child = |pid, ppid, elapsed_s, command: &str| ChildProc {
        pid,
        ppid,
        elapsed_s,
        command: command.into(),
    };
    let helper = |age| child(20, 10, age, "helper --watch");
    let mut told = |children: Vec<ChildProc>| {
        (lane.ended, lane.children) = (Some("end_turn".into()), children);
        lane.settle();
        let mut reports = std::iter::from_fn(|| outs.try_recv().ok()).filter_map(|o| match o {
            Out::State(r) => Some((r.state, r.note.unwrap_or_default(), r.children)),
            _ => None,
        });
        let report = reports.next();
        assert!(reports.next().is_none(), "told twice");
        report
    };
    let running = |note: &str, children: &[ChildProc]| {
        Some(("running".to_owned(), note.to_owned(), children.to_vec()))
    };
    let alone = vec![helper(0)];
    assert_eq!(
        told(alone.clone()),
        running("running: helper --watch (0m)", &alone)
    );
    assert_eq!(told(vec![helper(5)]), None, "only older");
    let both = vec![helper(10), child(30, 10, 0, "make test")];
    let note = "running: helper --watch (0m) +1 more";
    assert_eq!(told(both.clone()), running(note, &both));
    let next = vec![helper(15), child(31, 10, 0, "make lint")];
    assert_eq!(told(next.clone()), running(note, &next), "the same note");
    let below = vec![next[0].clone(), next[1].clone(), child(32, 31, 0, "cc")];
    assert_eq!(told(below), None, "one below them can wait for the minute");
    let done = Some(("done".to_owned(), "end_turn".to_owned(), Vec::new()));
    assert_eq!(told(Vec::new()), done);
}

#[test]
fn a_lane_that_ends_by_itself_names_a_kept_ref_only_when_its_commits_did_not_land() {
    let kept = "cloud sync: kept at refs/shed-cloud/abc";
    let lost = "cloud: vm had uncommitted changes, which are lost";
    let gone = "cloud: vm vanished";
    let end = |ran: Result<i32, Error>, told: Option<&str>, landed| {
        let (mut lane, _, _, mut outs) = harness("", Vec::new(), Provider::default(), false);
        let told = told.map(str::to_owned);
        let ran = lane.closed(ran, Closed { told, landed });
        drop(lane);
        let (mut still, mut said) = (Some(kept), None);
        while let Ok(out) = outs.try_recv() {
            match out {
                Out::Kept(None) => still = None,
                Out::State(r) => said = with_kept(r.note, still),
                _ => {}
            }
        }
        ran.map_or_else(|e| Some(still_kept(e, still).to_string()), |_| said)
    };
    let died = || Err(Error::Acp("it died".to_owned()));
    let unauthed = || Err(Error::Auth("login gone".to_owned()));
    let noted = format!("auth: login gone; {gone}; {kept}");
    assert_eq!(end(unauthed(), Some(gone), false), Some(noted));
    let both = |a: &str, b: &str| Some(format!("{a}; {b}"));
    assert_eq!(end(Ok(0), Some(lost), true).as_deref(), Some(lost));
    assert_eq!(end(Ok(0), Some(gone), false), both(gone, kept));
    assert_eq!(end(Ok(0), None, true), None);
    let failed = |told, landed| {
        let said = end(died(), told, landed).expect("an error");
        said.trim_start_matches("acp: ").to_owned()
    };
    assert_eq!(failed(None, true), "it died");
    assert_eq!(Some(failed(Some(lost), true)), both("it died", lost));
    let gone_and_kept = format!("{gone}; {kept}");
    assert_eq!(
        Some(failed(Some(gone), false)),
        both("it died", &gone_and_kept)
    );
    let refused = "cloud: kept at refs/shed-cloud/def";
    assert_eq!(Some(failed(Some(refused), false)), both("it died", refused));
}

#[tokio::test(start_paused = true)]
async fn a_model_that_answered_is_told_once_until_another_one_answers() {
    let by = |model: &str| hear(Heard::Answered(model.to_owned()));
    let turn = ["", "a-1", "a-1", "b-2", "itself", "b-2", "a-1"].map(by);
    let rules = Provider {
        model_used: Some(shed_proto::ModelUsed {
            ignore: vec!["itself".into()],
            ..shed_proto::ModelUsed::default()
        }),
        ..Provider::default()
    };
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("one", vec![turn.into()], rules, false);
    let ended = lane
        .drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
        .await;
    assert_eq!(ended, Ok(false));
    let mut told = Vec::new();
    while let Ok(out) = outs.try_recv() {
        if let Out::Emit(EventKind::Session(s)) = out {
            assert_eq!(s.model, None);
            told.extend(s.model_used);
        }
    }
    assert_eq!(told, ["a-1", "b-2", "a-1"]);
}

fn form() -> Step {
    hear(Heard::Question(shed_proto::Question {
        id: "q1".into(),
        message: "Which one?".into(),
        ..shed_proto::Question::default()
    }))
}

fn state(state: &str, note: Option<&str>) -> (String, Option<String>) {
    (state.to_owned(), note.map(str::to_owned))
}

fn states(outs: &mut UnboundedReceiver<Out>) -> Vec<(String, Option<String>)> {
    let mut states = Vec::new();
    while let Ok(out) = outs.try_recv() {
        if let Out::State(r) = out {
            states.push((r.state, r.note));
        }
    }
    states
}

#[tokio::test(start_paused = true)]
async fn a_restart_or_a_switch_under_an_open_form_or_approval_leaves_no_state_that_waits() {
    let ask = || {
        hear(Heard::Ask(Ask {
            id: "a1".into(),
            title: Some("rm notes".into()),
            tool_call: "t".into(),
            options: Vec::new(),
            call: None,
            parent: None,
        }))
    };
    let restart = || Input::Set {
        to: Setting::default(),
        restart: true,
    };
    let account = || Input::Account("b".into());
    let (working, asked) = (
        || state("working", None),
        state("waiting-approval", Some("rm notes")),
    );
    let blocked = || state("blocked", Some("Which one?"));
    let done = || state("done", Some("end_turn"));
    let failed = |was: &str| state(was, Some("no copy"));
    for (waits, input, want) in [
        (
            vec![end(1), form()],
            restart(),
            vec![working(), done(), blocked(), done(), failed("done")],
        ),
        (
            vec![end(1), form()],
            account(),
            vec![working(), done(), blocked(), done(), failed("done")],
        ),
        (
            vec![form()],
            account(),
            vec![working(), blocked(), working(), failed("error")],
        ),
        (
            vec![ask(), form()],
            account(),
            vec![
                working(),
                asked.clone(),
                blocked(),
                working(),
                failed("error"),
            ],
        ),
        (
            vec![ask()],
            account(),
            vec![working(), asked, working(), failed("error")],
        ),
    ] {
        let mut steps = waits;
        steps.extend([Step::Type(input), Step::Wait(1)]);
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("one", vec![steps], Provider::default(), true);
        let ended = lane
            .drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
            .await;
        assert_eq!(ended, Ok(true));
        assert!(!lane.waiting(), "nothing asks once its agent is gone");
        lane.stayed("no copy");
        assert_eq!(states(&mut outs), want);
    }
}

#[tokio::test(start_paused = true)]
async fn a_prompt_or_a_limit_under_an_open_form_leaves_the_lane_blocked_until_it_closes() {
    let first = vec![form(), Step::Type(Input::Prompt("two".into()))];
    let second = vec![
        hear(Heard::Limit(None)),
        Step::Wait(1),
        hear(Heard::Withdrawn("q1".into())),
    ];
    let turns = vec![first, second];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("one", turns, Provider::default(), false);
    let ended = lane
        .drive(&mut driver, &mut inputs, Path::new("/"), Start::default())
        .await;
    assert_eq!(ended, Ok(false));
    let states = states(&mut outs);
    let blocked = || state("blocked", Some("Which one?"));
    let want = [
        state("working", None),
        blocked(),
        blocked(),
        blocked(),
        state("working", None),
    ];
    assert_eq!(states, want);
}

fn steer(text: &str) -> Step {
    Step::Type(Input::Steer {
        text: text.into(),
        id: None,
    })
}

fn answer(n: u64, answer: steer::Steered) -> Step {
    let after_the_first_prompt = n + 1;
    hear(Heard::Steered(after_the_first_prompt, answer))
}

fn shown(outs: &mut UnboundedReceiver<Out>) -> Vec<String> {
    std::iter::from_fn(|| outs.try_recv().ok())
        .filter_map(|out| match out {
            Out::Emit(EventKind::Turn { prompt, .. }) => Some(format!("turn {prompt}")),
            Out::Emit(EventKind::Reply { text, stop_reason }) => {
                Some(format!("reply {text} ({stop_reason})"))
            }
            Out::Emit(EventKind::Steer {
                prompt,
                outcome,
                reason,
                ..
            }) => {
                let why = reason.map(|r| format!(": {r}")).unwrap_or_default();
                Some(format!("{outcome:?} {prompt}{why}"))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_turns_end_waits_for_the_answer_about_a_message_sent_into_it() {
    use steer::Steered::{Failed, Idle, Joined};
    let unsaid = "the turn ended and the agent did not say whether it took the message";
    let cases = [
        (
            vec![answer(0, Joined)],
            vec!["Joined m", "reply one (end_turn)"],
        ),
        (
            vec![answer(0, Idle)],
            vec![
                "reply one (end_turn)",
                "NewTurn m",
                "turn m",
                "reply two (end_turn)",
            ],
        ),
        (
            vec![answer(0, Failed("busy".into()))],
            vec!["Failed m: busy", "reply one (end_turn)"],
        ),
        (
            vec![Step::Wait(31), answer(0, Idle)],
            vec!["Failed m: LATE", "reply one (end_turn)"],
        ),
    ];
    for (answers, want) in cases {
        let more = want.contains(&"turn m");
        let mut first = vec![text("one"), steer("m"), Step::Wait(1), end(1)];
        first.extend(answers);
        let mut turns = vec![first];
        turns.extend(more.then(|| vec![text("two"), end(1)]));
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("go", turns, Provider::default(), false);
        let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
        assert_eq!(drove.await, Ok(false));
        let want = want.iter().map(|w| w.replace("LATE", unsaid));
        let want: Vec<_> = std::iter::once("turn go".to_owned()).chain(want).collect();
        assert_eq!(shown(&mut outs), want);
        assert_eq!(lane.turns, 0);
    }
}

#[tokio::test(start_paused = true)]
async fn no_steered_message_is_left_without_an_outcome_when_the_agent_stops() {
    let stopped = "the agent stopped before it said whether it took the message";
    let gone = vec![text("one"), steer("m"), Step::Wait(1)];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![gone], Provider::default(), false);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(false));
    let failed = format!("Failed m: {stopped}");
    assert_eq!(shown(&mut outs), ["turn go".to_owned(), failed.clone()]);

    let stalled = vec![
        text("one"),
        steer("m"),
        Step::Type(Input::Cancel),
        Step::Wait(60),
    ];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![stalled], Provider::default(), true);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(true));
    let cancelled = "reply one (cancelled)".to_owned();
    assert_eq!(shown(&mut outs), ["turn go".to_owned(), cancelled, failed]);
}

#[tokio::test(start_paused = true)]
async fn a_message_sent_into_a_turn_the_watchdog_ends_fails_there_and_not_in_the_next_turn() {
    let silent = vec![
        text("one"),
        steer("m"),
        Step::Wait(3601),
        Step::Type(Input::Prompt("next".into())),
    ];
    let next = vec![
        answer(0, steer::Steered::Joined),
        text("two"),
        end(1),
        Step::Wait(1),
    ];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![silent, next], Provider::default(), false);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(false));
    let mut told = Vec::new();
    let mut said = Vec::new();
    while let Ok(out) = outs.try_recv() {
        match out {
            Out::State(r) => told.push(r.state),
            Out::Emit(EventKind::Steer {
                outcome, reason, ..
            }) => {
                told.push(format!("{outcome:?}"));
                said.extend(reason);
            }
            Out::Emit(EventKind::Turn { prompt, .. }) => told.push(format!("turn {prompt}")),
            _ => {}
        }
    }
    let want = [
        "turn go",
        "working",
        "Failed",
        "error",
        "turn next",
        "working",
        "done",
    ];
    assert_eq!(told, want);
    let why = "the turn failed before the agent said whether it took the message";
    assert_eq!(said, [why]);
}

async fn resumed(lane: &mut Lane, driver: &mut Scripted, inputs: &mut UnboundedReceiver<Input>) {
    (driver.steps, driver.at) = (VecDeque::new(), None);
    let resume = Start {
        session: "s".into(),
        resumed: true,
        deliver: None,
    };
    let drove = lane.drive(driver, inputs, Path::new("/"), resume);
    assert_eq!(drove.await, Ok(false));
}

#[tokio::test(start_paused = true)]
async fn messages_no_turn_could_take_wait_out_a_cancel_and_the_agents_restart_in_order() {
    use steer::Steered::Idle;
    let stalled = vec![
        text("one"),
        steer("a"),
        steer("b"),
        steer("c"),
        Step::Type(Input::Cancel),
        Step::Wait(1),
        answer(0, Idle),
        answer(2, Idle),
        answer(1, Idle),
        Step::Wait(60),
    ];
    let again = vec![text("two"), end(1), text("three"), end(1), end(1)];
    let turns = vec![stalled, Vec::new(), Vec::new(), again];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", turns, Provider::default(), true);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(true));
    let woken = lane.asleep(&mut inputs).await;
    assert!(matches!(woken, ControlFlow::Continue(None)));
    resumed(&mut lane, &mut driver, &mut inputs).await;
    let want = [
        "turn go",
        "reply one (cancelled)",
        "NewTurn a",
        "turn a",
        "NewTurn b",
        "turn b",
        "NewTurn c",
        "turn c",
        "reply two (end_turn)",
        "reply three (end_turn)",
        "reply  (end_turn)",
    ];
    assert_eq!(shown(&mut outs), want);

    let (mut lane, mut driver, _inputs, mut outs) =
        harness("go", Vec::new(), Provider::default(), true);
    lane.steer("m".into(), None, &mut driver);
    drop(lane);
    let unsent = "Failed m: the agent ended before the message was sent";
    assert_eq!(shown(&mut outs), [unsent]);
}

#[tokio::test(start_paused = true)]
async fn a_message_the_agent_refuses_as_a_prompt_is_told_failed_once_and_starts_no_turn() {
    let closed = "the agent's stdin is closed";
    for typed in [Step::Type(Input::Prompt("m".into())), steer("m")] {
        let turns = vec![vec![
            text("one"),
            end(1),
            Step::Wait(1),
            typed,
            Step::Wait(1),
        ]];
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("go", turns, Provider::default(), false);
        let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
        assert_eq!(drove.await, Err(closed.to_owned().into()));
        drop(lane);
        let failed = format!("Failed m: {closed}");
        let want = ["turn go", "reply one (end_turn)", &failed];
        assert_eq!(shown(&mut outs), want);
    }
}

#[tokio::test(start_paused = true)]
async fn a_message_that_wakes_a_lane_whose_agent_never_starts_again_is_told_failed_once() {
    let (text, id) = ("m".to_owned(), None);
    for input in [Input::Prompt("m".into()), Input::Steer { text, id }] {
        let (typed, mut inputs) = unbounded_channel();
        let (out, mut outs) = unbounded_channel();
        let mut lane = Lane::new(out, Policy::Ask, Provider::default(), Duration::MAX);
        typed.send(input).expect("open");
        let never = |_: &mut Lane, _: &Switch| Err("no switch".to_owned());
        let woken = lane.between(&mut inputs, false, never).await;
        assert!(matches!(woken, ControlFlow::Continue(None)));
        lane.unread(&mut inputs);
        drop(lane);
        let failed = "Failed m: the agent ended before the message was sent";
        assert_eq!(shown(&mut outs), [failed]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_message_the_agent_hands_back_goes_before_one_that_waited_for_the_restart() {
    let restart = Input::Set {
        to: Setting::default(),
        restart: true,
    };
    let first = vec![
        text("one"),
        steer("a"),
        Step::Type(restart),
        steer("b"),
        Step::Wait(1),
        answer(0, steer::Steered::Idle),
        end(1),
    ];
    let again = vec![text("two"), end(1), text("three"), end(1)];
    let turns = vec![first, Vec::new(), again];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", turns, Provider::default(), true);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(true));
    assert!(lane.relaunch.take().is_some());
    lane.restart = false;
    resumed(&mut lane, &mut driver, &mut inputs).await;
    let want = [
        "turn go",
        "reply one (end_turn)",
        "NewTurn a",
        "turn a",
        "NewTurn b",
        "turn b",
        "reply two (end_turn)",
        "reply three (end_turn)",
    ];
    assert_eq!(shown(&mut outs), want);
}

const LOOK: Duration = Duration::from_mins(3);

fn refused() -> Step {
    hear(Heard::TurnEnd {
        stop: "error".into(),
        error: Some("API Error: Connection refused".to_owned().into()),
        tokens: None,
        meta: None,
    })
}

#[tokio::test(start_paused = true)]
async fn a_failed_connection_waits_for_a_look_begun_after_it_and_then_ends_as_the_agent_said() {
    for (answers, after) in [(true, 100), (false, LOOK.as_secs())] {
        let (way, looks) = cloud::fake::Looks::way(LOOK);
        let steps = vec![refused(), Step::Wait(after + 1)];
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("go", vec![steps], Provider::default(), false);
        lane.way = way::Watched::on(way);
        let before = shed_core::clock::tokio_now();
        tokio::time::advance(Duration::from_secs(1)).await;
        let asked = shed_core::clock::tokio_now();
        let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
        let look = async {
            shed_core::clock::rest(Duration::from_secs(50)).await;
            looks.worked(before);
            shed_core::clock::rest(Duration::from_secs(50)).await;
            if answers {
                looks.worked(asked);
            }
        };
        let ended = async {
            loop {
                match outs.recv().await {
                    Some(Out::State(r)) if r.state != "working" => return (r, asked.elapsed()),
                    Some(Out::Say(said)) if said.contains("could not find out") => {
                        assert!(!answers, "{said}");
                    }
                    Some(_) => {}
                    None => panic!("the turn did not end"),
                }
            }
        };
        let (_, (), (last, took)) = tokio::join!(drove, look, ended);
        assert_eq!(last.state, "error");
        assert_eq!(last.note.as_deref(), Some("API Error: Connection refused"));
        assert_eq!(took, Duration::from_secs(after));
    }
}

#[tokio::test(start_paused = true)]
async fn a_look_that_finds_the_way_broken_says_so_and_the_turn_goes_on_once_it_is_back() {
    let (way, looks) = cloud::fake::Looks::way(LOOK);
    let first = vec![tool("pending"), refused()];
    let turns = vec![first, vec![text("there"), end(1), Step::Wait(1)]];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", turns, Provider::default(), false);
    lane.way = way::Watched::on(way);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    let look = async {
        shed_core::clock::rest(Duration::from_mins(1)).await;
        looks.broke();
        shed_core::clock::rest(Duration::from_mins(1)).await;
        looks.worked(shed_core::clock::tokio_now());
    };
    let (drove, ()) = tokio::join!(drove, look);
    assert_eq!(drove, Ok(false));
    let broke = Some("the way to the model broke; shed opens it again");
    let want = [
        state("working", None),
        state("running", Some("Write notes.txt")),
        state("working", broke),
        state("working", None),
        state("done", Some("end_turn")),
    ];
    assert_eq!(states(&mut outs), want);
}

#[tokio::test(start_paused = true)]
async fn a_turn_that_waits_for_a_look_at_the_tunnel_can_be_cancelled() {
    let (way, _looks) = cloud::fake::Looks::way(LOOK);
    let steps = vec![
        refused(),
        Step::Wait(5),
        Step::Type(Input::Cancel),
        Step::Wait(1),
    ];
    let (mut lane, mut driver, mut inputs, mut outs) =
        harness("go", vec![steps], Provider::default(), false);
    lane.way = way::Watched::on(way);
    let before = shed_core::clock::tokio_now();
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    assert_eq!(drove.await, Ok(false));
    assert_eq!(before.elapsed(), Duration::from_secs(6));
    let want = [state("working", None), state("done", Some("cancelled"))];
    assert_eq!(states(&mut outs), want);
}

#[tokio::test(start_paused = true)]
async fn a_cancel_that_the_agents_failed_connection_overtakes_still_ends_the_turn_as_cancelled() {
    for broken in [false, true] {
        let (way, looks) = cloud::fake::Looks::way(LOOK);
        let steps = vec![
            Step::Type(Input::Cancel),
            Step::Wait(1),
            refused(),
            Step::Wait(1),
        ];
        let (mut lane, mut driver, mut inputs, mut outs) =
            harness("go", vec![steps], Provider::default(), false);
        lane.way = way::Watched::on(way);
        if broken {
            looks.broke();
        }
        let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
        assert_eq!(drove.await, Ok(false), "the agent needs no restart");
        let last = states(&mut outs).pop();
        assert_eq!(last, Some(state("done", Some("cancelled"))));
    }
}

async fn on_way(
    turns: Vec<Vec<Step>>,
    act: impl AsyncFnOnce(cloud::fake::Looks),
) -> UnboundedReceiver<Out> {
    let (way, looks) = cloud::fake::Looks::way(LOOK);
    let (mut lane, mut driver, mut inputs, outs) = harness("go", turns, Provider::default(), false);
    lane.way = way::Watched::on(way);
    let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), Start::default());
    let (drove, ()) = tokio::join!(drove, act(looks));
    assert_eq!(drove, Ok(false));
    outs
}

#[tokio::test(start_paused = true)]
async fn a_prompt_sent_while_a_turn_waits_for_the_tunnel_starts_once_that_turn_is_resolved() {
    const SAID: &str = "one.API Error: Connection refused";
    let next = || Step::Type(Input::Prompt("next".into()));
    let secs = Duration::from_secs;
    let two = || vec![text("two"), end(1), Step::Wait(1)];
    let works = async |looks: cloud::fake::Looks| {
        shed_core::clock::rest(secs(5)).await;
        looks.worked(shed_core::clock::tokio_now());
        shed_core::clock::rest(secs(5)).await;
    };

    let replied = vec![text(SAID), end(1), Step::Wait(1), next(), Step::Wait(60)];
    let mut outs = on_way(vec![replied, two()], works).await;
    let said = format!("reply {SAID} (end_turn)");
    let want = ["turn go", &said, "turn next", "reply two (end_turn)"];
    assert_eq!(
        shown(&mut outs),
        want,
        "a look is pending, and finds no break"
    );

    let failed = vec![text("one"), refused(), next(), Step::Wait(60)];
    let mut outs = on_way(vec![failed, two()], works).await;
    let refusal = state("error", Some("API Error: Connection refused"));
    let working = || state("working", None);
    let done = state("done", Some("end_turn"));
    assert_eq!(states(&mut outs), [working(), refusal, working(), done]);

    let breaks = async |looks: cloud::fake::Looks| {
        looks.broke();
        works(looks).await;
    };
    for sent in [next(), steer("next")] {
        let joins = matches!(sent, Step::Type(Input::Steer { .. }));
        let first = vec![text("one"), refused(), Step::Wait(1), sent, Step::Wait(60)];
        let rest = vec![text("rest"), end(1), text("two"), end(1), Step::Wait(1)];
        let mut outs = on_way(vec![first, Vec::new(), rest], breaks).await;
        let mut want = vec!["turn go", "turn next"];
        want.extend(["reply rest (end_turn)", "reply two (end_turn)"]);
        if joins {
            want.insert(1, "NewTurn next");
        }
        assert_eq!(shown(&mut outs), want, "the break is known");
    }

    for broken in [false, true] {
        let cancel = Step::Type(Input::Cancel);
        let first = vec![text("one"), refused(), Step::Wait(1), next(), cancel];
        let cancelled = async |looks: cloud::fake::Looks| {
            if broken {
                looks.broke();
            }
            shed_core::clock::rest(secs(5)).await;
        };
        let mut outs = on_way(vec![first, two()], cancelled).await;
        let ended = "reply one (cancelled)";
        let want = ["turn go", ended, "turn next", "reply two (end_turn)"];
        assert_eq!(shown(&mut outs), want, "broken: {broken}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_error_at_the_end_of_a_reply_counts_however_the_agent_cuts_its_text() {
    let said = "I read the files.API Error: Connection refused";
    let breaks = async |looks: cloud::fake::Looks| {
        looks.broke();
        shed_core::clock::rest(Duration::from_secs(5)).await;
        looks.worked(shed_core::clock::tokio_now());
        shed_core::clock::rest(Duration::from_secs(5)).await;
    };
    let one_by_one: Vec<_> = said.split_inclusive(|_| true).collect();
    let halves = (0..said.len()).map(|at| Vec::from(<[&str; 2]>::from(said.split_at(at))));
    for cut in halves.chain([one_by_one]) {
        let mut first: Vec<_> = cut.iter().map(|part| text(part)).collect();
        first.push(end(1));
        let turns = vec![first, vec![text("on"), end(1), Step::Wait(1)]];
        let mut outs = on_way(turns, breaks).await;
        let want = ["turn go", "reply on (end_turn)"];
        assert_eq!(shown(&mut outs), want, "{cut:?}");
    }
    let called = vec![
        text("Let me look"),
        tool("completed"),
        text("API Error: Conn"),
        text("ection refused"),
        end(1),
    ];
    let turns = vec![called, vec![text("on"), end(1), Step::Wait(1)]];
    let mut outs = on_way(turns, breaks).await;
    assert_eq!(shown(&mut outs), ["turn go", "reply on (end_turn)"]);
}

#[tokio::test(start_paused = true)]
async fn what_the_ended_prompt_sends_late_does_not_outlive_the_wait_for_the_tunnel() {
    let late = |mut steps: Vec<Step>| {
        let ask = hear(Heard::Ask(Ask {
            id: "a1".into(),
            title: Some("rm notes".into()),
            tool_call: "t".into(),
            options: Vec::new(),
            call: None,
            parent: None,
        }));
        steps.extend([ask, Step::Wait(60)]);
        steps
    };
    let secs = Duration::from_secs;
    let done = Some(state("done", Some("end_turn")));

    let turns = vec![
        late(vec![refused(), Step::Wait(1), tool("pending")]),
        vec![text("two"), end(1), Step::Wait(1)],
    ];
    let outs = on_way(turns, async |looks| {
        looks.broke();
        shed_core::clock::rest(secs(5)).await;
        looks.worked(shed_core::clock::tokio_now());
    });
    assert_eq!(states(&mut outs.await).pop(), done, "the turn goes on");

    let turns = vec![late(vec![
        text("API Error: Connection refused"),
        end(1),
        Step::Wait(1),
    ])];
    let outs = on_way(turns, async |looks| {
        shed_core::clock::rest(secs(5)).await;
        looks.worked(shed_core::clock::tokio_now());
    });
    assert_eq!(states(&mut outs.await).pop(), done, "the turn ends as said");
}
