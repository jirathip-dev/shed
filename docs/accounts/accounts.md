# A run on an account

**This reverses an earlier rule.** shed used to say that it passes its own environment to the agent and "never
handles provider credentials". That no longer holds: shed keeps account folders and setup token files
([store.md](store.md)), and a run names the account it runs on. What still holds: shed stores no OAuth
credential of its own, refreshes nothing, and reads nothing inside an account folder but the record's
`setup_files` and `session_files`. A run without `account` gets shed's environment, as before.

`run`'s `account` (`shed run --acp <id> --account <name>`) is a name from `account.ls` of the agent's provider,
or `default`, the CLI's own folder. On the main host shed then:

- sets the record's `config_dir_var` to the account's folder (for `default`: drops it);
- sets the record's `token_var` to the account's setup token, only while its own login is signed out (a headless
  host whose Keychain is locked);
- drops the record's `scrub` and `cache.api_vars` variables from what the run inherits, so an exported token or
  API key cannot replace the account;
- refuses (`INVALID_PARAMS`) a caller `env` that sets any of those, or the record's proxy variables;
- refuses `ACCOUNT_SETUP` when the folder holds one of the record's `setup_files`, and `NO_ACCOUNT` for an
  unknown account.

Nothing else changes: `meta` reaches `session/new` unchanged and the adapter's command is the same as without
`account`. `get` and `ls` show the account's name as `account`, and the `account` event (`why`: `start`) says
which account a terminal started on. The token stays in memory, like `run`'s `env`: it is in no log, event,
`get`, state file or hibernated session. The bridge keeps the variables, so a wake and a server restart run the
agent on the same account again.

A run on another machine (`run`'s `machine`) takes `account` too: the token stays on this host and the
[token proxy](token-proxy.md) signs the agent's calls for it.

## Accounts on a linked machine: `machine`

`account.ls`, `account.status`, `account.add`, `account.login`, `account.answer`, `account.use`, `account.rm`,
`account.set`, `agents` and `agents.match` take `machine` (`shed account … --on <machine>`, `shed agents --on
<machine>`), routed like `run`'s: the call runs on that machine, over its held link, against its own accounts,
records and keychain, and the result is that machine's. Without `machine`: this host. An
unknown or unreachable machine is the same `NO_LINK` error `run` gives for it.

Nothing about an account crosses to the calling machine. A `--token` login runs the record's token command on
that machine and saves the token there; the token is in no log, event or error on either side. A `--remote`
login runs there too: its sign-in link comes back to open on the caller, and the code pasted there goes back
by `account.answer` with the same `machine`; the credential is stored on that machine only. The login
terminal is named `<machine>/login-<provider>-<name>` on the caller, like any terminal on a linked machine.

## The owner's switch: `shed account use`

`shed account use <provider> <name>` (`account.use`) moves the host to another account. A switch happens only
on a limit ([choice.md](choice.md)) or on this verb. It refuses `default` (`INVALID_PARAMS`: `auto` never picks
it) and a named account that is not `ready` (`NO_ACCOUNT`, `ACCOUNT_SIGNED_OUT`, `ACCOUNT_LIMITED`,
`ACCOUNT_SETUP`). Then it:

- records `<name>` as the provider's preferred account in `accounts.json`: `auto` picks it first while it is
  ready and not limited, then the usual order; `account.ls` shows `preferred`, and `shed account use <provider>
  --clear` drops it;
- moves every live ACP or stream lane of the provider that is on `auto` or on `default` (named, or with no
  account) to `<name>`, the slice-4 switch: the bridge stops the agent, copies the session's `session_files`
  from the old folder to the new one, starts it on `<name>` and loads the session. A lane mid-turn or
  `rate-limited` then gets one prompt to go on; an idle lane just waits on the new account. A lane mid tool
  call moves once that call ends. A moved lane is on `auto` with `<name>` current, so its next limit moves it
  again, and its `account` event says `why: owner`. When the move fails, for example as the session cannot be
  copied, the lane starts again on its old account with the reason as its note: its state is `error` when the move
  stopped a turn, which does not go on by itself, and else the one it had.

`default`'s sessions are copied from the record's `default_folder` (Claude Code: `~/.claude`); nothing is ever
written there. Moving a healthy lane costs it its prompt cache: the owner accepts that by running the verb.

What stays, listed in `stayed` with the reason: a lane on another named account, one already on `<name>`, a
terminal that is not an ACP or stream lane (it is never switched), and every lane of a provider without
`session_files`. A run on another machine is not this host's lane and is not listed: re-pointing its key on a
switch is the token proxy's (#265).

## An expired login

An expired login ends the turn at once: the state is `error` with the note `auth: <the agent's line>`
(for `claude-acp`, e.g. `auth: Failed to authenticate: OAuth session expired and could not be refreshed`),
and the `reply` event carries that text with `stop_reason` `auth_error`. A session that cannot start or load for that
reason has no turn to end: its lane exits with the same state and note. Either way the account is marked signed out,
an account that is only a key too. To recover, check
`shed account status <provider> <name>`, log in again (`shed account login <provider> <name>`), then
`send` the prompt again; the session needs no restart. shed also checks the account again by itself, and ends the mark
when that check shows the login works ([limits.md](limits.md#when-an-account-is-checked-again)).

shed knows an expired login by either of two signs:

- ACP's login-required error, for every agent: the code `-32000` with the message `Authentication required`, alone or
  followed by `: <why>`. The code alone is not enough, as agents use it for other errors, and
  `Authentication required for MCP Server: …` is about an MCP server's login, not the account's.
- a line the agent's [provider record](../acp/provider-records.md) lists. One in `auth_errors` counts only in the
  message of the error that ended the turn or stopped the session, or in the top strings of its data, so neither a
  reply that quotes it nor an older error deeper in the data changes anything. A limit nearer the top of the error goes
  first ([lane-states.md](../acp/lane-states.md)).
  One in `auth_failures` counts in the reply too: only Claude's record has it, as Claude Code reports a login error as
  its reply. The other built-in records get a line only from a failure that was recorded.

What each agent does with an invalid login, recorded ([replay.md](../acp/replay.md#login-failures)) but where noted:

| agent | the failure | known by |
|---|---|---|
| `claude-acp` | a login error in the reply or the turn's end (not recorded there) | both signs |
| `codex-acp` | an expired token when a session starts; one refused in a turn (read in its code) | the ACP error |
| `codex-acp` | a refresh OpenAI refuses when a session starts | `auth_errors` |
| `gemini` | no login in the folder, or a refused API key | `auth_errors` |
| `opencode` | a refused DeepSeek key | `auth_errors` |
| `pi-acp` | a refused DeepSeek key | the ACP error |
| `gemini` with a Google login | not captured: a new session opens a sign-in page and waits | nothing |
| `antigravity-acp` with no sign-in method set | an error when a session starts (seen, not recorded) | the ACP error |
| `antigravity-acp` with a Google login | not captured: a new session opens a sign-in page and waits | nothing |
| `copilot-365` | not captured: its sign-in is in the user's keychain, so no throwaway folder can hold an invalid one | nothing |

A turn of the last three that says nothing ends by the idle timeout instead, and the account still reads as signed in.
The idle timeout covers a turn, not a session that is still starting: that lane waits until the sign-in is done or it
is killed.
