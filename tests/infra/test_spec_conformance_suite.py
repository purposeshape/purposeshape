#!/usr/bin/env python3
"""
test_spec_conformance_suite.py — the spec-conformance suite's merge-time
checks that no cargo test target can make (task 6909; PRD
docs/prds/v0_6/spec-conformance-suite.md, leaf θ).

Four legs, each a class:

  1. TestAnchorLintAtBranchScope — scripts/spec-anchor-lint.sh over the real
     tree with an explicit `--base`: HEAD while a merge is in progress
     (MERGE_HEAD exists), else `git merge-base main HEAD`, failing closed when
     neither resolves. Rule 5 (an anchor deleted without a tombstone) needs a
     "before" side; the lint's own default, HEAD, is the working tree's own
     commit, so a committed deletion would compare against itself. A
     self-check shows the lint reds such a deletion in a mini repo.
  2. TestPspecOverTheRealTree — `reify-audit --pattern PSPEC` over the real
     tree exits 0 and reports no High. Task statuses are left unavailable
     (`--tasks-file []`, no `--statuses-file`), so the baseline-liveness lane
     stays PTODO's, whose gate owns the live status read.
  3. TestPspecSeededFire — PSPEC over committed mini repos: a dangling cite
     and a tombstoned cite each exit non-zero with a High naming the id, and
     the clean control exits 0.
  4. TestHeavyPartition — probe (c), read from scripts/heavy-test-filter-lib.sh's
     REIFY_HEAVY_NEXTEST_FILTER: no atom selects the conformance crate's
     real_corpus binary, so the merge gate's ordinary (negated-filter) nextest
     pass runs the fast tier, and the heavy_tier binary's atom is present.

This file runs no cargo test: the fast tier runs in the ordinary nextest pass,
which the spec-coupling arm of scripts/reify_verify/scope.py schedules for
every spec or tombstone edit.

The reify-audit binary is REIFY_AUDIT_BIN (default target/release/reify-audit)
passed through scripts/reify-audit-freshness.sh's
`reify_audit_guard <bin> rebuild-budget-safe`, as the other reify-audit gates
do. A present binary that the guard could not vouch for and that predates
PSPEC skips legs 2 and 3; an absent binary fails them. A run in which no leg
executed exits 1 rather than reporting green.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_spec_conformance_suite.sh.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from functools import lru_cache
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from reify_audit_findings import parse_findings  # noqa: E402
from tree_under_test import NO_HOOKS, scratch_git  # noqa: E402
from verify_ledger_env import hermetic_env  # noqa: E402

ANCHOR_LINT = REPO_ROOT / "scripts" / "spec-anchor-lint.sh"
FRESHNESS_LIB = REPO_ROOT / "scripts" / "reify-audit-freshness.sh"
HEAVY_FILTER_LIB = REPO_ROOT / "scripts" / "heavy-test-filter-lib.sh"
DEFAULT_AUDIT_BIN = REPO_ROOT / "target" / "release" / "reify-audit"
SPEC = "docs/reify-language-spec.md"
TOMBSTONES = "docs/reify-language-spec.tombstones"
CONFORMANCE = "crates/reify-spec-conformance"
SECTION_DIR = f"{CONFORMANCE}/fixtures/9.2"
CONFORMANCE_PACKAGE = "reify-spec-conformance"
FAST_TIER_BINARY = "real_corpus"
HEAVY_TIER_ATOM = f"(package({CONFORMANCE_PACKAGE}) & binary(heavy_tier))"
TRANSIENT_CODES = frozenset({101, 134, 137, 139})
HANG_GUARD_SECS = 1800

MINI_SPEC = """\
# Spec

## 9. Semantics

<!-- sc-anchor: sc-000001 -->
### 9.2 `undef` Semantics

<!-- sc-anchor: sc-000002 -->
A paragraph the suite cites.
"""
MINI_SPEC_WITHOUT_PARAGRAPH = """\
# Spec

