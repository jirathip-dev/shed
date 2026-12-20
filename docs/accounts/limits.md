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
or a CLI that skipped the fetch) leaves no reading, never the old one.

A reading stands for `usage.fresh` seconds. Every minute shed reads again each signed-in account that has a
run and a reading older than that (a lane's `quota` counts as one); `account.ls` reads a stale account again in the background, so the next
call shows it. `checked_at` is when it last read one. A status check that did not complete (timed out, did not
start) keeps the account's state and `checked_at` and sets `retry_at`: the account is read again then, whatever its
state, a minute after the first such check and doubling up to half an hour.

An account becomes `limited` when a lane on it reports `rate-limited`. It stays limited until
`limited_until`: the reset the lane's limit line carries (read by `when`), else the reset of the fullest
window in a usage reading taken at once, else now plus the record's `usage.hold`. A later reading whose
fullest window is under 100 % ends it early. A run on a limited account is refused `ACCOUNT_LIMITED`, and
`auto` skips it ([choice.md](choice.md)).
