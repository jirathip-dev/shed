`shed skill --to DIR` / `shed skill ls [--from DIR]` / `shed skill read NAME [--from DIR]` / `shed schema`

`skill --to` writes the shed-client agent skill (its SKILL.md and Rust examples) into `DIR/shed-client/`, so a coding agent can learn the client crate.
With no `--to`, `skill` takes an action instead: `skill ls` lists a folder of `<name>/SKILL.md` skills, a name and its whole description a line, and `skill read` prints one skill's body, so any agent reads a skill with a shell command (#671, docs/architecture/skills/). With no `--from` they read `<repo>/.agents/skills/` at the repo's root, the nearest folder above that holds `.git`; a linked skill reads as the folder it points to. A description takes up to 1024 characters; a broken file is a stderr line with why and makes `ls` exit 1, and an unknown name exits 1 naming the folder.
`schema` prints the protocol's OpenRPC document (docs/shed.openrpc.json).
