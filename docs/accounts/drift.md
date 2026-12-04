# Drift

A record with `[credentials]` ([record keys](../acp/record-keys.md)) has a drift check.
When both the keychain item and the credentials file exist and their sha256 differ, the account is `drifted`, its line
names the record's `login` to run in a Terminal on the Mac's desktop session (a named folder's with its config folder
variable set), and `auto` skips it. A `shed account login` that still ends `drifted` fails with that cause: the login
under shed serve wrote only the file, as the keychain item is not writable from that session. One missing is no drift; a keychain that cannot be read
(locked, or no GUI session) leaves drift `unknown`.
