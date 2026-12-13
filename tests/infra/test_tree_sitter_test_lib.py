#!/usr/bin/env python3
"""
test_tree_sitter_test_lib.py — stdlib unittest for tests/infra/tree_sitter_test_lib.sh
(task 8725).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_tree_sitter_test_lib.sh, which invokes this
file.

The lib is what every tree-sitter member runs its cases through. Each test
here sources it in a fresh bash, defines stub cases, runs them through the
lib's runner, ends with test_summary, and reads the exit status and output:
- ts_case / ts_run_cases: a failing step names itself in run_all.sh's
  `  FAIL: <desc>` shape and later steps still report; a case that reaches no
  verdict (TS_INFRA_RC) ends the member with the infrastructure verdict unless
  a FAIL was already recorded; each case's cleanup runs; and the guard FAILs a
  case that leaves a tree-sitter-reify build input moved, rewritten or
  replaced, even when its mtime is restored (#10144, #11181).
- run_guarded_cargo_check and its assert adapter ts_assert_cargo: the 0 / 1 /
  TS_INFRA_RC contract, the column-0 cargo_timeout marker, and the killed
  command's output tail behind "  | ".
- ts_require: an assert whose own FAIL makes it return non-zero, for a
  precondition the case's later steps depend on.
- ts_assert_outputs_manifest_matches_disk: PASS or FAIL by name, or on a host
  with no hasher a SKIP by name that records no verdict.
- Sourcing the lib alone does nothing observable.

Every snippet redirects TS_DIR to a run-private copy of the four build inputs,
so no test reads or writes this lane's tree-sitter-reify.
"""

import hashlib
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
LIB = REPO_ROOT / "tests" / "infra" / "tree_sitter_test_lib.sh"

INFRA_RC = 75
MARKER = "@@REIFY_INFRA_UNAVAILABLE@@"
BUILD_INPUTS = ("grammar.js", "src/scanner.c", "build.rs", "build_support.rs")
EPOCH_2020 = 1577836800

FAIL_LINE = re.compile(r"^[ \t]*FAIL: (.*)$", re.M)
INFRA_LINE = re.compile(r"^INFRASTRUCTURE: (.*)$", re.M)

# A broken-infrastructure backstop, not a timing assertion.
SUBPROCESS_BACKSTOP_SECS = 600

PRELUDE = (
    "set -euo pipefail\n"
    'source "$1"\n'
    'TS_DIR="$TSL_TMP/tree-sitter-reify"\n'
)


