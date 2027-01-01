# shed protocol

<!-- Generated from crates/shed-proto by `SHED_BLESS=1 cargo test -p shed-proto --features schema`; do not edit. -->

Version: `0.7.0`, protocol `14`, oldest served `1`.

Newline-delimited [JSON-RPC 2.0](https://www.jsonrpc.org/specification) over a Unix socket, mode 0600:
`$XDG_RUNTIME_DIR/shed.sock` (macOS: `~/Library/Caches/shed/shed.sock`). One request per line, one
response per line; a request without an `id` is a notification and gets no response.

Every connection starts with `hello`. Any other method first is refused with `NO_HELLO`. Each side
sends its `protocol` and the `oldest` it still speaks: a server the oldest protocol it serves, a client
the oldest server protocol it accepts. A server on protocol N serves N and N-1 for one release window,
and answers an N-1 client in N-1's shapes: its `hello` result carries `protocol` N-1 and no `oldest`.
A field a method returns is never dropped while `oldest served` still covers a protocol that had it: it
stays, or `oldest served` is raised past that protocol so the handshake refuses those clients instead
of answering in a shape they can't decode (`scripts/protocol.py` fails the change). A client before
protocol 12 still gets `state`, read off `flow`: a terminal's `running` or `exited`, an account's
`signed-out`, `ready` or `limited`, a proxy key's `live` or `ended`. One before protocol 13 gets
`used` and `size` as 0 in a `usage` whose agent has not reported them, and one before
protocol 14 gets `agents` records without `limit_errors`, a key its decoder refuses.
Another product, or ranges that don't overlap, are refused with `SHED_VERSION: client <sha> protocol
<a>-<b> / server <sha> protocol <c>-<d>; update <side>` (a peer that sends no `product` shows as
`unnamed`, no `protocol` as 0, no `oldest` as its `protocol`).

A terminal, as `run`, `ls`, `get`, `kill` and `rm` return it: `id` is its run's id; `flow` is its place in the
terminal flow (`starting`, `running`, `asleep`, `done`, `exited` while shed ends what the program left, `gone` once
nothing of it runs) with `since`, `row` and `stuck` while a row gave up; `exit` is the
exit status (128 + N for signal N), `null` while running or when the program was lost in a server restart;
`pid` is set while running; `reported` is the state the program last reported (absent until then), with OSC
7501's `kind`, `progress`, `app`, `title` and `msg` when it sent them, an ACP lane's `children` (every process its
agent left running after the turn, with its whole command), or `stuck` while the program has left
input unread for over a second (`send`, `keys` and `acp.model` then fail, their input queued); `records` are
its OSC 7501 reports with an `id`, one per id; `idle_after` is set when the `idle` fallback is on;
`resources` is the process tree's memory (MiB) and CPU (percent of one core) at the last sample, while
running; an ACP terminal's `session` is its agent session (`id`, for `run`'s `resume`; the current `model`
and the `models`, `[id, name]`; `run`'s `mcp_servers` with each env and header value as `***`; the agent's
slash `commands`, `[name, description, hint]`; its last `usage`: `used` and `size` of the context window in
tokens, and the `cost` when sent); `parent` names the terminal that started it (absent without one), with
`outlive` and `notify` as `run` set them; `redacted` (a login's terminal) means `read`, `screen.watch`,
`wait`'s `output` and its events show its text with anything like a token as `[redacted]`, and `attach` is refused;
`account` is the account it runs on.

## Methods

### `account.add`

Make an account: an empty config folder of mode 0700 under `accounts/<provider>/<name>`, or with `folder` a link to that existing folder, adopted in place; a folder holding one of the record's `setup_files` is refused (`ACCOUNT_SETUP`). `token_file`, a file of mode 0600 on this host, is copied in as the account's setup token. The same call twice is one account. `machine` runs it on that machine against its own accounts and records, over its held link; `folder` and `token_file` are paths there and the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.add","params":{"name":"work","provider":"claude","token_file":"/home/user/claude-work.token"}}
{"jsonrpc":"2.0","id":1,"result":{"adopted":false,"checked_at":1762416000,"ends":{"on":"2027-01-01","phase":"ends"},"flow":{"row":"A1","since":1762416000,"state":"signed_in"},"folder":"/home/user/.local/state/shed/accounts/claude/work","line":"signed in · claude.ai (dev@example.com)","name":"work","preferred":true,"provider":"claude","runs":1,"setup":[],"token":{"expires_at":1793536000,"rejected":false,"saved_at":1762000000},"usage":{"extra":false,"read_at":1762416000,"windows":[{"id":"5h","resets_at":1762430400,"used_pct":12}]},"who":"dev@example.com"}}
```

### `account.answer`

The answer to the account's running remote login (`account.login` with `remote`), delivered the way its record's `remote_login.answer` says: `paste` types it into the login, `callback` fetches it on the host (only a `http://localhost:` or `http://127.0.0.1:` address); `none` takes no answer and is refused. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.answer","params":{"answer":"the-code-the-page-shows","name":"work","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `account.login`

The record's `login` in a redacted terminal `login-<provider>-<name>` with the account's folder set; a second call while it runs returns the same terminal. shed kills it after 600 s; when it ends shed runs `account.status`. `file_at` is when the credentials file was last written before it, the same for a call that joins it; `account.status` with it tells whether the login wrote only that file. With `token`, the record's `token.command` runs instead, and shed saves the setup token it prints, read off the unredacted screen, to the account's 0600 token file. With `remote`, the record's `remote_login.command` (else `login`) runs with `open`, `xdg-open` and `BROWSER` shadowed so no browser opens on the host, and the call waits up to 30 s for the sign-in link, and for the one-time code when the record has a `code`: the result carries them unredacted, and `answer` says how `account.answer` finishes it; the terminal stays redacted. `machine` runs the login on that machine, over its held link: its terminal comes back as `<machine>/login-<provider>-<name>`, a `remote` link comes back to the caller, `account.answer` with the same `machine` finishes it there, and a saved token or credential stays on that machine.

```json
{"jsonrpc":"2.0","id":1,"method":"account.login","params":{"name":"work","provider":"claude","remote":true}}
{"jsonrpc":"2.0","id":1,"result":{"answer":"paste","link":"https://claude.ai/oauth/authorize?code=true&state=abc","terminal":"login-claude-work"}}
```

### `account.ls`

The accounts, per provider `default` first, then in the order `auto` picks: what shed last read of each, its token's dates (never the token), the setup files its folder holds and the terminals on it. A reading older than the record's `usage.fresh` (without a usage or balance probe, or signed out and not drifted: half an hour) is read again in the background, as the server does by itself every minute. A session's login error sets `retry_at` too. While its keychain item and credentials file differ (`drift` is `drifted`), `flow.state` says whether it needs a login. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.ls","params":{"machine":"box","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":[{"adopted":false,"checked_at":1762416000,"ends":{"on":"2027-01-01","phase":"ends"},"flow":{"row":"A1","since":1762416000,"state":"signed_in"},"folder":"/home/user/.local/state/shed/accounts/claude/work","line":"signed in · claude.ai (dev@example.com)","name":"work","preferred":true,"provider":"claude","runs":1,"setup":[],"token":{"expires_at":1793536000,"rejected":false,"saved_at":1762000000},"usage":{"extra":false,"read_at":1762416000,"windows":[{"id":"5h","resets_at":1762430400,"used_pct":12}]},"who":"dev@example.com"}]}
```

### `account.rm`

The record's `logout`, then the account's folder (an adopted one: only its link), its token and its readings; refused for `default` and while its login runs. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.rm","params":{"name":"work","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `account.set`

Set a named account's end date (`ends`, `YYYY-MM-DD` in UTC; without it the date is cleared). From the day before it, `auto` picks the account no more (lanes already on it stay), `account.ls` shows it `ending`, then `ended`, and the server warns once per account and date on its log. A sign-in from then on (a login, or a newly saved token) clears the date; a later date moves it and warns again when that one nears. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.set","params":{"ends":"2027-01-01","name":"work","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":{"adopted":false,"checked_at":1762416000,"ends":{"on":"2027-01-01","phase":"ends"},"flow":{"row":"A1","since":1762416000,"state":"signed_in"},"folder":"/home/user/.local/state/shed/accounts/claude/work","line":"signed in · claude.ai (dev@example.com)","name":"work","preferred":true,"provider":"claude","runs":1,"setup":[],"token":{"expires_at":1793536000,"rejected":false,"saved_at":1762000000},"usage":{"extra":false,"read_at":1762416000,"windows":[{"id":"5h","resets_at":1762430400,"used_pct":12}]},"who":"dev@example.com"}}
```

### `account.status`

Run the record's status command and usage probe for the account now, and keep what they say. With `file_at` (a login's, once it ended) it fails with `ACCOUNT_SIGNED_OUT` when that login wrote only the credentials file and the keychain item still differs, with the command that writes both. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.status","params":{"name":"work","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":{"adopted":false,"checked_at":1762416000,"ends":{"on":"2027-01-01","phase":"ends"},"flow":{"row":"A1","since":1762416000,"state":"signed_in"},"folder":"/home/user/.local/state/shed/accounts/claude/work","line":"signed in · claude.ai (dev@example.com)","name":"work","preferred":true,"provider":"claude","runs":1,"setup":[],"token":{"expires_at":1793536000,"rejected":false,"saved_at":1762000000},"usage":{"extra":false,"read_at":1762416000,"windows":[{"id":"5h","resets_at":1762430400,"used_pct":12}]},"who":"dev@example.com"}}
```

### `account.usage`

Each account's tokens and cost per day and per ACP agent on this machine, from `from` to `to` (`YYYY-MM-DD`, both included), by day, then provider, account and agent; `account` and `agent` filter them. Each usage reading of a lane on an account adds to its day's row (its own cost, else its tokens by the record's `[price]`; `"unknown"` without either); a day is the machine's local date. Rows are kept `keep_days` of `[usage]` in the config file days (default 90); an invalid date is `INVALID_PARAMS`.

```json
{"jsonrpc":"2.0","id":1,"method":"account.usage","params":{"account":"work","from":"2026-12-01","to":"2026-12-07"}}
{"jsonrpc":"2.0","id":1,"result":[{"account":"work","agent":"claude-acp","cost":{"amount":1.42,"currency":"USD"},"day":"2026-12-01","provider":"claude","tokens":{"cache_read":900000,"cache_write":40000,"input":120000,"output":18000}}]}
```

### `account.use`

Make a named, ready account the provider's preferred one, which `auto` picks first while it is ready and not limited, and move every live ACP or stream lane of the provider on `auto` or `default` to it: the lane stops its agent (a busy one once its tool call ends), copies the session's `session_files` and loads the session on the account, now on `auto`; a lane that was mid-turn or rate-limited gets one prompt to go on. Refused for `default`, an unknown, signed-out, limited or set-up account. Without `name` it only drops the preference. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"account.use","params":{"name":"work","provider":"claude"}}
{"jsonrpc":"2.0","id":1,"result":{"moved":["lane-1"],"stayed":[{"terminal":"lane-2","why":"on named account home"}]}}
```

