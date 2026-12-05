- Self-update follows signed releases only (#638): a pass takes the newest `v<semver>` release on its channel, never
  main's head, and rejects one whose `SHA256SUMS.sig` does not verify against the release key built into shed.
  `[update]` in shed's config file sets `source` (http(s) or `file://`), `enabled = false` (no-op passes, no update
  job) and `pin = "<x.y.z>"`; `$SHED_UPDATE_REPO` is gone.
