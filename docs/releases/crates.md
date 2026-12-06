# crates.io releases (#640)

shed-proto and shed-client are on crates.io, so an orchestrator, cooee and any other client depend on
`shed-client = "0.1"` instead of a git pin. They are the only published crates: every other crate in the workspace
stays `publish = false`.

## Versions

Each of the two crates has its own `version` in its `Cargo.toml`, SemVer for its Rust API, apart from the workspace's
shed version and apart from the wire `PROTOCOL`. The workspace's path dependencies on them carry the same `version`,
so `cargo publish` accepts them. A change to either crate's public API bumps its version on staging, like any other
change; shed-client's bump comes with shed-proto's when it re-exports a changed type. The protocol compatibility rule
and window are in [shed-client's README](../../crates/shed-client/README.md#protocol-compatibility).

The `package` gate runs `cargo package` and `cargo publish --dry-run` for both on every change to them, so a file
outside a crate's folder or a path dependency without a version fails before a release.

## The publish job

The release tag is the main `v<semver>` tag ([pipeline.md](pipeline.md)); there are no per-crate tags. Build and test
stay on the local pipeline. The mirror push carries the tag to the GitLab.com mirror, whose only job,
`publish-crates` in `.gitlab-ci.yml`, runs on a shared runner and calls `scripts/crates-publish.sh`:

1. For shed-proto, then shed-client, it reads the crate's version and asks crates.io whether that version exists;
   one that does is skipped, so a release that did not bump a crate, or a re-run, publishes nothing twice.
2. Before the first crate it publishes, it trades the job's OIDC id token (`CRATES_IO_ID_TOKEN`, audience
   `crates.io`) for a short-lived crates.io token (trusted publishing); no token is stored in the mirror's
   variables. The token is revoked when the script exits.
3. `cargo publish --locked -p <crate>` publishes it; cargo waits until crates.io serves shed-proto before
   shed-client is published against it.

## Owner steps

- The first publish of each crate is by hand from main (`cargo publish -p shed-proto`, then `-p shed-client`): a crate
  must exist before a trusted publisher can be set on it.
- On crates.io, add a GitLab trusted publisher to each of the two crates: the mirror's namespace and project, and the
  workflow file `.gitlab-ci.yml`.
- On crates.io, turn off token publishing for both crates once the first job has published through the trusted
  publisher.
