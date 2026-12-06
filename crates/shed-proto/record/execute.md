type: Option<crate::ExecuteKeys>
serde: skip_serializing_if = "Option::is_none"

`command_keys` and `cwd_keys`, the `rawInput` keys of an `execute` tool call that carry its shell command and its working folder, in the order a client tries them; each list needs one key or more, none empty, and a user file's `[execute]` replaces both lists
