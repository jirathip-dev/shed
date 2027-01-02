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

A test that hangs fails by name (#1020): once no test of a binary has ended for QUIET seconds (a second argument
states another limit), the binary and all it started are killed, a detached server whose parent has ended included, and
its unfinished tests are named at once, before the next binary runs. Each binary runs under a helper (`lead`) that the system itself ties to all the
binary starts, whatever session, files or variables that has (`owned`). The helper, not the binary, leads the session:
on Linux a leader that opens a terminal gets it as its own, and SIGHUP when it closes. The helper outlives the binary
until its result is taken, so a binary that ends while it is being ended as hung leaves nothing behind.
"""

import contextlib
import ctypes
import glob
import json
import os
import re
import select
import signal
import socket
import subprocess
import sys
import tempfile
import time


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


def adopt(args):
    """Ties to this process all that it will start: on Linux what loses its parent becomes its child, and macOS
    records it as the responsible process of each, for which it starts over with `args`."""
    libc = ctypes.CDLL(None, use_errno=True)
    if sys.platform == "linux":
        if libc.prctl(PR_SET_CHILD_SUBREAPER, *map(ctypes.c_ulong, (1, 0, 0, 0))) != 0:
            sys.exit(f"budget: prctl: {os.strerror(ctypes.get_errno())}")
        return
    if libc.responsibility_get_pid_responsible_for_pid(os.getpid()) == os.getpid():
        return
    if args == sys.argv[1:]:
        sys.exit("budget: macOS does not make the helper responsible for what it starts")
    attr = ctypes.c_void_p()
    argv = [os.fsencode(arg) for arg in [sys.executable, os.path.abspath(__file__), *args]]
    variables = [name + b"=" + value for name, value in os.environb.items()]
    libc.posix_spawnattr_init(ctypes.byref(attr))
    libc.posix_spawnattr_setflags(ctypes.byref(attr), ctypes.c_short(POSIX_SPAWN_SETEXEC))
    libc.responsibility_spawnattrs_setdisclaim(ctypes.byref(attr), 1)
    texts = [(ctypes.c_char_p * (len(each) + 1))(*each) for each in (argv, variables)]
    sys.exit(f"budget: posix_spawn: {os.strerror(libc.posix_spawn(None, argv[0], None, ctypes.byref(attr), *texts))}")


def lead(report, *command):
    """The helper: starts the test binary with `command`, writes how it ended and the CPU seconds it used to the open
    socket `report`, waits until the other end is closed, since what it adopted is lost with it, and passes on the exit
    code. It reaps what it adopted, whose CPU seconds are not the binary's."""
    adopt(["--lead-again", report, *command])
    test, pid = subprocess.Popen(command), None
    while pid != test.pid:
        pid, status, used = os.wait4(-1, 0)
    test.returncode = code = os.waitstatus_to_exitcode(status)
    os.write(int(report), json.dumps([code, used.ru_utime + used.ru_stime]).encode())
    os.read(int(report), 1)
    sys.exit(code if code >= 0 else 128 - code)


@contextlib.contextmanager
def helped(command, crate, out):
    """Starts a test binary with `command` under a helper, both writing to `out`; the helper and the socket it reports
    to, which is open, and so keeps the helper, until the caller is done."""
    report, far = socket.socketpair()
    with report:
        with far:
            leader = [sys.executable, os.path.abspath(__file__), "--lead", str(far.fileno()), *command]
            held = [far.fileno()]
            helper = subprocess.Popen(leader, cwd=crate, stdout=out, start_new_session=True, pass_fds=held)
        yield helper, report


def owned(leader):
    """The live processes that the helper `leader` or anything under it started. Fails if it cannot tell."""
    if sys.platform != "linux":
        libc = ctypes.CDLL(None)
        pids = (ctypes.c_int * (libc.proc_listallpids(None, 0) + 1024))()
        listed = pids[: max(0, libc.proc_listallpids(pids, ctypes.sizeof(pids)))]
        found = {pid for pid in listed if libc.responsibility_get_pid_responsible_for_pid(pid) == leader}
        if leader not in found:
            raise OSError("the process list does not show the helper")
        return found - {leader}
    parent, ended = {}, set()
    for pid in filter(str.isdigit, os.listdir("/proc")):
        with contextlib.suppress(FileNotFoundError, ProcessLookupError), open(f"/proc/{pid}/stat", "rb") as stat:
            state, above = stat.read().rpartition(b")")[2].split()[:2]
            parent[int(pid)] = int(above)
            if state in b"ZX":
                ended.add(int(pid))
    if leader not in parent:
        raise OSError("/proc does not show the helper")
    found, more = set(), {leader}
    while more:
        found |= more
        more = {pid for pid in parent if parent[pid] in more} - found
    return found - ended - {leader}


def end(helper):
    """Kills the test binary and all it started, which a killed test can no longer end itself; whether it could. The
    helper is stopped meanwhile and goes last, since what it adopted is lost with it. Its process group is killed in
    any case."""
    limit = time.monotonic() + 10
    try:
        if helper.poll() is not None:
            raise ChildProcessError(f"the helper ended first, with {helper.returncode}")
        helper.send_signal(signal.SIGSTOP)
        while left := owned(helper.pid):
            if time.monotonic() > limit:
                raise TimeoutError(f"these do not end: {sorted(left)}")
            for pid in left:
                with contextlib.suppress(OSError):
                    os.kill(pid, signal.SIGKILL)
            time.sleep(0.05)
        return True
    except Exception as why:
        print(f"\nbudget: cleanup incomplete, a process that a test started may still run: {why}", flush=True)
        return False
    finally:
        with contextlib.suppress(OSError):
            os.killpg(helper.pid, signal.SIGKILL)
        helper.wait()


