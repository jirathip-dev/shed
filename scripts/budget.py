#!/usr/bin/env python3
"""The test time budget (`just budget`): each crate's tests within `[package.metadata.gate] test_secs`.

Builds every test binary of the workspace under ROOT (default .), then runs them crate by crate from the
crate's folder, as `cargo test` does. Fails when a test fails, a crate under ROOT/crates states no
budget, or a crate's tests use more CPU seconds (user and system, of the test binaries and the processes
they wait for) than it. CPU time, not wall time: a busy host slows a test but does not make it use more
CPU, so load cannot fail the budget (#310).

A Linux VM needs more (#899). A crate whose tests start many programs may state `test_secs_linux` beside
`test_secs`: one test at a time, the CLI suite uses 1.44 times the CPU seconds there that it uses on macOS.
A VM's kernel also charges a process for the time the host gave to others, so only the part of the VM's
running time that was not stolen counts. What is left still moves with the host's load, and load only ever
adds: a crate over its limit is run again, up to RUNS times, and its lowest use counts. A failed test is
never run again.
"""

import glob
import json
import os
import re
import resource
import subprocess
import sys
import time


def cpu():
    used = resource.getrusage(resource.RUSAGE_CHILDREN)
    return used.ru_utime + used.ru_stime


def ran_and_stolen():
    """The seconds this Linux machine's CPUs ran something, and the ones its host took from them."""
    if sys.platform != "linux":
        return 0.0, 0.0
    with open("/proc/stat") as stat:
        user, nice, system, _, _, irq, softirq, steal = map(int, stat.readline().split()[1:9])
    tick = os.sysconf("SC_CLK_TCK")
    return (user + nice + system + irq + softirq) / tick, steal / tick


def kept(ran, steal):
    """The part of a process's CPU seconds that was its own; under a second in all is too short to tell."""
    return ran / (ran + steal) if ran + steal >= 1 else 1.0


def limit_of(manifest):
    text = open(manifest).read()
    for key in ["test_secs_linux", "test_secs"] if sys.platform == "linux" else ["test_secs"]:
        found = re.search(BUDGET % key, text, re.M)
        if found:
            return key, float(found.group(1))
    return None


def run(crate, exes):
    """The CPU seconds the tests used, and the test binaries that failed."""
    began, cpu_began, before = time.monotonic(), cpu(), ran_and_stolen()
    bad = [exe for exe in exes if subprocess.run([exe], cwd=crate).returncode != 0]
    took, charged = time.monotonic() - began, cpu() - cpu_began
    own = kept(*(now - then for now, then in zip(ran_and_stolen(), before)))
    return charged * own, bad, f"{own:.0%} of {charged:.1f} charged, {took:.1f} s wall, reported only"


RUNS = 3
BUDGET = r"^\[package\.metadata\.gate\]\n(?:[^\[\n].*\n|\n)*?%s *= *([0-9.]+)"

root = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
locked = ["--locked"] if os.path.exists(os.path.join(root, "Cargo.lock")) else []
build = ["cargo", "test", "--workspace", "--no-run", "--message-format=json-render-diagnostics", *locked]
built = subprocess.run(build, cwd=root, stdout=subprocess.PIPE, text=True)
if built.returncode != 0:
    sys.exit("budget: the tests did not build")
binaries = {}
for line in built.stdout.splitlines():
    msg = json.loads(line)
    if msg.get("reason") == "compiler-artifact" and msg["profile"]["test"] and msg.get("executable"):
        binaries.setdefault(os.path.dirname(msg["manifest_path"]), []).append(msg["executable"])

failed = []
for manifest in sorted(glob.glob(os.path.join(root, "crates/*/Cargo.toml"))):
    crate, name = os.path.dirname(manifest), os.path.relpath(manifest, root)
    stated = limit_of(manifest)
    if not stated:
        failed.append(f"{name}: no [package.metadata.gate] test_secs")
        continue
    (key, limit), least = stated, None
    for _ in range(RUNS):
        used, bad, beside = run(crate, binaries.get(crate, []))
        print(f"budget: {name}: {used:.1f} CPU s of {limit:g} ({beside})", flush=True)
        failed += [f"{name}: {os.path.basename(exe)} failed" for exe in bad]
        least = used if least is None else min(least, used)
        if bad or least <= limit:
            break
    if least > limit:
        failed.append(f"{name}: the tests used {least:.1f} CPU s, over {key} = {limit:g}")

for line in failed:
    print(f"budget: {line}")
sys.exit(1 if failed else 0)
