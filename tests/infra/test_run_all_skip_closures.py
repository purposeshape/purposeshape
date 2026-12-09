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

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from skip_closures_guard import Finding, FindingKind, audit, main, read_rows  # noqa: E402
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
    return "\n".join(f.line() for f in findings)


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
            Finding("test_under.sh", "scripts/under_dep.sh", FindingKind.UNCOVERED, None),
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
            Finding("test_root_art.sh", "dark-factory-orchestrator.yaml", FindingKind.UNCOVERED, None),
            audit(self.root, manifest),
        )

    def test_dot_dir_path_keeps_its_directory(self):
        fixture_repo(
            self.root,
            {
                "test_c.sh": 'cat "$REPO_ROOT/.cargo/config.toml"\n',
                ".cargo/config.toml": "[build]\n",
            },
        )
        manifest = write_manifest(self.root, "test_c.sh config.toml\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_c.sh", ".cargo/config.toml", FindingKind.UNCOVERED)],
            describe(findings),
        )

    def test_every_tracked_top_level_entry_anchors(self):
        fixture_repo(
            self.root,
            {
                "test_t.sh": 'cc -c "$REPO_ROOT/tree-sitter-reify/src/parser.c"\n'
                'grep -q x "$REPO_ROOT/CLAUDE.md"\n',
                "tree-sitter-reify/src/parser.c": "int x;\n",
                "CLAUDE.md": "x\n",
            },
        )
        manifest = write_manifest(self.root, "test_t.sh docs/u.md\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [
                Finding("test_t.sh", "CLAUDE.md", FindingKind.UNCOVERED),
                Finding("test_t.sh", "tree-sitter-reify/src/parser.c", FindingKind.UNCOVERED),
            ],
            describe(findings),
        )

    def test_declared_dirs_cover(self):
        fixture_repo(
            self.root,
            {
                "test_cov.sh": "#!/usr/bin/env bash\n"
                "bash scripts/a/b.sh\n"
                "ls gui/dist/\n",
            },
        )
        manifest = write_manifest(self.root, "test_cov.sh scripts gui/dist\n")
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def glob_fixture(self, reads_docs=True):
        files = {
            "test_g.sh": "#!/usr/bin/env bash\n"
            "bash scripts/a/b.sh\n" + ("cat docs/a.md\n" if reads_docs else ""),
            "scripts/a/b.sh": "#!/usr/bin/env bash\nexit 0\n",
        }
        if reads_docs:
            files["docs/a.md"] = "doc\n"
        fixture_repo(self.root, files)

    def test_glob_in_row_reported(self):
        self.glob_fixture()
        manifest = write_manifest(
            self.root, "test_g.sh scripts/* gui/dist docs/[ab].md tests/te?t_x.sh\n"
        )
        findings = audit(self.root, manifest)
        self.assertEqual(
            {f for f in findings if f.kind is FindingKind.GLOB_IN_ROW},
            {
                Finding("test_g.sh", "scripts/*", FindingKind.GLOB_IN_ROW),
                Finding("test_g.sh", "docs/[ab].md", FindingKind.GLOB_IN_ROW),
                Finding("test_g.sh", "tests/te?t_x.sh", FindingKind.GLOB_IN_ROW),
            },
            describe(findings),
        )

    def test_glob_in_row_fails_cli(self):
        self.glob_fixture(reads_docs=False)
        manifest = write_manifest(self.root, "test_g.sh scripts/*\n")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = main(["--infra-dir", str(self.root), "--manifest", str(manifest)])
        self.assertEqual(rc, 1, out.getvalue())
        self.assertIn("test_g.sh scripts/* glob-in-row", out.getvalue().splitlines())

    def test_dir_token_not_covered_by_a_file_beneath_it(self):
        fixture_repo(
            self.root,
            {
                "test_d.sh": "#!/usr/bin/env bash\n"
                'cat "$REPO_ROOT/docs/prds/$name.md"\n'
                'for f in "$REPO_ROOT"/crates/*; do :; done\n',
                "docs/prds/one.md": "doc\n",
                "crates/foo/bar.rs": "fn f() {}\n",
            },
        )
        manifest = write_manifest(self.root, "test_d.sh docs/prds/one.md crates/foo/bar.rs\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [
                Finding("test_d.sh", "crates/*", FindingKind.UNCOVERED),
                Finding("test_d.sh", "docs/prds", FindingKind.UNCOVERED),
            ],
            describe(findings),
        )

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
            [Finding("test_m.sh", "scripts/b.sh", FindingKind.UNCOVERED, "scripts/a.sh")],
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
            findings, [Finding("test_w.sh", "docs/x.md", FindingKind.UNCOVERED, None)], describe(findings)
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
            [Finding("test_w.sh", "scripts/tool.sh", FindingKind.UNCOVERED, "helper_mod.py")],
            describe(findings),
        )

    def test_plain_import_is_walked(self):
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "test_w.py": "import json, helper_mod as h\nh.f()\n",
                "helper_mod.py": 'TOOL = "scripts/tool.sh"\n\ndef f():\n    return TOOL\n',
                "scripts/tool.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_w.sh test_w.py helper_mod.py\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_w.sh", "scripts/tool.sh", FindingKind.UNCOVERED, "helper_mod.py")],
            describe(findings),
        )

    def test_package_import_resolves_to_init(self):
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "test_w.py": "from pkg import f\nf()\n",
                "pkg/__init__.py": 'TOOL = "scripts/tool.sh"\n\ndef f():\n    return TOOL\n',
                "scripts/tool.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_w.sh test_w.py pkg\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_w.sh", "scripts/tool.sh", FindingKind.UNCOVERED, "pkg/__init__.py")],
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
                Finding("test_a.sh", "scripts/runner_lib.sh", FindingKind.UNCOVERED, "run_all.sh"),
                Finding("test_b.sh", "scripts/runner_lib.sh", FindingKind.UNCOVERED, "run_all.sh"),
            ],
            describe(findings),
        )

    def test_script_dir_parent_resolves_against_referencing_dir(self):
        infra = self.root / "tests" / "infra"
        fixture_repo(
            self.root,
            {
                "tests/infra/test_m.sh": 'source "$SCRIPT_DIR/../helpers/x.sh"\n',
                "tests/helpers/x.sh": "true\n",
            },
        )
        manifest = write_manifest(infra, "test_m.sh docs/u.md\n")
        findings = audit(infra, manifest)
        self.assertEqual(
            findings,
            [
                Finding(
                    "test_m.sh", "tests/helpers/x.sh", FindingKind.UNCOVERED, "tests/infra/test_m.sh"
                )
            ],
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
            [Finding("test_m.sh", "hooks/h", FindingKind.UNCOVERED, "scripts/w.sh")],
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


class RowParsing(GuardCase):
    """read_rows parses the closures manifest as run_all.sh _ra_skip_read_closures does."""

    ROWS = (
        "test_m.sh docs/u.md\n"
        "    # test_m.sh scripts, an indented comment\n"
        "\t# a tab-indented comment\n"
        "\n"
        "test_m.sh scripts\n"
    )

    def test_indented_comments_skipped_and_last_row_wins(self):
        manifest = write_manifest(self.root, self.ROWS)
        self.assertEqual(read_rows(manifest), {"test_m.sh": ("scripts",)})

    def test_audit_reads_the_last_duplicate_row(self):
        fixture_repo(
            self.root,
            {"test_m.sh": "bash scripts/a.sh\n", "scripts/a.sh": "true\n"},
        )
        manifest = write_manifest(self.root, self.ROWS)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))


