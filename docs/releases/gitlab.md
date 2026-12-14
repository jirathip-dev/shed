# GitLab releases (#658)

A `v*` tag (`v` then a digit) becomes a GitLab release on the GitLab mirror through GitLab CI, with no access token:

1. The [`release-tag` pipeline](pipeline.md) builds and signs the tag and puts the files (the binaries, `SHA256SUMS`,
   `SHA256SUMS.sig`) in `~/forge/releases/shed/<tag>/` on the Mac mini.
2. The mirror push carries the tag to GitLab, which starts `.gitlab-ci.yml`'s `release` job on the runner tagged
   `mini`. No branch or merge request runs it.
3. The job (`scripts/gitlab-release.sh`) waits up to 30 minutes for `SHA256SUMS.sig` in that folder and fails naming
   the path if it never comes. It uploads every file in the folder unchanged to the project's generic package
   registry as package `shed`, version `<tag>`, then creates the tag's release (notes: that version's
   `CHANGELOG.md` section, else `shed <tag>`) with one link per file: `package` for binaries, `other` for the sums
   and signature.

The job authenticates only with the job's own `CI_JOB_TOKEN`. Rerunning it on the same tag is safe: the uploads
repeat, an existing release is kept and only its missing links are added.

## One-time runner setup

On the Mac mini, by the owner:

1. `brew install gitlab-runner gitlab-release-cli` (it installs the `release-cli` the job checks for; `curl` ships
   with macOS).
2. On the mirror, Settings → CI/CD → Runners → New project runner, tag `mini`, then run the `gitlab-runner register`
   command it shows and pick the `shell` executor.
3. `brew services start gitlab-runner`.

The shell executor runs the job as the owner's user, so `$HOME/forge/releases/shed` is the forge's releases folder.

## Nightly gates (#707)

`.gitlab-ci.yml`'s `nightly-linux` (the `idle-linux`, `test-stable` and `timing` gates) and `nightly-bench` (the
`bench-acp`, `bench-drain` and `bench-fanout` legs) run every Linux nightly gate on GitLab's shared Linux runners,
only on `staging` and only from drover's API dispatch (`NIGHTLY=1`, #743) or a manual run; a push, tag or schedule never
starts them, so they never race GitHub's dispatch-only `.github/workflows/nightly.yml`. To run them by hand: on the
mirror, Build → Pipelines → Run pipeline, pick `staging`, Run. Each job keeps `target/gatekeeper/` as an artifact for 14 days. The
macOS nightly gates (`idle-macos`, `test-macos`) stay on the Mac mini's local nightly. Tags never start them.
