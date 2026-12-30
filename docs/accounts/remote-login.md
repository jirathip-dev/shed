# Remote login

`shed account login <provider> <name> --remote` (`account.login` with `remote`) signs in without being at the host:

1. shed runs the record's `remote_login.command` (else `login`) with `open` and `xdg-open` first on `PATH` and
   `BROWSER` pointed at the same stand-in, which prints the address instead of opening a browser, on a screen
   1000 columns wide so a link never wraps;
2. it waits up to 30 s for a word starting with `link` and, when the record has a `code`, for the first word on the
   line under it, and hands them back unredacted (the link alone if no code came); the login terminal stays redacted;
3. the owner opens the link on any device and sends the answer back with `account.answer` (the CLI asks for it on
   stdin): `paste` types it into the waiting login, `callback` fetches it on the host (only a `http://localhost:` or
   `http://127.0.0.1:` address), `none` refuses it, since the login finishes once the page is done.

A new agent needs only a record with this table; for example:

```toml
[remote_login]
command = "agent login --device"
link = "https://example.com/device"
code = "Enter this code"
answer = "none"
```

## Codex

Both `shed account login codex default` and its `--remote` variant use a device code.
Enable device code login in ChatGPT security settings if required, then open the displayed
link and enter the code there. If your workspace disables device codes and your browser
runs on the Shed host, set `login = "codex login"` in `<config>/providers/codex.toml`
to use the local browser callback for ordinary login.
