- A terminal's state now has one owner, the event log: each change is appended once, and `ls`, the terminal flow and
  the state file are folds of it. The state file (version 2) keeps the log's `seq`, so events count on past it after a
  restart and a client that reconnects with an old `since` gets a `reset`, not silence. Version 1 files are read once (#858).
