# crates.io releases (#640, #673, #675, #691)

Every workspace crate (each folder under `crates/`, but `shed-gen`, which only writes the committed `generated/` files) is published to crates.io: the libraries an orchestrator, cooee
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

A crate builds only from files inside its folder. A file it shares with another place (the release's `allowed_signers`, the client skill `shed skill` writes) is a symlink in the crate's folder, which
`cargo package` copies into the tarball.

The `package` gate runs `cargo package --workspace` (each crate built from its tarball, against its dependencies'
tarballs) and `cargo publish --dry-run --workspace` on every change to a crate, so a file outside a crate's folder or
a path dependency without a version fails before a release. The dry run also proves cargo can order every crate after
the shed crates it depends on.

## The publish job

The release tag is the main `v<semver>` tag ([pipeline.md](pipeline.md)); there are no per-crate tags. The `crates`
job of `.github/workflows/release.yml` on the GitHub mirror ([github.md](github.md)) runs after the GitHub Release
is made. It has `permissions: id-token: write`; `rust-lang/crates-io-auth-action` trades the job's OIDC token for a
short-lived crates.io token (trusted publishing) and revokes it when the job ends, and the job hands it to
`scripts/crates-publish.sh` as `CARGO_REGISTRY_TOKEN`. No registry token is stored in the mirror's secrets.

1. It reads the workspace's crates from `crates/*/Cargo.toml`, all but one with `publish = false`, reads each crate's version and asks crates.io
   whether that version exists; one that does is skipped, so a re-run publishes nothing twice.
2. With no `CARGO_REGISTRY_TOKEN` it stops before publishing anything.
3. One `cargo publish --locked -p <crate> -p <crate> …` publishes the rest; cargo orders them by dependency and
   waits until crates.io serves each before publishing the crates that depend on it.

## Owner steps

Each crate on crates.io has its own GitHub trusted publisher with the fields below: owner `jirathip-dev`, repository
`shed`, workflow `release.yml`, environment empty.

- A crate added later is first published by hand, since crates.io's trusted publishing can only be set up on a crate
  that exists: `cargo publish --locked -p <crate>` with a crates.io token, after every shed crate it depends on. Then,
  before the next tag, add its GitHub trusted publisher on crates.io with the same fields.
- On crates.io, turn off token publishing for each crate once the first job has published it through the trusted
  publisher.

## Trusted publisher fields

crates.io trades the OIDC token only when one of the crate's GitHub trusted publishers matches the job that made it,
field for field:

- **Repository owner**: the mirror's GitHub user or organisation (`jirathip-dev`).
- **Repository name**: `shed`.
- **Workflow filename**: `release.yml`, the file under `.github/workflows/` that holds the `crates` job.
- **Environment**: left empty, since the `crates` job sets no `environment:`. If the job ever sets one, the
  publisher must name the same environment.

When the exchange fails, the `crates-io-auth-action` step fails with crates.io's error, for example
`No matching Trusted Publishing config found`, and nothing is published. That error means one of the fields above
differs from the job, or the publisher is missing on the crate being published.
