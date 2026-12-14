# crates.io releases (#640, #673, #675, #691)

Every workspace crate (each folder under `crates/`) is published to crates.io: the libraries an orchestrator, cooee
and any other client depend on (`shed-client = "0.2"` instead of a git pin), and the program as `shed-cli` with the
crates it needs. `cargo tree -p <crate> --depth 1` lists a crate's shed dependencies. The name `shed` on crates.io is
an unrelated crate, so the program's package is `shed-cli`; its binary is still `shed`, so
`cargo install --locked shed-cli` installs `shed`. That build is from source with no signature check; the signed
release with `shed self-update` stays the recommended install ([install.md](install.md)). Every crate's full source
is public on crates.io for good.

## Versions

The crates share one version, the workspace's (`version.workspace = true`): shed's release version is theirs,
so `0.2.0` is shed 0.2.0 and every crate at 0.2.0. Their `[workspace.dependencies]` path entries carry the same
`version`, so `cargo publish` accepts the crates that depend on them; a release bumps the workspace version and those
entries together. The wire `PROTOCOL` moves on its own. The protocol compatibility rule and window are in
[shed-client's README](../../crates/shed-client/README.md#protocol-compatibility).

A crate builds only from files inside its folder. A file it shares with another place (the build scripts' `collect.rs`,
the release's `allowed_signers`, the client skill shed-cli writes) is a symlink in the crate's folder, which
`cargo package` copies into the tarball.

The `package` gate runs `cargo package --workspace` (each crate built from its tarball, against its dependencies'
tarballs) and `cargo publish --dry-run --workspace` on every change to a crate, so a file outside a crate's folder or
a path dependency without a version fails before a release. The dry run also proves cargo can order every crate after
the shed crates it depends on.

## The publish job

The release tag is the main `v<semver>` tag ([pipeline.md](pipeline.md)); there are no per-crate tags. Build and test
stay on the local pipeline. The mirror push carries the tag to the GitLab.com mirror, whose only job,
`publish-crates` in `.gitlab-ci.yml`, runs on the Mac mini's shell runner (`tags: [mini]`, like the release job, #734)
and calls `scripts/crates-publish.sh`. That runner ignores the job's `image:` and builds with the host's cargo; the
OIDC id token works the same there:

1. It reads the workspace's crates from `crates/*/Cargo.toml`, reads each crate's version and asks crates.io
   whether that version exists; one that does is skipped, so a re-run publishes nothing twice.
2. If any crate is left, it trades the job's OIDC id token (`CRATES_IO_ID_TOKEN`, audience `crates.io`) for a
   short-lived crates.io token (trusted publishing); no token is stored in the mirror's variables. The token is
   revoked when the script exits.
3. One `cargo publish --locked -p <crate> -p <crate> …` publishes the rest; cargo orders them by dependency and
   waits until crates.io serves each before publishing the crates that depend on it.

## Owner steps

Each crate on crates.io has its own GitLab trusted publisher with the fields below: namespace `guyjrt`, project
`shed`, workflow file `.gitlab-ci.yml`, environment empty.

- A crate added later is first published by hand, since crates.io's trusted publishing can only be set up on a crate
  that exists: `cargo publish --locked -p <crate>` with a crates.io token, after every shed crate it depends on. Then,
  before the next tag, add its GitLab trusted publisher on crates.io with the same fields.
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
