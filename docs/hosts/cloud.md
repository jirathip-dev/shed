# Cloud lanes: throwaway VMs with zero credentials on the machine

`shed run --acp <agent> --cloud` runs an ACP agent inside a throwaway Linux cloud VM while keeping the same
`ls`, `read`, `send`, `approve`, `cancel`, `kill`, `rm`, `watch`, and `events` UX as a local lane.

## Security model (zero credentials on the VM)

- VMs are created with clean environments and pre-checked before any code is sent so no host logins
  (`gh`, provider CLIs, `~/.ssh/id_*`, or provider credential files) exist on the VM.
- No real OAuth access token, refresh token, or API key ever touches the VM. Instead, `shed serve` mints a
  per-run ephemeral `shk-...` proxy key bound to the run id, gives the VM a reverse tunnel to the host's
  `proxy.sock`, and translates/signs upstream requests locally using the host's existing interactive OAuth logins
  (or `--token` setup tokens) with automatic local refresh and `account = auto` rotation. A login in the macOS
  keychain is read but never refreshed ([why](../accounts/token-proxy.md)): for a lane that outlives it, save a
  setup token.
- The proxy key goes to the VM over the agent's input, never as an argument, so no process list on the host shows it.
- The host's and the project's MCP servers are not started for a cloud lane, and a run with `--cloud` that names
  `--mcp` or `--tools` is refused: they need this host's programs and keys. A lane that falls back to the host gets
  its MCP servers as any local lane does. `--env` sets variables of shed's side only; they do not reach the VM. The
  one thing of the host's side that does is the variable of a `--model` pick ([below](#the-agent-on-the-vm)).
- Set up for Claude (`ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN`) and Codex (a `config.toml`
  whose model provider and `chatgpt_base_url` are the proxy, a synthetic local `/oauth/token` refresh and a
  placeholder `auth.json`; the key reaches the model, usage and workspace policy calls only, so plugins and
  connectors do not load on the VM).
- Antigravity does not work in the cloud yet (#915). Its lane starts (ACP gateway `authenticate`, Cloud Code REST/SSE
  translation), but Google answers every model call with HTTP 429, also when the same account and model work on the host.

## Configuration (`[cloud]` in `config.toml`)

Cloud lanes are **off by default**. While `[cloud]` is off or omitted no VM is started. Turning it off does not
strand the VMs that are up: `kill`, `rm` and the sweep still end them.

```toml
[cloud]
enabled = true
provider = "boat"
size = "default"
ttl_mins = 120
max_machines = 2
fallback_local = true
host_name = "my-host"
shared_repos = ["/path/to/engine.git"]
```

- `max_machines`: maximum concurrently active VMs across all lanes (enforced by the record-before-create
  JSON ledger `cloud/machines.json` beside `state.json`). A VM the provider refused to create frees its slot at once;
  after an unclear answer, such as a timeout, the slot is held for up to 20 minutes, until no VM can still appear.
- `ttl_mins`: hard lifetime limit. Every minute `shed serve` sweeps the ledger: it ends the VMs no live lane holds
  and those past their limit, and marks a VM gone only once the provider confirms `not_found`. The provider is given
  15 minutes more, so shed makes the last copy before the provider deletes the VM; that later deadline counts only
  when `shed serve` is not running. A lane still on a VM that reached its limit is ended with it, and says so.
- `host_name`: optional host display name reported when a cloud lane falls back to running locally.
- `bin`: path of the provider's CLI. Unset, it is `$SHED_CLOUD_BIN`, else the `provider` name found on `PATH`.
- `api_key`: the provider's API key, handed to that CLI in its environment and never sent to the VM. Unset, it is
  `$SHED_CLOUD_API_KEY`; with neither, the CLI uses its own login on the host.
