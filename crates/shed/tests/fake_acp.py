#!/usr/bin/env python3
"""The fake ACP v1 agent for the tests and benches that need a process of its own: a scripted JSON-RPC server on
stdio. Every other test has the same agent on a thread (`it/agent`), which knows more prompts and options.

It exits 3, with the reason on stderr, on the first message that does not fit what it expects.

Prompts: "flood N" is N one-character chunks, then the reply; with `--canned` they are one pre-built write (no
per-update encoding) 0.2 s after the prompt (once shed has saved the turn's `working` state), so a bench timing from
the first chunk to the reply times shed's throughput rather than this agent. "hog [MB]" starts a child holding MB
(default 200) of memory for 5 minutes, written to all along (a host short of memory compresses idle pages), then the
reply "started it". Anything else is the reply "you said: <prompt>".

It offers the models "fast" and "smart". `--history FILE` keeps the session's prompts and updates in FILE (JSON lines)
and advertises loadSession, which replays them. `--meta FILE` is the JSON object session/new and session/load must get
as `_meta`; without it they must carry none.
"""
import json
import subprocess
import sys
import time

SESSION = "sess-1"
MODELS = {"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "fast",
          "options": [{"value": "fast", "name": "Fast"}, {"value": "smart", "name": "Smart"}]}
CHUNK = {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "x"}}
KEPT = []


def arg(name):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else None


HISTORY = arg("--history")
META = json.load(open(arg("--meta"))) if arg("--meta") else None


def check(cond, why):
    if not cond:
        sys.stderr.write(f"fake_acp: {why}\n")
        sys.exit(3)


def line(msg):
    return json.dumps({"jsonrpc": "2.0", **msg}) + "\n"


def send(msg):
    sys.stdout.write(line(msg))
    sys.stdout.flush()


def note(u):
    return {"method": "session/update", "params": {"sessionId": SESSION, "update": u}}


def update(u):
    KEPT.append(u)
    send(note(u))


def say(text):
    update({**CHUNK, "content": {"type": "text", "text": text}})


def flood(n):
    if "--canned" in sys.argv:
        chunk = line(note(CHUNK))
        time.sleep(0.2)
        sys.stdout.write(chunk * n)
    else:
        for _ in range(n):
            update(CHUNK)


def hog(mb):
    hold = (f"import time; b = bytearray({mb} << 20); page = slice(0, None, 4096); "
            "[(b.__setitem__(page, bytes([n % 256]) * (len(b) // 4096)), time.sleep(0.2)) for n in range(1500)]")
    subprocess.Popen([sys.executable, "-c", hold, "https://user:secret@example.invalid/"],
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    say("started it")


def prompt(text):
    word, _, rest = text.partition(" ")
    if word == "flood":
        flood(int(rest))
    elif word == "hog":
        hog(int(rest or 200))
    else:
        say(f"you said: {text}")


def check_session(method, params, keys):
    want = set(keys) | ({"_meta"} if META is not None else set())
    check(set(params) == want, f"{method}: keys {sorted(params)} != {sorted(want)}")
    check(params.get("_meta") == META, f"{method}: _meta {params.get('_meta')} != {META}")
    check(str(params["cwd"]).startswith("/"), f"{method}: absolute cwd")
    check(params["mcpServers"] == [], f"{method}: mcpServers {params['mcpServers']}")


for got in sys.stdin:
    msg = json.loads(got)
    check(msg.get("jsonrpc") == "2.0", f"not JSON-RPC 2.0: {got}")
    method, params, result = msg.get("method"), msg.get("params", {}), {"configOptions": [MODELS]}
    if method == "initialize":
        check(params.get("protocolVersion") == 1, "initialize: protocolVersion 1")
        check(isinstance(params.get("clientCapabilities"), dict), "initialize: clientCapabilities")
        caps = {"loadSession": HISTORY is not None, "mcpCapabilities": {"http": False, "sse": False},
                "promptCapabilities": {"image": False, "audio": False, "embeddedContext": False}}
        result = {"protocolVersion": 1, "agentCapabilities": caps, "authMethods": []}
    elif method == "session/new":
        check_session(method, params, ["cwd", "mcpServers"])
        result["sessionId"] = SESSION
    elif method == "session/load":
        check(HISTORY is not None, "session/load without loadSession")
        check_session(method, params, ["sessionId", "cwd", "mcpServers"])
        check(params["sessionId"] == SESSION, "session/load: sessionId")
        with open(HISTORY, "a+") as f:
            f.seek(0)
            for u in f:
                send(note(json.loads(u)))
    elif method == "session/prompt":
        check(params.get("sessionId") == SESSION, "session/prompt: sessionId")
        text = params["prompt"][0]["text"]
        KEPT.append({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": text}})
        prompt(text)
        if HISTORY:
            with open(HISTORY, "a") as f:
                f.writelines(json.dumps(u) + "\n" for u in KEPT)
        KEPT.clear()
        result = {"stopReason": "end_turn"}
    elif method == "session/cancel":
        check(msg.get("id") is None and params.get("sessionId") == SESSION, f"session/cancel: {msg}")
        continue
    else:
        check(False, f"unexpected message: {msg}")
    send({"id": msg["id"], "result": result})
