wire: slot.take
params: Slot
result: Taken
script: refused

Joins this machine's line of heavy commands and answers once admitted: while fewer than `max` run, and fewer than its kind's limit run of its kind; a ticket held back by its kind does not hold back the ones behind it.
Once `wait_s` seconds pass first it answers `admitted: false` and leaves the line.
The slot is this connection's: it ends with `slot.free` or when the connection closes, however the holder ended. A second `slot.take` on the connection gives up its first slot.
