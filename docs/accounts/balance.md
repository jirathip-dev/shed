# Balance

A provider record may have a `[balance]` table: the API's `url`, the `auth` header (`{token}` stands for the
key), the keys and indexes down to the answer's `currency` and `total` (a finite number, or a string of one), and
`fresh`, the seconds a reading stands. shed's built-in `deepseek` record has one:

```toml
id = "deepseek"
agent = "deepseek"
token_var = "DEEPSEEK_API_KEY"
[balance]
url = "https://api.deepseek.com/user/balance"
auth = "Authorization: Bearer {token}"
currency = ["balance_infos", 0, "currency"]
total = ["balance_infos", 0, "total_balance"]
fresh = 600
```

A record with no `config_dir_var` has accounts that are only a key: `shed account add deepseek work --token-file
<file>` (0600) saves the key, makes no folder and no `default`, has no login, and the account is `ready` while it
holds a key. The probe runs with the status check, and `account.ls` reads a stale one again in the background: one
`curl` whose config, the auth header with the key in it, goes over its stdin, so the key is in no argument, output or
log. The reading is the account's `balance` (`currency`, `total`, `read_at`) and shows in `shed account ls`'s `USAGE`
column. A probe that does not answer keeps the last balance and `checked_at`. A 401 marks the key `rejected`, and the
probe sends it no more until a new key is saved. What a low balance means (`warn_below`, an alert) is the caller's.
