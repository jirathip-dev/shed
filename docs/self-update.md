# Self-update (#161, #638)

shed keeps itself on the newest signed `v<semver>` release of its channel, never a branch head. Nothing else
installs, upgrades or restarts it: cooee and an orchestrator only check that the running build is compatible. The one other
install path is the manual first install of a release in [releases/install.md](releases/install.md), followed once
by `shed install`.

## Settings

shed's config file (`config.toml`: `~/Library/Application Support/shed/` on macOS, `~/.config/shed/` on Linux)
holds the channel:

```toml
[update]
source = "file:///path/to/forge/releases"  # a GitHub or GitLab feed, http(s) or file://; default https://github.com/jirathip-dev/shed/releases
enabled = true                             # false: every pass is a no-op that says so, and shed install writes no update job
pin = "1.2.3"                              # the channel's newest version; a pass never goes past it
```

A source `https://github.com/<owner>/<repo>/releases` is a GitHub release feed (the default,
`https://github.com/jirathip-dev/shed/releases`): shed lists the tags from the releases API
(`https://api.github.com/repos/<owner>/<repo>/releases`) and fetches each file from `<source>/download/<tag>/<file>`,
which the API's limit does not count. Drafts and prereleases are skipped. No token is sent, so GitHub allows 60 API
requests an hour for each address, shared by every host behind it. The list is newest first and releases are cut from
main in version order, so a pass reads pages of 100 only until one names a release at or under `pin`: one request as
a rule. Past the limit the pass is `unreachable` with `rate limited (HTTP 403)`, and a later pass asks again.

A source ending in `/-/releases` is a GitLab release feed: shed lists the tags from the releases API
(`<host>/api/v4/projects/<url-encoded path>/releases`) and fetches each file from
`<source>/<tag>/downloads/<file>`. No token is sent, so a private project answers 404.

Any other source is a folder: a release is `<source>/v<x.y.z>/` holding the binaries, `SHA256SUMS` and
`SHA256SUMS.sig`; a `file://` source lists its folder, and an http(s) one must answer `<source>/` with a page
naming its `v<x.y.z>` releases. `$SHED_UPDATE_RELEASES` overrides `source`, and `$SHED_UPDATE_SIGNERS` names an
allowed-signers file in place of the release key built into the binary (the tests use both, with a `file://` folder
and a throwaway key).

## The job

`shed install` writes and starts two user jobs through farrier-service ([service.md](service.md)):

| | serve | self-update, every 5 minutes |
|---|---|---|
| macOS | `dev.shed.serve` | `dev.shed.update` (`StartInterval` 300), log `~/Library/Logs/dev.shed.update.log` |
| Linux | `dev.shed.serve.service` | `dev.shed.update.timer` running `dev.shed.update.service` (oneshot), log `journalctl --user -u dev.shed.update` |

## One pass

`shed self-update`:

1. With `<state dir>/update/paused` present, it says `paused since <unix time>` and exits 0. With
   `enabled = false` it says `off: [update] enabled = false in <config>` and exits 0.
2. It lists the source's `v<x.y.z>` releases and takes the newest one at or under `pin` that is newer than this
   binary's version; `build-<sha7>` and `build-staging-<sha7>` builds are never picked. A source that does not
   answer is one line, `shed: update source <url>: <reason>`, naming the exact URL tried, and exit 1.
3. No newer release: up to date (`up to date on <version> (<sha7>)`, `, pinned to <pin>` when pinned), or, when
   serve still runs the build before, it asks serve to hand over.
4. Its `shed-client` version not on crates.io yet (the sparse index `https://index.crates.io/sh/ed/shed-client`,
   `$SHED_UPDATE_CRATES` in its place for the tests): it holds (`held: crates not published: …`) and changes
   nothing, so no client is left on a protocol it cannot be rebuilt past. No `SHA256SUMS` on that release yet: it
   waits (`waiting for v<x.y.z>`) and changes nothing.
5. It stages the release through [installs](hosts/installs.md): `SHA256SUMS` must verify against
   `SHA256SUMS.sig` with `ssh-keygen -Y verify` and the public key compiled in from `release/allowed_signers`
   (namespace `shed-release`), then `shed-<arch>-<os>` goes to `<binary>.new`, its sha256 checked against
   `SHA256SUMS` and `<binary>.new --version` naming `<x.y.z>`. A missing or bad signature, a checksum mismatch or a
   wrong version removes the download and exits 1 (`rejected`, naming the check: `signature`, `checksum`,
   `version`); nothing is swapped.
6. It asks serve `handover.check` on `<binary>.new`. A refusal (an older serve, a busy one, an ACP session
   the new build cannot serve, a client that said hello in the last day on a protocol under the new build's oldest,
   named with its build) is `deferred`: nothing is swapped, `<binary>.new` stays staged and the next
   pass asks again without fetching it.
7. It keeps the live binary as `<binary>.prev` (a hard link, for a manual rollback) and renames
   `<binary>.new` over the binary, so a running binary is never written over.
8. It asks serve to `handover` to the new build: the same process replaces itself, every terminal and ACP
   session keeps running with its screen ([protocol.md](protocol.md)), and clients see their connection close.
   A serve too busy to drain is `pending`, and the next pass, now running the new binary, asks again.

Each pass, an unreachable one included, writes `<state dir>/update/status.json` (`at`, `current`, `ok`, `why`) and prints its line only when
it differs from the last one (or on a terminal), so the job's log holds changes only. One pass runs at a time
(`<state dir>/update/lock`).

```console
$ shed self-update --dry-run
current  e55a367, serve e55a367
source   https://github.com/jirathip-dev/shed/releases
target   v0.2.0
would    fetch shed-aarch64-apple-darwin, verify, check, swap, hand over
$ shed self-update --force      # by hand only: past a crates or client hold
$ shed self-update --pause
$ shed self-update --resume
```

`--dry-run` (`dry_run`) and `--force` are one pass's flags and neither goes with `--pause` or `--resume`; the
command reads its paths from its `cx` (crates/shed-commands/src/cmd/self_update.rs).

`shed doctor`'s `update` row shows the last pass (a `held` one with its reason) and the source, says `off` when `enabled = false`, and fails on
a `rejected`, `deferred` or `unreachable` one with its reason (an unreachable one names the URL and the error,
for example a 404 or GitHub's rate limit).
A serve from before the handover cannot take over: run `shed install` once, which restarts it cold.

## Clients

`shed wait` and `shed events` reconnect when a handover closes their connection: `wait` asks again with the
time it has left, `events` with `since` set to the last event it printed. `attach` and `watch` end and are
started again.
