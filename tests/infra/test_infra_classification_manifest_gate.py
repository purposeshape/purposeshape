#!/usr/bin/env python3
"""
test_infra_classification_manifest_gate.py — scripts/check-infra-classification-manifest.sh
as the bucket pragma validator (task 9303, run-all-runner υ).

Each tests/infra member declares its run_all.sh bucket with exactly one
`# run-all-bucket: <bucket>` line in its first 20 lines. The script is verify's
first plan entry: with no argument it validates the real tests/infra, and with
an optional [infra-dir] it validates that directory instead. It names every
member without a valid pragma (with the reason and a remedy), refuses a
missing or member-less directory instead of passing vacuously, exits 64 on an
extra argument, and on success prints per-bucket counts derived from the
pragmas (it stores none).

Every case runs the real script as a subprocess on its own tempdir fixture,
whose members are written with run_all_fixture.write_member (or raw for the
bad shapes). The environment is run_all_lib_probe.lib_env: no RUN_ALL_* or
REIFY_RUN_ALL_* variable unless the case passes one.

The only time bound is the subprocess hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through
tests/infra/test_infra_classification_manifest_gate.sh.
"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
from run_all_fixture import write_executable, write_member  # noqa: E402  (imported after sys.path manipulation)
from run_all_lib_probe import HANG_GUARD_S, lib_env, run_lib  # noqa: E402

GATE = REPO_ROOT / "scripts" / "check-infra-classification-manifest.sh"
CLASSIFICATION_LIB = INFRA_DIR / "run-all-classification-lib.sh"
BUCKETS = ("pool", "intra-run-serial", "host-exclusive")
SHEBANG = "#!/usr/bin/env bash\n"
BODY = SHEBANG + "exit 0\n"


class PragmaValidator(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-classification-gate.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(os.path.realpath(self._tmp.name))
        self.infra = self.base / "infra"
        self.infra.mkdir()

    def gate(self, *args, **env):
        return subprocess.run(
            ["bash", str(GATE), *map(str, args)],
            env=lib_env(**env),
            cwd=self.base,
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_S,
            check=False,
        )

    def clean_fixture(self):
        write_member(self.infra / "test_p1.sh", "pool", BODY)
        write_member(self.infra / "test_p2.sh", "pool", BODY)
        write_member(self.infra / "test_s1.sh", "intra-run-serial", BODY)
        write_member(self.infra / "test_h1.sh", "host-exclusive", BODY)

    # (1)
    def test_a_clean_dir_passes_and_reports_the_derived_counts(self):
        self.clean_fixture()
        for label, env in (
            ("no manifest", {}),
            ("manifest env names a missing file",
             {"RUN_ALL_CLASSIFICATION_MANIFEST": str(self.base / "absent.manifest")}),
        ):
            with self.subTest(case=label):
                proc = self.gate(self.infra, **env)
                self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
                for count in ("pool=2", "intra-run-serial=1", "host-exclusive=1"):
                    self.assertIn(count, proc.stdout)

    # (2)
    def test_an_unstamped_member_is_named_with_its_reason_and_a_remedy(self):
        self.clean_fixture()
        write_executable(self.infra / "test_bare.sh", BODY)
        proc = self.gate(self.infra)
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        named = [ln for ln in proc.stderr.splitlines() if f"{self.infra}/test_bare.sh" in ln]
        self.assertNotEqual(named, [], proc.stderr)
        self.assertIn("run-all-bucket:", named[0])
        remedy = [ln for ln in proc.stderr.splitlines()
                  if "# run-all-bucket:" in ln and all(b in ln for b in BUCKETS)]
        self.assertNotEqual(remedy, [], proc.stderr)
        # The remedy is the lib's, so the pragma key and window are spelled
        # only in the lib.
        lib = run_lib(CLASSIFICATION_LIB, "classification_pragma_remedy")
        self.assertEqual(lib.returncode, 0, lib.stderr)
        self.assertIn(lib.stdout.strip(), remedy[0])

    # (3)
    def test_an_unknown_token_and_a_duplicate_are_each_refused(self):
        cases = {
            "unknown": (SHEBANG + "# run-all-bucket: poool\nexit 0\n", "poool"),
            "duplicate": (SHEBANG + "# run-all-bucket: pool\n# run-all-bucket: pool\nexit 0\n",
                          "exactly one"),
        }
        for label, (text, needle) in cases.items():
            with self.subTest(case=label):
                infra = self.base / f"infra-{label}"
                infra.mkdir()
                write_member(infra / "test_ok.sh", "pool", BODY)
                write_executable(infra / "test_bad.sh", text)
                proc = self.gate(infra)
                self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
                named = [ln for ln in proc.stderr.splitlines() if f"{infra}/test_bad.sh" in ln]
                self.assertNotEqual(named, [], proc.stderr)
                self.assertIn(needle, named[0])
                self.assertNotIn("test_ok.sh", proc.stderr)

    # (4)
    def test_every_bad_member_is_named_in_one_run(self):
        self.clean_fixture()
        write_executable(self.infra / "test_bare.sh", BODY)
        write_executable(self.infra / "test_typo.sh", SHEBANG + "# run-all-bucket: poool\nexit 0\n")
        proc = self.gate(self.infra)
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        for name in ("test_bare.sh", "test_typo.sh"):
            self.assertIn(f"{self.infra}/{name}", proc.stderr)

    # (5)
    def test_a_dir_with_no_members_or_no_dir_is_refused(self):
        (self.infra / "test_helpers.sh").write_text(BODY)
        (self.infra / "notes.txt").write_text("x\n")
        absent = self.base / "absent"
        for label, target in (("no members", self.infra), ("absent dir", absent)):
            with self.subTest(case=label):
                proc = self.gate(target)
                self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
                self.assertIn(str(target), proc.stderr)

    # (6)
    def test_an_extra_argument_is_a_usage_error(self):
        self.clean_fixture()
        proc = self.gate(self.infra, "extra")
        self.assertEqual(proc.returncode, 64, proc.stdout + proc.stderr)

    # (8) Task 11180's rule that every spawn-weights row names a pool member.
    # A reclassification edits the member's own pragma, which the infra-test
    # map cannot route to test_run_all_spawn_order.sh, so the validator is
    # that rule's branch-scope arm.
    def test_every_spawn_weights_row_must_name_a_pool_member(self):
        self.clean_fixture()
        weights = self.infra / "run-all-spawn-weights.manifest"
        weights.write_text("# expected seconds\ntest_p1.sh 30\n\ntest_p2.sh 10\n")
        proc = self.gate(self.infra)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        for label, name in (("an intra-run-serial member", "test_s1.sh"),
                            ("a host-exclusive member", "test_h1.sh"),
                            ("no member", "test_gone.sh")):
            with self.subTest(row_names=label):
                weights.write_text(f"test_p1.sh 30\n{name} 20\n")
                proc = self.gate(self.infra)
                self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
                named = [ln for ln in proc.stderr.splitlines()
                         if "run-all-spawn-weights.manifest" in ln and name in ln]
                self.assertNotEqual(named, [], proc.stderr)
                self.assertNotIn("test_p1.sh", proc.stderr)

    # (7)
    def test_with_no_argument_the_real_tree_passes(self):
        proc = self.gate()
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        for b in BUCKETS:
            self.assertIn(f"{b}=", proc.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)
