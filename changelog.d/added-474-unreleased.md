- The new read-only `doctor` method returns the checks `shed doctor` prints, from the same code, as
  `{check, status, detail}` with `status` `ok`, `warn` or `fail`; `machine` asks a linked machine. It names
  files and accounts, never a secret's or token's value. `shed --json doctor` prints the same list.
