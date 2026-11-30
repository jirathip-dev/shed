- A provider record's `[execute]` table names the `rawInput` keys of an `execute` tool call that carry its
  command and its folder (`command_keys`, `cwd_keys`); the built-in ACP records set them, a file in
  `<config>/providers/` replaces them, and `shed agents --json` shows them under `provider.execute`.
