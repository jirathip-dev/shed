# Hotspots, week of 2026-12-07: the README is a front page, the docs index is built (#678)

## Summary

Decision: The README was already split the day before this report (#666): its command table, its copy of the engineering rules and its links into the docs moved out. What is left is a one-screen front page that features do not edit, so it stays one hand-written file, held to 80 lines (the "one screen" of #661). 10 of the 13 PRs counted edited parts that are no longer in it. The list those PRs kept editing now lives in the docs index, kept by hand: 28 of the last 103 PRs would have had to edit it. So the index's link lists are built from the pages' own titles by the generate command, and a page that no section lists fails that command.
Slices: one, on this issue: the README's mark and limit; the index script, its markers in the index and the index's generated mark; a title line for the two pages that have none.
Open questions: (1) The report lists only the README. The docs index is not on a report yet; I added it because it is where the README's edits went. Without it the slice is five lines of marks and the index will be on a later report. Build it now (my recommendation) or leave it out?

Status: proposed (architect lane, 2026-12-07), read on staging `5a2a9138`. The decision and the repo's `arch.toml`
lines: [adr.md](adr.md). The markers, the script's contract and who may call whom: [shapes.md](shapes.md).

## Why the README is on the list

Each of the 13 PRs' hunks, by the part of the README it edited then:

| part of the README, before #666 | PRs | where that part is today |
|---|---|---|
| the commands table, written by `just generate` | 6: #354, #362, #394, #490, #492, #607 | `docs/commands.md`, generated from `docs/commands/` |
| "Engineering standards": layout, gates, workflow, milestones | 4: #414, #430, #459, #643 | deleted by #666; `CONTRIBUTING.md`, `docs/ci.md`, `docs/architecture.md` and `docs/self-update.md` say it once |
| Non-goals | 2: #339, #389 | four lines of the README |
| links to the project's home | 1: #657 | three links of the README |

Until #666 the README was marked `generated` for its table, so no report listed it. #666 moved that mark to
`docs/commands.md`; on the report's day the README had no mark and 14 days of history, 6 of its 13 PRs written
by the generator. Three of the 13 PRs would edit today's README, where five list a file.

The pressure moved to `docs/README.md`, the index #666 added: 138 links in 205 lines, each a page's title copied
by hand, the 27 command pages listed by their usage line. Read against the same window (103 PRs, sweeps aside):

| a PR that | PRs | has to edit the index because |
|---|---|---|
| adds a docs page (an ADR folder, a decision, a trial, a topic) | 22 | the index lists every page |
| only deletes or moves a page | 3 | its link is dead |
| only changes a command's usage line or a page's title | 3 | the index copies it |

Nothing checks the index: a page left out, a dead link or an old usage line passes every gate.

## How it reads afterwards

**A PR that adds a flag to a command** (here a made-up `--mine`) edits line 1 of `docs/commands/ls.md` and runs
`just generate`. It commits two generated files, the table and the index, and hand-edits no shared file:

```
docs/commands/ls.md    `shed ls [--label k=v] [--parent T] [--mine] [--json]`     by hand
docs/commands.md       | `shed ls [--label k=v] [--parent T] [--mine] [--json]` | …   generated
docs/README.md         - [`shed ls [--label k=v] [--parent T] [--mine] [--json]`](commands/ls.md)   generated
```

**A PR that adds a page to a folder the index lists** writes the page, its first line the title, and runs the
index script (`python3 -I scripts/docs-index.py`, the last step of `just generate`, under a second by itself):

```
docs/accounts/budgets.md    # Budgets                               by hand
docs/README.md              - [Budgets](accounts/budgets.md)        generated, in "Accounts", in path order
```

**A PR that opens a new area** is the one that edits the index by hand: a heading, a sentence and a block. (A
new page at the top of `docs/` adds its name to a block's patterns.)

```md
## VMs

Machines shed starts for a run.

<!-- pages: vm/*.md -->
<!-- /pages -->
```

Without the block the script exits 1 with `docs/vm/lima.md: in no section of docs/README.md`.

**A PR that ships a feature** does not open the root README: the README links `docs/commands.md` and
`docs/README.md`, and both pick the feature up. A change to the pitch, the install steps, the platforms or the
non-goals edits the README by hand, inside 80 lines.

**An architect or design lane** writes its own folder only. The impl lane that continues on the branch runs the
script, and the records appear under "Architecture records" with the titles their pages carry.

## Statecharts

A docs page and the index, at each run of the script:

```
  new page ──┬─ a block's pattern matches it ─────────────▶ listed (under the first block that matches, by path)
             ├─ no block matches it ──▶ exit 1 ── a pattern or a block is added by hand ──▶ listed
             └─ its first line is no `# ` title ──▶ exit 1 ── the title is added ──▶ listed
  listed ──┬─ its title changes ──▶ listed, new text
           ├─ deleted, a glob matched it ──▶ gone from the index
           └─ deleted, a block names it ──▶ exit 1 ── the name is removed by hand ──▶ gone
```

The committed index is always the script's output: the generated-files gate fails any other state.

The root README under its limit:

```
  under 80 lines ── a line is added ──▶ at 80 ── the next line replaces one, or an ADR raises the limit
```

## The slice

| # | what | files leaving the list | queue marks |
|---|---|---|---|
| 1 | the README `shared` under 80 lines; `scripts/docs-index.py`, 12 blocks in `docs/README.md`, the index `generated`; a title for two pages | 1 | none, on this issue |

About 60 lines of script, 24 marker lines, 6 lines of marks and about ten other lines; no Rust, no test and no
protocol change. The proof is the generated-files gate: the committed index is what the script writes.
