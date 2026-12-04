#!/usr/bin/env python3
"""Measure what waking an idle session costs inside vs after the prompt cache's lifetime (#480).

Reads shed's records only: each persona's agent session files under `<shed>/accounts/<provider>/<persona>/`
(the provider record's `session_files`, one line per API call with its time and its input, cache-read and
cache-write tokens), shed's own `sessions/<id>.json` (which ones ran as ACP sessions) and `sessions/<id>.jsonl`
(the `cache_lifetime` shed recorded). A wake is an API call that came after at least --min-idle seconds with no
call in that session; it is warm when the gap is under the cache lifetime, cold at or past it. The compact
estimate fires a timer --lead seconds before the lifetime ends: the compact reads the warm context once and
writes a summary, and the wake then writes the smaller context. Summary and post-compact sizes are the medians
of the real compacts found in the same files. Prints Markdown tables; no paths, hosts or session ids.

    scripts/measure-idle-cache.py [--shed DIR] [--days 30] [--now UNIX] [--min-idle 300] [--lead 300]
"""

import argparse
import collections
import datetime
import glob
import json
import os
import statistics
import sys
import time

PRICES = {
    "claude-opus-5-5": (4.0, 0.20, 5.0, 8.0, 20.0),
    "claude-opus-5": (5.0, 0.50, 6.25, 10.0, 25.0),
    "claude-sonnet-5": (2.0, 0.20, 2.5, 4.0, 10.0),
    "claude-haiku-5-5": (0.10, 0.01, 0.125, 0.20, 0.50),
    "claude-fable-5": (10.0, 0.25, 12.5, 20.0, 50.0),
}
GAPS = [(300, "5–15 min"), (900, "15–30 min"), (1800, "30–60 min"), (3600, "1–2 h"), (7200, "2–6 h"),
        (21600, "6–24 h"), (86400, "> 24 h")]


def price(model):
    hit = [k for k in PRICES if model.startswith(k)]
    return PRICES[max(hit, key=len)] if hit else None


def stamp(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() if s else None


def default_shed():
    if sys.platform == "darwin":
        return os.path.expanduser("~/Library/Application Support/shed")
    return os.path.join(os.environ.get("XDG_DATA_HOME", os.path.expanduser("~/.local/share")), "shed")


def shed_sessions(shed):
    acp, life = set(), {}
    for path in glob.glob(os.path.join(shed, "sessions", "*.jsonl")):
        sid = os.path.basename(path)[: -len(".jsonl")]
        acp.add(sid)
        with open(path, errors="replace") as f:
            for line in f:
                if '"cache_lifetime"' in line:
                    life[sid] = json.loads(line).get("cache_lifetime")
                    break
    return acp, life


def kind(cwd):
    parts = cwd.split(os.sep)
    if "work" in parts and parts.index("work") + 2 < len(parts):
        lane = parts[parts.index("work") + 2]
        role = lane.split("-")[0]
        return "drover lane", "impl" if role == "issue" else role
    return "other", "other"


def calls(path):
    reqs, by_id, last_user, compact = [], {}, None, None
    with open(path, errors="replace") as f:
        for line in f:
            try:
                e = json.loads(line)
            except ValueError:
                continue
            if e.get("isSidechain"):
                continue
            ts = stamp(e.get("timestamp"))
            if e.get("compactMetadata"):
                compact = e["compactMetadata"].get("preTokens") or 0
            if e.get("type") == "user":
                last_user = ts
            msg = e.get("message") or {}
            if e.get("type") != "assistant" or not isinstance(msg, dict) or "usage" not in msg:
                continue
            if msg.get("model", "<synthetic>").startswith("<"):
                continue
            rid = e.get("requestId") or msg.get("id")
            if rid in by_id:
                by_id[rid].update(end=ts, usage=msg["usage"])
                continue
            r = {"start": last_user or ts, "end": ts, "usage": msg["usage"], "model": msg["model"],
                 "cwd": e.get("cwd", ""), "after_compact": compact}
            compact = None
            by_id[rid] = r
            reqs.append(r)
    return reqs


def ctx(u):
    return u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0) + u.get("cache_creation_input_tokens", 0)


