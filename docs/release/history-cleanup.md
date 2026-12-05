# History cleanup before the GitLab mirror goes public (#639)

shed's history goes public on the GitLab mirror (`gitlab.com/guyjrt/shed`) only once it carries no leak. This page is
the leak list and the plan; nothing in it has been run against the forge or the mirror. Every rewrite, force-push,
mirror replacement, re-tag and the public flip are **Owner steps** at the end.

## How the list was made

Scanned on 2026-12-05, forge `staging` at `0abbe46`, forge `main` and GitLab `main` at `a38e161`, GitLab `staging` at
`99c370e`.

- `drover hygiene scan shed` and `drover hygiene check shed --base <root>` (both roots, `6c436af` and the notes root
  `5983b53`) print `jirathip-dev/shed is private: nothing to check` and exit 0: drover skips a private repo, so they
  cannot be the evidence until the repo is public.
- So every ref of both remotes was fetched into one scratch bare repo (forge: 18 heads, 109 tags, 242 `refs/pull/*`,
  `refs/notes/why`; GitLab: 2 heads, 108 tags; 1099 commits, 14604 objects) and every commit message and text blob was
  run through a line-by-line copy of drover's `PUBLIC_LEAK` rule (the hygiene module in drover's core crate, `Check::find`):
  home paths (`/Users/<x>`, `/home/<x>` except the `/home/user` placeholder), drover's state and orchestrator folders,
  session ids (a UUID that names a file in a session folder or sits in drover's event log, and is not already on
  staging), fleet host names in host context, and the fleet's 8 `private_names` (a whole word, any case).
- Issue, comment and PR text: the fleet's local tracker (32 issues, 21 comments, 27 PRs, from #600 on) through the same
  rule. The issues and PRs from before #600 live on the private GitHub repo, which the lane cannot read (no `gh`) and
  the mirror does not carry; their PR titles and bodies that reached git as merge commit messages were scanned.

## Leak list

