"""Starts each stdio MCP server of the session, lists its tools and calls "read" and "drop"; the reply is one
"<server>: tools <names>; read <result>; drop <result>" line per server."""
import json
import os
import subprocess


def talk(server):
    env = dict(os.environ, **{p["name"]: p["value"] for p in server["env"]})
    child = subprocess.Popen([server["command"], *server["args"]], env=env, text=True,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def ask(rid, method, params):
        child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method, "params": params}) + "\n")
        child.stdin.flush()
        while True:
            reply = json.loads(child.stdout.readline())
            if reply.get("id") == rid:
                return reply

    ask(1, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "fake"}})
    child.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
    tools = [t["name"] for t in ask(2, "tools/list", {})["result"]["tools"]]

    def call(rid, tool):
        reply = ask(rid, "tools/call", {"name": tool, "arguments": {}})
        return reply["result"]["content"][0]["text"] if "result" in reply else reply["error"]["message"]

    said = f"{server['name']}: tools {','.join(tools)}; read {call(3, 'read')}; drop {call(4, 'drop')}"
    child.stdin.close()
    child.wait(timeout=10)
    return said


def run(agent, text):
    lines = [talk(s) for s in agent.SERVERS if s.get("type", "stdio") == "stdio"]
    agent.update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "\n".join(lines)}})
    return "end_turn"
