wire: machine.add
params: MachineParams
script: guarded

Add a machine to the list, as `shed machine add` does: the server writes its line in the config file and starts holding its link. The same name and target again is the same machine; another target or `ssh_config` under a taken name replaces its line and links it again. `ssh_config` is a file given to `ssh -F` for every connection to the machine; one that is not an absolute path to a file only the server's user may write is refused. `machine.ls` shows the caller as `by`.
