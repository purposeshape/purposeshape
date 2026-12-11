#!/usr/bin/env python3
"""Stdlib unittest for scripts/reclaim-test-slice-dropins.py (task 8826).

Drives the CLI as a subprocess, its public seam, against temporary control
dirs and a logging `systemctl` stub placed first on PATH. No host unit or
host control dir is read or written: every run passes its control dirs
explicitly, and XDG_CONFIG_HOME / XDG_RUNTIME_DIR point into the fixture too.
"""

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

CLI = Path(__file__).resolve().parent / "reclaim-test-slice-dropins.py"

REVERT_PREFIX = "--user --no-reload revert "
RELOAD_CALL = "--user daemon-reload"

# One name per row of the CLI's grammar table.
TEST_UNITS = frozenset({
    "reify-govtest123.slice",
    "reify-govtest123-agents.slice",
    "reify-govtest-explore.slice",
    "reify-test456-taskweight.slice",
    "reify-test-task-789.slice",
    "reify-calibtest5.slice",
    "reifyexp9698-merge.slice",
    "reify-exp-12-agents.slice",
    "reify-exp3-4.slice",
    "reify-diag7-merge.slice",
    "reify-govrepro8.slice",
    "reify-confine-probe-11.slice",
    "reify-confine-probe2-13.slice",
    "reify-confine-e2e-14-agents.slice",
    "expt-parent-15-lo.slice",
    "expt2-parent-16-hi.slice",
})

# Production, foreign and pidless-root names the CLI must never revert.
NEVER_UNITS = frozenset({
    "df-reify-governed-agents.slice",
    "reify-governed-agents.slice",
    "reify-governed-merge.slice",
    "df-reify.slice",
    "reify.slice",
    "reify-test.slice",
    "reify-test-task.slice",
    "reify-test-merge.slice",
    "reify-govtest.slice",
    "app-t3code.slice",
    "-.slice",
    "df-reify-test9.slice",
})

# Records each call's argv, answers list-units from $STUB_LISTING, and exits
# $STUB_RC (default 0); a revert exits $STUB_REVERT_RC and a daemon-reload
# exits $STUB_RELOAD_RC when that is set.
STUB = r"""#!/bin/sh
printf '%s\n' "$*" >> "$STUB_LOG"
case " $* " in
  *" list-units "*) if [ -n "$STUB_LISTING" ]; then cat "$STUB_LISTING"; fi ;;
esac
case " $* " in
  *" revert "*) exit "${STUB_REVERT_RC:-${STUB_RC:-0}}" ;;
  *" daemon-reload "*) exit "${STUB_RELOAD_RC:-${STUB_RC:-0}}" ;;
esac
exit "${STUB_RC:-0}"
"""


class ReclaimCliTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.persistent = self.root / "config" / "systemd" / "user.control"
        self.runtime = self.root / "runtime" / "systemd" / "user.control"
        self.persistent.mkdir(parents=True)
        self.runtime.mkdir(parents=True)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        stub = self.bin / "systemctl"
        stub.write_text(STUB)
        stub.chmod(0o755)
        self.log = self.root / "stub.log"
        self.listing = self.root / "listing.txt"
        self.listing.write_text("")
        self.env = dict(
            os.environ,
            PATH=f"{self.bin}{os.pathsep}{os.environ.get('PATH', '')}",
            STUB_LOG=str(self.log),
            STUB_LISTING=str(self.listing),
            XDG_CONFIG_HOME=str(self.root / "config"),
            XDG_RUNTIME_DIR=str(self.root / "runtime"),
        )
        self.env.pop("STUB_RC", None)
        self.env.pop("STUB_REVERT_RC", None)
        self.env.pop("STUB_RELOAD_RC", None)

    def tearDown(self):
        self._tmp.cleanup()

    # -- fixture -----------------------------------------------------------

    def add_dropin(self, control_dir, unit, extra=()):
        unit_dir = control_dir / f"{unit}.d"
        unit_dir.mkdir()
        (unit_dir / "50-CPUWeight.conf").write_text("[Slice]\nCPUWeight=100\n")
        for name in extra:
            (unit_dir / name).write_text("[Slice]\n")
        return unit_dir

    def seed_standard(self, skip=()):
        for unit in sorted((TEST_UNITS | NEVER_UNITS) - set(skip)):
            self.add_dropin(self.persistent, unit)

    def run_cli(self, *args, control_dirs=None):
        if control_dirs is None:
            control_dirs = (self.persistent, self.runtime)
        argv = [sys.executable, str(CLI)]
        for control_dir in control_dirs:
            argv += ["--control-dir", str(control_dir)]
        argv += list(args)
        return subprocess.run(argv, env=self.env, capture_output=True, text=True)

    # -- stub log ----------------------------------------------------------

    def calls(self):
        if not self.log.exists():
            return []
        return self.log.read_text().splitlines()

    def revert_batches(self):
        return [line[len(REVERT_PREFIX):].split()
                for line in self.calls() if line.startswith(REVERT_PREFIX)]

    def reverted(self):
        return [unit for batch in self.revert_batches() for unit in batch]

    def assert_ok(self, result):
        self.assertEqual(result.returncode, 0, f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}")

    def assert_failed(self, result):
        self.assertNotEqual(result.returncode, 0, f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}")

    # -- cases -------------------------------------------------------------

    def test_dry_run_is_the_default_and_only_lists_units(self):
        self.seed_standard()
        result = self.run_cli()
        self.assert_ok(result)
        calls = self.calls()
        self.assertEqual(len(calls), 1, calls)
        self.assertTrue(calls[0].startswith("--user list-units --all"), calls)
        self.assertRegex(result.stdout, rf"(?m)^total eligible: {len(TEST_UNITS)}$")

    def test_apply_reverts_exactly_the_test_units_then_reloads_once(self):
        self.seed_standard()
        result = self.run_cli("--apply")
        self.assert_ok(result)
        reverted = self.reverted()
        self.assertEqual(set(reverted), set(TEST_UNITS))
        self.assertEqual(len(reverted), len(set(reverted)), reverted)
        self.assertFalse(set(reverted) & NEVER_UNITS)
        calls = self.calls()
        stray_reverts = [c for c in calls if "revert" in c and not c.startswith(REVERT_PREFIX)]
        self.assertEqual(stray_reverts, [])
        reload_at = [i for i, c in enumerate(calls) if c == RELOAD_CALL]
        self.assertEqual(len(reload_at), 1, calls)
        last_revert_at = max(i for i, c in enumerate(calls) if c.startswith(REVERT_PREFIX))
        self.assertGreater(reload_at[0], last_revert_at, calls)

    def test_a_listed_unit_is_live_and_never_reverted(self):
        self.seed_standard()
        self.listing.write_text("reify-govtest123.slice loaded active active Slice /reify/govtest123\n")
        result = self.run_cli("--apply")
        self.assert_ok(result)
        self.assertEqual(set(self.reverted()), set(TEST_UNITS) - {"reify-govtest123.slice"})
        self.assertRegex(result.stdout, r"(?m)^skipped \(live\): reify-govtest123\.slice$")

    def test_unexpected_content_or_a_symlinked_dir_is_skipped(self):
        self.seed_standard(skip={"reify-test456-taskweight.slice", "reify-exp3-4.slice"})
        self.add_dropin(self.persistent, "reify-test456-taskweight.slice", extra=("override.conf",))
        elsewhere = self.add_dropin(self.root, "reify-exp3-4.slice")
        (self.persistent / "reify-exp3-4.slice.d").symlink_to(elsewhere, target_is_directory=True)
        result = self.run_cli("--apply")
        self.assert_ok(result)
        skipped = {"reify-test456-taskweight.slice", "reify-exp3-4.slice"}
        self.assertEqual(set(self.reverted()), set(TEST_UNITS) - skipped)
        for unit in sorted(skipped):
            self.assertRegex(result.stdout, rf"(?m)^skipped \(content\): {re.escape(unit)}$")

    def test_a_unit_in_both_control_dirs_is_reverted_once(self):
        unit = "reify-govtest123-agents.slice"
        self.add_dropin(self.persistent, unit)
        self.add_dropin(self.runtime, unit)
        result = self.run_cli("--apply")
        self.assert_ok(result)
        self.assertEqual(self.reverted(), [unit])

    def test_unexpected_content_in_either_control_dir_blocks_the_unit(self):
        unit = "reify-govtest123-agents.slice"
        self.add_dropin(self.persistent, unit)
        self.add_dropin(self.runtime, unit, extra=("override.conf",))
        result = self.run_cli("--apply")
        self.assert_ok(result)
        self.assertEqual(self.reverted(), [])

    def test_a_failing_list_units_fails_closed_in_both_modes(self):
        self.seed_standard()
        self.env["STUB_RC"] = "1"
        applied = self.run_cli("--apply")
        self.assert_failed(applied)
        self.assertTrue(any(c.startswith("--user list-units") for c in self.calls()), self.calls())
        self.assertEqual(self.reverted(), [])
        self.assertNotIn(RELOAD_CALL, self.calls())
        self.assert_failed(self.run_cli())

    def test_a_missing_systemctl_fails_closed(self):
        self.seed_standard()
        empty_bin = self.root / "empty-bin"
        empty_bin.mkdir()
        self.env["PATH"] = str(empty_bin)
        for args in (("--apply",), ()):
            result = self.run_cli(*args)
            self.assert_failed(result)
            self.assertIn("systemctl", result.stdout + result.stderr)
        self.assertEqual(self.calls(), [])

    def test_reverts_are_batched(self):
        self.seed_standard()
        result = self.run_cli("--apply", "--batch-size", "3")
        self.assert_ok(result)
        batches = self.revert_batches()
        self.assertGreater(len(batches), 1, batches)
        self.assertTrue(all(1 <= len(batch) <= 3 for batch in batches), batches)
        reverted = self.reverted()
        self.assertEqual(sorted(reverted), sorted(TEST_UNITS))

    def test_a_batch_size_below_one_is_refused(self):
        self.seed_standard()
        result = self.run_cli("--apply", "--batch-size", "0")
        self.assert_failed(result)
        self.assertIn("--batch-size", result.stderr)
        self.assertEqual(self.calls(), [])

    def test_a_failing_revert_fails_the_apply(self):
        self.seed_standard()
        self.env["STUB_REVERT_RC"] = "1"
        result = self.run_cli("--apply", "--batch-size", "3")
        self.assert_failed(result)
        batches = self.revert_batches()
        self.assertTrue(batches, self.calls())
        self.assertRegex(
            result.stdout,
            rf"(?m)^revert: {len(TEST_UNITS)} unit\(s\) in {len(batches)} batch\(es\), "
            rf"{len(batches)} batch\(es\) failed$")

    def test_a_failing_daemon_reload_fails_the_apply_after_every_revert(self):
        self.seed_standard()
        self.env["STUB_RELOAD_RC"] = "1"
        result = self.run_cli("--apply", "--batch-size", "3")
        self.assert_failed(result)
        self.assertEqual(sorted(self.reverted()), sorted(TEST_UNITS))
        self.assertEqual(self.calls()[-1], RELOAD_CALL, self.calls())

    def test_unmatched_entries_are_listed_and_left_alone(self):
        self.seed_standard()
        self.add_dropin(self.runtime, "df-reify-governed-agents.slice")
        (self.persistent / "not-a-dropin-dir.conf").write_text("")
        result = self.run_cli()
        self.assert_ok(result)
        listed = set(re.findall(r"(?m)^unmatched, left alone: (.+)$", result.stdout))
        expected = {str(self.persistent / f"{unit}.d") for unit in NEVER_UNITS}
        expected.add(str(self.runtime / "df-reify-governed-agents.slice.d"))
        self.assertEqual(listed, expected)
        self.assertRegex(result.stdout, rf"(?m)^unmatched: {len(expected)}$")

    def test_default_control_dirs_follow_the_xdg_variables(self):
        self.add_dropin(self.persistent, "reify-govtest123.slice")
        self.add_dropin(self.runtime, "reify-test456-taskweight.slice")
        result = self.run_cli("--apply", control_dirs=())
        self.assert_ok(result)
        self.assertEqual(set(self.reverted()), {"reify-govtest123.slice", "reify-test456-taskweight.slice"})


if __name__ == "__main__":
    unittest.main()