## 9. Semantics

<!-- sc-anchor: sc-000001 -->
### 9.2 `undef` Semantics
"""
DELETED_ANCHOR = "sc-000002"
RETIRED_ANCHOR = "sc-0dead0"
DANGLING_ANCHOR = "sc-999999"
MINI_TOMBSTONES = f"{RETIRED_ANCHOR} 2026-08-27 retired for the test\n"

LEGS_RAN: set[str] = set()


def ran(leg):
    LEGS_RAN.add(leg)


def run(argv, cwd=REPO_ROOT, env=None):
    return subprocess.run(
        argv,
        cwd=cwd,
        env=hermetic_env() if env is None else env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=HANG_GUARD_SECS,
    )


def report(proc):
    return f"rc={proc.returncode}\n--- stdout ---\n{proc.stdout}\n--- stderr ---\n{proc.stderr}"


def real_git(*args):
    return run(["git", "-C", str(REPO_ROOT), *NO_HOOKS, *args])


def lint_base():
    """HEAD while a merge is in progress, else the merge base with main; None when neither resolves."""
    if real_git("rev-parse", "-q", "--verify", "MERGE_HEAD").returncode == 0:
        head = real_git("rev-parse", "--verify", "HEAD")
        return head.stdout.strip() if head.returncode == 0 else None
    found = real_git("merge-base", "main", "HEAD")
    return found.stdout.strip() if found.returncode == 0 and found.stdout.strip() else None


def anchor_lint(repo_root, base):
    return run(["bash", str(ANCHOR_LINT), "--repo-root", str(repo_root), "--base", base])


def write(root, rel, text):
    path = Path(root) / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def commit_all(root):
    scratch_git(root, "init", "-q", "-b", "main")
    scratch_git(root, "add", "-A")
    scratch_git(root, "commit", "-q", "-m", "spec-conformance suite fixture")


def fixture(anchors):
    return (
        "// a spec-conformance suite fixture\n"
        f"//@ anchors: {anchors}\n"
        "//@ tier: fast\n//@ driver: check\n//@ mode: accept\n"
        "let x = 1\n"
    )


def conformance_mini_repo(root, extra=()):
    """A committed mini repo: spec, tombstones, empty waivers and baseline, a clean fixture, and `extra` (name, anchors) fixtures."""
    write(root, SPEC, MINI_SPEC)
    write(root, TOMBSTONES, MINI_TOMBSTONES)
    write(root, f"{CONFORMANCE}/coverage-waivers.txt", "# no waivers\n")
    write(root, f"{CONFORMANCE}/divergence-baseline.txt", "# no rows\n")
    write(root, f"{SECTION_DIR}/clean.ri", fixture("sc-000001, sc-000002"))
    for name, anchors in extra:
        write(root, f"{SECTION_DIR}/{name}.ri", fixture(anchors))
    commit_all(root)


# ---------------------------------------------------------------------------
# The reify-audit binary
# ---------------------------------------------------------------------------


class AuditBinary:
    def __init__(self, path, guard, knows_pspec):
        self.path = path
        self.guard = guard
        self.knows_pspec = knows_pspec

    def usable_or_skip(self, case):
        """Fail when no usable binary exists; skip when an unvouched binary predates PSPEC."""
        if not self.path.is_file():
            case.fail(
                f"reify-audit is absent at {self.path} after reify_audit_guard "
                f"rebuild-budget-safe:\n{report(self.guard)}"
            )
        if self.knows_pspec:
            return
        if self.guard.returncode == 0:
            case.fail(f"{self.path} passed the freshness guard but does not know --pattern PSPEC")
        case.skipTest(
            f"{self.path} predates PSPEC and the freshness guard could not rebuild it "
            f"(rc={self.guard.returncode}); the merge gate's pre-built binary runs this leg"
        )

    def audit(self, project_root, aux):
        tasks, runs_db = Path(aux) / "tasks.json", Path(aux) / "runs.db"
        tasks.write_text("[]", encoding="utf-8")
        runs_db.write_bytes(b"")
        argv = [
            str(self.path), "--pattern", "PSPEC", "--no-jcodemunch",
            "--project-root", str(project_root),
            "--tasks-file", str(tasks), "--runs-db", str(runs_db),
        ]
        for _ in range(3):
            proc = run(argv, cwd=project_root)
            if proc.returncode not in TRANSIENT_CODES:
                break
        return proc


@lru_cache(maxsize=1)
def audit_binary():
    path = Path(os.environ.get("REIFY_AUDIT_BIN") or DEFAULT_AUDIT_BIN)
    guard = run(
        ["bash", "-c", 'source "$1" && reify_audit_guard "$2" rebuild-budget-safe "$3"',
         "reify-audit-guard", str(FRESHNESS_LIB), str(path), str(REPO_ROOT)],
        env=hermetic_env(),
    )
    knows = False
    if path.is_file():
        helped = run([str(path), "--help"])
        pattern_lines = [line for line in (helped.stdout + helped.stderr).splitlines() if "--pattern" in line]
        knows = any("PSPEC" in re.split(r"[|\s,]+", line) for line in pattern_lines)
    return AuditBinary(path, guard, knows)


def findings_or_fail(case, proc):
    findings = parse_findings(proc.stderr)
    case.assertIsNotNone(findings, f"no findings array on stderr\n{report(proc)}")
    return [f for f in findings if f.get("pattern") == "PSpec"]


# ---------------------------------------------------------------------------
# Leg 1: the anchor lint at branch scope
# ---------------------------------------------------------------------------


class TestAnchorLintAtBranchScope(unittest.TestCase):
    def test_the_real_tree_is_clean_against_its_base(self):
        base = lint_base()
        self.assertIsNotNone(
            base,
            "neither MERGE_HEAD nor `git merge-base main HEAD` resolves: the lint has no "
            "base to compare a deletion against, and this leg refuses to guess one",
        )
        proc = anchor_lint(REPO_ROOT, base)
        ran("anchor-lint")
        self.assertEqual(proc.returncode, 0, f"spec-anchor-lint.sh --base {base}\n{report(proc)}")

    def test_self_check_a_deletion_without_a_tombstone_reds_against_head(self):
        with tempfile.TemporaryDirectory() as root:
            write(root, SPEC, MINI_SPEC)
            write(root, TOMBSTONES, MINI_TOMBSTONES)
            commit_all(root)
            control = anchor_lint(root, "HEAD")
            self.assertEqual(control.returncode, 0, f"premise: the committed mini spec is clean\n{report(control)}")
            write(root, SPEC, MINI_SPEC_WITHOUT_PARAGRAPH)
            deleted = anchor_lint(root, "HEAD")
        ran("anchor-lint")
        self.assertNotEqual(deleted.returncode, 0, f"a deleted anchor with no tombstone\n{report(deleted)}")
        self.assertIn(DELETED_ANCHOR, deleted.stdout + deleted.stderr, report(deleted))


# ---------------------------------------------------------------------------
# Leg 2: PSPEC over the real tree
# ---------------------------------------------------------------------------


class TestPspecOverTheRealTree(unittest.TestCase):
    def test_pspec_exits_zero_with_no_high(self):
        binary = audit_binary()
        binary.usable_or_skip(self)
        with tempfile.TemporaryDirectory() as aux:
            proc = binary.audit(REPO_ROOT, aux)
        ran("pspec-real-tree")
        highs = [f for f in findings_or_fail(self, proc) if f.get("severity") == "High"]
        self.assertEqual(highs, [], report(proc))
        self.assertEqual(proc.returncode, 0, report(proc))


# ---------------------------------------------------------------------------
# Leg 3: PSPEC seeded fire
# ---------------------------------------------------------------------------


class TestPspecSeededFire(unittest.TestCase):
    def audit_mini(self, extra):
        binary = audit_binary()
        binary.usable_or_skip(self)
        with tempfile.TemporaryDirectory() as root, tempfile.TemporaryDirectory() as aux:
            conformance_mini_repo(root, extra)
            proc = binary.audit(root, aux)
        ran("pspec-seeded-fire")
        return proc, findings_or_fail(self, proc)

    def assert_fires(self, name, anchor, kind):
        proc, findings = self.audit_mini([(name, anchor)])
        self.assertEqual(proc.returncode, 1, f"one High\n{report(proc)}")
        highs = [f for f in findings if f.get("severity") == "High"]
        self.assertEqual([f.get("kind") for f in highs], [kind], report(proc))
        self.assertEqual(highs[0].get("subject_key"), f"{SECTION_DIR}/{name}.ri", report(proc))
        self.assertIn(anchor, json.dumps(highs[0]), f"the finding names {anchor}\n{report(proc)}")

    def test_a_dangling_cite_reds_naming_the_id(self):
        self.assert_fires("dangling", DANGLING_ANCHOR, "dangling-anchor-cite")

    def test_a_tombstoned_cite_reds_naming_the_id(self):
        self.assert_fires("tombstoned", RETIRED_ANCHOR, "tombstoned-anchor-cite")

    def test_the_clean_control_is_green(self):
        proc, findings = self.audit_mini([])
        self.assertEqual([f for f in findings if f.get("severity") == "High"], [], report(proc))
        self.assertEqual(proc.returncode, 0, report(proc))


# ---------------------------------------------------------------------------
# Leg 4: probe (c), the heavy partition
# ---------------------------------------------------------------------------

ATOM_CLAUSE = re.compile(r"\b(package|binary)\(([^()]*)\)")


def heavy_atoms():
    proc = run(
        ["bash", "-c", 'source "$1" && printf "%s" "$REIFY_HEAVY_NEXTEST_FILTER"',
         "heavy-filter", str(HEAVY_FILTER_LIB)]
    )
    if proc.returncode != 0 or not proc.stdout.strip():
        raise AssertionError(f"REIFY_HEAVY_NEXTEST_FILTER is unreadable\n{report(proc)}")
    return [atom.strip() for atom in proc.stdout.split(" | ")]


def selects(atom, package, binary):
    """The atom's package and binary clauses admit (package, binary); an absent clause admits anything."""
    clauses = dict(ATOM_CLAUSE.findall(atom))
    return clauses.get("package", package) == package and clauses.get("binary", binary) == binary


