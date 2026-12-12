#!/usr/bin/env python3
"""`reify check prj/printer_v01/printer.ri` exits 0 and is never killed by a signal.

Guards task 7383: a boolean that edited its operands made a later fuse in
printer.ri fail or SIGSEGV inside OCCT. The binary comes from
scripts/reify-bin-freshness.sh, the one home of the binary-trust rule, so a
binary built from another tree never yields a verdict; an unvouched or unbuilt
binary is a skip.
"""

import signal
import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
TRUST_HOME = REPO_ROOT / "scripts" / "reify-bin-freshness.sh"
DESIGN = "prj/printer_v01/printer.ri"
REIFY_BIN_UNVOUCHED = 1
REIFY_BIN_NOT_BUILT = 2
TAIL_CHARS = 4000


def _tail(text):
    return text[-TAIL_CHARS:]


class PrinterDesignCheckTest(unittest.TestCase):
    def _trusted_reify_bin(self):
        proc = subprocess.run(
            ["bash", str(TRUST_HOME), "resolve", str(REPO_ROOT)],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode in (REIFY_BIN_UNVOUCHED, REIFY_BIN_NOT_BUILT):
            self.skipTest("SKIP: " + proc.stdout.strip())
        lines = proc.stdout.splitlines()
        self.assertTrue(
            proc.returncode == 0 and len(lines) == 1,
            f"{TRUST_HOME} resolve gave no readable verdict: exit {proc.returncode}, "
            f"stdout {proc.stdout!r}, stderr {proc.stderr!r}",
        )
        return lines[0]

    def test_printer_design_checks_clean_without_a_crash(self):
        reify = self._trusted_reify_bin()
        proc = subprocess.run(
            [reify, "check", DESIGN],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        streams = (
            f"--- stdout tail ---\n{_tail(proc.stdout)}\n"
            f"--- stderr tail ---\n{_tail(proc.stderr)}"
        )
        if proc.returncode < 0:
            self.fail(
                f"`{reify} check {DESIGN}` was killed by "
                f"{signal.Signals(-proc.returncode).name}: the task-7383 crash "
                f"class (OCCT fuse on a corrupted operand)\n{streams}"
            )
        self.assertEqual(
            proc.returncode,
            0,
            f"`{reify} check {DESIGN}` exited {proc.returncode}, expected 0\n{streams}",
        )


if __name__ == "__main__":
    unittest.main()
