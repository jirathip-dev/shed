# Spike: shed-pattern on the regex crate (#857)

A measured spike for #857 (replace shed's in-house engines with maintained crates), from the shrink run #834 on
`d3d8439e`. It is a record: the owner has since approved the swap (ask q7192), and what was built
is in the [ADR's amendment](../adr.md#amendment-maintained-crates-857).

## What was tried

In a throwaway worktree, `crates/shed-pattern/src/lib.rs` became a wrapper over `regex::Regex` with the same public
API (`Pattern::{new, with, is_match, is_match_with, find, find_with, needles, is_literal}`, `Flags`, `Scratch`,
`Error`). `needles()` came from `regex-syntax`'s prefix literal extractor. `compile.rs`, `dfa.rs` and `parse.rs` were
deleted. The tests stayed the same, except the two that compare the lazy DFA with the Pike VM, which test internals
the wrapper does not have.

## Numbers

| | in-house | on `regex` |
|---|---|---|
| non-test lines in `crates/shed-pattern/src` | 1,615 | 128 |
| `cargo nextest run -p shed-pattern` | 12 pass | 5 of 10 pass |

The 5 failures are differences between the two pattern dialects and limits, not wrong matches. Checked against
`regex` 1.13.2 and `regex-syntax` 0.8:

- **Escapes:** both take `\v`, `\r`, `\f`, a literal `é` and `\u00e9`. Only `\0` differs: regex refuses it as a
  backreference and spells it `\x00`. A bare `a{` or `a{x}` is literal text in shed and an error in regex.
- **Refusals:** regex accepts `a**`, `(?i)`, named groups, `[[:alpha:]]` and `\p{L}`, which shed refuses by name,
  and its error messages are worded differently.
- **Limits:** shed refuses a count over 1,000 (`a{1001}`), a program over 4,000 steps (`(a{1000}){5}`) and groups
  nested over 100 deep. regex accepts all three. Its own limits are looser and different: nesting over 250 deep, and
  a compiled program over 10 MiB (`(a{1000}){1000}` is refused). A swap keeps shed's limits only if the wrapper
  enforces them itself, by walking the `regex-syntax` HIR for counts and depth and setting `RegexBuilder::size_limit`
  and `nest_limit`. Otherwise `code grep`, `wait --output` and script `matches` take much larger patterns than they
  do now.
- **Needles:** for `fn \w+_limit` the prefix extractor gives `fn `, where shed gives the rarer inner `_limit`.
  Taking both the prefix and the suffix sets and keeping the rarer one fixes this.

## What it means for #857

A swap would keep every match result the tests check, apart from `\0` and the bare `{` above, and would cut about
1,490 lines, minus the limit checks the wrapper would need. What the owner would be choosing is the regex dialect in
place of shed's for `code grep`, `wait --output` and script `matches`, whether to keep shed's limits or take regex's,
and two new dependencies (`regex`, `regex-syntax`).