class TestHeavyPartition(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.atoms = heavy_atoms()

    def test_premise_the_filter_parses_into_atoms(self):
        ran("heavy-partition")
        self.assertGreater(len(self.atoms), 1, self.atoms)
        for atom in self.atoms:
            self.assertTrue(atom.startswith("(") and atom.endswith(")"), atom)
            self.assertIn("package", dict(ATOM_CLAUSE.findall(atom)), atom)

    def test_no_atom_selects_the_fast_tier(self):
        ran("heavy-partition")
        selecting = [a for a in self.atoms if selects(a, CONFORMANCE_PACKAGE, FAST_TIER_BINARY)]
        self.assertEqual(
            selecting, [],
            "the fast tier must run in the merge gate's ordinary nextest pass, outside the heavy filter",
        )

    def test_the_heavy_tier_atom_is_present(self):
        ran("heavy-partition")
        self.assertIn(HEAVY_TIER_ATOM, self.atoms)


def main():
    result = unittest.main(verbosity=2, exit=False).result
    if not LEGS_RAN:
        print(
            "test_spec_conformance_suite.py: NO leg executed — refusing to report green",
            file=sys.stderr,
        )
        sys.exit(1)
    print(f"legs executed: {', '.join(sorted(LEGS_RAN))}", file=sys.stderr)
    sys.exit(0 if result.wasSuccessful() else 1)


if __name__ == "__main__":
    main()
