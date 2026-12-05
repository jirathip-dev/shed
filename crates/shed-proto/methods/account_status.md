wire: account.status
params: AccountName
result: Account
on: machine
script: guarded

Run the record's status command and usage probe for the account now, and keep what they say.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
