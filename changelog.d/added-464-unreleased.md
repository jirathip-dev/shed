- Account end dates: `shed account set <provider> <name> --ends YYYY-MM-DD` (`account.set`; `--clear-ends`
  drops it). From the day before, `auto` skips the account for new runs, `shed account ls` shows `ending`, then
  `ended`, and the server warns once on its log. A sign-in from then on, or a later date, clears it.
