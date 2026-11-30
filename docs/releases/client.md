# Client releases (#267)

Drover, cooee and any other client depend on shed's client crates at a tag instead of hand-rolling a client:

```toml
shed-client = { git = "https://github.com/jirathip-dev/shed", tag = "client-v4.0" }
shed-secrets = { git = "https://github.com/jirathip-dev/shed", tag = "client-v4.0" }   # a program's own secrets (docs/hosts/secrets.md)
```

The release workflow's `client-tag` job runs after `ci` ends green on a push to main. `scripts/client-tag.sh`
finds the newest `client-v*` tag reachable from the commit and, when `crates/shed-proto`, `crates/shed-client`,
`crates/shed-catalog` or `crates/shed-secrets` changed since then (or there is no tag yet), pushes `client-v<PROTOCOL>.<n>` on it:
`<PROTOCOL>` is `shed_proto::PROTOCOL` at that commit and `<n>` counts from 0 within each protocol. A run with no
client change, or a re-run on a tagged commit, pushes nothing. The tag is git only, with no release assets.

Starting the workflow by hand without `publish=true` (`gh workflow run release.yml -R jirathip-dev/shed`, optionally
with `-f sha=<main sha>`) is a dry run: it builds and publishes nothing and prints the tag it would push for the
dispatched ref (or that sha), or `no client change since <tag>`. Locally,
`scripts/client-tag.sh [<commit>]` prints the same; `--push` pushes it.
