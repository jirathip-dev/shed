- A machine can have its own SSH settings: `shed machine add NAME TARGET --ssh-config FILE` (`ssh_config` of
  `machine.add`) reaches it with `ssh -F FILE` in place of your `~/.ssh/config`, for the held link, `--on` and the account
  proxy's tunnel. `shed machine ls` shows it. The file must be yours, and no one else may write to it (#913).