def input_cost(u, p, life):
    created = u.get("cache_creation") or {}
    w1h = created.get("ephemeral_1h_input_tokens")
    w5m = created.get("ephemeral_5m_input_tokens")
    if w1h is None and w5m is None:
        w = u.get("cache_creation_input_tokens", 0)
        w1h, w5m = (w, 0) if life >= 3600 else (0, w)
    read = u.get("cache_read_input_tokens", 0) * p[1]
    write = (w5m or 0) * p[2] + (w1h or 0) * p[3]
    return u.get("input_tokens", 0) * p[0] / 1e6, read / 1e6, write / 1e6


def row(*cells):
    print("| " + " | ".join(str(c) for c in cells) + " |")


def table(head, rows):
    row(*head)
    row(*["---"] * len(head))
    for r in rows:
        row(*r)
    print()


def money(x):
    return f"${x:,.2f}"


def k(n):
    return f"{n / 1000:,.0f}k"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shed", default=default_shed())
    ap.add_argument("--days", type=int, default=30)
    ap.add_argument("--now", type=float, default=time.time())
    ap.add_argument("--min-idle", type=int, default=300)
    ap.add_argument("--lead", type=int, default=300)
    a = ap.parse_args()
    since = a.now - a.days * 86400
    acp, lifetimes = shed_sessions(a.shed)
    files = [p for p in glob.glob(os.path.join(a.shed, "accounts", "*", "*", "projects", "*", "*.jsonl"))
             if os.path.getmtime(p) >= since]
    wakes, tails, compacts, writes = [], [], [], collections.Counter()
    sessions = 0
    for path in files:
        sid = os.path.basename(path)[: -len(".jsonl")]
        reqs = [r for r in calls(path) if r["end"] and r["end"] <= a.now]
        if not reqs:
            continue
        sessions += 1
        life = lifetimes.get(sid) or 3600
        agent = "claude-acp" if sid in acp else "claude (terminal)"
        base = ctx(reqs[0]["usage"])
        for prev, r in zip(reqs, reqs[1:]):
            created = r["usage"].get("cache_creation") or {}
            writes["1h"] += created.get("ephemeral_1h_input_tokens", 0)
            writes["5m"] += created.get("ephemeral_5m_input_tokens", 0)
            if r["after_compact"] is not None:
                compacts.append((ctx(r["usage"]) - base, ctx(r["usage"])))
                continue
            gap = r["start"] - prev["end"]
            p = price(r["model"])
            if r["start"] < since or gap < a.min_idle or p is None:
                continue
            kd, role = kind(r["cwd"])
            wakes.append({"gap": gap, "life": life, "agent": agent, "kind": kd, "role": role,
                          "usage": r["usage"], "p": p, "prev_ctx": ctx(prev["usage"]), "base": base})
        last = reqs[-1]
        p = price(last["model"])
        if p and last["end"] >= since and a.now - last["end"] >= life - a.lead:
            tails.append({"ctx": ctx(last["usage"]), "p": p})
    report(a, sessions, wakes, tails, compacts, writes)


