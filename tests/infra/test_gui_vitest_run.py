#!/usr/bin/env python3
"""scripts/gui-vitest-run.sh runs the gui vitest suites exactly as its caller asked.

The runner is the one definition of that invocation, shared by verify's gui
step and scripts/gui-test.sh, so what it does to the arguments and to the exit
status is what both callers get. Each case runs a copy of the runner in a
throwaway tree against a stub npm that records its calls; the real suite never
runs.

run_all.sh discovers the wrapper, tests/infra/test_gui_vitest_run.sh.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().parents[2] / "scripts" / "gui-vitest-run.sh"

STUB_NPM = f"""#!{sys.executable}
import json, os, sys
with open(os.environ["NPM_CALLS"], "a") as calls:
    calls.write(json.dumps({{"argv": sys.argv[1:], "cwd": os.getcwd()}}) + "\\n")
sys.exit(int(os.environ["NPM_EXIT"]))
"""


class GuiVitestRunTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="reify-gui-vitest-run.")
        self.addCleanup(scratch.cleanup)
        # Resolved, because the stub reports its cwd with symlinks resolved.
        root = Path(scratch.name).resolve()
        self.gui = root / "tree" / "gui"
        self.gui.mkdir(parents=True)
        self.runner = root / "tree" / "scripts" / RUNNER.name
        self.runner.parent.mkdir()
        shutil.copy2(RUNNER, self.runner)
        self.elsewhere = root / "elsewhere"
        self.elsewhere.mkdir()
        self.stub_dir = root / "bin"
        self.stub_dir.mkdir()
        npm = self.stub_dir / "npm"
        npm.write_text(STUB_NPM)
        npm.chmod(0o755)
        self.calls_log = root / "npm-calls.jsonl"

    def run_runner(self, *args, npm_exit=0, cwd=None):
        return subprocess.run(
            [str(self.runner), *args],
            cwd=cwd or self.runner.parents[1],
            env={
                **os.environ,
                "PATH": f"{self.stub_dir}{os.pathsep}{os.environ['PATH']}",
                "NPM_CALLS": str(self.calls_log),
                "NPM_EXIT": str(npm_exit),
            },
            capture_output=True,
            text=True,
        )

    def npm_calls(self):
        if not self.calls_log.exists():
            return []
        return [json.loads(line) for line in self.calls_log.read_text().splitlines()]

    def test_without_arguments_it_runs_the_full_suite_once_in_gui(self):
        result = self.run_runner()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.npm_calls(), [{"argv": ["test"], "cwd": str(self.gui)}])

    def test_arguments_reach_vitest_verbatim(self):
        args = ["-t", "a name with spaces", "src/__tests__/unitLadder.test.ts"]

        result = self.run_runner(*args)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.npm_calls(), [{"argv": ["test", "--", *args], "cwd": str(self.gui)}])

    def test_a_failing_suite_fails_the_runner_with_its_status_and_is_not_run_again(self):
        for status in (1, 3):
            for args in ([], ["src/__tests__/unitLadder.test.ts"]):
                with self.subTest(status=status, args=args):
                    self.calls_log.unlink(missing_ok=True)

                    result = self.run_runner(*args, npm_exit=status)

                    self.assertEqual(result.returncode, status, result.stderr)
                    self.assertEqual(len(self.npm_calls()), 1)

    def test_it_finds_gui_from_an_unrelated_working_directory(self):
        result = self.run_runner(cwd=self.elsewhere)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call["cwd"] for call in self.npm_calls()], [str(self.gui)])

    def test_a_tree_without_gui_is_refused_by_name(self):
        self.gui.rmdir()

        result = self.run_runner()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn(str(self.gui), result.stderr)
        self.assertEqual(self.npm_calls(), [])


if __name__ == "__main__":
    unittest.main()
