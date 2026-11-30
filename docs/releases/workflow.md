# The release workflow

`.github/workflows/release.yml` runs after the `ci` workflow ends green on a push to main or staging (`workflow_run`),
a re-run of `ci` included. GitHub runs a `workflow_run` workflow from the default branch's copy, which is staging's. It
builds `aarch64-apple-darwin` (macOS runner) and `x86_64-unknown-linux-gnu` (the oldest hosted Ubuntu, for a low
glibc floor), then publishes one GitHub release:

| | main | staging |
|---|---|---|
| tag | `build-<sha7>` | `build-staging-<sha7>` |
| kind | release, kept for good | prerelease; the staging run deletes those over 14 days old, tag included |
| assets | `shed-aarch64-apple-darwin`, `shed-x86_64-unknown-linux-gnu`, `shed-fake-link.py` (#308), `SHA256SUMS` | the same |

`shed` is the only binary: the server is `shed serve`. `shed --version` prints `<version> (<sha7>)`, the commit it was
built from; each build job checks that it names the sha the release is tagged with, so an installer can check it too.

## Main behind staging (#338)

A `workflow_run` workflow runs the default branch's (staging's) `release.yml` on a checkout of the built sha, so a
release of main runs a newer `release.yml` than main's own. It must handle main being behind staging: each file it
copies or packs that only newer commits have is skipped when absent, with a `::notice::` that names it. Today that is
`scripts/fake-link.py`, so a release of a sha without it ships no `shed-fake-link.py`. The binaries, `SHA256SUMS` and
the scripts every release has used (`scripts/release-sign.sh`, `scripts/client-tag.sh`) stay required: without one
nothing is published, as before. A new file the workflow ships gets the same skip until main has it.

The macOS binary is signed with the owner's Developer ID Application certificate (hardened runtime, secure timestamp,
identifier `shed`) and notarized with an App Store Connect API key by `scripts/release-sign.sh` (drover's script with
the identifier changed). It then checks the binary with `codesign -dv`, `codesign -v -R=notarized --check-notarization`
and `spctl -a -vv -t install`. A bare binary cannot carry a stapled ticket, so the notarization is recorded with Apple
and checked online. Only the signed binary is published.

A failed build, signing or publish step ends its job green with an error annotation and publishes nothing, so the
workflow never turns the branch red. The failure shows up as a missing release. To retry, re-run the `ci` run, which
starts a release run with today's workflow, or publish by hand. Re-running the failed release run itself replays the
workflow file as it was then.
