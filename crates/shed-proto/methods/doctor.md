wire: doctor
params: DoctorParams
result: Vec<DoctorCheck>
on: machine
script: read

The checks `shed doctor` prints, from the same code, each `check` (`job`, `loaded`, `socket`, `version`, `update`, `log`, `memory`, `provider`, `account`, `token`, `secrets`, `flows`), its `status` (`ok`, `warn` or `fail`) and its `detail`, with the fix when it is not `ok`. Read only; it names files and accounts, never a secret's or token's value. `machine` asks that machine, over its held link.
