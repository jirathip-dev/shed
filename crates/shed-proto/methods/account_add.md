wire: account.add
params: AccountAdd
result: Account
on: machine
script: guarded

Make an account: an empty config folder of mode 0700 under `accounts/<provider>/<name>`, or with `folder` a link to that existing folder, adopted in place; a folder holding one of the record's `setup_files` is refused (`ACCOUNT_SETUP`).
`token_file`, a file of mode 0600 on this host, is copied in as the account's setup token. The same call twice is one account.
`machine` runs it on that machine against its own accounts and records, over its held link; `folder` and `token_file` are paths there and the result is that machine's.
