wire: account.set
params: AccountSet
result: Account
on: machine
script: guarded

Set a named account's end date (`ends`, `YYYY-MM-DD` in UTC; without it the date is cleared). From the day before it, `auto` picks the account no more (lanes already on it stay), `account.ls` shows it `ending`, then `ended`, and the server warns once per account and date on its log. A sign-in from then on (a login, or a newly saved token) clears the date; a later date moves it and warns again when that one nears.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
