#!/usr/bin/env python3
"""
test_run_all_test_preamble_lib.py — the preamble test_run_all.sh and its
satellites share, tests/infra/run_all_test_preamble_lib.sh (task 8696).

The lib resolves RUN_ALL, LOAD_TOLERANCE_LIB and VERIFY_EVENTS beside
itself, installs the suite's _TMPDIRS/cleanup EXIT trap, exports a private
REIFY_RUN_ALL_FLAKY_LEDGER so no suite appends to the real flaky ledger, and
provides run_all_test_require_inputs, which refuses a tree missing run_all.sh
or load_tolerance_lib.sh. Its source guard makes a second `source` a no-op:
the ledger and the suite's _TMPDIRS survive it. The lib is also the one home
of two helpers the suites share: mk_test_mock writes an executable mock that
exits with the given code (0 by default), stamped with a bucket pragma
through run-all-classification-lib.sh when one is given, and events_count counts a verify
event channel's records of one event, optionally narrowed by FIELD=VALUE
clauses.

Each case sources the lib in `bash -c` from an unrelated cwd, with TMPDIR
pointed at a per-test directory. It never runs run_all.sh.

The only time bound is a hang guard on the subprocesses.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_test_preamble_lib.sh.
"""

import json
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

    def source_and_run(self, body, *args, lib=LIB, **overrides):
        """Source `lib` ($1) in bash, then run `body` with `args` as $2...."""
        return subprocess.run(
            ["bash", "-c", 'set -euo pipefail; source "$1"; ' + body, "_", str(lib), *args],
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

    def test_a_second_source_keeps_the_ledger_and_the_suites_tmpdirs(self):
        proc = self.source_and_run(
            'first="$REIFY_RUN_ALL_FLAKY_LEDGER"; '
            'extra="$(mktemp -d)"; _TMPDIRS+=("$extra"); '
            'source "$1"; '
            'printf "%s\\n" "$first" "$REIFY_RUN_ALL_FLAKY_LEDGER" "${#_TMPDIRS[@]}"; '
            'find "$TMPDIR" -mindepth 1 -maxdepth 1 | wc -l'
        )
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        first, second, tmpdirs, entries = proc.stdout.split("\n")[:4]
        self.assertNotEqual(first, "")
        self.assertEqual(second, first, "a second source replaced the suite's ledger")
        self.assertEqual(tmpdirs, "2", "a second source reset the suite's _TMPDIRS")
        self.assertEqual(entries.strip(), "2", "a second source made another ledger dir")

    def run_mock(self, *args):
        """mk_test_mock <mock> args...; the mock's mode and the rc of running it."""
        mock = self.base / "test_mock.sh"
        proc = self.source_and_run(
            'mk_test_mock "$2" "${@:3}"; rc=0; "$2" || rc=$?; echo "rc=$rc"',
            str(mock),
            *args,
        )
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        return mock.stat().st_mode, proc.stdout.splitlines()[-1:]

    def test_mk_test_mock_writes_an_executable_that_exits_0_by_default(self):
        mode, last = self.run_mock()
        self.assertTrue(mode & 0o100, f"mock mode {oct(mode)} is not executable")
        self.assertEqual(last, ["rc=0"])

    def test_mk_test_mock_exits_with_the_given_code(self):
        mode, last = self.run_mock("3")
        self.assertTrue(mode & 0o100, f"mock mode {oct(mode)} is not executable")
        self.assertEqual(last, ["rc=3"])

    def unclassified(self, mock):
        """classification_unclassified over `mock`'s dir (run-all-classification-lib.sh)."""
        proc = subprocess.run(
            ["bash", "-c", 'set -euo pipefail; source "$1"; classification_unclassified "$2"',
             "_", str(INFRA_DIR / "run-all-classification-lib.sh"), str(mock.parent)],
            env=self.env(), capture_output=True, text=True, timeout=HANG_GUARD_S, check=False,
        )
        self.assertEqual(proc.returncode, 0, f"stderr={proc.stderr!r}")
        return proc.stdout

    def test_mk_test_mock_without_a_bucket_writes_no_pragma(self):
        self.run_mock("0")
        mock = self.base / "test_mock.sh"
        unclassified = self.unclassified(mock)
        self.assertTrue(unclassified.startswith("test_mock.sh\t"), f"{unclassified!r}")

    def test_mk_test_mock_stamps_the_given_bucket(self):
        for bucket in ("pool", "intra-run-serial", "host-exclusive"):
            with self.subTest(bucket=bucket):
                mode, last = self.run_mock("2", bucket)
                self.assertTrue(mode & 0o100, f"mock mode {oct(mode)} is not executable")
                self.assertEqual(last, ["rc=2"])
                mock = self.base / "test_mock.sh"
                lines = mock.read_text().splitlines()
                self.assertEqual(lines[0], "#!/usr/bin/env bash")
                self.assertEqual(lines[2:], ["exit 2"])
                unclassified = self.unclassified(mock)
                self.assertEqual(unclassified, "")

    def test_mk_test_mock_refuses_an_unknown_bucket(self):
        mock = self.base / "test_mock.sh"
        proc = self.source_and_run('mk_test_mock "$2" 0 poool', str(mock))
        self.assertNotEqual(proc.returncode, 0, f"stdout={proc.stdout!r}")
        self.assertIn("poool", proc.stderr)

    def events_count(self, *args):
        channel = self.base / "events.jsonl"
        records = [
            {"v": 1, "event": "member_start", "member": "test_a.sh"},
            {"v": 1, "event": "member_finish", "member": "test_a.sh", "rc": 0},
            {"v": 1, "event": "member_finish", "member": "test_b.sh", "rc": 1},
            {"v": 1, "event": "member_finish", "member": "test_c.sh", "rc": 1},
        ]
        channel.write_text("".join(json.dumps(r) + "\n" for r in records))
        proc = self.source_and_run('events_count "${@:2}"', str(channel), *args)
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        return proc.stdout.strip()

    def test_events_count_counts_one_events_records(self):
        self.assertEqual(self.events_count("member_finish"), "3")
        self.assertEqual(self.events_count("member_start"), "1")
        self.assertEqual(self.events_count("run_finish"), "0")

    def test_events_count_narrows_by_each_where_clause(self):
        self.assertEqual(self.events_count("member_finish", "rc=1"), "2")
        self.assertEqual(self.events_count("member_finish", "rc=1", "member=test_c.sh"), "1")
        self.assertEqual(self.events_count("member_finish", "rc=0", "member=test_c.sh"), "0")


if __name__ == "__main__":
    unittest.main()
