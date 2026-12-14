#!/usr/bin/env python3
"""
test_canon_cache_fixture.py — stdlib unittest for canon_cache_fixture's shared
helpers, starting with process_gone, the liveness probe test_canon_run_host.py
and test_canon_cache_units.py wait on: a pid reaped at any moment of the probe,
even between its open and read of /proc/<pid>/stat, reads as gone (task 11573).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_canon_cache_fixture.sh.
"""

import signal
import subprocess
import sys
import threading
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import canon_cache_fixture as cfx  # noqa: E402  (imported after sys.path manipulation)

REAP_RACE_TRIALS = 100


def process_state(pid):
    with open(f"/proc/{pid}/stat") as stat:
        return stat.read().rsplit(")", 1)[1].split()[0]


class ProcessGone(unittest.TestCase):
    def test_a_process_reaped_while_it_is_probed_reads_as_gone(self):
        for _ in range(REAP_RACE_TRIALS):
            child = subprocess.Popen(["/bin/true"])
            reaper = threading.Thread(target=child.wait)
            reaper.start()
            while reaper.is_alive():
                cfx.process_gone(child.pid)
            reaper.join()
            self.assertTrue(cfx.process_gone(child.pid))

    def test_a_running_process_is_not_gone(self):
        child = subprocess.Popen(["sleep", "30"])
        self.addCleanup(child.wait)
        self.addCleanup(child.kill)
        self.assertFalse(cfx.process_gone(child.pid))

    def test_an_unreaped_zombie_is_not_gone(self):
        child = subprocess.Popen(["sleep", "30"])
        self.addCleanup(child.wait)
        child.send_signal(signal.SIGKILL)
        while process_state(child.pid) != "Z":
            pass
        self.assertFalse(cfx.process_gone(child.pid))

    def test_a_reaped_process_is_gone(self):
        child = subprocess.Popen(["/bin/true"])
        child.wait()
        self.assertTrue(cfx.process_gone(child.pid))


if __name__ == "__main__":
    unittest.main()
