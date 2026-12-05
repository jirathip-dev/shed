wire: sessions.ls
params: SessionsLsParams
result: Vec<SessionRecord>
script: read

The sessions shed ran and still keeps (see Session records), newest first, as `shed agents sessions --json` prints them; `agent`, `labels` (every one) and `source` filter them.
A record written before labels and source were kept has neither.
