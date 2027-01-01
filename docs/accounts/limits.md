# Usage limits

shed reads an account's usage with the record's `[usage]` probe (its command in the account's folder, read by
the windows' markers) whenever it runs the status command: `account.status`, after a login, and on a beat.
Claude's probe sends Claude Code's `get_usage` control request (no model call, and no settings, hooks, MCP servers,
plugins or saved session) and names its windows `5h` and `7d` (plus model-family windows when reported); Codex's asks
`codex app-server` for `account/rateLimits/read` and names each window by its length (`5h`, `7d`, `30d`); Antigravity's
asks Cloud Code's `retrieveUserQuotaSummary` with the account's own sign-in and names its windows `5h` and `7d`.

A reading (`usage` in `account.ls` and `account.status`: its `windows`, each `id`, `used_pct` and
`resets_at`, and `read_at`, its age) has no provider-specific field. `extra` says whether the account draws paid
extra usage now, when the source says: a probe's `extra` line (Claude's: extra usage is on and a window is
full), or the lane's report. A lane on an account also fills it: a `quota` event (Claude's `rate_limit_event`,
its `unifiedWindows` and `isUsingOverage`) becomes the account's reading. A probe that reads no window (no data,
or a CLI that skipped the fetch) leaves no reading, never the old one. `shed account ls` leaves out a window whose
`resets_at` has passed, and shows `-` when nothing is left; `--json` keeps it.

## When an account is checked again

Every minute shed checks again each account whose last check is too old, with or without a run on it; `account.ls`
does the same in the background, so the next call shows it. `checked_at` is when a check last
completed, and `shed account ls` shows its age as `CHECKED`. The interval
comes from the record and what the last check said:

| the account | is checked again |
|---|---|
| signed in, the record has `[usage]` or `[balance]` | after the shorter `fresh` of the two (a lane's `quota` counts as a usage reading) |
| signed in, the record has only `status` | after half an hour |
| the status command said signed out, and it is not `drifted` | after half an hour, so a login made outside shed is noticed |
| its two copies of the login differ and it is `drifted` ([drift.md](drift.md)), whatever the status command said | at the pace of a signed in one |
| the status check did not complete (timed out, did not start), or without a `status` the probe did not answer | at `retry_at`: a minute after the first such check, doubling up to half an hour; its state and `checked_at` stay |
| a session reported a login error | at `retry_at`, on the same schedule, counted from the error |

A record without a `status` command has only its probes: they run while the account is signed in, and at `retry_at`
after a login error. An account with a login running is left alone until that login ends.

A session's login error ([what counts as one](accounts.md#an-expired-login)) marks the account signed out, and `auto` skips it. What ends the
mark is what shows the login works again:

- a record with `[usage]`: a later usage reading. The status command alone is not enough, as it may only read the
  saved login;
- a record without: a later status check that says signed in;
- an account on its key alone, with `[balance]`: a later balance reading, as the key is what reads it;
- any: a newer saved token. Where the record has no `[balance]`, nothing else can end the mark of an account on its key
  alone.

`status` of some records only tests that a login file is there, so for those a signed-in reading does not show that the
login works.

The account's `line` has the session and the time (unix seconds) of the error that holds; `shed account ls` shows that
time in UTC and its age. While the account's two copies of the login also differ, the `line` says which login to run
instead ([drift.md](drift.md)), and the error and its time are not shown.

## Limits

An account becomes `limited` when a lane on it reports `rate-limited`. It stays limited until
`limited_until`: the reset the lane's limit line carries, when it is still ahead (read by `when`, so not Codex's `Dec 28th, 2026 6:47 PM`,
which names no zone), else the reset of the fullest window in a usage reading taken at once, else now plus the
record's `usage.hold`; that guess never replaces a known reset that is still ahead, and neither does the reset of
a limit found earlier whose usage was read slowly. A later reading whose fullest window
is under 100 % ends it early. A limit found while a newer check ran holds too, unless that check read it under 100 %. A run
on a limited account is refused `ACCOUNT_LIMITED`, and `auto` skips it ([choice.md](choice.md)).
