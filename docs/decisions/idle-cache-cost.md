# Idle wakes: cache-read vs cache-write cost, and whether to compact before the cache goes cold

**Status:** measured (#480). Measurement only; no runtime change. Recommendation: skip the idle compact timer.

## Context

Drover lanes and Cooee chats sit idle, then wake. Inside the prompt cache's lifetime the wake reads the
context from the cache; past it, the wake writes the whole context again. The question: would a compact just
before the lifetime ends (a timer) cost less than the cold re-write that happens today? The owner asked to
measure first.

## Method

`scripts/measure-idle-cache.py --now 1796428800` (30 days to 2026-12-05 00:00 UTC, one host's shed). It reads
shed's records only:

- each persona's agent session files under `<shed>/accounts/<provider>/<persona>/` (the provider record's
  `session_files`): one line per API call with its time, model and tokens (input, cache read, cache write by
  5 min / 1 h lifetime, output); subagent side chains are left out;
- shed's `sessions/<id>.json` (a session there ran as `claude-acp`; the rest ran in a `claude` terminal) and
  `sessions/<id>.jsonl` (the `cache_lifetime` shed recorded: 3600 s on every Claude plan login here).

A **wake** is a call that came at least 300 s (the shortest lifetime shed knows) after the session's last call.
It is **warm** when the gap is under the session's `cache_lifetime` and **cold** at or past it. A call right after
a compact is not a wake. A **drover lane** is a session whose folder is a lane worktree (`…/work/<fleet>/<lane>`);
the role comes from the lane name. Cost is the input side of that first call (input, cache read, cache write)
at Anthropic's list prices per MTok: Opus 5.5 $4 input, $0.20 read, $8 1-hour write, $20 output. Every
write in the window used the 1-hour lifetime (171,658k tokens 1 h, 0 at 5 min). The logins are plans, so the
dollars are API-equivalent prices: a measure of plan usage, not a bill. Output is the same either way, so it
is left out, except where a compact writes its summary.

## 1. Wakes

Every call after an idle gap of 5 minutes or more. Command: `scripts/measure-idle-cache.py --now 1796428800`.

| gap | wakes | median cache-read share |
| --- | --- | --- |
| 5–15 min | 4333 | 99% |
| 15–30 min | 716 | 99% |
| 30–60 min | 185 | 99% |
| 1–2 h | 53 | 11% |
| 2–6 h | 21 | 14% |
| 6–24 h | 7 | 8% |
| > 24 h | 1 | 14% |

The read share drops from 99% to about 11% at the 1-hour mark, so the recorded `cache_lifetime` matches what the
cache does. The 8–14% still read cold is the shared system prompt and tools prefix.

| agent | kind | warm wakes | cold wakes |
| --- | --- | --- | --- |
| claude (terminal) | drover lane | 4890 | 74 |
| claude (terminal) | other | 283 | 5 |
| claude-acp | drover lane | 58 | 3 |
| claude-acp | other | 3 | 0 |

| role | warm wakes | cold wakes |
| --- | --- | --- |
| impl | 3684 | 73 |
| other | 286 | 5 |
| rev | 999 | 2 |
| verify | 265 | 2 |

82 of 5,316 wakes (1.5%) were cold, and 73 of those were impl lanes: an impl lane waiting on CI or a review
round that took longer than an hour.

## 2. Cost of the first turn after a wake

Same command, section 2 of its output.

| group | wakes | median context | cache read | cache write | read cost | write cost | median per wake | total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| warm | 5234 | 79k | 542,264k | 4,754k | $108.54 | $34.60 | $0.02 | $143.19 |
| cold | 82 | 93k | 1,052k | 8,473k | $0.21 | $67.38 | $0.64 | $67.59 |

A cold wake costs about 30 times a warm one ($0.64 vs $0.02 median). Cold wakes are rare, though, so they total
$67.59 in 30 days, about $2.25 a day across the host.

## 3. What compacting would change

The timer fires 300 s before the lifetime ends (`--lead 300`). The compact reads the warm context once at the
cache-read price and writes a summary at the output price. The wake then writes the compacted context, never
more than the context it replaces, at the 1-hour write price. The sizes are the medians of the 8 real compacts
in the window: a 14k-token summary and a 65k-token context after the compact. Same command, section 3.

|  | count | cost |
| --- | --- | --- |
| cold wakes | 82 | $67.59 |
| wakes the timer would catch (idle >= lifetime - lead) | 105 | $68.53 |
| the same wakes after a timer compact (compact + smaller re-read) | 105 | $84.60 |
| best case: each compact down to its session's first-call context | 105 | $71.93 |
| net on the caught wakes alone |  | $16.07 |
| compacts for sessions idle past the timer at their end (upper bound) | 6075 | $1,576.53 |
| net with those |  | $1,592.61 |

The timer would catch all 82 cold wakes, plus 23 warm ones that came in the last 5 minutes. On those 105 wakes
the timer costs $16.07 more than the cold re-reads it replaces. Each compact pays about $0.28 of summary output
plus the re-write of a context that is still large (the system prompt and tools alone are tens of thousands of
tokens). Even if every compact went down to the session's starting size, the timer would still lose ($71.93 vs
$68.53). The timer also fires on every session that simply stops. Most of those are finished lanes, so the
$1,576.53 is an upper bound, but each such fire is pure cost.

## 4. Recommendation

Skip the idle compact timer. Cold wakes were 82 of 5,316 wakes (1.5%) and cost $67.59 in 30 days. A timer that
compacted 5 minutes before the 1-hour lifetime would have caught all of them. On those wakes alone it would
cost $84.60 instead of $68.53 (+$16.07), and still $71.93 in the best case. The 14k-token summary at the output
price and the large fixed prefix it cannot shrink take away the saving. Firing on sessions that never wake again
could add up to $1,576.53. Compacting does not pay back at these sizes and lifetimes. To revisit, rerun the
script; a timer becomes worth it only if cold wakes grow by an order of magnitude or contexts at wake grow far
past the post-compact size.
