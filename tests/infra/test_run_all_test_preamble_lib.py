#!/usr/bin/env python3
"""
test_run_all_test_preamble_lib.py — the preamble test_run_all.sh and its
satellites share, tests/infra/run_all_test_preamble_lib.sh (task 8696).

The lib resolves RUN_ALL, LOAD_TOLERANCE_LIB and VERIFY_EVENTS beside
itself, installs the suite's _TMPDIRS/cleanup EXIT trap, exports a private
REIFY_RUN_ALL_FLAKY_LEDGER so no suite appends to the real flaky ledger, and
provides run_all_test_require_inputs, which refuses a tree missing run_all.sh
or load_tolerance_lib.sh.

Each case sources the lib in `bash -c` from an unrelated cwd, with TMPDIR
pointed at a per-test directory. It never runs run_all.sh.

The only time bound is a hang guard on the subprocesses.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_test_preamble_lib.sh.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "run_all_test_preamble_lib.sh"

HANG_GUARD_S = 60
FLAKY = "REIFY_RUN_ALL_FLAKY_LEDGER"


class PreambleLib(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-preamble-lib.")
        self.addCleanup(self._tmp.cleanup)
        base = Path(os.path.realpath(self._tmp.name))
        self.tmpdir = base / "tmp"
        self.cwd = base / "cwd"
        self.base = base
        self.tmpdir.mkdir()
        self.cwd.mkdir()

    def env(self, **overrides):
        env = {k: v for k, v in hermetic_env().items() if k != FLAKY}
        env["TMPDIR"] = str(self.tmpdir)
        env.update(overrides)
        return env

    def source_and_run(self, body, lib=LIB, **overrides):
        return subprocess.run(
            ["bash", "-c", 'set -euo pipefail; source "$1"; ' + body, "_", str(lib)],
            cwd=self.cwd,
            env=self.env(**overrides),
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_S,
            check=False,
        )

    def ledger_probe(self, **overrides):
        """Source the lib, read the exported ledger from a child, report its dir."""
        proc = self.source_and_run(
            'ledger="$(bash -c \'printf %s "$REIFY_RUN_ALL_FLAKY_LEDGER"\')"; '
            'printf "ledger=%s\\n" "$ledger"; '
            'if test -d "$(dirname "$ledger")"; then echo dir=present; else echo dir=absent; fi',
            **overrides,
        )
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        lines = proc.stdout.splitlines()
        self.assertEqual(len(lines), 2, f"stdout={proc.stdout!r}")
        self.assertTrue(lines[0].startswith("ledger="), f"stdout={proc.stdout!r}")
        return lines[0][len("ledger=") :], lines[1]

    def test_paths_resolve_beside_the_lib_from_any_cwd(self):
        proc = self.source_and_run(
            'printf "%s\\n" "$RUN_ALL" "$LOAD_TOLERANCE_LIB" "$VERIFY_EVENTS"'
        )
        self.assertEqual(proc.returncode, 0, f"stderr={proc.stderr!r}")
        self.assertEqual(
            proc.stdout.splitlines(),
            [
                str(INFRA_DIR / "run_all.sh"),
                str(INFRA_DIR / "load_tolerance_lib.sh"),
                str(INFRA_DIR / "verify_events.py"),
            ],
        )

    def test_ledger_isolation_is_exported_and_private(self):
        ledger, dir_state = self.ledger_probe()
        self.assertNotEqual(ledger, "", "a child saw no REIFY_RUN_ALL_FLAKY_LEDGER")
        self.assertTrue(
            os.path.realpath(ledger).startswith(str(self.tmpdir) + os.sep),
            f"ledger {ledger!r} is not under the test's TMPDIR {self.tmpdir}",
        )
        self.assertEqual(dir_state, "dir=present")

    def test_isolation_overrides_an_ambient_ledger(self):
        sentinel = str(self.base / "ambient" / "flaky-ledger.jsonl")
        ledger, _ = self.ledger_probe(**{FLAKY: sentinel})
        self.assertNotEqual(ledger, sentinel)
        self.assertNotEqual(ledger, "")

    def test_ledger_dir_is_removed_when_the_sourcing_shell_exits(self):
        ledger, dir_state = self.ledger_probe()
        self.assertEqual(dir_state, "dir=present")
        self.assertFalse(
            os.path.isdir(os.path.dirname(ledger)),
            f"ledger dir {os.path.dirname(ledger)!r} survived the sourcing shell",
        )

    def test_require_inputs_passes_on_the_real_tree(self):
        proc = self.source_and_run("run_all_test_require_inputs; echo reached")
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        self.assertEqual(proc.stdout.splitlines()[-1:], ["reached"])

    def test_require_inputs_refuses_a_tree_missing_its_inputs(self):
        lone = self.base / "lone"
        lone.mkdir()
        lone_lib = lone / LIB.name
        shutil.copyfile(LIB, lone_lib)
        proc = self.source_and_run(
            "run_all_test_require_inputs; echo reached", lib=lone_lib
        )
        output = proc.stdout + proc.stderr
        self.assertEqual(proc.returncode, 1, f"output={output!r}")
        self.assertNotIn("reached", proc.stdout)
        self.assertIn(str(lone / "run_all.sh"), output)
        self.assertIn(str(lone / "load_tolerance_lib.sh"), output)


if __name__ == "__main__":
    unittest.main()
