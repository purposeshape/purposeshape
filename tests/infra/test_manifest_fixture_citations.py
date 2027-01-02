#!/usr/bin/env python3
"""
test_manifest_fixture_citations.py — stdlib unittest for
scripts/check-manifest-fixture-citations.py.

The checker reads every TRACKED docs/prds/**/*.capability-manifest.{md,yaml}
and fails on a `.ri` fixture citation that is not a resolvable full path.
These tests drive its CLI as a subprocess, against throwaway git repos built
under tempfile dirs.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered
member is the wrapper tests/infra/test_manifest_fixture_citations.sh. It runs
this file, then the checker over the real tree.

GIT ISOLATION: every git call and checker spawn gets an environment with
GIT_ENV_REMOVED stripped (imported, not restated) and with the global and
system git config switched off. The hostile-environment case points
GIT_INDEX_FILE at a second throwaway repo only.
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS_DIR = REPO_ROOT / "scripts"
CHECKER = SCRIPTS_DIR / "check-manifest-fixture-citations.py"

sys.path.insert(0, str(SCRIPTS_DIR))

from reify_audit_build_record import GIT_ENV_REMOVED  # noqa: E402  (after sys.path manipulation)

FIX = "tests/prd-gate/fixtures"
CRATE_FIX = "crates/demo/tests/fixtures"
MD = "docs/prds/v0_6/demo.capability-manifest.md"
YAML = "docs/prds/v0_6/demo.capability-manifest.yaml"
ANCHOR = f"{FIX}/anchor_probe.ri"

RI_SOURCE = "part Box {\n}\n"


def clean_env():
    env = {name: value for name, value in os.environ.items() if name not in GIT_ENV_REMOVED}
    env["GIT_CONFIG_GLOBAL"] = os.devnull
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    for role in ("AUTHOR", "COMMITTER"):
        env[f"GIT_{role}_NAME"] = "Scratch"
        env[f"GIT_{role}_EMAIL"] = "scratch@example.invalid"
    return env


class ScratchRepo:
    def __init__(self, root):
        self.root = Path(root)
        self.root.mkdir(parents=True)
        self.git("init", "-q")

    def git(self, *args):
        proc = subprocess.run(
            ["git", "-C", str(self.root), *args],
            env=clean_env(), check=True, capture_output=True, text=True,
        )
        return proc.stdout.strip()

    def write(self, rel, text=RI_SOURCE):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def track(self, *rels):
        self.git("add", "--", *rels)

    def add_fixtures(self, *rels):
        for rel in rels:
            self.write(rel)
        self.track(*rels)

    def commit(self, message):
        self.git("commit", "-q", "-m", message)
        return self.git("rev-parse", "HEAD")


def run_checker(root, *extra, env=None):
    return subprocess.run(
        [sys.executable, str(CHECKER), "--root", str(root), *extra],
        env=clean_env() if env is None else env,
        capture_output=True, text=True,
    )


class CheckerCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="manifest-fixture-citations-")
        self.addCleanup(self._tmp.cleanup)
        self.repo = ScratchRepo(Path(self._tmp.name) / "repo")

    def manifest(self, *lines, path=MD):
        self.repo.write(path, "\n".join(lines) + "\n")
        self.repo.track(path)

    def run_json(self, env=None):
        """Run the checker with --json: (exit code, decoded report)."""
        proc = run_checker(self.repo.root, "--json", env=env)
        self.assertIn(proc.returncode, (0, 1), proc.stdout + proc.stderr)
        return proc.returncode, json.loads(proc.stdout)

    def scan(self, *lines, path=MD):
        """Check one manifest holding `lines`, so that `lines[0]` is line 1.

        A resolving citation is appended below them, which keeps a run whose
        `lines` cite nothing from being vacuous. The returned (citations,
        violations) leave it out.
        """
        self.repo.add_fixtures(ANCHOR)
        self.manifest(*lines, f"Anchor: {ANCHOR}", path=path)
        code, report = self.run_json()
        self.assertEqual(code, 1 if report["violations"] else 0, report)
        self.assertIn(
            {"path": path, "line": len(lines) + 1, "col": 9,
             "token": ANCHOR, "form": "full-path"},
            report["citations"],
        )
        return tuple(
            [record for record in report[key]
             if record["path"] == path and record["line"] <= len(lines)]
            for key in ("citations", "violations")
        )

    def assertCitesNothing(self, *lines, path=MD):
        citations, violations = self.scan(*lines, path=path)
        self.assertEqual(citations, [])
        self.assertEqual(violations, [])

    def assertPasses(self, line, token, form="full-path", path=MD):
        citations, violations = self.scan(line, path=path)
        self.assertEqual(violations, [])
        self.assertEqual(
            [(c["line"], c["token"], c["form"]) for c in citations],
            [(1, token, form)],
        )

    def assertViolates(self, line, kind, token, candidates=None, path=MD):
        """`line` holds exactly one citation, and it violates as `kind`."""
        citations, violations = self.scan(line, path=path)
        self.assertEqual(len(citations), 1, citations)
        self.assertEqual(
            [(v["path"], v["line"], v["kind"], v["token"]) for v in violations],
            [(path, 1, kind, token)],
        )
        if candidates is not None:
            self.assertEqual(violations[0]["candidates"], candidates)
        return violations[0]


class PathForm(CheckerCase):
    def setUp(self):
        super().setUp()
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")

    def test_tracked_full_path_passes(self):
        self.manifest("# Demo", "", f"| row | `{FIX}/alpha_probe.ri` |")
        code, report = self.run_json()
        self.assertEqual(code, 0)
        self.assertEqual(report["manifests"], 1)
        self.assertEqual(report["citations"], [
            {"path": MD, "line": 3, "col": 10,
             "token": f"{FIX}/alpha_probe.ri", "form": "full-path"},
        ])
        self.assertEqual(report["violations"], [])

    def test_bare_fixtures_dir_fails_and_names_the_full_path(self):
        self.assertViolates(
            "see `fixtures/alpha_probe.ri`.", "bare-fixtures-dir",
            "fixtures/alpha_probe.ri", [f"{FIX}/alpha_probe.ri"],
        )

    def test_untracked_copy_on_disk_dangles(self):
        self.repo.write(f"{FIX}/ghost_probe.ri")
        self.assertViolates(
            f"see {FIX}/ghost_probe.ri.", "unresolved",
            f"{FIX}/ghost_probe.ri", [],
        )

    def test_wrong_directory_dangles_and_offers_the_tracked_namesake(self):
        self.assertViolates(
            "see docs/prds/v0_6/fixtures/alpha_probe.ri", "unresolved",
            "docs/prds/v0_6/fixtures/alpha_probe.ri", [f"{FIX}/alpha_probe.ri"],
        )

    def test_prose_and_absolute_paths_are_not_citations(self):
        self.assertCitesNothing(
            "All 8 committed fixtures parse with 0 ERROR nodes",
            "the fixture is committed",
            "/tmp/prd-gate-fixtures/probe_one.ri",
            "`/tmp/p4-gate/fixtures/x.ri`",
        )

    def test_yaml_manifest_is_scanned(self):
        self.assertViolates(
            "    binding: see fixtures/alpha_probe.ri", "bare-fixtures-dir",
            "fixtures/alpha_probe.ri", path=YAML,
        )

    def test_a_doc_that_is_no_manifest_is_not_scanned(self):
        other = "docs/prds/v0_6/demo.md"
        self.manifest("see `fixtures/alpha_probe.ri`", path=other)
        self.manifest(f"see `{FIX}/alpha_probe.ri`")
        code, report = self.run_json()
        self.assertEqual(code, 0)
        self.assertEqual({c["path"] for c in report["citations"]}, {MD})

    def test_text_report_names_file_line_kind_and_token(self):
        self.manifest("# Demo", "see `fixtures/alpha_probe.ri`")
        proc = run_checker(self.repo.root)
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        (line,) = proc.stdout.splitlines()
        self.assertTrue(line.startswith(f"{MD}:2:"), line)
        self.assertIn("bare-fixtures-dir", line)
        self.assertIn("fixtures/alpha_probe.ri", line)

    def test_help(self):
        self.assertEqual(run_checker(self.repo.root, "--help").returncode, 0)


class BareForms(CheckerCase):
    def setUp(self):
        super().setUp()
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")

    def test_bare_name_of_a_prd_gate_fixture(self):
        self.assertViolates(
            "probe alpha_probe.ri exits 1", "bare-name",
            "alpha_probe.ri", [f"{FIX}/alpha_probe.ri"],
        )

    def test_bare_name_of_a_crate_fixture(self):
        self.repo.add_fixtures(f"{CRATE_FIX}/beta_case.ri")
        self.assertViolates(
            "see `beta_case.ri`", "bare-name",
            "beta_case.ri", [f"{CRATE_FIX}/beta_case.ri"],
        )

    def test_bare_name_tracked_twice_offers_both(self):
        self.repo.add_fixtures(f"{CRATE_FIX}/alpha_probe.ri")
        self.assertViolates(
            "see `alpha_probe.ri`", "bare-name",
            "alpha_probe.ri", [f"{CRATE_FIX}/alpha_probe.ri", f"{FIX}/alpha_probe.ri"],
        )

    def test_bare_names_that_do_not_identify_a_fixture(self):
        self.repo.add_fixtures(
            "crates/reify-compiler/stdlib/units_fns.ri",
            f"{CRATE_FIX}/ports.ri",
            "examples/shared_name.ri",
            f"{FIX}/shared_name.ri",
        )
        self.assertCitesNothing(
            "stdlib module `units_fns.ri`",
            "resolves to nothing: `np-1.ri`",
            "a plain word: `ports.ri`",
            "may name the example: `shared_name.ri`",
        )

    def test_bare_stem_in_a_code_span(self):
        self.assertViolates(
            "| cap | `alpha_probe` |", "bare-stem",
            "alpha_probe", [f"{FIX}/alpha_probe.ri"],
        )

    def test_bare_stem_as_a_plain_word_in_yaml(self):
        self.assertViolates(
            "    binding: check alpha_probe exits 1", "bare-stem",
            "alpha_probe", [f"{FIX}/alpha_probe.ri"], path=YAML,
        )

    def test_words_that_are_not_bare_stems(self):
        self.repo.add_fixtures(f"{FIX}/widget.ri", f"{CRATE_FIX}/gamma_case.ri")
        self.assertCitesNothing(
            "the widget",
            "a crate fixture's stem: gamma_case",
            "part of a longer name: alpha_probe_two, my-alpha_probe, alpha_probe.rs",
        )

    def test_a_full_path_is_counted_once(self):
        self.assertPasses(f"see `{FIX}/alpha_probe.ri`", f"{FIX}/alpha_probe.ri")

    def test_every_citation_of_a_line_is_reported_at_its_column(self):
        citations, violations = self.scan(
            f"alpha_probe, alpha_probe.ri, {FIX}/alpha_probe.ri, fixtures/alpha_probe.ri"
        )
        self.assertEqual([c["col"] for c in citations], [1, 14, 30, 70])
        self.assertEqual(
            [(v["col"], v["kind"]) for v in violations],
            [(1, "bare-stem"), (14, "bare-name"), (70, "bare-fixtures-dir")],
        )

    def test_a_comma_separates_citations(self):
        self.repo.add_fixtures(f"{FIX}/delta_probe.ri")
        for line, tokens in (
            ("alpha_probe,delta_probe", ["alpha_probe", "delta_probe"]),
            ("alpha_probe.ri,delta_probe.ri", ["alpha_probe.ri", "delta_probe.ri"]),
            ("fixtures/alpha_probe.ri,fixtures/delta_probe.ri",
             ["fixtures/alpha_probe.ri", "fixtures/delta_probe.ri"]),
        ):
            with self.subTest(line):
                citations, _ = self.scan(line)
                self.assertEqual([c["token"] for c in citations], tokens)

    def test_markdown_bold_is_not_part_of_a_token(self):
        for token, kind in (
            ("fixtures/alpha_probe.ri", "bare-fixtures-dir"),
            ("alpha_probe.ri", "bare-name"),
            ("alpha_probe", "bare-stem"),
        ):
            with self.subTest(token):
                self.assertViolates(f"**{token}** exits 1", kind, token)


class Families(CheckerCase):
    def setUp(self):
        super().setUp()
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")

    def test_braces_in_a_path(self):
        token = f"{FIX}/{{alpha_probe,delta_probe}}.ri"
        violation = self.assertViolates(f"see `{token}`", "unresolved", token)
        self.assertIn(f"{FIX}/delta_probe.ri", violation["remedy"])
        self.assertNotIn(f"{FIX}/alpha_probe.ri", violation["remedy"])
        self.repo.add_fixtures(f"{FIX}/delta_probe.ri")
        self.assertPasses(f"see `{token}`", token)

    def test_an_empty_brace_alternative(self):
        self.repo.add_fixtures(f"{FIX}/eps_probe.ri", f"{FIX}/eps_probe_ok.ri")
        token = f"{FIX}/eps_probe{{,_ok}}.ri"
        self.assertPasses(f"see `{token}`", token)

    def test_braces_in_a_directory(self):
        self.repo.add_fixtures("crates/demo2/tests/fixtures/alpha_probe.ri",
                               f"{CRATE_FIX}/alpha_probe.ri")
        token = "crates/{demo,demo2}/tests/fixtures/alpha_probe.ri"
        self.assertPasses(f"see `{token}`", token)

    def test_glob_in_a_path(self):
        self.assertPasses(f"see `{FIX}/alpha_*.ri`", f"{FIX}/alpha_*.ri")
        self.assertViolates(
            f"see `{FIX}/zeta_*.ri`", "unresolved", f"{FIX}/zeta_*.ri", [],
        )

    def test_bare_families(self):
        for token in ("alpha_{probe,other}.ri", "alpha_*.ri", "{alpha,other}_probe.ri"):
            with self.subTest(token):
                self.assertViolates(f"see `{token}`", "bare-name", token, [f"{FIX}/{token}"])

    def test_families_that_do_not_identify_a_fixture(self):
        self.repo.add_fixtures("examples/shared_name.ri", f"{FIX}/shared_name.ri")
        self.assertCitesNothing(
            "every `*.ri` file",
            "matches nothing tracked: `np_*.ri`, `np_{1,2}.ri`",
            "may name the example: `shared_{name,other}.ri`",
        )


class UntrackedSpellings(CheckerCase):
    def test_pinned_history(self):
        self.repo.write("notes.txt", "scratch\n")
        self.repo.track("notes.txt")
        before = self.repo.commit("root")
        kappa = f"{FIX}/kappa_probe.ri"
        self.repo.add_fixtures(kappa)
        with_kappa = self.repo.commit("add kappa")
        self.repo.git("rm", "-q", "--", kappa)
        self.repo.commit("delete kappa")

        for pin in (with_kappa, with_kappa[:10]):
            with self.subTest(pin):
                self.assertPasses(f"retired: `{pin}:{kappa}`", kappa, form="pinned")
        for line in (
            f"`{before}:{kappa}`",
            f"`{with_kappa}:{FIX}/{{kappa_probe,never_probe}}.ri`",
            f"`0000000000:{kappa}`",
        ):
            with self.subTest(line):
                _, violations = self.scan(line)
                self.assertEqual([v["kind"] for v in violations], ["unresolved"])
        self.assertViolates(f"`{kappa}`", "unresolved", kappa)

    def test_a_pin_must_name_the_full_path(self):
        self.repo.add_fixtures(f"{FIX}/kappa_probe.ri")
        pin = self.repo.commit("add kappa")
        self.assertViolates(
            f"`{pin}:fixtures/kappa_probe.ri`", "bare-fixtures-dir",
            "fixtures/kappa_probe.ri", [f"{FIX}/kappa_probe.ri"],
        )

    def test_forward_reference(self):
        omega = f"{FIX}/omega_probe.ri"
        for line in (
            f"creates {omega} (#1234 pending)",
            f"creates `{omega}` (#1234 pending), then",
            f"{omega} (#1234 pending)",
        ):
            with self.subTest(line):
                self.assertPasses(line, omega)

    def test_what_is_not_a_forward_reference(self):
        omega = f"{FIX}/omega_probe.ri"
        for line in (
            f"creates {omega}",
            f"creates {omega} (1234 pending)",
            f"creates {omega} (pending #1234)",
            f"creates {omega} later (#1234 pending)",
        ):
            with self.subTest(line):
                violation = self.assertViolates(line, "unresolved", omega, [])
                self.assertIn("(#NNNN pending)", violation["remedy"])
                self.assertIn("<sha>:<path>", violation["remedy"])

    def test_a_marker_may_wrap_onto_the_next_line(self):
        omega = f"{FIX}/omega_probe.ri"
        for lines in (
            (f"creates `{omega}`", "  (#1234 pending), then"),
            (f"creates {omega} (#1234", "  pending)"),
        ):
            with self.subTest(lines):
                citations, violations = self.scan(*lines)
                self.assertEqual(violations, [])
                self.assertEqual([(c["line"], c["token"]) for c in citations], [(1, omega)])

    def test_a_marker_below_that_belongs_to_other_text(self):
        omega = f"{FIX}/omega_probe.ri"
        for below in (
            ("", "(#1234 pending)"),
            ("- (#1234 pending)",),
            ("later (#1234 pending)",),
        ):
            with self.subTest(below):
                _, violations = self.scan(f"creates {omega}", *below)
                self.assertEqual([v["kind"] for v in violations], ["unresolved"])

    def test_a_marker_outlives_the_landing_of_its_fixture(self):
        omega = f"{FIX}/omega_probe.ri"
        self.repo.add_fixtures(omega)
        self.assertPasses(f"creates `{omega}` (#1234 pending)", omega)

    def test_a_marker_does_not_excuse_a_bare_fixtures_dir(self):
        self.assertViolates(
            "creates fixtures/omega_probe.ri (#1234 pending)", "bare-fixtures-dir",
            "fixtures/omega_probe.ri", [],
        )


class MachineInputs(CheckerCase):
    """Text a delivered_check or a grep reads literally is no citation."""

    def setUp(self):
        super().setUp()
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")

    def test_yaml_grep_needles(self):
        self.assertCitesNothing(
            "      pattern: alpha_probe",
            r"      pattern: alpha_probe\.ri",
            f"      - pattern: {FIX}/ghost_probe.ri",
            path=YAML,
        )

    def test_yaml_paths_lists(self):
        for lines in (
            ("      paths:", f"        - {FIX}/ghost_probe.ri", "        - docs/x.md"),
            ("      paths:", f"      - {FIX}/ghost_probe.ri"),
            ("      paths:", "      # still to come", f"      - {FIX}/ghost_probe.ri"),
            ("      paths:  # still to come", f"      - {FIX}/ghost_probe.ri"),
            (f'      paths: ["{FIX}/ghost_probe.ri"]',),
        ):
            with self.subTest(lines):
                self.assertCitesNothing(*lines, path=YAML)

    def test_yaml_values_that_span_lines(self):
        for value in (
            (r"      pattern: check alpha_probe\.ri|reify", "        check alpha_probe.ri"),
            ("    - pattern: 'a quoted needle", "", "        alpha_probe.ri'"),
            ("      pattern: |", "        # alpha_probe.ri"),
            ("      pattern:", "        alpha_probe.ri"),
            ("      paths: [docs/x.md,", f"        {FIX}/ghost_probe.ri]"),
        ):
            with self.subTest(value):
                citations, _ = self.scan(
                    *value, "      reason: alpha_probe.ri exits 1", path=YAML,
                )
                self.assertEqual(
                    [(c["line"], c["token"]) for c in citations],
                    [(len(value) + 1, "alpha_probe.ri")],
                )

    def test_a_yaml_paths_list_ends(self):
        for after in (
            "  - name: alpha_probe.ri exits 1",
            "      binding: alpha_probe.ri exits 1",
            "        # alpha_probe.ri exits 1",
        ):
            with self.subTest(after):
                citations, _ = self.scan(
                    "      paths:", f"      - {FIX}/ghost_probe.ri", after, path=YAML,
                )
                self.assertEqual(
                    [(c["line"], c["token"]) for c in citations], [(3, "alpha_probe.ri")],
                )

    def test_grep_needles_in_prose(self):
        line = "    binding: grep `alpha_probe`, `alpha_probe.ri` absent from crates/"
        for path in (MD, YAML):
            with self.subTest(path):
                self.assertViolates(line, "bare-name", "alpha_probe.ri", path=path)

    def test_the_key_exemption_is_yaml_only(self):
        self.assertViolates(
            f"paths: {FIX}/ghost_probe.ri", "unresolved", f"{FIX}/ghost_probe.ri",
        )


class CannotCheck(CheckerCase):
    def assertCannotCheck(self, needle):
        proc = run_checker(self.repo.root)
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        self.assertIn(needle, proc.stderr)

    def test_no_manifest(self):
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")
        self.assertCannotCheck("no tracked capability manifest")

    def test_an_untracked_manifest_does_not_count(self):
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")
        self.repo.write(MD, f"see `{FIX}/alpha_probe.ri`\n")
        self.assertCannotCheck("no tracked capability manifest")

    def test_manifests_without_a_citation(self):
        self.manifest("# Demo", "the fixture is committed")
        self.assertCannotCheck("0 fixture citations")

    def test_a_tracked_manifest_missing_from_disk(self):
        self.manifest(f"see `{FIX}/alpha_probe.ri`")
        (self.repo.root / MD).unlink()
        self.assertCannotCheck(MD)

    def test_a_root_that_is_no_repository(self):
        root = Path(self._tmp.name) / "plain"
        root.mkdir()
        env = {**clean_env(), "GIT_CEILING_DIRECTORIES": self._tmp.name}
        proc = run_checker(root, env=env)
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        self.assertIn("git ls-files", proc.stderr)


class HostileGitEnvironment(CheckerCase):
    def test_an_inherited_index_file_is_ignored(self):
        """A git hook exports GIT_INDEX_FILE."""
        decoy = ScratchRepo(Path(self._tmp.name) / "decoy")
        decoy.add_fixtures("examples/unrelated.ri")
        self.repo.add_fixtures(f"{FIX}/alpha_probe.ri")
        self.manifest(f"see `{FIX}/alpha_probe.ri`")
        env = {**clean_env(), "GIT_INDEX_FILE": str(decoy.root / ".git" / "index")}
        code, report = self.run_json(env=env)
        self.assertEqual((code, len(report["citations"]), report["violations"]), (0, 1, []))


if __name__ == "__main__":
    unittest.main()