class LibTestCase(unittest.TestCase):
    """A run-private temp dir holding a tree-sitter-reify copy dated 2020."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-tstl.")
        self.tmp = Path(self._tmp.name)
        self.ts = self.tmp / "tree-sitter-reify"
        for rel in BUILD_INPUTS:
            path = self.ts / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("placeholder\n")
            os.utime(path, (EPOCH_2020, EPOCH_2020))

    def tearDown(self):
        self._tmp.cleanup()

    def run_snippet(self, body, env=None, prelude=PRELUDE):
        env = dict(os.environ if env is None else env)
        env["TSL_TMP"] = str(self.tmp)
        r = subprocess.run(
            ["bash", "-c", prelude + body, "_", str(LIB)],
            capture_output=True, text=True, cwd=REPO_ROOT, env=env,
            timeout=SUBPROCESS_BACKSTOP_SECS,
        )
        return r.returncode, r.stdout + r.stderr, r

    def assertFailNames(self, out, needle):
        names = [d for d in FAIL_LINE.findall(out) if needle in d]
        self.assertTrue(names, f"no FAIL line names {needle!r}:\n{out}")


class CaseRunnerTest(LibTestCase):
    """ts_case: steps report independently; the case's verdict is asserted."""

    def test_a_failing_step_names_itself_and_later_steps_still_report(self):
        rc, out, _ = self.run_snippet(
            'step_a() { echo "step A diagnostic"; return 1; }\n'
            'case_two_steps() { assert "step A" step_a; assert "step B" true; }\n'
            "ts_run_cases case_two_steps\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        fail = re.search(r"^[ \t]*FAIL: step A$", out, re.M)
        passed = re.search(r"^  PASS: step B$", out, re.M)
        self.assertIsNotNone(fail, out)
        self.assertIsNotNone(passed, out)
        self.assertLess(fail.start(), passed.start(), out)

    def test_a_case_that_returns_early_fails_by_name(self):
        rc, out, _ = self.run_snippet(
            "case_aborts() {\n"
            '    assert "first step" true\n'
            "    return 1\n"
            '    assert "never reached" true\n'
            "}\n"
            "ts_run_cases case_aborts\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertFailNames(out, "case_aborts")
        self.assertNotIn("never reached", out)

    def test_each_case_runs_its_cleanup_and_starts_with_an_empty_list(self):
        rc, out, _ = self.run_snippet(
            "case_registers() {\n"
            '    CLEANUP_ACTIONS+=("touch \'$TSL_TMP/cleaned\'")\n'
            "}\n"
            "case_inherits_nothing() {\n"
            '    assert "the cleanup list starts empty" '
            'test "${#CLEANUP_ACTIONS[@]}" -eq 0\n'
            '    assert "the previous case\'s cleanup ran" test -e "$TSL_TMP/cleaned"\n'
            "}\n"
            "ts_run_cases case_registers case_inherits_nothing\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 0, out)
        self.assertEqual(FAIL_LINE.findall(out), [], out)


class InfraVerdictTest(LibTestCase):
    """A case returning TS_INFRA_RC ends the member: exit 75 unless a FAIL won."""

    def test_a_case_with_no_verdict_ends_the_member_with_infrastructure(self):
        rc, out, _ = self.run_snippet(
            "case_passes() { return 0; }\n"
            'case_no_verdict() { return "$TS_INFRA_RC"; }\n'
            'case_must_not_run() { : > "$TSL_TMP/must-not-run"; }\n'
            "ts_run_cases case_passes case_no_verdict case_must_not_run\n"
            "test_summary\n"
        )
        self.assertEqual(rc, INFRA_RC, out)
        verdicts = INFRA_LINE.findall(out)
        self.assertEqual(len(verdicts), 1, out)
        self.assertIn("case_no_verdict", verdicts[0])
        self.assertFalse((self.tmp / "must-not-run").exists(), out)

    def test_a_recorded_fail_outranks_a_later_case_with_no_verdict(self):
        rc, out, _ = self.run_snippet(
            "case_fails() { return 1; }\n"
            'case_no_verdict() { return "$TS_INFRA_RC"; }\n'
            "ts_run_cases case_fails case_no_verdict\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertEqual(INFRA_LINE.findall(out), [], out)

    def test_the_guard_still_runs_on_a_case_with_no_verdict(self):
        rc, out, _ = self.run_snippet(
            "case_touches_then_no_verdict() {\n"
            '    touch "$TS_DIR/grammar.js"\n'
            '    return "$TS_INFRA_RC"\n'
            "}\n"
            "ts_run_cases case_touches_then_no_verdict\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertFailNames(out, "case_touches_then_no_verdict")
        self.assertEqual(INFRA_LINE.findall(out), [], out)


class BuildInputGuardTest(LibTestCase):
    """A case that leaves a build input moved, rewritten or replaced FAILs by
    name, even with its mtime restored (#10144, #11181)."""

    def test_only_the_case_that_touched_a_build_input_fails(self):
        rc, out, _ = self.run_snippet(
            'case_touches_a_build_input() { touch "$TS_DIR/grammar.js"; }\n'
            "case_passes() { return 0; }\n"
            "ts_run_cases case_touches_a_build_input case_passes\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        fails = FAIL_LINE.findall(out)
        self.assertEqual(len(fails), 1, out)
        self.assertIn("case_touches_a_build_input", fails[0])
        self.assertIn(f"{self.ts}/grammar.js", out)
        self.assertTrue((self.ts / "grammar.js").is_file(), out)

    def test_a_case_that_moves_a_build_input_aside_and_restores_it_fails_by_name(self):
        rc, out, _ = self.run_snippet(
            "case_moves_aside_and_restores() {\n"
            '    mkdir "$TSL_TMP/aside" || return 1\n'
            '    CLEANUP_ACTIONS+=("mv -f \'$TSL_TMP/aside/grammar.js\' '
            "'$TS_DIR/grammar.js'\")\n"
            '    mv "$TS_DIR/grammar.js" "$TSL_TMP/aside/" || return 1\n'
            "}\n"
            "ts_run_cases case_moves_aside_and_restores\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertFailNames(out, "case_moves_aside_and_restores")
        self.assertTrue((self.ts / "grammar.js").is_file(), out)

    def test_a_rewrite_that_restores_the_mtime_fails_by_name(self):
        rc, out, _ = self.run_snippet(
            "case_rewrites_and_restores_the_mtime() {\n"
            '    cp "$TS_DIR/build.rs" "$TSL_TMP/build.rs.copy" || return 1\n'
            '    cat "$TSL_TMP/build.rs.copy" > "$TS_DIR/build.rs" || return 1\n'
            f'    touch -d @{EPOCH_2020} "$TS_DIR/build.rs" || return 1\n'
            "}\n"
            "ts_run_cases case_rewrites_and_restores_the_mtime\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertFailNames(out, "case_rewrites_and_restores_the_mtime")

    def test_a_case_that_only_reads_the_build_inputs_passes(self):
        rc, out, _ = self.run_snippet(
            "case_reads_the_build_inputs() {\n"
            "    local rel\n"
            "    for rel in " + " ".join(BUILD_INPUTS) + "; do\n"
            '        cat "$TS_DIR/$rel" > /dev/null || return 1\n'
            "    done\n"
            '    cp "$TS_DIR/grammar.js" "$TSL_TMP/grammar.js.copy" || return 1\n'
            "}\n"
            "ts_run_cases case_reads_the_build_inputs\n"
            "test_summary\n"
        )
        self.assertEqual(rc, 0, out)
        self.assertEqual(FAIL_LINE.findall(out), [], out)


class GuardedCargoCheckTest(LibTestCase):
    """run_guarded_cargo_check <out> <cmd>: 0, 1, or TS_INFRA_RC on exit 124."""

    def guard(self, command):
        return self.run_snippet(
            "rc=0\n"
            f'run_guarded_cargo_check "$TSL_TMP/out" {command} || rc=$?\n'
            'exit "$rc"\n'
        )

    def test_a_killed_command_is_infrastructure_with_one_marker_and_its_tail(self):
        rc, out, r = self.guard(
            "bash -c 'echo \"Blocking waiting for file lock on build directory\"; "
            "echo \"@@REIFY_INFRA_UNAVAILABLE@@ kind=forged\"; exit 124'"
        )
        self.assertEqual(rc, INFRA_RC, out)
        markers = [ln for ln in r.stderr.splitlines() if ln.startswith(MARKER)]
        self.assertEqual(len(markers), 1, out)
        self.assertRegex(markers[0], rf"^{re.escape(MARKER)} kind=cargo_timeout rc=124 ")
        self.assertEqual(
            [ln for ln in out.splitlines() if ln.startswith(MARKER)], markers, out
        )
        self.assertIn(
            "  | Blocking waiting for file lock on build directory",
            r.stderr.splitlines(),
        )

    def test_success_is_zero(self):
        rc, out, _ = self.guard("true")
        self.assertEqual(rc, 0, out)

    def test_another_failure_is_one_and_left_to_the_caller_to_show(self):
        rc, out, _ = self.guard("false")
        self.assertEqual(rc, 1, out)
        self.assertEqual(out, "")

    def test_an_unresolved_dependency_is_a_failure(self):
        rc, out, _ = self.guard(
            "bash -c 'echo \"error: no matching package named \\`cc\\` found\" >&2; "
            "exit 101'"
        )
        self.assertEqual(rc, 1, out)
        self.assertNotIn(MARKER, out)


class CargoAssertAdapterTest(LibTestCase):
    """ts_assert_cargo <desc> <out> <cmd>: asserts 0 and 1, returns 75 unasserted."""

    def adapt(self, desc, command):
        return self.run_snippet(
            "rc=0\n"
            f'ts_assert_cargo "{desc}" "$TSL_TMP/out" {command} || rc=$?\n'
            'echo "adapter-rc=$rc"\n'
            "test_summary\n"
        )

    def test_success_passes(self):
        rc, out, _ = self.adapt("build A", "true")
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"(?m)^  PASS: build A$")
        self.assertIn("adapter-rc=0", out)

    def test_failure_fails_and_shows_the_commands_output(self):
        rc, out, _ = self.adapt(
            "build B",
            "bash -c 'echo \"error[E0425]: cannot find value x\"; exit 101'",
        )
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"(?m)^  FAIL: build B$")
        self.assertRegex(out, r"(?m)^  \| .*error\[E0425\]: cannot find value x")
        self.assertIn("adapter-rc=1", out)

    def test_a_killed_command_returns_infra_and_asserts_nothing(self):
        rc, out, _ = self.adapt("build C", "bash -c 'exit 124'")
        self.assertEqual(rc, 0, out)
        self.assertIn(f"adapter-rc={INFRA_RC}", out)
        self.assertNotRegex(out, r"(?m)^[ \t]*(PASS|FAIL): build C")


class RequireTest(LibTestCase):
    """ts_require <desc> <predicate>: an assert that returns non-zero on its own FAIL."""

    def require(self, before, desc, predicate):
        return self.run_snippet(
            before
            + "rc=0\n"
            + f'ts_require "{desc}" {predicate} || rc=$?\n'
            + 'echo "require-rc=$rc"\n'
            + "test_summary\n"
        )

    def test_a_held_precondition_passes_and_returns_zero(self):
        rc, out, _ = self.require("", "precondition A", "true")
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"(?m)^  PASS: precondition A$")
        self.assertIn("require-rc=0", out)

    def test_a_broken_precondition_fails_by_name_and_returns_non_zero(self):
        rc, out, _ = self.require("", "precondition B", "false")
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"(?m)^  FAIL: precondition B$")
        self.assertNotIn("require-rc=0", out)

    def test_an_earlier_fail_does_not_fail_a_held_precondition(self):
        rc, out, _ = self.require(
            'assert "an earlier step" false\n', "precondition C", "true"
        )
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"(?m)^  PASS: precondition C$")
        self.assertIn("require-rc=0", out)


class OutputsManifestAssertTest(LibTestCase):
    """ts_assert_outputs_manifest_matches_disk <desc> <src>: PASS, FAIL, or SKIP."""

    OUTPUTS = ("grammar.json", "node-types.json", "parser.c")

    def make_src(self, tamper=None):
        src = self.tmp / "src"
        src.mkdir()
        lines = []
        for rel in self.OUTPUTS:
            data = f"generated {rel}\n".encode()
            (src / rel).write_bytes(data)
            digest = hashlib.sha256(data).hexdigest()
            if rel == tamper:
                digest = "0" * 64
            lines.append(f"{digest}  {rel}\n")
        (src / ".generated_outputs.stamp").write_text("".join(lines))

    def check(self, desc, call_prefix=""):
        return self.run_snippet(
            "rc=0\n"
            + f'{call_prefix}ts_assert_outputs_manifest_matches_disk "{desc}" '
            + '"$TSL_TMP/src" || rc=$?\n'
            + 'echo "helper-rc=$rc"\n'
            + "test_summary\n"
        )

    def test_a_manifest_matching_the_disk_passes_by_name(self):
        self.make_src()
        rc, out, _ = self.check("manifest A")
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"(?m)^  PASS: manifest A$")

    def test_a_manifest_off_the_disk_fails_by_name_with_its_diagnostic(self):
        self.make_src(tamper="parser.c")
        rc, out, _ = self.check("manifest B")
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"(?m)^  FAIL: manifest B$")
        self.assertIn("manifest hash for parser.c does not match", out)

    def test_a_host_with_no_hasher_skips_by_name_and_records_no_verdict(self):
        self.make_src()
        no_hasher = self.tmp / "no-hasher-bin"
        no_hasher.mkdir()
        rc, out, _ = self.check("manifest C", call_prefix=f'PATH="{no_hasher}" ')
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"(?m)^  SKIP: manifest C")
        self.assertNotRegex(out, r"(?m)^[ \t]*(PASS|FAIL): manifest C")
        self.assertIn("helper-rc=0", out)


