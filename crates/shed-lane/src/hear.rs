use super::course::Fact;
use super::judge::Decision;
use super::output::Tail;
use super::way::Ended;
use super::writer::Out;
use super::{Ask, Driver, Failed, Heard, Lane, Policy, Tool};
use serde_json::{Map, Value};
use shed_host::lane::transcript::clean;
use shed_proto::{EventKind, Phase, Tokens};

impl Lane {
    pub(super) async fn hear(
        &mut self,
        heard: Heard,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        let Some(heard) = self.steers.hold(heard) else {
            return Ok(());
        };
        self.clock(false);
        if matches!(
            heard,
            Heard::Text { .. } | Heard::Tool(_) | Heard::Plan { .. }
        ) && self.awaits == Some(Phase::FirstToken)
        {
            self.awaits = None;
            self.phase(Phase::FirstToken);
        }
        match heard {
            Heard::Text { text, parent: None } => {
                self.reply.push_str(&text);
                self.emit(EventKind::Text {
                    text,
                    parent_call: None,
                });
                if self.turns > 0 && !self.rules.auth_failures.is_empty() {
                    let tail = self.reply.get(self.auth_checked..).unwrap_or_default();
                    if self.rules.auth_failure(tail).is_some() {
                        return self.fail(Failed::in_reply(&self.reply), driver);
                    }
                    self.auth_checked = self.reply.rfind('\n').map_or(0, |i| i + 1);
                }
            }
            Heard::Text { text, parent } => self.emit(EventKind::Text {
                text,
                parent_call: parent,
            }),
            Heard::Tool(tool) => self.tool(tool),
            Heard::Plan { entries, parent } => self.emit(EventKind::Plan {
                entries,
                parent_call: parent,
            }),
            Heard::Mode(mode) if self.shown.mode.as_ref() != Some(&mode) => {
                self.shown.mode = Some(mode.clone());
                self.emit(EventKind::Mode { mode });
            }
            Heard::Modes { mode, modes } => {
                (self.shown.mode, self.shown.modes) = (Some(mode), modes);
                self.show();
            }
            Heard::Effort(effort)
                if !self.shown.effort_live || self.shown.effort.as_ref() != Some(&effort) =>
            {
                (self.shown.effort, self.shown.effort_live) = (Some(effort), true);
                self.show();
            }
            Heard::Session {
                model,
                models,
                commands,
            } => return self.session(model, models, commands),
            Heard::Answered(model) => self.answered(model),
            Heard::Usage(usage) => {
                self.shown.usage = usage;
                self.show_usage();
            }
            Heard::Quota(usage) => self.emit(EventKind::Quota(usage)),
            Heard::Limit(resets) => self.limited(resets),
            Heard::Ask(ask) => return self.ask(ask, driver).await,
            Heard::Question(question) => self.question(question),
            Heard::Withdrawn(id) => self.taken_back(&id),
            Heard::TurnEnd {
                stop,
                error,
                tokens,
                meta,
            } => {
                let ended = Ended {
                    stop,
                    error,
                    tokens,
                    meta,
                };
                return match self.cut_off(ended, driver)? {
                    Some(ended) => self.turn_over(ended, driver),
                    None => Ok(()),
                };
            }
            Heard::Steered(n, answer) => return self.steered((n, answer), driver).await,
            Heard::Skipped(why) => {
                return self.say(clean(&format!("shed: skipped a session/update: {why}")));
            }
            Heard::Note(line) => return self.say(line),
            Heard::Ready if self.awaits == Some(Phase::Ready) => {
                self.awaits = (self.turns > 0).then_some(Phase::FirstToken);
                self.phase(Phase::Ready);
            }
            Heard::Prompted => self.phase(Phase::Prompted),
            Heard::Ready | Heard::Mode(_) | Heard::Effort(_) => {}
        }
        Ok(())
    }

    pub(super) fn turn_over(
        &mut self,
        ended: Ended,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        let why = "the turn ended and the agent did not say whether it took the message";
        self.step(Fact::TurnOver, why);
        self.awaits = self.awaits.filter(|p| *p == Phase::Ready);
        if let Some(failed) = ended.error {
            return self.fail(failed, driver);
        }
        if self.turns == 0 {
            self.unask(driver)?;
        }
        self.turn_end(ended.stop, ended.tokens, ended.meta.as_ref());
        Ok(())
    }

    pub(super) fn turn_end(
        &mut self,
        stop_reason: String,
        tokens: Option<Tokens>,
        meta: Option<&Map<String, Value>>,
    ) {
        self.auth_checked = 0;
        let text = std::mem::take(&mut self.reply);
        self.way.turn_starts();
        let now = shed_core::clock::unix_now();
        let limited = self.rules.limit_reply(&text, now).map(|(_, at)| at);
        let stop = stop_reason.clone();
        let tokens = tokens.or_else(|| meta.and_then(|m| self.rules.tokens(m)));
        if let Some(turn) = tokens {
            let total = self.tokens.map_or(turn, |(_, t)| t.plus(turn));
            self.tokens = Some((turn, total));
            self.show_usage();
        }
        self.count_turn(tokens.map(|t| t.output));
        self.emit(EventKind::Reply { text, stop_reason });
        if let Some(resets) = limited {
            self.limited(resets);
        } else {
            (self.ended, self.children) = (Some(stop), self.spawned());
            self.settle();
        }
    }

