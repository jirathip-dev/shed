//! An agent record: what shed knows about one agent program.

use std::collections::BTreeMap;

use serde_json::Value;

use shed_proto_accounts::{Price, time_at_start, when};
use shed_proto_acp::Tokens;

include!("../generated/provider.rs");

/// The sign-in a persona's config folder shares from the owner's `default_folder`: paths under the config
/// folder, sign-in only, never settings, MCP config, connectors, instructions, skills or plugins.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct LoginShare {
    /// Paths symlinked to the owner's: the agent rewrites them in place, so a refresh reaches both.
    pub link: Vec<String>,
    /// Paths copied from the owner's: the agent replaces them whole, which would break a link.
    pub copy: Vec<String>,
    /// Whether, on a host where `credentials.folder_hash` names the keychain item by folder, the login
    /// reaches a persona only as the owner's setup token in `token_var`, no file carrying it.
    pub keychain_token: bool,
    /// Names no run's config folder holds (the agent's instruction files): `default` runs on a shed-owned folder.
    pub deny: Vec<String>,
}

/// The `rawInput` keys of an agent's `execute` tool call, each list in the order a client tries them.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ExecuteKeys {
    /// The keys that carry the shell command.
    pub command_keys: Vec<String>,
    /// The keys that carry the working folder.
    pub cwd_keys: Vec<String>,
}

/// A lock file in the config folder that an agent killed mid-write leaves behind: an empty one unchanged for
/// longer than `secs` is stale.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct StaleLock {
    /// Its name in the config folder.
    pub file: String,
    /// Seconds since its last change after which an empty one is stale.
    pub secs: u64,
}

/// The driver a provider's lanes run on.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum DriverKind {
    /// Its ACP adapter.
    #[default]
    Acp,
    /// Its own JSON-lines mode, by the record's `stream` table, when a lane can be served whole.
    Stream,
}

/// How the stream driver starts an agent in its own JSON-lines mode.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct Stream {
    /// The provider's line format: `providers/<wire>.rs`.
    pub wire: String,
    /// The agent's command line, before the arguments of one start.
    pub command: Vec<String>,
    /// Text that names the ACP adapter when it is the last argument of a caller's own command.
    #[cfg_attr(false, null)]
    pub adapter: Option<String>,
    /// The words an adapter is started with; `command` replaces them and the adapter.
    pub launchers: Vec<String>,
    /// The arguments that start a session under the id shed made (`{session}`).
    pub new: Vec<String>,
    /// The arguments that start the agent on a session it has (`{session}`).
    pub resume: Vec<String>,
    /// The arguments that set the model (`{model}`).
    pub model: Vec<String>,
    /// The arguments that set the effort (`{effort}`).
    pub effort: Vec<String>,
    /// The arguments that pass the MCP servers (`{file}`: a private file with the wire's text).
    pub mcp: Vec<String>,
    /// Each policy's arguments; a policy without an entry stays on ACP.
    pub policy: BTreeMap<String, Vec<String>>,
    /// Each `--meta` option's flag, by its dotted path; an option without an entry stays on ACP.
    pub meta: BTreeMap<String, String>,
    /// Each tool's ACP kind and the input key that is its title.
    pub tools: BTreeMap<String, [String; 2]>,
    /// The tool, and its input key, whose list is the plan.
    #[cfg_attr(false, null)]
    pub plan: Option<[String; 2]>,
}

/// The prompt cache's lifetime on a plan and on an API key, and the variables that mean an API key.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct Cache {
    /// Seconds on a subscription plan, the login without an API variable.
    pub plan: u64,
    /// Seconds on an API key.
    pub api: u64,
    /// Variables that, set and not empty in the agent's environment, mean an API key.
    pub api_vars: Vec<String>,
}

/// The keys of a turn's tokens in a prompt response's `_meta`.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct Quota {
    /// The keys from `_meta` down to the object of counters.
    pub path: Vec<String>,
    /// The input tokens' key.
    pub input: String,
    /// The cache reads' key.
    pub cache_read: String,
    /// The cache writes' key.
    pub cache_write: String,
    /// The output tokens' key.
    pub output: String,
}

/// Where an agent says which model wrote a reply.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct ModelUsed {
    /// The `sessionUpdate` kind that carries the model.
    pub update: String,
    /// The keys from that update's `_meta` down to the model's id.
    pub path: Vec<String>,
    /// The keys from that update's `_meta` down to a value only a subagent's update has, which then does not count.
    pub subagent: Vec<String>,
    /// Ids that are no model: they sign what the agent program writes itself, such as an error message.
    pub ignore: Vec<String>,
}

