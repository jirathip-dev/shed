# Usage and limit marks

shed reads an account's usage with the record's `[usage]` probe (its command in the account's folder, read by
the windows' markers) whenever it runs the status command: `account.status`, after a login, and on a beat.
Claude's probe sends Claude Code's `get_usage` control request (no model call, and no settings, hooks, MCP servers,
plugins or saved session) and names its windows `5h` and `7d`; Codex's asks `codex app-server` for `account/rateLimits/read` and names
each window by its length (`5h`, `7d`, `30d`). Antigravity has none: its ACP server has no quota call, and
`agy -p /usage` reads agy's own login, not the account's folder.

A reading (`usage` in `account.ls` and `account.status`: its `windows`, each `id`, `used_pct` and
`resets_at`, and `read_at`, its age) has no provider-specific field. `extra` says whether the account draws paid
extra usage now, when the source says: a probe's `extra` line (Claude's: extra usage is on and a window is
full), or the lane's report. A lane on an account also fills it: a `quota` event (Claude's `rate_limit_event`,
its `unifiedWindows` and `isUsingOverage`) becomes the account's reading. A probe that reads no window (no data,
or a CLI that skipped the fetch) leaves no reading, never the old one.

A reading stands for `usage.fresh` seconds. Every minute shed reads again each signed-in account that has a
run and a reading older than that (a lane's `quota` counts as one); `account.ls` reads a stale account again in the background, so the next
call shows it. `checked_at` is when it last read one.

An account becomes `limited` when a lane on it reports `rate-limited`. It stays limited until
`limited_until`: the reset the lane's limit line carries (read by `when`), else the reset of the fullest
window in a usage reading taken at once, else now plus the record's `usage.hold`. A later reading whose
fullest window is under 100 % ends it early. A run on a limited account is refused `ACCOUNT_LIMITED`, and
`auto` skips it ([choice.md](choice.md)).

## Balance

A provider record may have a `[balance]` table: the API's `url`, the `auth` header (`{token}` stands for the
key), the keys and indexes down to the answer's `currency` and `total` (a number or a numeric string), and
`fresh`, the seconds a reading stands. shed's built-in `deepseek` record has one:

```toml
id = "deepseek"
agent = "deepseek"
token_var = "DEEPSEEK_API_KEY"
[balance]
url = "https://api.deepseek.com/user/balance"
auth = "Authorization: Bearer {token}"
currency = ["balance_infos", 0, "currency"]
total = ["balance_infos", 0, "total_balance"]
fresh = 600
```

A record with no `config_dir_var` has accounts that are only a key: `shed account add deepseek work
--token-file <file>` (0600) saves the key, makes no folder and no `default`, has no login, and the account is
`ready` while it holds a key. The probe runs with the status check, and `account.ls` reads a stale one again in
the background: one `curl` whose config, the auth header with the key in it, goes over its stdin, so the key is
in no argument, output or log. The reading is the account's `balance` (`currency`, `total`, `read_at`) and
shows in `shed account ls`'s `USAGE` column. A 401 marks the key `rejected`, and the probe sends it no more
until a new key is saved. What a low balance means (`warn_below`, an alert) is the caller's.

## Month spend

An API-key account (a record with no `config_dir_var`) adds up what its lanes use: each `usage` event of a
lane on it adds the change in the session's `total` tokens, and the change in the event's own `cost`, else
those tokens priced by the record's `[price]` table (per million tokens):

```toml
[price]
currency = "USD"
input = 0.27
cache_read = 0.07
cache_write = 0.27
output = 1.10
```

With neither, the tokens still count and the month's `cost` is `"unknown"` (also when two currencies meet).

Many agents report no tokens (no `[quota]`, and ACP's `usage_update` carries none). For a month whose lanes
reported none, the cost is the balance's drops instead: each balance reading lower than the one before (same
currency) adds the difference, and a rise (a top-up) adds nothing, so the cost trails the spend by at most one
reading. `spend.source` says which it is: `usage` (the lanes' own cost or `[price]`) or `balance`.
The totals are the account's `spend` (`month` as `YYYY-MM`, `tokens`, `cost`, `source`) in `account.ls` and
`account.status`, kept in `accounts.json` across restarts and upgrades. They are this machine's only, and start
again at the first usage of a new month in the machine's local time; a past month's are not shown.

## Daily usage

Each usage reading of a lane on an account, API-key or not, also adds its tokens and cost to that account's row
for the day (the machine's local date) and the lane's ACP agent, in `accounts.json` beside the month. No reading
is taken for it; a client that was closed still sees the days it missed. `account.usage` returns the rows from
`from` to `to` (`YYYY-MM-DD`, both included), optionally only one `account` or `agent`. Rows older than
`keep_days` of `[usage]` in the config file (default 90) are dropped.
