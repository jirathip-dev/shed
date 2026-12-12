- The key flow drives (protocol 11): each proxy key is bound to its run's id (`run`, sent as `run`'s `id`)
  and `proxy.keys` gives it a `flow` (`issued`, `in_use` or `ended`, since when, the row, and `stuck` while an
  escalation stands). A key ends only when the shed on its machine says that run is `gone` (or freed), or on
  `proxy.revoke`; a `run` whose answer was lost is looked for (`find`, tried again twice 60 s apart, then
  `stuck: key-unknown`) instead of revoked, and another run of the same name, a listing without the run, or
  an `rm` passed through the main host end nothing. `state` stays, read from the flow, until the old fields
  go (#721).