impl ModelUsed {
    /// The model `update`, a `session/update`'s, says wrote the agent's reply, or `None` when it says none.
    #[must_use]
    pub fn read<'v>(&self, update: &'v Value) -> Option<&'v str> {
        let kind = update.get("sessionUpdate").and_then(Value::as_str);
        let meta = update.get("_meta").filter(|_| kind == Some(&self.update))?;
        let at = |path: &[String]| {
            let (first, rest) = path.split_first()?;
            rest.iter().try_fold(meta.get(first)?, |v, k| v.get(k))
        };
        if at(&self.subagent).is_some_and(|v| !v.is_null()) {
            return None;
        }
        at(&self.path)?.as_str()
    }

    /// Whether `id` names a model, not the agent program itself.
    #[must_use]
    pub fn is_model(&self, id: &str) -> bool {
        !id.is_empty() && !self.ignore.iter().any(|i| i == id)
    }
}

/// How an agent gives what a command printed, beyond ACP's own `content` text on the call's last update.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct CommandOutput {
    /// The `_meta` keys of a tool call's update whose `data` is the next piece of the output.
    pub pieces: Vec<String>,
    /// The `_meta` keys whose `data` is the whole output so far.
    pub whole: Vec<String>,
    /// Whether the `content` text is wrapped in a Markdown code fence.
    pub fenced: bool,
    /// The words before the exit code on the line the agent itself puts above a failed command's output.
    pub exit_line: Option<String>,
}

impl CommandOutput {
    /// `text` without the code fence the agent wraps it in.
    #[must_use]
    pub fn unfenced<'t>(&self, text: &'t str) -> &'t str {
        let inner = || {
            let (open, rest) = text.split_once('\n')?;
            let fence = open.get(..open.len() - open.trim_start_matches('`').len())?;
            rest.strip_suffix(fence).filter(|_| fence.len() >= 3)
        };
        inner().filter(|_| self.fenced).unwrap_or(text)
    }

    /// The exit code on the agent's own first line of a failed command's `text`, and what the command printed.
    #[must_use]
    pub fn exit<'t>(&self, text: &'t str) -> Option<(i32, &'t str)> {
        let (line, printed) = text.split_once('\n').unwrap_or((text, ""));
        let code = line.strip_prefix(self.exit_line.as_deref()?)?;
        Some((code.trim_end().parse().ok()?, printed))
    }
}

/// What one start adds for a model and an effort: variables for the program and words after its command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picked {
    /// The variables, name and value.
    pub env: Vec<(String, String)>,
    /// The words.
    pub args: Vec<String>,
    /// ACP: the model the session sets, for an agent with no words or variable for it.
    pub session_model: Option<String>,
    /// ACP: the effort the session sets, also when `args` carry it: an adapter may not read its arguments.
    pub session_effort: Option<String>,
}

impl Provider {
    /// The record as it holds for the agent `[proxy.vm]` starts on a cloud VM.
    #[must_use]
    pub fn on_vm(mut self) -> Self {
        let vm = self.proxy.as_ref().and_then(|p| p.vm.as_ref());
        if vm.is_some_and(|vm| vm.session_effort) {
            self.effort_args.clear();
        }
        self
    }

    /// What one start on `driver` adds for a model and an effort, or leaves the ACP session to set; an effort it does not take is the error.
    ///
    /// # Errors
    /// An effort outside `efforts`, or a model or effort the stream driver has no words for.
    pub fn pick(
        &self,
        driver: DriverKind,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<Picked, String> {
        let stream =
            (driver == DriverKind::Stream).then(|| self.stream.clone().unwrap_or_default());
        let acp = stream.is_none();
        let (model_args, effort_args) = match &stream {
            Some(s) => (&s.model, &s.effort),
            None => (&self.model_args, &self.effort_args),
        };
        let with = |args: &[String], key: &str, value: &str| {
            args.iter().map(|a| a.replace(key, value)).collect()
        };
        let mut picked = Picked::default();
        if let Some(model) = model {
            match (&self.model_env, acp) {
                (Some(var), true) => picked.env.push((var.clone(), model.to_owned())),
                _ if !model_args.is_empty() => picked.args = with(model_args, "{model}", model),
                (None, true) => picked.session_model = Some(model.to_owned()),
                _ => return Err(format!("{} takes no model on this driver", self.id)),
            }
        }
        if let Some(effort) = effort {
            let listed = self.efforts.iter().any(|e| e == effort);
            match (listed, effort_args.is_empty()) {
                (true, false) => picked.args.extend(with(effort_args, "{effort}", effort)),
                (_, true) if acp && (listed || self.efforts.is_empty()) => {}
                _ => {
                    return Err(format!(
                        "{} takes no effort {effort} on this driver",
                        self.id
                    ));
                }
            }
            picked.session_effort = acp.then(|| effort.to_owned());
        }
        Ok(picked)
    }

    /// The first line of `text` that says a usage limit was hit, and the reset time after a marker in it.
    #[must_use]
    pub fn limit_hit<'t>(&self, text: &'t str) -> Option<(&'t str, Option<String>)> {
        let line = text
            .lines()
            .find(|l| self.limit.iter().any(|s| l.contains(s)))?;
        Some((line, self.told(line).first().map(|at| (*at).to_owned())))
    }

