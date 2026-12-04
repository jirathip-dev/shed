# Reading the status and the usage

A record without `[status_read]`, or whose status output is not a JSON object, reads its status
by exit code: 0 is signed in, and the output (stdout, else stderr) on one line is the status. A record without `[usage]` has no usage reading.

`Provider::read_status` takes the status command's exit, stdout and stderr and gives whether the account is
signed in, the line to show and who it is. `Provider::read_usage` takes the probe's stdout and gives each
window's percentage used and reset time, or nothing when no window line is found.

Reset times are read by `when`, always as UTC (the probe runs with `TZ=UTC`), in four forms:

- unix seconds: `1763300000`;
- a time of day, the next one: `3pm`, `3:30pm`;
- a date and time, the nearest one: `Nov 16 at 2am`;
- a delay: `in 2h 5m`.

A trailing `(UTC)` is allowed; another zone, or any other form, gives no reset time.
