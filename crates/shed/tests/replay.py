#!/usr/bin/env python3
"""An agent that answers from a recording made by scripts/record.py: `replay.py FILE [ARGS...]` (ARGS ignored).

Each message shed sends is matched to the next recorded `in` of the same method (a response or a stream
prompt has none); the `out` lines recorded after it are written until the next `in`, a recorded request id
in a response rewritten to shed's own. A request the recording lacks is answered method not found. Once
the recording runs out it keeps reading until stdin closes, as a CLI that was stopped would be.
"""
import json
import sys

entries = [json.loads(line) for line in open(sys.argv[1])][1:]
ids = {}
at = 0


def emit():
    global at
    while at < len(entries) and "out" in entries[at]:
        msg = entries[at]["out"]
        if "method" not in msg and msg.get("id") in ids:
            msg = {**msg, "id": ids[msg["id"]]}
        sys.stdout.write(json.dumps(msg) + "\n")
        at += 1
    sys.stdout.flush()


emit()
for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    match = next((i for i in range(at, len(entries))
                  if "in" in entries[i] and entries[i]["in"].get("method") == method), None)
    if match is None:
        if method and "id" in msg:
            error = {"code": -32601, "message": f"{method} is not in the recording"}
            sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "error": error}) + "\n")
            sys.stdout.flush()
        continue
    if method and "id" in msg:
        ids[entries[match]["in"]["id"]] = msg["id"]
    at = match + 1
    emit()
