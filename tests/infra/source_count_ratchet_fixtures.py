"""Hermetic scratch-tree fixture shared by the suites built on
tests/infra/source_count_ratchet.py: a per-test temp dir standing in for the
repo root, with the file helpers every member's hermetic cases use.

Not a test module (no test_ prefix), so no runner collects it.
"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path


class ScratchRoot(unittest.TestCase):
    """A per-test temp dir standing in for the repo root. Paths are root-relative.
    A subclass names its member's committed baseline in BASELINE_REL and adds the
    member-specific report and census helpers."""

    BASELINE_REL: str

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def append(self, rel, text):
        path = self.root / rel
        path.write_text(path.read_text(encoding="utf-8") + text, encoding="utf-8")

    def baseline(self, text):
        return self.write(self.BASELINE_REL, text)