- `[[cloud.setup]]`: a script that prepares each new VM of a repo ([below](#preparing-the-vm-with-your-own-script)).
- `shared_repos`: the git repositories of this host that a VM may get copies of, as absolute paths on this host. Empty by
  default ([below](#dependencies-from-other-repos-of-this-host)).

## Preparing the VM with your own script

A new VM is a plain machine. If a repo's tests need more, such as a tool or a system setting, name a script of this host
for that repo. A repo without an entry gets no script.

```toml
[[cloud.setup]]
repo = "/path/to/repo.git"
script = "/path/to/setup.sh"
timeout_secs = 600
```

- `repo` is a git repository on this host. Lanes in any worktree of it count, and so do `scratch` lanes started in one. A
  clone is another repository. Give each repo one entry.
- `script` is copied to the VM and runs there as the VM's user, in the home folder, with no input. Start it with a `#!`
  line; without one bash runs it. The agent finds a tool that a login shell has on its `PATH`, for example in
  `/usr/local/bin`.
- `timeout_secs` is 600 unless set. It must be less than `ttl_mins`, because setup counts towards the VM's lifetime.
- The script runs once for each VM, after the check for logins and before the code is sent. The check runs again after it.
- It gets no login, key or variable of the host. Its text is on the VM, so do not write a secret in it.
- The script must be outside the repo: a lane can change what is in there. shed refuses a path that leads through the repo
  or one of its checkouts, also by a symbolic link, and a script with a second hard link anywhere. It reads the script when it checks it, before a VM is started, and
  sends that text: a later change of the file counts from the next run on.
- A wrong entry, such as a missing script, refuses the run before a VM is started, and the run does not fall back to the
  host. The same goes for a repo that git cannot read, because shed then cannot tell which script it needs.
- If the script exits with an error, takes too long or leaves a login, the VM is deleted. The run then falls back to the
  host or ends with the script's last lines as its reason, like any VM that did not start.
- While the script runs, `ls` and `get` show the lane as `starting` with the note `preparing its cloud machine`; the table
  of `ls` has the note in place of the command. The lane cannot be read, sent to or killed until it has started. With
  `--replace` that holds for its name: the exited terminal answers again only if the new lane does not start.
- A cloud run holds its name and `--id` from its start, with or without a script. Until it has its VM or has failed, any
  other run with that name, and a run on the host with that id, is refused. A cloud retry with that id waits for it.

This script hides the processes of other users, for tests that read every process:

```sh
#!/bin/sh
set -eu
sudo mount -o remount,hidepid=2 /proc
```

shed's copies and deletion need no process of another user; the tunnel does only to [free its port](#the-tunnel), with `sudo`. With `hidepid=2` shed cannot see what the agent started
with `sudo` either, so [the last save](#uncommitted-work) does not freeze it.

## The tunnel

The lane opens a loopback port on the host that reaches `proxy.sock`, and the provider's CLI forwards the same port
number on the VM to it (`boat forward --reverse`). Each lane has a port of its own. The number is the same at both ends
because Boat 1.0.180 reads `--local` and `--remote` the other way round than its help says. The agent starts only after a request made on the VM got the proxy's own answer, not that of another server there;
if none does within 90 s the lane ends with the CLI's last line as its reason. While the lane lives, shed keeps
the tunnel working:

- Every 30 s shed makes the same request on the VM. Two in a row without an answer, or the end of the CLI, is a break. A hung
  tunnel shows within about a minute.
- shed ends the broken tunnel with all its processes, ends its old end on the VM if that still listens on the port, and
  opens it again on the same port, so the agent's settings stay right. With each answer shed notes which process on the
  VM takes the connections to `127.0.0.1` on that port and when it started, if that was the same before the request and
  after the answer, and ends only that one. A listener on
  another address, such as `[::1]`, is not the tunnel's. If more than one process could have answered, also when they
  share one listener, shed notes none and ends none. To see it the VM needs `ss` or `lsof`, and `sudo` without a password
  where the listener is not the agent user's. shed never ends another listener, the agent, what the agent started, or a
  process they run under. If such a process holds the port, the tunnel stays broken. So it does if a tunnel ended before
  its first answer and its old end stays.
- While it is broken, the report's note of a working lane says so, and silence does not count as `no response`. A turn that ends
  because of the break is not over: once the tunnel is back, shed tells the agent to go on, once for each break, in the same
  turn. The `reply` then has only the text since. Such an end is an error, or a reply whose last line is an error, that tells of
  a failed connection and names no destination but `127.0.0.1`, or `localhost`, on the tunnel's port; `[::1]` is another
  one. Any other error or answer ends the turn as before. What the ended prompt still asked, a form or an approval, is closed, also if it came after the error.
- If the agent tells of a failed connection and shed knows of no break, the turn waits while shed looks at the tunnel,
  for up to about 3 minutes if the VM is slow to answer. `cancel` works meanwhile, and a new prompt waits until the turn
  ended or went on. If the tunnel works, or shed cannot find out, the turn ends as the agent said.
- If the VM cannot be asked at all, for example when this host is offline, shed leaves the tunnel alone until it can ask again.
- After 10 minutes without a working tunnel the lane ends with state `error` and the reason
  `lost the way to the model: …`. So does a lane whose agent's connection ends with an error while the tunnel is broken.
- Each break, return and loss is a [`tunnel` event](../protocol.md) with its time and kind (`ended`, `silent` or `unreachable`),
  also in the session's transcript, without the CLI's own words, which can hold addresses.

## The agent on the VM

`[proxy.vm] cmd` in the agent's [record](../acp/provider-records.md) starts it. A clean VM has Node but no ACP adapter,
so the Claude and Codex records run theirs with `npx -y <package>@<version>`: the first start downloads that pinned
version, which needs the npm registry. To run another version, set `cmd` in a record of your own. Antigravity's record
runs the VM's own `agy acp`.

- The program is looked up on a login shell's `PATH`, where nvm puts Node. If the VM does not have it, the lane ends
  before it opens the tunnel, with a reason that names the program.
- `--model` and `--effort` reach the agent as they do on the host ([session picks](../acp/session-picks.md)): the
  record's `model_env` is set on the VM, arguments follow `cmd`, and the rest is set in the ACP session, again after a
  restart. The adapters of Claude and Codex ignore an effort in their arguments, so with `session_effort = true` in
  `[proxy.vm]` only the session sets it, and one it does not take ends a new lane.
- An effort the record does not list, an effort for an agent that takes none, and a model missing from the list kept for
  the run's account are refused before a VM is started. What only the agent knows, such as a model with no effort levels,
  ends a new lane with the agent's answer as its reason. After a restart it is a line on the lane's terminal, and the
  lane goes on.
- A lane whose model calls (`POST`s; a usage or models `GET` does not count) the provider answers with HTTP 429 three
  times in a row stays `working`, and its report's note says so with the provider's message. The note goes as soon as
  the provider accepts a model call, before its answer has ended.
- Codex's placeholder `auth.json` names no `account_id`. Codex looks for that id in the account's real workspace list
  (`/backend-api/wham/accounts/check`) and refuses the session when a list without it arrives, so a placeholder id let a
  lane start only when the list was late or failed. Without one Codex does not ask, and the proxy adds the real id to
  each call it signs.

## Workspace modes (`--workspace git|scratch`)

- **`git` (default):** bundles the local branch and optional upstream ref into `~/repo` on the VM with zero
  git remotes, pulls verified fast-forward commits back every 5 minutes and on turn end, disables repo hooks
  (`core.hooksPath=/dev/null`), rejects symlink escapes, and never overwrites local work: neither changed files nor
  files git does not track, ignored ones such as `.env` included. The upstream ref (`cloud.upstream` of `run`) keeps
  its full name on the VM (`main`, `origin/main`); a name that is no ref is refused before a VM is started.
  Commits the branch cannot take (the worktree is dirty, a merge, cherry-pick or revert is not concluded, a local file is
  in the way, or its branch moved, also while they were being copied) are fetched all the same and kept in `refs/shed-cloud/<commit>`, and the next sync that succeeds drops the ref.
  A lane's commits go only to the branch it was started from. While another branch is checked out in the worktree, or none
  (a detached `HEAD`, as during a rebase), a sync moves no branch: the commits are kept in the same way, and the message
  names the lane's branch and what is checked out. That holds also for a branch that is switched or moved while a sync
  writes its files: it takes them out again. If a local file git does not track is in the way of a file of the branch you
  switched to, the worktree's files go back to what they were before the sync instead, and the message names the file.
  Meanwhile the sync holds git's own lock on the worktree's index (`index.lock`),
  so a `git merge`, `git commit` or `git add` started in that moment is refused by git and changes nothing: run it again. One
  that came first holds the sync back, and what it staged stays. The next sync after you switch back lands them; if the lane has ended by
  then, run `git merge <ref>` on its branch. A VM started by an older shed has no branch in the ledger, and its commits go
  to whichever branch is checked out. A VM with no commit of its own has nothing to bring back, so its lane syncs and closes also
  after `git commit --amend` or a rebase of the commit it started from.
  Lanes of one worktree move its branch one at a time. When the VM drops a commit that was synced, the branch follows at the VM's next new commit. Changes nobody
  committed on the VM are not synced; they are saved [when the lane ends](#uncommitted-work).
  While commits are kept, the lane's report (`reported.note` in `ls`, `get` and the `state` event) ends with
  `cloud sync: the cloud lane's commits are kept at refs/shed-cloud/<commit>, not on the branch: <why>`, after the note
  it has anyway (`end_turn; cloud sync: …`), in every state and across turns. The state does not change: a finished
  turn is `done`. The sync starts when the turn ends, so the note comes in a second `done` report, once the
  commits are copied. It goes with the next sync that succeeds, the last one when the lane closes included, also
  when that one tells of uncommitted changes. The lane's terminal has the same line, and also says
  when a sync failed for another reason, which the report does not.
  A lane started in a subfolder sends and syncs the whole worktree, and its agent works in the same subfolder of
  `~/repo`; a folder git does not track starts empty there.
- **`scratch`:** creates a clean empty `~/workspace` directory on the VM with no local git sync.

### Uncommitted work

Before shed deletes a `git` lane's VM, it saves what the agent had not committed: changed, new and deleted files, without
those git ignores. They go in a commit of their own on top of the lane's last commit, kept in this repository at
`refs/shed-cloud/<commit>`. The branch never gets it, on the VM or here, and a lane with nothing uncommitted has no such ref.
See it with `git show <ref>`; `git cherry-pick --no-commit <ref>` takes the changes over. shed drops the ref only once a
branch it syncs holds that commit; otherwise delete it with `git update-ref -d <ref>`.

- A file staged in one version and changed or restored after that has two versions to save. Then the commit is a merge,
  shaped as git's own stash: `<ref>` has the working files and its second parent, `<ref>^2`, the staged ones.
  `git stash apply --index <ref>` brings both back, where a cherry-pick of a merge is refused.
- Files are saved as they are on the VM. No clean filter runs, so a Git LFS file is saved whole, not as its pointer, and a
  file whose change a filter drops is saved too. Line ends and encodings that `.gitattributes` sets are stored git's way
  only when a checkout gives back the same bytes. An executable bit counts also with `core.fileMode=false`.
- shed freezes the agent and what it started (`SIGSTOP`) before it copies the last commits, then looks again after each
  copy, and deletes the VM only when a look finds nothing new. If the files still change after five looks, it counts as a
  failed save, and so does an agent that cannot be frozen, or processes that cannot be listed. What the agent started is
  every process with the `SHED_VM` variable, their descendants, and any process that works in `~/repo`. Not found is one that
  dropped the variable, outlived its parent and works in another folder.
- A file or folder that cannot be read, other than an ignored one, is a failed save too. At `ttl_mins` shed keeps what it
  can read, and the note tells what it could not.
- Ignore rules that cannot be read are a failed save as well. shed then leaves out the new files they may cover: those of
  the folder of an unreadable `.gitignore`, or all of them for the rules of the whole repository, also when
  `core.excludesFile` names a file inside it. Changes to files git tracks are still kept.
- If the index is damaged, the working files are saved on their own, and the save counts as failed because the staged
  versions are missing.
- `core.excludesFile` counts as it does for git in `~/repo`, also when an `includeIf` for its folder or branch sets it.
- The save runs no hook of the VM's repository, and its settings, such as `status.showUntrackedFiles` or
  `core.ignoreStat`, hide nothing.
  Neither does a file's `assume-unchanged` or `skip-worktree` flag. Files a sparse checkout leaves out are not taken for deleted.
- shed remembers the refs of a save that failed later on. The note of the try that ends the VM names them too.
- The ledger keeps a deleted VM's record, with its note, for a day after the deletion, however old the VM was.

The lane's last note tells the kinds of ref apart:

| The note has | Meaning |
| --- | --- |
| `commits are kept at refs/shed-cloud/<commit>` | The lane's branch lacks commits of the lane. |
| `uncommitted changes are kept at refs/shed-cloud/<commit>` | Unfinished work. |
| `the branch has all commits of <vm>` | Every commit landed. A try that could not find out does not say so. |
| `an earlier version at refs/shed-cloud/<commit>` | The files changed while they were copied; this is what was there before. |
| `had uncommitted changes, which are lost: <why>` | The save failed and the VM is gone. |
| `may have had uncommitted changes, which are lost: <why>` | The VM is gone and shed could not look whether it had any. |
| `what that ref lacks is lost: <why>` | The ref named before it is saved, but something was not read, or a later look or copy failed. |
| `stays up until its TTL, its uncommitted changes could not be kept: <why>` | The save failed; the sweep tries again. |

A git repository the agent made inside the worktree is saved as its commit id only, not its files.

## Dependencies from other repos of this host

A Cargo project can depend on another git repo of this host, such as
`engine = { git = "ssh://my-host/path/to/engine.git", rev = "…" }`. The VM has no way to log in to the host, so a
`git` lane sends copies of such repos with the project's code:

- shed reads every committed `Cargo.lock` of the worktree, which also names what the dependencies bring in. A `ssh://`
  or `file://` address counts as this host's when its path is a git repository here.
- A copy holds the commits the lock files need and their history, no other branch. It is only read from the host's repo.
- Sending code is your choice: a needed repo that `shared_repos` does not list, or that lacks a needed commit, refuses
  the run before a VM is started. The error names it. Such a run does not fall back to the host either.
- On the VM the copies are in `~/.shed-repos`. `url.<copy>.insteadOf` in `~/.gitconfig` points the original addresses
  at them, and the agent runs with `CARGO_NET_GIT_FETCH_WITH_CLI=true`, so Cargo fetches with git. The project's files
  do not change, and no key or login goes to the VM.

Not covered: a project with no committed `Cargo.lock`, `http://` addresses, `ssh://` addresses with a path from the home
folder (`/~/`), git submodules, other package managers, and moving a dependency to a commit that was not sent. Commits
the agent makes in a copy do not come back.

## Lane location metadata, lifecycle, and fallback

- Cloud-requested lanes report `cloud.place` (`"cloud"` or `"host"`) and display `cloud.name` in `TerminalInfo`
  (`run`, `ls`, `get`), keeping provider-specific machine IDs strictly inside the compute provider adapter.
- `cloud.key_id` is the id of the lane's proxy key, as `shed proxy keys` lists it. It is set only while `place` is
  `"cloud"`; the key is ended with the VM, and the id is never the key itself.
- A run is checked in full (its options, name, parent, tools and account) before a VM is started for it. A run
  refused after that ends its VM and its key.
- A run repeated with the same `id` while its VM starts waits for that start and answers the same lane. The start goes
  on when the caller leaves. If another lane took the `id` meanwhile, the VM is ended.
- The VM stays alive for the lifetime of the lane (multi-turn sessions remain warm without hibernation). When the
  lane exits, is killed (`shed kill`) or is removed (`shed rm`), its commits come back first and then the VM is
  deleted. What did not reach the branch is the lane's last report, also when the sweep ended the VM: the kept ref,
  the ref of its [uncommitted changes](#uncommitted-work), or that the VM vanished and since which commit. If the commits
  or the uncommitted changes cannot be copied at all, the VM stays up and the sweep tries again until `ttl_mins`.
- `cloud.ended` says the same [as data](#how-a-lane-ended-as-data).
- Moving a lane to another account (`shed account use`, or `account = auto` at a limit) changes only whose token
  the proxy signs with: the agent and the VM go on. A setting that needs a restart starts the agent again on the same
  VM and session.
- If a VM fails to start and fallback is enabled (`[cloud] fallback_local = true` or `--fallback-local`),
  the lane falls back cleanly to running locally on the host and updates its location to `place = "host"`
  with the host display `name`. Pass `--no-fallback-local` to refuse fallback.

## How a lane ended, as data

`reported.note` is a sentence for people. A program reads `cloud.ended`, which `kill`, `rm`, `get` and `ls` (`--json`) answer
for a lane that was on a VM and has ended:

| Field | Meaning |
| --- | --- |
| `machine` | The VM's name. |
| `deleted` | Whether the VM is confirmed deleted. While it is `false`, the other fields may still change. |
| `commit` | The VM's last commit. |
| `branch` | Where that commit is, seen from the lane's own branch when the VM was closed: `at`, `past` or `lacks` (below). |
| `kept` | The ref that keeps the commit, `refs/shed-cloud/<commit>`, if the branch is not at it and there is one. |
| `unsaved_lost` | Whether uncommitted changes were lost. `false` also when they were [saved in a ref](#uncommitted-work). `true` only when shed saw changes and has no copy; absent when a look or the listing of processes failed. |

**A field that is absent is unknown, never fine.** After an error in `config.toml` or the ledger, for example, only
`machine` and `deleted: false` are there. A `scratch` lane has only these two as well, since nothing of it is synced.

- `at`: the branch is at exactly that commit. The lane's work is all there when `unsaved_lost` is `false` too.
- `past`: the branch has the commit in its history but is at another one. Either the agent took back commits that a sync had
  brought, or the branch got commits of someone else. The lane's result is `commit`, not the branch. It has no `kept` ref,
  as the branch holds it.
- `lacks`: the branch does not have the commit. The result is at `kept`; without `kept` it did not come back. The one
  exception is a VM that made no commit, after the commit it started from was amended or rebased here: `commit` is then
  that start commit or an older one, and nothing is missing.

The branch is the one the lane was started from, also while another is checked out. If it was deleted, `branch` is absent,
and also when git could not compare the two or an older shed started the lane without noting its branch. In a shallow
clone it is absent when the commit could be in the part of the branch's history that is not there.

`kill` answers for the lane it ended, also when `run --replace` gave its name to another one while the VM was closing.

A VM that vanished has no `commit`: what it did after the last sync is not known. If the VM could not be closed, the sweep
tries again, and `get` and `ls` show the result once the VM is gone. After that `cloud.ended` stays as it is, also when the
branch moves on or a later sync drops the ref.