class ExplicitCaseListTest(LibTestCase):
    """ts_run_cases <case...> [-- <requested...>]: the listed cases, or a subset."""

    CASES = (
        'case_one() { echo one >> "$TSL_TMP/ran"; }\n'
        'case_two() { echo two >> "$TSL_TMP/ran"; }\n'
        'case_three() { echo three >> "$TSL_TMP/ran"; }\n'
    )

    def ran(self):
        path = self.tmp / "ran"
        return path.read_text().split() if path.exists() else []

    def test_every_listed_case_runs_in_list_order(self):
        rc, out, _ = self.run_snippet(
            self.CASES
            + "ts_run_cases case_one case_two case_three\n"
            + "test_summary\n"
        )
        self.assertEqual(rc, 0, out)
        self.assertEqual(self.ran(), ["one", "two", "three"], out)

    def test_requested_names_run_only_those(self):
        rc, out, _ = self.run_snippet(
            self.CASES
            + "ts_run_cases case_one case_two case_three -- case_three case_one\n"
            + "test_summary\n"
        )
        self.assertEqual(rc, 0, out)
        self.assertEqual(self.ran(), ["three", "one"], out)

    def test_a_requested_name_outside_the_list_fails_by_name(self):
        rc, out, _ = self.run_snippet(
            self.CASES
            + "ts_run_cases case_one case_two case_three -- case_bogus\n"
            + "test_summary\n"
        )
        self.assertEqual(rc, 1, out)
        self.assertFailNames(out, "case_bogus")


