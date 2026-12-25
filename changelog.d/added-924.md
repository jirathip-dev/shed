- A cloud lane can build a project whose `Cargo.lock` needs other git repos of this host: the commits it needs go to the
  VM with the code, and Cargo finds them at their usual address. List the repos in `[cloud] shared_repos`. A run that
  needs one that is not listed is refused, with its path, before a VM starts, also when it may fall back to the host
  (#924).
