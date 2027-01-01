# The token proxy: a run on another machine with a per-run key

A run on another machine never gets an account's token. `run` with `machine` and `account` (a name or `auto`)
makes a key for that one run, `shk-` and 48 hex digits, and sends the far shed the record's two `[proxy]`
variables instead: `base_url_var` points at the machine's relay, `key_var` holds the key. The account needs a
live login (a setup token from `shed account login <provider> <name> --token` or `account add --token-file`, or one
`[proxy.oauth]` reads) and its record a `[proxy]` table with both variables, else the run is `ACCOUNT_LOCAL_ONLY`; a machine whose forward is down, or whose shed is under
protocol 5, is `NO_PROXY`.

## The path of a call

- The agent calls `http://127.0.0.1:<port>` on its machine. That shed's relay (`proxy.relay`) keeps one loopback
  port for good (`relay-port` beside its state file) and passes the bytes to the newest forward's socket; it holds
  no key and no token.
- The main host asks the machine `proxy.relay` when its link comes up and holds `ssh -R <socket>:proxy.sock` beside
  the link, restarting it with a fresh socket whenever it ends. `machine.ls` shows the relay port as `link.proxy`
  while that `ssh` runs. It ends with the link, and with the server.
- `proxy.sock` (0600, beside `shed.sock`) is the proxy. It finds the key by its sha256 in `proxy-keys.json`
  (0600; the key itself is kept nowhere), checks the path against the record's `paths` before any token file
  opens, drops the caller's `authorization`, `x-api-key` and hop-by-hop headers, adds the record's `auth` and
  `append` headers and calls `upstream` through `curl`, its config, the token in it, over stdin. The answer comes
  back without its `set-cookie` headers.

## A key's life

A key is bound to its run's id: the main host sends `run` an `id` (the caller's, else one it makes) and the key keeps
it as `run`. A fact speaks for a key only when it names the key's run id, and also the key's terminal once that is
known. A shed gives one id to one terminal only (another name is `NAME_TAKEN`), but an older one may run two with
the same id. `proxy.keys` shows the key's place in the key flow as `flow` ([the table](../flows.md)); `state` is read
from it.

| event | the key |
|---|---|
| `run` on a machine with an account | made, `issued` (`live`); nothing but the run's answer speaks for it until that answer |
| the run answers with a terminal; or the shed there lists the run, or a flow event says it moved, other than to `gone` | `in_use` (`live`) |
| the run answers with an error | `ended` |
| the answer is lost (`NO_LINK`) | stays `issued`; `find` lists the machine once its link is up, tried again twice 60 s apart, then `stuck: key-unknown` |
| the shed there says the run is `gone` or freed (a `flow` event, or the listing read when the link comes up) | `ended` |
| `proxy.revoke <id>` (`shed proxy revoke`) | `ended` (`revoked`) |
| the lane, on `auto`, hits a limit | the account is marked `limited`, the key signs with the next account's token, and the lane gets one prompt to go on |

A `run` sent again with the same `id` makes one more key, because the main host cannot tell which call started the
run. All of them move and end with that run. A limit the lane reports counts for the account of the key that signed
its calls, not of the newest one. A repeat answered with a run that is already `gone` ends its key at once,
and when the run ends before the answer arrives, the main host lists the machine to check.

Another run of the same name, a listing that does not show the run (a machine moved to another shed), or a
removed machine end nothing: `proxy.revoke` does. `proxy.keys` (`shed proxy keys`) lists every key, newest first,
never a key itself.

A call with an ended or unknown key gets a 401 with `x-should-retry: false`, so the agent stops at once.

## A refused token

An upstream 401 marks the account's token `rejected` (`account.ls`'s `token.rejected`) once, however many lanes
use it; the proxy then signs with the account's `[proxy.oauth]` login if it has one, else answers 401 itself, naming
the `--token` login, until a new token is saved.

## Interactive OAuth logins and cloud lanes

Providers declaring `[proxy.oauth]` (Claude, Codex, and Antigravity) also sign calls from the host's
existing interactive OAuth logins without requiring a `--token` setup token: `proxy.sock` reads the host
credential file (or macOS Keychain when `keychain = true`), refreshes expired tokens locally on expiry or
upstream 401, answers configured `synthetic_refresh_path` requests locally, and translates Cloud Code
gateway calls when `mode = "cloud-code"`. Cloud lanes (`shed run --cloud`) issue a per-run key bound to
the local lane's run id and reach `proxy.sock` over [the VM's tunnel](../hosts/cloud.md) without a far `shed`.
Antigravity's cloud lanes [do not work yet](../hosts/cloud.md) (#915).

### `[proxy.oauth]` keys

The login is one JSON file; the pointers below are JSON pointers (`/tokens/access_token`) into it.

| key | what it says |
|---|---|
| `file` | the login file, relative to the account's config folder |
| `keychain` | with `true`, the record's `[credentials]` keychain item is read before `file` |
| `access_token`, `refresh_token` | pointers to the two tokens; a refresh writes the new ones back to `file` |
| `expires_at` | pointer to the expiry (unix seconds, milliseconds or RFC 3339); without a value there, the `exp` of a JWT access token |
| `account_id` | pointer to the account or project id; `mode = "cloud-code"` sends it as the call's project and refuses a call without it |
| `account_id_header` | the upstream header that carries `account_id`, replacing the caller's own |
| `token_uri_pointer`, `refresh_url` | where a refresh is posted: the URL the pointer finds in the file, else the fixed one |
| `client_id_pointer`, `client_id` | the OAuth client id a refresh names: the one the pointer finds in the file, else the fixed one |
| `client_secret_pointer` | pointer to the client secret, sent with a refresh when the file holds one |
| `refresh_format` | the body of a refresh: `form` (the default) or `json` |

A call refreshes an access token that has under 60 seconds left, or once after an upstream 401. Refresh tokens work
once, so:

- One call at a time refreshes a login; the others wait and use what it saved.
- A refresh is saved only while the account it began on is still there and its file still holds the refresh token that
  was sent; else the login that is there by then is left alone and used.
- The new tokens go back to the file they came from, through a link if it is one, and the expiry keeps the form it had
  (a number in seconds or milliseconds, or an RFC 3339 text with its zone). A login whose file cannot be written is
  not refreshed.
- A login read from the keychain is never refreshed: a second program that uses up its refresh token would sign the
  host's own agent out. The proxy reads the item at every call, so it signs with whatever the host's agent refreshed;
  past its expiry it answers 401 and says so. A setup token (`--token`) has no such limit.

### Signing in the agent on the VM

`[proxy.vm]` holds the agent's `cmd`, `env` and placeholder `files` on the VM, and `session_effort` for an agent that
ignores the record's `effort_args`. An agent that takes its endpoint over
ACP rather than from variables also sets:

- `acp_auth_method`: the method id of the ACP `authenticate` call shed sends right after `initialize`.
- `acp_auth_meta`: that call's `_meta`, a JSON object as text in which `{port}` is the forwarded port and `{key}` the
  run's proxy key.
