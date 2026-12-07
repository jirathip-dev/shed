- shed remembers the models each ACP agent reported on each account (`models.ls`, `shed models ls [--agent]
  [--account]`), kept in the state folder across restarts, and refreshes a missing or day-old entry once a day
  by starting the agent on each ready account without a prompt (`probe = false` under `[models]` turns it off).
