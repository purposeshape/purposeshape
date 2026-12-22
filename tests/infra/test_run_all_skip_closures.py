#!/usr/bin/env python3
"""
test_run_all_skip_closures.py — the computed content-skip closures and the
manifest lint of tests/infra/skip_closures_guard.py (tasks 9780, 12224; PRD
merge-gate-riders §4.1, K3).

run_all.sh's content-skip engine skips a mapped member when no path of its
closure changed since the member last passed. The guard module computes each
rowed member's closure from the member's own source (closures(), and the
`--print-closures` CLI the engine reads), so every dependency the computation
follows (path tokens, script-dir references and the Python import forms the
guard's docstring lists) is covered by construction. These cases pin what a
closure contains, and what the manifest lint (audit()) still reports: globs
in rows, literal exemptions and exclusion records.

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
import unittest.mock
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from skip_closures_guard import IMPLICIT, Finding, FindingKind, audit, closures, main, read_rows  # noqa: E402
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

    def closure(self, member, manifest, literals=None, infra=None) -> tuple[str, ...]:
        computed = closures(infra or self.root, manifest, literals)
        self.assertIn(member, computed, f"no closure computed for {member}")
        return computed[member]

    def assert_in_closure(self, paths, member, manifest, literals=None, infra=None):
        got = self.closure(member, manifest, literals, infra)
        for path in paths:
            self.assertIn(path, got, f"{path} missing from {member}'s closure: {got}")

    def assert_not_in_closure(self, paths, member, manifest, literals=None, infra=None):
        got = self.closure(member, manifest, literals, infra)
        for path in paths:
            self.assertNotIn(path, got, f"{path} unexpectedly in {member}'s closure: {got}")


class DirectScan(GuardCase):
    def test_direct_scripts_token_in_closure(self):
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
        self.assert_in_closure(["scripts/under_dep.sh"], "test_under.sh", manifest)
        self.assertEqual(audit(self.root, manifest), [])

    def test_root_artifact_in_closure(self):
        fixture_repo(
            self.root,
            {
                "test_root_art.sh": "#!/usr/bin/env bash\n"
                "grep verify_env dark-factory-orchestrator.yaml\n",
            },
        )
        manifest = write_manifest(self.root, "test_root_art.sh docs/unrelated.md\n")
        self.assert_in_closure(["dark-factory-orchestrator.yaml"], "test_root_art.sh", manifest)

    def test_dot_dir_path_keeps_its_directory(self):
        fixture_repo(
            self.root,
            {
                "test_c.sh": 'cat "$REPO_ROOT/.cargo/config.toml"\n',
                ".cargo/config.toml": "[build]\n",
            },
        )
        manifest = write_manifest(self.root, "test_c.sh config.toml\n")
        self.assert_in_closure([".cargo/config.toml"], "test_c.sh", manifest)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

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
        self.assert_in_closure(["CLAUDE.md", "tree-sitter-reify/src/parser.c"], "test_t.sh", manifest)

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

    def test_dir_and_glob_tokens_of_direct_source_in_closure(self):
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
        self.assert_in_closure(["crates/*", "docs/prds"], "test_d.sh", manifest)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def test_glob_token_of_own_file_in_closure_verbatim(self):
        fixture_repo(
            self.root,
            {
                "test_g.sh": "#!/usr/bin/env bash\n"
                "for f in data/*.txt; do cat \"$f\"; done\n",
                "data/x.txt": "x\n",
            },
        )
        manifest = write_manifest(self.root, "test_g.sh\n")
        self.assert_in_closure(["data/*.txt"], "test_g.sh", manifest)

    def test_token_normalising_outside_the_repo_is_dropped(self):
        fixture_repo(
            self.root,
            {
                "test_n.sh": "#!/usr/bin/env bash\n"
                "cat scripts/../../x\n"
                "bash scripts/../tests/y.sh\n",
            },
        )
        manifest = write_manifest(self.root, "test_n.sh\n")
        got = self.closure("test_n.sh", manifest)
        self.assertIn("tests/y.sh", got)
        self.assertFalse([p for p in got if p.startswith("..") or "/../" in p or not p], got)

    def test_member_without_file_is_not_guarded(self):
        fixture_repo(self.root, {"README": "fixture\n"})
        manifest = write_manifest(self.root, "test_absent.sh docs/unrelated.md\n")
        self.assertEqual(audit(self.root, manifest), [])
        self.assertNotIn("test_absent.sh", closures(self.root, manifest))


class ClosureShape(GuardCase):
    def test_empty_row_gets_own_file_and_implicit(self):
        fixture_repo(self.root, {"test_e.sh": "exit 0\n", "test_unrowed.sh": "exit 0\n"})
        manifest = write_manifest(self.root, "test_e.sh\ntest_missing.sh scripts\n")
        computed = closures(self.root, manifest)
        self.assertEqual(computed, {"test_e.sh": tuple(sorted({"test_e.sh", *IMPLICIT}))})

    def test_runner_reach_in_every_rowed_closure(self):
        fixture_repo(
            self.root,
            {
                "test_helpers.sh": 'SCRIPT_DIR="$(dirname "$0")"\nsource "$SCRIPT_DIR/helper_dep.sh"\n',
                "helper_dep.sh": "true\n",
                "test_a.sh": "exit 0\n",
                "test_b.sh": "exit 0\n",
            },
        )
        manifest = write_manifest(self.root, "test_a.sh\ntest_b.sh docs/u.md\n")
        for member in ("test_a.sh", "test_b.sh"):
            self.assert_in_closure(["helper_dep.sh"], member, manifest)

    def test_declared_extras_in_closure(self):
        fixture_repo(self.root, {"test_x.sh": "exit 0\n"})
        manifest = write_manifest(self.root, "test_x.sh gui/dist/ extra/file.txt\n")
        self.assert_in_closure(["gui/dist", "extra/file.txt"], "test_x.sh", manifest)

    def test_closure_is_sorted_and_unique(self):
        fixture_repo(
            self.root,
            {"test_s.sh": "bash scripts/a.sh\nbash scripts/a.sh\n", "scripts/a.sh": "true\n"},
        )
        manifest = write_manifest(self.root, "test_s.sh scripts/a.sh test_s.sh\n")
        got = self.closure("test_s.sh", manifest)
        self.assertEqual(got, tuple(sorted(set(got))))

    def test_print_closures_round_trips(self):
        fixture_repo(
            self.root,
            {
                "test_a.sh": "bash scripts/a.sh\n",
                "test_b.sh": "for f in data/*.txt; do :; done\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\ncat docs/t.txt\n',
                "scripts/b.sh": "true\n",
                "docs/t.txt": "t\n",
                "data/x.txt": "x\n",
            },
        )
        manifest = write_manifest(self.root, "test_a.sh gui/dist\ntest_b.sh\n")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = main(["--print-closures", "--infra-dir", str(self.root), "--manifest", str(manifest)])
        self.assertEqual(rc, 0, out.getvalue())
        parsed: dict[str, list[str]] = {}
        for line in out.getvalue().splitlines():
            member, _, path = line.partition(" ")
            parsed.setdefault(member, []).append(path)
        self.assertEqual(
            {m: tuple(paths) for m, paths in parsed.items()}, closures(self.root, manifest)
        )

    def test_inherited_git_env_does_not_redirect_the_guard(self):
        # run_all.sh can run inside a merge hook, which exports GIT_DIR and GIT_INDEX_FILE
        # for the repository being merged; the guard must still read infra_dir's own repo.
        fixture_repo(self.root, {"test_g.sh": "bash scripts/g.sh\n", "scripts/g.sh": "true\n"})
        manifest = write_manifest(self.root, "test_g.sh\n")
        expected = closures(self.root, manifest)
        with tempfile.TemporaryDirectory(prefix="skip-closures-other-") as other:
            fixture_repo(Path(other), {"unrelated.sh": "true\n"})
            with unittest.mock.patch.dict(
                "os.environ",
                {"GIT_DIR": f"{other}/.git", "GIT_INDEX_FILE": f"{other}/.git/index", "GIT_WORK_TREE": other},
            ):
                self.assertEqual(closures(self.root, manifest), expected)


class CodeWalk(GuardCase):
    def test_sourced_lib_of_declared_script_in_closure(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\n',
                "scripts/b.sh": "true\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts/a.sh\n")
        self.assert_in_closure(["scripts/b.sh"], "test_m.sh", manifest)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

    def test_underscore_script_dir_ref_is_walked(self):
        # scripts/seed-warm-lane.sh and its kin spell the dir `$_SCRIPT_DIR`; docs/x_tool.txt is
        # named only inside x.sh, so it is in the closure only if x.sh was walked.
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": '_SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"\n'
                '"$_SCRIPT_DIR/x.sh"\nsource "${_SCRIPT_DIR}/y.sh"\n',
                "scripts/x.sh": "cat docs/x_tool.txt\n",
                "scripts/y.sh": "true\n",
                "docs/x_tool.txt": "x\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(
            ["scripts/x.sh", "scripts/y.sh", "docs/x_tool.txt"], "test_m.sh", manifest
        )

    def test_any_var_a_file_binds_to_its_bash_source_dir_is_walked(self):
        # esc-12224-1, the same class under other names: tests/infra/tree_sitter_test_lib.sh binds
        # _TS_LIB_DIR to its own dir and sources "$_TS_LIB_DIR/ts_outputs_manifest_lib.sh". A
        # binding with a `/..` suffix resolves against that ancestor, and a dir expression
        # followed by `/<f>` names <f> directly. docs/x_tool.txt is named only inside x.sh.
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/sub/a.sh\n",
                "scripts/sub/a.sh": '_A_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"\n'
                'UP="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"\n'
                'source "$_A_LIB_DIR/x.sh"\n'
                '"${UP}/y.sh"\n'
                '_lib="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/z.sh"\n',
                "scripts/sub/x.sh": "cat docs/x_tool.txt\n",
                "scripts/y.sh": "true\n",
                "scripts/sub/z.sh": "true\n",
                "docs/x_tool.txt": "x\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(
            ["scripts/sub/x.sh", "scripts/y.sh", "scripts/sub/z.sh", "docs/x_tool.txt"],
            "test_m.sh",
            manifest,
        )

    def test_py_sibling_is_direct_source(self):
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "test_w.py": 'open("docs/x.md").read()\n',
            },
        )
        manifest = write_manifest(self.root, "test_w.sh\n")
        self.assert_in_closure(["test_w.py", "docs/x.md"], "test_w.sh", manifest)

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
        manifest = write_manifest(self.root, "test_w.sh docs/u.md\n")
        self.assert_in_closure(["helper_mod.py", "scripts/tool.sh"], "test_w.sh", manifest)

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
        manifest = write_manifest(self.root, "test_w.sh docs/u.md\n")
        self.assert_in_closure(["helper_mod.py", "scripts/tool.sh"], "test_w.sh", manifest)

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
        manifest = write_manifest(self.root, "test_w.sh docs/u.md\n")
        self.assert_in_closure(["pkg/__init__.py", "scripts/tool.sh"], "test_w.sh", manifest)

    # Each import case below puts a distinct tool path in the submodule only, so the tool
    # path in the closure proves the submodule was WALKED, not merely named.
    def import_fixture(self, files: dict) -> Path:
        fixture_repo(
            self.root,
            {
                "test_w.sh": 'python3 "$SCRIPT_DIR/test_w.py"\n',
                "pkg/__init__.py": "",
                **files,
            },
        )
        return write_manifest(self.root, "test_w.sh\n")

    def test_dotted_import_walks_each_package_level(self):
        manifest = self.import_fixture(
            {
                "test_w.py": "import pkg.sub.leaf as leaf\nleaf.f()\n",
                "pkg/sub/__init__.py": 'A = "scripts/a.sh"\n',
                "pkg/sub/leaf.py": 'B = "scripts/b.sh"\n',
            }
        )
        self.assert_in_closure(
            ["pkg/__init__.py", "pkg/sub/__init__.py", "pkg/sub/leaf.py", "scripts/a.sh", "scripts/b.sh"],
            "test_w.sh",
            manifest,
        )

    def test_from_dotted_import_walks_the_submodule(self):
        manifest = self.import_fixture(
            {
                "test_w.py": "from pkg.sub import f\nf()\n",
                "pkg/sub.py": 'TOOL = "scripts/sub_tool.sh"\n',
            }
        )
        self.assert_in_closure(["pkg/sub.py", "scripts/sub_tool.sh"], "test_w.sh", manifest)

    def test_from_package_import_walks_imported_submodules(self):
        manifest = self.import_fixture(
            {
                "test_w.py": "from pkg import alpha, beta as b  # two submodules\n"
                "from pkg import (\n"
                "    gamma,\n"
                "    delta as d,  # aliased\n"
                ")\n"
                "from pkg import (epsilon)\n"
                "import zeta\n",
                "pkg/alpha.py": 'T = "scripts/alpha.sh"\n',
                "pkg/beta.py": 'T = "scripts/beta.sh"\n',
                "pkg/gamma.py": 'T = "scripts/gamma.sh"\n',
                "pkg/delta/__init__.py": 'T = "scripts/delta.sh"\n',
                "pkg/epsilon.py": 'T = "scripts/epsilon.sh"\n',
                "zeta.py": 'T = "scripts/zeta.sh"\n',
            }
        )
        self.assert_in_closure(
            [f"scripts/{name}.sh" for name in ("alpha", "beta", "gamma", "delta", "epsilon", "zeta")],
            "test_w.sh",
            manifest,
        )
        # Control: the paren list closed at `)`, so `import zeta` is not read as pkg/zeta.
        self.assert_not_in_closure(["pkg/zeta.py"], "test_w.sh", manifest)

    def test_relative_imports_resolve_against_the_importing_package(self):
        manifest = self.import_fixture(
            {
                "test_w.py": "from pkg import main\nmain.run()\n",
                "pkg/main.py": "from .knobs import K\nfrom . import util\nfrom ..top import t\n",
                "pkg/knobs.py": 'T = "scripts/knobs.sh"\n',
                "pkg/util.py": 'T = "scripts/util.sh"\n',
                "top.py": 'T = "scripts/top.sh"\n',
            }
        )
        self.assert_in_closure(
            ["pkg/knobs.py", "pkg/util.py", "top.py", "scripts/knobs.sh", "scripts/util.sh", "scripts/top.sh"],
            "test_w.sh",
            manifest,
        )

    def test_absolute_import_inside_a_package_resolves_from_its_root(self):
        # scripts/reify_verify's shape: a script beside a package whose modules import their
        # siblings absolutely (`from pkg.plan import ...`), resolved from the package's parent.
        fixture_repo(
            self.root,
            {
                "test_m.sh": "python3 scripts/entry.py\n",
                "scripts/entry.py": "from vpkg import cli\ncli.main()\n",
                "scripts/vpkg/__init__.py": "",
                "scripts/vpkg/cli.py": "from vpkg.plan import P\n",
                "scripts/vpkg/plan.py": 'T = "scripts/plan_tool.sh"\n',
            },
        )
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(
            ["scripts/vpkg/cli.py", "scripts/vpkg/plan.py", "scripts/plan_tool.sh"], "test_m.sh", manifest
        )

    def test_runner_code_deps_in_every_rowed_closure(self):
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
        for member in ("test_a.sh", "test_b.sh"):
            self.assert_in_closure(["scripts/runner_lib.sh"], member, manifest)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))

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
        self.assert_in_closure(
            ["tests/helpers/x.sh", "tests/infra/test_m.sh", "tests/infra/run_all.sh"],
            "test_m.sh",
            manifest,
            infra=infra,
        )

    # review:12224:796ecd9bb7d7 — a path walked code names, absent at HEAD, stays in the closure.
    def test_walk_keeps_missing_paths_and_ignores_comments(self):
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
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_not_in_closure(["scripts/c.sh"], "test_m.sh", manifest)
        self.assert_in_closure(
            ["scripts/walked.sh", "docs/y.md", "crates/z/missing.sh"], "test_m.sh", manifest
        )

    # review:12224:796ecd9bb7d7 — an untracked file walked code names is in the closure.
    def test_files_named_by_walked_code_in_closure(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/w.sh\n",
                "scripts/w.sh": "#!/usr/bin/env bash\n"
                'cat "$REPO_ROOT/docs/data.txt"\n'
                'ls "$REPO_ROOT/docs/sub"\n'
                "for f in docs/sub/*.txt; do :; done\n"
                "cat docs/untracked.txt\n"
                "# cat docs/commented.txt\n",
                "docs/data.txt": "d\n",
                "docs/sub/a.txt": "a\n",
                "docs/commented.txt": "c\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(["docs/data.txt", "docs/untracked.txt"], "test_m.sh", manifest)
        self.assert_not_in_closure(
            ["docs/sub", "docs/sub/*.txt", "docs/sub/a.txt", "docs/commented.txt"],
            "test_m.sh",
            manifest,
        )

    def delete_and_commit(self, *paths):
        scratch_git(self.root, "rm", "-q", *paths)
        scratch_git(self.root, "commit", "-q", "-m", "delete " + " ".join(paths))

    # review:12224:796ecd9bb7d7 — deleting a file walked code sources or reads is a delta.
    def test_walked_deletion_stays_in_closure(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\ncat docs/d.txt\n',
                "scripts/b.sh": "true\n",
                "docs/d.txt": "d\n",
            },
        )
        self.delete_and_commit("scripts/b.sh", "docs/d.txt")
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(["scripts/b.sh", "docs/d.txt"], "test_m.sh", manifest)

    # review:12224:796ecd9bb7d7 — a deleted file the member's own files source or import.
    def test_direct_refs_of_deleted_files_stay_in_closure(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": 'source "$SCRIPT_DIR/gone_lib.sh"\npython3 "$SCRIPT_DIR/test_m.py"\n',
                "test_m.py": "import gone_mod\ngone_mod.f()\n",
                "gone_lib.sh": "true\n",
                "gone_mod.py": "def f():\n    pass\n",
            },
        )
        self.delete_and_commit("gone_lib.sh", "gone_mod.py")
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(
            ["gone_lib.sh", "gone_mod.py", "gone_mod/__init__.py"], "test_m.sh", manifest
        )

    def test_repo_root_and_tracked_dirs_stay_out(self):
        # Control (yield guard): `$SCRIPT_DIR/..` and `$SCRIPT_DIR/../..` name directories, never
        # a file, so neither the repo root nor tests/ joins the closure.
        infra = self.root / "tests" / "infra"
        fixture_repo(
            self.root,
            {
                "tests/infra/test_m.sh": 'SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"\n'
                'REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"\n'
                'cd "$SCRIPT_DIR/.."\n',
                "tests/helpers/x.sh": "true\n",
            },
        )
        manifest = write_manifest(infra, "test_m.sh\n")
        self.assert_not_in_closure([".", "tests"], "test_m.sh", manifest, infra=infra)
        self.assert_in_closure(["tests/infra/test_m.sh"], "test_m.sh", manifest, infra=infra)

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
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(["scripts/w.sh", "hooks/h", "hooks/notes"], "test_m.sh", manifest)

    def test_cycle_terminates(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": "bash scripts/a.sh\n",
                "scripts/a.sh": 'source "$SCRIPT_DIR/b.sh"\n',
                "scripts/b.sh": 'source "${SCRIPT_DIR}/a.sh"\n',
            },
        )
        manifest = write_manifest(self.root, "test_m.sh\n")
        self.assert_in_closure(["scripts/a.sh", "scripts/b.sh"], "test_m.sh", manifest)
        findings = audit(self.root, manifest)
        self.assertEqual(findings, [], describe(findings))


class RowParsing(GuardCase):
    """read_rows parses the closures manifest: comments and blanks skipped, last row wins."""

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
        got = self.closure("test_m.sh", manifest)
        self.assertIn("scripts", got)
        self.assertNotIn("docs/u.md", got)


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
        self.assertNotIn("test_x.sh", closures(self.root, manifest))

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
    EXEMPTED = ("crates/reify-eval/src", "crates/reify-eval/src/lib.rs")

    def literals(self, rows: str) -> Path:
        return write_manifest(self.root, "# fixture strings\n\n" + rows, "_literals.manifest")

    def test_literal_removes_matching_direct_token_from_closure(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(findings, [], describe(findings))
        self.assert_not_in_closure(self.EXEMPTED, "test_m.sh", manifest, literals)
        self.assert_in_closure(self.EXEMPTED, "test_m.sh", manifest, self.literals(""))

    # review:12224:796ecd9bb7d7 — a literal exempts a TRACKED non-code file the member names too.
    def test_literal_removes_tracked_data_token_from_closure(self):
        fixture_repo(
            self.root,
            {
                "test_m.sh": self.FIXTURE_WRITER + 'printf "x\\n" > "$fx/docs/fixture-notes.txt"\n',
                "docs/fixture-notes.txt": "notes\n",
            },
        )
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/* docs/fixture-notes.txt\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(findings, [], describe(findings))
        self.assert_not_in_closure(["docs/fixture-notes.txt"], "test_m.sh", manifest, literals)
        self.assert_in_closure(["docs/fixture-notes.txt"], "test_m.sh", manifest, self.literals(""))

    def test_unmatched_token_stays_in_closure_with_literals(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER + "cat docs/real.md\n"})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(findings, [], describe(findings))
        self.assert_in_closure(["docs/real.md"], "test_m.sh", manifest, literals)
        self.assert_not_in_closure(self.EXEMPTED, "test_m.sh", manifest, literals)

    def test_stale_literal_reported(self):
        fixture_repo(self.root, {"test_m.sh": self.FIXTURE_WRITER})
        manifest = write_manifest(self.root, "test_m.sh scripts\n")
        literals = self.literals("test_m.sh crates/reify-eval/* gui/old/*\n")
        findings = audit(self.root, manifest, literals)
        self.assertEqual(
            findings, [Finding("test_m.sh", "gui/old/*", FindingKind.STALE_LITERAL)], describe(findings)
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
                Finding("test_unrowed.sh", "crates/a/*", FindingKind.ORPHAN_LITERAL),
                Finding("test_gone.sh", "crates/b/*", FindingKind.ORPHAN_LITERAL),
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
        self.assertEqual(
            findings,
            [Finding("test_m.sh", "scripts/real.sh", FindingKind.LITERAL_SHADOWS_CODE)],
            describe(findings),
        )
        self.assert_in_closure(["scripts/real.sh"], "test_m.sh", manifest, literals)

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
        self.assertEqual(findings, [], describe(findings))
        self.assert_in_closure(["crates/reify-eval/gen.sh"], "test_m.sh", manifest, literals)


class RealManifest(unittest.TestCase):
    CLOSURES = INFRA_DIR / "run-all-skip-closures.manifest"
    LITERALS = INFRA_DIR / "run-all-skip-literals.manifest"

    def test_real_manifests_have_no_findings(self):
        self.assertTrue(self.LITERALS.is_file(), f"{self.LITERALS} is missing")
        findings = audit(INFRA_DIR, self.CLOSURES, self.LITERALS)
        self.assertEqual(findings, [], "FINDINGS:\n" + describe(findings))

    def test_every_rowed_member_gets_a_closure(self):
        rowed = {m for m in read_rows(self.CLOSURES) if (INFRA_DIR / m).is_file()}
        self.assertTrue(rowed, "the real closures manifest has no rowed member")
        computed = closures(INFRA_DIR, self.CLOSURES, self.LITERALS)
        self.assertEqual(set(computed), rowed)
        for member, paths in computed.items():
            self.assertIn(f"tests/infra/{member}", paths)


if __name__ == "__main__":
    unittest.main()
