#!/usr/bin/env python3
"""A test binary that leaves a detached process and ends by itself after 4 s. Asked for its tests, it leaves another and
never answers, or does at once if HANG_LISTS is set."""

import os
import subprocess
import sys
import time

listing = "--list" in sys.argv
quiet = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
pids = [os.getpid(), subprocess.Popen(["sleep", "1020"], start_new_session=True, **quiet).pid]
with open(os.environ["TMPDIR"] + "/hang-pids", "a") as started:
    started.writelines(f"{pid}\n" for pid in pids)
if listing and "HANG_LISTS" in os.environ:
    sys.exit(print("lists_late: test"))
time.sleep(1020 if listing else 4)
