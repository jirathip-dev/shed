use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use shed_core::runner::{self, held::Held};
use shed_proto::tools::Source;
use shed_proto::{Ref, Server};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

const CALL: Duration = Duration::from_mins(10);
const MAX_BODY: u64 = 64 << 20;

type Back = UnboundedSender<Value>;

pub(super) struct Upstream {
    link: Link,
    _held: Option<Held>,
}

enum Link {
    Stdio(ChildStdin),
    Http(Arc<Http>),
    Sse(Arc<Http>, watch::Receiver<Option<String>>),
}

pub(super) struct Http {
    url: String,
    headers: Vec<(String, String)>,
    session: Mutex<Option<String>>,
    back: Back,
}

fn plain(refs: &shed_proto::Refs) -> Vec<(String, String)> {
    let one = |(k, v): (&String, &Ref)| match v {
        Ref::Plain(v) => Some((k.clone(), v.replace(['\r', '\n'], ""))),
        Ref::Secret(_) | Ref::Env(_) => None,
    };
    refs.iter().filter_map(one).collect()
}

pub(super) fn quoted(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn lines(back: Back, from: impl tokio::io::AsyncRead + Unpin + Send + 'static, done: Back) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(from).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(message) = serde_json::from_str(&line) {
                back.send(message).ok();
            }
        }
        done.send(Value::Null).ok();
    });
}

impl Upstream {
    pub(super) fn open(server: &Server, back: Back, done: Back) -> Result<Self, String> {
        match &server.source {
            Source::Stdio { command, args, env } => {
                let cmd: Vec<String> = [vec![command.clone()], args.clone()].concat();
                let env: BTreeMap<String, String> = plain(env).into_iter().collect();
                let here = std::env::current_dir().map_err(|e| e.to_string())?;
                let mut held = runner::held::held(&cmd, &here, &env, false)
                    .map_err(|e| format!("{command}: {e}"))?;
                let (stdin, stdout) = (held.child.stdin.take(), held.child.stdout.take());
                let (Some(stdin), Some(stdout)) = (stdin, stdout) else {
                    return Err(format!("{command}: its stdio is not piped"));
                };
                lines(back, stdout, done);
                Ok(Self {
                    link: Link::Stdio(stdin),
                    _held: Some(held),
                })
            }
            Source::Http { url, headers } => Ok(Self {
                link: Link::Http(Arc::new(Http {
                    url: url.clone(),
                    headers: plain(headers),
                    session: Mutex::new(None),
                    back,
                })),
                _held: None,
            }),
            Source::Sse { url, headers } => {
                let http = Arc::new(Http {
                    url: url.clone(),
                    headers: plain(headers),
                    session: Mutex::new(None),
                    back,
                });
                let (held, endpoint) = http.listen(done)?;
                Ok(Self {
                    link: Link::Sse(http, endpoint),
                    _held: Some(held),
                })
            }
        }
    }

    pub(super) async fn send(&mut self, message: Value) {
        match &mut self.link {
            Link::Stdio(stdin) => {
                let line = format!("{message}\n");
                stdin.write_all(line.as_bytes()).await.ok();
            }
            Link::Http(http) => {
                let http = Arc::clone(http);
                let url = http.url.clone();
                tokio::spawn(async move { http.post(&url, &message).await });
            }
            Link::Sse(http, endpoint) => {
                let Ok(url) = endpoint.wait_for(Option::is_some).await.map(|u| u.clone()) else {
                    return;
                };
                let http = Arc::clone(http);
                let url = url.unwrap_or_default();
                tokio::spawn(async move { http.post(&url, &message).await });
            }
        }
    }
}

impl Http {
    fn config(&self, url: &str, extra: &[&str]) -> String {
        let mut config = vec![format!("url = {}", quoted(url)), "include".to_owned()];
        config.extend(extra.iter().map(|h| format!("header = {}", quoted(h))));
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(id) = session.as_ref() {
            config.push(format!(
                "header = {}",
                quoted(&format!("Mcp-Session-Id: {id}"))
            ));
        }
        for (name, value) in &self.headers {
            config.push(format!("header = {}", quoted(&format!("{name}: {value}"))));
        }
        config.join("\n") + "\n"
    }

    async fn post(&self, url: &str, message: &Value) {
        let accept = "Accept: application/json, text/event-stream";
        let mut config = self.config(url, &["Content-Type: application/json", accept, "Expect:"]);
        config.push_str("data-binary = ");
        config.push_str(&quoted(&message.to_string()));
        config.push('\n');
        let cmd = ["curl", "-sS", "--config", "-"].map(str::to_owned);
        let env = BTreeMap::new();
        let ran = runner::exec(
            &cmd,
            Path::new("/"),
            &env,
            config.into_bytes(),
            CALL,
            MAX_BODY,
        );
        let failed = match ran.await {
            Ok((status, out, _)) if status.success() => {
                let answer = Answer::read(&String::from_utf8_lossy(&out));
                if let Some(id) = answer.session.clone() {
                    *self.session.lock().unwrap_or_else(PoisonError::into_inner) = Some(id);
                }
                for message in answer.messages() {
                    self.back.send(message).ok();
                }
                (answer.status >= 400).then(|| format!("the server answered {}", answer.status))
            }
            Ok((status, _, err)) => Some(format!(
                "curl {status}: {}",
                String::from_utf8_lossy(&err).trim()
            )),
            Err(e) => Some(format!("curl: {e}")),
        };
        if let (Some(why), Some(id)) = (failed, message.get("id")) {
            let error = json!({"code": -32603, "message": format!("shed mcp proxy: {why}")});
            self.back
                .send(json!({"jsonrpc": "2.0", "id": id, "error": error}))
                .ok();
        }
    }

