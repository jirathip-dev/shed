# ADR: skills are a leaf crate in shed; a repo's skills are `<repo>/.agents/skills/` at its root (#671)

## Summary

Decision: skills get a small crate of their own in shed, moved from cooee's code, that uses no other shed crate, so cooee and drover can take it alone. A repo's skills are in its cross-agent folder, .agents/skills at the repo root, which the two new commands read when no folder is named; the root is found by walking up to the folder that holds .git, with no git process. A linked skill, as the repo the issue names as its example has under .claude/skills, reads the same as the folder it points to. Any other folder is named by its path with the "from" flag, and the lock file sits beside the folder. The description limit is the caller's choice of two: 1024 characters, the cross-agent limit, for a repo's folder and for everything the two commands read, listed whole; 120 for cooee's own folders and for a newly written skill. Listing gives each valid skill's name and description and reports each broken file with its reason; the command that writes shed's own client skill, that skill's file and the example repo's skills stay as they are.
Slices: (1) the crate's format and folder: names, the two limits, parsing, the repo's folder, links, list, read, save, remove, about +300 source lines; (2) the two commands, their doc page and their tests, about +80; (3) the library: the index, the pinned fetch, the gate and the lock, about +330. One PR, in that order.
Open questions: none.

**Status:** revised by the architect lane, 2026-12-07, after the owner's decisions q5500 and q5502 (the repo's
folder is `.agents/skills/`, read by default; a linked skill reads the same; own crate, `--from` and the lock
beside the folder kept) and q5503 (the description limit is the caller's choice: 1024 for a repo's folder,
120 for cooee's). Read on shed `9f1dcf43`, cooee staging `91f2bb0d6` and the issue's example repo
`b6739588ec`. How the callers read, the shapes, the lock's statechart, the boundaries and the slices:
[README.md](README.md).

## The question

cooee has a harness-neutral skill layer: `skills.rs` (a persona's `skills/<name>/SKILL.md`, list, read, save,
the 20 and 120 limits) and `library.rs` (`skills.toml` of git repos at reviewed commits, a content gate, and
`skills.lock`, which lets an update replace a library skill only while the owner has not edited it). drover
needs the same for lanes whose harness loads no skills. The owner decided it moves to shed, and that a repo
keeps its skills in the cross-agent folder `.agents/skills/`. Nine things had to be settled before code:

1. What the crate may depend on, given that cooee takes `shed-client` and `shed-catalog` and drover only
   `shed-proto`, and neither compiles `shed-core`.
2. How a caller names its skill folder, when cooee's code names it through its own `Home` type.
3. How the repo's `.agents/skills/` is found with no flag, and how a linked skill reads.
4. What the folder flag of `shed skill ls|read` is called.
5. What listing does with a file that breaks the format, when the files are written by hand.
6. How long a description may be, when a repo's skills are written to the cross-agent limit of 1024
   characters and cooee's to 120.
7. How the front matter is parsed, when the same file is also read by harnesses with a YAML parser.
8. What moves with the library: the starter set, the gate, the git fetch, the lock's rule.
9. How the existing `shed skill --to` fits.

## Options and decisions

### 1. The crate's place: a leaf, with git as the one seam

`library.rs` starts `git`. shed lets only `shed-core`'s runner start a process; cooee has the same rule for
its own runner, and drover its own.

| | Option | Cost |
| --- | --- | --- |
| a | `shed-skills` uses `shed-core`'s runner | cooee and drover would compile `shed-core` (tokio, the pty, the screen model) for one `git` call, and start processes outside their own runners |
| b | `shed-skills` starts `git` itself, with an exception in the ban | a second place in shed that starts processes; the same break of cooee's and drover's rule |
| c | the caller fetches the file and hands the text to the crate | the pinned-commit check, the security part, is written once per product |
| **d** | **the crate owns the git arguments and the check; the caller supplies one function that runs git** | each product writes about 12 lines over its own runner |

**Decision: d.** `shed-skills` uses no workspace crate and starts nothing. Its `Git` trait is one method,
`git(dir, args)`; the crate decides every argument and compares `FETCH_HEAD` with the pin itself. shed's CLI
needs no implementation yet, since `ls` and `read` fetch nothing. The crate's tests pass a fake `Git`, so the
library and the lock are tested with no process and no network.

### 2. Naming a folder: one path, the lock beside it

| | Option | Cost |
| --- | --- | --- |
| a | a root that must hold `skills/` and `skills.lock` (cooee's `Home`, generalised) | the path the caller names is not the folder the files are in; the folder must be called `skills` |
| **b** | **the folder's own path; the lock is that path plus `.lock`** | none found |
| c | the lock inside the folder | cooee's `skills.lock` would have to move: a migration |
| d | a search path or an environment variable | a second way to say the same thing; shed reads the environment in one module only |

**Decision: b**, kept by q5502. `Folder::at(path, limit)`, the limit being decision 6. cooee passes
`<persona>/skills` and its lock is `<persona>/skills.lock`, where it is today. A repo's folder is `<root>/.agents/skills` and its lock, once it
adds a library skill, `<root>/.agents/skills.lock`. One folder per call: a caller with two folders makes two
calls. A folder is one agent's set, so the 20-skill limit is per folder.

### 3. The repo's folder: `.agents/skills` at the root, found by walking up; links are followed

With no flag, `shed skill ls|read` read `.agents/skills/` at the git top-level of the current folder (q5500).
Finding that top-level:

| | Option | Cost |
| --- | --- | --- |
| a | the CLI runs `git rev-parse --show-toplevel` through shed's runner | a process on every call and `git` on the path; drover and cooee, which cannot use that runner, each resolve the root their own way |
| **b** | **the crate walks up from a start folder to the nearest one that holds `.git`** | differs from git only where `GIT_DIR` or `GIT_WORK_TREE` point elsewhere, which no lane sets |
| c | `.agents/skills` in the current folder | wrong in every subfolder of a repo |

**Decision: b.** `Folder::of_repo(start)` returns `<root>/.agents/skills`, where `<root>` is the nearest
ancestor of `start` (itself included) holding an entry named `.git`: a folder in a clone, a file in a worktree
or a submodule, which is where git's own top-level is. The relative path is one constant, `REPO`, so the CLI,
drover's briefs and cooee cannot spell it differently. A start with no `.git` above it is an error that names
the start and `--from`; it is never read as an empty list, which would hide a wrong folder. A repo with no
`.agents/skills/` is an empty list and exit 0.

**Links are followed.** `list` and `read` look at what an entry points to, so `.claude/skills/<name>` linked
to `.agents/skills/<name>` (the example repo's layout), a linked `SKILL.md`, and a folder that is itself a
link all read as the real ones do: `shed skill ls --from .claude/skills` prints what `shed skill ls` prints.
The skill's name is the entry's own name in the folder that was named, and the `name:` line must equal it. A
link whose target is gone is reported, since a harness drops it without a word. The crate does not confine a
link to the repo: a file is given only when it parses as that skill, and an agent with a shell can already
read any file. `remove` deletes a link, never its target; `save` writes through one. The lock is beside the
path the caller named, so a library caller names the real folder.

shed neither reads nor writes `AGENTS.md`: it is the repo's own file.

### 4. The CLI flag: `--from`, not `--dir`

The issue writes `shed skill ls [--dir <path>]`. shed's CLI already has a global `--dir` on every command:
the folder of its socket, state and config (`Cli.dir` in `crates/shed/src/main.rs`, used by every CLI test).

| | Option | Cost |
| --- | --- | --- |
| a | `ls` and `read` read the global `--dir` as the skill folder | one flag with two meanings; a later `shed skill` action that needs the server cannot have both |
| b | a second `--dir` on the subcommand | clap copies a global flag into each subcommand by its id: the same id shadows it silently, another id with the same long name panics in debug builds |
| **c** | **`--from <path>`** | the flag is not spelled as the issue has it |

**Decision: c**, accepted by the owner in q5502. `--from` pairs with the `--to` the command already has:
`--to` writes a skill into a folder, `--from` reads skills from one.

### 5. A broken file: listed skills, refused files, exit 1

cooee's `list` cannot fail and shows whatever it finds, because every file went through `save`. A repo's
`.agents/skills/` is written by hand and never goes through `save`, so the limits have to hold on read or
they are not limits.

| | Option | Cost |
| --- | --- | --- |
| a | lenient, as cooee: list everything, cut at 20 | a description of any length, or of several lines, reaches every lane's brief; nobody is told |
| b | strict: one broken file fails the whole listing | one typo takes every skill away from every lane |
| **c** | **list the valid skills, report each refused file with its reason** | callers handle two lists |

**Decision: c.** `Folder::list` returns `Listing { skills, refused }`. The CLI prints the skills, writes one
stderr line per refused file and exits 1 if there is any, so `shed skill ls` is also the folder's lint.
`read` applies the same per-file checks. `Skill` can only be built valid under a limit (`Skill::new`,
`Skill::parse`; decision 6), and `Name` only from a checked string, so a path is never built from an
unchecked name. The `name:` line must equal the folder's name: a skill has one name.

### 6. The description limit: the caller's choice of two, held by the folder

Measured on the issue's example repo at `b6739588ec`: its six `.agents/skills` have descriptions of 201 to 276
characters and `.claude/skills/verify` has 176 inside its quotes, each on one line; they were written for
harnesses whose limit is 1024. shed's `skill/shed-client/SKILL.md`, which `--to` writes, has 313. cooee's
folders hold 120, which its own save enforces.

The owner decided in q5503: the limit is the caller's choice. A repo's folder takes up to 1024 characters and
lists them whole; cooee's folders and `Skill::new` keep 120. What was left is how a caller says its choice:

| | Option | Cost |
| --- | --- | --- |
| a | a number on each `list` and `read` call | one folder can be read under two limits; a limit of 0 or of a million can be built |
| b | a number given once, with the folder | the same wrong numbers; nothing ties a repo's folder to the cross-agent limit |
| **c** | **one of two named limits, given once with the folder** | a third limit is a change to the crate |

**Decision: c.** `Limit` has two values: `Short` (120) and `CrossAgent` (1024, the limit of the cross-agent
`SKILL.md` format).

- A folder carries its limit: `Folder::at(path, limit)`. `Folder::of_repo(start)` is always `CrossAgent`, so
  the repo's folder and its limit cannot be paired wrongly; drover calls it with a lane's worktree.
- The CLI reads every folder at `CrossAgent`, `--from` included, and has no flag for the limit: a folder of
  links must print what the real one prints, and a folder `shed skill --to` wrote into must list.
- cooee opens a persona's folder with `Limit::Short`. `Skill::new`, which builds a newly written skill and
  whose one caller is cooee's save, keeps 120 and takes no limit.
- `Skill::parse(name, text, limit)` reads a file under a limit; `list`, `read` and the library's `add` and
  `update` pass the folder's. `check` and `save` compare the description with the folder's limit again, so a
  skill read from a repo's folder cannot be saved into a short one.
- A description within the limit is listed whole: `Entry.description`, the CLI's table and drover's brief
  never cut it. The example repo's six skills make about 1.5 KB of a brief; 20 skills at the limit, 20 KB.
- The message names the limit that was applied: `description is 1100 characters, at most 1024`.

Nothing is rewritten: `skill/shed-client/SKILL.md` and the example repo's skills stay as they are and list.

### 7. Front matter: cooee's line reader, no YAML, quotes dropped

A YAML parser would be a new dependency for two one-line keys. **Decision:** the front matter is the lines
between the first `---` and the next. A line that starts at the first column is read as `key: value`; `name`
and `description` are used, other keys ignored, indented lines ignored (they belong to another key's nested
value). A block marker (`>`, `|`) is not a description.

One thing changes from cooee's reader because the folder is now shared with harnesses that do parse YAML: a
value wrapped in one pair of matching quotes (`"…"` or `'…'`) is read without them. YAML needs the quotes
around any description holding `: `, and the example repo's `verify` skill has them; without this rule its
listing would show the quote marks. `Skill::new` drops the same pair, so the two ways to build a skill agree
and a written file never starts with a quote. Escapes inside the quotes are not processed.

### 8. The library: shapes kept, three things settled

- **`skills.toml` and the lock keep cooee's shapes exactly**, key for key, so cooee moves with no file
  migration. In memory a source's pin is an enum (a 40-hex commit, or built-in), checked when the index is
  parsed, not when a skill is fetched. A library repo keeps its skills in `skills/<name>/SKILL.md`, as cooee's
  sources do today.
- **The starter set stays in cooee.** It is cooee's content. The crate takes the caller's built-in set as
  data (`BuiltIn`), which a `first_party = true` source reads; drover passes its own or none.
- **The gate moves into the crate**, since it guards every library file for both products. It needs "is this
  line secret-shaped", which cooee takes from its `redact`. A leaf crate cannot use `shed-core`'s `redact`,
  so `gate.rs` carries its own check: a run of 20 or more token characters with a letter and a digit, or a
  link parameter named like a secret. It only detects; it replaces nothing.
- **The lock's rule changes in one place.** On a kept update cooee leaves `saved` at the old hash, so after
  the owner approves the update the skill counts as edited for good. Here `saved` moves to the new file's
  hash: a skill is clean when its file is the library's latest file, edited otherwise. The statechart and the
  update table are in the README.
- **Not moved:** cooee's line diff (`skills::diff`), which is not about skills, and its 0600 writer
  (`write_private`, which names its temporary file by the process id; `std::process` is banned here). The
  crate has one small writer of its own in `folder.rs`, which `lock.rs` uses: a temporary file beside the
  target, created exclusively with mode 0600, then renamed.

### 9. `shed skill --to` stays as it is

`shed skill --to DIR` writes shed's own client skill (five files) into `DIR/shed-client/` for a harness that
loads skills itself. It is a different job from reading a folder for an agent that cannot, and it shares only
the layout. **Decision:** `--to` keeps its flag, files, output and exit codes; `ls` and `read` are subcommands
beside it on the same command, and bare `shed skill` stays a usage error. `crates/shed/src/skill.rs` does not
use the new crate. No `shed skill write` is added: one way to do it. `--to` gets no default folder: writing
into a repo stays a thing the caller names.

## Consequences

- cooee and drover take `shed-skills` as a git dependency, as cooee takes `shed-catalog`. Nothing else of shed
  compiles with it.
- An agent in any folder of a repo runs `shed skill ls` and `shed skill read <name>` with no flag, and
  drover's brief can say exactly that.
- cooee deletes `skills.rs` and `library.rs` (about 525 lines) when it moves, keeps its starter set, index,
  diff and routes, and writes one `Git` implementation over its runner. Its `list` callers get names and
  descriptions only and call `read` for a body.
- Stricter than cooee today, on purpose: a hand-edited file that breaks the format is no longer listed or
  readable, it is reported with its reason; an index with an unpinned source fails to parse; a `name:` line
  that differs from the folder is refused. Files cooee itself wrote all pass.
- `skill/shed-client/SKILL.md` is not edited, so `--to` writes the bytes it writes today, and the folder it
  wrote into lists `shed-client` with nothing refused. `skill/script/SKILL.md` (named `shed-script` in a
  folder `script`) is written by no command and read by no listing; it stays.
- The limit is the folder's, so the same file can be a skill in one folder and refused in another: a repo's
  skill of 200 characters is refused by a folder cooee opened short. That is the owner's choice in q5503, and
  the refusal names the limit.
- No caller writes a new skill into a repo's folder yet. When one does, `Skill::new` takes the limit as
  `parse` does; until then it has one caller and one limit.
- The token-shape check exists twice in shed (`shed-core`'s `redact`, `shed-skills`' gate) because neither
  crate may use the other. The gate's copy is about 20 lines and only answers yes or no.
- The library has no shed command and no shed caller yet. Until cooee moves, its only users are the crate's
  tests; `[rust.exported]` in `.gatekeeper/config.toml` records that its callers live outside the workspace.
- No new dependency, no protocol change (`docs/shed.openrpc.json` is untouched: the commands read files, they
  call no server).
- No hot file is made: the command stays one file under `crates/shed/src/cmd/`, which the build already
  collects, and the crate's modules are one per concern.

## `.drover/arch.toml`

The impl lane adds these in the PR that adds the crate. A new layer:

```toml
[[layer]]
name = "skills"
paths = ["crates/shed-skills/src/**"]
mods = ["shed_skills"]
may_use = []
```

The `cli` layer's line becomes:

```toml
may_use = ["server", "client", "skills"]
```

Two bans:

```toml
[[ban]]
pattern = "fs::"
paths = ["crates/shed-skills/src/**"]
except = [
    "crates/shed-skills/src/folder.rs",
    "crates/shed-skills/src/lock.rs",
    "crates/shed-skills/src/fetch.rs",
]
reason = "#671: shed-skills touches files only in folder.rs (the skills and the repo's root), lock.rs (the lock) and fetch.rs (the scratch folder)"

[[ban]]
pattern = "std::net"
paths = ["crates/shed-skills/src/**"]
except = []
reason = "#671: shed-skills opens no socket; a library fetch is the caller's git"
```

The bans that already cover `crates/*/src/**` (`Command::new`, `std::process`, `env::var`, the clock) apply to
the new crate with no exception.
