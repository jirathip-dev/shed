# shed-client

The one client for shed's socket: the handshake, a pool, typed calls and streams.

```toml
shed-client = "0.2"
```

## Protocol compatibility

- `shed_client::check_protocol(server)` is the one protocol check a caller reads: `Ok` for a server protocol in
  `MIN_PROTOCOL..=shed_client::proto::PROTOCOL`, else a `ProtocolError` naming the server's number and this
  client's range, so a caller never hard-codes a protocol number of its own. The handshake itself also takes a
  newer server whose `oldest` still covers this client.
- A wire change (a method, field or type dropped or retyped) raises `PROTOCOL`. The crate version is the Rust API's
  SemVer and moves on its own.
- A server keeps answering clients down to its `OLDEST_PROTOCOL` for at least the window of the last two published
  shed-client minor versions or 90 days, whichever is longer.
- Dropping an old protocol (raising `OLDEST_PROTOCOL` or `MIN_PROTOCOL`) is a shed-client minor version bump before
  1.0, with a changelog line naming the protocols dropped.

Licensed under MIT or Apache-2.0, at your option.

## Finding a conversation

Use `Calls::sessions_ls` with `SessionsLsParams` to filter saved sessions by source, agent and labels.
These filters narrow results. The application still authorizes each transcript before passing it to
`shed_client::transcript::search(&events, query, limit)`. Supply ordered events from one session,
including whole turns. The result contains at most `limit` matching message sequence numbers, newest first;
a blank query is rejected with `BlankQuery`.
Search uses Unicode lowercase substring matching and skips tool events. It reads no files or sockets.

## Tool fixtures

With the `fake` feature, call `fake::Server::tool_plan(expected, reply)` with synthetic
`CheckParams` and `CheckReply` to install matching `tools.check` and `run` handlers on the
fake socket. Preflight and tool-enabled launches must match the planned agent and tools;
mismatches, missing tools and invalid `warm` or raw `mcp_servers` combinations are refused
before creating a terminal. Ordinary runs without `tools` keep using the default fake
lifecycle. The fixture resolves no secrets, launches no programs and contacts no endpoints;
use synthetic references because the fake records request parameters.
