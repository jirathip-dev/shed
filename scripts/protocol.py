#!/usr/bin/env python3
"""A change that drops or retypes a method, field or type in docs/shed.openrpc.json raises PROTOCOL (#200).

`protocol.py [--base REV]` compares the document at REV (default HEAD) with the working tree's;
`protocol.py --merged REV` compares it with the one a merge of HEAD into REV gives, and fails on a conflict (#1018);
both fail on a revision git can't read, and pass with nothing to compare when REV has no document;
`protocol.py DIR` compares DIR/base.json with DIR/head.json. A field's or type's shape is its schema's
`type`, `$ref`, `format` and `items`; descriptions and defaults may change freely, and additions never
need a raise. PROTOCOL is the document's `info.x-protocol`, and only a higher one than the base's is a raise.

A field gone from a type a method returns, while the head's `info.x-oldest` (OLDEST_PROTOCOL) still covers
the base's protocol, fails too: a client on that protocol is still accepted and would no longer decode it (#767).
"""

import json
import pathlib
import subprocess
import sys

DOC = "docs/shed.openrpc.json"


def shape(schema):
    if not isinstance(schema, dict):
        return schema
    return {k: schema[k] for k in ("type", "$ref", "format", "items") if k in schema}


def surface(doc):
    out = {}
    for method in doc.get("methods", []):
        name = method["name"]
        out[f"method {name}"] = {}
        for param in method.get("params", []):
            out[f"field {name}.{param['name']}"] = shape(param.get("schema", {}))
        out[f"result {name}"] = shape(method.get("result", {}).get("schema", {}))
    for name, schema in doc.get("components", {}).get("schemas", {}).items():
        out[f"type {name}"] = shape(schema)
        for field, sub in schema.get("properties", {}).items():
            out[f"field {name}.{field}"] = shape(sub)
    return out


def returned(doc):
    schemas = doc.get("components", {}).get("schemas", {})
    seen, todo = set(), [m.get("result", {}).get("schema", {}) for m in doc.get("methods", [])]
    while todo:
        node = todo.pop()
        if isinstance(node, dict):
            ref = node.get("$ref", "").rpartition("/")[2]
            if ref in schemas and ref not in seen:
                seen.add(ref)
                todo.append(schemas[ref])
            todo.extend(node.values())
        elif isinstance(node, list):
            todo.extend(node)
    return seen


def dropped(base, head, was):
    if head.get("info", {}).get("x-oldest", 1) > was:
        return []
    old, new = (d.get("components", {}).get("schemas", {}) for d in (base, head))
    return [
        f"{name}.{field}"
        for name in sorted(returned(base) & returned(head))
        for field in old[name].get("properties", {})
        if field not in new[name].get("properties", {})
    ]


def git(*args):
    run = subprocess.run(["git", *args], capture_output=True, text=True)
    if run.returncode != 0:
        sys.exit(f"protocol: git {' '.join(args)} failed:\n{run.stderr}")
    return run.stdout


def merged(rev):
    git("rev-parse", "--verify", f"{rev}^{{commit}}")
    merge = subprocess.run(["git", "merge-tree", "--write-tree", rev, "HEAD"], capture_output=True, text=True)
    if merge.returncode != 0:
        sys.exit(f"protocol: HEAD does not merge into {rev}:\n{merge.stdout}{merge.stderr}")
    return merge.stdout.split()[0]


def document(rev):
    if not git("ls-tree", "--full-tree", "--name-only", rev, "--", DOC):
        return None
    return git("show", f"{rev}:{DOC}")


def docs(args):
    if args and args[0] not in ("--base", "--merged"):
        folder = pathlib.Path(args[0])
        return [json.loads((folder / f).read_text()) for f in ("base.json", "head.json")]
    if args == ["--merged"]:
        sys.exit("protocol: --merged needs the revision to merge into")
    rev = args[1] if len(args) > 1 else "HEAD"
    tree = merged(rev) if args and args[0] == "--merged" else None
    base = document(rev)
    if base is None:
        return None
    head = document(tree) if tree else pathlib.Path(DOC).read_text()
    if head is None:
        sys.exit(f"protocol: {DOC} is at {rev}, but the merge drops it")
    return [json.loads(base), json.loads(head)]


def main(args):
    pair = docs(args)
    if pair is None:
        print(f"protocol: no {DOC} at the base; nothing to compare")
        return 0
    base, head = pair
    was, now = (d.get("info", {}).get("x-protocol", 0) for d in (base, head))
    old, new = surface(base), surface(head)
    broken = [f"{k}: {'gone' if k not in new else 'retyped'}" for k in old if new.get(k) != old[k]]
    if broken and now <= was:
        print(f"protocol: these break protocol {was}, and {now} is no raise; raise PROTOCOL past {was} in crates/shed-proto/src/lib.rs:")
        print("\n".join(f"  {line}" for line in broken))
        return 1
    gone = dropped(base, head, was)
    if gone:
        print(f"protocol: OLDEST_PROTOCOL still accepts protocol {was} clients, which decode these returned fields;")
        print(f"keep them, or raise OLDEST_PROTOCOL past {was} in crates/shed-proto/src/lib.rs:")
        print("\n".join(f"  {line}" for line in gone))
        return 1
    print(f"protocol: {len(broken)} breaking change(s), protocol {was} -> {now}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
