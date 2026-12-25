#!/usr/bin/env python3
"""Record one turn of a live agent CLI as a replay fixture, scrubbed (docs/acp/replay.md; run by hand, never in CI).

    scripts/record.py acp|stream KIND OUT [--cli NAME@VERSION] -- CMD...

It starts CMD in a fresh scratch folder and speaks to it as shed does: ACP v1 (initialize, session/new,
session/prompt) or the stream wire (one user line on stdin). KIND picks the prompt and how the turn goes:

- plain: a one-word reply.
- tools: one shell command; a permission request is answered with its allow-once option.
- error: the plain prompt; CMD is started so that the turn fails (a model that does not exist).
- signed-out: the plain prompt; CMD is started on a throwaway folder whose login is invalid. A session/new the
  agent refuses ends the recording; the list of slash commands, which names the host's own skills, is left out.
- interrupted: a slow shell command; on the first tool call the turn is cancelled (ACP: session/cancel,
  a permission request after it is answered cancelled) or the CLI is killed (stream: what shed's cancel does).

OUT gets a header line `{"recorded": {...}}` (protocol, kind, prompt, cli, version), then each message
in order: `{"in": msg}` shed's side sent, `{"out": msg}` the CLI wrote. The CLI name and version come from
initialize's agentInfo (ACP) or the init line's claude_code_version (stream); `--cli` names them otherwise.

Scrubbing: the scratch folder becomes /home/user/project, $HOME /home/user (also as a CLI spells them in a
folder name, every non-alphanumeric a dash), $CLAUDE_CONFIG_DIR, $CODEX_HOME and $GEMINI_CLI_HOME /home/user/.claude, .codex and .gemini, the user and host names
`user` and `host`, every UUID a numbered stand-in, emails user@example.com and token-like strings [token].
"""
import getpass
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

PROMPTS = {
    "plain": "Reply with the single word: pong",
    "tools": "Run the shell command `echo replay` and tell me what it printed.",
    "error": "Reply with the single word: pong",
    "signed-out": "Reply with the single word: pong",
    "interrupted": "Run the shell command `sleep 30 && echo late` and tell me what it printed.",
}
TOKENS = [
    r"sk-[A-Za-z0-9_-]{16,}",
    r"gh[pousr]_[A-Za-z0-9]{20,}",
    r"AIza[0-9A-Za-z_-]{30,}",
    r"ya29\.[0-9A-Za-z_-]+",
    r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+",
    r"(?i)bearer [A-Za-z0-9._-]{12,}",
]
EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
UUID = re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
DEADLINE = 300


def scrubber(cwd):
    home = os.path.expanduser("~")
    host = socket.gethostname()
    homes = {"CLAUDE_CONFIG_DIR": "/home/user/.claude", "CODEX_HOME": "/home/user/.codex",
             "GEMINI_CLI_HOME": "/home/user/.gemini"}
    pairs = [(os.environ[k], v) for k, v in homes.items() if os.environ.get(k)]
    pairs += [(os.path.realpath(cwd), "/home/user/project"), (cwd, "/home/user/project"), (home, "/home/user")]
    pairs += [(re.sub(r"[^A-Za-z0-9]", "-", old), re.sub(r"[^A-Za-z0-9]", "-", new)) for old, new in pairs]
    words = {host: "host", host.split(".")[0]: "host", getpass.getuser(): "user"}
    uuids = {}

    def uuid(m):
        n = uuids.setdefault(m.group(0).lower(), len(uuids) + 1)
        return f"00000000-0000-4000-8000-{n:012d}"

    def scrub(text):
        for old, new in pairs:
            text = text.replace(old, new)
        for old, new in words.items():
            text = re.sub(rf"\b{re.escape(old)}\b", new, text)
        for pattern in TOKENS:
            text = re.sub(pattern, "[token]", text)
        text = EMAIL.sub("user@example.com", text)
        return UUID.sub(uuid, text)

    return scrub


class Cli:
    def __init__(self, cmd, cwd):
        self.proc = subprocess.Popen(cmd, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.log = []
        self.lines = []
        self.cond = threading.Condition()
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self):
        for line in self.proc.stdout:
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            with self.cond:
                self.lines.append(msg)
                self.cond.notify()
        with self.cond:
            self.lines.append(None)
            self.cond.notify()

    def send(self, msg):
        self.log.append({"in": msg})
        self.proc.stdin.write(json.dumps(msg) + "\n")
        self.proc.stdin.flush()

    def next(self, until):
        with self.cond:
            while not self.lines:
                left = until - time.monotonic()
                if left <= 0 or not self.cond.wait(left):
                    sys.exit("record: the CLI went quiet before the turn ended")
            msg = self.lines.pop(0)
        if msg is None:
            sys.exit("record: the CLI exited before the turn ended")
        self.log.append({"out": msg})
        return msg

    def stop(self):
        self.proc.kill()
        self.proc.wait()


