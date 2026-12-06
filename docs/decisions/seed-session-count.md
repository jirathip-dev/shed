# Seed-session count: how often sessions fill their context and lanes die from context or limits

**Status:** measurement for #479. Measurement only; no product code. Measured 2026-12-04, over the 30 days
before it (shed keeps 12 days of ACP session records, so section 1's ACP part covers those 12).

The question: would `sessions.seed` (start a session in another agent from a transcript, for a full context, a
usage limit or a sign-out) have saved enough restarts and waits to be worth building? Owner decision: count
first.

## 1. Sessions near full context

Two sources. Shed's ACP session records (`sessions/<id>.json` and its `.jsonl`): the peak `used / size` over a
session's `usage` events. Claude CLI sessions run in shed terminals (where most orchestrator lanes run) have no
`usage` events with a size, so for them the signal is a `compact_boundary` record: the session was compacted.
A lane is a session whose folder is an orchestrator worktree (`issue-N`, `rev-N`, `verify-N`, `design-N`,
`architect-N`); everything else (orchestrator threads, chat topics, eval scratch) is "other".

ACP sessions (`python3 -I near_full.py`, exit 0):

| agent | kind | sessions | with usage | ≥ 80% | ≥ 95% |
|---|---|---|---|---|---|
| antigravity-acp | other | 2 | 2 | 0 | 0 |
| claude-acp | lane | 59 | 52 | 0 | 0 |
| claude-acp | other | 60 | 53 | 0 | 0 |
| codex-acp | other | 14 | 14 | 0 | 0 |
| copilot-365 | other | 1 | 0 | 0 | 0 |
| **total** | | **136** | **121** | **0** | **0** |

The highest peak was 41% (a claude-acp session on a 1M window); the next were 24%, 22% and 19%. 105 sessions
had a 1M window, 14 (codex) a 258k one.

Claude CLI sessions (`python3 -I cli_compactions.py`, exit 0):

| kind | sessions | sessions compacted | compactions | trigger |
|---|---|---|---|---|
| lane | 4016 | 10 | 10 | all `manual` |
| other | 8329 | 0 | 0 | |

All 10 compactions were manual (the orchestrator's `/compact`, seen as "Compact conversation" in its lane-state notes), at
200k–735k tokens before compaction (median about 280k). Not one session was compacted automatically because
its context was full.

## 2. Lanes dying from context or limits

From the orchestrator's event log, opened read-only (`python3 -I lane_deaths.py`, exit 0):

| cause | events (30 days) | lanes / issues hit | wait |
|---|---|---|---|
| full context or compact loop | 0 of 161 respawns, 0 of 8 `lane-dead` | 0 | 0 |
| usage limit (`usage-limit` alert) | 0 alerts | 0 | 0 |
| usage limit (lane error "hit your weekly limit") | 4 respawns, 2 episodes | 2 issues | 97 and 85 min to a lane that stayed up |
| sign-in (lane error "Authentication required") | 2 respawns, 1 episode | 1 issue | 33 min |
| `signed-out` (a remote host's Claude sign-in locked) | 24 host alerts + 1 account alert, in one 32 h burst on 4 hosts | 9 lanes | per alert until the host was turned on again: median 41 min, max 406 min, 32 h summed |
| `LOGIN_NEEDED` holds | 2 issues | 2 | 36 and 31 min; cause: no shed account configured for the agent (a config gap, not a limit) |

The other 155 respawns were adapter crashes (58), failed starts (34), killed lanes (26), ended or hibernated
lanes (26), prompts that never landed (6) and one host-busy miss. None were caused by context or limits.

Every `signed-out` alert came from four remote hosts whose Claude sign-in kept locking again after each sign-in.
The owner signed in and turned the hosts back on about every 40 minutes until the cause was fixed.

## 3. What seeding would have saved

An upper bound, assuming a seeded session in another agent (say Codex) would start at once and carry on with
the work:

- **Full context:** nothing. No session filled its context and no lane was respawned for it.
- **Usage limit and sign-in lane errors:** 3 episodes on 3 issues, about 3.6 h of issue wait in total, and 6
  respawns.
- **Host sign-outs:** at most the 9 lanes' waits, under 32 h of host alert time summed (the alerts overlap, so
  the issue time lost is lower). A seeded lane would only help here if the other agent were signed in on that
  host. The real fix is stopping the sign-in from locking again; no host `signed-out` alert has come since
  2026-11-18.
- **`LOGIN_NEEDED` holds:** nothing. The fix is configuring the account.

The orchestrator's spawns already carry a handover summary of the previous lane on 410 of 1074 spawns in the window. A
respawn after a limit does not start from nothing today.

## 4. Recommendation

Skip `sessions.seed` for now. In 30 days, 0 of 136 ACP sessions passed 80% of their context, 0 of 12,345 CLI
sessions compacted automatically, and 0 of 161 respawns were caused by context. The context case, the main
reason for seeding, never happened. Limits cost 3 episodes and about 3.6 h of issue wait across 1074 spawns,
and the orchestrator's handover summary already covers the restart. The one costly event, the 32 h sign-out burst, was a
host sign-in fault that seeding would not have fixed, and it has not come back since 2026-11-18. Re-run these three scripts monthly.
Revisit when they show more than one usage-limit episode a week, or any session automatically compacting or
passing 95%. If it is ever built, the shape that fits the data is narrow: on a lane's usage-limit error, the orchestrator
respawns the same handover in the other agent (a role `fallback` harness), not a general transcript seed in
shed.

## Commands

Run each script with `python3 -I <file>` on the host that runs shed and the orchestrator. They only read:
shed's state folder and the orchestrator's `state.db` (its path in `ORCH_STATE_DB`), opened with `mode=ro`.

### near_full.py (section 1, ACP sessions)

```python
import collections, glob, json, os, re, sys, time

root = os.path.expanduser("~/Library/Application Support/shed/sessions")
since = time.time() - 30 * 86400
lane = re.compile(r"/[^/]+/work/[^/]+/(issue|rev|verify|design|architect)-[^/]+/?$")
rows = collections.defaultdict(lambda: [0, 0, 0, 0])
span = []
for meta in glob.glob(os.path.join(root, "*.json")):
    d = json.load(open(meta))
    if d["updated"] < since:
        continue
    span.append(d["updated"])
    peak = 0.0
    try:
        for line in open(meta[:-5] + ".jsonl"):
            if '"event":"usage"' in line:
                u = json.loads(line)
                if u.get("size"):
                    peak = max(peak, u["used"] / u["size"])
    except FileNotFoundError:
        pass
    kind = "lane" if lane.search(d.get("cwd") or "") else "other"
    r = rows[(d["agent"], kind)]
    r[0] += 1
    r[1] += peak > 0
    r[2] += peak >= 0.80
    r[3] += peak >= 0.95
print("days covered:", round((time.time() - min(span)) / 86400, 1))
print("agent | kind | sessions | with usage | >=80% | >=95%")
for (a, k), r in sorted(rows.items()):
    print(a, "|", k, "|", " | ".join(map(str, r)))
t = [sum(r[i] for r in rows.values()) for i in range(4)]
print("total | | " + " | ".join(map(str, t)))
```

### cli_compactions.py (section 1, Claude CLI sessions)

```python
import collections, glob, json, os, re, time

root = os.path.expanduser("~/Library/Application Support/shed/accounts/claude")
since = time.time() - 30 * 86400
lane = re.compile(r"-work-[^-]+(-[^-]+)*-(issue|rev|verify|design|architect)-\d+")
total = collections.Counter()
hits = collections.Counter()
pre = []
for f in glob.glob(os.path.join(root, "*", "projects", "*", "*.jsonl")):
    if os.path.getmtime(f) < since:
        continue
    kind = "lane" if lane.search(os.path.basename(os.path.dirname(f))) else "other"
    total[kind] += 1
    text = open(f, errors="replace").read()
    if '"compact_boundary"' not in text:
        continue
    hits[kind] += 1
    for line in text.splitlines():
        if '"compact_boundary"' in line:
            m = json.loads(line).get("compactMetadata") or {}
            pre.append((kind, m.get("trigger"), m.get("preTokens")))
print("kind | sessions | sessions that compacted | compactions")
for k in sorted(total):
    print(k, "|", total[k], "|", hits[k], "|", sum(1 for p in pre if p[0] == k))
print("trigger:", collections.Counter(p[1] for p in pre))
print("tokens before compaction:", sorted(p[2] for p in pre if p[2]))
```

### lane_deaths.py (sections 2 and 3)

```python
import collections, os, re, sqlite3, statistics, time

db = sqlite3.connect("file:" + os.environ["ORCH_STATE_DB"] + "?mode=ro", uri=True)
since = int(time.time()) - 30 * 86400
q = lambda sql, *a: db.execute(sql, (since, *a)).fetchall()
mins = lambda xs: f"n={len(xs)} total={sum(xs) / 60:.0f}h median={statistics.median(xs):.0f}m max={max(xs):.0f}m" if xs else "n=0"

def cause(why):
    w = why.lower()
    if re.search(r"context|compact|too long", w):
        return "context"
    if "limit" in w:
        return "usage limit"
    if re.search(r"auth|sign|login", w):
        return "sign-in"
    return "other"

print("== respawns by cause")
why = q("select ts, fleet, issue, json_extract(json,'$.why') from events where type='respawn' and ts>?")
by = collections.Counter(cause(w or "") for _, _, _, w in why)
print(dict(by), "of", len(why))

print("== lane-dead by cause")
print(q("select json_extract(json,'$.cause'), count(*) from events where type='lane-dead' and ts>? group by 1"))

print("== usage-limit alerts:", q("select count(*) from events where type='usage-limit' and ts>?")[0][0])

print("== limit/sign-in respawns: issue wait until a lane that stayed up")
hit = collections.defaultdict(list)
for ts, fleet, issue, w in why:
    if cause(w or "") in ("usage limit", "sign-in"):
        eps = hit[(fleet, issue)]
        if eps and ts - eps[-1][-1][0] < 6 * 3600:
            eps[-1].append((ts, cause(w)))
        else:
            eps.append([(ts, cause(w))])
waits = []
for (fleet, issue), xs in ((k, x) for k, eps in hit.items() for x in eps):
    first, last = xs[0][0], xs[-1][0]
    nxt = db.execute("select min(ts) from events where type='spawn' and fleet=? and issue=? and ts>?", (fleet, issue, last)).fetchone()[0]
    if nxt:
        waits.append((nxt - first) / 60)
    print(f"  episode {len(waits)}: {xs[0][1]}, {len(xs)} errors, waited {(nxt - first) / 60:.0f}m" if nxt else "  open")
print(" ", mins(waits))

print("== signed-out alerts: wait until the host was turned on again")
so = q("select ts, json_extract(json,'$.host'), json_extract(json,'$.agent') from events where type='signed-out' and ts>? and json_extract(json,'$.host') is not null")
print("  account-level sign-out alerts (no host):", q("select count(*) from events where type='signed-out' and ts>? and json_extract(json,'$.host') is null")[0][0])
hosts = {h for _, h, _ in so if h}
lanes = {a for _, _, a in so if a}
issues = {re.sub(r"-r\d+$", "", a.split("-", 1)[1]) for a in lanes}
sw = []
for ts, h, _ in so:
    if h:
        on = db.execute("select min(ts) from events where type='host-on' and json_extract(json,'$.host')=? and ts>?", (h, ts)).fetchone()[0]
        if on:
            sw.append((on - ts) / 60)
print(f"  alerts={len(so)} hosts={len(hosts)} lanes={len(lanes)} issues={len(issues)} span={(max(t for t, _, _ in so) - min(t for t, _, _ in so)) / 3600:.0f}h")
print(" ", mins(sw))

print("== LOGIN_NEEDED holds (drive's view text)")
held = collections.defaultdict(list)
for ts, a in q("select ts, json_extract(json,'$.action_id') from events where type='done' and json like '%LOGIN_NEEDED%' and ts>?"):
    m = re.match(r"view-disagree (\S+):", a or "")
    held[m.group(1) if m else "?"].append(ts)
for i, ts in enumerate(held.values()):
    print(f"  issue {i + 1}: {(max(ts) - min(ts)) / 60:.0f}m held, cause: no account configured for the agent")
```
