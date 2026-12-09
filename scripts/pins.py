#!/usr/bin/env python3
"""A published crate never requires an exact `=` version (#697), read after workspace inheritance by cargo metadata.

An exact pin in a library's manifest reaches every crate that depends on it: a yanked pinned release then holds the
downstream crate on it. Cargo.lock keeps shed's own builds exact.
"""

import json
import subprocess
import sys

meta = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
                                 check=True, capture_output=True, text=True).stdout)
pins = [f"{p['name']}: {d['name']} {d['req']}" for p in meta["packages"] if p["publish"] != []
        for d in p["dependencies"] if d["req"].lstrip().startswith("=")]
for pin in pins:
    print(f"pins: exact requirement in a published crate: {pin}", file=sys.stderr)
sys.exit(1 if pins else 0)
