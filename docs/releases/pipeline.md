# The release pipeline (#600)

`.drover/pipelines/release.toml` is a drover pipeline: each merge into staging or main, and each `v<semver>` tag
(#637), queues one run at the new head, its steps run on our hosts, and `drover pipeline show shed <run>` has each step's log. It replaced the GitHub
`release.yml` workflow when the repo moved to drover's local forge.

| step | host | what |
|---|---|---|
| `version` | the fleet's | `scripts/release-version.sh`: a `v` tag at the sha must be `v` plus the workspace `Cargo.toml` version and sit on main, else the run fails and publishes nothing. No `v` tag: an internal build. |
| `build-macos` | the fleet's (the Mac), heavy slot | `cargo build --release --locked -p shed`, copied to `dist/shed-aarch64-apple-darwin`; its `--version` must name the run's sha7. Keeps `dist/shed-fake-link.py` (#308). |
| `sign-macos` | the same checkout | `scripts/release-sign.sh` with the five [secrets](secrets.md); keeps the binary only when every check passed. |
| `sign-sums` | the same checkout | on a `v` tag only: `scripts/release-sums.sh dist` writes `SHA256SUMS` over the files in `dist/` and signs it into `SHA256SUMS.sig` with `SHED_RELEASE_KEY`, then checks it against `release/allowed_signers`; any failure keeps neither file, the step fails and the run publishes nothing. |
| `build-linux` | tagged `linux` | optional: no host has that tag, so it is skipped and the release ships without `shed-x86_64-unknown-linux-gnu`. |
| `publish` | approve | waits for the owner's run card, then on a main sha makes the [client tag](client.md). |

When the run ends green, drover publishes every file a step kept under `dist/` with its `SHA256SUMS` into the forge's
releases folder and tags the sha in the bare repo; the mirror push carries the tags.

| | main | staging |
|---|---|---|
| tag | `build-<sha7>` | `build-staging-<sha7>` |
| kind | kept for good | removed after 14 days, tag included |

`shed` is the only binary: the server is `shed serve`. `shed --version` prints `<version> (<sha7>)`, the commit it was
built from, so an installer can check it too.

The macOS binary is signed with the owner's Developer ID Application certificate (hardened runtime, secure timestamp,
identifier `shed`) and notarized with an App Store Connect API key by `scripts/release-sign.sh` (drover's script with
the identifier changed). It then checks the binary with `codesign -dv`, `codesign -v -R=notarized --check-notarization`
and `spctl -a -vv -t install`. A bare binary cannot carry a stapled ticket, so the notarization is recorded with Apple
and checked online. Only the signed binary is published.

A failed required step publishes nothing and never turns the branch red: drover logs `release-failed` with the step
and its log's tail. `drover pipeline rerun shed <run>` tries again.

## Cutting a release (#637)

A `v<semver>` tag on main is a release; the `build-<sha7>` and `build-staging-<sha7>` builds are internal, not the
public feed.

1. On staging, bump `version` under `[workspace.package]` in `Cargo.toml` (shed follows SemVer), run
   `python3 -I scripts/changelog.py --release <version>` to move the Unreleased fragments under `## [<version>] - <date>`
   in `CHANGELOG.md`, and merge that through review and on to main.
2. Tag main's head `v<version>` in the forge and push the tag. A tag on any other sha, or one that differs from
   `Cargo.toml`'s version, fails the `version` step and publishes nothing.
3. The run builds, signs and notarizes `shed-aarch64-apple-darwin`, signs `SHA256SUMS` into `SHA256SUMS.sig` and,
   once the owner approves the `publish` card, publishes them under the tag. The mirror push carries the tag; carrying
   the release files to the public mirror is drover's mirror work (drover#2380).

Anyone can check a release with the public key in the repo:

```sh
ssh-keygen -Y verify -f release/allowed_signers -I shed-release -n shed-release -s SHA256SUMS.sig < SHA256SUMS
shasum -a 256 -c SHA256SUMS
```

### The signing key

An ed25519 SSH key signs with `ssh-keygen -Y sign` in the namespace `shed-release`; no other tool is needed. Its private
half is the pipeline secret `SHED_RELEASE_KEY` (base64 of the OpenSSH private key file, see [secrets](secrets.md)) and
never enters the repo. Its public half is the one line in `release/allowed_signers`, `shed-release <type> <key>`. To
make or rotate it:

```sh
ssh-keygen -t ed25519 -N '' -C shed-release -f shed-release
echo "shed-release $(cut -d' ' -f1,2 shed-release.pub)"   # the line for release/allowed_signers
base64 < shed-release | tr -d '\n'                         # the value for drover secret request SHED_RELEASE_KEY
```

`scripts/release-test.sh` (the `release` gate) signs and verifies with a throwaway key, checks that an unlisted key or
no key leaves no `SHA256SUMS`, and that a tag off the version or off main fails.
