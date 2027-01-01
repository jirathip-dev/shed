use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead as _, BufReader, Write as _};
use std::ops::ControlFlow;
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::sync::Mutex;

use proptest::collection::vec;
use proptest::prelude::*;
use serde_json::{Map, Value, json};
use shed_proto::flow::Flow;
use shed_proto::flow::account::State;
use shed_proto::{Account, AnswerAction, Capabilities, Question, SteerOutcome};
use tokio::sync::Notify;
use tokio::sync::mpsc::unbounded_channel;

use super::steer::Steered;
use super::*;

const NAMES: [&str; 2] = ["a", "b"];

#[derive(Debug, Clone)]
enum Op {
    Prompt,
    Steer,
    Cancel,
    Reply(bool),
    Account(usize),
    Restart,
    Text,
    End,
    Limit,
    Fail,
    Say(u8),
    Ask,
    Withdraw,
    Wait(u64),
    Die,
    Ready(Option<usize>),
    Blocked(bool),
    Refuse,
    Unstartable,
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let one = prop_oneof![
        6 => Just(Op::Prompt),
        6 => Just(Op::Steer),
        2 => Just(Op::Cancel),
        1 => any::<bool>().prop_map(Op::Reply),
        2 => (0..NAMES.len()).prop_map(Op::Account),
        1 => Just(Op::Restart),
        1 => Just(Op::Text),
        6 => Just(Op::End),
        4 => Just(Op::Limit),
        1 => Just(Op::Fail),
        5 => (0_u8..3).prop_map(Op::Say),
        2 => Just(Op::Ask),
        1 => Just(Op::Withdraw),
        3 => (1_u64..90).prop_map(Op::Wait),
        1 => Just(Op::Die),
        3 => proptest::option::of(0..NAMES.len()).prop_map(Op::Ready),
        2 => any::<bool>().prop_map(Op::Blocked),
        1 => Just(Op::Refuse),
        1 => Just(Op::Unstartable),
    ];
    vec(one, 1..40)
}

#[derive(Default)]
struct Agent {
    prompts: usize,
    sent: VecDeque<u64>,
    asked: Option<String>,
    heard: VecDeque<Heard>,
    dead: bool,
    refuses: bool,
    unstartable: bool,
    got: Vec<String>,
    said: Notify,
}

type Shared = Rc<RefCell<Agent>>;

struct Played(Shared);

impl Played {
    fn say(agent: &Shared, heard: Heard) {
        let mut agent = agent.borrow_mut();
        agent.heard.push_back(heard);
        agent.said.notify_one();
    }

    fn end(agent: &Shared, error: Option<&str>) {
        let runs = agent.borrow().prompts > 0;
        if runs {
            agent.borrow_mut().prompts -= 1;
            let error = error.map(|e| e.to_owned().into());
            let (stop, tokens, meta) = ("end_turn".to_owned(), None, None);
            Self::say(
                agent,
                Heard::TurnEnd {
                    stop,
                    error,
                    tokens,
                    meta,
                },
            );
        }
    }
}

impl Driver for Played {
    const NAME: &'static str = "played";

    super::tests::takes_all!();

    async fn open(&mut self, _: &Path, _: &Start) -> Result<Opened, Failed> {
        let mut agent = self.0.borrow_mut();
        (agent.prompts, agent.asked) = (0, None);
        agent.sent.clear();
        agent.heard.clear();
        Ok(Opened {
            id: "s".into(),
            resumable: true,
            mcp: Vec::new(),
            session: Heard::Prompted,
            capabilities: Capabilities {
                steer: Some(true),
                ..Capabilities::default()
            },
            pid: None,
            stirred: Arc::default(),
        })
    }

    async fn heard(&mut self) -> Option<Heard> {
        std::future::poll_fn(|cx| {
            let mut agent = self.0.borrow_mut();
            if let Some(heard) = agent.heard.pop_front() {
                return std::task::Poll::Ready(Some(heard));
            }
            if agent.dead {
                return std::task::Poll::Ready(None);
            }
            let said = std::pin::pin!(agent.said.notified());
            if said.poll(cx).is_ready() {
                cx.waker().wake_by_ref();
            }
            std::task::Poll::Pending
        })
        .await
    }

    fn prompt(&mut self, text: &str, _: &[PathBuf]) -> Result<(), String> {
        let mut agent = self.0.borrow_mut();
        if agent.refuses {
            return Err("its connection is closed".to_owned());
        }
        agent.prompts += 1;
        agent.got.push(text.to_owned());
        Ok(())
    }

    fn steer(&mut self, n: u64, _: &str, _: &[PathBuf]) -> Result<(), String> {
        self.0.borrow_mut().sent.push_back(n);
        Ok(())
    }

