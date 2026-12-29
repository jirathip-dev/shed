- Uncommitted work of a cloud lane is no longer lost when its VM is deleted. shed freezes the agent, then saves changed, new
  and deleted files, without ignored ones, in a commit of its own at `refs/shed-cloud/<commit>`, never on the branch, and
  the lane's last note names it: `uncommitted changes are kept at <ref>`. A staged version that the working files lack is
  its second parent, as in a git stash. Files are saved as they are, whatever a clean filter or `core.fileMode` makes of
  them. If the save fails, or an agent cannot be frozen, or a file, the ignore rules or the index cannot be read, the VM
  stays up and shed tries again until `ttl_mins`; then it keeps what it can, and the note says what is lost, and why (#976).
