#!/usr/bin/env python3
"""In-process unit oracle for scripts/jobserver-balancer.py.

The daemon's process-level behaviour (FIFO seeding, transfers under a live
poll loop, env validation by spawn) is tested by test_jobserver_balancer.sh.
This file loads the module once and calls its pure functions directly.

Stdlib unittest only: /usr/bin/python3, the interpreter the gate reaches, has
no pytest. Run directly or via the test_jobserver_balancer_units.sh wrapper.
"""

import fcntl
import importlib.util
import os
import struct
import sys
import tempfile
import termios
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
BALANCER = REPO_ROOT / "scripts" / "jobserver-balancer.py"


def _load_balancer():
    spec = importlib.util.spec_from_file_location("jobserver_balancer", BALANCER)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {BALANCER}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    # The module reads its configuration from env at import: scrub every
    # override so the default constants asserted below are the module's own.
    with mock.patch.dict(os.environ):
        for key in [k for k in os.environ if k.startswith("REIFY_JOBSERVER_")]:
            del os.environ[key]
        spec.loader.exec_module(module)
    return module


jb = _load_balancer()


def _fionread(fd):
    buf = struct.pack("i", 0)
    return struct.unpack("i", fcntl.ioctl(fd, termios.FIONREAD, buf))[0]


class TransferBurstTest(unittest.TestCase):
    def _fifo_pair(self, donor_tokens):
        tmp = tempfile.TemporaryDirectory(prefix="test-burst-")
        self.addCleanup(tmp.cleanup)
        fds = []
        for name in ("donor", "recipient"):
            path = os.path.join(tmp.name, name)
            os.mkfifo(path)
            fd = os.open(path, os.O_RDWR | os.O_NONBLOCK)
            self.addCleanup(os.close, fd)
            fds.append(fd)
        donor, recipient = fds
        os.write(donor, b"+" * donor_tokens)
        return donor, recipient

    def test_burst_larger_than_supply_drains_the_donor(self):
        donor, recipient = self._fifo_pair(5)
        before = _fionread(donor) + _fionread(recipient)
        moved = jb.transfer_burst(donor, recipient, 9)
        self.assertEqual(moved, 5)
        self.assertEqual(_fionread(donor), 0)
        self.assertEqual(_fionread(recipient), 5)
        self.assertEqual(_fionread(donor) + _fionread(recipient), before)

    def test_burst_smaller_than_supply_moves_exactly_max_count(self):
        donor, recipient = self._fifo_pair(6)
        before = _fionread(donor) + _fionread(recipient)
        moved = jb.transfer_burst(donor, recipient, 3)
        self.assertEqual(moved, 3)
        self.assertEqual(_fionread(donor), 3)
        self.assertEqual(_fionread(recipient), 3)
        self.assertEqual(_fionread(donor) + _fionread(recipient), before)

    def test_tokens_are_conserved_across_successive_bursts(self):
        donor, recipient = self._fifo_pair(4)
        moved = jb.transfer_burst(donor, recipient, 2)
        moved += jb.transfer_burst(donor, recipient, 2)
        self.assertEqual(moved, 4)
        self.assertEqual(_fionread(donor) + _fionread(recipient), 4)


if __name__ == "__main__":
    unittest.main()
