#!/usr/bin/env python3
"""
test_verify_test_counts.py — verify's test-count attestation for dark-factory's
verify cache (task 11975).

When dark-factory names a path in DF_VERIFY_TEST_COUNTS, a verify run that
executed every step of its plan writes there how many tests it selected and
how many it reported; dark-factory's verify cache records a tree green only
when the two agree. Pinned here, in process and through verify.py:

- the dark-factory contract the attestation module writes (its env name,
  schema, the counts' invariants and the atomic write);

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_test_counts.sh.
"""

import dataclasses
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from reify_verify import attestation  # noqa: E402
from reify_verify.attestation import TestCounts  # noqa: E402


class ScratchDir(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.dir = Path(scratch.name)


class TestAttestationContract(ScratchDir):
    """The file dark-factory reads: named by DF_VERIFY_TEST_COUNTS, exactly three fields, written whole."""

    def test_the_variable_and_the_schema(self):
        self.assertEqual(attestation.TEST_COUNTS_ENV, "DF_VERIFY_TEST_COUNTS")
        self.assertEqual(attestation.SCHEMA, "df.verify-test-counts/1")

    def test_counts_are_frozen_and_add(self):
        counts = TestCounts(3, 2)
        with self.assertRaises(dataclasses.FrozenInstanceError):
            counts.selected = 4
        self.assertEqual(TestCounts(3, 2) + TestCounts(4, 4), TestCounts(7, 6))
        self.assertEqual(TestCounts(0, 0) + TestCounts(1, 1), TestCounts(1, 1))

    def test_counts_dark_factory_would_refuse_are_never_built(self):
        cases = (
            ("a negative selection", -1, 0),
            ("a negative report", 2, -1),
            ("a float", 1.0, 1),
            ("a string", "1", 1),
            ("a bool selection", True, 1),
            ("a bool report", 1, False),
            ("None", None, 0),
            ("more reported than selected", 2, 3),
        )
        for label, selected, reported in cases:
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    TestCounts(selected, reported)
                message = str(raised.exception)
                self.assertIn(f"selected={selected!r}", message)
                self.assertIn(f"reported={reported!r}", message)

    def test_equal_and_short_reports_are_built(self):
        self.assertEqual((TestCounts(5, 5).selected, TestCounts(5, 5).reported), (5, 5))
        self.assertEqual((TestCounts(5, 4).selected, TestCounts(5, 4).reported), (5, 4))

    def test_the_file_holds_exactly_the_three_fields(self):
        path = self.dir / "counts.json"
        attestation.write(path, TestCounts(5, 4))
        self.assertEqual(
            json.loads(path.read_text(encoding="utf-8")),
            {"schema": "df.verify-test-counts/1", "selected": 5, "reported": 4},
        )
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_the_write_replaces_an_existing_file(self):
        path = self.dir / "counts.json"
        path.write_text("stale", encoding="utf-8")
        attestation.write(path, TestCounts(1, 1))
        self.assertEqual(json.loads(path.read_text(encoding="utf-8"))["selected"], 1)
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_a_directory_that_does_not_exist_is_an_error_and_creates_nothing(self):
        path = self.dir / "absent" / "counts.json"
        with self.assertRaises(OSError):
            attestation.write(path, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), [])

    def test_a_failed_replace_leaves_no_temporary_file(self):
        target = self.dir / "a-directory"
        target.mkdir()
        with self.assertRaises(OSError):
            attestation.write(target, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), ["a-directory"])
        self.assertEqual(os.listdir(target), [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
