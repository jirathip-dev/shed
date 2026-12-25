# GitHub releases and nightly (#757)

The nightly gates and the public releases run on the GitHub mirror (`github.com/jirathip-dev/shed`) in GitHub
Actions. Neither workflow has a push, pull request or schedule trigger: drover starts each one by
`workflow_dispatch`, and the owner can start it from the mirror's Actions tab. The GitLab mirror is a push-only
backup and runs nothing.

## release.yml

drover's release cut dispatches `.github/workflows/release.yml` with the inputs `tag` (the `v<semver>` tag, already on
main and pushed to the mirror) and `runner` (the macOS arm64 runner label, default `macos-latest`). Its jobs:

| job | runner | what |
|---|---|---|
| `macos` | `runner` | `scripts/release-version.sh` must print `tag` (the `Cargo.toml` version, on main); `cargo build --release --locked -p shed-cli` to `shed-aarch64-apple-darwin`, whose `--version` names the tag's sha7; `scripts/release-sign.sh` signs and notarizes it with the five Apple [secrets](secrets.md). Keeps it with `shed-fake-link.py`. |
| `linux` | `ubuntu-latest` and `ubuntu-24.04-arm` | the same version check and build on each, to `shed-x86_64-unknown-linux-gnu` and `shed-aarch64-unknown-linux-gnu`. |
| `github-release` | `ubuntu-latest` | `scripts/release-sums.sh` writes `SHA256SUMS` over the files and signs it into `SHA256SUMS.sig` with `SHED_RELEASE_KEY`, then makes the tag's GitHub Release (notes: the version's `CHANGELOG.md` section) and uploads every file, replacing one of the same name. |
| `crates` | `ubuntu-latest` | publishes every workspace crate to crates.io by trusted publishing ([crates.md](crates.md)). |

The release's files are `shed-aarch64-apple-darwin`, `shed-x86_64-unknown-linux-gnu`,
`shed-aarch64-unknown-linux-gnu`, `shed-fake-link.py`, `SHA256SUMS` and `SHA256SUMS.sig`. A failed job stops the jobs after it; dispatching the same tag again is safe: the
release is kept, its files are replaced and crates already on crates.io are skipped.

## nightly.yml

`.github/workflows/nightly.yml` runs the nightly gates once per leg (#773): the Linux legs (`local`, `bench-acp`,
`bench-drain`, `bench-fanout`) on `ubuntu-latest`, the `macos` leg on the `macos_runner` input (default
`macos-latest`). Each job keeps `target/gatekeeper/` as an artifact, pass or fail.
