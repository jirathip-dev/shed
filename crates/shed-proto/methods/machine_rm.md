wire: machine.rm
params: Target
script: guarded

Remove a machine from the config file, as `shed machine rm` does, and drop its held link; removing one that is not there is a no-op.
