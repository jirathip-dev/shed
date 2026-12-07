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
