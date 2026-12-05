use super::account::Switch;
use super::writer::Out;
use super::{Driver, Lane, Stop};
use shed_proto::{EventKind, Input};

impl Lane {
    pub(super) fn input(&mut self, input: Input, driver: &mut impl Driver) -> Result<(), String> {
        self.clock(false);
        self.heard = shed_core::clock::tokio_now();
        if matches!(input, Input::Prompt(_))
            && self.last.0 == "rate-limited"
            && let Ok(to) = self.pick(false)
            && self.auto.as_ref().is_some_and(|(on, _)| *on != to)
        {
            self.switch = Some(Switch {
                to,
                deliver: Some(input),
                why: "limit",
            });
            return Ok(());
        }
        match input {
            Input::Prompt(text) => {
                self.reply.clear();
                (self.ended, self.child) = (None, None);
                self.open.clear();
                self.own.clone_from(&self.seen);
                self.emit(EventKind::Turn {
                    prompt: text.clone(),
                    agent: self.own.iter().copied().collect(),
                });
                self.state("working", None);
                self.prompting();
                driver.prompt(&text, &std::mem::take(&mut self.attached))?;
                self.turns += 1;
                self.clock(false);
            }
            Input::Approve {
                option: choice,
                request,
            } => {
                let at = match &request {
                    Some(r) => self.asks.iter().position(|a| a.0 == *r),
                    None => (!self.asks.is_empty()).then_some(0),
                };
                let Some((id, options)) = at.and_then(|at| self.asks.remove(at)) else {
                    let which = request.map_or_else(String::new, |r| format!(" {r:?}"));
                    return self.say(format!("shed: no permission request{which} is waiting"));
                };
                let Some(option) = options
                    .iter()
                    .find(|o| o.id == choice)
                    .or_else(|| options.iter().find(|o| o.kind == choice))
                    .map(|o| o.id.clone())
                else {
                    let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
                    let ids = ids.join(", ");
                    self.asks.insert(at.unwrap_or(0), (id, options));
                    return self.say(format!("shed: no option {choice:?}; one of {ids}"));
                };
                driver.approve(&id, Some(&option))?;
                self.emit(EventKind::Approved {
                    option,
                    by: None,
                    decision: None,
                    reason: None,
                });
                self.settle();
            }
            Input::Cancel => {
                if let Stop::Yes = driver.cancel()? {
                    self.restart = true;
                }
                if self.restart && self.turns > 0 {
                    self.turns = 0;
                    for id in std::mem::take(&mut self.open) {
                        let (title, kind) = self.titles.get(&id).cloned().unwrap_or_default();
                        let (status, locations, raw_input) =
                            ("failed".to_owned(), Vec::new(), None);
                        let call = EventKind::ToolCall {
                            id,
                            title,
                            status,
                            kind,
                            locations,
                            raw_input,
                            parent_call: None,
                        };
                        self.emit(call);
                    }
                    let text = std::mem::take(&mut self.reply);
                    let stop_reason = "cancelled".to_owned();
                    self.emit(EventKind::Reply { text, stop_reason });
                    (self.ended, self.child) = (Some("cancelled".to_owned()), None);
                    self.settle();
                }
                self.asks.clear();
            }
            Input::Attach(files) => self.attached = files,
            Input::Name(name) => return self.send(Out::Name(name)),
            Input::Account(to) => self.moving(to),
            Input::Set { to, restart } => return self.set(to, restart, driver),
            Input::Model(model) => {
                if let Stop::Yes = driver.model(&model)? {
                    self.restart = true;
                    return self.set_model(model);
                }
            }
        }
        Ok(())
    }
}