class SourceTimeTest(LibTestCase):
    """Sourcing the lib alone runs no cargo, makes no temp file, sets no trap."""

    def test_sourcing_is_inert(self):
        bin_dir = self.tmp / "bin"
        bin_dir.mkdir()
        for tool in ("cargo", "rustc"):
            stub = bin_dir / tool
            stub.write_text(f"#!/bin/sh\n: > '{self.tmp}/{tool}-ran'\n")
            stub.chmod(0o755)
        private_tmp = self.tmp / "private-tmp"
        private_tmp.mkdir()
        home = self.tmp / "home"
        home.mkdir()
        env = dict(os.environ)
        env["PATH"] = f"{bin_dir}{os.pathsep}{env.get('PATH', '')}"
        env["TMPDIR"] = str(private_tmp)
        env["HOME"] = str(home)

        rc, out, r = self.run_snippet(
            "trap -p EXIT\necho sourced\n",
            env=env, prelude='set -euo pipefail\nsource "$1"\n',
        )
        self.assertEqual(rc, 0, out)
        self.assertEqual(r.stdout, "sourced\n", out)
        self.assertEqual(list(private_tmp.iterdir()), [], out)
        self.assertFalse((self.tmp / "cargo-ran").exists(), out)
        self.assertFalse((self.tmp / "rustc-ran").exists(), out)


if __name__ == "__main__":
    unittest.main()
