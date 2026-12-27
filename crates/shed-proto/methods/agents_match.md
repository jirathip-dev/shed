wire: agents.match
params: MatchParams
result: Matched
on: machine
script: read

Apply agent `id`'s limit and auth rules to `text` (a pane's screen, a reply): the first line that says a usage limit was hit with its reset time, and the first that says the login expired, wherever they are in it. An ACP lane is stricter with a reply: there a limit counts only at the start of the last line.
An agent with no record matches nothing.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