def acp(cli, kind, cwd, until):
    asked = 0

    def call(method, params):
        nonlocal asked
        asked += 1
        cli.send({"jsonrpc": "2.0", "id": asked, "method": method, "params": params})
        return asked

    def answer(id):
        while True:
            msg = cli.next(until)
            if msg.get("id") == id and "method" not in msg:
                return msg
            if msg.get("method"):
                reply(msg)

    cancelled = False

    def reply(msg):
        nonlocal cancelled
        update = msg.get("params", {}).get("update", {})
        if kind == "interrupted" and not cancelled and update.get("sessionUpdate") == "tool_call":
            cancelled = True
            cli.send({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session}})
        if msg["method"] == "session/request_permission":
            options = msg["params"]["options"]
            once = [o for o in options if o["kind"] == "allow_once"] or options
            outcome = {"outcome": "cancelled"} if cancelled else {"outcome": "selected", "optionId": once[0]["optionId"]}
            cli.send({"jsonrpc": "2.0", "id": msg["id"], "result": {"outcome": outcome}})
        elif "id" in msg:
            cli.send({"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32601, "message": "not offered"}})

    session = None
    caps = {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False}
    init = answer(call("initialize", {"protocolVersion": 1, "clientCapabilities": caps,
                                      "clientInfo": {"name": "shed", "version": "0.0.0"}}))
    info = init.get("result", {}).get("agentInfo") or {}
    new = answer(call("session/new", {"cwd": cwd, "mcpServers": []}))
    session = new.get("result", {}).get("sessionId")
    if kind == "signed-out" and "error" in new:
        return info.get("name"), info.get("version")
    if not session:
        sys.exit(f"record: session/new failed: {new}")
    prompt = [{"type": "text", "text": PROMPTS[kind]}]
    answer(call("session/prompt", {"sessionId": session, "prompt": prompt}))
    return info.get("name"), info.get("version")


def stream(cli, kind, until):
    content = [{"type": "text", "text": PROMPTS[kind]}]
    cli.send({"type": "user", "message": {"role": "user", "content": content}})
    name = version = None
    while True:
        msg = cli.next(until)
        if msg.get("subtype") == "init":
            name, version = "claude", msg.get("claude_code_version")
        block = msg.get("event", {}).get("content_block", {})
        if kind == "interrupted" and block.get("type") == "tool_use":
            return name, version
        if msg.get("type") == "result":
            return name, version


def main(argv):
    if "--" not in argv or len(argv[: argv.index("--")]) < 3:
        sys.exit(__doc__)
    head, cmd = argv[: argv.index("--")], argv[argv.index("--") + 1:]
    protocol, kind, out = head[:3]
    named = head[head.index("--cli") + 1].split("@", 1) if "--cli" in head else None
    if protocol not in ("acp", "stream") or kind not in PROMPTS or not cmd:
        sys.exit(__doc__)
    cwd = tempfile.mkdtemp(prefix="shed-record-")
    try:
        cli = Cli(cmd, cwd)
        until = time.monotonic() + DEADLINE
        try:
            found = acp(cli, kind, cwd, until) if protocol == "acp" else stream(cli, kind, until)
        finally:
            cli.stop()
        name, version = named or found
        if not (name and version):
            sys.exit("record: the CLI named no version; give --cli NAME@VERSION")
        scrub = scrubber(cwd)
        header = {"recorded": {"protocol": protocol, "kind": kind, "prompt": PROMPTS[kind],
                               "cli": name, "version": version}}
        if kind == "signed-out":
            cli.log = [e for e in cli.log if "available_commands_update" not in json.dumps(e)]
        lines = [json.dumps(header)] + [scrub(json.dumps(e, ensure_ascii=False)) for e in cli.log]
        with open(out, "w") as f:
            f.write("\n".join(lines) + "\n")
    finally:
        shutil.rmtree(cwd, ignore_errors=True)


if __name__ == "__main__":
    main(sys.argv[1:])