def report(a, sessions, wakes, tails, compacts, writes):
    cold = [w for w in wakes if w["gap"] >= w["life"]]
    warm = [w for w in wakes if w["gap"] < w["life"]]
    print(f"Window: {a.days} days to {datetime.datetime.fromtimestamp(a.now, datetime.timezone.utc):%Y-%m-%d %H:%M} UTC; "
          f"{sessions} sessions with calls; wake = a call after >= {a.min_idle} s idle; "
          f"cache writes 1h/5m: {k(writes['1h'])}/{k(writes['5m'])} tokens.\n")
    print("### 1. Wakes by gap\n")
    table(["gap", "wakes", "median cache-read share"],
          [(label, len(g), f"{statistics.median(share(w) for w in g):.0%}" if g else "–")
           for label, g in buckets(wakes)])
    keys = sorted({(w["agent"], w["kind"]) for w in wakes})
    table(["agent", "kind", "warm wakes", "cold wakes"],
          [(ag, kd, sum(1 for w in warm if (w["agent"], w["kind"]) == (ag, kd)),
            sum(1 for w in cold if (w["agent"], w["kind"]) == (ag, kd))) for ag, kd in keys])
    roles = sorted({w["role"] for w in wakes})
    table(["role", "warm wakes", "cold wakes"],
          [(r, sum(1 for w in warm if w["role"] == r), sum(1 for w in cold if w["role"] == r)) for r in roles])
    print("### 2. Cost of the first turn after the wake (input side)\n")
    rows = []
    for name, g in (("warm", warm), ("cold", cold)):
        if not g:
            continue
        costs = [sum(input_cost(w["usage"], w["p"], w["life"])) for w in g]
        rows.append((name, len(g), k(statistics.median(ctx(w["usage"]) for w in g)),
                     k(sum(w["usage"].get("cache_read_input_tokens", 0) for w in g)),
                     k(sum(w["usage"].get("cache_creation_input_tokens", 0) for w in g)),
                     money(sum(input_cost(w["usage"], w["p"], w["life"])[1] for w in g)),
                     money(sum(input_cost(w["usage"], w["p"], w["life"])[2] for w in g)),
                     money(statistics.median(costs)), money(sum(costs))))
    table(["group", "wakes", "median context", "cache read", "cache write", "read cost", "write cost",
           "median per wake", "total"], rows)
    compact_estimate(a, cold, warm, tails, compacts)


def share(w):
    return w["usage"].get("cache_read_input_tokens", 0) / max(ctx(w["usage"]), 1)


def buckets(wakes):
    out = []
    for i, (lo, label) in enumerate(GAPS):
        hi = GAPS[i + 1][0] if i + 1 < len(GAPS) else float("inf")
        out.append((label, [w for w in wakes if lo <= w["gap"] < hi]))
    return out


def compact_estimate(a, cold, warm, tails, compacts):
    print("### 3. A compact just before the lifetime ends\n")
    if not compacts:
        print("No compacts in the window: nothing to size the estimate on.\n")
        return
    summary = statistics.median(max(s, 0) for s, _ in compacts)
    after = statistics.median(c for _, c in compacts)
    print(f"{len(compacts)} real compacts: median summary {k(summary)} tokens, "
          f"median context after {k(after)} tokens.\n")

    def path(c, p, to=after):
        return (c * p[1] + summary * p[4]) / 1e6, min(to, c) * p[3] / 1e6

    caught = [w for w in cold + warm if w["gap"] >= w["life"] - a.lead]
    actual = sum(sum(input_cost(w["usage"], w["p"], w["life"])) for w in caught)
    timer = sum(sum(path(w["prev_ctx"], w["p"])) for w in caught)
    best = sum(sum(path(w["prev_ctx"], w["p"], w["base"])) for w in caught)
    idle = sum(path(t["ctx"], t["p"])[0] for t in tails)
    table(["", "count", "cost"], [
        ("cold wakes", len(cold), money(sum(sum(input_cost(w["usage"], w["p"], w["life"])) for w in cold))),
        ("wakes the timer would catch (idle >= lifetime - lead)", len(caught), money(actual)),
        ("the same wakes after a timer compact (compact + smaller re-read)", len(caught), money(timer)),
        ("best case: each compact down to its session's first-call context", len(caught), money(best)),
        ("net on the caught wakes alone", "", money(timer - actual)),
        ("compacts for sessions idle past the timer at their end (upper bound)", len(tails), money(idle)),
        ("net with those", "", money(timer + idle - actual)),
    ])


if __name__ == "__main__":
    main()
