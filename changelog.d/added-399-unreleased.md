- Provider records say how a persona's own config folder signs in: `[login_share]` (`link`, `copy` and
  `keychain_token`) names the sign-in files to share from the owner's `default_folder`, and nothing else. The
  built-in claude, codex and antigravity-acp records carry it with their `config_dir_var` (codex and
  antigravity-acp gain `default_folder`), and a new built-in `copilot-365` record has none: copilot-chat cannot
  move its folder. `shed agents --json`, the `agents` method and `Catalog::built_in` show it.
