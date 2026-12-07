# Skills: the `shed-skills` crate and `shed skill ls|read` (#671)

## Summary

Decision: skills get a small crate of their own in shed, moved from cooee's code, that uses no other shed crate, so cooee and drover can take it alone. A repo's skills are in its cross-agent folder, .agents/skills at the repo root, which the two new commands read when no folder is named; the root is found by walking up to the folder that holds .git, with no git process. A linked skill, as the repo the issue names as its example has under .claude/skills, reads the same as the folder it points to. Any other folder is named by its path with the "from" flag, and the lock file sits beside the folder. The description limit is the caller's choice of two: 1024 characters, the cross-agent limit, for a repo's folder and for everything the two commands read, listed whole; 120 for cooee's own folders and for a newly written skill. Listing gives each valid skill's name and description and reports each broken file with its reason; the command that writes shed's own client skill, that skill's file and the example repo's skills stay as they are.
Slices: (1) the crate's format and folder: names, the two limits, parsing, the repo's folder, links, list, read, save, remove, about +300 source lines; (2) the two commands, their doc page and their tests, about +80; (3) the library: the index, the pinned fetch, the gate and the lock, about +330. One PR, in that order.
Open questions: none.

The question, the options and the consequences: [adr.md](adr.md). Read on shed `9f1dcf43`, cooee staging
`91f2bb0d6` (`crates/cooee-core/src/skills.rs`, 171 lines, and `library.rs`, 354 lines) and the issue's
example repo `b6739588ec` (its `.agents/skills/` and the links under `.claude/skills/`). Revised after the
owner's decisions q5500, q5502 and q5503.

## How it reads

### An agent, from a shell

```console
$ cd /work/app/src/api
$ shed skill ls
NAME     DESCRIPTION
release  Cut a release: bump, tag, wait for CI, write the notes. Use when the owner asks for a release or a tag, or when a version line in a manifest changes.
review   Review a PR against the repo's rules before the verdict.

$ shed skill read release
1. Run `just bump <version>` …

$ shed skill read relase
shed: no skill relase in /work/app/.agents/skills
$ echo $?
1

$ shed skill ls --from ../../.claude/skills
NAME     DESCRIPTION
release  Cut a release: bump, tag, wait for CI, write the notes. Use when the owner asks for a release or a tag, or when a version line in a manifest changes.
review   Review a PR against the repo's rules before the verdict.
```

- With no flag the folder is `.agents/skills` at the repo's root: the nearest folder at or above the current
  one that holds `.git` (a folder in a clone, a file in a worktree). Outside a repo the command exits 1 with
  `shed: /tmp/x is in no git repository: name the skill folder with --from`.
- `--from <path>` names any other folder, as typed. One folder per call.
- A link is followed: `.claude/skills/release` linked to `.agents/skills/release` lists and reads as the
  real folder does, under the link's own name.
- `ls` prints the valid skills on stdout, one line each, the description whole. Each broken file is one line
  on stderr (`shed: …/.agents/skills/old/SKILL.md: description is 1100 characters, at most 1024`) and makes
  the exit code 1, so a repo can lint its folder with the same command. A folder that does not exist is an
  empty list, exit 0.
- Every folder the CLI reads, `--from` included, takes descriptions up to 1024 characters, the cross-agent
  limit. There is no flag for the limit.
- `read` prints the body only, no front matter. An unknown name, a name that is not one (`../x`) or a broken
  file exits 1 with the folder or the file in the message.
