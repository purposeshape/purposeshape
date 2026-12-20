#!/usr/bin/env python3
"""
test_canon_cache_fixture.py — stdlib unittest for canon_cache_fixture's shared
helpers, starting with process_gone, the liveness probe test_canon_run_host.py
and test_canon_cache_units.py wait on: a pid reaped at any moment of the probe,
even between its open and read of /proc/<pid>/stat, reads as gone (task 11573).
The fake sccache's server keeps `<socket>.lock` as the pinned sccache 0.21.0
does, so the suites' "nothing left in the build directory" checks see it
(task 12614).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_canon_cache_fixture.sh.
"""

import os
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import canon_cache_fixture as cfx  # noqa: E402  (imported after sys.path manipulation)

REAP_RACE_TRIALS = 100
HANG_GUARD = 60.0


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


def answers(path):
    with socket.socket(socket.AF_UNIX) as probe:
        try:
            probe.connect(path)
        except OSError:
            return False
    return True


class FakeSccacheServer(unittest.TestCase):
    """The fake models the pinned sccache 0.21.0, which keeps the lock it binds its socket under."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-canon-cache-fixture-")
        self.addCleanup(tmp.cleanup)
        self.tmp = os.path.realpath(tmp.name)
        self.sccache = os.path.join(cfx.fake_sccache_dir(self.tmp), "sccache")
        self.socket = os.path.join(self.tmp, "s.sock")
        self.env = {"PATH": "/usr/bin:/bin", "SCCACHE_SERVER_UDS": self.socket}

    def wait_until(self, predicate, what):
        """Poll until predicate holds; past HANG_GUARD fail naming what never happened (a hang guard, not a bound)."""
        deadline = time.monotonic() + HANG_GUARD
        while not predicate():
            if time.monotonic() > deadline:
                self.fail(f"{what}: not within the {HANG_GUARD:.0f}s hang guard")
            time.sleep(0.02)

    def test_a_stopped_server_leaves_its_socket_lock_as_a_private_regular_file(self):
        server = subprocess.Popen(
            [self.sccache],
            env=dict(self.env, SCCACHE_START_SERVER="1", FAKE_SCCACHE_BEHAVIOUR="ok"),
            stdin=subprocess.DEVNULL,
        )
        self.addCleanup(server.wait)
        self.addCleanup(server.kill)
        self.wait_until(lambda: server.poll() is not None or answers(self.socket), "the fake server answers")
        self.assertIsNone(server.poll(), "the fake server exited before it answered")
        subprocess.run([self.sccache, "--stop-server"], env=self.env, stdin=subprocess.DEVNULL, check=True,
                       timeout=HANG_GUARD)
        self.assertEqual(server.wait(HANG_GUARD), 0)
        mode = os.lstat(self.socket + ".lock").st_mode
        self.assertTrue(stat.S_ISREG(mode), oct(mode))
        self.assertEqual(stat.S_IMODE(mode), 0o600)


if __name__ == "__main__":
    unittest.main()