    fn approve(&mut self, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn answer(&mut self, _: &str, _: AnswerAction, _: Map<String, Value>) -> Result<(), String> {
        self.0.borrow_mut().asked = None;
        Ok(())
    }

    fn forget(&mut self) {
        self.0.borrow_mut().prompts = 0;
    }
}

fn accounts(ready: Option<usize>) -> Vec<Account> {
    let account = |(at, name): (usize, &&str)| {
        let free = ready == Some(at);
        let state = if free {
            State::SignedIn
        } else {
            State::AtLimit
        };
        Account {
            provider: "fake".into(),
            name: (*name).into(),
            flow: Some(Flow {
                state,
                since: 0,
                row: String::new(),
                stuck: None,
            }),
            limited_until: (!free).then_some(1_500),
            ..Account::default()
        }
    };
    NAMES.iter().enumerate().map(account).collect()
}

fn serve(stream: UnixStream, ready: &Mutex<Option<usize>>) {
    let mut writer = stream.try_clone().expect("a second handle");
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        let asked: Value = serde_json::from_str(&line).expect("a request");
        let result = match asked["method"].as_str() {
            Some("hello") => asked["params"].clone(),
            _ => json!(accounts(*ready.lock().expect("ready"))),
        };
        let answer = json!({"jsonrpc": "2.0", "id": asked["id"], "result": result});
        if writeln!(writer, "{answer}").is_err() {
            return;
        }
    }
}

struct World {
    agent: Shared,
    typed: UnboundedSender<Input>,
    taken: BTreeMap<String, bool>,
    blocked: Rc<RefCell<bool>>,
    asked: usize,
}

impl World {
    fn message(&mut self, steer: bool) {
        let text = format!("m{}", self.taken.len());
        let input = if steer {
            let id = None;
            Input::Steer {
                text: text.clone(),
                id,
            }
        } else {
            Input::Prompt(text.clone())
        };
        if self.typed.send(input).is_ok() {
            self.taken.insert(text, steer);
        }
    }

    fn step(&mut self, op: &Op, ready: &Mutex<Option<usize>>) {
        let agent = Rc::clone(&self.agent);
        let runs = agent.borrow().prompts > 0;
        match op {
            Op::Prompt => self.message(false),
            Op::Steer => self.message(true),
            Op::Cancel => self.typed.send(Input::Cancel).unwrap_or_default(),
            Op::Reply(accept) => {
                let action = if *accept {
                    AnswerAction::Accept
                } else {
                    AnswerAction::Decline
                };
                let request = agent.borrow().asked.clone().unwrap_or_default();
                let content = Map::new();
                let input = Input::Answer {
                    request,
                    action,
                    content,
                };
                self.typed.send(input).unwrap_or_default();
            }
            Op::Account(to) => {
                let to = Input::Account(NAMES[*to].to_owned());
                self.typed.send(to).unwrap_or_default();
            }
            Op::Restart => {
                let (to, restart) = (Setting::default(), true);
                self.typed
                    .send(Input::Set { to, restart })
                    .unwrap_or_default();
            }
            Op::Text if runs => {
                let (text, parent) = ("words".to_owned(), None);
                Played::say(&agent, Heard::Text { text, parent });
            }
            Op::End => Played::end(&agent, None),
            Op::Limit => Played::end(&agent, Some("You've hit your limit")),
            Op::Fail => Played::end(&agent, Some("broken")),
            Op::Say(what) => {
                let n = agent.borrow_mut().sent.pop_front();
                if let Some(n) = n {
                    let said = match what {
                        0 => Steered::Joined,
                        1 => Steered::Idle,
                        _ => Steered::Failed("busy".to_owned()),
                    };
                    Played::say(&agent, Heard::Steered(n, said));
                }
            }
            Op::Ask if runs => {
                self.asked += 1;
                let id = format!("q{}", self.asked);
                agent.borrow_mut().asked = Some(id.clone());
                let question = Question {
                    id,
                    message: "Which?".to_owned(),
                    ..Question::default()
                };
                Played::say(&agent, Heard::Question(question));
            }
            Op::Withdraw => {
                let asked = agent.borrow_mut().asked.take();
                if let Some(id) = asked {
                    Played::say(&agent, Heard::Withdrawn(id));
                }
            }
            Op::Die => {
                agent.borrow_mut().dead = true;
                agent.borrow().said.notify_one();
            }
            Op::Refuse => agent.borrow_mut().refuses = true,
            Op::Unstartable => agent.borrow_mut().unstartable = true,
            Op::Ready(which) => *ready.lock().expect("ready") = *which,
            Op::Blocked(blocked) => *self.blocked.borrow_mut() = *blocked,
            Op::Text | Op::Ask | Op::Wait(_) => {}
        }
    }

    async fn play(mut self, ops: &[Op], ready: &Mutex<Option<usize>>) -> BTreeMap<String, bool> {
        for op in ops {
            self.step(op, ready);
            let secs = if let Op::Wait(secs) = op { *secs } else { 0 };
            tokio::time::sleep(Duration::from_millis(secs * 1_000 + 10)).await;
        }
        self.agent.borrow_mut().dead = true;
        self.agent.borrow().said.notify_one();
        self.taken
    }
}