- `--json` (shed's global flag): `ls` prints `{"skills":[{"name","description"}],"refused":[{"path","why"}]}`,
  `read` prints `{"name","description","body"}`.
- `shed skill --to DIR` is as today: same files, same output, and bare `shed skill` is still a usage error
  (exit 2). `--to` and `ls`/`read` do not combine.

### The CLI (`crates/shed/src/cmd/skill.rs`)

```rust
match action {
    Action::Ls { from } => {
        let listing = folder(from)?.list()?;
        cx.print(&listing, || table(&listing.skills))?;
        for r in &listing.refused {
            out::err(format_args!("shed: {}: {}", r.path.display(), r.why));
        }
        Ok(if listing.refused.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
    }
    Action::Read { name, from } => {
        let skill = folder(from)?.read(&name.parse()?)?;
        cx.print(&skill, || format!("{}\n", skill.body()))?;
        Ok(ExitCode::SUCCESS)
    }
}

fn folder(from: Option<PathBuf>) -> anyhow::Result<Folder> {
    match from {
        Some(path) => Ok(Folder::at(path, Limit::CrossAgent)),
        None => Ok(Folder::of_repo(&std::env::current_dir().context("current directory")?)?),
    }
}
```

### drover, building a lane brief (follow-on issue)

```rust
let listing = shed_skills::Folder::of_repo(&worktree)?.list()?;
if !listing.skills.is_empty() {
    brief.push_str("Skills (read one with `shed skill read <name>`):\n");
    for s in &listing.skills {
        writeln!(brief, "- {}: {}", s.name, s.description).ok();
    }
}
```

`of_repo` gives the repo's folder and the 1024 limit together; a worktree's root holds `.git`, so the walk
ends where it starts. The descriptions go into the brief whole.

### cooee, moving onto the crate (follow-on issue)

```rust
let folder = Folder::at(home.path().join("skills"), Limit::Short);
let skill = Skill::new(name, &description, &body)?;
let old = folder.check(&skill, replaces.as_ref())?;
folder.save(&skill, replaces.as_ref())?;

let library = Library::parse(&index_text, &STARTER)?;
let fetch = Fetch { git: &Runner, work: &data.join("skills-fetch") };
let added = library.add(&folder, &name, &fetch)?;
for (name, update) in library.update(&folder, &fetch)? {
    match update {
        Update::Current | Update::Updated => {}
        Update::Kept { new, old } => raise_card(&name, &old, &new),
    }
}

struct Runner;
impl shed_skills::Git for Runner {
    fn git(&self, dir: &Path, args: &[&str]) -> io::Result<String> {
        run_git_through_cooees_own_runner(dir, args)
    }
}
```

cooee keeps its 120 characters: `Limit::Short` on the folder for what it reads and adds from a library,
`Skill::new` for what it writes. It keeps its starter set (`STARTER`, the files under `plugins/skills/`), its
index file, its line diff (`skills::diff`, which is not about skills) and its `write_private`; it deletes
`skills.rs` and `library.rs`.

## On disk

```text
<folder>/                     a repo's <root>/.agents/skills, or any path the caller names: <persona>/skills
  <name>/SKILL.md             one skill; other files in <name>/ are left alone; <name> may be a link
<folder>.lock                 the library lock, only once a skill was added from a library
```

A repo, as the issue's example repo has it. shed reads the first folder by default and the second the same
when named:

```text
<root>/.agents/skills/release/SKILL.md
<root>/.claude/skills/release -> ../../.agents/skills/release
```

`SKILL.md`, as cooee writes it today (a repo's file has the same shape, with a description of up to 1024
characters on its one line):

```text
---
name: release
description: Cut a release: bump, tag, wait for CI, write the notes.
---
The body: the procedure, in Markdown.
```

- **Name:** lowercase letters, digits and `-`, not empty, not starting with `-`. It is the folder's name, and
  the `name:` line must say the same.
- **Front matter:** the text between a first line `---` and the next line `---`, read line by line as
  `key: value` where the key starts at the first column; indented lines are ignored. It is not YAML: no
  block values (`>`, `|`), no escapes. One pair of matching quotes around a value (`"…"`, `'…'`) is dropped,
  since YAML needs them around a description that holds `: `. Keys other than `name` and `description` are
  ignored on read and not kept on save.
- **Description:** one line, not empty, at most the folder's limit, which its caller picks of two (`Limit`):
  1024 characters (`CrossAgent`, the cross-agent format's own limit) for a repo's folder and for every folder
  the CLI reads; 120 (`Short`) for a folder cooee opens and for a skill built with `Skill::new`. Within the
  limit it is listed whole, never cut.
- **Count:** a folder lists at most 20 skills (`MAX`): the first 20 by name; each one past that is refused.
- **Written file:** exactly `---\nname: {name}\ndescription: {description}\n---\n{body}\n` with the
  description trimmed and the body's trailing whitespace trimmed. The lock's hashes are of this text, so it
  never changes shape.

What `list` does with each entry of the folder:

| Entry | Result |
| --- | --- |
| no `SKILL.md` inside, or a plain file | skipped, not a skill |
| a link to a folder or a linked `SKILL.md` | read as what it points to, under the entry's own name |
| a link whose target is gone | refused: `a link to nothing` |
| a `SKILL.md` in a folder whose name is not a skill name | refused: `not a skill name` |
| no front matter, no `name:`, `name:` differs from the folder | refused, with which |
| no description, more than one line, over the folder's limit | refused, with the count and the limit |
| the 21st valid skill by name, and later | refused: `over the 20-skill limit` |
| anything else | listed |

`read` applies the same per-file checks to one skill and not the count.

## Data shapes

```rust
pub const MAX: usize = 20;

/// The longest description a folder takes: its caller's choice of two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limit {
    /// 120 characters: a folder whose skills its own product writes.
    Short,
    /// 1024 characters, the cross-agent `SKILL.md` limit: a repo's folder.
    CrossAgent,
}

impl Limit {
    pub const fn chars(self) -> usize;
}

/// A repo's skill folder, from its root.
pub const REPO: &str = ".agents/skills";

/// A skill's name: lowercase letters, digits and `-`. Parsed once at the edge; safe to join into a path.
pub struct Name(String);                       // FromStr, Display, AsRef<str>, serde as a string

/// One valid skill. Built only by `Skill::new` or `Skill::parse`, so one over its limit cannot exist.
pub struct Skill { name: Name, description: String, body: String }   // serde as {name, description, body}

impl Skill {
    /// A newly written skill: its description is held to `Limit::Short`.
    pub fn new(name: Name, description: &str, body: &str) -> Result<Self, Flaw>;
    /// A `SKILL.md`'s text, read under the limit of the folder it is in.
    pub fn parse(name: Name, text: &str, limit: Limit) -> Result<Self, Flaw>;
    pub fn file(&self) -> String;
    pub fn name(&self) -> &Name;
    pub fn description(&self) -> &str;
    pub fn body(&self) -> &str;
}

/// What `list` gives of a skill: its whole description, never a body.
pub struct Entry { pub name: Name, pub description: String }

pub struct Listing { pub skills: Vec<Entry>, pub refused: Vec<Refused> }
pub struct Refused { pub path: PathBuf, pub why: Flaw }

/// Why a `SKILL.md` is not a skill; its `Display` is the message.
pub enum Flaw {
    FolderName,
    DeadLink,
    NoFrontMatter,
    NoName,
    NameDiffers { says: String },
    NoDescription,
    DescriptionLines,
    DescriptionLong { chars: usize, limit: Limit },
    OverLimit,
}

/// One agent's skill folder: its path and the description limit its caller chose.
pub struct Folder { path: PathBuf, limit: Limit }

impl Folder {
    pub fn at(path: impl Into<PathBuf>, limit: Limit) -> Self;
    /// `REPO` under the nearest folder at or above `start` that holds `.git`, at `Limit::CrossAgent`.
    pub fn of_repo(start: &Path) -> Result<Self, Error>;
    pub fn path(&self) -> &Path;
    pub fn limit(&self) -> Limit;
    pub fn list(&self) -> Result<Listing, Error>;
    pub fn read(&self, name: &Name) -> Result<Skill, Error>;
    /// The raw text of the file a save would replace (empty for a new skill).
    pub fn check(&self, skill: &Skill, replaces: Option<&Name>) -> Result<String, Error>;
    pub fn save(&self, skill: &Skill, replaces: Option<&Name>) -> Result<(), Error>;
    pub fn remove(&self, name: &Name) -> Result<(), Error>;
}
```

`of_repo` only looks for an entry named `.git`, a folder or a file; it starts no process and does not open
it. `list` and `read` follow links (`fs::metadata`, not the entry's own type), and a path in a message is the
one the caller named, never the link's target. `remove` deletes a link and leaves its target.

`list` and `read` parse each file under the folder's limit. `check` and `save` refuse a name already taken
(unless it is the one replaced), a missing `replaces`, a 21st skill, and a description over the folder's
limit (`Flawed` with `DescriptionLong`), which a skill read from a `CrossAgent` folder can have. They read
the replaced file raw, so a hand-broken file can still be replaced. A save writes a temporary file beside the
target (created exclusively, mode 0600 as cooee does) and renames it; the lock is written the same way, by
the same function.

The library:

```rust
/// `skills.toml`, parsed and checked: every git source is pinned.
pub struct Library { sources: Vec<Source>, built_in: BuiltIn }
pub type BuiltIn = &'static [(&'static str, &'static str)];   // (name, SKILL.md text) the caller compiled in

pub struct Source { pub url: String, pub pin: Pin, pub skills: Vec<Name> }
pub enum Pin {
    /// A reviewed commit: 40 hex digits.
    Commit(Commit),
    /// `first_party = true`: the caller's built-in set, pinned by the caller's own version.
    BuiltIn,
}

impl Library {
    pub fn parse(toml: &str, built_in: BuiltIn) -> Result<Self, Error>;
    pub fn sources(&self) -> &[Source];
    pub fn add(&self, folder: &Folder, name: &Name, fetch: &Fetch<'_>) -> Result<Skill, Error>;
    pub fn update(&self, folder: &Folder, fetch: &Fetch<'_>) -> Result<Vec<(Name, Update)>, Error>;
}

/// The one thing the crate asks of its caller: run git.
pub trait Git {
    /// `git -C <dir> <args>` with `GIT_TERMINAL_PROMPT=0` and no stdin: its stdout, or its stderr as the error.
    fn git(&self, dir: &Path, args: &[&str]) -> io::Result<String>;
}
pub struct Fetch<'a> { pub git: &'a dyn Git, pub work: &'a Path }   // `work`: a scratch folder, emptied and removed

pub enum Update { Current, Updated, Kept { new: Skill, old: String } }

/// The gate on a library file: the first line with active content, a secret-shaped string or an instruction to
/// hide something from the owner.
pub fn gate(text: &str) -> Result<(), Gated>;
pub struct Gated { pub line: usize, pub why: Risk }
pub enum Risk { ActiveContent, Secret, Hiding }
```

`skills.toml` is cooee's file, unchanged (unknown keys are an error):

```toml
[[source]]
url = "https://example.com/team/skills"
commit = "0123456789abcdef0123456789abcdef01234567"
skills = ["release", "review"]

[[source]]
url = "https://example.com/the/product"
first_party = true
skills = ["inbox", "travel"]
```

A source with neither `first_party = true` nor a 40-hex `commit`, or whose `url` starts with `-`, fails
`Library::parse` (cooee refuses it only at fetch time). A git source's repo holds `skills/<name>/SKILL.md`.

`<folder>.lock` is cooee's `skills.lock`, unchanged: a JSON array, pretty-printed, one object per skill added
from a library.

```json
[
  {
    "name": "release",
    "url": "https://example.com/team/skills",
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "from": "<sha256 of the library's SKILL.md bytes at that commit>",
    "saved": "<sha256 of the written file the folder should hold>"
  }
]
```

One error type for the crate, each variant naming the path, folder, name or url it is about:

```rust
pub enum Error {
    Name(String),                               // "\"../x\" isn't a skill name: lowercase letters, digits and -"
    NoRepo { start: PathBuf },                  // "/tmp/x is in no git repository: name the skill folder with --from"
    NoSkill { name: Name, folder: PathBuf },    // "no skill relase in /work/app/.agents/skills"
    Flawed { path: PathBuf, why: Flaw },
    Taken(Name),
    Full,                                       // "a folder keeps at most 20 skills"
    Io { path: PathBuf, source: io::Error },
    Index(String),                              // skills.toml does not parse, or a source is not pinned
    NotInLibrary(Name),
    Fetch { url: String, why: String },         // no such commit, another commit answered, no such file
    Gated { name: Name, at: Gated },
    Lock { path: PathBuf, why: String },
}
```

## The lock: one library skill's life

The state is never stored. It is read from the file and the lock at each update:
**clean** when the sha256 of the skill's file, as `Skill::file` would write it, equals the lock's `saved`;
**edited** otherwise.

```mermaid
stateDiagram-v2
    [*] --> Clean: add (fetched at the pin, gate passed, file written, lock entry written)
    Clean --> Edited: the owner changes the file
    Edited --> Clean: the owner's file becomes the library's (approves the kept update)
    Clean --> Clean: update, library same (Current)
    Clean --> Clean: update, library changed (Updated, file replaced)
    Edited --> Edited: update, library same (Current)
    Edited --> Edited: update, library changed (Kept, file untouched)
    Clean --> [*]: the owner deletes the skill (the next update drops its entry)
    Edited --> [*]: the owner deletes the skill (the next update drops its entry)
```

What `update` does for each lock entry, in order:

| The skill's file | The index | The library's file | Result | Lock entry after |
| --- | --- | --- | --- | --- |
| gone | any | not fetched | not reported | dropped |
| there | no source with that url lists it | not fetched | not reported | kept as it was |
| there | lists it | sha256 equals `from` | `Current` | kept as it was |
| clean, or equal to the new file | lists it | changed, passes the gate | `Updated`, file replaced | `from`, `commit`, `saved` are the new file's |
| edited | lists it | changed, passes the gate | `Kept { new, old }`, file untouched | `from`, `commit`, `saved` are the new file's |
| there | lists it | changed, fails the gate | the update fails with `Gated` | lock not written |

- **One change from cooee's code:** on `Kept`, cooee leaves `saved` at the old file's hash, so a skill whose
  kept update the owner then approves counts as edited for good and every later update is kept again. Here
  `saved` moves to the new file's hash, so approving the update makes the skill clean again. The lock's shape
  does not change.
- A fetch or gate failure stops the update before the lock is written. Skills it already replaced are then
  "equal to the new file" on the next run and are recorded there, so running it again is safe.
- `add` of a skill already added from a library replaces its lock entry; `add` of a name the folder already
  holds is `Taken`.

The pinned fetch, owned by the crate and run through the caller's `Git` in the scratch folder:
`init --quiet`, `fetch --quiet --depth 1 <url> <commit>`, `rev-parse FETCH_HEAD` (must equal the pin, else
`Fetch`), `show FETCH_HEAD:skills/<name>/SKILL.md`. A built-in source reads the caller's `BuiltIn` and runs no
git.

## Module boundaries

`shed-skills` is a leaf: it uses no other workspace crate. Its dependencies are ones the workspace already
has: `serde`, `serde_json` (the lock), `toml` (the index), `sha2` (the lock's hashes), `thiserror`.

```text
crates/shed-skills/src/
  lib.rs       MAX, Error, the re-exports
  name.rs      Name                                   pure
  skill.rs     Skill, Entry, Limit, Flaw, parse, file pure
  folder.rs    Folder, Listing, Refused, REPO         files: <folder>/<name>/SKILL.md, the walk up to `.git`
  gate.rs      gate, Gated, Risk                      pure
  library.rs   Library, Source, Pin, Commit, Update   pure parsing; add and update call the three below
  fetch.rs     Git, Fetch, the pinned fetch           files: the scratch folder only
  lock.rs      the lock entry, read and write         files: <folder>.lock
```

| Who | May call | Never |
| --- | --- | --- |
| `shed-skills` | std and its five dependencies | another shed crate, a process, a socket, the clock, the environment |
| `folder.rs`, `lock.rs`, `fetch.rs` | `std::fs` | — |
| every other file of the crate | — | `std::fs` |
| `crates/shed` (`cmd/skill.rs`) | `shed_skills::{Folder, Limit, Name}` for `ls` and `read` | the library, `save`, `remove`, a `git` process to find the root |
| `shed-server`, every other shed crate | — | `shed-skills` |
| cooee, drover | all of `shed-skills`, as a git dependency like `shed-catalog` | — |

The existing `crates/shed/src/skill.rs` (the five files `--to` writes) stays as it is and does not use
`shed-skills`: it writes shed's own client skill for a harness that loads skills itself.

## Slices and their tests

All three land in this issue's PR, in this order. Tests drive the public API or the real binary.

1. **Format and folder** (`name.rs`, `skill.rs`, `folder.rs`, about +300). `crates/shed-skills/tests/`:
   a file cooee wrote parses and is written back byte for byte; each row of the `list` table above; in a
   `Short` folder the 120th character passes and the 121st is refused; in a `CrossAgent` folder a
   276-character description lists whole, the 1024th character passes and the 1025th is refused, naming 1024;
   `of_repo`'s folder is `CrossAgent`; `Skill::new` refuses the 121st character; a skill read from a
   `CrossAgent` folder with 200 characters is refused by a `Short` folder's `save`; a quoted description
   lists without its quotes; 21 valid skills
   list 20 and refuse the last by name; `read` of an unknown name names the folder; a name with `/` or `..`
   never reaches the file system; a folder of links to another folder's skills lists and reads the same as
   that folder, and a dead link is refused; `of_repo` from a subfolder, with `.git` a folder and with `.git`
   a file, and with none above; save, rename by `replaces`, the 21st save refused, remove (a link goes, its
   target stays).
2. **Commands** (`cmd/skill.rs`, `docs/commands/skill.md`, then `just generate`, about +80).
   `crates/shed/tests/cli/skill.rs`, each in a temporary folder that holds an empty `.git` folder, so no git
   runs: `ls` and `read` with no flag from a subfolder read `<root>/.agents/skills`; `--from .claude/skills`
   over links prints the same bytes; `--json`; the unknown name's exit code and its message naming the folder;
   a broken file's stderr line and exit 1; no flag outside a repo exits 1 naming `--from`; the existing `--to`
   test unchanged, plus bare `shed skill` exits 2; a 276-character description prints whole on its one line,
   with no flag and with `--from`; a 1025-character one is a stderr line naming 1024 and exit 1;
   `shed skill --to` into a folder and then `ls --from` it lists `shed-client` (313 characters, the file
   unedited) with nothing refused.
3. **Library** (`gate.rs`, `library.rs`, `fetch.rs`, `lock.rs`, about +330). Tests use a fake `Git` that
   answers from a table, so they start no process and touch no network: each row of the update table above;
   the approve-after-kept path ends clean; a lock file cooee wrote is read and updated in place; a source
   that answers another commit is refused; an unpinned source fails `parse`; the gate's three reasons with
   their line numbers (cooee's cases).

For the impl lane: `shed-skills` goes in `[workspace.dependencies]`; `.gatekeeper/config.toml`'s
`[rust.exported]` gets `"crates/shed-skills/src/**"` (its library callers live in cooee and drover);
`.gatekeeper/deps.toml`'s reasons for `sha2`, `toml` and `serde_json` name the new use; the layer line of
`.drover/rules.md` says `cli uses server, client and skills`; `docs/README.md` lists this folder's two files.
The crate's source and the command never spell a harness's folder (the agent-name ban covers `crates/*/src/**`);
the link tests, under `tests/`, may. The `.drover/arch.toml` lines are at the end of [adr.md](adr.md).

## Not in this issue

- `shed skill add` and `shed skill update`: the library has no shed command yet; cooee is its first caller.
- cooee's move onto the crate and drover's brief lines: their own issues, blocked on this one.
- More than one folder per call, a search path, an environment variable for the folder.
- A CLI flag for the description limit, a limit other than the two, a `Skill::new` at 1024: no caller yet.
- `AGENTS.md`: the repo's own file; shed neither reads nor writes it. Making the `.claude/skills` links, and
  a default folder for `--to`.
- Editing `skill/shed-client/SKILL.md` or the example repo's skills: they list as they are.
- A YAML parser for the front matter, a limit on the body's size.
