# The account store and its lifecycle

shed keeps the accounts on the main host, beside its state file, in a folder of mode 0700:

```
accounts/
  accounts.json              what shed last read of each account: status line, who, when, usage (0600); no credential
  <provider>/<name>/         an account folder: the CLI's own config folder, made empty by shed (0700)
  <provider>/<name>          or a link to an adopted folder, which stays where it is
  <provider>/<name>.token    a setup token (0600); shed refuses to read one at any wider mode
  <provider>/default/        the folder a run on default gets when the record's [login_share] has deny (codex)
```

`<provider>` is a record's `agent` name and needs a `config_dir_var` or a `balance` probe; `<name>` is `[a-z0-9-]+`. The name
`default` is reserved: it is the CLI's own default folder (no variable set) and has no account folder here. Its
login and status checks run on the CLI's own folder.

## What a run's home holds

A record's `[login_share]` `deny` names the files no run's config folder holds: the agent's instruction files
(codex: `AGENTS.md`, `AGENTS.override.md`). For such a record:

- A run on `default` does not get the CLI's own folder, which may hold them. It gets the shed-owned
  `<provider>/default/`, which holds only the `[login_share]` `link` paths, each a link to the same path in
  `default_folder` (codex: `auth.json` to `~/.codex/auth.json`), so a token refresh reaches both. Nothing else carries
  over from the owner's folder: no settings, memories, plugins or skills. Before each run shed removes any `deny`
  name from it.
- A named account's folder holding a `deny` name is a setup, like one of `setup_files`: shed refuses to add it or
  run on it with `ACCOUNT_SETUP`.

So no run on such a record starts with an instruction file in its home. See
[Persona folders](../acp/persona-folders.md) for `[login_share]`.

| method | what it does |
|---|---|
| `account.add` | makes the empty folder; `folder` adopts an existing one by link; `token_file` (a 0600 file on this host) is copied in; the same call twice is one account |
| `account.ls` | per provider `default` first, then by name: what shed last read, the token's dates (never the token) and the `setup_files` the folder holds |
| `account.login` | the record's `login` in the redacted terminal `login-<provider>-<name>`, the folder set; a second call while it runs returns it; shed kills it after 600 s and runs `account.status` when it ends |
| `account.status` | the record's `status` and `[usage]` probe now, with the folder set and none of the record's `scrub` or `api_vars` inherited |
| `account.rm` | the record's `logout`, then the folder (an adopted one: only its link), the token and the reading; refused for `default` and while the login runs |

`account.add` gives a new account a random id in `accounts.json`, saved before its folder or token; an add that fails
leaves neither. A check notes the folder, the id and the key it will send together when it begins, takes the next
turn, and an add or a removal waits for that. What it learned, a refusal of its key too, goes over the reading of that
moment, with any balance drop, only while the account it began on is still there and holds that key, and no check of a
later turn completed first: an account removed meanwhile gets no reading back, and a later account of the same name
starts with none. A limit and a drift check take turns the same way and write only what they found: a limit counts as
a completed check, a drift check only against other drift results. The proxy reads an account's id, its refusal and its
token together, and an upstream's refusal of a call marks a token only while that account still holds it.

What a session reports (its usage, a plan quota, a limit, a login error) goes only to the account it was started on or
moved to, by id (the `account` event's `account_id`): once that one is replaced, its reports are dropped. A lane on a VM or a linked machine has its calls
signed by the token proxy, so its reports go to the account its last call was for; `proxy-signers.json`, beside the
state file, holds that account's id for each key. A quota changes only the usage,
and a report older than the reading there is dropped whole: none of its windows comes back.

Saving a token drops the refusal of the one before. Another key of a record with `[balance]` also drops the balance,
`checked_at` and the retry times: the new key is checked at once, and its first balance is no drop. A login saves its
token, and clears a passed end date, only in the account it began on.

A removal, an add and the start of a login for one account take turns, so a slow `logout` never runs in the folder of
the next account of that name. A removal notes the account's id before the `logout`, and is refused with `NO_ACCOUNT`
when another account has the name by the time it ends. It moves the token and the folder (or its link) aside
(`<name>.token.<hex>.going`, `<name>.<hex>.going`) and drops the reading. If either fails, all of it goes back and the
account stays; an error names any path that could not go back. Once the reading is gone so is the account: the moved
paths become `.gone` and are deleted, and one that cannot be deleted yet is tried again every minute. That retry takes
only the exact names a removal makes (`<name>.<hex>.gone`, `<name>.token.<hex>.gone`, 16 hex digits), and never a folder
that an account of any provider has adopted, or one holding such a folder. shed never deletes a `.going` path by itself:
one that stays was left by a crash in the middle of a removal.

An add deletes only what it made. A folder with the name of a key-only account is not that account's: neither an add nor
a removal touches it. A token file left without its account is moved aside before a new account of that name is made,
then deleted, or put back when the add fails.

shed changes nothing while `accounts.json` is there but cannot be read: only a missing file counts as empty. A run on an account and the token proxy are refused then too, since a refused
token could not be told from a good one. A change that would not read back, such as an amount that is no finite number,
is not written.

An account is `ready` when its status command last said signed in, or when it has a token; else `signed-out`. A
session's login error signs it out too, until a later check shows the login works
([limits.md](limits.md#when-an-account-is-checked-again)).

A folder holding one of the record's `setup_files` or `[login_share]` `deny` is a setup, not a login: `account.add --folder` refuses it
with `ACCOUNT_SETUP`, and `account.ls` lists what a folder shed made has gained since. A `setup_files` folder that holds
only the record's `setup_ignore` paths, what the agent writes there itself, is no setup.

The token is a `Token` in `shed-accounts`: it has no `Debug`, `Display`, `Serialize` or `Clone`, and no method
takes or returns one. Only a run's environment and the token proxy may read it (`.expose()` is banned elsewhere).

`shed doctor` adds a row for each named account that is signed out or holds a setup, and for each token file:
its age, its days left, and a `chmod 600` when it is open to others.
