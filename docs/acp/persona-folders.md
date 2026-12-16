# A persona's own config folder

A caller (cooee) gives each persona its own config folder, so it never inherits the owner's settings, MCP
servers, connectors, `AGENTS.md`/`CLAUDE.md`, skills or plugins, yet signs in once. The record says how:
`config_dir_var` is the variable that points the agent at the persona's folder, `default_folder` the owner's
real one, and `[login_share]` the sign-in to take from it, paths relative to the config folder and nothing but
the sign-in:

| Key | Type | What the caller does |
|---|---|---|
| `link` | paths | symlinks each to the owner's (the agent rewrites it in place, so a token refresh reaches both) |
| `copy` | paths | copies each from the owner's (the agent replaces it whole, which would leave a link behind) |
| `deny` | names | keeps each out of the persona's folder: the agent's instruction files; shed keeps them out of every account's run home too ([Accounts store](../accounts/store.md#what-a-runs-home-holds)) |
| `keychain_token` | bool | on a host where `[credentials]` has `folder_hash` (macOS: the keychain item's name hashes the folder), no file carries the login: it runs the persona on the owner's setup token in `token_var` |

| Record | `config_dir_var` | `default_folder` | `[login_share]` |
|---|---|---|---|
| `claude` | `CLAUDE_CONFIG_DIR` | `~/.claude` | `link = [".credentials.json"]`, `keychain_token = true` |
| `codex` | `CODEX_HOME` | `~/.codex` | `link = ["auth.json"]`, `deny = ["AGENTS.md", "AGENTS.override.md"]` |
| `antigravity-acp` | `GEMINI_HOME` | `~/.gemini` | `link = ["antigravity-acp/acp_token.json"]` |
| `copilot-365` | none | none | none |

A record with no `config_dir_var` is an agent that cannot move its config folder (`copilot-365`: copilot-chat
names no variable and keeps its sign-in in the user's keychain). A caller gives its personas no folder of their
own and shares nothing: each runs on the owner's folder, sign-in and setup, and a caller that must keep a persona
apart from the owner's setup does not offer that agent for it.
