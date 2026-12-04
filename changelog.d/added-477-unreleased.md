- Each usage reading of a lane on an account now also adds its tokens and cost to a daily row per account and
  ACP agent, kept beside the month's spend. The new `account.usage` method returns the rows for a date range,
  filtered by `account` and `agent`. Rows are kept `keep_days` of `[usage]` in the config file (default 90).
