use crate::output::Tail;
use crate::steer::Steered;
use serde::Deserialize;
use serde_json::{Map, Value};
use shed_proto::{
    AcpUsage, AnswerAction, ApprovalOption, Capabilities, Input, Provider, Question, Tokens, Usage,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Heard {
    Session {
        model: Option<String>,
        models: Option<Vec<[String; 2]>>,
        commands: Option<Vec<[String; 3]>>,
    },
    Answered(String),
    Ready,
    Prompted,
    Text {
        text: String,
        #[serde(default)]
        parent: Option<String>,
    },
    Tool(Tool),
    Plan {
        entries: Vec<Value>,
        #[serde(default)]
        parent: Option<String>,
    },
    Mode(String),
    Modes {
        mode: String,
        modes: Vec<[String; 3]>,
    },
    Effort(String),
    Usage(Option<AcpUsage>),
    Quota(Usage),
    Limit(Option<String>),
    Ask(Ask),
    Question(Question),
    Withdrawn(String),
    TurnEnd {
        stop: String,
        error: Option<Failed>,
        #[serde(default)]
        tokens: Option<Tokens>,
        meta: Option<Map<String, Value>>,
    },
    Steered(u64, Steered),
    Skipped(String),
    Note(String),
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub(crate) struct Failed {
    pub why: String,
    pub said: [String; 2],
    pub nested: String,
    pub login: bool,
    pub reply: bool,
}

impl Failed {
    pub(crate) fn in_reply(reply: &str) -> Self {
        Self {
            why: reply.to_owned(),
            reply: true,
            ..Self::default()
        }
    }

    pub(crate) fn login_gone(&self, rules: &Provider) -> Option<String> {
        if self.login {
            return Some(self.why.lines().next().unwrap_or_default().to_owned());
        }
        if self.reply {
            return rules.auth_failure(&self.why).map(str::to_owned);
        }
        let first = self.said.iter().find_map(|text| {
            let gone = rules.auth_error(text);
            let gone = gone.filter(|_| rules.limit_hit(text).is_none());
            (gone.is_some() || rules.limit_error(text, 0).is_some()).then_some(gone)
        });
        first.flatten().map(str::to_owned)
    }

    pub(crate) fn text(&self) -> String {
        let [message, data] = &self.said;
        [message, data, self.nested.as_str()].join("\n")
    }
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self {
            said: [why.clone(), String::new()],
            why,
            ..Self::default()
        }
    }
}

impl From<Failed> for shed_host::Error {
    fn from(failed: Failed) -> Self {
        if failed.login {
            Self::Auth(failed.why)
        } else {
            Self::Acp(failed.why)
        }
    }
}

#[derive(Default, Deserialize)]
pub(crate) struct Tool {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub locations: Vec<PathBuf>,
    pub raw_input: Option<Value>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub output: Option<Tail>,
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    pub id: String,
    pub title: Option<String>,
    pub tool_call: String,
    pub options: Vec<ApprovalOption>,
    pub call: Option<Value>,
    #[serde(default)]
    pub parent: Option<String>,
}

pub(crate) enum Stop {
    No,
    Yes,
}

#[derive(Default)]
pub(crate) struct Start {
    pub session: String,
    pub resumed: bool,
    pub deliver: Option<Input>,
}

pub(crate) struct Opened {
    pub id: String,
    pub resumable: bool,
    pub mcp: Vec<Value>,
    pub session: Heard,
    pub capabilities: Capabilities,
    pub pid: Option<i32>,
    pub stirred: Arc<AtomicBool>,
}

pub(crate) trait Driver {
    const NAME: &'static str;
    async fn open(&mut self, cwd: &Path, start: &Start) -> Result<Opened, Failed>;
    async fn heard(&mut self) -> Option<Heard>;
    fn gone(&self) -> impl Future<Output = ()> + 'static;
    fn prompt(&mut self, text: &str, files: &[PathBuf]) -> Result<(), String>;
    fn steer(&mut self, _: u64, _: &str, _: &[PathBuf]) -> Result<(), String> {
        Err(format!(
            "the {} driver takes no message into a running turn",
            Self::NAME
        ))
    }
    fn cancel(&mut self) -> Result<Stop, String>;
    fn model(&mut self, model: &str) -> Result<Stop, String>;
    fn mode(&mut self, mode: &str) -> Result<(), String>;
    fn effort(&mut self, effort: &str) -> Result<(), String>;
    fn approve(&mut self, request: &str, option: Option<&str>) -> Result<(), String>;
    fn answer(
        &mut self,
        request: &str,
        action: AnswerAction,
        content: Map<String, Value>,
    ) -> Result<(), String>;
    fn forget(&mut self);
}
