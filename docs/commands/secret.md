`shed secret set|ls|rm`

shed's own secrets on the main host (a VM provider's key): `set <NAME>` saves the value it reads from stdin, never from an argument; `ls` lists them by name with when each was saved, never a value; `rm <NAME>` removes one, and twice is once (docs/hosts/secrets.md). `--scope S` (`drover/app`) sets or removes a caller's key in its own part of the store, the keys a tools list's `secret:NAME` reads (docs/acp/tools.md).