def unfinished(exe, crate, said):
    """The tests that ran but have no result in `said`: those libtest calls slow, or, if it named none, the first
    ones without a result, one for each thread, as libtest starts them in the order it lists them. Also whether all
    that the listing started is ended, which is done whether it answers or not."""
    ended = set(ENDED.findall(said))
    if slow := [name for name in dict.fromkeys(SLOW.findall(said)) if name not in ended]:
        return ", ".join(slow), True
    result = None
    with tempfile.TemporaryFile() as out, helped([exe, "--list"], crate, out) as (helper, report):
        try:
            if select.select([report], [], [], LISTING)[0]:
                result = report.recv(1000)
        finally:
            clean = end(helper)
        out.seek(0)
        listed = out.read().decode(errors="replace")
    if result is None:
        return f"unknown, its tests were not listed in {LISTING} s", clean
    if not result:
        return "unknown, the helper that lists its tests failed", clean
    if code := json.loads(result)[0]:
        return f"unknown, listing its tests failed with {code}", clean
    left = [name for name in re.findall(r"^(.+): test$", listed, re.M) if name not in ended]
    return ", ".join(left[: int(os.environ.get("RUST_TEST_THREADS") or os.cpu_count() or 1)]), clean


def outcome(exe, crate, quiet):
    """Runs one test binary, passing on what it says; how it failed, or None, and the CPU seconds it used. Ended early,
    it ends the binary too. One that hung is ended before its tests are named, which may fail."""
    name, result = os.path.basename(exe), None
    with tempfile.TemporaryFile() as out, helped([exe], crate, out) as (helper, report):
        try:
            said, result = watched(report, out, quiet)
            if result == b"":
                with contextlib.suppress(subprocess.TimeoutExpired):
                    helper.wait(1)
        finally:
            clean = bool(result) or end(helper)
    if result:
        helper.wait()
        code, used = json.loads(result)
        if code < 0:
            return f"{name} was ended by {SIGNALS.get(-code, f'signal {-code}')}", used
        return f"{name} failed with exit code {code}" if code else None, used
    if result is None:
        names, listing_clean = unfinished(exe, crate, said)
        clean = clean and listing_clean
        fault = f"{name} hung: no test ended for {quiet:g} s, still running: {names}"
    else:
        fault = f"{name}: its helper failed with {helper.returncode}"
    print(f"\nbudget: {os.path.basename(crate)}: {fault}", flush=True)
    if not clean:
        sys.exit(1)
    return fault, 0.0


def watched(report, out, quiet):
    """Passes on what the running test binary says until it ends or hangs; that, and what the helper reported: nothing
    if it failed, None if the binary hung."""
    said, ended, since = b"", 0, time.monotonic()
    while True:
        result = report.recv(1000) if select.select([report], [], [], 0.05)[0] else None
        new = os.pread(out.fileno(), os.fstat(out.fileno()).st_size - len(said), len(said))
        said += new
        sys.stdout.buffer.write(new)
        sys.stdout.flush()
        if new:
            now = len(ENDED.findall(said.decode(errors="replace")))
            ended, since = now, time.monotonic() if now > ended else since
        if result is not None or time.monotonic() - since > quiet:
            return said.decode(errors="replace"), result


def run(crate, exes, quiet):
    """The CPU seconds the tests used, and how each test binary that failed did."""
    began, before = time.monotonic(), ran_and_stolen()
    ends = [outcome(exe, crate, quiet) for exe in exes]
    took, charged = time.monotonic() - began, sum(used for _, used in ends)
    own = kept(*(now - then for now, then in zip(ran_and_stolen(), before)))
    bad = [fault for fault, _ in ends if fault]
    return charged * own, bad, f"{own:.0%} of {charged:.1f} charged, {took:.1f} s wall, reported only"


RUNS = 3
QUIET = 300
LISTING = 30
PR_SET_CHILD_SUBREAPER = 36
POSIX_SPAWN_SETEXEC = 0x40
SIGNALS = {each.value: each.name for each in signal.Signals}
ENDED = re.compile(r"^test (.+?)(?: - should panic)? \.\.\. (?:ok|FAILED|ignored)", re.M)
SLOW = re.compile(r"test (\S+) has been running for over")
BUDGET = r"^\[package\.metadata\.gate\]\n(?:[^\[\n].*\n|\n)*?%s *= *([0-9.]+)"


def main(root=".", quiet=QUIET):
    for asked in (signal.SIGTERM, signal.SIGHUP):
        if signal.getsignal(asked) != signal.SIG_IGN:
            signal.signal(asked, lambda number, _: sys.exit(128 + number))

    root = os.path.abspath(root)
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
            used, bad, beside = run(crate, binaries.get(crate, []), quiet)
            print(f"budget: {name}: {used:.1f} CPU s of {limit:g} ({beside})", flush=True)
            failed += [f"{name}: {fault}" for fault in bad]
            least = used if least is None else min(least, used)
            if bad or least <= limit:
                break
        if least > limit:
            failed.append(f"{name}: the tests used {least:.1f} CPU s, over {key} = {limit:g}")

    for line in failed:
        print(f"budget: {line}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    if sys.argv[1:2] in (["--lead"], ["--lead-again"]):
        lead(*sys.argv[2:])
    main(*sys.argv[1:2], *map(float, sys.argv[2:3]))
