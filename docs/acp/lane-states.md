# Lane states

An ACP lane reports only these states (`shed ls`, `shed get`'s `reported`, `state` events), each from what shed
itself sees:

| state | meaning | source |
|---|---|---|
| `working` | a turn is open and the agent is producing output | ACP stream |
| `running` | a tool call is `pending` or `in_progress` (note: its title), or the turn ended while a process the agent started is still alive (note: `running: <command> (<minutes>m)`, then ` +<n> more`; all of them in `reported.children`) | ACP tool calls, process tree |
| `waiting-approval` | a `session/request_permission` waits for `shed approve` (note: the tool) | ACP stream |
| `blocked` | a form waits for `shed answer`, only with `run --questions` (kind: `question`; note: its message's first line); an approval still waiting under it shows once it closes ([Questions](questions.md)) | ACP stream |
| `rate-limited` | the agent hit its account limit (note: the reset time, when the agent states one) | the agent's limit pattern |
| `done` | a clean turn end and no live process the agent started (note: the stop reason) | ACP stream |
| `error` | the agent failed or exited (note: why) | ACP stream, exit |
| `hibernated` | the agent's process stopped, its session kept; the next send wakes it | shed |

A process counts as the agent's own when it was in the agent's process tree as a turn started (the adapter,
its MCP servers); any other live descendant once the turn ended makes the lane `running`, the one nearest the
agent named in the note, its command cut to 60 characters, checked every 5 s until it exits. `reported.children`
lists every such process and those below it, each with its `pid`, `ppid`, `elapsed_s` and whole `command`, so a
long-lived helper hides no other work. A process the agent started directly shows there within 5 s of its start or
exit, one below it with the note's next minute. A tool call left open when the next turn starts is forgotten.
`rate-limited` lasts until the next turn starts: shed neither retries, wakes nor continues the lane. A lane on
`account = "auto"` moves to the next account instead ([choice.md](../accounts/choice.md)). A lane switches accounts
only on a limit or on the owner's `shed account use` ([accounts.md](../accounts/accounts.md)), which moves a healthy lane too, at the cost of its prompt cache. An agent's limit pattern is data, in its [provider record](provider-records.md):

```toml
limit = ["hit your limit", "usage limit reached"] # an error line holding one of these, or a reply's last line starting with one
limit_errors = ["usageLimitExceeded"]             # an error, its message or data, holding one of these
resets = ["resets "]                              # the reset time follows one of these on the limit line, or on any line of an error with a code
```

A reply counts as a limit only when the message starts its last line that is not blank, itself or after `You've` or
`You have`. A reply that quotes the message in a finding, a list or a sentence is a normal reply, and marks no account.
A reply that an `auth_failures` line ends is read by the same rule, so a limit it only quotes leaves it a login error. In
an error, a limit counts in the message or in text at any depth of the data. Every marker in it is looked at. Its reset is the
first one shed can read as a time still ahead (`in 2h 5m`, `2099-01-01T00:00:00Z`), a limit line's before another
line's; with none, it is the first time a marker gives that only a person can read, such as `3:05 PM`. Only the time is
told, never the text after it, and a past time or text that is no time (`at the help desk`) gives no reset. A reply's
reset is found the same way, but with no time in it the note is the text after the marker. ACP's own login error (`-32000`, `Authentication required`) is a
login error, whatever its data holds. An `auth_errors` or `auth_failures` line counts only in the message or the data's
top strings, and there the message goes before the data: a login line in the message is a login error over any limit in
the data, and one in the data's top strings over a limit deeper down. Where one of the two holds both, a `limit` line
goes before the login line, and the login line before a code.
`codex-acp` fails the turn with the code `usageLimitExceeded` and the message in the error's data; it does not pass on
the `rate_limit_reached_type` of Codex's session file (read in the code of 2.12.0).

`claude-acp` (`You've hit your limit · resets 3pm` → `3pm`) and `codex-acp` (`You've hit your usage limit. …
try again at 3:05 PM.` → `3:05 PM`) have entries. An agent without one never shows `rate-limited`; its limit
text stays its reply (`done`) or error (`error`).
