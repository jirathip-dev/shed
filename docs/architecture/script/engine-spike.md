# Spike: scripts on an embedded engine (#857)

The owner approved a throwaway spike and a report for the script engine, not a swap (ask q7192, 2026-12-23). This is
the report. No spike code is in the repo, and `shed-script` is unchanged.

**Recommendation: keep `shed-script`.** Neither engine tried can pause a run, stop it at an exact step and hold it to
a memory limit, all at once, and `script` needs the three together.

## What was tried

`rquickjs` 0.15.0 (QuickJS, in C) ran `crates/shed-script/tests/perf`'s fixed scripts, each wrapped in an async function
with a stub host. `boa_engine` 0.22.0 (Rust) was read and resolved, not timed. Release builds with fat LTO on an Apple
M-series host under heavy load, so the times are good to a factor of two and no better.

| | `shed-script` | QuickJS | Boa |
|---|---|---|---|
| crates new to `Cargo.lock` | 0 | 6, and 65,531 lines of C in `quickjs.c` | 88 |
| `spin.js`, best of 5 | 15.8 ms | 9.4 ms | |
| `shapes.js` | 68 ms | 165 ms | |
| `hold.js` | 997 ms | 1,129 ms | |
| `big.js` | 29 ms | 96 ms | |
| step count | every step: 4,997,012 for `spin.js` | one interrupt per 10,000 loop turns or calls: 79 for `spin.js` | a cost per instruction, used to yield; no total limit but on loop turns |
| pause and go on | yes, `step` returns every 10,000 steps | no: the interrupt can only end the run | yes, `evaluate_async_with_budget` |
| memory limit | exact live bytes; ends the run | yes, but a script can catch it | none |

## What each `Host` promise would become

- **Step budget.** QuickJS's count repeats between runs, so a coarse gate could be kept, but a built-in does not
  count: `'a'.repeat(1 << 26).split('')` ran for 3.3 s between two checks.
- **Slices.** Today a run gives its thread back every 10,000 steps, so other clients are served. On QuickJS each
  running script would hold a thread of its own until it ends.
- **Memory.** Under an 8 MiB limit a script caught three out-of-memory errors in a row and returned normally. Uncaught,
  the error arrives as `null`, with no name, line or limit. `hold.js`, which fits shed's 64 MiB limit today, does not
  fit QuickJS's.
- **Refusals.** shed names what a script may not write and what to write instead. Of 49 programs the tests expect
  a `SyntaxError` for, QuickJS ran 14 (`var`, `class`, `this`, `new`, generators, getters, `1n` and more), and of 14
  that stop with a type, range or reference error it ran 7, implicit conversion among them. Keeping the named refusals means keeping
  the lexer and parser, about 2,000 lines, in front of the engine.
- **Safety.** `shed-script` has no `unsafe`. QuickJS would run a caller's program through C inside the server that holds
  every terminal.

## What it means for #857

The issue's 8,000-line cut does not hold as filed: the parser stays, a thread per script and a second memory guard are
added, and three promises get weaker. Boa has the pause, but no heap limit and 88 crates. It is worth another look if it
gains a heap limit. Until then the script [ADR](adr.md)'s rule against an embedded engine stands.
