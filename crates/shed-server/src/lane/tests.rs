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
}

impl Driver for Scripted {
    const NAME: &'static str = "scripted";

    async fn open(&mut self, _: &Path, _: &Start) -> Result<Opened, String> {
        Ok(Opened {
            id: "s".into(),
            resumable: false,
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

#[tokio::test(start_paused = true)]
async fn a_scripted_session_counts_its_turns_and_splits_and_rates_their_time() {
    let text = |t: &str| {
        Step::Hear(Heard::Text {
            text: t.into(),
            parent: None,
        })
    };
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
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("one".into())).expect("open");
    let mut driver = Scripted {
        typed,
        turns: VecDeque::from([one, two]),
        steps: VecDeque::new(),
        at: None,
        approved: false,
    };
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
    let (out, mut outs) = unbounded_channel();
    let mut lane = Lane::new(out, Policy::Ask, rules, Duration::from_hours(1));
    let start = Start::default();
    let ended = lane
        .drive(&mut driver, &mut inputs, Path::new("/"), start)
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
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("go".into())).expect("open");
    let mut driver = Scripted {
        typed,
        turns: VecDeque::from([turn]),
        steps: VecDeque::new(),
        at: None,
        approved: false,
    };
    let (out, mut outs) = unbounded_channel();
    let mut lane = Lane::new(
        out,
        Policy::Ask,
        Provider::default(),
        Duration::from_hours(1),
    );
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