    fn listen(&self, done: Back) -> Result<(Held, watch::Receiver<Option<String>>), String> {
        let config = self.config(&self.url, &["Accept: text/event-stream"]) + "no-buffer\n";
        let cmd = ["curl", "-sS", "--config", "-"].map(str::to_owned);
        let mut held = runner::held::held(&cmd, Path::new("/"), &BTreeMap::new(), false)
            .map_err(|e| format!("curl: {e}"))?;
        let (stdin, stdout) = (held.child.stdin.take(), held.child.stdout.take());
        let (Some(mut stdin), Some(stdout)) = (stdin, stdout) else {
            return Err("curl: its stdio is not piped".to_owned());
        };
        let (found, endpoint) = watch::channel(None);
        let (base, back) = (self.url.clone(), self.back.clone());
        tokio::spawn(async move {
            stdin.write_all(config.as_bytes()).await.ok();
            drop(stdin);
            let mut lines = BufReader::new(stdout).lines();
            let mut event = Event::default();
            while let Ok(Some(line)) = lines.next_line().await {
                let Some((name, data)) = event.line(&line) else {
                    continue;
                };
                match name.as_deref() {
                    Some("endpoint") => {
                        found.send(Some(joined(&base, &data))).ok();
                    }
                    Some("message") | None => {
                        if let Ok(message) = serde_json::from_str(&data) {
                            back.send(message).ok();
                        }
                    }
                    Some(_) => {}
                }
            }
            done.send(Value::Null).ok();
        });
        Ok((held, endpoint))
    }
}

fn joined(base: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_owned();
    }
    let scheme = base.find("://").map_or(0, |at| at + 3);
    let origin =
        (base.get(scheme..).and_then(|rest| rest.find('/'))).map_or(base.len(), |at| scheme + at);
    if path.starts_with('/') {
        return format!("{}{path}", base.get(..origin).unwrap_or(base));
    }
    let dir = base
        .rfind('/')
        .filter(|at| *at >= origin)
        .map_or(base.len(), |at| at + 1);
    let dir = base.get(..dir).unwrap_or(base);
    let slash = if dir.ends_with('/') { "" } else { "/" };
    format!("{dir}{slash}{path}")
}

#[derive(Default)]
struct Event {
    headers: bool,
    name: Option<String>,
    data: Vec<String>,
}

impl Event {
    fn line(&mut self, line: &str) -> Option<(Option<String>, String)> {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !self.headers {
            self.headers = line.is_empty();
            return None;
        }
        if line.is_empty() {
            let data = std::mem::take(&mut self.data).join("\n");
            let name = self.name.take();
            return (!data.is_empty()).then_some((name, data));
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value).to_owned();
        match field {
            "event" => self.name = Some(value),
            "data" => self.data.push(value),
            _ => {}
        }
        None
    }
}

struct Answer {
    status: u16,
    session: Option<String>,
    sse: bool,
    body: String,
}

impl Answer {
    fn read(raw: &str) -> Self {
        let raw = raw.replace("\r\n", "\n");
        let (head, body) = raw.split_once("\n\n").unwrap_or((&raw, ""));
        let mut lines = head.lines();
        let status = lines.next().and_then(|l| l.split_whitespace().nth(1));
        let mut answer = Self {
            status: status.and_then(|s| s.parse().ok()).unwrap_or(0),
            session: None,
            sse: false,
            body: body.to_owned(),
        };
        for (name, value) in lines.filter_map(|l| l.split_once(':')) {
            let value = value.trim();
            if name.eq_ignore_ascii_case("mcp-session-id") {
                answer.session = Some(value.to_owned());
            } else if name.eq_ignore_ascii_case("content-type") {
                answer.sse = value.starts_with("text/event-stream");
            }
        }
        answer
    }

    fn messages(&self) -> Vec<Value> {
        let datas: Vec<String> = if self.sse {
            let mut event = Event {
                headers: true,
                ..Event::default()
            };
            let lines = self.body.lines().chain([""]);
            lines
                .filter_map(|l| event.line(l))
                .map(|(_, d)| d)
                .collect()
        } else {
            vec![self.body.clone()]
        };
        let parsed = datas
            .iter()
            .filter_map(|d| serde_json::from_str::<Value>(d).ok());
        parsed
            .flat_map(|v| match v {
                Value::Array(batch) => batch,
                one => vec![one],
            })
            .collect()
    }
}
