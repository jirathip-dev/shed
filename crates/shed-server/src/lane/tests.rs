use super::*;
use serde_json::json;
use shed_proto::{AcpStats, Capabilities, Quota};
use tokio::sync::mpsc::unbounded_channel;

enum Step {
    Wait(u64),
    Hear(Heard),
    Type(Input),
    Approved,
}

struct Scripted {
    typed: UnboundedSender<Input>,
    turns: VecDeque<Vec<Step>>,
    steps: VecDeque<Step>,
    at: Option<Instant>,
    approved: bool,
    resumable: bool,
}

impl Driver for Scripted {
    const NAME: &'static str = "scripted";

    async fn open(&mut self, _: &Path, _: &Start) -> Result<Opened, String> {
        Ok(Opened {
            id: "s".into(),
            resumable: self.resumable,
            mcp: Vec::new(),
            session: Heard::Prompted,
            capabilities: Capabilities::default(),
            pid: None,
            stirred: Arc::default(),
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
                Some(Step::Hear(heard)) => return Some(heard),
                Some(Step::Type(input)) => self.typed.send(input).expect("the lane reads"),
                Some(Step::Approved) if self.approved => {}
                Some(Step::Approved) => {
                    self.steps.push_front(Step::Approved);
                    std::future::pending::<()>().await;
                }
            }
        }
    }

    fn gone(&self) -> impl Future<Output = ()> + 'static {
        std::future::pending()
    }

    fn prompt(&mut self, _: &str, _: &[PathBuf]) -> Result<(), String> {
        self.steps = self.turns.pop_front().expect("a scripted turn").into();
        Ok(())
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

    fn approve(&mut self, _: &str, _: Option<&str>) -> Result<(), String> {
        self.approved = true;
        Ok(())
    }

    fn forget(&mut self) {}
}

fn end(output: u64) -> Step {
    let meta = json!({"t": {"i": 10, "r": 0, "w": 0, "o": output}});
    Step::Hear(Heard::TurnEnd {
        stop: "end_turn".into(),
        error: None,
        tokens: None,
        meta: meta.as_object().cloned(),
    })
}

fn tool(status: &str) -> Step {
    Step::Hear(Heard::Tool(Tool {
        id: "call-1".into(),
        title: Some("Write notes.txt".into()),
        kind: Some("edit".into()),
        status: Some(status.into()),
        locations: Vec::new(),
        raw_input: None,
        parent: None,
        exit_code: None,
    }))
}

fn text(text: &str) -> Step {
    Step::Hear(Heard::Text {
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
    };
    let (out, outs) = unbounded_channel();
    let lane = Lane::new(out, Policy::Ask, rules, Duration::from_hours(1));
    (lane, driver, inputs, outs)
}

#[tokio::test(start_paused = true)]
async fn a_scripted_session_counts_its_turns_and_splits_and_rates_their_time() {
    let ask = Step::Hear(Heard::Ask(Ask {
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
async fn a_command_carries_its_exit_code_on_its_final_update_and_other_tools_carry_none() {
    let call = |id: &str, kind: &str, status: &str, exit_code: Option<i32>| {
        Step::Hear(Heard::Tool(Tool {
            id: id.into(),
            title: Some(id.into()),
            kind: Some(kind.into()),
            status: Some(status.into()),
            locations: Vec::new(),
            raw_input: None,
            parent: None,
            exit_code,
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
            ..
        }) = out
        {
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
    assert!(lane.asleep(&mut inputs).await.is_none());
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
    let deliver = lane.asleep(&mut inputs).await;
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
        Step::Hear(Heard::TurnEnd {
            stop: "error".into(),
            error: Some("usage limit reached, try again at Dec 23 at 8am (UTC+7)".into()),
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
