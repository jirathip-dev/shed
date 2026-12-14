# The token proxy: a run on another machine with a per-run key

A run on another machine never gets an account's token. `run` with `machine` and `account` (a name or `auto`)
makes a key for that one run, `shk-` and 48 hex digits, and sends the far shed the record's two `[proxy]`
variables instead: `base_url_var` points at the machine's relay, `key_var` holds the key. The account needs a
live setup token (`shed account login <provider> <name> --token`, or `account add --token-file`) and its record a
`[proxy]` table, else the run is `ACCOUNT_LOCAL_ONLY`; a machine whose forward is down, or whose shed is under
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
  `append` headers and calls `upstream` through `curl`, its config, the token in it, over stdin.

## A key's life

A key is bound to its run's id: the main host sends `run` an `id` (the caller's, else one it makes) and the key keeps
it as `run`. Every fact about the key is matched by that id, never by the terminal's name. `proxy.keys` shows its
place in the key flow as `flow` ([the table](../flows.md)); `state` is read from it.

| event | the key |
|---|---|
| `run` on a machine with an account | made, `issued` (`live`); nothing but the run's answer speaks for it until that answer |
| the run answers with a terminal; or the shed there lists the run, or a flow event says it moved, other than to `gone` | `in_use` (`live`) |
| the run answers with an error | `ended` |
| the answer is lost (`NO_LINK`) | stays `issued`; `find` lists the machine once its link is up, tried again twice 60 s apart, then `stuck: key-unknown` |
| the shed there says the run is `gone` or freed (a `flow` event, or the listing read when the link comes up) | `ended` |
| `proxy.revoke <id>` (`shed proxy revoke`) | `ended` (`revoked`) |
| the lane, on `auto`, hits a limit | the account is marked `limited`, the key signs with the next account's token, and the lane gets one prompt to go on |

Another run of the same name, a listing that does not show the run (a machine moved to another shed), or a
removed machine end nothing: `proxy.revoke` does. `proxy.keys` (`shed proxy keys`) lists every key, newest first,
never a key itself.

## A refused token

An upstream 401 marks the account's token `rejected` (`account.ls`'s `token.rejected`) once, however many lanes
use it; the proxy then answers 401 itself, naming the `--token` login, until a new token is saved.