### `acp.answer`

Answer a form an ACP agent put to a person (the `question` event, open in `session.questions`; the lane was started with `run`'s `questions`): `accept` with `content`, each answered field's value by its id, `decline`, or `cancel`. `request` names the form by its id and may be left out while only one is open. An unknown id, a missing required field, a value that does not fit its field, or `content` without `accept` is refused with `INVALID_PARAMS`, and the form stays open. The bridge emits `question_closed` with the `outcome` and the ids of the answered fields; the values go to the agent only, never to an event, the session's transcript or a log.

```json
{"jsonrpc":"2.0","id":1,"method":"acp.answer","params":{"action":"accept","content":{"color":"blue","color_note":"a dark one"},"name":"agent","request":"q1"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `acp.mode`

Switch an ACP terminal's mode to one of its `session.modes`: its bridge asks the agent (`session/set_mode`) and emits `mode` with the new mode, kept as `session.mode`. An id the session does not offer, or a session with no modes, is refused with `INVALID_PARAMS` and nothing is sent.

```json
{"jsonrpc":"2.0","id":1,"method":"acp.mode","params":{"mode":"plan","name":"agent"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `acp.model`

Switch an ACP terminal's model to one of its `session.models`: its bridge asks the agent (`session/set_config_option`, the `model` option) and emits `session` with the new `model`.

```json
{"jsonrpc":"2.0","id":1,"method":"acp.model","params":{"model":"haiku","name":"agent"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `acp.set`

Change an ACP terminal's `effort` or `policy`, each one given. A change the session can make live (its `effort_live`, `policy_live`) is made at once: `live`. Otherwise nothing changes and the answer is `restart_needed`; called again with `confirm`, the bridge stops the agent once its turn ends, starts it with the new setting and loads the same session (its id and history kept): `restarted`. An effort outside the provider record's `efforts` or a policy the stream driver has no flags for is refused with `INVALID_PARAMS`. The bridge emits `session` with the new values.

```json
{"jsonrpc":"2.0","id":1,"method":"acp.set","params":{"confirm":true,"effort":"high","name":"agent"}}
{"jsonrpc":"2.0","id":1,"result":"restarted"}
```

### `agents`

Each agent shed has a provider record for or has installed, by id, as `shed agents --json` prints it: the record (its limit and login-expired lines, hooks and program facts), its `source` (`built-in` or the user file in `<config>/providers/` that adds or overrides it) and the installed adapter. A bad user file is skipped (`shed doctor` names it). `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"agents","params":{}}
{"jsonrpc":"2.0","id":1,"result":[{"icon":"https://example.com/fake.svg","id":"fake-acp","installed":{"cmd":["npx","-y","fake-acp@0.1.0"],"distribution":"npx","icon":"https://example.com/fake.svg","id":"fake-acp","name":"Fake Agent","version":"0.1.0"},"medians":{"first_token_ms":1900,"ready_ms":2500,"sessions":20},"name":"Fake","provider":{"agent":"fake","auth_errors":[],"auth_failures":["fake: login gone"],"balance":null,"cache":{"api":300,"api_vars":["FAKE_API_KEY"],"plan":3600},"caller":false,"caller_var":null,"capabilities":{},"config_dir_var":"FAKE_HOME","credentials":null,"default_folder":null,"driver":"acp","effort_args":["--effort","{effort}"],"efforts":["low","high"],"env":{},"execute":{"command_keys":["command"],"cwd_keys":["cwd"]},"icon":null,"id":"fake-acp","install":"npm install -g fake-agent","limit":["fake: limit hit"],"login":"fake login","login_share":null,"logout":"fake logout","model_args":["--model","{model}"],"model_env":null,"model_used":null,"models":[["fast","Fast"]],"name":"Fake","price":null,"proxy":null,"quota":{"cache_read":"cachedInputTokens","cache_write":"cachedWriteTokens","input":"inputTokens","output":"outputTokens","path":["quota","token_count"]},"remote_login":null,"resets":["back at "],"sandbox":null,"scrub":[],"session_files":[],"settings_var":null,"setup_files":[],"setup_ignore":[],"stale_lock":null,"status":"fake login status","status_read":null,"stream":null,"token":null,"token_var":"FAKE_TOKEN","usage":null},"source":"/home/me/.config/shed/providers/fake.toml"}]}
```

### `agents.install`

Install agent `id` from the registry, or update it to the registry's version, as `shed agents add <id> --update` does, in a terminal `agents-install-<id>`: its output is the progress, its exit code the outcome, and `agents` lists the result. A second call while it runs returns the same terminal. Only a local-socket client may call it, as it runs installers on the host: a machine link's connection (a paired or linked client) is `LOCAL_ONLY` and nothing runs.

```json
{"jsonrpc":"2.0","id":1,"method":"agents.install","params":{"id":"claude-acp"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["/usr/local/bin/shed","agents","add","claude-acp","--update"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":false,"labels":{},"name":"agents-install-claude-acp","pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"shed-desktop"}}
```

### `agents.match`

Apply agent `id`'s limit and auth rules to `text` (a pane's screen, a reply): the first line that says a usage limit was hit with its reset time, and the first that says the login expired, wherever they are in it. An ACP lane is stricter with a reply: there a limit counts only at the start of the last line. An agent with no record matches nothing. `machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.

```json
{"jsonrpc":"2.0","id":1,"method":"agents.match","params":{"id":"fake-acp","text":"working…\nfake: limit hit, back at 3pm."}}
{"jsonrpc":"2.0","id":1,"result":{"auth":null,"limit":"fake: limit hit, back at 3pm.","resets":"3pm"}}
```

### `attach`

Take over the terminal. After the response the server writes a redraw (clear, then the screen text) and the program's raw output, and closes the connection when the program's PTY closes. The client sends only notifications from then on (`terminal.input`, `keys`, `resize`); detaching is closing the connection.

```json
{"jsonrpc":"2.0","id":1,"method":"attach","params":{"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}
```

### `changes`

Stream server-wide changes: accounts added, removed or changing flow state, links added, removed or changing flow state (`down`, `reconnecting`, `up`, `slow`, `hung`), and secrets set or removed, each one line by name only, never a token, key or secret value. After the response the server writes one change per line as it happens, and never closes the connection; closing it unsubscribes. Nothing is replayed: read `account.ls`, `machine.ls` and `secret.ls` once after subscribing. Account states are checked after each `account.*` call and once a minute. A client more than 1,024 changes behind gets `{"jsonrpc":"2.0","method":"lagged"}` and the connection is closed; it subscribes again and reads the lists again. A connection that sent `heartbeat` gets `{"jsonrpc":"2.0","method":"heartbeat"}` lines when idle.

```json
{"jsonrpc":"2.0","id":1,"method":"changes","params":{}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `code.find`

The files under `root` that best answer `query`'s words, best first: the top 10 (`top`, at most 50) of a stated `total`. A word earns points in a file's name, its folders, its symbols' names and its lines; the sum is multiplied by the words that earned any and halved for a test. Each file names its score, short `why` reasons and the symbols that earned them. The walk and its limits are `code.grep`'s. `machine` searches there.

```json
{"jsonrpc":"2.0","id":1,"method":"code.find","params":{"hidden":false,"query":"job retries","root":"/home/user/project","top":2}}
{"jsonrpc":"2.0","id":1,"result":{"files":[{"lang":"rust","lines":49,"path":"src/job.rs","score":136,"symbols":[{"depth":0,"end":14,"kind":"struct","name":"Job","start":9},{"depth":0,"end":49,"kind":"impl","name":"Job","start":37}],"why":["name is job","lines: job 9, retries 4"]}],"searched":12,"total":1}}
```

### `code.grep`

The lines under `root` that match, grouped by the symbols around them, in name order. The walk keeps to `.gitignore` and `info/exclude`, skips `.git`, dot names without `hidden`, symlinks and binary files. A line over 4,096 bytes comes back `clipped` with its `length`. Over 20,000 files, 250 rows, 256 MiB or 10 s is `LIMIT`. `machine` searches there.

```json
{"jsonrpc":"2.0","id":1,"method":"code.grep","params":{"count":false,"fixed":false,"glob":["*.rs"],"hidden":false,"ignore_case":false,"pattern":"retries","root":"/home/user/project","word":true}}
{"jsonrpc":"2.0","id":1,"result":{"files":[{"count":2,"groups":[{"lines":[{"n":13,"text":"    pub retries: usize,"}],"scope":[{"depth":0,"end":14,"kind":"struct","name":"Job","start":9}]},{"lines":[{"n":42,"text":"        let retries = self.retries.min(budget);"}],"scope":[{"depth":0,"end":49,"kind":"impl","name":"Job","start":37},{"depth":1,"end":44,"kind":"fn","name":"run","start":38}]}],"lang":"rust","path":"src/job.rs"}],"matches":2,"searched":12}}
```

### `code.outline`

A file's functions, types, sections and blocks in file order, each with its kind, name, lines and depth, by line rules for Rust, TypeScript/JavaScript, Python, Markdown and TOML and by indentation for other files. Over 2,000 symbols or 256 MiB is `LIMIT`. `machine` reads it there.

```json
{"jsonrpc":"2.0","id":1,"method":"code.outline","params":{"machine":"box","path":"/home/user/project/src/job.rs"}}
{"jsonrpc":"2.0","id":1,"result":{"lang":"rust","lines":49,"path":"/home/user/project/src/job.rs","symbols":[{"depth":0,"end":14,"kind":"struct","name":"Job","start":9},{"depth":0,"end":49,"kind":"impl","name":"Job","start":37},{"depth":1,"end":44,"kind":"fn","name":"run","start":38}]}}
```

### `doctor`

The checks `shed doctor` prints, from the same code, each `check` (`job`, `loaded`, `socket`, `version`, `update`, `log`, `memory`, `provider`, `account`, `token`, `secrets`, `flows`), its `status` (`ok`, `warn` or `fail`) and its `detail`, with the fix when it is not `ok`. Read only; it names files and accounts, never a secret's or token's value. `machine` asks that machine, over its held link.

```json
{"jsonrpc":"2.0","id":1,"method":"doctor","params":{"machine":"box"}}
{"jsonrpc":"2.0","id":1,"result":[{"check":"socket","detail":"/run/user/1000/shed/shed.sock","status":"ok"},{"check":"account","detail":"claude/work signed out; fix: shed account login claude work","status":"fail"},{"check":"flows","detail":"1 stuck or unexpected flow row; see shed flow report","status":"warn"}]}
```

### `emit`

Emit one of an ACP terminal's structured events (`turn`, `text`, `tool_call`, `plan`, `mode`, `approval_request`, `approved`, `question`, `question_closed`, `reply`); its bridge (`shed run --acp`) calls this. Other events are refused.

```json
{"jsonrpc":"2.0","id":1,"method":"emit","params":{"event":"reply","name":"agent","stop_reason":"end_turn","text":"All 12 tests pass."}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `events`

Stream events. After the response the server writes one event per line (see Events) for the terminals carrying every one of `labels`, first those after `since` still kept (the last 4,096 events, and each terminal's last 256 `text` chunks before them), and never closes the connection; closing it unsubscribes. When events after `since` are gone it first writes `{"jsonrpc":"2.0","method":"reset","params":{"seq":N}}`: those up to `N` are lost. A client more than 4,096 events behind gets `{"jsonrpc":"2.0","method":"lagged","params":{"seq":N}}` and the connection is closed; it resumes with `since`. A connection that sent `heartbeat` gets `{"jsonrpc":"2.0","method":"heartbeat"}` lines when idle.

```json
{"jsonrpc":"2.0","id":1,"method":"events","params":{"labels":{"issue":"7"},"since":120}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `exec`

Run a program without a terminal in a process group of its own, `stdin` fed to it and `env` over the server's variables (kept in memory only), and answer with its exit code (128 + the signal when one ended it) and the exact bytes it wrote. The group is ended when the program returns or `timeout` seconds pass (`IO`); output over `REPLY_LIMIT` bytes is `IO`, never cut. `machine` runs it there, over the held link. `sandbox` runs it inside `srt` with those rules, as `run`'s does (`docs/hosts/sandbox.md`). `slot` runs it only once that slot is taken on the machine it runs on, held until it ends; not taken within its `wait_s` is `IO` and nothing ran.

```json
{"jsonrpc":"2.0","id":1,"method":"exec","params":{"cmd":["git","status","--short"],"cwd":"/home/user/project","env":{"GIT_PAGER":"cat"},"machine":"box","sandbox":{"hosts":["github.com"],"write":["/home/user/project"]},"timeout":30.0}}
{"jsonrpc":"2.0","id":1,"result":{"code":0,"stderr":[],"stdout":[32,77,32,115,114,99,47,108,105,98,46,114,115,10]}}
```

### `file.read`

A file's bytes, or with `lines` only that span's; over `REPLY_LIMIT` bytes is `IO`. `machine` reads it there.

```json
{"jsonrpc":"2.0","id":1,"method":"file.read","params":{"lines":{"end":3,"start":3},"path":"/home/user/project/CHANGELOG.md"}}
{"jsonrpc":"2.0","id":1,"result":[35,35,32,49,46,50,46,48,10]}
```

### `file.write`

Replace a file with `data`: written to a temp file beside it, then renamed over it, its mode kept, or `mode` when given (the temp file has it before any byte is written). `machine` writes it there.

```json
{"jsonrpc":"2.0","id":1,"method":"file.write","params":{"data":[49,46,51,46,48,10],"mode":384,"path":"/home/user/project/VERSION"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `flow.report`

Each flow's table counts (#309): its mode, the subjects it tracks, how often each row fired, the facts it never took, the `never` rows that fired and the `stuck` reasons, all kept in `flow-counts.json` since they were first kept. `machine` asks that machine, over its held link.

```json
{"jsonrpc":"2.0","id":1,"method":"flow.report","params":{"since":1762000000}}
{"jsonrpc":"2.0","id":1,"result":{"build":"4254d78","flows":[{"fired":{"T1":4,"T4":4,"T9":1},"flow":"terminal","mode":"drive","never_seen":["replace","expired"],"stuck":{"tree-left":1},"subjects":4,"unexpected":{}}],"since":1762000000}}
```

### `get`

One terminal.

```json
{"jsonrpc":"2.0","id":1,"method":"get","params":{"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}
```

### `handover`

Hand over to the binary the server was started from, which must be `build`: after the same check as `handover.check` it answers, waits up to 10 s for the other requests in flight, then replaces itself in place on the same process id, keeping the socket and every running terminal (screen, children and exit statuses). Every connection is closed: a closed connection means reconnect and ask again; `events` with `since` gets `reset`. A refused or failed handover leaves the server serving as it was.

```json
{"jsonrpc":"2.0","id":1,"method":"handover","params":{"build":"1a2b3c4"}}
{"jsonrpc":"2.0","id":1,"result":{"from":"4254d78","terminals":12,"to":"1a2b3c4"}}
```

### `handover.check`

Would the server hand over to the binary at `candidate`: it runs `<candidate> serve --preflight`, which must name `build`, read the state file and inherit this server's handover format, and speak the protocol of every live ACP bridge. Changes nothing; `HANDOVER_REFUSED` says why not.

```json
{"jsonrpc":"2.0","id":1,"method":"handover.check","params":{"build":"1a2b3c4","candidate":"/home/user/.cargo/bin/shed.new"}}
{"jsonrpc":"2.0","id":1,"result":{"from":"4254d78","terminals":12,"to":"1a2b3c4"}}
```

### `heartbeat`

Keep the connection alive. Once a connection sends one, the server closes it when nothing comes from it for 30 s (two missed beats of 15 s), and writes a `heartbeat` line every 15 s into its idle `events` stream. A write the client does not take within 30 s also closes any connection.

```json
{"jsonrpc":"2.0","id":1,"method":"heartbeat","params":{}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `hello`

The handshake; must come first on every connection. Another product, or a protocol range that does not overlap the server's, is refused with `SHED_VERSION`. A client's `client` names it: the server stamps it as the `source` of each terminal the connection runs (else the `tool`'s name, else `unknown`).

```json
{"jsonrpc":"2.0","id":1,"method":"hello","params":{"build":"4254d78","oldest":13,"product":"shed","protocol":14,"version":"0.7.0"}}
{"jsonrpc":"2.0","id":1,"result":{"build":"4254d78","oldest":13,"product":"shed","protocol":14,"version":"0.7.0"}}
```

### `install.back`

Renames `<dest>.prev` over the live binary, once `<dest>.prev --version` answers; else `UNSTAGED` and nothing moves. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.

```json
{"jsonrpc":"2.0","id":1,"method":"install.back","params":{"dest":"/home/user/.cargo/bin/orch"}}
{"jsonrpc":"2.0","id":1,"result":{"live":"orch 0.4.0 (4254d78)","prev":null,"staged":null}}
```

### `install.find`

A release's `SHA256SUMS`, read on the main host; none there yet is `NO_RELEASE`. `tool` must be `shed` or the tool the client named at `hello`, else `NOT_OWN_BINARY`.

```json
{"jsonrpc":"2.0","id":1,"method":"install.find","params":{"releases":"https://example.com/orch/releases/download","tag":"build-1a2b3c4","tool":"orch"}}
{"jsonrpc":"2.0","id":1,"result":{"assets":{"orch-aarch64-apple-darwin":"9f86d081884c7d65"},"tag":"build-1a2b3c4"}}
```

### `install.ls`

The `--version` line of `<dest>`, `<dest>.new` and `<dest>.prev`. `dest` must be shed's own binary or the tool's the client named at `hello`, else `NOT_OWN_BINARY`.

```json
{"jsonrpc":"2.0","id":1,"method":"install.ls","params":{"dest":"/home/user/.cargo/bin/orch"}}
{"jsonrpc":"2.0","id":1,"result":{"live":"orch 0.4.0 (4254d78)","prev":null,"staged":null}}
```

### `install.stage`

Downloads `<tool>-<arch>-<os>` to `<dest>.new.part`, checks its sha256 against `SHA256SUMS`, makes it 755, checks that its `--version` contains `build` and renames it to `<dest>.new`; the live binary is untouched. A failed check removes the file and is `UNSTAGED`, naming it (`asset`, `download`, `checksum`, `version`); `build` already staged fetches nothing. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.

```json
{"jsonrpc":"2.0","id":1,"method":"install.stage","params":{"build":"1a2b3c4","dest":"/home/user/.cargo/bin/orch","source":{"releases":"https://example.com/orch/releases/download","tag":"build-1a2b3c4","tool":"orch"}}}
{"jsonrpc":"2.0","id":1,"result":{"live":"orch 0.4.0 (4254d78)","prev":null,"staged":"orch 0.4.0 (1a2b3c4)"}}
```

### `install.swap`

Keeps the live binary as `<dest>.prev` (a hard link) and renames `<dest>.new` over it, once `<dest>.new --version` answers with `build`; else `UNSTAGED` and nothing moves. Live already `build`: nothing. Only shed's own binary or the client's tool, else `NOT_OWN_BINARY`.

```json
{"jsonrpc":"2.0","id":1,"method":"install.swap","params":{"build":"1a2b3c4","dest":"/home/user/.cargo/bin/orch"}}
{"jsonrpc":"2.0","id":1,"result":{"live":"orch 0.4.0 (4254d78)","prev":null,"staged":null}}
```

### `keys`

Press keys by name (`enter`, `esc`, `ctrl+c`, `up`, …); nothing is sent if any name is unknown.

```json
{"jsonrpc":"2.0","id":1,"method":"keys","params":{"keys":["ctrl+c","enter"],"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `kill`

End the terminal's whole process tree (SIGTERM, then SIGKILL); returns the exited terminal.

```json
{"jsonrpc":"2.0","id":1,"method":"kill","params":{"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":0,"flow":{"row":"T26","since":1765432100,"state":"gone"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":null,"source":"orch"}}
```

### `label.set`

Change a terminal's labels, in order: `k=v` sets `k` to `v` and a bare `k` removes it, with `run`'s key rules (non-empty, no `=`); `<machine>/<name>` changes one on a linked machine. The terminal's events carry the new labels from a `labels` event on. `source` is the server's stamp (`hello`'s `client`), not a label: setting or removing it is refused with `INVALID_PARAMS`, and `run` drops a `source` label.

```json
{"jsonrpc":"2.0","id":1,"method":"label.set","params":{"labels":["title=Fix the flaky test","role"],"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","title":"Fix the flaky test"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}
```

### `ls`

List terminals, by name; `labels` keeps those that carry every given label, `parent` the children of that terminal.

```json
{"jsonrpc":"2.0","id":1,"method":"ls","params":{"labels":{"issue":"7"},"parent":"lead"}}
{"jsonrpc":"2.0","id":1,"result":[{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}]}
```

### `machine.add`

Add a machine to the list, as `shed machine add` does: the server writes its line in the config file and starts holding its link. The same name and target again is the same machine; another target or `ssh_config` under a taken name replaces its line and links it again. `ssh_config` is a file given to `ssh -F` for every connection to the machine; one that is not an absolute path to a file only the server's user may write is refused. `machine.ls` shows the caller as `by`.

```json
{"jsonrpc":"2.0","id":1,"method":"machine.add","params":{"name":"box","ssh_config":"/home/user/box/ssh_config","target":"user@box.example"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `machine.ls`

Every machine in the list, and those removed in the last 24 h: its target and its own `ssh_config` if it has one, its place in the machine flow (`added`, `up`, `offline`, `draining`, `key_changed`, `removed`; since when, by which row), `by`, who last added or removed it (a caller's name, or `file` for a hand edit of the config file), and its held link's `flow`, `last_up`, `error` and, once up, the shed there (`hello`), `os`, `arch`, `home` and `proxy`. The server is the list's one writer: `machine.add` and `machine.rm` write the config file, and the file and the held links are compared each minute, and at once when the file's modified time moves, so a hand edit is seen and logged `by: file`.

```json
{"jsonrpc":"2.0","id":1,"method":"machine.ls","params":{}}
{"jsonrpc":"2.0","id":1,"result":[{"by":"drover","flow":{"row":"M4","since":1762416000,"state":"up"},"link":{"arch":"x86_64","flow":{"row":"L1","since":1762416000,"state":"up"},"hello":{"build":"4254d78","oldest":1,"product":"shed","protocol":14,"version":"0.7.0"},"home":"/home/user","os":"linux","proxy":41234},"name":"box","ssh_config":"/home/user/box/ssh_config","target":"user@box.example"},{"by":"file","flow":{"row":"M9","since":1762416000,"state":"removed"},"name":"old","target":"user@old.example"}]}
```

### `machine.rm`

Remove a machine from the list, as `shed machine rm` does: the server drops its line from the config file and its held link, and `machine.ls` shows it `removed`, with the caller as `by`, for 24 h. Removing one that is not there is a no-op.

```json
{"jsonrpc":"2.0","id":1,"method":"machine.rm","params":{"name":"box"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `machine.stats`

The machine's health now: load per CPU, memory pressure (percent of memory not available, and on macOS the kernel's level `mem_level`: `normal`, `warn` or `critical`), free and total memory, swap used and pages swapped out since boot, free and total space on the volume of the state file, CPUs, uptime and the terminals by state (the reported state while running, else `running`; `exited`). The server keeps one sample a minute for 24 h; `since` (unix seconds) adds those after it as `history`. `top` adds that many processes using the most CPU (`top_cpu`) and the most memory (`top_mem`), each naming the terminal whose tree holds it; `machine` asks that machine, over its held link.

```json
{"jsonrpc":"2.0","id":1,"method":"machine.stats","params":{"since":1762416000,"top":1}}
{"jsonrpc":"2.0","id":1,"result":{"at":1762416090,"cpus":8,"disk_free_mb":120000,"disk_total_mb":460000,"history":[{"at":1762416060,"cpus":8,"disk_free_mb":120000,"disk_total_mb":460000,"load_per_cpu":0.25,"mem_free_mb":9500,"mem_level":"normal","mem_pressure_pct":42,"mem_total_mb":16384,"swap_out_pages":12000,"swap_used_mb":512,"terminals":{"exited":1,"working":2},"uptime_s":86400}],"load_per_cpu":0.25,"mem_free_mb":9500,"mem_level":"normal","mem_pressure_pct":42,"mem_total_mb":16384,"swap_out_pages":12000,"swap_used_mb":512,"terminals":{"exited":1,"working":2},"top_cpu":[{"command":"cargo test --workspace","cpu_ms":510000,"cpu_pct":85,"depth":1,"elapsed_s":600,"own":false,"pid":4242,"ppid":4200,"rss_mb":1200,"terminal":"box/lane-1"}],"top_mem":[{"command":"cargo test --workspace","cpu_ms":510000,"cpu_pct":85,"depth":1,"elapsed_s":600,"own":false,"pid":4242,"ppid":4200,"rss_mb":1200,"terminal":"box/lane-1"}],"uptime_s":86400}}
```

### `mcp.enable`

Enable or disable a host-level MCP server by name. Disabled servers stay saved in `mcp-servers.json` but are not injected into ACP runs by default.

```json
{"jsonrpc":"2.0","id":1,"method":"mcp.enable","params":{"enabled":false,"name":"supabase"}}
{"jsonrpc":"2.0","id":1,"result":{"enabled":false,"headers":{"Authorization":{"secret":"SUPABASE_MCP_AUTH"}},"name":"supabase","secrets":{"SUPABASE_MCP_AUTH":true},"type":"http","url":"https://mcp.supabase.com/mcp"}}
```

### `mcp.list`

Host-level MCP servers saved on this host, sorted by name. Secret and environment references stay by name, plain values are redacted to `***`, and `secrets` reports whether each referenced `secret:NAME` exists in shed's secret store (never values).

```json
{"jsonrpc":"2.0","id":1,"method":"mcp.list","params":{}}
{"jsonrpc":"2.0","id":1,"result":[{"enabled":true,"headers":{"Authorization":{"secret":"SUPABASE_MCP_AUTH"}},"name":"supabase","secrets":{"SUPABASE_MCP_AUTH":true},"type":"http","url":"https://mcp.supabase.com/mcp"}]}
```

### `mcp.remove`

Remove a host-level MCP server definition by name (idempotent). Stored secrets under `shed/mcp` or another scope are not removed.

```json
{"jsonrpc":"2.0","id":1,"method":"mcp.remove","params":{"name":"supabase"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `mcp.set`

Add or replace a host-level MCP server definition (`stdio`, `http`, or `sse`), persisted in `mcp-servers.json`. `secret:NAME` refs default to the `shed/mcp` secret scope unless `keys` is set. Plain values that look like raw credentials are refused so secrets never land in config; returns the saved server with plain values redacted.

```json
{"jsonrpc":"2.0","id":1,"method":"mcp.set","params":{"enabled":true,"headers":{"Authorization":{"secret":"SUPABASE_MCP_AUTH"}},"name":"supabase","tools":["execute_sql","list_tables"],"type":"http","url":"https://mcp.supabase.com/mcp"}}
{"jsonrpc":"2.0","id":1,"result":{"enabled":true,"headers":{"Authorization":{"secret":"SUPABASE_MCP_AUTH"}},"name":"supabase","secrets":{"SUPABASE_MCP_AUTH":true},"tools":["execute_sql","list_tables"],"type":"http","url":"https://mcp.supabase.com/mcp"}}
```

### `models.ls`

The models each ACP agent last reported on each account, kept in the state folder with no session running: per agent and account, in that order, the `[id, name]` pairs in the agent's order as `session.models` gave them, when (`seen`, unix ms) and `age_secs`; `agent` and `account` filter them. Each `session` event of an ACP lane that carries models replaces its agent and account's row (a lane on no account counts as `default`); a stream lane's models are its record's and are not kept. Once a day `shed serve` starts each installed ACP agent on each ready account whose row is missing or 24 h old or more in a scratch folder, keeps the models it reports, and closes it without a prompt; a failed start keeps the old row and is tried on the next day's pass. `probe = false` under `[models]` in the config file turns it off.

```json
{"jsonrpc":"2.0","id":1,"method":"models.ls","params":{"agent":"claude-acp"}}
{"jsonrpc":"2.0","id":1,"result":[{"account":"work","age_secs":3600,"agent":"claude-acp","models":[["default","Default (recommended)"],["sonnet","Sonnet"]],"seen":1765000000000}]}
```

### `proxy.keys`

The token proxy's per-run keys, newest first: each one's id, terminal, run id, account, state and `flow` (issued, in use or ended); never a key.

```json
{"jsonrpc":"2.0","id":1,"method":"proxy.keys","params":{}}
{"jsonrpc":"2.0","id":1,"result":[{"account":"work","created":1762416000,"flow":{"row":"K1","since":1762416002,"state":"in_use"},"id":"3f9a1c2e","provider":"claude","run":"lane-256-impl-1","terminal":"box/lane-256-impl"}]}
```

### `proxy.relay`

Server to server, over a held link: this machine's loopback relay port, kept for good, and a fresh socket path the main host's next forward binds; the relay passes bytes to it and holds no key or token.

```json
{"jsonrpc":"2.0","id":1,"method":"proxy.relay","params":{}}
{"jsonrpc":"2.0","id":1,"result":{"port":41234,"socket":"/run/user/1000/up-5e0c9a1f.sock"}}
```

### `proxy.revoke`

The key stops signing at once; an unknown id is `INVALID_PARAMS`.

```json
{"jsonrpc":"2.0","id":1,"method":"proxy.revoke","params":{"id":"3f9a1c2e"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `read`

The visible screen, or with `history` the scrollback and screen, as plain text; `lines` keeps the last N lines. Every read returns a `cursor`; with `since: <cursor>` only what is new: the lines that scrolled off since (`lost: N` when scrollback dropped N of them first), then the screen only when it changed (`changed`), so nothing new is an empty `text`. ACP: the transcript as text, or with `events` its events (each with its `seq`), paged by `before` and `n`, or with `since` only those after its `seq`.

```json
{"jsonrpc":"2.0","id":1,"method":"read","params":{"history":false,"lines":2,"name":"build","since":{"screen":2166136261,"seq":40}}}
{"jsonrpc":"2.0","id":1,"result":{"changed":true,"cursor":{"screen":3735928559,"seq":41},"text":"ok 12 tests\n$"}}
```

### `resize`

Resize the terminal; the program gets SIGWINCH.

```json
{"jsonrpc":"2.0","id":1,"method":"resize","params":{"cols":120,"name":"build","rows":50}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `rm`

Remove an exited terminal, its ACP session closed; returns it as it was.

```json
{"jsonrpc":"2.0","id":1,"method":"rm","params":{"name":"build"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":0,"flow":{"row":"T26","since":1765432100,"state":"gone"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":null,"source":"orch"}}
```

### `rpc.discover`

The whole API as one OpenRPC document, as `shed schema` prints it (`docs/shed.openrpc.json`): every method's params and result, the streamed events and screen updates, and the error codes, as JSON Schema. Needs no `hello`.

```json
{"jsonrpc":"2.0","id":1,"method":"rpc.discover","params":{}}
{"jsonrpc":"2.0","id":1,"result":{"info":{"title":"shed","version":"0.7.0","x-oldest":1,"x-protocol":14},"openrpc":"1.3.2"}}
```

### `run`

Start a terminal. For a fresh local ACP launch, `fork` names an existing provider session to branch at its current tip. Check the source session's `capabilities.fork` first. The new bridge checks the handshake and requests `session/fork` once. Unsupported, refused and same-ID forks fail without starting a blank conversation or loading the parent. The child carries `lineage.kind=fork` and `lineage.parent` labels. Wait for its session event before sending a prompt. Do not combine with `resume`, `replace`, `warm` or `machine`. The terminal's `source` is the running client's `hello` `client`, else its `tool`'s name, else `unknown`; a `source` label is dropped. `name` defaults to the first free `tN`; `keep` brings it back as a shell in its cwd after a server restart; `rows` and `cols` default to `$SHED_SIZE` (`RxC`) of the server, else 50x200. ACP: `mcp_servers` (stdio, `http`, `sse`, in ACP's shapes) go to the agent; their env and header values are never saved or shown. Unless `no_default_mcp` is set, enabled host-level MCP servers (`mcp.list`) and project `<repo>/.agents/tools.toml` / `.mcp.json` in `cwd` are merged under `tools` (resumed sessions keep their saved resolved servers); without `trust_project` a project server that runs a command (stdio) or reads a secret or env key refuses the run. `meta` (an object) goes unchanged as the session's `_meta`. `questions` (ACP, default off) tells the agent it may put a form to a person: each is a `question` event, holds the lane `blocked` with kind `question`, and waits for `acp.answer` with no time limit, so ask for it only when somebody can answer. Without it the agent is told nothing and a form is refused. `no_hibernate` keeps the agent running when idle. `mem_max_mb` (default the server's `$SHED_MEM_MAX`, e.g. `4G`) limits the process tree's memory, and a `mem-limit` event (with `notify`, a `[shed] <name> mem-limit …` line to the parent) says what was ended: on Linux with a user systemd that has the memory controller the program runs in its own scope with `MemoryMax` and the kernel ends a process (the agent's children are ranked first); elsewhere, once the tree is over for two samples in a row, the sampler ends the largest process the agent started (SIGTERM, SIGKILL 2 s later), and an agent over it by itself is only reported. The sampler is a guard against sustained use, not a hard limit: a fast allocation can pass it between samples. `warm` takes the ready spare session of the same recipe (agent, command, cwd, policy, MCP servers, meta, size), renamed to `name` with these labels, and starts the next spare; spares are listed as `.warm-N`, at most `$SHED_WARM_MAX` (default 2) of them, each killed after `$SHED_WARM_IDLE` seconds (default 600) unused. `parent` links it to the terminal that started it: when the parent's program ends the child is killed too, unless `outlive`; with `notify` a `[shed] <name> blocked|error|exited …` line is typed into the parent (a prompt for an ACP parent) when the child blocks, errors or ends, once per piece of news, held while the parent reports `working`. `account` (ACP, on the main host) runs the agent on that account of its provider (`account.ls`): its folder variable set, its token too while its own login is signed out, none of the record's `scrub` and `cache.api_vars` inherited, and a caller `env` setting any of them refused; `meta` and the command are unchanged, and the token is kept in memory only. `policy` `judge` (ACP) runs `judge` (argv) in the terminal's cwd for each permission request, with one JSON object on its stdin: `name`, `labels`, `cwd`, `tool_call` (the agent's ACP `toolCall`: `kind`, `title`, `rawInput`, `locations`, …; `null` when it sent none) and `options` (each `id`, `name`, `kind`); it answers on stdout with `{"decision": "allow" | "deny", "reason": "…"}`. `allow` picks the first `allow_once` option, else `allow_always`, so a later call still reaches the judge; `deny` picks the first `reject_once`, else `reject_always`; with no such option the request is cancelled. It fails closed: a judge that does not start, exits non-zero, takes over `judge_secs` (default 30) or prints no verdict is a `deny` with that reason. The `approved` event records `by: judge`, the `decision` and the `reason`. `sandbox` runs the program (ACP: the agent, each time the bridge starts it) inside `srt` with rules shed writes on that machine: the caller's `read`, `write`, `deny`, `hosts`, `sockets` and `mach`, the agent record's `[sandbox]`, and shed's own denies; a `write` that holds shed's state, its config or the folder `srt` or shed is in is `INVALID_PARAMS`, `keep` or `warm` with it is `INVALID_PARAMS`, and no `srt` there is `SANDBOX_MISSING` (`docs/hosts/sandbox.md`).

```json
{"jsonrpc":"2.0","id":1,"method":"run","params":{"cmd":["make","test"],"cwd":"/home/user/project","id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"mem_max_mb":4096,"name":"build","parent":{"name":"lead","notify":true},"replace":true}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}
```

### `screen.watch`

Stream a running terminal's screen. After the response the server writes screen updates (see Screen updates), at most 20 a second: the full screen first (none when `since` is the screen's current `seq`), then the rows that changed. It closes the connection when the program's PTY closes. The connection still takes requests; their responses are not written.

```json
{"jsonrpc":"2.0","id":1,"method":"screen.watch","params":{"since":41,"terminal":"build"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `script`

Run a program in shed's JavaScript subset (the body of an async function, at most 256 KiB) beside the terminals: `shed.<method>(params)` calls a method by its wire name through the same path a request takes, and what the program returns is `result`. A read (`ls`, `get`, `read`, `wait`, `machine.stats`, `machine.ls`, `agents`, `agents.match`, `rpc.discover`, `sessions.ls`, `doctor`, `terminal.procs`) is called as it is; any other method that acts is first shown to the guard of `[script]` in the server's config file (one process for the run, one JSON line each way per call, or with `guard_per = "call"` a process per call), and with none configured it is refused; streams, a person's input and the connection's own methods are refused (`NOT_IN_SCRIPT`). `caller` goes to the guard unchanged. Steps, live memory, calls, logs and the deadline (`timeout`, 60 s, at most 600) bound a run. The reply is `{result, logs, calls, acting, ms}` or, when the program failed, `{error, …}`; `acting` lists every guarded call with its params and its result or error. With `check` it is parsed and compiled only. Closing the connection cancels the calls in flight; `machine` runs it there, over the held link.

```json
{"jsonrpc":"2.0","id":1,"method":"script","params":{"caller":{"role":"orchestrator","terminal":"orchestrator-7"},"code":"await shed.kill({ name: \"impl-190\" });\nreturn \"killed\";","timeout":120.0}}
{"jsonrpc":"2.0","id":1,"result":{"acting":[{"error":{"code":"GUARD_REFUSED","message":"kill refused by the guard: lanes are stopped with orch kill"},"method":"kill","params":{"name":"impl-190"}}],"calls":1,"error":{"code":"GUARD_REFUSED","column":12,"line":1,"message":"kill refused by the guard: lanes are stopped with orch kill","method":"kill","name":"GuardError"},"logs":[],"ms":21}}
```

### `secret.ls`

shed's own secrets by name, with when each was saved; never a value.

```json
{"jsonrpc":"2.0","id":1,"method":"secret.ls","params":{}}
{"jsonrpc":"2.0","id":1,"result":[{"name":"BOAT_API_KEY","saved_at":1762416000}]}
```

### `secret.rm`

Removes one of shed's own secrets; twice is once.

```json
{"jsonrpc":"2.0","id":1,"method":"secret.rm","params":{"name":"BOAT_API_KEY"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `secret.set`

Saves one of shed's own secrets (a VM provider's key) on the main host: a Keychain item on macOS, a 0600 file elsewhere. The value is never logged, saved in the state file or returned.

```json
{"jsonrpc":"2.0","id":1,"method":"secret.set","params":{"name":"BOAT_API_KEY","value":"bk_0123456789abcdef"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `send`

Paste text into the terminal, then press enter: bracketed when the program has turned bracketed paste on, unless `no_paste`; no enter with `no_enter`. While a person has an unsent line (typed through `terminal.input`), the send waits until they press enter or clear it (`ctrl+u`, `ctrl+c`), or `DRAFT_HELD` once `draft_wait` seconds (default 60, 0 off) pass after their last key, writing nothing. Sends go in one at a time, each whole. ACP: plain text goes to the bridge as one prompt, newlines and all (`no_enter` and `no_paste` do nothing); text starting with `RS` (`\x1e`) must be whole frames, each `RS`, one JSON input and a newline, else `INVALID_PARAMS` and nothing is written. A person's unsent line holds it as above. A prompt makes the lane `working` as it is written, so a held one leaves the state as it was. ACP, `steer`: the message joins the running turn instead of starting one after it. When no turn is running, or none can take it, it is sent as a prompt, once. The call returns as the message is written; its `steer` event, with the `id` given here, says what became of it: `joined`, `new_turn` or `failed`. A failed message is not sent again by itself. The agent must have the capability `steer`, else `INVALID_PARAMS` and nothing is written. `attachments` (`upload` handles) go with the text: a PTY terminal gets each file's path after the text, space-separated; an ACP bridge sends each with the next prompt as a block the agent declared (`promptCapabilities`): an image or audio file up to 5 MB as an `image` or `audio` block, a UTF-8 text file under 1 MB as an embedded `resource`, anything else as a `resource_link` to the saved file. An unknown handle is `INVALID_PARAMS`.

```json
{"jsonrpc":"2.0","id":1,"method":"send","params":{"attachments":["1-lint.log"],"name":"build","text":"make lint"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `sessions.ls`

The sessions shed ran and still keeps (see Session records), newest first, as `shed agents sessions --json` prints them; `agent`, `labels` (every one) and `source` filter them. A record written before labels and source were kept has neither.

```json
{"jsonrpc":"2.0","id":1,"method":"sessions.ls","params":{"agent":"claude-acp","labels":{"issue":"7"}}}
{"jsonrpc":"2.0","id":1,"result":[{"agent":"claude-acp","cwd":"/work","id":"sess_1","labels":{"issue":"7"},"source":"shed-desktop","title":"Fix the failing test","transcript":"/run/shed/sessions/sess_1.jsonl","turns":3,"updated":1763337600}]}
```

### `slot.free`

Ends this connection's slot early and admits the next in line; none held changes nothing.

```json
{"jsonrpc":"2.0","id":1,"method":"slot.free","params":{}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `slot.limits`

Sets how many heavy commands run at once and per kind, kept in `slots.json` beside the state file; unset is 3 and no kind limit. A raised limit admits the waiting at once; a lowered one ends no running slot.

```json
{"jsonrpc":"2.0","id":1,"method":"slot.limits","params":{"kinds":{"build":1},"machine":"box","max":3}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `slot.ls`

The limits and the line of heavy commands: the running tickets first, then the waiting ones in order.

```json
{"jsonrpc":"2.0","id":1,"method":"slot.ls","params":{"machine":"box"}}
{"jsonrpc":"2.0","id":1,"result":{"kinds":{"build":1},"line":[{"cmd":"cargo test","holder":"lane-a","kind":"build","running":true,"since":1762416000},{"cmd":"cargo build","holder":"lane-b","kind":"build","running":false,"since":1762416030}],"max":3}}
```

### `slot.take`

Joins this machine's line of heavy commands and answers once admitted: while fewer than `max` run, and fewer than its kind's limit run of its kind; a ticket held back by its kind does not hold back the ones behind it. Once `wait_s` seconds pass first it answers `admitted: false` and leaves the line. The slot is this connection's: it ends with `slot.free` or when the connection closes, however the holder ended. A second `slot.take` on the connection gives up its first slot.

```json
{"jsonrpc":"2.0","id":1,"method":"slot.take","params":{"cmd":"cargo test","holder":"shed-impl-785","kind":"build","wait_s":1800}}
{"jsonrpc":"2.0","id":1,"result":{"admitted":true,"waited_s":42}}
```

### `state`

Report the terminal's state (`working`, `blocked`, `done` or `error`) with an optional note; a program can also print `ESC ] 7501 ; state=<s>[;note=<n>] BEL`, which never reaches the screen. The terminal also speaks the Program Status Protocol (OSC 7501, revision 0.4): `state=<s>[:<key>=<value>]…` with `idle` and `clear`, `id`, `kind`, `progress`, `app` and base64 `title` and `msg`, and answers the probe `ESC ] 7501 ; ?`. A report with an `id` is a record of its own (`records`); on exit `working` and `blocked` ones are dropped.

```json
{"jsonrpc":"2.0","id":1,"method":"state","params":{"name":"build","note":"tests pass","state":"done"}}
{"jsonrpc":"2.0","id":1,"result":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"reported":{"note":"tests pass","state":"done"},"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}
```

### `terminal.input`

Type text into the terminal as a person: written as it is, and a line left unsent holds `send`s until enter, `ctrl+u` or `ctrl+c`. `attachments` go with the text as in `send`.

```json
{"jsonrpc":"2.0","id":1,"method":"terminal.input","params":{"terminal":"build","text":"make lint"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `terminal.keys`

Press keys by name as a person, as `keys`; `ctrl-x` is `ctrl+x`. Like `terminal.input`, a line left unsent holds `send`s.

```json
{"jsonrpc":"2.0","id":1,"method":"terminal.keys","params":{"keys":["esc","ctrl-c","up","enter"],"terminal":"build"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `terminal.procs`

The terminal's live process tree, parents first, each with its `depth` below the terminal's own process, its CPU (percent of one core over its life, and `cpu_ms`, its CPU time, whose difference over two reads is a share), memory, age and command line; `own` marks the agent's own processes, not work it started. A terminal that is not running has none.

```json
{"jsonrpc":"2.0","id":1,"method":"terminal.procs","params":{"name":"lane-1"}}
{"jsonrpc":"2.0","id":1,"result":[{"command":"node agent.js","cpu_ms":18000,"cpu_pct":3,"depth":0,"elapsed_s":600,"own":true,"pid":4200,"ppid":1,"rss_mb":180},{"command":"cargo test --workspace","cpu_ms":510000,"cpu_pct":85,"depth":1,"elapsed_s":600,"own":false,"pid":4242,"ppid":4200,"rss_mb":1200}]}
```

### `terminal.readonly`

Mark the terminal read-only for this connection: from then on, until it closes, the connection's `send`, `keys`, `resize`, `attach`, `terminal.input`, `terminal.keys` and `terminal.resize` to the terminal are refused with `READONLY`. The connection may resize only the terminals it has not marked.

```json
{"jsonrpc":"2.0","id":1,"method":"terminal.readonly","params":{"terminal":"agent"}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `terminal.resize`

Resize the terminal, as `resize`; without `terminal`, the one this connection watches.

```json
{"jsonrpc":"2.0","id":1,"method":"terminal.resize","params":{"cols":60,"rows":30}}
{"jsonrpc":"2.0","id":1,"result":{}}
```

### `tools.check`

Whether `agent` could start with the resolved `tools` on this host, starting nothing: each server it would get, directly or through `shed mcp proxy`, and each server or CLI it would lack. Unless `no_default_mcp` is true, enabled host-level MCP servers (`mcp.list`) are merged with any project `<repo>/.agents/tools.toml` / `.mcp.json` found in `cwd`, then with `tools`. Unless `trust_project` is true, a project server that runs a command (stdio) or reads a secret or env key is refused and project CLIs are not probed. A server is proxied when the agent does not take its transport (the record's `[capabilities]` `mcp_http` and `mcp_sse`, over which the agent's last ACP handshake wins; unknown is stdio only), when it lists `tools` or when it names a key. A key is looked up by name only, never read: `secret:NAME` in shed's store under the server's `keys` scope (defaulting to the list's `keys` scope, or `shed/mcp` for host servers), `env:NAME` in the server's environment. Each host, `tools` or trusted project CLI's probe runs (5 s).

```json
{"jsonrpc":"2.0","id":1,"method":"tools.check","params":{"agent":"antigravity-acp","tools":{"clis":[{"min":"2.0","name":"deno"}],"keys":"drover/app","servers":[{"headers":{"Authorization":{"secret":"SUPABASE_MCP_AUTH"}},"name":"supabase-dev","type":"http","url":"https://mcp.supabase.com/mcp?project_ref=dev"}]}}}
{"jsonrpc":"2.0","id":1,"result":{"missing":[{"kind":"cli","name":"deno","why":{"code":"too_old","found":"1.46.3","min":"2.0"}}],"servers":[{"name":"supabase-dev","via":"proxy"}]}}
```

### `tools.proxy`

`shed mcp proxy`'s own call: the server `terminal`'s `run` listed under `server`, each key read from its store or the environment, for the proxy to hold in memory. Refused for a terminal or server `run` did not list.

```json
{"jsonrpc":"2.0","id":1,"method":"tools.proxy","params":{"server":"supabase-dev","terminal":"app-impl-4760"}}
{"jsonrpc":"2.0","id":1,"result":{"headers":{"Authorization":{"plain":"Bearer sbp_…"}},"name":"supabase-dev","type":"http","url":"https://mcp.supabase.com/mcp?project_ref=dev"}}
```

### `upload`

Save a file for a terminal's prompts, one chunk a call: a `file` starts a new upload in the terminal's own folder, named `<n>-<file>`; a `handle` continues it at `offset`, which must be the bytes saved so far. A file past the server's `$SHED_UPLOAD_MAX` (`200M`, `4G`; default `1G`) is `LIMIT` and deleted. `send`'s `attachments` names it by `handle`; `rm` deletes the folder.

```json
{"jsonrpc":"2.0","id":1,"method":"upload","params":{"data":[111,107,10],"handle":"1-lint.log","name":"build","offset":4}}
{"jsonrpc":"2.0","id":1,"result":{"handle":"1-lint.log","size":7}}
```

### `wait`

Answer once the reported state is one of `until` (`idle` too, from the `idle_after` fallback; `blocked` only of `kind`, if given) or a visible screen line matches the pattern `output` (`matched`), the program exits (`exited`) or `timeout` seconds pass (`timeout`). With `output`, `exited` comes once the program's last output is read and has no match; that read takes at most a second, and never longer than `timeout`. The server blocks; nothing polls. With `children`, `name` is a parent: `all` matches once no child is working (`terminal` is the parent), `any` on the next child that reports `done`, `blocked` or `error`, or exits (`terminal` is that child; `exited` when no child runs).

```json
{"jsonrpc":"2.0","id":1,"method":"wait","params":{"kind":"question","name":"build","output":"^ok \\d+ tests$","timeout":600.0,"until":["done","blocked"]}}
{"jsonrpc":"2.0","id":1,"result":{"outcome":"matched","terminal":{"cmd":["make","test"],"cwd":"/home/user/project","exit":null,"flow":{"row":"T4","since":1765432100,"state":"running"},"id":"lane-7","keep":true,"labels":{"issue":"7","role":"impl"},"name":"build","parent":{"name":"lead","notify":true},"pid":4242,"records":[{"id":"build/tests","state":"working"}],"reported":{"app":"make","kind":"question","msg":"Overwrite config.toml?","progress":40,"state":"blocked","title":"Docs"},"resources":{"cpu_pct":3,"rss_mb":52},"source":"orch"}}}
```

## Events

An event names its terminal, carries its labels and its `parent` (absent without one) and counts up in
`seq`; `event` names its kind, each described in `EventKind`.

An ACP terminal (`shed run --acp`) adds its agent's events, emitted by its bridge. A resumed session's history
(`run` with `resume`) comes first, from shed's own transcript, its events marked `"replay": true` so a client
does not count them as new; what the agent replays is dropped. An idle agent hibernates (state `hibernated`,
its processes stopped); the next send wakes it on the same session.

```json
{"seq":1,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"started"}
{"seq":2,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"state","state":"done","note":"tests pass"}
{"seq":3,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"resources","rss_mb":52,"cpu_pct":3}
{"seq":4,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"mem-limit","limit_mb":4096,"process":"cc1plus","rss_mb":4301,"ended_by":"shed"}
{"seq":5,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"exited","code":0}
{"seq":6,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"killed"}
{"seq":7,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"flow","flow":"terminal","id":"lane-7","from":"running","to":"exited","fact":"exit","row":"T9"}
{"seq":8,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"stuck","flow":"terminal","id":"lane-7","state":"exited","row":"T9","why":"tree-left","tries":3}
{"seq":9,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"phase","phase":"first_token","at_ms":1763337601800}
{"seq":10,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"tunnel","state":"broken","why":"silent","at_ms":1763337641200}
{"seq":11,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"turn","prompt":"Fix the failing test"}
{"seq":12,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"text","text":"Looking at the test"}
{"seq":13,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"tool_call","id":"call_1","title":"Edit src/lib.rs","status":"pending","kind":"edit","locations":["/work/src/lib.rs"],"raw_input":{"file_path":"/work/src/lib.rs"}}
{"seq":14,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"tool_call","id":"call_2","title":"cargo test","status":"failed","kind":"execute","exit_code":101,"output":{"text":"test result: FAILED. 11 passed; 1 failed","cut":20480}}
{"seq":15,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"plan","entries":[{"content":"Fix the test","priority":"high","status":"in_progress"}]}
{"seq":16,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"mode","mode":"default"}
{"seq":17,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"approval_request","id":"7","tool":"Edit src/lib.rs","options":[{"id":"allow","name":"Allow","kind":"allow_once"},{"id":"reject","name":"Reject","kind":"reject_once"}],"call":{"toolCallId":"call_1","kind":"edit","locations":[{"path":"/work/src/lib.rs"}]}}
{"seq":18,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"approved","option":"allow","by":"judge","decision":"allow","reason":"an edit inside the worktree"}
{"seq":19,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"question","id":"q1","message":"Which color should the button be?","tool_call":"call_2","fields":[{"id":"color","kind":"choice","title":"Color","required":true,"options":[{"value":"blue","title":"blue"},{"value":"green","title":"green"}]},{"id":"color_note","kind":"text","title":"Other","max":200}]}
{"seq":20,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"question_closed","id":"q1","outcome":"accept","fields":["color"]}
{"seq":21,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"steer","prompt":"Keep the old name","id":"m-7","outcome":"joined"}
{"seq":22,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"reply","text":"Fixed; all 12 tests pass.","stop_reason":"end_turn"}
{"seq":23,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"session","id":"sess_1","driver":"acp","model":"opus","models":[["opus","Opus"],["haiku","Haiku"]],"model_used":"claude-opus-5-6","mode":"default","modes":[["default","Default","Ask before edits"],["plan","Plan","Plan only, no edits"]],"effort":"high","policy":"ask","policy_live":true,"takes_questions":true,"questions":[{"id":"q1","message":"Which color should the button be?","tool_call":"call_2","fields":[{"id":"color","kind":"choice","title":"Color","required":true,"options":[{"value":"blue","title":"blue"},{"value":"green","title":"green"}]},{"id":"color_note","kind":"text","title":"Other","max":200}]}],"mcp_servers":[{"headers":[{"name":"Authorization","value":"***"}],"name":"web","type":"http","url":"https://mcp.example/"}],"commands":[["review","Review the diff","files"]],"usage":{"used":53000,"size":200000,"cost":{"amount":0.045,"currency":"USD"},"turn":{"input":100,"cache_read":900,"cache_write":1000,"output":50},"total":{"input":200,"cache_read":1800,"cache_write":2000,"output":100}},"turn_ended":1763337600,"cache_lifetime":3600,"cache_likely":"warm","ready_ms":2400,"first_token_ms":1800,"stats":{"turns":3,"turn":{"generating_ms":2500,"tools_ms":6000,"waiting_ms":3000,"output_rate":20},"total":{"generating_ms":9000,"tools_ms":21000,"waiting_ms":3000,"output_rate":25}},"capabilities":{"images":true,"resume":true,"model":true}}
{"seq":24,"name":"build","labels":{"issue":"7","role":"impl"},"parent":"lead","event":"usage","used":53000,"size":200000,"cost":{"amount":0.045,"currency":"USD"},"turn":{"input":100,"cache_read":900,"cache_write":1000,"output":50},"total":{"input":200,"cache_read":1800,"cache_write":2000,"output":100}}
```

## Changes

One server-wide change; it names what changed and never carries a token, key or secret value.

```json
{"kind":"account_added","provider":"claude","name":"work","state":"signed_out"}
{"kind":"account_state","provider":"claude","name":"work","state":"at_limit"}
{"kind":"account_removed","provider":"claude","name":"work"}
{"kind":"link_added","machine":"box","state":"down"}
{"kind":"link_state","machine":"box","state":"up"}
{"kind":"link_removed","machine":"box"}
{"kind":"secret_set","name":"BOAT_API_KEY"}
{"kind":"secret_removed","name":"BOAT_API_KEY"}
```

## Session records

A session shed ran, `sessions/<id>.json` beside the state file: `agents sessions` lists these, `run
--resume <id>` continues one. Its transcript is `sessions/<id>.jsonl`; in a file name each byte of `id`
outside `[A-Za-z0-9._-]` is `%XX`. Kept `keep_days` of `[sessions]` in the config file days (else
`$SHED_SESSIONS_KEEP`, else 30) after its last turn; `rm` of its terminal deletes both at once.

```json
{"id":"sess_1","agent":"claude-acp","cwd":"/work","title":"Fix the failing test","updated":1763337600,"turns":3,"labels":{"issue":"7"},"source":"shed-desktop","transcript":"/run/shed/sessions/sess_1.jsonl"}
```

## Screen updates

`screen.watch` writes one update per line. `seq` is the screen's change count; `rows`, `cols`, `cursor`
(`[row, col]`, from 0) and `scrollback` (lines) are always there; `lines` holds the rows that changed, each
as runs of cells with one pen: `fg` and `bg` (a palette index 0–255, or `[r, g, b]`; `null` is the default),
`bold`, `italic`, `underline` and `inverse`. Trailing blank default cells are dropped, so a blank row has no
runs. `full` marks an update that carries every row: the first, and the one after a resize.

```json
{"seq":41,"full":true,"rows":2,"cols":40,"cursor":[1,2],"scrollback":120,"lines":[{"row":0,"runs":[{"text":"ok","fg":2,"bg":null,"bold":true,"italic":false,"underline":false,"inverse":false},{"text":" 12 tests","fg":null,"bg":null,"bold":false,"italic":false,"underline":false,"inverse":false}]},{"row":1,"runs":[{"text":"$","fg":null,"bg":null,"bold":false,"italic":false,"underline":false,"inverse":false}]}]}
{"seq":44,"full":false,"rows":2,"cols":40,"cursor":[1,6],"scrollback":120,"lines":[{"row":1,"runs":[{"text":"$ ","fg":null,"bg":null,"bold":false,"italic":false,"underline":false,"inverse":false},{"text":"make","fg":null,"bg":[40,40,40],"bold":false,"italic":false,"underline":false,"inverse":false}]}]}
```

## Errors

An error's `message` starts with its name: `NAME: detail`. `NAME_TAKEN` and `STILL_RUNNING` add `data`, the holder's `{id, flow}`.

| Code | Name |
|---|---|
| -32000 | `SHED_VERSION` |
| -32001 | `NO_HELLO` |
| -32002 | `NO_SUCH_TERMINAL` |
| -32003 | `NAME_TAKEN` |
| -32004 | `STILL_RUNNING` |
| -32005 | `SPAWN_FAILED` |
| -32006 | `READONLY` |
| -32007 | `NO_LINK` |
| -32008 | `IO` |
| -32009 | `DRAFT_HELD` |
| -32010 | `HANDOVER_REFUSED` |
| -32011 | `LIMIT` |
| -32012 | `NO_ACCOUNT` |
| -32013 | `ACCOUNT_SETUP` |
| -32014 | `ACCOUNT_SIGNED_OUT` |
| -32015 | `ACCOUNT_LIMITED` |
| -32017 | `ACCOUNT_LOCAL_ONLY` |
| -32018 | `NO_PROXY` |
| -32019 | `NOT_OWN_BINARY` |
| -32020 | `NO_RELEASE` |
| -32021 | `UNSTAGED` |
| -32022 | `SECRET_STORE` |
| -32023 | `SANDBOX_MISSING` |
| -32024 | `LOCAL_ONLY` |
| -32025 | `TOOLS_MISSING` |
| -32026 | `NOT_SAVED` |
| -32600 | `INVALID_REQUEST` |
| -32601 | `NO_SUCH_METHOD` |
| -32602 | `INVALID_PARAMS` |
| -32603 | `INTERNAL` |
| -32700 | `PARSE` |

```json
{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"SHED_VERSION: client 02fcf97 protocol 15-16 / server 56de739 protocol 13-14; update the server and restart shed serve"}}
```
