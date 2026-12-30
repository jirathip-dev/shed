wire: account.login
params: AccountLogin
result: Login
on: machine
script: refused

The record's `login` in a redacted terminal `login-<provider>-<name>` with the account's folder set; a second call while it runs returns the same terminal.
shed kills it after 600 s; when it ends shed runs `account.status`. `file_at` is when the credentials file was last written before it, the same for a call that joins it; `account.status` with it tells whether the login wrote only that file.
With `token`, the record's `token.command` runs instead, and shed saves the setup token it prints, read off the unredacted screen, to the account's 0600 token file.
With `remote`, the record's `remote_login.command` (else `login`) runs with `open`, `xdg-open` and `BROWSER` shadowed so no browser opens on the host, and the call waits up to 30 s for the sign-in link, and for the one-time code when the record has a `code`: the result carries them unredacted, and `answer` says how `account.answer` finishes it; the terminal stays redacted.
`machine` runs the login on that machine, over its held link: its terminal comes back as `<machine>/login-<provider>-<name>`, a `remote` link comes back to the caller, `account.answer` with the same `machine` finishes it there, and a saved token or credential stays on that machine.