    pub(super) fn tool(&mut self, tool: Tool) {
        if tool.parent.is_none() && !self.titles.contains_key(&tool.id) {
            self.way.message_ends(self.reply.len());
        }
        let id = tool.id;
        let (title, kind) = (self.titles.get(&id).cloned()).unwrap_or((id.clone(), None));
        let title = tool.title.unwrap_or(title);
        let kind = tool.kind.or(kind);
        self.titles
            .insert(id.clone(), (title.clone(), kind.clone()));
        let given = tool.status.is_some();
        let status = tool.status.unwrap_or_else(|| "pending".to_owned());
        if given {
            self.open.retain(|o| *o != id);
            if ["pending", "in_progress"].contains(&status.as_str()) {
                self.open.push(id.clone());
            }
        }
        let raw_input = tool.raw_input.filter(raw_input_fits);
        let ended = ["completed", "failed"].contains(&status.as_str());
        let command = kind.as_deref() == Some("execute");
        let done = given && ended && command;
        let exit_code = tool.exit_code.filter(|_| done);
        let output = tool.output.filter(|_| done).and_then(Tail::shown);
        self.emit(EventKind::ToolCall {
            id,
            title,
            status,
            kind,
            locations: tool.locations,
            raw_input,
            parent_call: tool.parent,
            exit_code,
            output,
        });
        if given {
            self.settle();
        }
    }

    pub(super) fn session(
        &mut self,
        model: Option<String>,
        models: Option<Vec<[String; 2]>>,
        commands: Option<Vec<[String; 3]>>,
    ) -> Result<(), String> {
        if let Some(commands) = commands {
            if commands == self.shown.commands {
                return Ok(());
            }
            let compact = commands.iter().any(|[name, ..]| name == "compact");
            self.shown.capabilities.compact = Some(compact);
            self.shown.commands = commands;
        }
        if let Some(models) = models {
            (self.shown.model, self.shown.models) = (model, models);
        }
        let shown = EventKind::Session(Box::new(self.shown.clone()));
        self.send(Out::Emit(shown))
    }

    fn answered(&mut self, model: String) {
        let record = self.rules.model_used.as_ref();
        let counts = record.map_or(!model.is_empty(), |r| r.is_model(&model));
        if counts && self.shown.model_used.as_ref() != Some(&model) {
            self.shown.model_used = Some(model);
            self.show();
        }
    }

    pub(super) async fn ask(&mut self, ask: Ask, driver: &mut impl Driver) -> Result<(), String> {
        let tool = (ask.title.clone())
            .or_else(|| (self.titles.get(&ask.tool_call)).map(|t| t.0.clone()))
            .unwrap_or_else(|| "tool".to_owned());
        self.emit(EventKind::ApprovalRequest {
            id: ask.id.clone(),
            tool: tool.clone(),
            options: ask.options.clone(),
            call: ask.call.clone(),
            parent_call: ask.parent.clone(),
        });
        let (allow, judged) = match self.policy {
            Policy::Ask => {
                self.asks.push_back((ask.id, ask.options, tool.clone()));
                self.state_under("waiting-approval", Some(tool));
                return Ok(());
            }
            Policy::Allow => (true, None),
            Policy::Deny => (false, None),
            Policy::Judge => {
                let verdict = self.judge.verdict(&ask).await;
                self.clock(true);
                (verdict.decision == Decision::Allow, Some(verdict.reason))
            }
        };
        let kinds = if allow {
            ["allow_once", "allow_always"]
        } else {
            ["reject_once", "reject_always"]
        };
        let pick = kinds
            .iter()
            .find_map(|k| ask.options.iter().find(|o| o.kind == *k));
        let option = pick.map(|o| o.id.clone());
        driver.approve(&ask.id, option.as_deref())?;
        if option.is_some() || judged.is_some() {
            self.emit(EventKind::Approved {
                option: option.unwrap_or_default(),
                by: judged.is_some().then(|| "judge".to_owned()),
                decision: (judged.is_some())
                    .then(|| (if allow { "allow" } else { "deny" }).to_owned()),
                reason: judged,
            });
        }
        Ok(())
    }

    pub(super) fn awaited(&self) -> bool {
        !self.waiting() && self.turns > 0 && self.open.is_empty() && !self.way.pauses()
    }

    pub(super) fn show(&self) {
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
    }

    pub(super) fn may_sleep(&self, typing: bool, resumed: bool) -> bool {
        !self.waiting()
            && self.turns == 0
            && typing
            && (resumed || self.prompted)
            && ["done", "idle"].contains(&self.last.0.as_str())
    }

    pub(super) fn next_wake(
        &self,
        polled: tokio::time::Instant,
        typing: bool,
        resumed: bool,
    ) -> Option<tokio::time::Instant> {
        let mut at = self.cancel_by.into_iter().chain(self.steers.by).min();
        let mut soon = |t: tokio::time::Instant| at = Some(at.map_or(t, |cur| cur.min(t)));
        if self.ended.is_some() && self.pid.is_some() {
            soon(polled + std::time::Duration::from_secs(5));
        }
        if self.awaited() {
            soon(self.heard + self.idle);
        } else if self.may_sleep(typing, resumed)
            && let Some(d) = self.sleep_after
        {
            soon(self.heard + d);
        }
        at
    }
}

struct LimitedCount(usize);

impl std::io::Write for LimitedCount {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        if self.0 > 4096 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn raw_input_fits(value: &Value) -> bool {
    let mut counter = LimitedCount(0);
    serde_json::to_writer(&mut counter, value).is_ok()
}
