"""The reply is one line per block after the prompt's text: its type, mimeType, then the decoded size
the sha256 of an image's or audio's decoded data, the text of an embedded resource, or a resource link's uri and size."""
import base64
import hashlib


def describe(b):
    kind = b["type"]
    if kind in ("image", "audio"):
        return f"{kind} {b['mimeType']} {hashlib.sha256(base64.b64decode(b['data'], validate=True)).hexdigest()}"
    if kind == "resource":
        r = b["resource"]
        return f"resource {r.get('mimeType')} {r['uri']} {r['text']!r}"
    return f"resource_link {b.get('mimeType')} {b['uri']} {b.get('size')} {b['name']}"


def run(agent, text):
    said = "\n".join(describe(b) for b in agent.BLOCKS[1:])
    agent.update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": said}})
    return "end_turn"
