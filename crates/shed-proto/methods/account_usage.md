wire: account.usage
params: UsageParams
result: Vec<UsageDay>
script: guarded

Each account's tokens and cost per day and per ACP agent on this machine, from `from` to `to` (`YYYY-MM-DD`, both included), by day, then provider, account and agent; `account` and `agent` filter them.
Each usage reading of a lane on an account adds to its day's row (its own cost, else its tokens by the record's `[price]`; `"unknown"` without either); a day is the machine's local date.
Rows are kept `keep_days` of `[usage]` in the config file days (default 90); an invalid date is `INVALID_PARAMS`.
