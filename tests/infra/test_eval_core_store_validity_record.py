#!/usr/bin/env python3
"""
test_eval_core_store_validity_record.py — the gate that fails when code a
formal-verification skill's check covers changes without the skill's coverage
record being re-confirmed.

A coverage record is a TOML file beside its skill: one [[file]] table per
covered file, with `path` (repo-root-relative), `blob` (the file's
`git hash-object` id when the check was last confirmed against it) and `what`
(what of the file the check describes). The gate fails while any listed file's
current id differs from its recorded one, and its report names the record, each
drifted file and how to read the change.

RecordAgainstAFixtureTree drives the checker on private temp trees, so the gate
is shown not to pass vacuously.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_eval_core_store_validity_record.sh, which
runs each class here as an assert of its own.
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]


# ── Fixture-tree tests ──────────────────────────────────────────────────────


def _git_blob(root, rel):
    """The id git gives `root/rel`, computed by this test, not by the module."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    return subprocess.run(
        ["git", "hash-object", "--", rel],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()


def _entry(path, blob, what="what the check describes of it"):
    return f"[[file]]\npath = '{path}'\nblob = '{blob}'\nwhat = '''{what}'''\n"


class RecordAgainstAFixtureTree(unittest.TestCase):
    """load_record, drifted and report on a small tree written by each test."""

    FILES = {
        "src/alpha.rs": "fn alpha() {}\n",
        "src/beta.rs": "fn beta() {}\n",
        "src/gamma/delta.rs": "fn delta() {}\n",
    }

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for rel, text in self.FILES.items():
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.root / rel).write_text(text)
        self.record_path = self.root / "skill" / "coverage.toml"
        self.record_path.parent.mkdir()
        self.ids = {rel: _git_blob(self.root, rel) for rel in self.FILES}
        self.write_record(self.ids)

    def write_record(self, ids):
        self.record_path.write_text(
            "# a fixture coverage record\n\n"
            + "\n".join(_entry(rel, blob) for rel, blob in ids.items())
        )

    def drifts(self):
        return drifted(self.root, load_record(self.record_path))

    def edit_by_one_character(self, rel):
        with open(self.root / rel, "a") as f:
            f.write("x")

    def test_a_record_that_agrees_with_its_tree_shows_no_drift(self):
        self.assertEqual(self.drifts(), ())

    def test_a_one_character_edit_is_drift_of_that_file_alone(self):
        self.edit_by_one_character("src/beta.rs")
        new_id = _git_blob(self.root, "src/beta.rs")
        self.assertNotEqual(new_id, self.ids["src/beta.rs"])

        drifts = self.drifts()

        self.assertEqual(len(drifts), 1, drifts)
        self.assertEqual(drifts[0].path, "src/beta.rs")
        self.assertEqual(drifts[0].recorded, self.ids["src/beta.rs"])
        self.assertEqual(drifts[0].current, new_id)

    def test_setting_the_drifted_file_s_blob_to_its_new_id_clears_the_drift(self):
        self.edit_by_one_character("src/beta.rs")
        self.assertEqual(len(self.drifts()), 1)

        self.write_record({**self.ids, "src/beta.rs": _git_blob(self.root, "src/beta.rs")})

        self.assertEqual(self.drifts(), ())

    def test_a_listed_file_that_is_gone_is_drift_with_no_current_id(self):
        (self.root / "src/gamma/delta.rs").unlink()

        drifts = self.drifts()

        self.assertEqual(len(drifts), 1, drifts)
        self.assertEqual(drifts[0].path, "src/gamma/delta.rs")
        self.assertEqual(drifts[0].recorded, self.ids["src/gamma/delta.rs"])
        self.assertIsNone(drifts[0].current)

    def test_the_report_names_the_record_and_each_drifted_file_with_both_ids(self):
        self.edit_by_one_character("src/alpha.rs")
        (self.root / "src/gamma/delta.rs").unlink()
        drifts = self.drifts()
        self.assertEqual(len(drifts), 2, drifts)

        text = report(self.record_path, drifts)

        self.assertIn(str(self.record_path), text)
        self.assertIn("src/alpha.rs", text)
        self.assertIn(self.ids["src/alpha.rs"], text)
        self.assertIn(_git_blob(self.root, "src/alpha.rs"), text)
        self.assertIn("src/gamma/delta.rs", text)
        self.assertIn(self.ids["src/gamma/delta.rs"], text)
        self.assertNotIn("src/beta.rs", text)

    def test_a_malformed_or_missing_record_is_refused_naming_what_is_wrong(self):
        alpha = self.ids["src/alpha.rs"]
        beta = self.ids["src/beta.rs"]
        cases = {
            "no [[file]] entries": ("# nothing listed\n", None),
            "not TOML": ("[[file]\npath = 'src/alpha.rs'\n", None),
            "a path listed twice": (
                _entry("src/alpha.rs", alpha) + _entry("src/alpha.rs", alpha),
                "src/alpha.rs",
            ),
            "a blob in upper case": (_entry("src/alpha.rs", alpha.upper()), alpha.upper()),
            "a blob too short": (_entry("src/alpha.rs", alpha[:12]), alpha[:12]),
            "no what": (
                f"[[file]]\npath = 'src/beta.rs'\nblob = '{beta}'\n",
                "src/beta.rs",
            ),
            "an empty what": (_entry("src/beta.rs", beta, what=""), "src/beta.rs"),
            "an absolute path": (_entry("/src/alpha.rs", alpha), "/src/alpha.rs"),
            "a path through ..": (
                _entry("src/../src/alpha.rs", alpha),
                "src/../src/alpha.rs",
            ),
        }
        for case, (text, offending) in cases.items():
            with self.subTest(case=case):
                self.record_path.write_text(text)
                with self.assertRaises(RecordError) as caught:
                    load_record(self.record_path)
                self.assertIn(offending or str(self.record_path), str(caught.exception))

    def test_a_record_file_that_does_not_exist_is_refused_naming_its_path(self):
        missing = self.root / "skill" / "no-such-coverage.toml"
        with self.assertRaises(RecordError) as caught:
            load_record(missing)
        self.assertIn(str(missing), str(caught.exception))


if __name__ == "__main__":
    unittest.main()
