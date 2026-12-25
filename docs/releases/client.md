# Client releases (#267)

An orchestrator, cooee and any other client depend on shed's client crates at a tag instead of hand-rolling a client:

```toml
shed-client = { git = "https://gitlab.com/guyjrt/shed", tag = "client-v4.0" }
shed-secrets = { git = "https://gitlab.com/guyjrt/shed", tag = "client-v4.0" }   # a program's own secrets (docs/hosts/secrets.md)
```

The release pipeline's `publish` step runs on a main sha once the owner approves its run card. `scripts/client-tag.sh`
finds the newest `client-v*` tag reachable from the commit and, when `crates/shed-proto` or one of its parts, `crates/shed-record`,
`crates/shed-client`, `crates/shed-catalog` or `crates/shed-secrets` changed since then (or there is no tag yet), makes `client-v<PROTOCOL>.<n>` on it
in the forge's bare repo, and the mirror push carries it:
`<PROTOCOL>` is `shed_proto::PROTOCOL` at that commit and `<n>` counts from 0 within each protocol. A run with no
client change, or a re-run on a tagged commit, makes nothing. The tag is git only, with no release assets; the client crates' public home is
gitlab.com/guyjrt/shed, where the mirror push carries every tag, and shed's binaries are its `v*` GitLab releases
([pipeline](pipeline.md#cutting-a-release-637)).

`scripts/client-tag.sh [<commit>]` prints the tag it would make, or `no client change since <tag>`; `--tag` makes it.