async fn live(
    mut lane: Lane,
    agent: Shared,
    inputs: UnboundedReceiver<Input>,
    blocked: &RefCell<bool>,
) {
    let (mut inputs, mut start) = (inputs, Start::default());
    loop {
        let mut driver = Played(Rc::clone(&agent));
        let drove = lane.drive(&mut driver, &mut inputs, Path::new("/"), start);
        if drove.await != Ok(true) {
            break;
        }
        assert!(!lane.waiting(), "a question outlived its agent");
        agent.borrow_mut().prompts = 0;
        let relaunched = lane.relaunch.take().is_some();
        let go = |lane: &mut Lane, sw: &Switch| {
            if *blocked.borrow() {
                return Err("its folder is blocked".to_owned());
            }
            if let Some((on, _)) = &mut lane.auto {
                on.clone_from(&sw.to);
            }
            Ok(())
        };
        let ControlFlow::Continue(deliver) = lane.between(&mut inputs, relaunched, go).await else {
            break;
        };
        if agent.borrow().unstartable {
            break;
        }
        start = Start {
            session: "s".into(),
            resumed: true,
            deliver,
        };
    }
    lane.unread(&mut inputs);
}

struct Seen {
    turns: BTreeMap<String, usize>,
    steers: BTreeMap<String, Vec<SteerOutcome>>,
    asked: BTreeSet<String>,
    closed: Vec<String>,
}

fn seen(mut outs: UnboundedReceiver<Out>) -> Seen {
    let mut seen = Seen {
        turns: BTreeMap::new(),
        steers: BTreeMap::new(),
        asked: BTreeSet::new(),
        closed: Vec::new(),
    };
    while let Ok(out) = outs.try_recv() {
        match out {
            Out::Emit(EventKind::Turn { prompt, .. }) => {
                *seen.turns.entry(prompt).or_default() += 1;
            }
            Out::Emit(EventKind::Steer {
                prompt, outcome, ..
            }) => seen.steers.entry(prompt).or_default().push(outcome),
            Out::Emit(EventKind::Question(q)) => _ = seen.asked.insert(q.id),
            Out::Emit(EventKind::QuestionClosed { id, .. }) => seen.closed.push(id),
            _ => {}
        }
    }
    seen
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn prop_every_message_and_question_ends_once_in_any_order_of_turns_limits_and_moves(
        script in ops()
    ) {
        static READY: Mutex<Option<usize>> = Mutex::new(None);
        thread_local!(static SOCKET: PathBuf = {
            let socket = temp_dir("lane-world").join("s");
            let listener = UnixListener::bind(&socket).expect("bind");
            std::thread::spawn(move || {
                for stream in listener.incoming().map_while(Result::ok) {
                    serve(stream, &READY);
                }
            });
            socket
        });
        *READY.lock().expect("ready") = None;
        let record = "id = \"fake\"\nagent = \"fake\"\nlimit = [\"hit your limit\"]\n\
                      session_files = [\"{session}\"]\n";
        let rules: Provider = toml::from_str(record).expect("a record");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .expect("a runtime");
        let (agent, blocked) = (Shared::default(), Rc::new(RefCell::new(false)));
        let ((out, outs), (typed, inputs)) = (unbounded_channel(), unbounded_channel());
        let world = World {
            agent: Rc::clone(&agent),
            typed,
            taken: BTreeMap::new(),
            blocked: Rc::clone(&blocked),
            asked: 0,
        };
        let taken = runtime.block_on(async {
            let mut lane = Lane::new(out, Policy::Ask, rules, Duration::from_mins(1));
            lane.auto = Some(("a".to_owned(), SOCKET.with(Clone::clone)));
            lane.hibernate_set = Some("20".to_owned());
            let lives = live(lane, Rc::clone(&agent), inputs, &blocked);
            tokio::join!(lives, world.play(&script, &READY)).1
        });
        let seen = seen(outs);
        for (text, steer) in &taken {
            let turns = seen.turns.get(text).copied().unwrap_or_default();
            let told = seen.steers.get(text).cloned().unwrap_or_default();
            let got = agent.borrow().got.iter().filter(|t| *t == text).count();
            prop_assert_eq!(got, turns, "{}: a turn is a prompt the agent got", text);
            let fits = match told.as_slice() {
                [] => !steer && turns == 1,
                [SteerOutcome::NewTurn] => *steer && turns == 1,
                [SteerOutcome::Joined] => *steer && turns == 0,
                [SteerOutcome::Failed] => turns == 0,
                _ => false,
            };
            prop_assert!(fits, "{text}: {turns} turns, told {told:?}");
        }
        let mut closed = seen.closed;
        closed.sort();
        let asked: BTreeSet<String> = closed.iter().cloned().collect();
        prop_assert_eq!(closed.len(), asked.len(), "closed once");
        prop_assert_eq!(asked, seen.asked);
    }
}
