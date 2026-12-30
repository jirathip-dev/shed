# CI

CI is the forge's check: at each PR head it runs `./.gatekeeper/run check` (the same command as
`CONTRIBUTING.md`'s local run) in a scratch checkout on the fleet's host and reports it as the PR's one `gates` check, the one a merge
requires. It runs the core and rust packs of the gatekeeper pinned in `.gatekeeper/run` (`./.gatekeeper/run pin
<version>` moves it) and shed's own gates in `.gatekeeper/gates/`, the macOS ones included: the host is a Mac.

After a merge, `staging`, `main` and the tags are pushed, fast-forward only, to the public GitHub and GitLab
mirrors. No push or pull request runs anything on either. The nightly gates and the releases run on the GitHub
mirror, each started by drover's `workflow_dispatch` of `.github/workflows/nightly.yml` or `release.yml`
(`docs/releases/github.md`); the GitLab mirror is a push-only backup with no `.gitlab-ci.yml`.

## The multi-host fault gate and the nightly soak (#308)

`scripts/fake-link.py` stands in for `ssh`: it joins a target to a shed in a temp folder and applies the faults
its `faults` file names (latency, loss, stall, hang, cut, gone, moved, rekey; the script's docstring has the
format). shed's machine tests (`crates/shed/tests/it/machines/`) apply the same faults to the same `ssh` on a thread
of the test (`ssh.rs`), on the test's own clock; `golden.rs` runs over the script. `faults.rs` gives each fault its own
test with a time bound. `local/fake-link` runs them on any PR that touches the link, machine, exec/file,
stats, account or token-proxy code. Each release carries the script as `shed-fake-link.py`, so a caller's tests can
put it on PATH as `ssh` and set `FAKE_LINK_HOSTS` and `FAKE_LINK_FAULTS`.

The `soak` pipeline runs `scripts/soak.py` once a day on the fleet's host with a
shed built at the integration head, timed against `ci/soak.toml`. The run's kept files hold the numbers; a missed
target fails the run, and the pipeline's failure alert carries its miss lines.

## Bug seeds and mutants (#839)

Each fixed bug gets a seed, `crates/shed-server/tests/seeds/bug-<n>.toml`, or a linked test, and either one fails when
the fix is taken out. A seed holds its `kind` and the inputs and outcomes that broke; where it can, it states the rule for
the whole class (every built-in provider, every quoting form), not the one reported input.
`crates/shed-server/tests/bug_seeds.rs` runs every file there, so a seed cannot be skipped; an `owned` seed is read by the
test beside the code it guards. A `flow_schedule` seed steps any of the six flow tables fact by
fact and tick by tick, with times written as `at` or as `back` from `u64::MAX`. A test linked to a bug is named
`bug_<n>_<what>`.

`crates/shed-proto-flow/tests/units/flow_sim.rs` walks every flow table on seeded random schedules (facts, clock ticks at and
around each deadline, resumes from the kept record, starts near `u64::MAX`) beside a plain interpreter of
`flows/*.md`, and fails on any difference or on a row no walk fires.

`.cargo/mutants.toml` sets how `cargo mutants` runs: with all features, so the `schema` tests run, and without the
`#[cfg(kani)]` `laws` modules, which no test build compiles, or any `*laws.rs` file. `rust/mutants` stays off until
every crate is at no surviving mutant (#821).

Never run mutants on a shared or fleet host: a changed process identity once reached the real cleanup path and ended
unrelated services (#860). Run them only in a disposable machine with nothing else on it, one crate or file at a time
(`-p`, `-f`). Code that ends processes (`proctree.rs`, `terminal/`, `runner/`) is tested through a recording fake that
sends no signal. `cargo mutants --list -f <file>` only reads the source and is safe anywhere.
