wire: machine.rm
params: Target
script: guarded

Remove a machine from the list, as `shed machine rm` does: the server drops its line from the config file and its held link, and `machine.ls` shows it `removed`, with the caller as `by`, for 24 h. Removing one that is not there is a no-op.
