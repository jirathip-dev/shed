`shed slot run <kind> [--wait 30m] [--late run|fail] [--holder NAME] -- <cmd…>` / `shed slot ls [--on M]`

This machine's line of heavy commands (docs/hosts/slots.md): `run` waits for a slot of `kind`, then runs the command as its own child with its stdin, stdout, stderr and exit code, and frees the slot when it ends; not admitted within `--wait` (`90s`, `30m`, `2h`), `--late run` (the default) runs it without a slot and `--late fail` exits 75. `ls` prints the limits and the line, running first, then waiting.
