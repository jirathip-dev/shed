# Shapes: the index's blocks, the script's contract and who may call whom (#678)

## A block in `docs/README.md`

```
block    = open NL { link NL } close
open     = "<!-- pages: " pattern { " " pattern } " -->"
close    = "<!-- /pages -->"
pattern  = a glob relative to docs/ ("hooks.md", "acp/*.md", "architecture/**/*.md"); `*` stays in one folder
link     = "- [" title "](" path ")"                  path relative to docs/, `/` separators
```

Everything outside the blocks (the page's title, each section's heading and sentence) is hand-written and the
script copies it unchanged, as `scripts/commands.py` does for `docs/commands.md`. The lines between `open` and
`close` are replaced on every run.

| rule | value |
|---|---|
| a link's title | the page's first non-empty line without its leading `# `; under `commands/`, whose first line is the usage, that line as it is |
| order in a block | pattern by pattern as written; a pattern's pages by path without the `.md` (so `machine` sorts before `machine-stats`, as in the commands table) |
| a page two patterns match | listed once, by the first pattern in page order; a later block skips it |
| never listed | `docs/README.md` itself; a file that is not `*.md` |

## The 12 blocks

The headings and sentences stay as #666 wrote them. Each run of links becomes:

| section | patterns |
|---|---|
| Start here | `architecture.md service.md self-update.md releases/install.md logo.md` |
| ACP agents | `acp/README.md acp/*.md` |
| Reporting state | `hooks.md` |
| Accounts | `accounts/*.md` |
| Scripting | `script.md` |
| Machines and hosts | `hosts/machines.md hosts/*.md` |
| Protocol | `protocol.md flows.md` |
| Commands | `commands.md commands/*.md` |
| Releases | `releases/README.md releases/*.md release/*.md` |
| Development | `ci.md bench.md decisions/*.md` |
| Architecture records | `architecture/*/README.md architecture/**/*.md design/**/*.md` |
| Trials and smoke runs | `trials/*.md acp/smoke/*.md` |

The link to the `decisions/` folder is no page, so it moves into the Development section's sentence.

## `scripts/docs-index.py`

```
python3 -I scripts/docs-index.py        run at the repo root; no arguments, no environment
reads    docs/README.md, and the first non-empty line of each docs/**/*.md
writes   docs/README.md, only between the markers, and only when every check passed
exit 0   the index is written; a second run writes the same bytes
exit 1   nothing is written; stderr has one line per problem:
           docs/README.md: a pages block is not closed
           docs/README.md: `<pattern>` matches no page
           docs/<path>: in no section of docs/README.md
           docs/<path>: its first line is no `# ` title
```

A folder with neither `docs/README.md` nor `docs/` is left alone, as `commands.py` leaves one without its
table. Python 3.9 standard library only.

## Who may call whom

```
  just generate ──▶ scripts/generate.sh ──┬─▶ scripts/commands.py    ──▶ writes docs/commands.md
                                          └─▶ scripts/docs-index.py  ──▶ writes docs/README.md
  .gatekeeper/gates/generated.toml ──▶ scripts/generate.sh, then compares the files it names
```

- `docs-index.py` is called only by `generate.sh` (and by hand). It starts no process and reads nothing outside
  `docs/`. It does not read `docs/commands.md`'s table and `commands.py` does not read the index, so their order
  in `generate.sh` is free; the index script goes last.
- No Rust code reads or writes either README. No test reads them.
- The root `README.md` links into `docs/` and never the other way round, except the index's one link back.
- A person edits `docs/README.md` only outside the blocks; inside, the gate fails the edit.

## Files of the slice

| file | change |
|---|---|
| `scripts/docs-index.py` | new, about 60 lines |
| `docs/README.md` | 12 `pages` blocks around the link lists, then the script's output; the `decisions/` link moves into its sentence; one sentence says the lists are built by `just generate` |
| `docs/design/logo/README.md`, `docs/architecture/code-search/bench/results.md` | a `# ` title as the first line (the first starts with `## Summary`, the second with a sentence) |
| `scripts/generate.sh` | one line after `commands.py`, and its header comment |
| `.gatekeeper/gates/generated.toml` | `docs/README.md` in `files`, `scripts/docs-index.py` in `paths` |
| the repo's `arch.toml` | the lines at the end of [adr.md](adr.md) |
| `README.md` | not edited |
