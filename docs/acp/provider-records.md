# Provider records

What shed knows about an agent is one TOML file, never code, in three layers: `crates/shed-catalog/providers/<name>.toml`
is built in (the `shed-catalog` crate, which an app reads with no server: `Catalog::built_in`, `load`, `served` and `over`, an app's own row on top), and `<name>.toml` in `providers/` beside the config file (`~/.config/shed/providers/`, or
`~/Library/Application Support/shed/providers/` on macOS) overrides its keys one by one or adds an agent,
read each time a lane starts, so a changed banner needs no rebuild. Every key is optional; each is in
[Record keys](record-keys.md). A user file that is not TOML or not a record
is skipped, the built-in record staying in force, and `shed doctor` names it (`FAIL provider …`).

A persona's own config folder is in [Persona folders](persona-folders.md); the `agents` list and the session
timings in [The agents list](agents-list.md).

A record whose `agent` is another record's runs on that record's accounts. The built-in `opencode` and `pi-acp`
records have `agent = "deepseek"`, so both run on a `deepseek` key account with no user file: the key goes in
`DEEPSEEK_API_KEY`. OpenCode takes shed's model as `deepseek/<model>` through `OPENCODE_MODEL`, which its config
(`OPENCODE_CONFIG_CONTENT`) reads; pi takes none (pi-acp passes pi no model) and starts on DeepSeek's default.

