# crates.io releases (#640, #673, #675, #691)

All 12 workspace crates are on crates.io: the libraries shed-proto, shed-client, shed-catalog, shed-skills and
shed-secrets, which an orchestrator, cooee and any other client depend on (`shed-client = "0.2"` instead of a git pin),
and the program as `shed-cli` with the six crates it needs: shed-core, shed-pattern, shed-search, shed-script,
shed-accounts and shed-server. The name `shed` on crates.io is an unrelated crate, so the program's package is
`shed-cli`; its binary is still `shed`, so `cargo install --locked shed-cli` installs `shed`. That build is from
source with no signature check; the signed release with `shed self-update` stays the recommended install
([install.md](install.md)). Every crate's full source is public on crates.io for good.

| Crate | Depends on (shed crates) |
| --- | --- |
| shed-proto | none |
| shed-core | none |
| shed-pattern | none |
| shed-secrets | none |
| shed-skills | none |
| shed-client | shed-proto |
| shed-catalog | shed-proto |
| shed-search | shed-pattern, shed-proto |
| shed-script | shed-pattern |
| shed-accounts | shed-core, shed-proto |
| shed-server | shed-accounts, shed-catalog, shed-client, shed-core, shed-pattern, shed-proto, shed-script, shed-search, shed-secrets |
| shed-cli | shed-client, shed-server, shed-skills (shed-core for its tests) |

## Versions

The 12 crates share one version, the workspace's (`version.workspace = true`): shed's release version is theirs,
so `0.2.0` is shed 0.2.0 and every crate at 0.2.0. Their `[workspace.dependencies]` path entries carry the same
`version`, so `cargo publish` accepts the crates that depend on them; a release bumps the workspace version and those
entries together. The wire `PROTOCOL` moves on its own. The protocol compatibility rule and window are in
[shed-client's README](../../crates/shed-client/README.md#protocol-compatibility).

A crate builds only from files inside its folder. A file it shares with another place (the build scripts' `collect.rs`,
the release's `allowed_signers`, the client skill shed-cli writes) is a symlink in the crate's folder, which
`cargo package` copies into the tarball.

The `package` gate runs `cargo package --workspace` (each crate built from its tarball, against its dependencies'
tarballs) and `cargo publish --dry-run --workspace` on every change to a crate, so a file outside a crate's folder or
a path dependency without a version fails before a release. It also checks that `scripts/crates-publish.sh` lists
every crate and each one after every shed crate it depends on.

## The publish job

The release tag is the main `v<semver>` tag ([pipeline.md](pipeline.md)); there are no per-crate tags. Build and test
stay on the local pipeline. The mirror push carries the tag to the GitLab.com mirror, whose only job,
`publish-crates` in `.gitlab-ci.yml`, runs on a shared runner and calls `scripts/crates-publish.sh`:

1. For each crate in the table's order (each after every crate it depends on), it reads the crate's version and
   asks crates.io whether that version exists; one that does is skipped, so a re-run publishes nothing twice.
2. Before the first crate it publishes, it trades the job's OIDC id token (`CRATES_IO_ID_TOKEN`, audience
   `crates.io`) for a short-lived crates.io token (trusted publishing); no token is stored in the mirror's
   variables. The token is revoked when the script exits.
3. `cargo publish --locked -p <crate>` publishes it; cargo waits until crates.io serves it before the next crate is
   published against it.

## Owner steps

A crate's first publish is by hand: crates.io's trusted publishing can only be set up on a crate that exists.

- shed-proto and shed-client exist on crates.io and have their GitLab trusted publisher; shed-catalog, shed-skills
  and shed-secrets are published by hand at 0.2.0 and get theirs the same way.
- shed-core, shed-pattern, shed-search, shed-script, shed-accounts, shed-server and shed-cli are new at 0.2.0. Their
  first publish is by hand from main with a crates.io token, in the table's order, after the five libraries are on
  crates.io at 0.2.0: `cargo publish --locked -p shed-core`, then shed-pattern, shed-search, shed-script,
  shed-accounts, shed-server and shed-cli the same way (or all at once with `cargo publish --locked --workspace
  --exclude` each crate already there). The job then skips them at 0.2.0.
- On crates.io, add a GitLab trusted publisher to each new crate: the mirror's namespace and project, and the
  workflow file `.gitlab-ci.yml` (the fields below).
- On crates.io, turn off token publishing for each crate once the first job has published it through the trusted
  publisher.

## Trusted publisher fields

crates.io trades the id token only when one of the crate's GitLab trusted publishers matches the job that made it,
field for field:

- **Namespace**: the mirror's GitLab group or user, as in its URL (`guyjrt`).
- **Project**: the mirror's project name, as in its URL (`shed`).
- **Workflow file**: `.gitlab-ci.yml`, the file at the repository root that defines `publish-crates`.
- **Environment**: left empty, since `publish-crates` sets no `environment:`. If the job ever sets one, the
  publisher must name the same environment.

The id token's audience must be `crates.io` (`id_tokens: CRATES_IO_ID_TOKEN: aud: crates.io` in `.gitlab-ci.yml`).

When the exchange fails, the job log shows the line `crates.io refused the token exchange: HTTP <status>: <body>`
and the job stops before publishing anything. The body is crates.io's JSON error, for example
`{"errors":[{"detail":"No matching Trusted Publishing config found"}]}`. That error means one of the fields above
differs from the job, or the publisher is missing on the crate being published. Compare each field with the crate's
Trusted Publishing settings on crates.io. The log never shows the id token itself.
