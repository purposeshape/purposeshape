#!/usr/bin/env python3
"""Adoption ratchet on hand-written recursive walkers over reify_core::Type.

The discovered gate member is the sibling test_type_walker_adoption_ratchet.sh.
Contract: PRD docs/prds/v0_6/compiler-module-namespace.md §4 C7.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(INFRA_DIR))

import source_count_ratchet as scr  # noqa: E402

BASELINE_REL = "tests/infra/type-walker-ratchet-baseline.txt"
BASELINE = REPO_ROOT / BASELINE_REL
COUNTERS = (
    scr.Counter("hand_written_type_walkers", r"Type::Projection \{ base, \.\. \} => [a-z_]+\(base"),
)


def source_roots(root: Path) -> list[Path]:
    roots = sorted(src for src in root.glob("crates/*/src") if src.is_dir())
    if not roots:
        raise scr.RatchetInputError(f"{root / 'crates'}: no crates/*/src source root")
    return roots


def type_walker_ratchet(root: Path, baseline: Path) -> scr.Report:
    return scr.check(root, source_roots(root), COUNTERS, baseline)


WALKER_ARM = "        Type::Projection { base, .. } => f(base),\n"


def walker(name="f"):
    return f"fn {name}(t: &Type) -> bool {{\n    match t {{\n{WALKER_ARM}        _ => false,\n    }}\n}}\n"


class ScratchWorkspace(unittest.TestCase):
    """A per-test temp dir standing in for the repo root, laid out as crates/<crate>/src."""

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
        return self.write(BASELINE_REL, text)

    def report(self):
        return type_walker_ratchet(self.root, self.root / BASELINE_REL)

    def census(self):
        return scr.census(self.root, source_roots(self.root), COUNTERS)

    def hits(self):
        return [str(site) for site in self.census().hits["hand_written_type_walkers"]]


class CountingRules(ScratchWorkspace):

    def test_projection_base_recursion_arm_counts_at_its_line(self):
        self.write("crates/a/src/lib.rs", walker())
        self.assertEqual(self.hits(), ["crates/a/src/lib.rs:3"])

    def test_multi_argument_recursion_counts(self):
        self.write("crates/a/src/lib.rs",
                   "fn g() {\n    match t {\n"
                   "        Type::Projection { base, .. } => type_mentions_conflicted_param(base, conflicted),\n"
                   "    }\n}\n")
        self.assertEqual(self.hits(), ["crates/a/src/lib.rs:3"])

    def test_every_crate_source_root_is_scanned(self):
        self.write("crates/a/src/lib.rs", walker())
        self.write("crates/b/src/x.rs", "\n" + walker("g"))
        self.assertEqual(self.hits(), ["crates/a/src/lib.rs:3", "crates/b/src/x.rs:4"])

    def test_commented_arm_does_not_count(self):
        self.write("crates/a/src/lib.rs", "// Type::Projection { base, .. } => f(base),\n")
        self.assertEqual(self.hits(), [])

    def test_arm_outside_src_does_not_count(self):
        self.write("crates/a/src/lib.rs", "fn f() {}\n")
        for rel in ("crates/a/tests/t.rs", "crates/a/benches/b.rs", "crates/a/examples/e.rs"):
            self.write(rel, walker())
        self.assertEqual(self.hits(), [])

    def test_arm_in_cfg_test_child_is_skipped_and_reported(self):
        self.write("crates/a/src/lib.rs", "fn f() {}\n\n#[cfg(test)]\nmod tests;\n")
        self.write("crates/a/src/tests.rs", walker())
        census = self.census()
        self.assertEqual(census.hits["hand_written_type_walkers"], ())
        self.assertEqual(census.skipped, (
            scr.CfgTestChild("crates/a/src/tests.rs", scr.Site("crates/a/src/lib.rs", 4)),))


SEED_BASELINE = "# header\nhand_written_type_walkers 1\n"


class Verdicts(ScratchWorkspace):
    """The baseline is exact: growth and a stale row are both red."""

    def seed(self):
        self.write("crates/a/src/lib.rs", walker())
        self.write("crates/b/src/lib.rs", "fn g() {}\n")
        self.baseline(SEED_BASELINE)

    def single_violation(self):
        violations = self.report().violations
        self.assertEqual(len(violations), 1, violations)
        return violations[0]

    def assert_green(self):
        report = self.report()
        self.assertEqual(report.violations, (), "\n".join(report.violations))

    def test_seed_is_green_and_reports_its_count(self):
        self.seed()
        report = self.report()
        self.assertEqual(report.violations, ())
        self.assertEqual(report.count_lines, ("hand_written_type_walkers 1",))

    def test_added_walker_is_red_until_removed(self):
        self.seed()
        self.append("crates/b/src/lib.rs", walker("h"))
        violation = self.single_violation()
        for fragment in ("hand_written_type_walkers: 2 counted", "'hand_written_type_walkers 1'",
                         "crates/a/src/lib.rs:3", "crates/b/src/lib.rs:4"):
            self.assertIn(fragment, violation)
        self.write("crates/b/src/lib.rs", "fn g() {}\n")
        self.assert_green()

    def test_retired_walker_is_red_until_baseline_lowered(self):
        self.seed()
        self.write("crates/a/src/lib.rs", "fn f() {}\n")
        violation = self.single_violation()
        for fragment in ("'hand_written_type_walkers 1'", f"({BASELINE_REL}:2)",
                         "'hand_written_type_walkers 0'"):
            self.assertIn(fragment, violation)
        self.baseline("# header\nhand_written_type_walkers 0\n")
        self.assert_green()


class Inputs(ScratchWorkspace):

    def test_root_without_crate_source_roots_names_the_crates_dir(self):
        self.write("crates/a/tests/t.rs", walker())
        self.baseline(SEED_BASELINE)
        with self.assertRaises(scr.RatchetInputError) as caught:
            self.report()
        self.assertIn(str(self.root / "crates"), str(caught.exception))


class LiveTree(unittest.TestCase):

    def test_workspace_matches_committed_baseline(self):
        report = type_walker_ratchet(REPO_ROOT, BASELINE)
        tally = f"skipped {len(report.skipped)} #[cfg(test)] child files"
        print("\n" + "\n".join([*report.count_lines, tally]), file=sys.stderr, flush=True)
        self.assertEqual(report.violations, (), "\n".join(report.violations))


if __name__ == "__main__":
    unittest.main()
