wire: machine.add
params: MachineParams
script: guarded

Add a machine to the list, as `shed machine add` does: the server writes its line in the config file and starts holding its link. The same name and target again is the same machine; another target under a taken name replaces its line and links it again. `machine.ls` shows the caller as `by`.