class ExclusionRecords(GuardCase):
    """`# AUDITED-NO-ROW <member> E<n> <reason>` lines in the closures manifest."""

    def setUp(self):
        super().setUp()
        fixture_repo(self.root, {"test_m.sh": "exit 0\n", "test_x.sh": "exit 0\n"})

    def test_well_formed_exclusion_of_unrowed_member_is_clean(self):
        manifest = write_manifest(
            self.root, "test_m.sh scripts\n# AUDITED-NO-ROW test_x.sh E2 runs the host curl\n"
        )
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def test_rowed_and_excluded_reported(self):
        manifest = write_manifest(
            self.root, "test_m.sh scripts\n# AUDITED-NO-ROW test_m.sh E2 runs the host curl\n"
        )
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings, [Finding("test_m.sh", "E2", FindingKind.ROWED_AND_EXCLUDED)], describe(findings)
        )

    def test_excluded_member_missing_reported(self):
        manifest = write_manifest(self.root, "# AUDITED-NO-ROW test_gone.sh E4 sweeps crates/\n")
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [Finding("test_gone.sh", "E4", FindingKind.EXCLUDED_MEMBER_MISSING)],
            describe(findings),
        )

    def test_malformed_exclusion_reported(self):
        manifest = write_manifest(
            self.root,
            "# AUDITED-NO-ROW lines (end of file) record each exclusion\n"
            "# AUDITED-NO-ROW test_x.sh E9 not a rubric class\n"
            "# AUDITED-NO-ROW test_m.sh E1\n",
        )
        findings = audit(self.root, manifest)
        self.assertEqual(
            findings,
            [
                Finding("lines", "_closures.manifest:1", FindingKind.MALFORMED_EXCLUSION),
                Finding("test_x.sh", "_closures.manifest:2", FindingKind.MALFORMED_EXCLUSION),
                Finding("test_m.sh", "_closures.manifest:3", FindingKind.MALFORMED_EXCLUSION),
            ],
            describe(findings),
        )


