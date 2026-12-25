type: Option<shed_proto_accounts::UsageProbe>

the usage probe: its `command`, `env` and `unset`, how long a reading is `fresh` and how long a limit is `hold`, and one `[[usage.windows]]` per window: its `id`, the `line` it starts with, the `used` marker after the percentage and the `resets` marker before the reset time. See [Usage limits](../accounts/limits.md)
