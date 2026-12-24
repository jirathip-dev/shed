- A session whose agent counts tokens but sent no `usage_update` no longer shows a context window of 0 of 0: its `usage`
  leaves `used` and `size` out, and `shed top` shows `-`. Protocol 13: `AcpUsage.used` and `AcpUsage.size` are optional
  (`Option<u64>` in `shed-proto`); a client on an older protocol still gets them as 0, also in `read`'s events. The state
  file and the transcripts keep the 0s, so the release before still reads them after a rollback, and a window of 0 an
  older build saved shows as `-`.
