`shed self-update [--dry-run] [--pause|--resume]` / `shed install ls`

One self-update pass: fetch the newest signed `v<semver>` release of the `[update]` channel, verify its signature and checksum, swap the binary and hand the running server over to it, keeping every terminal (docs/self-update.md).
The job `shed install` writes runs it every 5 minutes; `--dry-run` says what it would do, `--pause` and `--resume` hold and release it.
`install ls` prints the live, staged and previous binary's version.
