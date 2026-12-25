wire: account.status
params: AccountName
result: Account
on: machine
script: guarded

Run the record's status command and usage probe for the account now, and keep what they say.
With `file_at` (a login's, once it ended) it fails with `ACCOUNT_SIGNED_OUT` when that login wrote only the credentials file and the keychain item still differs, with the command that writes both.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
