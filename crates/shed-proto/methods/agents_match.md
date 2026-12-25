wire: agents.match
params: MatchParams
result: Matched
on: machine
script: read

Apply agent `id`'s limit and auth rules to `text` (a pane's screen, a reply): the first line that says a usage limit was hit with its reset time, and the first that says the login expired, as an ACP lane would read them in a reply.
An agent with no record matches nothing.
`machine` runs it on that machine against its own accounts and records, over its held link; the result is that machine's.
