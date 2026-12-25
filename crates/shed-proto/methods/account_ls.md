wire: account.ls
params: AccountsParams
result: Vec<Account>
on: machine
script: guarded

The accounts, per provider `default` first, then in the order `auto` picks: what shed last read of each, its token's dates (never the token), the setup files its folder holds and the terminals on it. A reading older than the record's `usage.fresh` (without a usage or balance probe, or signed out and not drifted: half an hour) is read again in the background, as the server does by itself every minute. A session's login error sets `retry_at` too. While its keychain item and credentials file differ (`drift` is `drifted`), `flow.state` says whether it needs a login.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
