- `kill`, `rm`, `get` and `ls` say as data how a cloud lane ended, in `cloud.ended`: the VM's last `commit`, whether the
  local `branch` is `at` it, `past` it or `lacks` it, the ref it is `kept` at, whether uncommitted changes were lost
  (`unsaved_lost`), and the `machine` with whether it is confirmed `deleted`. A field shed could not find out is absent, so
  an error while closing never looks like a clean end. The note for people stays as it was (#982).
