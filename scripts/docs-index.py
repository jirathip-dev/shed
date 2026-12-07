#!/usr/bin/env python3
"""Render docs/README.md's link lists from the docs pages' titles (#678), in the current directory.

Each list sits between `<!-- pages: <patterns> -->` and `<!-- /pages -->`; the patterns are globs relative
to docs/. A link's text is the page's first non-empty line without its `# ` (a command page's usage line as
it is), pages pattern by pattern, each pattern's by path without `.md`, a page listed once. Everything
outside the blocks is left alone. A page in no block, a pattern that matches no page or a page with no
`# ` title fails the run and nothing is written. A folder with neither docs/README.md nor docs/ is left alone.
"""

import pathlib
import sys

OPEN, CLOSE = "<!-- pages: ", "<!-- /pages -->"


def title(docs, path, problems):
    lines = [line.strip() for line in path.read_text().splitlines() if line.strip()]
    first = lines[0] if lines else ""
    if path.parent == docs / "commands":
        return first
    if not first.startswith("# "):
        problems.append(f"{path}: its first line is no `# ` title")
    return first[2:]


def main():
    docs = pathlib.Path("docs")
    index = docs / "README.md"
    if not index.exists() and not docs.is_dir():
        return
    problems, listed, out = [], set(), []
    lines = iter(index.read_text().splitlines(keepends=True))
    for line in lines:
        out.append(line)
        if not (line.startswith(OPEN) and line.rstrip().endswith("-->")):
            continue
        for pattern in line.rstrip()[len(OPEN) : -len("-->")].split():
            pages = sorted((p for p in docs.glob(pattern) if p.is_file()), key=lambda p: p.as_posix()[:-3])
            if not pages:
                problems.append(f"{index}: `{pattern}` matches no page")
            for page in pages:
                if page == index or page.suffix != ".md" or page in listed:
                    continue
                listed.add(page)
                out.append(f"- [{title(docs, page, problems)}]({page.relative_to(docs).as_posix()})\n")
        if not any(rest.rstrip() == CLOSE for rest in lines):
            sys.exit(f"{index}: a pages block is not closed")
        out.append(CLOSE + "\n")
    unlisted = sorted(set(docs.glob("**/*.md")) - listed - {index})
    problems += [f"{page}: in no section of {index}" for page in unlisted]
    if problems:
        sys.exit("\n".join(problems))
    index.write_text("".join(out))


if __name__ == "__main__":
    main()
