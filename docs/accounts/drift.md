# Drift

A record with `[credentials]` ([record keys](../acp/record-keys.md)) has a drift check: do the keychain item, which the
CLI reads first, and the credentials file in the config folder hold the same login? shed compares their sha256 and keeps
neither the values nor the hashes. One missing is no drift; a keychain that cannot be read (locked, or no GUI session)
leaves drift `unknown`.

Two copies that differ are either an old file the CLI no longer uses, or a login that went to the wrong place. What the
account reads depends on whether its login is shown to work, which means the same as after a session's login error
([limits.md](limits.md#when-an-account-is-checked-again)): the last check read its `[usage]`. The status command alone
is not enough, as it may only read the saved login.

| the two copies differ and | the account |
|---|---|
| the last check read its usage, and no session reported a login error since | keeps its state (`signed_in`, or `at_limit`); its line ends with a note that the file holds another login. No login is needed, and `auto` may pick it |
| anything else: the usage was not read, the status command says signed out, or the record has no `[usage]` | is `drifted`: signed out, its line names the record's `login` to run in a Terminal on the Mac's desktop session (a named folder's with its config folder variable set), and `auto` skips it. It is checked again at its probes' pace, so it comes back by itself |

`drift` is `drifted` in both; `flow.state` tells them apart.

A `shed account login` fails with its cause when the login wrote only the file, even while the older keychain item
still works: the account would go on using that older login. It is the login under `shed serve`, as the keychain item
is not writable from that session. shed knows it by the file: `account.login` gives when it was last written
(`file_at`), and `account.status` with that `file_at` fails when the file was written since and still differs. The
time is kept with the login's terminal, so a caller that joins a running login gets the same one. A login that wrote
only the keychain item, beside an old file, succeeds once its usage is read; without a `[usage]` the account is
`drifted` and the login fails.
