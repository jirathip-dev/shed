wire: ls
params: LsParams
result: Vec<TerminalInfo>
script: read

List terminals, by name; `labels` keeps those that carry every given label, `parent` the children of that terminal.
