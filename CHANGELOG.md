# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- For users of the libraries: `shed_proto::BUILD` and `LONG_VERSION` are now the functions `build()` and `long_version()`,
  as only the `shed` binary asks git for its commit. A program that builds on `shed-client` says `unknown` in its hello
  until it calls `shed_client::proto::set_build` (#1006).
- `shed-record-derive` is gone: the plain wire records' codecs are committed code. The CLI's commands are a new crate,
  `shed-commands`; the program is still `shed-cli` (#1006).

### Fixed

- A wait for a terminal's output no longer answers that the program exited when its last output holds what was waited for (#881).
- A status check that was still running when an agent hit a limit no longer erases that limit: each writer of an account's record hands over only what it learned, so no order of them loses anything (#904).
- After a server is killed, a client that asks for events `since` its last one always gets a `reset` and every event of the new server, also on a hub that had only linked events or thousands of unsaved ones (#905).
- A message sent to a rate-limited lane on `auto` is no longer lost when the move to the next account fails: its text stays in the transcript, a `steer` event says `failed`, the lane's note says it was not delivered, and `send --steer` exits 1 instead of reporting a new turn (#978).
- An account's limit keeps the end it is known to have when the lane reports the limit again without one; a one-hour guess replaced it before (#997).
- Dropping old usage days no longer clears an account's login error, a limit found while a newer check ran is kept unless that check read the account under its limit, and a limit's own usage reading never replaces a newer one (#997).
- `run`, `kill`, `rm` and a normal stop no longer report success when the state file could not be written: after three tries they fail with `NOT_SAVED`, and so does the same call again until the change is on disk. A run on another machine that could not be saved there keeps its account key. The state file now reserves the event numbers a server may use, so a client of a killed server gets its `reset` however late the last save was (#997).
- A message the agent's connection refused, or one that woke a hibernated lane whose agent could not start again, is told `failed` once instead of `new_turn` or nothing (#997).
- A limit whose usage was read slowly no longer replaces the later reset of a newer limit, and no longer outlives a newer check that read the account under its limit (#997).
- A run on `auto` on another machine that was sent again after `NOT_SAVED` moves to the next account on a limit; the limit was looked up by a key that had signed nothing (#997).
- A run id belongs to one terminal: `run` with an `id` another terminal has is `NAME_TAKEN`, which names that terminal, and a warm spare gets an id of its own. Two terminals could share one, and the end of either ended the proxy key of both (#997).
- `rm` and `kill` of a terminal that does not exist say `NO_SUCH_TERMINAL` while another terminal's change is not saved yet; they said `NOT_SAVED` (#997).
- When a message or a child's note moves a lane to `working`, `shed events` always shows that before the `turn` it starts. On a busy machine the two could swap places (#1026).
- One terminal the server cannot read no longer costs another its news: a lane's report is kept whatever else fails, a child's `blocked`, `error` or exit still reaches its parent, and a message refused for a lane that cannot be read leaves that lane as it was (#1026).

## [0.7.0] - 2026-12-30

### Added

- A repo's owner can prepare each new cloud VM before its agent starts. `[[cloud.setup]]` in `config.toml` names a `repo`, a
  `script` of this host and a `timeout_secs` (600 unless set). The script runs after the check for logins, which runs again
  after it, and before the code is sent. A script that lies in the repo or one of its checkouts is refused. If it fails,
  takes too long or leaves a login, the VM is deleted, and the run falls back to the host or ends with the script's last
  lines. Meanwhile `ls` and `get` show the lane as `starting` with the note `preparing its cloud machine`. A cloud run now
  holds its name and id from its start: until it has its VM, a run on the host cannot take them (#975).
- Uncommitted work of a cloud lane is no longer lost when its VM is deleted. shed freezes the agent, then saves changed, new
  and deleted files, without ignored ones, in a commit of its own at `refs/shed-cloud/<commit>`, never on the branch, and
  the lane's last note names it: `uncommitted changes are kept at <ref>`. A staged version that the working files lack is
  its second parent, as in a git stash. Files are saved as they are, whatever a clean filter or `core.fileMode` makes of
  them. If the save fails, or an agent cannot be frozen, or a file, the ignore rules or the index cannot be read, the VM
  stays up and shed tries again until `ttl_mins`; then it keeps what it can, and the note says what is lost, and why (#976).
- `kill`, `rm`, `get` and `ls` say as data how a cloud lane ended, in `cloud.ended`: the VM's last `commit`, whether the
  local `branch` is `at` it, `past` it or `lacks` it, the ref it is `kept` at, whether uncommitted changes were lost
  (`unsaved_lost`), and the `machine` with whether it is confirmed `deleted`. A field shed could not find out is absent, so
  an error while closing never looks like a clean end. The note for people stays as it was (#982).

### Fixed

- A cloud lane's commits go only to the branch it was started from. While another branch is checked out, or a merge,
  cherry-pick or revert is not concluded, they are kept at `refs/shed-cloud/<commit>` and the message says why; the next
  sync after that lands them. A switch made while the sync writes its files counts too, and git refuses a merge or commit
  started in that moment, so nothing it stages is lost. A sync, also one that is taken back, leaves a local file git ignores
  as it is. Before, they landed on the branch that was checked out. A VM that made no commit now syncs and closes also
  after the commit it started from was amended or rebased. Before, it stayed up until `ttl_mins` and its lane said its
  work was lost (#934).
- A cloud lane on a macOS host no longer sometimes hangs while it starts. Two programs that shed started at the same moment
  could hand each other their pipes, and shed then waited for the end of an output that the lane's own tunnel held open.
  shed now starts one program at a time (#934).
- A cloud lane no longer goes silent when its way to the model breaks in the middle of a run. shed now asks the VM every
  30 s whether the tunnel still carries requests. A tunnel that ended or hangs is ended and opened again on the same
  port, also when its old end on the VM still holds that port; shed ends only a listener that it saw carry the tunnel. A
  turn that a failed connection ended because of the break goes on once the tunnel is back; any other error ends it as
  before. A prompt sent meanwhile waits for that turn. If the tunnel stays down for 10 minutes, the lane ends with `lost
  the way to the model: …`. Each break, return and loss is a new `tunnel` event with its time, also in the session's
  transcript, and the report's note of a working lane says that shed opens the tunnel again (#987).

## [0.6.0] - 2026-12-27

### Fixed

- A run whose proxy key was cancelled or has ended now fails at once. The proxy's refusal says `x-should-retry: false`;
  before, Claude tried again for about three minutes (#956).
- A finished reply that quotes a usage limit message, such as a review of code about limits, stays a normal reply.
  Before, the lane became `rate-limited`, its account was marked at its limit and the turn ran again on another. A
  limit message counts in a reply only at the start of its last line; one at any depth of an error's data, or a code
  of the record's new `limit_errors` (Codex's `usageLimitExceeded`), counts too, with the first reset time still ahead
  that shed can read; text that is no time is not told, and a past reset no longer frees the account at once. An error
  that says the login is required, or whose message holds a login line of the record, stays a login error, whatever
  its data holds; a login line deep in the data marks no account. Protocol 14: `agents` records carry `limit_errors`,
  left out for an older client (#961).

## [0.5.1] - 2026-12-26

### Added

- Releases also have `shed-aarch64-unknown-linux-gnu`, for arm64 Linux, such as a Linux container on an Apple silicon
  Mac. `shed self-update` picks it there (#912).
- A machine can have its own SSH settings: `shed machine add NAME TARGET --ssh-config FILE` (`ssh_config` of
  `machine.add`) reaches it with `ssh -F FILE` in place of your `~/.ssh/config`, for the held link, `--on` and the account
  proxy's tunnel. `shed machine ls` shows it. The file must be yours, and no one else may write to it (#913).

## [0.5.0] - 2026-12-26

### Added

- A cloud lane can build a project whose `Cargo.lock` needs other git repos of this host: the commits it needs go to the
  VM with the code, and Cargo finds them at their usual address. List the repos in `[cloud] shared_repos`. A run that
  needs one that is not listed is refused, with its path, before a VM starts, also when it may fall back to the host
  (#924).
- A session now shows `model_used`, the exact model id of the agent's latest reply, beside `model`, the one that was
  picked. It is in the `session` event, `shed get` and `shed ls --json`, changes when another model answers, and is
  absent while it is not known: it is never filled in from the picked model. Claude says it, on ACP and on the stream
  driver; Codex, Gemini, Antigravity, Copilot 365, OpenCode and Pi do not, so they leave it out. A provider record adds
  an agent with a `[model_used]` table (#932).
- A command's (`execute`) `completed` or `failed` `tool_call` event now has its `output`: the last 8 KiB of what the
  command printed, as `text`, with `cut`, the bytes left out before it, when it was longer. It means the same on ACP and
  on the stream driver, and is absent when the command printed nothing or the agent gives nothing. It is only sent live:
  the server's event log in memory has it for a client that reconnects with `since`, a transcript never does. A provider
  record's `[command_output]` table says how an agent gives it. A failed Claude command on ACP now has its `exit_code`
  too, and Codex's pieces of a running command's output are no longer empty `tool_call` events (#942).
- An agent can ask a person a question, with choices and free text. `shed run --acp <agent> --questions` (`questions`
  of the `run` method, off by default) declares ACP's `elicitation.form`; each form is a `question` event and stays in
  `session.questions` while it is open, the lane is `blocked` with kind `question`, and `shed answer` (`acp.answer`)
  accepts it with values, declines or cancels it, by id when several are open. A `question_closed` event says how it
  ended, also when the agent, its turn or the lane withdrew it. The answered values go to the agent only: events,
  transcripts and logs name the fields. A lane without the flag declares nothing and behaves as before (#943).
- `shed send --steer` puts a message into the turn an ACP agent is running, so Codex, like Claude, reads it while it
  works; without the flag, `send` is as before. A client sets `steer` on `send` and gets a `steer` event that says what
  became of the message: `joined` the turn, `new_turn` when none could take it, or `failed` with the reason. shed never
  sends it twice. A session's `capabilities.steer` is now `true` for each agent that announces it (`_session/steering`);
  for any other the send is refused. Update the server with the client (#944).

### Fixed

- `shed send --draft-wait` now works on an ACP lane as on a PTY terminal: it sets how long a person's unsent line may
  hold the send, and `0` sends at once. It was ignored there, so the send always waited the default 60 s. A prompt sent
  over an unsent line is now a turn of its own, and the line stays as the person left it. A send that is refused leaves
  the lane's `reported` and `flow` as they were, so a sleeping lane is not called stuck: the server moves both only as
  it writes the prompt. Update the server with the client: a 0.4.0 server does not report `working` itself, so
  `shed wait --until done` right after a send to one can, rarely, match the turn before (#927).
- An account marked signed out is checked again by itself, for every provider and with no session on it, so a working
  login comes back into use: a minute after a session's login error, backing off to half an hour, and every half hour
  when the status command says signed out. Where the record has a usage probe, only a usage reading ends a session's
  login error. A check that a later one overtook no longer writes its old answer back.
- `shed account ls` says how old each row is, for every provider: a `CHECKED` column with the age of the last completed
  check, no usage window whose reset has passed, and a session's login error with its time and age. A balance probe that
  does not answer no longer counts as a check (#930).
- An account whose keychain item and credentials file differ reads `signed_in`, with a note about the file, while a usage
  reading shows its login works; it was `drifted`, out of use, and told to log in again. It still reads `drifted` when
  the login is not shown to work, and a `shed account login` that wrote only the file still fails (#930).
- A lane started with `--effort` now runs at that effort and shows it. The Claude and Codex adapters do not read the
  effort from their command line, so a lane ran at the agent's default whatever was asked, and `shed get`, `shed ls` and
  the `session` event showed `default` or another level. shed now also sets the effort in the ACP session, for every
  agent that offers it there, and again when the session is loaded after a sleep or a restart (#931).
- An expired login is noticed for every provider, not only Claude: ACP's login-required error ends the turn, or a session
  that cannot start or load, with an `auth:` note and marks the account signed out, so `auto` stops picking it. That
  includes an account that is only a key, which a later balance reading brings back. The Codex, Gemini and OpenCode
  records also know the text those agents gave for a refused login or key, in the new `auth_errors`: it counts only in
  an error, never in a reply that quotes it. An MCP server's login error no longer marks a Claude account (#933).
- A lane whose move to another account fails while it stopped a turn is `error` with the reason as its note; it stayed
  `working` with no turn open. A restart or a move also drops an approval still waiting, so the lane no longer waits for
  one whose agent is gone (#943).

## [0.4.0] - 2026-12-25

### Added

- `shed mcp` keeps MCP servers in one registry on the host, so a run no longer needs them passed each time. An ACP run
  now also reads the project's `.mcp.json` and `.agents/tools.toml`. It is refused if a server there runs a command
  (stdio) or reads a secret or an environment key, unless the run says `--trust-project`, or `--no-default-mcp` to skip
  the host's and the project's servers. A `--cloud` lane gets neither, unless it falls back to the host (#814).
- `shed run --cloud` runs an agent lane on a throwaway cloud VM: no real login on it, its calls signed by this host's
  proxy over a tunnel, its commits brought back by git before it is deleted. Off until `[cloud] enabled = true`
  (#896, #897, #898). Antigravity gets no answers there yet (#915).

### Changed

- `code grep`, `wait --output` and a script's `text.matches` take the `regex` crate's syntax: `(?i)`, named groups,
  `[[:alpha:]]` and `\p{L}` work, `\0` is now `\x00`, and a plain `{` is now `\{`. shed's limits on a pattern, and ASCII
  `\d \w \s \b`, stay. With `-i`, `code grep` also finds the non-ASCII case of a letter (#857, #867).
- A terminal's state now has one owner, the event log: each change is appended once, and `ls`, the terminal flow and
  the state file are folds of it. The state file (version 2) keeps the log's `seq`, so events count on past it after a
  restart and a client that reconnects with an old `since` gets a `reset`, not silence. Version 1 files are read once (#858).
- `shed-proto` and `shed-server` are now several smaller crates, so shed compiles sooner. The wire format, `shed-proto`'s names and the commands stay the same. A Rust program that used `shed_server::config` and the like finds them in `shed_host`.

### Fixed

- A self-update no longer ends the server when a process shed had just started still held the server's lock.
- Shed ignores invalid and reserved process IDs during terminal cleanup so a bad ID cannot stop unrelated sessions or services.
- An ACP turn keeps its reply when the next prompt is sent just before it ends; the reply was empty.
- `shed account login --token` saves the token when the login ends before its last output is read; it was lost.
- A label set while an ACP session starts is kept in the saved session's record.
- `shed account use <provider> --clear`, or a move to another account, holds when a status or limit check of the account is still running; the check put the old preference back.
- `shed self-update` reads a GitHub repo's releases (`https://github.com/<owner>/<repo>/releases`), and shed's own
  GitHub releases are the default source: the old default, the GitLab feed, stops at v0.2.5. A rate-limited or missing
  feed is `unreachable` with its reason. A `source` set in the config file is kept.
- A session whose agent counts tokens but sent no `usage_update` no longer shows a context window of 0 of 0: its `usage`
  leaves `used` and `size` out, and `shed top` shows `-`. Protocol 13: `AcpUsage.used` and `AcpUsage.size` are optional
  (`Option<u64>` in `shed-proto`); a client on an older protocol still gets them as 0, also in `read`'s events. The state
  file and the transcripts keep the 0s, so the release before still reads them after a rollback, and a window of 0 an
  older build saved shows as `-`.
- A debug or test build never runs the host's own `launchctl` or `systemctl`: it uses the one in `$SHED_SERVICE_TOOLS`, or fails before it writes a job file.
- `shed doctor` reports a job that launchd runs from another binary than its plist names, with the lines that repair it.
- An ACP lane that is `running` after its turn lists every process the agent left running in `reported.children`, each with its pid, parent pid, age and whole command, and its note counts the others (`+1 more`).
- `shed wait --output` matches a line the program printed just before it ended; it could answer `exited` with that line still unread.
- A handover or restart keeps the state it hands over: a save begun just before it could replace the state file with the older one.
- `screen.watch` with `since` sends only the changed rows when the screen changes just after the call; it could send the whole screen again.
- A Codex cloud lane starts every time: it ended with `selected workspace missing from routing discovery` unless the
  account's workspace list was late, because the VM's placeholder login named a workspace no account has.
- A cloud lane's report names the ref its commits are kept in while they cannot go on the branch, and drops it once they
  land, also when the lane is closed and the VM still had uncommitted changes.
- Several lines of plain text sent to an ACP lane with the `send` method (a client or a script) are one prompt; each
  line was a prompt of its own. `shed send` already did this. Text that starts with `RS` (`\x1e`) but is not whole
  frames is now `INVALID_PARAMS`. Any send to an ACP lane, also `shed send`, now waits while a person has an unsent line
  there, and then fails with `DRAFT_HELD`. The `send` method's `draft_wait` sets how long, as on a PTY terminal;
  `shed send` to an ACP lane always waits the default 60 s and ignores `--draft-wait` (#830).
- One corrupt line in a transcript no longer stops a session from being continued on another provider; it is skipped (#847).
- An `exec` that waits for a slot leaves the line when its connection closes; one sent to another `machine` still leaves
  it only at its `wait_s` (#848).
- The share of tokens read from the cache, a flow's next deadline and the sum of two costs no longer overflow at very
  large values (#836, #837, #852).

### Security

- In an account login's terminal, a link the terminal wraps across rows is redacted as one link. The rest of a secret in
  it, such as a sign-in token, could be shown on the next row. A link the program breaks into rows itself is still not
  joined (#838).

## [0.3.4] - 2026-12-23

### Added

- acp: fork a provider session into a distinct child on launch (#800)
- sessions: continue from bounded visible history on a fresh provider (#804)
- accounts: `usage.windows` carries both the 5-hour and 7-day quota windows for antigravity-acp, claude and codex (#817)
- ops: a crash log in JSONL and a heartbeat on `/status` (#815)

### Fixed

- acp: a long first prompt sent right after launch is no longer cut off at 1,024 bytes (#844)
- lane: a terminal redraw that would block is retried (#811)
- providers: local CLI paths are discovered, limits are kept and cancellation is bounded (#802)
- registry: usage history that could not be trimmed now shows up in the service log (#809)

## [0.3.3] - 2026-12-17

### Changes

- accounts: codex runs on a shed-owned CODEX_HOME with the sign-in and no AGENTS.md (#787)
- H3: heavy-command slots in shed (slot.take/free/ls/limits, shed slot run) (#788)
- client: list saved sessions and search authorized transcript events (#791)
- acp: set a listed model in session when the agent has no launch words for it (#793)

## [0.3.2] - 2026-12-16

### Changes

- lane: a turn-end copy of the agent's own program no longer keeps the terminal running (#781) (#782)

## [0.3.1] - 2026-12-16

### Fixed

- A status check that times out or does not start no longer marks the account signed out: it keeps its state, says why on its line, and is checked
  again a minute later, backing off to half an hour.

## [0.3.0] - 2026-12-14

### Changed

- Releases (signed binaries, `SHA256SUMS` and the crates.io publish) are made by the dispatch-only
  `.github/workflows/release.yml` on the GitHub mirror; the GitLab mirror is a push-only backup and GitHub runs no
  push or pull request CI (#757).

### Removed

- Protocol 12 drops the pre-flow wire fields and types (`TerminalInfo.state`/`State`, `Link`/`LinkState`,
  `machine.links`, `Account.state`/`AccountState`, `ProxyKey.state`/`KeyState`) and the shadow-week disagreement
  reporter (`flow.report` keeps its counts without `disagreements`); callers read `flow` and `machine.ls` (#722).

## [0.2.5] - 2026-12-12

### Changed

- The v-tag job that publishes all 13 shed crates to crates.io runs on the Mac mini's own runner instead of
  GitLab's shared runners, whose free minutes ran out and kept 0.2.4 off crates.io (#734).

## [0.2.4] - 2026-12-12

### Added

- A command tool call's final `tool_call` event (`completed` or `failed`, kind `execute`) carries `exit_code` when
  the agent reports one: from ACP's `rawOutput.exit_code` or `_meta.terminal_exit`, and from Claude's stream
  (`Exit code N` on a failed Bash call, 0 on one that ran). The field is optional: older clients ignore it and
  older events decode without it (#713).
- One list of MCP servers and CLIs for every agent: the new shed-tools crate parses a repo's
  `.agents/tools.toml` over its `.mcp.json`, and `run` takes the list as `tools` (`shed run --acp --tools FILE`).
  shed hands each agent the servers in the form it takes and routes the rest through `shed mcp proxy`; keys are
  only named (`secret:NAME`, `env:NAME`) and read when a server starts, never written to the agent's config.
  `tools.check` (`shed tools check --agent ID FILE`) says what an agent would get or lack, starting nothing, and
  `run` refuses a missing server or CLI with `TOOLS_MISSING` (#716).
- A terminal carries its run's `id` and its `flow`: `starting`, `running`, `asleep`, `done`, `exited` (shed is
  ending what its program left) or `gone` (nothing of it runs), with `since`, the row that put it there and
  `stuck` when a row gave up. Every change is a `flow` event and every escalation a `stuck` event. `run` takes
  `id` (the same id again answers the same run) and `replace` (`shed run --replace`: take the name from an
  `exited` or `gone` holder in the same call). `NAME_TAKEN` and `STILL_RUNNING` name the holder's state and run
  id, in the message and in `data`. Protocol 10 (#718).

### Changed

- When a program exits, shed ends the processes it left behind (SIGTERM, SIGKILL 2 s later) and its child
  terminals that do not outlive it. A finished terminal keeps its name until it is removed, expires 24 h after
  it is `gone`, or a `run --replace` takes it over. `machine.stats` counts terminals by flow state (#718).
- The server is the machine list's one writer: `shed machine add|rm` go through it (starting it if needed), and `machine.ls` / `shed machine ls` show each machine's flow (`added`, `up`, `offline`, `draining`, `key_changed`, `removed`), who last added or removed it, and its link's flow. A removed machine stays listed for 24 h; a hand edit of the config file is picked up within a minute and shown `by file`. Adding a taken name with another target now replaces its line. `PROTOCOL` 9 (#719).
- The account flow drives (protocol 8): `account.ls` and `account.status` give each account a `flow`
  (`signed_in`, `signed_out`, `at_limit` or `switched`, since when, the row, and `stuck` while an escalation
  stands). Moving `auto` runs off an account at its limit is the flow's `switch` action: tried again twice
  30 s apart, then `stuck: no-switch` when every account of that agent is at its limit. `state` stays, read
  from the flow, until the old fields go (#720).
- The key flow drives (protocol 11): each proxy key is bound to its run's id (`run`, sent as `run`'s `id`)
  and `proxy.keys` gives it a `flow` (`issued`, `in_use` or `ended`, since when, the row, and `stuck` while an
  escalation stands). A key ends only when the shed on its machine says that run is `gone` (or freed), or on
  `proxy.revoke`; a `run` whose answer was lost is looked for (`find`, tried again twice 60 s apart, then
  `stuck: key-unknown`) instead of revoked, and another run of the same name, a listing without the run, or
  an `rm` passed through the main host end nothing. `state` stays, read from the flow, until the old fields
  go (#721).

## [0.2.3] - 2026-12-11

### Added

- `shed account ls` shows a usage % for each signed-in Antigravity account: the fullest model quota, with its
  reset time in the JSON output; when it can't be read, USAGE stays empty and LINE says why. `auto` ranks
  Antigravity accounts by that headroom, as it does for Claude and Codex (#702).

## [0.2.2] - 2026-12-09

### Fixed

- The published crates require their dependencies with caret versions (`serde = "1.0.230"`, `anyhow = "1.0.104"`, …)
  instead of exact `=` pins, so a crate that depends on shed-client can take a newer serde (1.0.229 was yanked).
  Cargo.lock keeps shed's own builds exact, now on serde 1.0.230; `scripts/pins.py` fails a published crate that
  requires an exact version.

## [0.2.1] - 2026-12-08

### Added

- The agent records carry each harness's session know-how as data (protocol 7): `[session]` says where the
  brief goes, how each built-in (web, browser, memory, sub-agents, skills) is switched off, how the personal
  setup is hidden and how the harness is made to ask; `[calls]` says how its tool calls read. An app calls
  `Provider::session` for the options to start a session with and the gaps the harness cannot be told, and
  `Provider::class` to class a tool call. Claude, Codex and Antigravity have both tables; a host file replaces
  either. A client before protocol 7 gets the records without them (docs/acp/session-setup.md).
- shed remembers the models each ACP agent reported on each account (`models.ls`, `shed models ls [--agent]
  [--account]`), kept in the state folder across restarts, and refreshes a missing or day-old entry once a day
  by starting the agent on each ready account without a prompt (`probe = false` under `[models]` turns it off).
- ACP modes: a session keeps the modes its agent offers; `get` and the `session` event show the current `mode`
  and the `modes` (`[id, name, description]`, in the agent's order). `acp.mode` (`shed mode <name> <id>`) switches
  to one of them through `session/set_mode` and refuses an id not offered, or a session with no modes, sending
  nothing. A switch, by shed or by the agent, is a `mode` event and updates `session.mode`.

### Changed

- All 12 shed crates go to crates.io on each release, the program as `shed-cli` (its binary is still `shed`), so
  `cargo install --locked shed-cli` builds shed from source; the signed release with `shed self-update` stays the
  recommended install. Build it with `-p shed-cli` where `-p shed` was used (docs/releases/crates.md).

## [0.2.0] - 2026-12-07

### Added

- `shed skill ls|read`: the skills of a folder of `<name>/SKILL.md` files, for any agent, from the new shed-skills
  crate.
- shed-catalog, shed-skills and shed-secrets are published to crates.io beside shed-proto and shed-client; all five
  share the workspace's version, `0.2.0`.

### Changed

- shed has a logo: the shed mark and its PNG set, a start banner shown only on a terminal, and `⌂` as its one-char
  mark.

## [0.1.0] - 2026-12-06

### Added

- Every build carries its git sha: `shed --version`, `shed hello`, the server's ready line and `shed doctor` show
  `<semver> (<sha>)`. Client and server exchange a protocol number in `hello`; a mismatch (or an older server
  that sends none) fails at once with `client <sha> / server <sha>: protocol <a> vs <b>; restart shed serve`.
  `shed doctor` fails when the running server is another build than the binary, and `shed install` (and
  `scripts/install.sh` when the job is installed) restarts the server.
- Parent and child terminals: `shed run` inside a terminal (`$SHED`) records it as the child's `parent`
  (`--parent T` sets it, `--no-parent` clears it); `get`, `ls --json` and every event show it, and
  `ls --parent T` lists a terminal's children. When a parent's program ends or is killed its children are
  killed too, unless started with `--outlive-parent`. `shed wait --children all|any [T]` waits until no child
  is working, or for the next child that reports `done`, `blocked` or `error`, or exits. With `--notify` a
  child that blocks, errors or ends types one `[shed] <name> …` line into its parent (a prompt for an ACP
  parent), held while the parent reports `working`.
- `shed read --events [--json]` (`read` with `events`, paged by `before` and `n`): an ACP terminal's transcript
  as events, each with its `seq`; `tool_call` events carry ACP's tool `kind` when the agent sends one.
- An ACP terminal's screen (`attach`, the `shed watch` preview) draws its events readably: the prompt bold, one
  line per tool call with a status glyph, approvals, the plan as a checklist and the reply's markdown styled.
- One view of every machine: the server holds an SSH link to each configured machine (`shed connect` over
  `ssh`, retried every 5 s, backing off to 60 s), and `ls`, `events`, `get`, `read`, `send`, `keys`,
  `approve`, `cancel`, `kill`, `rm`, `state` and `model` work on `<machine>/<name>`; `run --on M` goes over
  the link. Every machine's events merge into the one stream under its `seq`, so `--since` resumes across a
  dropped link with none lost. `machine ls --json` and the `machine.links` method show each link (`up`,
  `reconnecting`, `down`, since when, why). Another version there is refused naming both. With no link up,
  `--on` uses one `ssh` per call as before.
- ACP agents hibernate when idle: after `$SHED_ACP_HIBERNATE_AFTER` seconds (default 600) with no turn and no
  waiting permission request, shed stops the agent's processes and reports `hibernated`; the next send starts it
  again and loads its session (`session/load`) before delivering it. `run --acp … --no-hibernate` keeps one
  running. Ten idle fake agents: 197,248 KiB awake, 77,568 KiB hibernated; claude-agent-acp: 502,700 KiB to
  8,064 KiB, waking in about 2 s.
- `shed run --acp … --mcp <file.json>` (the `run` method's `mcp_servers`): MCP servers in ACP's shapes (stdio,
  `http`, `sse`) passed to the agent in `session/new` and `session/load`. `http` and `sse` need the agent's
  `mcpCapabilities`, else the terminal ends as `error` naming the server; an unknown or malformed entry is
  refused by `run`. Env and header values stay in memory: the `session` shows them as `***` in its new
  `mcp_servers`, and a resume needs the list again.
- ACP slash commands: `available_commands_update` sets the `session`'s new `commands` (`[name, description,
  hint]`), one `session` event per change. Run one as a prompt `/name …`.
- cooee: pin shed at this release for `RunParams.mcp_servers` and `AcpSession.mcp_servers` / `commands`.
- ACP on the official async SDK (`agent-client-protocol` 5.0.0, on a tokio runtime the bridge owns): every ACP
  message is a typed SDK message, and an unknown `session/update` kind is shown and skipped. Events go to the
  server as notifications, batched, so a 1,000-update turn reaches a socket client about 3× sooner.
- `shed run --acp <id> --resume <session>` (the `run` method's `resume`) loads a session with `session/load`
  when the agent advertises `loadSession` (else the terminal ends as `error`). The replayed history's events
  carry `"replay": true`. A new `session` event, also kept as the terminal's `session` (saved across restarts),
  gives the session id, the current `model` and the `models` (`[id, name]`).
- `shed model <t> <id>` and the `acp.model` method switch the model through the agent's `model` config option
  (`session/set_config_option`; SDK 5 has no `session/set_model`).
- cooee: pin shed at this release for `run.resume`, `acp.model`, the `session` event and `TerminalInfo.session`,
  and `Event.replay` / `EmitParams.replay`.
- The ACP throughput bench (`scripts/bench-acp.sh`, CI job `bench-acp`): 1,000 updates through the bridge at the
  base and the head, failing over 10% slower, plus the head's 1,000-update replay time. Beside it a shed-only
  bench: the fake agent writes 10,000 canned updates at once (`fake_acp.py --canned`), timed per update through
  the bridge and the server, median of 9, also failing over 10% slower.
- `shed watch [--label k=v] [--on M]`: a full-screen live list of the terminals (a state dot, name, fleet,
  issue and role, age; grouped by machine and fleet; an exited one stays dim for 60 s) beside a read-only
  preview of the selected one's screen, at most 10 frames a second. ↑/↓ or j/k select, `/` filters by name
  or label, Enter attaches (`Ctrl+\` comes back to the same selection), `q` quits. Below 80 columns the
  preview is hidden. Plain ANSI escapes and raw mode; no TUI crate.
- `screen.watch {terminal, since}` streams a running terminal's screen: the full screen, then only the
  rows that changed, as runs of text with their colours, bold, italic, underline and inverse, plus the
  cursor, the scrollback length and the size; at most 20 updates a second. `terminal.input`,
  `terminal.keys` (`ctrl-x` works as `ctrl+x`) and `terminal.resize` (the watched terminal by default)
  send input; `terminal.readonly` makes a terminal read-only for one connection, which then gets
  `READONLY` for any input, keys or resize to it.
- `shed machine stats [--on M] [--since T]` and the `machine.stats` method: load per CPU, memory pressure,
  swap used, free disk on the state volume, CPUs, uptime and the terminals by state. The server keeps one
  sample a minute for 24 h (`stats.json` beside the state file); `--since` returns them. With `--on`, a
  machine that gives no answer within 5 s is reported offline with when it was last seen (exit 1).
- `shed install [--force]` writes the per-user job for `shed serve` (macOS: `~/Library/LaunchAgents/dev.shed.serve.plist`,
  RunAtLoad, KeepAlive, a PATH with `~/.cargo/bin` and `~/.local/bin`, logs to `~/Library/Logs/shed.log`;
  Linux: `~/.config/systemd/user/shed.service`) and prints the line that loads it; a file with other contents
  is refused without `--force`. `shed uninstall` prints the lines that unload and remove it. `shed doctor`
  checks the job file, that it is loaded, the socket, the server's version and the log, with a fix line
  for each failure (exit 1).
- Other agents' state escapes: Jan's OSC 9999 (`{"agentType":…,"state":…}`) sets the reported state
  (`waiting` reads as `blocked`) with `state_source: "jan-osc9999"`; garbled or unknown payloads are
  ignored. Each agent is one row in one table.
- `shed events --on <machine>` survives a dropped SSH link: each terminal seen gets a state line noted
  `machine: reconnecting`, the link is retried every 5 s (backing off to 60 s after 5 failures), a
  `machine: connected` line follows once it is back, and the stream resumes after the last `seq`. Names in
  that stream are `<machine>/<name>`.
- `shed serve` prints one line, `shed ready <version> <socket>`, to stdout once its socket accepts
  connections (it replaces the `listening on` stderr line). `serve --detach` and `run --autostart` wait for
  it and say whether the server exited first or was not ready within 10 s.
- ACP turns no longer hang: a reply or adapter error with one of the agent's known auth-failure lines (for
  `claude-acp`: `Failed to authenticate`, `OAuth session expired`) ends the turn as `error`
  (`auth: <the line>`) after a `reply` with `stop_reason` `auth_error`, and a turn that hears nothing from
  the agent for `$SHED_TURN_IDLE_TIMEOUT` seconds (default 120; a waiting permission request aside) ends
  as `error` (`no response`).
- Bounded terminal history: each terminal keeps at most 5,000 lines and 8 MiB of scrollback (was 10,000
  lines), dropping the oldest whole lines. Raw output is appended to `history/<name>.log` beside the state
  file, cut back to its last 8 MiB once it passes 16 MiB. After a server restart, `read` of a lost
  terminal and a kept terminal's new shell start from only the log's last 8 MiB (an incomplete UTF-8
  character at the cut is skipped). `just bench` also reports the history throughput.
- Machines over SSH (M3): `shed machine add <name> <ssh-target>`, `ls` and `rm` (kept in `config.toml`
  under `[machines]`), a global `--on <machine>` that runs the terminal commands (including `attach`,
  `wait` and streaming `events`) on that machine through one `ssh <target> shed connect` (key login only:
  `BatchMode=yes`, a 10 s connect timeout, `ControlMaster=auto` where ssh supports it), and `shed connect
  [--autostart]`, which carries the protocol over stdin/stdout. A shed of another version on the machine
  is refused with the exact `cargo install` command to match it. With `--on`, `run` needs an absolute
  `--cwd`.
- ACP client mode (M2c): `shed run --acp <agent> [--policy allow|deny|ask]` runs any Agent Client Protocol
  (v1) agent as a structured terminal. `send` is a prompt, `approve` answers permission requests (state
  `blocked`), `cancel` (or `keys <t> esc`) cancels the turn, the state is `working` then `done` with the stop
  reason, `read` renders the JSONL transcript (prompts, one line per tool call, replies), and `events` gains
  `turn`, `text`, `tool_call`, `plan`, `mode`, `approval_request`, `approved` and `reply`. `shed agents
  [add|rm]` installs agents from the ACP registry, pinned. The protocol gains `emit`; a terminal carries
  `acp`. See docs/acp/.
- Events and resources (M2b): `shed events [--label k=v] [--since N]` streams `started`, `state`,
  `exited {code}`, `killed` and `resources {rss_mb, cpu_pct}` as JSON lines, each with a `seq`; `--since`
  replays from a ring of the last 1,000. `shed serve --sample S` (default 2) samples every process
  tree's memory and CPU; `resources` fires when either moves by more than 10 %. `ls` gains RSS and CPU
  columns, `get` a `resources` field, and `shed top` lists terminals by memory. The protocol gains
  `events`.
- State reporting and waiting (M2a): `shed state [<t>] working|blocked|done|error [--note]` (inside a
  terminal `$SHED` names it), the OSC escape `ESC ] 7501 ; state=<s>[;note=<n>] BEL` parsed from the
  output and kept off the screen, `shed wait <t> --until <state>… [--output RE] [--timeout S]` that blocks
  server-side and exits 0 on a match, 1 on exit and 124 on timeout, and `shed run --idle-after S` (report
  `idle` after S silent seconds until the program reports). The protocol gains `state` and `wait`; a
  terminal carries `reported` and `idle_after`.
- The `shed` CLI (M1c): `run`, `ls`, `get`, `read`, `send`, `keys`, `kill`, `rm` and `attach` (raw mode,
  `Ctrl+\` detaches, window resizes forwarded) as a thin client, `--json` on every command, a global
  `--dir`, `shed serve --detach` and `shed run --autostart`. The protocol gains `resize` and `attach`.
- `shed serve` (M1b): the per-user server on a Unix socket (mode 0600) speaking newline-delimited
  JSON-RPC 2.0 (`hello run ls get read send keys kill rm`), unique names and `k=v` labels, a state file
  (atomic writes) that brings `keep` terminals back as shells in their cwd after a restart, and a
  same-version handshake (`SHED_VERSION`). `shed-proto` holds the types; `docs/protocol.md` is
  generated from them. launchd/systemd user-job templates in `dist/` (docs/service.md).
- `shed-core` terminals (M1a): programs on real PTYs, a VT screen model with bounded scrollback,
  named keys, and process-tree kill (SIGTERM, a grace period, SIGKILL) with per-tree RSS/CPU.
- The workspace skeleton (M0): `shed hello`, `--help`, `--version`, and every CI gate.
- ACP usage carries the turn's and the session's input, cache-read, cache-write and output tokens (`usage.turn`
  and `usage.total` in `get` and the `usage` event) when the agent's prompt responses report them, as
  `claude-acp`'s `_meta.quota` does; `shed top` shows the last turn's cache-read share as `CACHE`.
- A provider record's `[cache]` gives the prompt cache's lifetime on a plan and on an API key and the variables
  that mean an API key; an ACP lane hibernates after 600 s or that lifetime, whichever is shorter (unless
  `$SHED_ACP_HIBERNATE_AFTER` is set), `get` shows `session.cache_likely` (`warm` or `cold`) while idle and
  `shed top` shows it as `CACHE-LIKELY`; `shed model` after a turn says the switch drops the prompt cache.
- Agent facts are data: each agent's limit and login-expired lines, hook table, login, status and logout
  commands, config-folder and settings variables and effort flags are one TOML provider record, built in
  from `crates/shed-server/src/providers/<name>.toml` and overridden key by key, or added, by `<name>.toml`
  in `providers/` beside the config file, without a rebuild. `shed doctor` names a bad user file, which is
  skipped. `shed agents --json` and the new `agents` method list each record (with its `source`) beside the
  installed adapter (now under `installed`); `agents.match {id, text}` applies an agent's limit and auth
  rules to a caller's text. See docs/acp/provider-records.md.
- cooee and drover: read program facts from `shed agents --json` in place of their own copies.
- `shed top` and `shed ls` show an ACP terminal's agent state (`working`, `done`, `hibernated`, …) as STATE.
  `top` splits an ACP terminal's memory into AGENT (the bridge, adapter and agent as the turn began) and WORK
  (what it started), kept as `resources.agent_mb` and `work_mb`, and ends with a totals line. `shed top <t>
  [--full]` lists that terminal's processes over 50 MB: pid, memory, CPU, age and the command's name (the
  whole command line with `--full`).
- `shed run --mem-max <size>` (or `$SHED_MEM_MAX` on `shed serve`, off by default) limits a terminal's process
  tree. On Linux with a user systemd that has the memory controller the program runs in its own scope with
  `MemoryMax`; elsewhere, two samples over ends the largest process the agent started, never the agent. Each
  is a `mem-limit` event and a note to the parent; `get`, `ls --json` and `top` show the limit, and
  `shed doctor` says which mechanism the host uses.
- `shed run --acp … --warm` keeps one ready spare session per recipe (agent, command, folder, policy, MCP
  servers, meta, size): the next `--warm` run of that recipe takes it, renamed to its name and labels, with
  `session.ready_ms` 0, and a new spare starts. Spares are listed as `.warm-N`; `$SHED_WARM_MAX` (default 2)
  caps them and `$SHED_WARM_IDLE` (default 600 s) kills one nobody took.
- `shed ls --json` and `get` show each ACP session's start-to-ready time (`session.ready_ms`) and its first
  prompt's time to the first reply chunk (`session.first_token_ms`); `shed agents --json` gives each agent's
  `medians` of both over its last `$SHED_MEDIAN_OF` (default 20) sessions.
- ACP permission requests by id: `approval_request` carries its `id` (the agent's JSON-RPC request id) and ACP's
  `toolCall` as `call` (without `content`); `shed approve <t> <option> --request <id>` (the bridge's
  `{"approve": …, "request": …}` line) answers that request, and without it the oldest as before. `tool_call`
  carries ACP's `locations` (paths) and `raw_input` (left out over 4 KiB). All additive.
- CI publishes signed, notarized builds after green pushes: `build-<sha7>` releases from main and
  `build-staging-<sha7>` prereleases from staging, for macOS (arm64) and Linux (x86_64), with `SHA256SUMS`
  (docs/releases/workflow.md).
- `shed self-update` follows main's releases: it reads main's head, downloads that commit's `build-<sha7>` asset,
  checks it against `SHA256SUMS` and its `--version`, asks serve whether the new build can take over, swaps the
  binary and hands serve over without dropping terminals. No release yet, a bad checksum, another build or a
  refused check leave the binary and serve as they were; staging releases are never installed. `--dry-run`,
  `--pause` and `--resume`. `shed install` also installs the 5-minute job (`dev.shed.update`, or the
  `shed-update.timer` user timer), and `shed doctor` has an `update` row. `shed wait` and `shed events`
  reconnect when a handover closes their connection.
- `shed serve` can hand over to a new build in place: the `handover` method checks the binary
  (`handover.check`), then replaces the server on the same process id, keeping the socket and every
  running terminal, ACP sessions included, with its screen, children and exit statuses. Clients see their
  connection close and reconnect; an `events` reader with an older `since` gets `reset`. A refused check or
  a failed exec leaves the server serving as it was.
- The stream driver (off by default): a provider record with `driver = "stream"` and a `[stream]` table runs
  its lanes on the agent's own JSON-lines mode instead of its ACP adapter, read by a line format in
  `providers/<wire>.rs` (the first, `plain`, reads shed's own values). A lane goes to it only when it can be
  served whole (the policy has flags, so never `ask`; the command is the adapter or none; every `--meta`
  option has a flag); else it stays on ACP and its first line says why. A caller's wrapper around the adapter
  is kept. shed makes the session id; a cancel or a model switch stops the agent and the next send resumes
  it; MCP servers go through a private `sessions/<id>.mcp.json` removed at the agent's first line.
- Claude can run on the stream driver: `claude`'s own stream-json mode with shed's bridge, no Node adapter
  (about 120 MB less per awake lane). It is off by default; a host turns it on with `driver = "stream"` in
  its own `providers/claude.toml`. Lanes with policy `ask`, another command or an unmapped `--meta` option
  stay on ACP. What a client sees differently is in docs/acp/stream-driver.md.
- `read` returns a `cursor`, and `read` with `since: <cursor>` returns only what is new: the lines that
  scrolled off since, then the screen only when it changed (`changed`). Lines scrollback dropped before
  they were read are counted in `lost`. ACP terminals take `since` for their events by `seq`.
- `shed-client`, the one client for shed's socket: the handshake, a pool of idle connections with a call
  timeout, the typed calls and the streams, blocking and with no async runtime. shed's own CLI, machine
  links and ACP bridge run on it. A server shed cannot speak to is named in one `SHED_VERSION` line that
  says which side to update.
- The agent records live in a crate of their own, `shed-catalog`, which an app reads with no server running:
  built in, under the host's files, under the app's own rows, merged key by key. Records gain `install`,
  `token_var`, `models` (moved up from `[stream]`), `model_args`, `model_env` and `[stream] effort`, and
  `Provider::pick` turns a model and an effort into the words or variables for the driver that runs. A
  gemini record is built in, and claude's efforts include `max`. Protocol 4: `Stream.models` moved to
  `Provider.models`.
- `run` takes a `model`, an `effort` and an `env` (`shed run --model --effort --env K=V`): the server turns
  the model and effort into the agent record's words or variables for the driver it picks, and gives the
  variables to the program. Their values stay in the server's memory: not in `get`, `agents`, events, logs
  or the saved state. `warm` takes no `env`, and `model` and `effort` need `acp`.
- `shed skill --to <dir>` writes the shed-client skill (`SKILL.md` and its compiled examples) to
  `<dir>/shed-client/`, and `shed_client::fake` (the `fake` feature) is a test server on a real socket for
  apps that use the client.
- `shed code outline FILE` (`code.outline`, with `machine` over a held link): a file's functions, types,
  sections and blocks in file order, each with its kind, name, line range and depth, by line rules for Rust,
  TypeScript/JavaScript, Python, Markdown and TOML and by indentation for other files. Over 2,000 symbols or
  256 MiB it is the new error `LIMIT`, naming the limit, its value and the file.
- `shed file read --lines N-M` (`file.read` with `lines`) returns just that span of lines.
- `shed code grep [-F] [-i] [-w] [--count] [--hidden] [-g GLOB]… PATTERN [PATH]` (`code.grep`, with `machine`
  over a held link): the matching lines under a folder, grouped by the function or type that holds each one,
  files in name order. The walk keeps to `.gitignore` (the root's, every folder's, the folders' above it up to
  the repository's top) and `info/exclude` (also through a worktree's `.git` file), skips `.git`, dot names
  without `--hidden`, symlinks and binary files. Over 20,000 files, 250 rows, 256 MiB or 10 s is `LIMIT`; a
  matched line over 4,096 bytes comes back `clipped` with its full `length`.
- `shed code find [--top N] [--hidden] [-g GLOB]… 'WORDS' [PATH]` (`code.find`, with `machine` over a held
  link): the files under a folder that best answer the words, best first, the top 10 (at most 50) of a stated
  total. Each names its score, short reasons (`name is pattern`, `path has lane`, `lines: wait 89`, `a test`)
  and at most 5 symbols whose name holds a word. The walk and its limits are `code grep`'s.
- The server's `script` method runs a program in shed's JavaScript subset beside the terminals: reads are
  called as they are, and every call that acts is first asked of the guard named in `[script]` of the
  config file (refused when none is named); the reply lists every acting call with its result.
- `shed script -f <file>` and `shed script -` send a program to the server and print its logs and result;
  `--check` only parses and compiles it, and `shed --on <machine> script` runs it there over a connection
  of its own that ends with the run. `shed connect` now ends when whoever reads its output is gone, so a
  script whose caller dropped the SSH session stops. `skill/script/` is the skill doc, with the methods list
  generated from the protocol.
- `shed account add|ls|login|status|rm` and the `account.*` methods: shed keeps one config folder per account
  on the main host (made empty, or an existing one adopted by link), an optional 0600 setup token beside it, and
  what the status command last said; the login runs on a redacted screen. `shed doctor` reports a signed-out
  account, a folder holding a setup, and a token file's age and mode.
- `shed run --acp <id> --account <name>` (`run`'s `account`) runs the agent on one of shed's accounts: its
  folder set, its setup token too while its own login is signed out, and none of the record's `scrub` or API-key
  variables inherited from shed; a caller `env` that sets one of them is refused. `get` shows the `account`, an
  `account` event says which one it started on, and the token is in no log, event, state file or hibernated
  session. This reverses "shed never handles provider credentials" (docs/accounts/accounts.md). Protocol 5.
- `shed run --acp <id> --account auto` runs on the provider's signed-in named account with the most headroom
  (never `default`), and when the lane hits a usage limit shed marks that account limited, copies the session's
  files to the next account, starts the agent there on the same session and sends one prompt to go on (an
  `account` event with `was` and `why: limit`). `account.ls` lists each provider's accounts in the order `auto`
  picks, with `runs` and `limited_until`, and reads a stale usage again in the background; accounts with a run
  are read every `usage.fresh` seconds. A run on a limited account is refused `ACCOUNT_LIMITED`; `auto` with
  every account signed out is `ACCOUNT_SIGNED_OUT`.
- A run on another machine can use an account: shed gives it a key for that one run, never the token, and the
  token proxy on the main host signs its calls; `shed proxy keys|revoke` list and stop the keys, and
  `shed account login --token` saves an account's setup token from the login screen.
- The machine, file and process APIs an orchestrator needs to run work on other machines through shed:
  `file.write` takes a `mode` (set before any byte is written), `exec` an `env` (kept in memory only);
  `machine.links` reports each link's `down_since`, the shed there (`hello`) and the machine's `os`, `arch` and
  `home`; `machine.stats` adds free and total memory, pages swapped out, the volume's size, `top` (the
  processes using the most CPU and memory, each with its terminal) and `machine` (ask over the held link);
  `terminal.procs` gives a terminal's process tree (`shed top <terminal>` now uses it, also with `--on`);
  `machine.add` and `machine.rm` do what `shed machine add|rm` do, and adding the same pair twice is one machine.
- Client releases: after a green push to main the release workflow tags `client-v<PROTOCOL>.<n>` when
  `shed-proto`, `shed-client` or `shed-catalog` changed since the last such tag, so clients can pin shed's client
  crates by tag (docs/releases/client.md). Starting the workflow by hand is a dry run that prints the tag it would push.
- Keychain and credentials-file drift: `account.status`, the status beat (every account, `default` too) and the
  end of `shed account login` compare the sha256 of an account's keychain item (read from shed serve's own
  session) with its `.credentials.json`, in memory. When both exist and differ the account is `drifted`: its
  line names the `shed account login` to run, `shed account ls` and `shed doctor` show it, and `auto` skips it.
  A keychain that cannot be read leaves drift `unknown`. A provider record's new `[credentials]` table holds the
  file, the keychain service and its per-folder suffix.
- `shed account use <provider> <name>` (`account.use`): the owner's switch. It makes a ready named account the
  one `auto` picks first and moves every live ACP or stream lane on `auto` or `default` to it, copying the
  session and loading it there; a rate-limited or mid-turn lane gets one prompt to go on. `--clear` drops the
  preference, and `account ls` shows it.
- The flow tables run in shadow beside today's code: where they disagree, a line goes to `flow-shadow.jsonl`
  beside the state file; `shed flow report` (`flow.report`) shows rows fired, facts never seen, stuck rows and
  the disagreements by class, and `shed doctor` counts the last 24 h's.
- `shed_client::fake::Server` is a scriptable test double: per-method handlers over a shared `World`, built-in
  `run`, `get`, `ls`, `kill`, `rm`, `send`, `state`, `exec`, `file.read` and `file.write`, cued agent replies,
  live `events` streams a test pushes to until it closes them, `restart` and a forgotten ring (`reset`).
- cooee: pin shed at this release to swap its own fake of shed for `shed_client::fake`.
- `machine.stats` reports macOS's memory pressure level as `mem_level` (`normal`, `warn` or `critical`), now and in
  `history`, and every process row in it and in `terminal.procs` carries `cpu_ms`, its CPU time, so two reads give a
  CPU share.
- The `shed-secrets` crate, one secret store for shed, cooee and drover: Keychain items on macOS (a signed program
  only, every call limited to 5 s), 0600 files elsewhere (a wider one is not read). `shed secret set|ls|rm` and
  the `secret.*` methods keep shed's own; no method returns a value. `shed doctor` reports a wide file, a locked
  Keychain and an unsigned shed. Client tags carry the crate.
- `install.find`, `install.ls`, `install.stage`, `install.swap` and `install.back` move a release of shed's own
  binary or of the tool the client named at `hello` (`tool`), on the main host, and refuse any other binary with
  `NOT_OWN_BINARY`; `shed install ls` shows shed's live, staged and previous builds. Self-update runs on the same
  code, and a deferred pass now keeps the checked `<binary>.new` for the next one.
- `run` and `exec` take a `sandbox` (`--sandbox <json>`): the command, or an ACP terminal's agent each time its
  bridge starts it, runs inside `srt` with rules shed writes on that machine (the caller's folders and hosts,
  the agent record's new `[sandbox]`, and shed's own denies of home, `~/.ssh`, its state, config and socket). No
  `srt` there is the new `SANDBOX_MISSING`. A sandboxed command reaches only the new inside socket
  (`SHED_SOCKET`), which serves `hello`, `heartbeat`, `state` and `emit` (docs/hosts/sandbox.md).
- Codex accounts report their usage windows (`5h`, `7d` or `30d`, used % and reset) like Claude's, read from
  `codex app-server`'s `account/rateLimits/read`; `auto` and the switch on a limit use them. Antigravity has no
  way to read its windows per account, so it reports none.
- API-key accounts' tokens and cost this month: each lane's usage on a key-only account adds to the account's
  `spend` (`month`, `tokens`, `cost`) in `account.ls` and `account.status`, priced by the event's own cost,
  else the record's new `[price]` table, else `"unknown"`. The totals survive a restart and start again each
  month, in the machine's local time (docs/accounts/spend.md).
- An API-key account whose lanes report no tokens counts its month's cost from its balance's drops between
  readings; the account's `spend.source` says `usage` or `balance`. Built-in `opencode` and `pi-acp` records run
  on a `deepseek` key account with no user file (OpenCode's model through `OPENCODE_MODEL`). Every record has an
  `id`: the built-in `deepseek` one says it, and a user file without one takes its file's name.
- `caller = true` in a host's `providers/claude.toml` starts claude lanes, on the ACP adapter and the stream
  driver, with `CLAUDE_CODE_ENTRYPOINT=shed`; off in the shipped record (A/B in `docs/accounts/caller-ab.md`).
- Each login's usage reading carries `extra`: whether the account draws paid extra usage now. A Claude lane's
  `rate_limit_event` becomes a `quota` event that updates its login's reading, and Claude's probe asks Claude
  Code's `get_usage` control request (no model call) instead of reading `/usage`. A probe that reads no window
  leaves no reading, never the old one.
- `shed account login <provider> <name> --remote` (`account.login` with `remote`) signs in from any device: no browser
  opens on the host, the sign-in link (and a one-time code) comes back unredacted, and the answer goes back with
  `account.answer` (the CLI asks for it): pasted into the login for claude, fetched on the host as the localhost
  callback for antigravity-acp, none for codex's device-code login. Each provider's way is its record's
  `[remote_login]` (docs/accounts/remote-login.md).
- Agents carry a display name and icon: `shed agents add` keeps the ACP registry entry's `name` and `icon`, a
  provider record's `name` and `icon` keys set or override them (for a local agent the registry does not list),
  and `shed agents` and the `agents` method's `AgentInfo` show the resolved `name` and `icon`. Agents installed
  earlier take the registry's on the next `add`; an old `agents.json` loads as before.
- Provider records say how a persona's own config folder signs in: `[login_share]` (`link`, `copy` and
  `keychain_token`) names the sign-in files to share from the owner's `default_folder`, and nothing else. The
  built-in claude, codex and antigravity-acp records carry it with their `config_dir_var` (codex and
  antigravity-acp gain `default_folder`), and a new built-in `copilot-365` record has none: copilot-chat cannot
  move its folder. `shed agents --json`, the `agents` method and `Catalog::built_in` show it.
- A provider record's `[execute]` table names the `rawInput` keys of an `execute` tool call that carry its
  command and its folder (`command_keys`, `cwd_keys`); the built-in ACP records set them, a file in
  `<config>/providers/` replaces them, and `shed agents --json` shows them under `provider.execute`.
- ACP session stats: `session.stats` on `get`, `ls --json` and the `session` event sent as each turn ends
  carries `turns` (prompt turns completed) and, for the last turn and the session, the time spent
  `generating_ms`, in `tools_ms` and `waiting_ms` (asks, usage limits), and `output_rate` (output tokens per
  generating second, with token counts). `shed ls` shows the session's rate as `TOK/S`.
- Account end dates: `shed account set <provider> <name> --ends YYYY-MM-DD` (`account.set`; `--clear-ends`
  drops it). From the day before, `auto` skips the account for new runs, `shed account ls` shows `ending`, then
  `ended`, and the server warns once on its log. A sign-in from then on, or a later date, clears it.
- `label.set` changes a live terminal's labels (`k=v` sets, a bare `k` removes; `<machine>/<name>` on a linked
  machine); `ls`, `get` and a new `labels` event show the change. Each terminal now carries a `source` the server
  stamps from the running client's `hello` (its new `client` name, else its tool, else `unknown`); no client can
  set or change it, and `run` drops a `source` label.
- A session record now keeps its terminal's `labels` (from `run`, then each `label.set`) and its `source`; records
  written before have neither. The new `sessions.ls` method lists the records `shed agents sessions` prints,
  filtered by `agent`, `labels` and `source`. How long records are kept is `keep_days` of `[sessions]` in the
  config file (default 30); `$SHED_SESSIONS_KEEP` still applies when the config file does not set it.
- Attachments in a prompt: `upload` saves a file for a terminal in chunks (in its own folder, deleted by `rm`;
  `$SHED_UPLOAD_MAX`, default `1G`), and `send`'s `attachments` names uploads by handle. An ACP agent gets each
  as an `image`, `audio` or embedded `resource` block when it declares support (image and audio up to 5 MB, text
  under 1 MB), else a `resource_link` to the saved file; a PTY terminal gets the paths after the text.
- `acp.set` changes a running ACP session's `effort` or `policy`. A change the session can make live is made at
  once: the policy on the ACP driver, and the effort when the agent offers a `thought_level` config option.
  Any other change answers `restart_needed` and changes nothing. Called again with `confirm`, shed restarts the
  agent with the new setting and loads the same session. The `session` gains `effort`, `effort_live`, `policy` and
  `policy_live`.
- The new read-only `doctor` method returns the checks `shed doctor` prints, from the same code, as
  `{check, status, detail}` with `status` `ok`, `warn` or `fail`; `machine` asks a linked machine. It names
  files and accounts, never a secret's or token's value. `shed --json doctor` prints the same list.
- `agents.install` installs or updates an agent for a local client, as `shed agents add <id> --update` does, in a
  terminal whose output is the progress; a machine link's connection is refused `LOCAL_ONLY`. `shed agents add
  --update` moves an installed agent to the registry's version, and `add` prints each step on stderr.
- `changes` (S8): one server-wide stream, beside the per-terminal `events`, of `account_added`,
  `account_state` (signed out, ready, limited, drifted), `account_removed`, `link_added`, `link_state` (up,
  reconnecting, down), `link_removed`, `secret_set` and `secret_removed`, each by name only: no token, key
  or secret value is ever in one. A Settings view subscribes once instead of polling.
- Each usage reading of a lane on an account now also adds its tokens and cost to a daily row per account and
  ACP agent, kept beside the month's spend. The new `account.usage` method returns the rows for a date range,
  filtered by `account` and `agent`. Rows are kept `keep_days` of `[usage]` in the config file (default 90).
- A session's `capabilities` says what its agent can do (images, audio, embedded context, resume, fork, close,
  steer, mode, effort, model, compact): an ACP session's from its handshake, a stream session's from the provider
  record's new `[capabilities]` table; a flag nothing states is left out.
- Start-phase events: a `phase` event (`spawned`, `ready`, `prompted`, `first_token`, each with `at_ms`) as a
  session starts and as each turn starts, from what the driver observes, on ACP and stream terminals (a PTY's
  spawn stays its `started` event). None is guessed from elapsed time.
- A Claude stream session's subagent work now reaches clients: its text, tool calls and plan come through as
  ordinary events with `parent_call` set to the id of the tool call that started the subagent; it never ends
  the turn, counts toward the session's usage or changes its model.
- `account.*`, `agents` and `agents.match` take `machine`: the call runs on that linked machine against its
  own accounts and records (`shed account … --on <machine>`, `shed agents --on <machine>`). A token or browser
  login there keeps the credential on that machine; nothing about the account is copied to the caller.
- Tagged, signed releases (#637): a `v<semver>` tag on main that matches the `Cargo.toml` version runs the release
  pipeline, which signs `SHA256SUMS` into `SHA256SUMS.sig` with `ssh-keygen -Y sign` (namespace `shed-release`).
  Check a release with `ssh-keygen -Y verify -f release/allowed_signers -I shed-release -n shed-release -s
  SHA256SUMS.sig < SHA256SUMS`. A tag off the version, or a failed signing, publishes nothing.
- shed-proto and shed-client are published to crates.io (`shed-client = "0.1"`) with their own SemVer versions,
  apart from the wire `PROTOCOL`. `shed_client::check_protocol` is the one protocol check a client reads, and the
  compatibility window is in shed-client's README.

### Changed

- `shed serve` saves its state file at most twice a second, compact and off the registry lock, and at once on
  shutdown; `run`, `kill` and `rm` still answer only once the change is on disk. An ACP terminal's slash
  `commands` and `models` are no longer saved (the agent resends them). Exited terminals are dropped from the
  list a day after they end (`$SHED_PRUNE_AFTER` seconds of `shed serve`); their logs stay until the next start.
- Release builds use fat LTO, one codegen unit and a stripped binary: 4.0 MB instead of 8.0 MB on macOS arm64.
- `shed events --on M` with no held link is one plain stream over `ssh`: the client-side reconnect and its
  `machine: reconnecting` / `machine: connected` lines are gone; the server's held link does the reconnecting.
- The ACP path is faster per update: the bridge reads a text chunk straight from the agent's JSON instead of
  the SDK's types, writes its notifications without a `Value` between, and the server parses each request line
  once, straight into a request, and reads params without copying them.
- The server runs on one tokio runtime: connections, streams and watchers are tasks instead of threads (20
  terminals and 50 `events` clients: 24 threads instead of 143). Events go to every client from one shared log,
  each client's new events written as one batch. The ACP bridge lost its two glue threads. The CLI and the
  protocol are unchanged.
- Server responses list object keys in field order instead of alphabetically (the SDK turns on serde_json's
  `preserve_order`). The JSON is the same.
- Renamed from berth to shed: the crates (`shed`, `shed-core`, `shed-proto`, `shed-server`), the binary,
  the socket (`shed.sock`), the state and config dirs, the service units (`dev.shed.serve`,
  `shed.service`) and the docs. Terminals get `$SHED`. The `hello`
  carries `product: "shed"`, so a berth client or server is refused with `SHED_VERSION` instead of
  half-working. OSC 7501 is unchanged.
- `shed-proto` no longer turns on serde_json's `preserve_order` or pulls in `schemars` for its users: the
  JSON Schema derives and `openrpc()` sit behind its `schema` feature, off by default. `shed` and
  `shed-server` turn both on, so `shed schema`, `rpc.discover` and the wire JSON are unchanged.
- `hello` checks a protocol range, not an exact match: shed speaks protocol 2 and still serves 1, answering
  a protocol 1 client in protocol 1's shapes. Each side's `hello` carries `oldest`, and `SHED_VERSION`
  names both ranges and which side to update.
- `shed agents add` installs an `npx` agent once under `agents/<id>/<version>/` with `npm install` and records
  `node <its bin>`, so no `npm exec` stays resident beside the adapter; `rm` removes the install. Agents
  recorded earlier as `npx -y …` keep working; `rm` and `add` move one to the new form.
- shed owns ACP sessions: each has a record and a transcript in `sessions/` beside the state file.
  `run --resume` replays shed's own transcript (the agent's replay is dropped), `agents sessions` lists shed's
  sessions without starting the agent, `rm` deletes a session's files, and sessions go
  `$SHED_SESSIONS_KEEP` days (default 30) after their last turn. `session.driver` is new (`acp`).
- Protocol 3: a client on protocol 3 that sends a request field its method does not document gets
  `INVALID_PARAMS: unknown field <method>.<field>` instead of the field being dropped; clients on
  protocol 1 or 2 are served as before. shed's own client needs a protocol 3 server, and a call an older
  server lacks fails with `SHED_VERSION` naming the method or field. `just protocol` fails a change that
  drops or retypes a method, field or type in `docs/shed.openrpc.json` without raising the protocol.
- `shed wait --output` takes groups `( … )`, alternation `a|b`, counts `{n,m}`, `\b` and anchors anywhere,
  on a matcher whose time is bounded by pattern size times line length. `(`, `)`, `|`, and `^` or `$` in
  the middle of a pattern are now operators; a construct shed lacks (lookaround, backreferences) is an
  error that names it.
- `shed install`, `shed uninstall`, `shed doctor` and `--autostart` write, load, remove and read the two user
  jobs through farrier-service. On Linux the units are named after the labels (`dev.shed.serve.service`,
  `dev.shed.update.timer`) and `shed install` removes the old `shed.service` and `shed-update.*`; on macOS
  the logs are `~/Library/Logs/dev.shed.serve.log` and `dev.shed.update.log`. `shed uninstall` unloads and
  removes both jobs instead of printing the lines, and `shed install` loads only a job that changed or is
  not loaded. The job templates in `dist/` are gone: their golden copies are farrier's `fixtures/units/`.
- `shed serve` no longer moves an ACP transcript from the old `acp/` folder to its session on upgrade:
  servers from before the sessions index (#183) upgrade through a release that has it.
- Agents run only over ACP (protocol 6): screen-driven terminal agents are gone. A provider record has no
  `[terminal]`, `[[rules]]` or `[hooks]` (a user file that still has one is skipped and `shed doctor` names
  it), `send` to a plain terminal types the text as before, `shed setup` and the `NOT_DELIVERED` error are
  removed, and the dsh-TUI record is dropped. Plain shells, `screen.watch`, `send`, `keys`, `read`, `wait`,
  `state` and `run --idle-after` are unchanged.
- An ACP lane gets its run options as one order from serve, sent with its terminal at its start, instead of an
  argument or `SHED_ACP_*` variable per option. `get` and `ls` show an ACP terminal's `cmd` as
  `shed acp-bridge -- <agent command>`; the agent no longer sees `SHED_ACP_RESUME`, `_MCP`, `_META`, `_JUDGE`,
  `_AUTO` or `SHED_SANDBOX`. Lanes started by the previous release keep running and close as before; one started
  in the moment between a self-update's binary swap and serve's handover exits at once and must be run again.
- Releases and the nightly soak run as drover pipelines on our hosts (`.drover/pipelines/release.toml`, `soak.toml`);
  a release publishes only after the owner approves its run card, and `scripts/client-tag.sh --tag` replaces `--push`.
- Self-update follows signed releases only (#638): a pass takes the newest `v<semver>` release on its channel, never
  main's head, and rejects one whose `SHA256SUMS.sig` does not verify against the release key built into shed.
  `[update]` in shed's config file sets `source` (http(s) or `file://`), `enabled = false` (no-op passes, no update
  job) and `pin = "<x.y.z>"`; `$SHED_UPDATE_REPO` is gone.
- Merge runs of the release pipeline no longer need `SHED_RELEASE_KEY` (#650): a tag on main runs
  `.drover/pipelines/release-tag.toml`, which alone signs a `v<semver>` tag's `SHA256SUMS`. The public release feed is
  the GitLab releases of gitlab.com/guyjrt/shed, which drover's mirror fills.

### Fixed

- One server per state file: `shed serve` holds a lock (`state.lock` beside the state file) for its life, so a
  second server is refused even when the first one's socket file is gone, instead of restoring the kept
  terminals twice and taking the socket. A killed server's lock goes with it. Two `run --autostart` at once
  share the one server that wins.
- `shed rm` also removes an ACP terminal's transcript, and `shed serve` removes the logs and transcripts of
  terminals its state file no longer names.
- `shed machine add|rm` writes the config through a temp file of its own, so writers running at once no longer
  fail on a shared one.
- `shed kill` of a terminal running an interactive shell no longer waits out the 2 s grace: a kill sends SIGHUP
  100 ms after SIGTERM (each with SIGCONT), so a shell ends at once and `shed serve` stops quickly. A program
  that handles SIGTERM still runs its handler first; one that ignores both is still killed after the grace.
- An out-of-memory kill of one terminal's process no longer stops the systemd unit and every terminal:
  the unit `shed install` writes has `OOMPolicy=continue` (`shed install --force` updates an older one).
  `--autostart` starts the installed job instead of a server outside it, and `shed doctor` flags a server
  that answers while the job is not loaded.
- `shed state` (and the agent hooks that run it) gives up after 2 s with a nonzero exit when the server
  accepts but never answers, instead of hanging; `$SHED_STATE_TIMEOUT` sets the seconds.
- An ACP or stream agent no longer inherits its lane's own variables (`SHED_ACP_HIBERNATE_AFTER`,
  `SHED_ACP_RESUME`, `SHED_ACP_MCP`, `SHED_ACP_META`), so a `shed serve` the agent starts, such as one in its
  tests, no longer picks up the lane's `--no-hibernate`.
- `shed events` no longer drops agent text chunks for a reader that falls more than 256 chunks behind
  but stays within the 4,096-event window: every chunk in the last 4,096 events is kept until it is read,
  and only a reader past that window is dropped, with a `lagged` line.
- One hung machine link no longer blocks the server: a quick call over a link (`ls`, `get`, `read`, `kill`,
  `state`, …) answers or fails `NO_LINK` within 10 s (an `exec` within its own timeout plus 10 s), and a link
  whose call got no answer is cut, so `machine ls` reads it reconnecting at once. `ls` asks every machine at
  the same time. A link's handshake gives up after 20 s instead of waiting for ever.
- `scripts/fake-link.py`, a fake `ssh` with latency, loss, stalls, hangs, cuts, a host gone, an address change
  and a host-key change, ships with each release as `shed-fake-link.py`; shed's machine tests run over it.
  `scripts/soak.py` times throwaway terminals on real machines against `ci/soak.toml`, nightly.
- A release of a main commit that lacks `scripts/fake-link.py` no longer fails: staging's release workflow skips
  `shed-fake-link.py` with a notice and still publishes the binaries.
- A claude killed mid token refresh no longer locks every later claude lane out: before an ACP start shed removes
  the record's `stale_lock` (`.oauth_refresh.lock`) from the login's config folder when it is empty and older
  than its window (60 s), and logs a `lock_cleared` event (path, size, age). A lock with content or a fresh one
  stays. `shed doctor` reports a stale one it finds.
- `shed self-update` run through a symlink installs into the file the symlink points to and leaves the symlink
  in place. When serve runs another binary than this one, the pass names both paths and swaps nothing instead
  of reporting `serve pending`. `hello`'s answer gains the server's `exe`.
- A large `exec` reply over a held link no longer drops the link on a loaded host: a server now builds and
  serializes replies off the threads that keep its timers, so its events heartbeat is not held behind them.
- Two machines that link each other no longer loop: a link is served one hop only, so its events and `ls` hold
  only the other server's own terminals, and names never grow (`a/b/a/...`) nor links flap.
- `machine ls` says why a link is down or reconnecting: the cut's cause, the event stream's end or ssh's last
  stderr line (e.g. `command not found: shed`); the reason stays until the link is up again.
