- The account flow drives (protocol 8): `account.ls` and `account.status` give each account a `flow`
  (`signed_in`, `signed_out`, `at_limit` or `switched`, since when, the row, and `stuck` while an escalation
  stands). Moving `auto` runs off an account at its limit is the flow's `switch` action: tried again twice
  30 s apart, then `stuck: no-switch` when every account of that agent is at its limit. `state` stays, read
  from the flow, until the old fields go (#720).
