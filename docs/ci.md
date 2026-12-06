# CI

CI is drover's local forge check: at each PR head drover runs `./.gatekeeper/run check` (the same command as
`CONTRIBUTING.md`'s local run) in a scratch checkout on the fleet's host and reports it as the PR's one `gates` check, the one a merge
requires. It runs the core and rust packs of the gatekeeper pinned in `.gatekeeper/run` (`./.gatekeeper/run pin
<version>` moves it) and shed's own gates in `.gatekeeper/gates/`, the macOS ones included: the host is a Mac.

After a merge drover pushes `staging`, `main` and the tags, fast-forward only, to the public GitLab mirror
(`gitlab.com/guyjrt/shed`). The mirror runs no gates: on a `v<semver>` tag its `.gitlab-ci.yml` only publishes
the crates (`docs/releases/crates.md`) and the GitLab release (`docs/releases/gitlab.md`).
`.github/workflows/ci.yml` is kept and `local/self-hosted` still checks it, but no GitHub runner runs it.

## The multi-host fault gate and the nightly soak (#308)

`scripts/fake-link.py` stands in for `ssh`: it joins a target to a shed in a temp folder and applies the faults
its `faults` file names (latency, loss, stall, hang, cut, gone, moved, rekey; the script's docstring has the
format). shed's machine tests (`crates/shed/tests/machines/`) all run over it, and `faults.rs` gives each fault
its own test with a time bound. `local/fake-link` runs them on any PR that touches the link, machine, exec/file,
stats, account or token-proxy code. Each release carries the script as `shed-fake-link.py`, so drover's tests can
put it on PATH as `ssh` and set `FAKE_LINK_HOSTS` and `FAKE_LINK_FAULTS`.

The `soak` pipeline (`.drover/pipelines/soak.toml`) runs `scripts/soak.py` once a day on the fleet's host with a
shed built at the integration head, timed against `ci/soak.toml`. The run's kept files hold the numbers; a missed
target fails the run, and drover's `pipeline-failed` alert carries its miss lines.
