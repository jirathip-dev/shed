- A cloud lane's commits go only to the branch it was started from. While another branch is checked out, or a merge,
  cherry-pick or revert is not concluded, they are kept at `refs/shed-cloud/<commit>` and the message says why; the next
  sync after that lands them. A switch made while the sync writes its files counts too, and git refuses a merge or commit
  started in that moment, so nothing it stages is lost. A sync, also one that is taken back, leaves a local file git ignores
  as it is. Before, they landed on the branch that was checked out. A VM that made no commit now syncs and closes also
  after the commit it started from was amended or rebased. Before, it stayed up until `ttl_mins` and its lane said its
  work was lost (#934).
- A cloud lane on a macOS host no longer sometimes hangs while it starts. Two programs that shed started at the same moment
  could hand each other their pipes, and shed then waited for the end of an output that the lane's own tunnel held open.
  shed now starts one program at a time (#934).
