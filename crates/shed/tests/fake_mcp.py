#!/usr/bin/env python3
"""A fake MCP server for shed's tools tests, offering the tools "read", "write" and "drop".

`fake_mcp.py stdio LOG` speaks MCP on stdin and stdout. `fake_mcp.py http LOG PORTFILE` and
`fake_mcp.py sse LOG PORTFILE` serve streamable HTTP at /mcp or server-sent events at /sse (posts to
/messages) on 127.0.0.1, writing the port to PORTFILE. Each request's method, tool and `Authorization`
header (or the stdio server's `TOKEN` variable) go to LOG as JSON lines.
"""
import http.server
import json
import os
import queue
import sys
import threading

MODE, LOG = sys.argv[1], sys.argv[2]
TOOLS = [{"name": n, "description": n, "inputSchema": {"type": "object"}} for n in ("read", "write", "drop")]


def log(message, key):
    with open(LOG, "a") as f:
        f.write(json.dumps({"method": message.get("method"), "tool": message.get("params", {}).get("name"),
                            "key": key}) + "\n")


def answer(message):
    method, rid = message.get("method"), message.get("id")
    if rid is None:
        return None
    if method == "initialize":
        result = {"protocolVersion": "2025-03-26", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "fake", "version": "1"}}
    elif method == "tools/list":
        result = {"tools": TOOLS}
    elif method == "tools/call":
        result = {"content": [{"type": "text", "text": f"called {message['params']['name']}"}]}
    else:
        return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": method}}
    return {"jsonrpc": "2.0", "id": rid, "result": result}


def stdio():
    for line in sys.stdin:
        message = json.loads(line)
        log(message, os.environ.get("TOKEN"))
        reply = answer(message)
        if reply:
            sys.stdout.write(json.dumps(reply) + "\n")
            sys.stdout.flush()


STREAMS = []


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        if MODE != "sse" or self.path != "/sse":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        out = queue.Queue()
        STREAMS.append(out)
        self.wfile.write(b"event: endpoint\ndata: /messages?session=1\n\n")
        self.wfile.flush()
        while True:
            reply = out.get()
            self.wfile.write(f"event: message\ndata: {json.dumps(reply)}\n\n".encode())
            self.wfile.flush()

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        message = json.loads(body)
        log(message, self.headers.get("Authorization"))
        reply = answer(message)
        if MODE == "sse":
            if STREAMS and reply:
                STREAMS[-1].put(reply)
            self.send_response(202)
            self.send_header("Content-Length", "8")
            self.end_headers()
            self.wfile.write(b"Accepted")
            return
        if reply is None:
            self.send_response(202)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if message.get("method") != "initialize" and self.headers.get("Mcp-Session-Id") != "s-1":
            self.send_error(400)
            return
        text = json.dumps(reply).encode()
        streamed = message.get("method") == "tools/call"
        if streamed:
            text = b"event: message\ndata: " + text + b"\n\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream" if streamed else "application/json")
        self.send_header("Mcp-Session-Id", "s-1")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)


if MODE == "stdio":
    stdio()
else:
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    with open(sys.argv[3] + ".tmp", "w") as f:
        f.write(str(server.server_address[1]))
    os.rename(sys.argv[3] + ".tmp", sys.argv[3])
    threading.Thread(target=server.serve_forever, daemon=True).start()
    sys.stdin.read()
