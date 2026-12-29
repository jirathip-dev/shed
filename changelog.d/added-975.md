- A repo's owner can prepare each new cloud VM before its agent starts. `[[cloud.setup]]` in `config.toml` names a `repo`, a
  `script` of this host and a `timeout_secs` (600 unless set). The script runs after the check for logins, which runs again
  after it, and before the code is sent. A script that lies in the repo or one of its checkouts is refused. If it fails,
  takes too long or leaves a login, the VM is deleted, and the run falls back to the host or ends with the script's last
  lines. Meanwhile `ls` and `get` show the lane as `starting` with the note `preparing its cloud machine`. A cloud run now
  holds its name and id from its start: until it has its VM, a run on the host cannot take them (#975).
