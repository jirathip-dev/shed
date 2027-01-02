#!/bin/sh
# scripts/budget.py on ci/fixtures/hang: it names each hanging test at once and the signal that ended a test binary, and
# ends all that a test started. If it cannot list the processes, it ends the binary's group and says what it left. It does
# the same for a test binary that ends by itself before it is ended, and for what that binary starts when asked for its
# tests, whether it answers or stalls.
set -eu
dir=$(mktemp -d)
pids=
trap 'for pid in $pids $(started); do kill -KILL "$pid" 2>/dev/null || true; done; rm -rf "${dir:?}"' EXIT
fail() { echo "$said"; echo "the hang fixture: $1"; exit 1; }
started() { cat "$dir/hang-group" "$dir/hang-pids" 2>/dev/null || true; }
gone() {
  for pid in $1; do
    if kill -0 "$pid" 2>/dev/null; then fail "process $pid of its test still runs"; fi
  done
}

if said=$(TMPDIR="$dir" scripts/budget.py ci/fixtures/hang 2); then fail "passed: a hanging test is not ended"; fi
pids=$(started)
case "$said" in
  *"still running: never_ends_too"*"running 3 tests"*"still running: never_ends"*) ;;
  *) fail "a hanging test is not named before the next one starts" ;;
esac
case "$said" in
  *"was ended by SIGKILL"*) ;;
  *) fail "the signal that ended a test binary is not named" ;;
esac
case "$said" in
  *"test leads_no_session ... ok"*) ;;
  *) fail "a test binary leads its session, so a terminal it opens can end it on Linux" ;;
esac
[ "$(echo "$pids" | wc -l)" -eq 8 ] || fail "it started other than 8 processes: $pids"
gone "$pids"
rm "$dir/hang-group" "$dir/hang-pids"

unlisted='import sys
sys.path.insert(0, "scripts")
import budget
def owned(_): raise PermissionError("no process list")
budget.owned = owned
budget.main("ci/fixtures/hang", 2)'
if said=$(TMPDIR="$dir" python3 -B -c "$unlisted"); then fail "passed without a process list"; fi
pids=$(started)
case "$said" in
  *"cleanup incomplete"*"no process list"*) ;;
  *) fail "an incomplete cleanup is not reported" ;;
esac
[ "$(echo "$pids" | wc -l)" -eq 2 ] || fail "it started other than 2 processes: $pids"
gone "$pids"
rm "$dir/hang-group"

late='import os, sys, time
sys.path.insert(0, "scripts")
import budget
end, started = budget.end, os.environ["TMPDIR"] + "/hang-pids"
def wait(what, done):
    limit = time.monotonic() + 20
    while not done():
        if time.monotonic() > limit:
            raise TimeoutError(f"{what} within 20 s")
        time.sleep(0.05)
def gone(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
def ends_first(helper):
    try:
        wait("late.py did not write its processes", lambda: os.path.exists(started) and os.path.getsize(started))
        with open(started) as pids:
            binary = int(pids.readline())
        wait("late.py did not end, or its helper did not reap it,", lambda: gone(binary))
    finally:
        clean = end(helper)
    return clean
late = os.path.abspath("ci/fixtures/hang/late.py")
budget.end, budget.LISTING = ends_first, 5
print(budget.outcome(late, ".", 2))
budget.end, budget.LISTING, os.environ["HANG_LISTS"] = end, 20, "1"
print(budget.outcome(late, ".", 2))'
if said=$(TMPDIR="$dir" python3 -B -c "$late" 2>&1); then ended=0; else ended=$?; fi
pids=$(started)
case "$said" in
  *TimeoutError*) fail "a wait for late.py ran out" ;;
  *"cleanup incomplete"*) fail "the helper did not outlive a test binary that ended late" ;;
  *"late.py hung: no test ended for 2 s, still running: unknown, its tests were not listed in 5 s"*) ;;
  *) fail "a hang is not reported when the tests cannot be listed" ;;
esac
case "$said" in
  *"late.py hung: no test ended for 2 s, still running: lists_late"*) ;;
  *) fail "a hanging test is not named from the list of tests" ;;
esac
[ "$ended" -eq 0 ] || fail "a test binary that ended late is not handled: exit code $ended"
[ "$(echo "$pids" | wc -l)" -eq 8 ] || fail "it started other than 8 processes: $pids"
gone "$pids"
rm "$dir/hang-pids"
pids=
echo "the hang fixture: refused, and nothing of it still runs"
