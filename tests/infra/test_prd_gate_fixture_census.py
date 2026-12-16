#!/usr/bin/env python3
"""
test_prd_gate_fixture_census.py — stdlib unittest for
scripts/prd-gate-fixture-census.py.

The census decides, for every TRACKED tests/prd-gate/fixtures/ .ri, whether
it is referenced (by a probe set, a *.rs, the GUI pin file or a doc under
docs/), kept with a reason in the keep-list, or an orphan. These tests drive
the CLI as a subprocess, its public seam, against throwaway git repos built
under tempfile dirs. They never read the real tree: the census is a report,
not a merge gate (tests/prd-gate/README.md).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered
member is the thin wrapper tests/infra/test_prd_gate_fixture_census.sh, which
invokes this file.

GIT ISOLATION: every git call and every census spawn gets an environment with
the census's own GIT_ENV_SCRUBBED list stripped (imported, not restated), and
with the global and system git config switched off. Nothing here points any
GIT_* variable at a real checkout; the hostile-environment case points
GIT_INDEX_FILE at a SEPARATE throwaway repo only.
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS_DIR = REPO_ROOT / "scripts"
CENSUS = SCRIPTS_DIR / "prd-gate-fixture-census.py"

# The census's filename is hyphenated, so it is loaded by path.
_spec = importlib.util.spec_from_file_location("prd_gate_fixture_census", CENSUS)
_census_module = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_census_module)
_SCRUBBED = _census_module.GIT_ENV_SCRUBBED

FIX = "tests/prd-gate/fixtures"
KEEP_LIST = "tests/prd-gate/fixtures-keep-list.toml"
GUI_PIN = "gui/src/__tests__/reifyGrammarCorpus.expected-clean.json"

RI_SOURCE = "part Box {\n}\n"


def clean_env():
    env = dict(os.environ)
    for name in _SCRUBBED:
        env.pop(name, None)
    env["GIT_CONFIG_GLOBAL"] = os.devnull
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    return env


class FixtureRepo:
    """A throwaway git repo. The census reads the index, so `stage()` is
    enough; nothing is committed."""

    def __init__(self, root):
        self.root = Path(root)
        self.root.mkdir(parents=True)
        self.git("init", "-q")

    def git(self, *args):
        subprocess.run(
            ["git", "-C", str(self.root), *args],
            env=clean_env(), check=True, capture_output=True, text=True,
        )

    def write(self, rel, content=RI_SOURCE):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def stage(self):
        self.git("add", "-A")


def run_census(repo_root, *extra, env=None):
    return subprocess.run(
        [sys.executable, str(CENSUS), "--repo", str(repo_root), *extra],
        env=clean_env() if env is None else env,
        capture_output=True, text=True,
    )


def finding_lines(stdout):
    prefixes = ("orphan: ", "dangling keep entry: ", "stale keep entry: ")
    return [line for line in stdout.splitlines() if line.startswith(prefixes)]


class CensusCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="prd-gate-census-")
        self.addCleanup(self._tmp.cleanup)
        self.repo = FixtureRepo(Path(self._tmp.name) / "repo")

    def census(self, *extra, env=None):
        return run_census(self.repo.root, *extra, env=env)

    def assertClean(self, proc):
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(finding_lines(proc.stdout), [], proc.stdout)

    def assertFindings(self, proc, expected):
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertEqual(sorted(finding_lines(proc.stdout)), sorted(expected), proc.stdout)

    def assertDataError(self, proc, *needles):
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        for needle in needles:
            self.assertIn(needle, proc.stderr)


class ReferenceClasses(CensusCase):
    """Cases 1-5, 7, 8: which citations count, and which do not."""

    def test_full_path_in_docs_is_referenced(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("docs/x.md", f"Evidence: `{FIX}/a.ri`.\n")
        self.repo.stage()
        self.assertClean(self.census())

    def test_probe_set_fixture_field_is_referenced(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(
            "tests/prd-gate/p-probe-set.json",
            '{"probes": [{"probe_kind": "check", "fixture": "%s/a.ri"}]}\n' % FIX,
        )
        self.repo.stage()
        self.assertClean(self.census())

    def test_unique_bare_basename_in_rust_is_referenced(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("crates/c/src/t.rs", "// reads a.ri for the probe\n")
        self.repo.stage()
        self.assertClean(self.census())

    def test_relative_include_str_path_is_referenced(self):
        # shift_invert_buckling_unshifted.ri's real shape: only a relative
        # include_str! cites it, so leading ../ segments must be stripped.
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(
            "crates/c/tests/t.rs",
            'const SRC: &str = include_str!("../../../tests/prd-gate/fixtures/a.ri");\n',
        )
        self.repo.stage()
        self.assertClean(self.census())

    def test_leading_dot_slash_is_stripped(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("docs/x.md", f"run `reify check ./{FIX}/a.ri`\n")
        self.repo.stage()
        self.assertClean(self.census())

    def test_gui_pin_file_is_referenced(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(GUI_PIN, '[\n  "examples/e.ri",\n  "%s/a.ri"\n]\n' % FIX)
        self.repo.stage()
        self.assertClean(self.census())

    def test_citation_outside_the_four_classes_leaves_an_orphan(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("tests/infra/x.tsv", f"{FIX}/a.ri\tcrate\n")
        self.repo.write("scripts/y.py", f'FIXTURE = "{FIX}/a.ri"\n')
        self.repo.stage()
        self.assertFindings(self.census(), [f"orphan: {FIX}/a.ri"])

    def test_untracked_fixture_is_ignored(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("docs/x.md", f"`{FIX}/a.ri`\n")
        self.repo.stage()
        self.repo.write(f"{FIX}/u.ri")  # after staging: untracked
        proc = self.census()
        self.assertClean(proc)
        self.assertNotIn("u.ri", proc.stdout)

    def test_reports_only_the_unreferenced_fixture(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(f"{FIX}/o.ri")
        self.repo.write("docs/x.md", f"`{FIX}/a.ri`\n")
        self.repo.stage()
        self.assertFindings(self.census(), [f"orphan: {FIX}/o.ri"])


class Resolution(CensusCase):
    """Cases 6 and 13: unique-suffix resolution."""

    def test_ambiguous_bare_basename_does_not_resolve(self):
        # dic_inert_connect.ri's real shape: a different crate file shares
        # the basename, and the doc cites only the bare name.
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("crates/c/tests/fixtures/a.ri", "part Other {\n}\n")
        self.repo.write("docs/x.md", "Probe evidence: a.ri\n")
        self.repo.stage()
        self.assertFindings(self.census(), [f"orphan: {FIX}/a.ri"])

    def test_disambiguating_suffix_resolves(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("crates/c/tests/fixtures/a.ri", "part Other {\n}\n")
        self.repo.write("docs/x.md", "see prd-gate/fixtures/a.ri\n")
        self.repo.stage()
        self.assertClean(self.census())

    def test_token_resolving_outside_the_fixtures_dir_does_not_count(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("examples/b/a.ri", "part Other {\n}\n")
        self.repo.write("docs/x.md", "`examples/b/a.ri`\n")
        self.repo.stage()
        self.assertFindings(self.census(), [f"orphan: {FIX}/a.ri"])

    def test_subdirectory_fixture_cited_by_relative_path_is_referenced(self):
        self.repo.write(f"{FIX}/d/e.ri")
        self.repo.write("docs/x.md", "the multi-file probe d/e.ri\n")
        self.repo.stage()
        self.assertClean(self.census())

    def test_subdirectory_fixture_cited_only_as_directory_is_an_orphan(self):
        self.repo.write(f"{FIX}/d/e.ri")
        self.repo.write("docs/x.md", "the multi-file probe `d/`\n")
        self.repo.stage()
        self.assertFindings(self.census(), [f"orphan: {FIX}/d/e.ri"])


class KeepList(CensusCase):
    """Cases 9-12: the keep-list and its findings."""

    def keep(self, body, path=None):
        target = self.repo.root / KEEP_LIST if path is None else Path(path)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body)
        return target

    def test_kept_orphan_at_default_location_is_clean(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "PRD evidence."\n')
        self.repo.stage()
        self.assertClean(self.census())

    def test_kept_orphan_via_explicit_keep_list_is_clean(self):
        self.repo.write(f"{FIX}/o.ri")
        self.repo.stage()
        outside = Path(self._tmp.name) / "elsewhere" / "keep.toml"
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "PRD evidence."\n', outside)
        self.assertClean(self.census("--keep-list", str(outside)))

    def test_missing_keep_list_counts_as_empty(self):
        self.repo.write(f"{FIX}/o.ri")
        self.repo.stage()
        missing = Path(self._tmp.name) / "no-such-keep.toml"
        self.assertFindings(self.census("--keep-list", str(missing)), [f"orphan: {FIX}/o.ri"])

    def test_empty_reason_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = ""\n')
        self.repo.stage()
        self.assertDataError(self.census(), f"{FIX}/o.ri", "reason")

    def test_whitespace_reason_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "  \\t "\n')
        self.repo.stage()
        self.assertDataError(self.census(), f"{FIX}/o.ri", "reason")

    def test_missing_reason_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\n')
        self.repo.stage()
        self.assertDataError(self.census(), f"{FIX}/o.ri", "reason")

    def test_duplicate_entry_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(
            f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "one"\n\n'
            f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "two"\n'
        )
        self.repo.stage()
        self.assertDataError(self.census(), f"{FIX}/o.ri", "duplicate")

    def test_unknown_key_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "r"\nowner = "x"\n')
        self.repo.stage()
        self.assertDataError(self.census(), f"{FIX}/o.ri", "owner")

    def test_unknown_top_level_key_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep(f'kept = 1\n\n[[keep]]\nfixture = "{FIX}/o.ri"\nreason = "r"\n')
        self.repo.stage()
        self.assertDataError(self.census(), "kept")

    def test_toml_parse_error_is_a_data_error(self):
        self.repo.write(f"{FIX}/o.ri")
        self.keep("[[keep]\nfixture = \n")
        self.repo.stage()
        self.assertDataError(self.census(), KEEP_LIST)

    def test_dangling_keep_entry_is_a_finding(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("docs/x.md", f"`{FIX}/a.ri`\n")
        self.keep(f'[[keep]]\nfixture = "{FIX}/gone.ri"\nreason = "was evidence"\n')
        self.repo.stage()
        self.assertFindings(self.census(), [f"dangling keep entry: {FIX}/gone.ri"])

    def test_keep_entry_for_a_tracked_ri_outside_the_fixtures_dir_dangles(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("examples/e.ri")
        self.repo.write("docs/x.md", f"`{FIX}/a.ri`\n")
        self.keep('[[keep]]\nfixture = "examples/e.ri"\nreason = "not a fixture"\n')
        self.repo.stage()
        self.assertFindings(self.census(), ["dangling keep entry: examples/e.ri"])

    def test_stale_keep_entry_is_a_finding(self):
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write("docs/x.md", f"`{FIX}/a.ri`\n")
        self.keep(f'[[keep]]\nfixture = "{FIX}/a.ri"\nreason = "was uncited"\n')
        self.repo.stage()
        proc = self.census()
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        findings = finding_lines(proc.stdout)
        self.assertEqual(len(findings), 1, proc.stdout)
        self.assertTrue(findings[0].startswith(f"stale keep entry: {FIX}/a.ri"), findings)
        self.assertIn("doc", findings[0])


class Robustness(CensusCase):
    """Cases 14-16: non-vacuity, a hostile environment, --help."""

    def test_no_tracked_fixture_exits_2(self):
        self.repo.write("examples/e.ri")
        self.repo.write("docs/x.md", "nothing here\n")
        self.repo.stage()
        proc = self.census()
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        self.assertIn("census read nothing", proc.stderr)

    def test_not_a_git_repo_exits_2(self):
        bare_dir = Path(self._tmp.name) / "plain"
        bare_dir.mkdir()
        # The ceiling stops git from finding a repo that encloses TMPDIR, so
        # the git-failure path is the only way to exit 2 here.
        env = clean_env()
        env["GIT_CEILING_DIRECTORIES"] = self._tmp.name
        proc = run_census(bare_dir, env=env)
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        # The census's own error, not the interpreter's exit 2.
        self.assertIn("prd-gate-fixture-census: ", proc.stderr)
        self.assertIn("git", proc.stderr)

    def test_hostile_git_environment_is_scrubbed(self):
        # a.ri is cited only by *.rs and b.ri only by the probe set: both
        # pathspecs are globs, which GIT_LITERAL_PATHSPECS would empty.
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(f"{FIX}/b.ri")
        self.repo.write(f"{FIX}/o.ri")
        self.repo.write("crates/c/src/t.rs", f'// "{FIX}/a.ri"\n')
        self.repo.write("tests/prd-gate/q-probe-set.json", '{"fixture": "%s/b.ri"}\n' % FIX)
        self.repo.stage()

        baseline = self.census()
        self.assertFindings(baseline, [f"orphan: {FIX}/o.ri"])

        decoy_tmp = tempfile.TemporaryDirectory(prefix="prd-gate-census-decoy-")
        self.addCleanup(decoy_tmp.cleanup)
        decoy = FixtureRepo(Path(decoy_tmp.name) / "decoy")
        decoy.write(f"{FIX}/decoy.ri")
        decoy.stage()

        hostile = clean_env()
        hostile["GIT_INDEX_FILE"] = str(decoy.root / ".git" / "index")
        hostile["GIT_LITERAL_PATHSPECS"] = "1"
        proc = self.census(env=hostile)
        self.assertEqual(proc.returncode, baseline.returncode, proc.stdout + proc.stderr)
        self.assertEqual(proc.stdout, baseline.stdout)

    def test_user_git_config_cannot_reshape_grep_output(self):
        # A user's git config reaches the census when it is run by hand.
        # Line numbers, columns or colour in `git grep -o` output would turn
        # every citation token into one that resolves to nothing.
        self.repo.write(f"{FIX}/a.ri")
        self.repo.write(f"{FIX}/b.ri")
        self.repo.write(f"{FIX}/o.ri")
        self.repo.write("docs/x.md", f"Evidence: `{FIX}/a.ri`.\n")
        self.repo.write("crates/c/src/t.rs", "// reads b.ri for the probe\n")
        self.repo.stage()

        baseline = self.census()
        self.assertFindings(baseline, [f"orphan: {FIX}/o.ri"])

        config = Path(self._tmp.name) / "user.gitconfig"
        config.write_text(
            "[grep]\n\tlineNumber = true\n\tcolumn = true\n"
            "[color]\n\tgrep = always\n\tui = always\n"
        )
        configured = clean_env()
        configured["GIT_CONFIG_GLOBAL"] = str(config)
        proc = self.census(env=configured)
        self.assertEqual(proc.returncode, baseline.returncode, proc.stdout + proc.stderr)
        self.assertEqual(proc.stdout, baseline.stdout)

    def test_help_exits_0(self):
        proc = subprocess.run(
            [sys.executable, str(CENSUS), "--help"],
            env=clean_env(), capture_output=True, text=True,
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("--keep-list", proc.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)
