- Protocol 12 drops the pre-flow wire fields and types (`TerminalInfo.state`/`State`, `Link`/`LinkState`,
  `machine.links`, `Account.state`/`AccountState`, `ProxyKey.state`/`KeyState`) and the shadow-week disagreement
  reporter (`flow.report` keeps its counts without `disagreements`); callers read `flow` and `machine.ls` (#722).
