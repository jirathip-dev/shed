wire: kill
params: Target
result: TerminalInfo
on: name
script: guarded

End the terminal's whole process tree (SIGTERM, then SIGKILL); returns the exited terminal.
