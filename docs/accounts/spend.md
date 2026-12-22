# Spend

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
Two costs add only when their `currency` matches; a sum of finite `amount`s too large for a number stops at the
largest finite one (or the most negative) instead of becoming infinite.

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
