type: Option<crate::CommandOutput>
serde: skip_serializing_if = "Option::is_none"

how the agent gives what a command printed: the `_meta` keys whose `data` is the next of the `pieces` or the `whole` so far, whether its `content` text is `fenced` as Markdown code, and the words of the `exit_line` it puts above a failed command's output itself. Without it, the output is the `content` text of the call's last update; see [A command's output](command-output.md)
