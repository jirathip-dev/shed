#!/usr/bin/env python3
"""No crate holds a doctest, and every library states `doctest = false`, so cargo starts no rustdoc to find none (#986).

A doctest there would never run. `doctests.py [ROOT]` (default .) refuses, in each package of ROOT's workspace:
a library target cargo would look for doctests in (`cargo metadata`, so any `path` counts), a code block in a doc
comment or a `doc = "..."` attribute, in any form Markdown has (a fence of backticks or tildes, an indented block),
a `doc` whose text is not written there, and a code block in the Markdown shed-proto* builds its docs from.
A block in another language is refused too. Exits 1 and prints what it found.
"""

import json
import os
import pathlib
import re
import subprocess
import sys

TOKEN = re.compile(
    r"""(?P<raw>[bc]?r(?P<hashes>\#*)"(?P<inner>.*?)"(?P=hashes))
    |(?P<string>"(?:[^"\\]|\\.)*")
    |(?P<char>'(?:\\u\{[^}]*\}|\\x..|\\.|[^\\'])')
    |(?P<line>//[^\n]*)
    |(?P<block>/\*)
    |(?P<word>\w+)
    |(?P<mark>\S)""",
    re.DOTALL | re.VERBOSE,
)
ESCAPE = re.compile(r"\\(?:u\{([0-9a-fA-F_]+)\}|x([0-9a-fA-F]{2})|(\r?\n\s*)|(.))", re.DOTALL)
PLAIN = {"n": "\n", "r": "\r", "t": "\t", "0": "\0"}
INDENTED = re.compile(r"(?: {0,3}(?:>|[-*+]|\d{1,9}[.)]) ?)* {4,}\S")


def unescape(m):
    code = m[1] or m[2]
    if code:
        return chr(int(code.replace("_", ""), 16))
    return "" if m[3] else PLAIN.get(m[4], m[4])


def block_end(text, start):
    depth = 0
    for m in re.compile(r"/\*|\*/").finditer(text, start):
        depth += 1 if m[0] == "/*" else -1
        if depth == 0:
            return m.end()
    return len(text)


def tokens(text):
    """Each token as (kind, text, start). A comment that is not a doc is left out."""
    at = 0
    while m := TOKEN.search(text, at):
        kind, said, at = m.lastgroup, m[0], m.end()
        if m["raw"]:
            kind, said = "string", m["inner"]
        elif kind == "string":
            said = ESCAPE.sub(unescape, said[1:-1])
        elif kind == "block":
            at = block_end(text, m.start())
            said = text[m.start() : at]
        if kind == "line" and not re.match(r"//!|///(?!/)", said):
            continue
        if kind == "block" and not re.match(r"/\*!|/\*\*(?![*/])", said):
            continue
        yield kind, said, m.start()


def unstarred(comment):
    """A block doc's text, without the column of stars some are written with."""
    first, *rest = comment[3:-2].split("\n")
    if all(re.match(r"\s*\*", line) for line in rest if line.strip()):
        rest = [re.sub(r"^\s*\*", "", line) for line in rest]
    return "\n".join([first, *rest])


def attribute(found, i):
    opens = found[i + (found[i][1] == "!") :][:1]
    return bool(opens) and opens[0][:2] == ("mark", "[")


def docs(text):
    """The docs of each item, each a list of (start, kind, text), and the start of each `doc` that is not a string."""
    items, unread, item, side = [], [], [], None

    def add(inner, start, kind, said):
        nonlocal item, side
        if item and side != inner:
            items.append(item)
            item = []
        side = inner
        item.append((start, kind, said))

    found = list(tokens(text)) + [("mark", ";", len(text))]
    i = 0
    while i < len(found):
        kind, said, start = found[i]
        i += 1
        if kind == "line":
            add(said[2] == "!", start, kind, said[3:])
        elif kind == "block":
            add(said[2] == "!", start, kind, unstarred(said))
        elif kind == "mark" and said == "#" and attribute(found, i):
            inner = found[i][1] == "!"
            i += inner
            depth = 0
            while i < len(found):
                kind, said, start = found[i]
                i += 1
                if kind == "mark":
                    depth += (said in "([{") - (said in ")]}")
                    if depth == 0:
                        break
                if kind == "word" and said == "doc" and found[i][1] == "=" and i + 2 < len(found):
                    if found[i + 1][0] == "string" and found[i + 2][1] in ("]", ")", ","):
                        add(inner, start, "attribute", found[i + 1][1])
                    else:
                        unread.append(start)
        elif item:
            items.append(item)
            item = []
    return items, unread


def width(line):
    return len(line) - len(line.lstrip(" \t"))


def is_code(line):
    return "```" in line or "~~~" in line or bool(INDENTED.match(line.expandtabs(4)))


def code_blocks(item):
    """The start of each doc of an item that has a line of code, its indent cut as rustdoc cuts it.

    A block comment's indent is kept: how rustdoc cuts one depends on its stars and tabs."""
    kinds = {kind == "attribute" for _, kind, _ in item}
    extra = {"attribute": len(kinds) - 1}
    lines = [(start, kind, line) for start, kind, said in item for line in said.split("\n") if line.strip()]
    cut = min((width(line) + extra.get(kind, 0) for _, kind, line in lines), default=0)
    cuts = {"line": cut, "block": 0, "attribute": max(cut - extra["attribute"], 0)}
    return sorted({start for start, kind, line in lines if is_code(line[cuts[kind] :])})


def in_rust(path):
    text = path.read_text()
    items, unread = docs(text)
    found = [(start, "a code block in a doc") for item in items for start in code_blocks(item)]
    found += [(start, "a `doc` whose text is not written here") for start in unread]
    return [f"{os.path.relpath(path)}:{text.count(chr(10), 0, start) + 1}: {what}" for start, what in sorted(found)]


def in_markdown(path):
    lines = enumerate(path.read_text().split("\n"), 1)
    return [f"{os.path.relpath(path)}:{n}: a code block in a doc" for n, line in lines if is_code(line)]


def main(root):
    command = ["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1", "--manifest-path"]
    out = subprocess.run([*command, str(root / "Cargo.toml")], check=True, stdout=subprocess.PIPE, text=True).stdout
    found, rust, markdown = [], set(), set()
    for package in json.loads(out)["packages"]:
        manifest = pathlib.Path(package["manifest_path"])
        rust.update(manifest.parent.rglob("*.rs"))
        if package["name"].startswith("shed-proto"):
            markdown.update(manifest.parent.glob("*/**/*.md"))
        for target in package["targets"]:
            if target["doctest"]:
                found.append(f"{os.path.relpath(manifest)}: no `doctest = false` in [lib]")
            if not {"bin", "test", "bench", "example", "custom-build"} & set(target["kind"]):
                rust.update(pathlib.Path(target["src_path"]).parent.rglob("*.rs"))
    found += [line for path in sorted(rust) for line in in_rust(path)]
    found += [line for path in sorted(markdown) for line in in_markdown(path)]
    if found:
        print("\n".join(found))
        print("a doctest here never runs; write a unit test, and state `doctest = false` in a new library")
        return 1
    print(f"no doctest in {len(rust)} Rust files, and no library that looks for one")
    return 0


if __name__ == "__main__":
    sys.exit(main(pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".")))
