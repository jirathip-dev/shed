wire: machine.ls
result: Vec<MachineInfo>
script: read

Every machine in the list, and those removed in the last 24 h: its target and its own `ssh_config` if it has one, its place in the machine flow (`added`, `up`, `offline`, `draining`, `key_changed`, `removed`; since when, by which row), `by`, who last added or removed it (a caller's name, or `file` for a hand edit of the config file), and its held link's `flow`, `last_up`, `error` and, once up, the shed there (`hello`), `os`, `arch`, `home` and `proxy`.
The server is the list's one writer: `machine.add` and `machine.rm` write the config file, and the file and the held links are compared each minute, and at once when the file's modified time moves, so a hand edit is seen and logged `by: file`.