| # | pattern | where (newest line) | first commit | refs carrying it |
|---|---|---|---|---|
| 1 | `home-path` (a placeholder home folder other than `/home/user`, in the fake provider record's `source`) | `crates/shed-proto/tests/protocol_doc/acp.rs:271` and its generated copy `docs/protocol.md:141` on forge `staging`; `acp.rs:242`, `protocol.md:105` on `main`; `acp.rs:278`, `protocol.md:132` on GitLab `staging` | `88af179` / `73af884` (#129, #142, 2026-11-17); 73 commits change `acp.rs` and 203 change `protocol.md` with it in | every head on the forge (18) and GitLab (2), all 109 tags on the forge and all 108 on GitLab, 178 of the 242 `refs/pull/*` |
| 1a | the same, moved | the agents.rs example under protocol_doc on forge issue-621, line 49 | `b2e1b03` (#621) | forge `issue-621` only |
| 2 | `home-path` (the owner's own home folder: absolute worktree and build-folder paths in a gatekeeper baseline) | lines 1-3 of the rust-complexity baseline file in the gatekeeper baseline folder | `dfae228` (#413, 2026-11-28); the next commit, `7eedbd4`, deleted the file | forge `refs/pull/414/head` only: on no branch, tag or GitLab ref |
| 3 | `session-path` (drover's state folder, in a Python snippet that opens its `state.db`) | `docs/decisions/seed-session-count.md:170` | `a923978` (#609, 2026-12-04) | forge `staging`, `issue-618`, `issue-619`, `issue-621`, `issue-622`, `issue-625`, `issue-626`, `wip/shed-impl-484-*`, tag `build-staging-c75cca1` (forge only); not on GitLab yet |

Commit `16713b3` (#610), the one the mirror refused (`home-path at commit 16713b3: nothing pushed`), is leak 1: it
rewrites both `acp.rs` (the line is `:284` there) and `docs/protocol.md` (`:141`), and the mirror checks every file a
pushed commit touches. Older commits with the same line reached GitLab before that check existed. Leak 3 would block
the same push next.

No hits, said plainly:

- `private-name #1` … `#8`: none, in any blob, commit message, issue, comment or PR text, on any ref.
- `host`: none (the fleet's host names never appear in host context: `@`, `ssh `, `--host`, `hosts.`, `<name>:`,
  `<name>.<x>`).
- `session-id`: none. The 132 distinct UUIDs in the history and messages name no file in the session folders and none
  is in drover's databases.
- Commit messages: none of any pattern. Author and committer addresses are GitHub `noreply` and `@localhost` ones.
- Notes (`refs/notes/why`, 152 notes): none; the ref is forge-only and the mirror does not push it.

## Replace list

`history-replace.txt`, for `git filter-repo --replace-text`. filter-repo applies the lines in order, so the
worktree-prefix line runs before the generic owner-home line. A character class (`[e]`, `[s]`, `[/]`) keeps each
pattern from matching itself, so this page passes the hygiene check.

```text
regex:/hom[e]/me/==>/home/user/
regex:/User[s]/[^/\s]+/\.local/share/drover/work/shed/[^/\s]+/==>
regex:/User[s]/[^/\s]+/==>/home/user/
regex:\.local/state/drover[/]state\.db==><drover-state>/state.db
```

- Line 1 fixes leak 1 and 1a: `/home/user` is the placeholder `CONTRIBUTING.md` asks for. `docs/protocol.md` is
  generated from the test, and the same line rewrites both, so `just generate` still matches.
- Lines 2 and 3 fix leak 2: worktree paths become repo-relative, any other owner path gets the placeholder.
- Line 4 fixes leak 3.
- No `private-name #N` line: no name hit anywhere. If a later scan finds one, its line is
  `<private-name #N>==><neutral word>`, written by the owner from `[fleet.shed] private_names` (1-based, in that order)
  into a file outside every repo, never here.
- `--replace-message`: not needed, no message hit. No `--path` / `--invert-paths`: every leak is one line in a file
  that should stay.

Dry run (in the lane's scratch folder, on a `--no-local --mirror` clone of the forge with `refs/notes/why` removed;
nothing pushed): `git filter-repo --replace-text history-replace.txt` exits 0 in 3.5 s, and every verify step below
then finds nothing. filter-repo drops the GitHub web-flow signatures on the merge commits, so every commit from `#2`
(`a6790a4`, 2026-11-03) on changes sha: 941 of the forge's commits, including `16713b3` → `9671f4e`, `a923978` →
`6f1b7cb`, `dfae228` → `e92923e`. Only the commits before that keep theirs (root `6c436af` included). filter-repo is
deterministic, so the owner's run maps these commits the same way; its `filter-repo/commit-map` and
`filter-repo/ref-map` are the record.

## Re-tag

Every tag points at a rewritten commit. filter-repo moves each tag in the clone to the new commit; what to do with
each:

- `build-staging-*` (99): **drop**. They are removed after 14 days anyway, and the sha7 in each name would be wrong.
  The forge's releases folder holds one of them, `~/forge/releases/shed/build-staging-c75cca1/`: delete it with its
  tag.
- `build-<sha7>` (6, main builds): **drop**, then run the release pipeline once on the new `main` head, which makes
  `build-<new sha7>` with freshly signed assets. The old binaries print the old sha7 in `shed --version`, and no folder
  for them sits in the forge's releases folder (they were GitHub releases on the private repo, which this does not
  touch).
- `client-v*` (4): **keep the name**, force-push it at the new sha. Clients pin these tags (`docs/releases/client.md`),
  and their `Cargo.lock` records the old commit, so each client refreshes its lock once after the push
  (`cargo update -p shed-client -p shed-secrets` there, and any other shed crate it pins).

Tag map (old → new sha from the dry run's `ref-map`; the owner's run is the record):

| tag | old | new | on | action |
|---|---|---|---|---|
| `build-56ae25a` | `56ae25adcef6` | `34bf5b518149` | forge, gitlab | drop |
| `build-7540e74` | `7540e7455652` | `4a518a8ae63b` | forge, gitlab | drop |
| `build-a38e161` | `a38e1612bafd` | `6b8ce54335ce` | forge, gitlab | drop |
| `build-cc2371d` | `cc2371db4dc9` | `ee2bfe681439` | forge, gitlab | drop |
| `build-d17a8cb` | `d17a8cbc2391` | `d3b6f9562b8c` | forge, gitlab | drop |
| `build-fbd81d9` | `fbd81d95c27a` | `5ddebe3e0b41` | forge, gitlab | drop |
| `build-staging-001c85d` | `001c85da6e5c` | `17cebadfa13c` | forge, gitlab | drop |
| `build-staging-020b7d0` | `020b7d048972` | `c229a781b076` | forge, gitlab | drop |
| `build-staging-05bbac0` | `05bbac0f5149` | `08b5bce1f8bf` | forge, gitlab | drop |
| `build-staging-0636d3f` | `0636d3f48584` | `25e5b70cd6df` | forge, gitlab | drop |
| `build-staging-0713d23` | `0713d238234c` | `10029c120255` | forge, gitlab | drop |
| `build-staging-0f073a9` | `0f073a9d04d2` | `566e48a6e415` | forge, gitlab | drop |
| `build-staging-108207e` | `108207e4c12b` | `6eda37caee61` | forge, gitlab | drop |
| `build-staging-12a2a6f` | `12a2a6f2b010` | `0d3569319dab` | forge, gitlab | drop |
| `build-staging-14aa934` | `14aa93461409` | `49e21673a13a` | forge, gitlab | drop |
| `build-staging-19c699a` | `19c699a56dbe` | `700db51fae2f` | forge, gitlab | drop |
| `build-staging-1ca52de` | `1ca52dea55ef` | `00b4c5bfe486` | forge, gitlab | drop |
| `build-staging-1e61666` | `1e616665c9b2` | `fa90a61c659b` | forge, gitlab | drop |
| `build-staging-1ee1cee` | `1ee1cee84546` | `9d7906a84166` | forge, gitlab | drop |
| `build-staging-2009a8b` | `2009a8bd748d` | `f448e6f97a17` | forge, gitlab | drop |
| `build-staging-20ec525` | `20ec5257174b` | `343bbc0a8a39` | forge, gitlab | drop |
| `build-staging-21c5cea` | `21c5ceaebeb0` | `0f2dd58adc35` | forge, gitlab | drop |
| `build-staging-23c23e0` | `23c23e08b388` | `e992ebaf1d98` | forge, gitlab | drop |
| `build-staging-25f24d0` | `25f24d008d39` | `0564efef056f` | forge, gitlab | drop |
| `build-staging-27b5f76` | `27b5f768aef4` | `5e95946e301a` | forge, gitlab | drop |
| `build-staging-2ca6c51` | `2ca6c51032fc` | `d7243af317c9` | forge, gitlab | drop |
| `build-staging-2cb1a85` | `2cb1a85d5eea` | `2b6fc2e5141e` | forge, gitlab | drop |
| `build-staging-2cb4a79` | `2cb4a791ecd4` | `305adc750bcb` | forge, gitlab | drop |
| `build-staging-30521bc` | `30521bcb8dee` | `83006e3e3e95` | forge, gitlab | drop |
| `build-staging-36ddd44` | `36ddd44ae0e4` | `913b0a21d5f2` | forge, gitlab | drop |
| `build-staging-37a4321` | `37a43214c52a` | `0cbdc4c3ca6d` | forge, gitlab | drop |
| `build-staging-394248b` | `394248b21ef6` | `f5bc7d15282e` | forge, gitlab | drop |
| `build-staging-3daac34` | `3daac343e48c` | `4eae53956c38` | forge, gitlab | drop |
| `build-staging-3dac368` | `3dac36820e3e` | `c736a4b97ddb` | forge, gitlab | drop |
| `build-staging-3f60200` | `3f60200cc180` | `de19a32ff9f9` | forge, gitlab | drop |
| `build-staging-40b850e` | `40b850e74912` | `b5e1bedf2c43` | forge, gitlab | drop |
| `build-staging-4190fec` | `4190feccffa2` | `d346cefa2beb` | forge, gitlab | drop |
| `build-staging-41c3bb2` | `41c3bb2535de` | `2ad6b7028327` | forge, gitlab | drop |
| `build-staging-42e12e5` | `42e12e53478d` | `4dbe9c4b905a` | forge, gitlab | drop |
| `build-staging-4533787` | `4533787c3452` | `f0ee4aeffd5a` | forge, gitlab | drop |
| `build-staging-45e214b` | `45e214b92e70` | `8775b37c4847` | forge, gitlab | drop |
| `build-staging-48d5312` | `48d5312cec8d` | `b545392855ea` | forge, gitlab | drop |
| `build-staging-4a4b363` | `4a4b363e23c8` | `8daac8bfdd0c` | forge, gitlab | drop |
| `build-staging-4adfe78` | `4adfe78cee8b` | `025ee19ad1f2` | forge, gitlab | drop |
| `build-staging-4b22612` | `4b226129df0d` | `4e4eb02bb60c` | forge, gitlab | drop |
| `build-staging-4e38d85` | `4e38d85e88f8` | `c89290322664` | forge, gitlab | drop |
| `build-staging-4e4b7de` | `4e4b7de5bf70` | `8d6e7403a1c8` | forge, gitlab | drop |
| `build-staging-52ca779` | `52ca77943f77` | `29066254c509` | forge, gitlab | drop |
| `build-staging-5573bbb` | `5573bbbb98f7` | `a541ebd4cf86` | forge, gitlab | drop |
| `build-staging-56a1b98` | `56a1b98afad7` | `096f327e92cc` | forge, gitlab | drop |
| `build-staging-5843844` | `5843844c9dd6` | `94631d57d0ad` | forge, gitlab | drop |
| `build-staging-5c19010` | `5c19010fa4a5` | `210a071d30fe` | forge, gitlab | drop |
| `build-staging-5ecbc78` | `5ecbc78614dd` | `999ee5470292` | forge, gitlab | drop |
| `build-staging-60c6b0d` | `60c6b0d883cc` | `1c69847fc0c9` | forge, gitlab | drop |
| `build-staging-675ab71` | `675ab71cc186` | `5d0eebeb3a91` | forge, gitlab | drop |
| `build-staging-69de379` | `69de379902e7` | `74892923d1f5` | forge, gitlab | drop |
| `build-staging-7909cc5` | `7909cc5fbe5d` | `96719c9d6c7f` | forge, gitlab | drop |
| `build-staging-7939019` | `79390194e6be` | `e4ea6fdb2016` | forge, gitlab | drop |
| `build-staging-7b8dc40` | `7b8dc407a9d6` | `f8acc4ad4d0c` | forge, gitlab | drop |
| `build-staging-7d3c393` | `7d3c39327a95` | `585590383f2f` | forge, gitlab | drop |
| `build-staging-7d8c9e6` | `7d8c9e679eb9` | `df810984ae59` | forge, gitlab | drop |
| `build-staging-86d9651` | `86d9651b6156` | `8a69a7793ca4` | forge, gitlab | drop |
| `build-staging-8860117` | `886011755601` | `a571f148b6db` | forge, gitlab | drop |
| `build-staging-8b25d1e` | `8b25d1e95ed4` | `6ef304f52a8f` | forge, gitlab | drop |
| `build-staging-8db2e60` | `8db2e60c432e` | `cc775e6233d3` | forge, gitlab | drop |
| `build-staging-92aef6d` | `92aef6d801ca` | `f95f561674e5` | forge, gitlab | drop |
| `build-staging-954125d` | `954125d1edad` | `3ac25f1e2388` | forge, gitlab | drop |
| `build-staging-9799fe7` | `9799fe7e1431` | `b66c30cfc5e7` | forge, gitlab | drop |
| `build-staging-9dc16e4` | `9dc16e4eadfd` | `8d673f118a52` | forge, gitlab | drop |
| `build-staging-9ed918f` | `9ed918fc48d8` | `34355bcfc539` | forge, gitlab | drop |
| `build-staging-a0d2d6c` | `a0d2d6c6aaa0` | `1edbd62048b0` | forge, gitlab | drop |
| `build-staging-a1c1fe2` | `a1c1fe2a922b` | `2642690b5728` | forge, gitlab | drop |
| `build-staging-a1f3716` | `a1f3716e3fda` | `2a1b525bc611` | forge, gitlab | drop |
| `build-staging-a3a603b` | `a3a603b72de2` | `3e4120d91a6b` | forge, gitlab | drop |
| `build-staging-a4e5aa4` | `a4e5aa47a322` | `7216b4948993` | forge, gitlab | drop |
| `build-staging-a6f8f9a` | `a6f8f9ad62d7` | `3efc612ad9bb` | forge, gitlab | drop |
| `build-staging-a8ab241` | `a8ab24137ac3` | `32f582a2314f` | forge, gitlab | drop |
| `build-staging-b013fe2` | `b013fe23b6aa` | `edcfa977dd72` | forge, gitlab | drop |
| `build-staging-b06c1cf` | `b06c1cf72d9b` | `f2100c353b8e` | forge, gitlab | drop |
| `build-staging-b419502` | `b4195028e576` | `e00125a7093a` | forge, gitlab | drop |
| `build-staging-ba7a97a` | `ba7a97aa8464` | `325b5916ba78` | forge, gitlab | drop |
| `build-staging-bd13579` | `bd1357923bb1` | `787000b569be` | forge, gitlab | drop |
| `build-staging-bf3bda8` | `bf3bda86ec6c` | `88118540a0bb` | forge, gitlab | drop |
| `build-staging-c352f7c` | `c352f7cf8be0` | `fb49fe7a8022` | forge, gitlab | drop |
| `build-staging-c3d52d6` | `c3d52d6a0faa` | `c190729f19ce` | forge, gitlab | drop |
| `build-staging-c3e72af` | `c3e72affb5e0` | `07ff78d825de` | forge, gitlab | drop |
| `build-staging-c423d35` | `c423d35cff8a` | `3ecd2edb8ba6` | forge, gitlab | drop |
| `build-staging-c75cca1` | `c75cca15940a` | `fbb1adcf9df3` | forge | drop |
| `build-staging-c936567` | `c93656780593` | `bb8a378b433f` | forge, gitlab | drop |
| `build-staging-ca3878a` | `ca3878a1ec0a` | `6fd6b9bb69d5` | forge, gitlab | drop |
| `build-staging-cd7eedf` | `cd7eedff0fd4` | `c95ed0e7d494` | forge, gitlab | drop |
| `build-staging-d18aba9` | `d18aba97e32f` | `1aeb202c9085` | forge, gitlab | drop |
| `build-staging-df31f15` | `df31f15315ff` | `38a9d3672862` | forge, gitlab | drop |
| `build-staging-e2d32f3` | `e2d32f39dfc5` | `6712564c393d` | forge, gitlab | drop |
| `build-staging-e3e2014` | `e3e201424d9a` | `aa7e9a79e77b` | forge, gitlab | drop |
| `build-staging-e89cafe` | `e89cafedfc80` | `b1a38b4d09c1` | forge, gitlab | drop |
| `build-staging-eb04ffb` | `eb04ffb6ae1b` | `3eab0bb6cf90` | forge, gitlab | drop |
| `build-staging-ed8b53b` | `ed8b53b289f1` | `7fc62a0f17f4` | forge, gitlab | drop |
| `build-staging-ee6d19a` | `ee6d19adaf5c` | `a71a4921a8e5` | forge, gitlab | drop |
| `build-staging-f1cae8c` | `f1cae8c3177c` | `ab93f7987ff4` | forge, gitlab | drop |
| `build-staging-f3a3080` | `f3a30801ef08` | `ffa2d0116b7b` | forge, gitlab | drop |
| `build-staging-f5356d8` | `f5356d879de1` | `096ff4a7eac8` | forge, gitlab | drop |
| `build-staging-f5ca20d` | `f5ca20dce09e` | `edd1e45ec1f9` | forge, gitlab | drop |
| `build-staging-faa3a2a` | `faa3a2a87bf7` | `edbbcf450264` | forge, gitlab | drop |
| `build-staging-faee4f3` | `faee4f3b6ef2` | `1ffbcbf808dc` | forge, gitlab | drop |
| `client-v5.0` | `fbd81d95c27a` | `5ddebe3e0b41` | forge, gitlab | keep name, force-push to the new sha |
| `client-v5.1` | `7540e7455652` | `4a518a8ae63b` | forge, gitlab | keep name, force-push to the new sha |
| `client-v5.2` | `cc2371db4dc9` | `ee2bfe681439` | forge, gitlab | keep name, force-push to the new sha |
| `client-v6.0` | `a38e1612bafd` | `6b8ce54335ce` | forge, gitlab | keep name, force-push to the new sha |

## Verify

Run in the rewritten clone (`shed-rewrite.git` below) before anything is pushed. Every command but the last must print
nothing (macOS `grep` has no `-P`, so messages go through `git log -P --grep`). `names.txt` holds `[fleet.shed] private_names` one a line and
`hosts.txt` the `[hosts.*]` names; both live outside every repo and are deleted afterwards.

```sh
cd shed-rewrite.git
HOME_RE='/(users|home)/(?!user(?!\w))\w'
STATE_RE='\.local/state/drover/\w'
H=$(paste -sd'|' ../hosts.txt)
HOST_RE="(@|ssh |--host[ =]|hosts\.)($H)\b|\b($H)(:\S|\.[a-z0-9])"

git grep -I -l -i -P "$HOME_RE|$STATE_RE|$HOST_RE" $(git rev-list --all) --
git grep -I -l -i -w -F -f ../names.txt $(git rev-list --all) --
git log --all --format=%h -i -P --grep="$HOME_RE|$STATE_RE|$HOST_RE"
git log --all --format=%B | LC_ALL=C grep -i -w -F -f ../names.txt

UUID_RE='\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b'
{ git grep -h -o -i -P "$UUID_RE" $(git rev-list --all) --; git log --all --format=%B | perl -lne "print for /$UUID_RE/gi"; } \
  | tr A-F a-f | sort -u > ../uuids.txt
find ~/.claude/projects "$HOME/Library/Application Support/shed/accounts" -maxdepth 6 | LC_ALL=C grep -i -F -f ../uuids.txt
DROVER_STATE=~/.local/state/drover
sqlite3 -readonly "$DROVER_STATE"/state.db \
  "select json_extract(json, '$.session') from events where json_extract(json, '$.session') is not null" \
  | tr A-F a-f | sort -u | comm -12 - ../uuids.txt

git worktree add --detach ../verify-staging staging
(cd ../verify-staging && DROVER_PRIVATE_NAMES="$(cat ../names.txt)" drover hygiene check --base 6c436af)
```

The last command must print `0 hit(s) of 8 private name(s)` and exit 0. Run it from the owner's shell, not a lane:
inside a lane drover takes the fleet from the lane and skips the private repo. Once the mirror is public,
`drover hygiene scan shed` and `drover hygiene check shed --base 6c436af` check it for real; both must come back clean.

After the push, the same `git grep` / `git log` lines run on a fresh `git clone --mirror` of the forge and of GitLab.

## Owner steps

The owner runs these; no lane does. Run them when no shed PR is open and no lane has unpushed work: a rewrite moves
every branch head, so an open PR's head and its review verdicts no longer match, and a lane's local commits sit on old
history.

1. **Quiet the fleet.** `drover pause shed`; land or close the open PRs; `drover status shed` shows no live lane;
   `drover clean shed --yes` saves any unsaved work to `wip/` first.
2. **Back up the forge.** `git -C ~/forge/shed.git bundle create ~/forge/shed-pre-rewrite-<date>.bundle --all` and
   `cp -R ~/forge/shed.git ~/forge/shed-pre-rewrite-<date>.git`. Keep both until the mirror is public and checked.
3. **Fresh clone.** `git clone --mirror --no-local ~/forge/shed.git shed-rewrite.git` (filter-repo refuses a local
   clone that shares objects).
4. **Set the notes aside.** In the clone: `git update-ref -d refs/notes/why`. Notes are keyed by commit sha, and
   filter-repo would rewrite the notes ref as ordinary history.
5. **Rewrite.** Write the replace list above to `history-replace.txt` beside the clone, then in the clone
   `git filter-repo --replace-text ../history-replace.txt`. Keep `filter-repo/commit-map` and `filter-repo/ref-map`.
6. **Verify** with every command in the section above. Any hit: add its line to the replace list, start again at
   step 3.
7. **Tags.** In the clone:
   `git tag -l 'build-*' | xargs git tag -d` (drops `build-staging-*` and `build-<sha7>`; `client-v*` stay, already
   moved).
8. **Notes back.** In the clone:
   ```sh
   git fetch ~/forge/shed.git refs/notes/why:refs/notes/why-old
   git notes --ref=why-old list | while read -r blob old; do
     new=$(awk -v o="$old" '$1 == o { print $2 }' filter-repo/commit-map)
     git notes --ref=why add -f -C "$blob" "${new:-$old}"
   done
   git update-ref -d refs/notes/why-old
   ```
9. **Force-push to the forge.** `git push --force --mirror ~/forge/shed.git` (refs dropped in the clone are deleted
   on the forge too). Then drop the old objects there:
   `git -C ~/forge/shed.git reflog expire --expire=now --all && git -C ~/forge/shed.git gc --prune=now`, and delete
   `~/forge/releases/shed/build-staging-c75cca1/`.
10. **Re-point every clone and worktree** of shed (drover's own clone of the fleet, each lane worktree, any checkout
    on another host): `git fetch origin --force --prune --prune-tags --tags`, then on a branch with nothing unpushed
    `git reset --hard origin/<branch>`. A branch with local commits: `git rebase --onto origin/<branch>
    origin/<branch>@{1} <branch>` (the old remote head is in the reflog). Delete old local tags the fetch left. A lane
    that cannot do this is cleaned and spawned again from its rewritten branch.
11. **Replace the GitLab mirror.** Delete the `guyjrt/shed` project and create it again, private and empty (this also
    drops the old objects GitLab keeps reachable by sha, which a force-push would not). Then
    `drover mirror push shed`; `drover mirror status shed` must show `main` and `staging` `same`. Run the verify
    `git grep` / `git log` lines on a fresh `git clone --mirror git@gitlab.com:guyjrt/shed.git`.
12. **Re-tag the releases.** `drover resume shed`, then `drover pipeline start shed release` on the new `main` head
    (approve its run card): it makes `build-<new sha7>`, and `client-v*` stays put as no client crate changed. Each
    client that pins a `client-v*` tag refreshes its lock (`cargo update -p shed-client -p shed-secrets`, plus any
    other shed crate it pins) in an ordinary PR in that repo.
13. **Flip public.** GitLab project → Settings → General → Visibility: Public. Then
    `drover hygiene scan shed` and `drover hygiene check shed --base 6c436af` must come back clean.

The private GitHub repo keeps the old history; this plan does not touch it.

## After public

- crates.io trusted publishing works from a private mirror, so it does not wait on this.
- npm provenance needs a public mirror (cooee#1215's rule), but shed publishes no npm package: for shed nothing
  changes there.
