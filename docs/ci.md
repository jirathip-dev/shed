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

## What keeps the tests fast (#986)

- **Threads.** `.cargo/config.toml` lets `cargo test` run 24 tests at once: most wait for a shell, an agent or a link. `scripts/budget.py`
  starts the test binaries itself, so it keeps one test per core.
- **Fake programs.** macOS checks each new program the first time it runs, about 0.3 s. A test puts a fake program in place with
  `program(path, text)` (`crates/shed/tests/common/program.rs`), which links one copy kept in `target/tmp/programs`.
- **Disk.** State and account files go through `shed_core::host::settle`: a debug build does not empty the drive's own cache, a release build does.
- **Hangs.** Once no test of a binary has ended for 300 s, `scripts/budget.py` kills the binary with all it started, detached servers
  included, and then names the tests that were still running, at once (#1020), so a hang fails `local/test` by name before the gate's own limit.
  A helper starts each binary and leads its session. What the binary starts stays tied to the helper: Linux hands it every orphan, and macOS
  records it as their responsible process. The helper ends only after its result is taken or the cleanup is done. Asking the binary for its
  tests runs under such a helper too, with a limit of 30 s, and all it started is ended, answer or not; without one the hang is reported
  with its tests unknown. If the processes cannot be listed, the binary's process group is killed and the run fails with `cleanup
  incomplete`. `scripts/budget-hang.sh` proves it on `ci/fixtures/hang`.
- **Doctests.** There are none, and every library states `doctest = false`. `local/doctests` refuses one in any form rustdoc reads (`scripts/doctests.py`), since it would never run.

## Stand-ins for programs (#1005)

Starting a program costs a test far more than what the program does, so a test's host runs a thread in its place. A
stand-in (`shed_core::runner::stand_in_for`) has the program's arguments, variables and folder, and its pipes or its
terminal, and is killed as a process is. `ps` and the process table list the stand-ins alone, until the host starts a
real program. One in a terminal ends once its output is read: macOS drops what is unread 0.6 s after the last close.
`crates/shed/tests/it/stand/` holds them, and every in-process server and `shed` command there has them:

| Program | What stands in for it | The test that holds it to the real one |
| --- | --- | --- |
| `sh -c`, `cat`, `echo`, `seq`, `sleep` | `shell.rs`; a script it cannot read starts the real `sh` | `stand::held`: without a terminal, and in one |
| `launchctl`, `systemctl` | `ctl.rs`, for the script `ctl::fake` writes; a test without one is refused | `stand::held` |
| `replay.py`, `fake_stream.py` | `agents.rs` | `stand::held`, line for line |
| `sysctl`, `vm_stat`, `df` | `stats.rs` | `stand::held`, by the shape of what they say |
| a cloud machine's login shell | `cloud/vm.rs`; a script it does not know runs in the real `bash` | `cloud::what_stands_in_for_a_machine_s_shell…` |

The cloud provider's command and the agent on its machines (`cloud/mod.rs`, `cloud/agent.rs`) were fakes before, so
nothing real is there to hold them to. The check that a tunnel's port is free is not compared either: the real script
would end the test itself, which holds every such port. The machine's shell is compared when the stand-in says the same
before and after the real one, as an agent can commit in between. A program that a test puts in a temp folder on `PATH` is never
stood in for. The kernel's terminal stays: opening one takes 0.2 ms, starting a program in it 2 to 18 ms.

Still started for real: `git`, `curl`, the Python fakes a test measures or restarts (`fake_acp.py`, `fake_mcp.py`), and
the programs of the tests about processes themselves (handover, autostart, the lock, signals, memory).

## Bug seeds and mutants (#839)

Each fixed bug gets a seed, `crates/shed-server/tests/seeds/bug-<n>.toml`, or a linked test named `bug_<n>_<what>`, and
either one fails when the fix is taken out. A seed holds its `kind` and the inputs and outcomes that broke.
`crates/shed-server/tests/bug_seeds.rs` runs every file there, so a seed cannot be skipped; an `owned` seed is read by
the test beside the code it guards. A `flow_schedule` seed steps any of the six flow tables fact by fact and tick by
tick, with times written as `at` or as `back` from `u64::MAX`. Where it can, a seed states the rule for the whole class,
not the one reported input (#992): `limit_quoted` and `checked_again` run over every built-in provider, `folded_letters`
over every letter, `key_literals` over every file git tracks. A new provider is covered once its record is there.

A `world` seed is an end-to-end bug as data (#992). `crates/shed/tests/it/world.rs` plays each `[[world]]` on a server
in the test's process, on the test's clock, with the fake agent (`cloud` adds the fake VM provider). `run` starts every
`lane`; `over` repeats the steps for each row of names, `every = "provider"` for each built-in record, and a name in
braces is filled in. A step does one thing and says what is seen after it:

| Key | What it does |
| --- | --- |
| `lane`, `shed`, `call` | starts a lane, runs a `shed` command (`fails = true` when it must), calls a method |
| `turn` | sends a prompt and waits for the turn's reply |
| `clock`, `ticks` | moves the clock once; moves it before every look, until what the step expects is there |
| `commit`, `merge`, `git` | commits on a VM, merges a commit into the local repo between two syncs, runs git there |
| `write`, `remove`, `read`, `attach` | writes, removes or reads a file (one that is not there fails the step), reads a lane's screen up to a text |
| `absent` | looks for a file that must not be there |
| `said`, `json` | what the step said, as text or as fields of its JSON (all of it, or a `turn`'s last line); `until = true` does it again until it holds |
| `calls` | of the logged calls the step read, how many different last words those with a given word have |
| `get`, `shown` | the fields of `shed get` for each lane, waited for; the same in both `shed get` and the lane's row of `shed ls` |
| `told` | the values a lane's events told, in order |
| `as` | keeps what the step said under a name |

A field is a value, `{ like = "a*b", unlike = "*c*" }`, where a `*` is any text (one in a filled-in name is a star), or
`{ gone = true }`. Only `gone` holds for a field that is not there, and a lane that is not there fails the step.

`crates/shed-proto-flow/tests/units/flow_sim.rs` walks every flow table on seeded random schedules (facts, clock ticks at and
around each deadline, resumes from the kept record, starts near `u64::MAX`) beside a plain interpreter of
`flows/*.md`, and fails on any difference or on a row no walk fires.

A record several writers share changes only by a step, a pure function of the record and one fact: an account's reading
(`crates/shed-accounts/src/store/step.rs`), the event log's `seq` (`crates/shed-host/src/events/reach.rs`), a cloud VM's
state (`crates/shed-cloud/src/ledger.rs`) and a lane's turns and messages (`crates/shed-lane/src/course.rs`). Kani proves each
step's law by induction, so it holds in every order. Whether the server really goes through the steps is checked by one
simulated world, `crates/shed/tests/it/machines/laws.rs`: two linked servers, a lane and its accounts in one process,
under random calls, limits, clock jumps, cut links, failed writes, crashes and restarts, with every law checked after
each step.

`.cargo/mutants.toml` sets how `cargo mutants` runs: with all features, so the `schema` tests run, and without the
`#[cfg(kani)]` `laws` modules, which no test build compiles, or any `*laws.rs` file. `rust/mutants` stays off until
every crate is at no surviving mutant (#821).

Never run mutants on a shared or fleet host: a changed process identity once reached the real cleanup path and ended
unrelated services (#860). Run them only in a disposable machine with nothing else on it, one crate or file at a time
(`-p`, `-f`). Code that ends processes (`proctree.rs`, `terminal/`, `runner/`) is tested through a recording fake that
sends no signal. `cargo mutants --list -f <file>` only reads the source and is safe anywhere.
