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


class CodeWalk(GuardCase):
    def test_sourced_lib_of_declared_script_is_required(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\n',
                "scripts/b.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts/a.sh\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_m.sh", "scripts/b.sh", "uncovered", "scripts/a.sh")],
            describe(findings),
        )

    def test_py_sibling_is_direct_source(self):
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "test_w.py": 'open("docs/x.md").read()\n',
            },
        )
        manifest = write_manifest(self.root, "test_w.sh test_w.py\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings, [Finding("test_w.sh", "docs/x.md", "uncovered", None)], describe(findings)
        )

    def test_python_helper_import_is_walked(self):
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "test_w.py": "from helper_mod import f\nf()\n",
                "helper_mod.py": 'TOOL = "scripts/tool.sh"\n\ndef f():\n    return TOOL\n',
                "scripts/tool.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_w.sh test_w.py helper_mod.py\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_w.sh", "scripts/tool.sh", "uncovered", "helper_mod.py")],
            describe(findings),
        )

    def test_runner_code_deps_required_for_every_row(self):
        fixture_repo(
            self.root,
            {
                "run_all.sh": 'source "$REPO_ROOT/scripts/runner_lib.sh"\n',
                "scripts/runner_lib.sh": "true\n",
                "test_a.sh": "exit 0\n",
                "test_b.sh": "exit 0\n",
            },
        )
        manifest = write_manifest(self.root, "test_a.sh docs/u.md\ntest_b.sh docs/u.md\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [
                Finding("test_a.sh", "scripts/runner_lib.sh", "uncovered", "run_all.sh"),
                Finding("test_b.sh", "scripts/runner_lib.sh", "uncovered", "run_all.sh"),
            ],
            describe(findings),
        )

    def test_script_dir_parent_resolves_against_referencing_dir(self):
        infra = self.root / "tests" / "infra"
        fixture_repo(
            self.root,
            {
                "tests/infra/test_m.sh": 'source "$SCRIPT_DIR/../../scripts/lib.sh"\n',
                "scripts/lib.sh": "true\n",
            },
        )
        manifest = write_manifest(infra, "test_m.sh docs/u.md\n")
        findings = audit(infra, manifest)
        self.assertEqual(
            findings,
            [Finding("test_m.sh", "scripts/lib.sh", "uncovered", "tests/infra/test_m.sh")],
            describe(findings),
        )

    def test_walk_ignores_comments_and_data_tokens(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/walked.sh\n",
                "scripts/walked.sh": "#!/usr/bin/env bash\n"
                "  # the old version was scripts/c.sh\n"
                "cat docs/y.md\n"
                "bash crates/z/missing.sh\n",
                "scripts/c.sh": "true\n",
                "docs/y.md": "data\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts/walked.sh\n")
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def test_executable_without_extension_is_code(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/w.sh\n",
                "scripts/w.sh": '"$REPO_ROOT/hooks/h"\ncat "$REPO_ROOT/hooks/notes"\n',
                "hooks/h": "#!/usr/bin/env bash\ntrue\n",
                "hooks/notes": "data\n",
            },
            executable=("hooks/h",),
        )
        manifest = write_manifest(self.root, "test_m.sh scripts/w.sh\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_m.sh", "hooks/h", "uncovered", "scripts/w.sh")],
            describe(findings),
        )

    def test_cycle_terminates(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\n',
                "scripts/b.sh": 'source "${SCRIPT_DIR}/a.sh"\n',
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts/a.sh scripts/b.sh\n")
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))


class RealManifest(unittest.TestCase):
    def test_real_manifest_has_no_findings(self):
        findings = audit(INFRA_DIR, INFRA_DIR / "run-all-skip-closures.manifest")
        self.assertEqual(findings, [], "UNDER-DECLARED:\n" + describe(findings))


if __name__ == "__main__":
    unittest.main()