    fn told<'t>(&self, line: &'t str) -> Vec<&'t str> {
        let after = |r: &'_ String| {
            let span = r == "in " || r.ends_with(" in ");
            let kept = if span { "in ".len() } else { 0 };
            let found = line.match_indices(r.as_str());
            let found = found.map(move |(at, r)| (at, at + r.len(), kept));
            found.collect::<Vec<_>>()
        };
        let mut found: Vec<_> = self.resets.iter().flat_map(after).collect();
        found.sort_by_key(|(at, ..)| *at);
        let told = found.into_iter().filter_map(|(_, end, kept)| {
            let said = line.get(end..)?.contains(char::is_alphanumeric);
            line.get(end - kept..).filter(|_| said)
        });
        told.map(|at| at.trim().trim_end_matches('.')).collect()
    }

    fn reset<'t>(&self, lines: &[&'t str], now: u64) -> Option<(&'t str, &'t str)> {
        let told = lines.iter();
        let told = told.flat_map(|l| self.told(l).into_iter().map(move |at| (*l, at)));
        let times = told.filter_map(|(l, at)| Some((l, time_at_start(at)?)));
        let times = times.map(|(l, at)| (l, at, when(at, now)));
        let times: Vec<_> = times.filter(|(.., t)| t.is_none_or(|t| t > now)).collect();
        let read = times.iter().find(|(.., t)| t.is_some());
        read.or(times.first()).map(|(l, at, _)| (*l, *at))
    }

    /// `limit_hit` for a finished reply: only when the limit message starts its last line that is not blank, so an answer that mentions one is an answer. The reset is the first one `when` reads as after `now`, else the first time told that is not past, else the first text told that is no time.
    #[must_use]
    pub fn limit_reply<'t>(&self, text: &'t str, now: u64) -> Option<(&'t str, Option<String>)> {
        let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
        let told = ["You've ", "You\u{2019}ve ", "You have "]
            .iter()
            .find_map(|lead| line.strip_prefix(lead));
        let starts = |s: &String| line.starts_with(s) || told.is_some_and(|t| t.starts_with(s));
        self.limit.iter().any(starts).then(|| {
            let label = || {
                self.told(line)
                    .into_iter()
                    .find(|at| time_at_start(at).is_none())
            };
            let at = self.reset(&[line], now).map(|(_, at)| at);
            (line, at.or_else(label).map(str::to_owned))
        })
    }

    /// `limit_hit` for an error's `text`, its message and data, which one of `limit_errors` also marks. The reset is the first one `when` reads as after `now`, else the first time told that is not past, on a limit line before another; with a code it may be on any line. Only the time itself is given, never the text around it.
    #[must_use]
    pub fn limit_error<'t>(&self, text: &'t str, now: u64) -> Option<(&'t str, Option<String>)> {
        let has = |marks: &[String], l: &str| marks.iter().any(|s| l.contains(s));
        let mut limits = text.lines().filter(|l| has(&self.limit, l));
        let codes = self.limit_errors.as_deref().unwrap_or_default();
        let code = text.lines().find(|l| has(codes, l));
        let beside = text.lines().filter(|_| code.is_some());
        let lines: Vec<_> = limits.clone().chain(beside).collect();
        self.reset(&lines, now)
            .map(|(l, at)| (l, Some(at.to_owned())))
            .or_else(|| Some((limits.next().or(code)?, None)))
    }

    /// The turn's tokens in a prompt response's `meta`, or `None` when they are absent or not counts.
    #[must_use]
    pub fn tokens(&self, meta: &serde_json::Map<String, Value>) -> Option<Tokens> {
        let quota = self.quota.as_ref()?;
        let (first, rest) = quota.path.split_first()?;
        let counts = rest.iter().try_fold(meta.get(first)?, |v, k| v.get(k))?;
        let count = |key: &String| counts.get(key).and_then(Value::as_u64);
        Some(Tokens {
            input: count(&quota.input)?,
            cache_read: count(&quota.cache_read)?,
            cache_write: count(&quota.cache_write)?,
            output: count(&quota.output)?,
        })
    }

    /// The prompt cache's likely lifetime in seconds, by whether `set` says one of the API variables is set.
    #[must_use]
    pub fn cache_lifetime(&self, set: impl Fn(&str) -> bool) -> Option<u64> {
        let cache = self.cache.as_ref()?;
        let api = cache.api_vars.iter().any(|v| set(v));
        Some(if api { cache.api } else { cache.plan })
    }

    /// The first line of an error's `text` that says the login expired, by `auth_errors` or `auth_failures`.
    #[must_use]
    pub fn auth_error<'t>(&self, text: &'t str) -> Option<&'t str> {
        let known = self.auth_errors.iter().chain(&self.auth_failures);
        text.lines().find(|l| known.clone().any(|s| l.contains(s)))
    }

    /// The first line of `text`, a reply or a screen, that says the login expired, by `auth_failures` alone.
    #[must_use]
    pub fn auth_failure<'t>(&self, text: &'t str) -> Option<&'t str> {
        text.lines()
            .find(|l| self.auth_failures.iter().any(|s| l.contains(s)))
    }
}

shed_record::tables!("record");
