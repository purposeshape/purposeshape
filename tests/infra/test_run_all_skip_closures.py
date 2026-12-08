#!/usr/bin/env python3
"""
test_run_all_skip_closures.py — the under-declaration guard over
tests/infra/run-all-skip-closures.manifest (task 9780; PRD §4.1, K3).

A closures row is unsound when it omits a tracked path its member depends on:
a change to that path leaves the closure byte-identical and the content-skip
engine in run_all.sh wrongly SKIPS the member. tests/infra/skip_closures_guard.py
reports every such omission it can see; these cases pin what it reports.

Each fixture is a hermetic git repo whose root IS the infra dir, so the guard's
repo-relative prefix is empty there and `tests/infra/` in the real checkout.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_skip_closures.sh.
"""

import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from skip_closures_guard import Finding, audit  # noqa: E402
from tree_under_test import scratch_git  # noqa: E402


def fixture_repo(root: Path, files: dict, executable=()) -> Path:
    """Write `files` (repo-relative path -> text) under root, commit them, return root."""
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        if rel in executable:
            path.chmod(0o755)
    scratch_git(root, "init", "-q")
    scratch_git(root, "add", "-A")
    scratch_git(root, "commit", "-q", "-m", "fixture")
    return root


def write_manifest(root: Path, rows: str, name="_closures.manifest") -> Path:
    path = root / name
    path.write_text(rows)
    return path


def describe(findings) -> str:
    return "\n".join(
        f"{f.member} {f.token} [{f.kind}]" + (f" via={f.via}" if f.via else "")
        for f in findings
    )


class GuardCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="skip-closures-guard-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)


class DirectScan(GuardCase):
    def test_reports_omitted_scripts_token(self):
        fixture_repo(
            self.root,
            {
                "test_under.sh": "#!/usr/bin/env bash\n"
                "source \"scripts/under_dep.sh\"\n"
                "exit 0\n",
            },
            executable=("test_under.sh",),
        )
        manifest = write_manifest(self.root, "test_under.sh docs/unrelated.md\n")
        self.assertIn(
            Finding("test_under.sh", "scripts/under_dep.sh", "uncovered", None),
            audit(self.root, manifest),
        )

    def test_reports_omitted_root_artifact(self):
        fixture_repo(
            self.root,
            {
                "test_root_art.sh": "#!/usr/bin/env bash\n"
                "grep verify_env dark-factory-orchestrator.yaml\n",
            },
        )
        manifest = write_manifest(self.root, "test_root_art.sh docs/unrelated.md\n")
        self.assertIn(
            Finding("test_root_art.sh", "dark-factory-orchestrator.yaml", "uncovered", None),
            audit(self.root, manifest),
        )

    def test_declared_glob_and_dir_cover(self):
        fixture_repo(
            self.root,
            {
                "test_cov.sh": "#!/usr/bin/env bash\n"
                "bash scripts/a/b.sh\n"
                "ls gui/dist/\n",
            },
        )
        manifest = write_manifest(self.root, "test_cov.sh scripts/* gui/dist\n")
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def test_member_without_file_is_not_guarded(self):
        fixture_repo(self.root, {"README": "fixture\n"})
        manifest = write_manifest(self.root, "test_absent.sh docs/unrelated.md\n")
        self.assertEqual(audit(self.root, manifest), [])


class RealManifest(unittest.TestCase):
    def test_real_manifest_has_no_findings(self):
        findings = audit(INFRA_DIR, INFRA_DIR / "run-all-skip-closures.manifest")
        self.assertEqual(findings, [], "UNDER-DECLARED:\n" + describe(findings))


if __name__ == "__main__":
    unittest.main()
