# ADR: hotspots week of 2026-12-07: the README is a front page, the docs index is built (#678)

## Summary

Decision: The README was already split the day before this report (#666): its command table, its copy of the engineering rules and its links into the docs moved out. What is left is a one-screen front page that features do not edit, so it stays one hand-written file, held to 80 lines (the "one screen" of #661). 10 of the 13 PRs counted edited parts that are no longer in it. The list those PRs kept editing now lives in the docs index, kept by hand: 28 of the last 103 PRs would have had to edit it. So the index's link lists are built from the pages' own titles by the generate command, and a page that no section lists fails that command.
Slices: one, on this issue: the README's mark and limit; the index script, its markers in the index and the index's generated mark; a title line for the two pages that have none.
Open questions: (1) The report lists only the README. The docs index is not on a report yet; I added it because it is where the README's edits went. Without it the slice is five lines of marks and the index will be on a later report. Build it now (my recommendation) or leave it out?

Status: proposed (architect lane, 2026-12-07). [README.md](README.md) has the counts, how a PR reads afterwards
and the statecharts; [shapes.md](shapes.md) the markers, the script's contract and the call rules.

## Question

The report lists one file, the root `README.md`, at 13 merged PRs in 14 days. What made those PRs edit it, is
that still in the file, and what layout keeps PRs from sharing it?

## Where it stands

Read on staging `5a2a9138`; the README's history read hunk by hunk since 2026-11-23.

- **The README of the 13 PRs is gone.** #666 (2026-12-06) rewrote it from 216 lines to 75: a pitch, goals,
  non-goals, install, a nine-line tour and links into `docs/`. The commands table (6 of the 13 PRs) is
  `docs/commands.md`, generated from `docs/commands/`. The "Engineering standards" half (4 PRs) is deleted.
  What is left took 3 of the 13: two changed a non-goal, one the project's links.
- **It is listed because it lost its mark.** It was `generated` for its table, and reports leave a generated
  file out. #666 moved the mark to `docs/commands.md` and gave the README none. With no mark it is listed again
  next Monday: 6 of the 13 PRs are still inside that window.
- **The list moved to `docs/README.md`.** #661 asked for an index of every docs page; #666 wrote it by hand: 138
  links, each a copy of a page's first line, the 27 command pages by their usage line. In the report's window 28
  of the 103 PRs added, deleted or moved a docs page, or changed a title or a usage line the index copies. The
  README's own count was 13.
- **Nothing keeps the index true.** #661's criteria "indexes every docs page" and "no link is broken" were
  checked once, by its review. One day later it is still complete (137 pages, all listed, no dead link), with
  two titles that are not in their pages.
- **Architect and design lanes cannot keep it.** They write their own folder only, and the window has 7 PRs
  that added such a folder.

## Options

| | Option | Verdict |
|---|---|---|
| A | Leave the README unmarked; it cools by itself | no: it is listed again on 2026-12-14, a lane for nothing; and nothing holds it to one screen |
| B | `frozen` | no: a frozen file takes no new line, and the install channels and platforms will change (#661: Homebrew "not mentioned yet") |
| C | The README built from a file per section | no: 75 lines, seven sections, no list in it |
| D | The README `shared` under 80 lines | **chosen** |
| E | The index by hand, `shared` under a limit | no: a limit stops the page list growing, which is the index's job; and nothing checks it |
| F | The index links folders, not pages | no: #661 asks for every page; a file name is not a title |
| G | The sections in a data file beside the index | no: a second file to keep in step; the host's Python (3.9) reads no TOML; `commands.py` already keeps its markers in the page |
| H | Each page names its section in front matter | no: 137 pages edited, and the forge shows front matter as a table over the page |
| I | Markers in the index, filled from the pages' titles by `just generate` | **chosen** |

## Decision

1. **The root `README.md` stays one hand-written file, `shared` under 80 lines** (75 today; #661's "about 80
   lines or fewer"). It is not edited by this slice. A feature goes to its docs page; the README changes when
   the pitch, the install steps, the platforms or the non-goals do.
2. **`docs/README.md` is `generated`.** Its headings and sentences stay hand-written. Each run of links sits
   between `<!-- pages: <patterns> -->` and `<!-- /pages -->`, and `scripts/docs-index.py` writes the links: one
   per page the patterns match, the title the page's first line. Grammar, order and the 12 blocks:
   [shapes.md](shapes.md).
3. **A page the index cannot list fails the script**, and nothing is written: a page no block matches, a pattern
   that matches no page, a page whose first line is no `# ` title (command pages keep their usage line).
4. **The script is the last step of `scripts/generate.sh`**, and `docs/README.md` joins the files the
   generated-files gate compares. That gate is the check; the script gets no test of its own, as `commands.py`
   has none.
5. **Two pages get a title**: `docs/design/logo/README.md` (it starts with `## Summary`) and
   `docs/architecture/code-search/bench/results.md` (it starts with a sentence, which is its link text today).
6. **One slice, on this issue**, no playbook mark.
7. **Not done.** No link check for the other pages. No change to `docs/commands.md`, its script or the command
   pages. No README section moves. No Rust.

## Consequences

- `README.md` leaves the list when the slice merges. `docs/README.md` never joins it.
- A PR that adds, moves, deletes or retitles a docs page commits the regenerated index. By hand it edits the
  index only to open a new section.
- Two open PRs that add a page at the same place in a block conflict in the generated file. The update round
  regenerates it, as for `docs/commands.md` today; it is never merged by hand.
- The first generated index differs from today's in four places besides the 24 marker lines: `logo.md` is listed
  by its title ("Logo"), the `decisions/` folder link moves into its section's sentence, `bench/results.md`
  takes its new title, and the two `design/` pages swap (path order).
- A design or architect folder whose README starts with `## Summary` and no title fails the script in the impl
  lane's PR, with the page named. The fix is one line.
- A PR made only of an architecture folder commits the regenerated index too, or its gate is red.
- The README has five lines of room. At 80 a new line replaces one, or an ADR raises the limit.
- The repo's `arch.toml` goes from 789 to 795 lines, under its own limit of 820.

## Open questions for the owner

1. **Scope.** The report lists the README only. Decisions 2 to 5 are for `docs/README.md`, which no report has
   listed: it is one day old, and one PR has touched it since the one that wrote it. I recommend building them now:
   at the window's rate (28 PRs in 14 days) it reaches the list within days, and until then nothing stops it going
   stale. If the answer is no, the
   slice is decision 1 alone: the `shared` entry and the `[[size]]` table below, nothing else.

## The `arch.toml` lines

Top-level keys go before the first table: each entry is appended to today's list. The table goes below the
existing ones.

```toml
generated = [                                # appended
    "docs/README.md",
]
shared = [                                   # appended
    "README.md",
]

[[size]]
paths = ["README.md"]
max_file_lines = 80
```

The same PR adds `docs/README.md` to `files` and `scripts/docs-index.py` to `paths` in
`.gatekeeper/gates/generated.toml`, and the script's line to `scripts/generate.sh`.

## Check

Run on staging `5a2a9138`, the arch check as CI's arch gate runs it (its generate step is the short one there:
the generated-files gate does the comparing):

| config | result |
|---|---|
| today's `arch.toml` | `arch-check: 2821 files, 0 violations`, exit 0 |
| with the lines above | `arch-check: 2821 files, 0 violations`, exit 0 |
| the same with `max_file_lines = 70` | ``README.md:1: `README.md` is 75 lines, over 70``, 1 violation, exit 1 |

A throwaway script with the contract in [shapes.md](shapes.md), run on a copy of `docs/` with the 12 blocks put
in (not committed: no product code here):

| run | result |
|---|---|
| the pages as they are | exit 1, ``docs/architecture/code-search/bench/results.md: its first line is no `# ` title``; the index untouched |
| the two pages given a title | exit 0; 137 links; against today's index, the four differences listed above |
| again | exit 0, the same bytes |
| a new `accounts/budgets.md` | exit 0; its link in "Accounts", in path order |
| a new `vm/lima.md` | exit 1, `docs/vm/lima.md: in no section of docs/README.md` |
| `hooks.md` deleted | exit 1, ``docs/README.md: `hooks.md` matches no page`` |

Not run: the slice itself, `just generate` with the new step, and the generated-files gate with the index in its
list.
