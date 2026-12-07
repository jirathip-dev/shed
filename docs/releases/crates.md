# crates.io releases (#640, #673, #675)

shed-proto, shed-client, shed-catalog, shed-skills and shed-secrets are on crates.io, so an orchestrator, cooee and
any other client depend on `shed-client = "0.2"` (and the others) instead of a git pin. They are the only published
crates: every other crate in the workspace stays `publish = false`.

## Versions

The five crates share one version, the workspace's (`version.workspace = true`): shed's release version is theirs,
so `0.2.0` is shed 0.2.0 and all five crates at 0.2.0. Their `[workspace.dependencies]` path entries carry the same
`version`, so `cargo publish` accepts the crates that depend on them; a release bumps the workspace version and those
five entries together. The wire `PROTOCOL` moves on its own. The protocol compatibility rule and window are in
[shed-client's README](../../crates/shed-client/README.md#protocol-compatibility).

The `package` gate runs `cargo package` for all five (shed-client a second time with its `fake` feature) and
`cargo publish --dry-run` for them on every change to them, so a file outside a crate's folder or a path dependency
without a version fails before a release. The dry-run of shed-client and shed-catalog needs shed-proto at the same
version on crates.io; until it is published the gate says so and relies on `cargo package`, which builds both against
the packaged shed-proto.

## The publish job

The release tag is the main `v<semver>` tag ([pipeline.md](pipeline.md)); there are no per-crate tags. Build and test
stay on the local pipeline. The mirror push carries the tag to the GitLab.com mirror, whose only job,
`publish-crates` in `.gitlab-ci.yml`, runs on a shared runner and calls `scripts/crates-publish.sh`:

1. For shed-proto, then shed-client, shed-catalog, shed-skills and shed-secrets, it reads the crate's version and
   asks crates.io whether that version exists; one that does is skipped, so a re-run publishes nothing twice.
2. Before the first crate it publishes, it trades the job's OIDC id token (`CRATES_IO_ID_TOKEN`, audience
   `crates.io`) for a short-lived crates.io token (trusted publishing); no token is stored in the mirror's
   variables. The token is revoked when the script exits.
3. `cargo publish --locked -p <crate>` publishes it; cargo waits until crates.io serves shed-proto before
   shed-client and shed-catalog are published against it.

## Owner steps

- shed-proto and shed-client exist on crates.io (0.1.0) and have their GitLab trusted publisher.
- shed-catalog, shed-skills and shed-secrets are new at 0.2.0. Their first publish is by hand from main, after the
  job (or a hand `cargo publish -p shed-proto`) has put shed-proto 0.2.0 on crates.io: `cargo publish -p shed-catalog`,
  then `cargo publish -p shed-skills` and `cargo publish -p shed-secrets`. A crate must exist before a trusted
  publisher can be set on it; the job then skips all three at 0.2.0.
- On crates.io, add a GitLab trusted publisher to shed-catalog, shed-skills and shed-secrets: the mirror's namespace
  and project, and the workflow file `.gitlab-ci.yml`.
- On crates.io, turn off token publishing for all three once the first job has published through the trusted
  publisher.