class LiteralExemptions(GuardCase):
    FIXTURE_WRITER = (
        "#!/usr/bin/env bash\n"
        'fx="$(mktemp -d)"\n'
        'mkdir -p "$fx/crates/reify-eval/src"\n'
        'echo "fn f() {}" > "$fx/crates/reify-eval/src/lib.rs"\n'
    )

    def literals(self, rows: str) -> Path:
        return write_manifest(self.root, "# fixture strings\n\n" + rows, "_literals.manifest")

    def test_literal_suppresses_matching_direct_token(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(findings, [], describe(findings))

    def test_unmatched_token_still_reported_with_literals(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER + "cat docs/real.md\n"})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(
            findings, [Finding("test_m.sh", "docs/real.md", FindingKind.UNCOVERED, None)], describe(findings)
        )

    def test_stale_literal_reported(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/* gui/old/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(
            findings, [Finding("test_m.sh", "gui/old/*", FindingKind.STALE_LITERAL, None)], describe(findings)
        )

    def test_orphan_literal_reported(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER})
        manifest = write_manifest(self.root, "test_m.sh scripts\ntest_gone.sh scripts\n")
        literals = self.literals(
            "test_m.sh crates/reify-eval/*\n"
            "test_unrowed.sh crates/a/*\n"
            "test_gone.sh crates/b/*\n"
        )
        findings = audit(self.root, manifest, literals)
        self.assertEqual(
            findings,
            [
                Finding("test_unrowed.sh", "crates/a/*", FindingKind.ORPHAN_LITERAL, None),
                Finding("test_gone.sh", "crates/b/*", FindingKind.ORPHAN_LITERAL, None),
            ],
            describe(findings),
        )

    def test_literal_cannot_shadow_code_file(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": 'bash "$REPO_ROOT/scripts/real.sh"\n',
                "scripts/real.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh docs/u.md\n")
        literals = self.literals("test_m.sh scripts/real.sh\n")
        findings = audit(self.root, manifest, literals)
        self.assertIn(
            Finding("test_m.sh", "scripts/real.sh", FindingKind.LITERAL_SHADOWS_CODE, None), findings
        )
        self.assertIn(Finding("test_m.sh", "scripts/real.sh", FindingKind.UNCOVERED, None), findings)

    def test_literals_do_not_apply_to_walked_code(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": self.FIXTURE_WRITER + "bash scripts/a.sh\n",
                "scripts/a.sh": 'bash "$REPO_ROOT/crates/reify-eval/gen.sh"\n',
                "crates/reify-eval/gen.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(
            findings,
            [Finding("test_m.sh", "crates/reify-eval/gen.sh", FindingKind.UNCOVERED, "scripts/a.sh")],
            describe(findings),
        )


class RealManifest(unittest.TestCase):
    CLOSURES = INFRA_DIR / "run-all-skip-closures.manifest"
    LITERALS = INFRA_DIR / "run-all-skip-literals.manifest"

    def test_real_manifests_have_no_findings(self):
        self.assertTrue(self.LITERALS.is_file(), f"{self.LITERALS} is missing")
        findings = audit(INFRA_DIR, self.CLOSURES, self.LITERALS)
        self.assertEqual(findings, [], "UNDER-DECLARED:\n" + describe(findings))


if __name__ == "__main__":
    unittest.main()
