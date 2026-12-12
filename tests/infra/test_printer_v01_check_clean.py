#!/usr/bin/env python3
"""`reify check prj/printer_v01/printer.ri` exits 0 and is never killed by a signal.

Guards task 7383: a boolean that edited its operands made a later fuse in
printer.ri fail or SIGSEGV inside OCCT. Exit 0 also means a clean check: a
violated constraint or a failed boolean is red here too.

The binary is REIFY_BIN. The sibling test_printer_v01_check_clean.sh resolves
it through scripts/reify-bin-freshness.sh, the one home of the binary-trust
rule, and skips when no binary built from this tree exists. Run that wrapper,
or set REIFY_BIN yourself.
"""

import os
import signal
import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESIGN = "prj/printer_v01/printer.ri"
TAIL_CHARS = 4000


def _tail(text):
    return text[-TAIL_CHARS:]


class PrinterDesignCheckTest(unittest.TestCase):
    def test_printer_design_checks_clean_without_a_crash(self):
        reify = os.environ.get("REIFY_BIN", "")
        self.assertTrue(
            reify,
            "REIFY_BIN is unset: run tests/infra/test_printer_v01_check_clean.sh, "
            "which resolves the trusted binary",
        )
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
            f"`{reify} check {DESIGN}` exited {proc.returncode}, expected 0: the "
            f"check reported a violated constraint or an error diagnostic\n{streams}",
        )


if __name__ == "__main__":
    unittest.main()
