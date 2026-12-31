#!/usr/bin/env python3
"""
test_verify_semaphore_e2e_lib.py — stdlib unittest for the source contract of
tests/infra/verify_semaphore_e2e_lib.sh, the hermetic verify harness the
test_verify_semaphore_e2e*.sh members and test_tree_sitter_freshness.sh's
apply_hermetic_env probe source (task 9114).

Discovered through the thin wrapper tests/infra/test_verify_semaphore_e2e_lib.sh
(run_all.sh globs `test_*.sh` only). Sourcing the lib under
`set -euo pipefail`, from a cwd outside the repo with every CALLER_GLOBALS name
absent, must return control, install no EXIT trap (each member installs its
own `trap cleanup EXIT`, and bash EXIT traps do not stack), leave the shell's
options and open fds unchanged, export no REIFY_KEEPALIVE_FD (each member calls
open_keepalive_fd itself) and create nothing under TMPDIR. A sourced helper must
need no caller global: make_stub_bin and the three slot drivers run under
`set -u` with none set. The drivers run from a copy of the lib in a scratch
root, where each must spawn that root's own scripts/verify.sh, a stub that only
records the spawn. The lib is driven as a black box through `bash -c`; every
value reaches bash through the environment, never by interpolation into the -c
text.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = REPO_ROOT / "tests" / "infra"
LIB = INFRA_DIR / "verify_semaphore_e2e_lib.sh"

# The lib and the two files it sources from its own directory.
LIB_FILES = (LIB.name, "test_helpers.sh", "load_tolerance_lib.sh")

# Every case runs under the shell options a member sets before it sources.
PRELUDE = "set -euo pipefail\n"
SOURCE_LIB = 'source "$_SE_LIB"\n'

# Globals a caller suite defines; the lib must derive its own, or take the value
# as an argument, instead.
CALLER_GLOBALS = ("REPO_ROOT", "SCRIPT_DIR", "HOLD_S", "MERGE_WAIT")
KEEPALIVE_FD = "REIFY_KEEPALIVE_FD"

STUBS = ("cargo", "npm", "tree-sitter")

# Each slot driver's call, and the role of every verify.sh run it spawns.
SLOT_DRIVER_RUNS = (
    ("drive_two_concurrent_task_runs", ("task", "task")),
    ("run_merge_while_task_slot_held 6 30", ("merge",)),
    ("run_task_with_slot_held", ("task",)),
)

# Records the spawn and exits at once, so no driver reaches a real verify.
RECORDING_VERIFY_SH = """\
#!/usr/bin/env bash
printf '%s %s\\n' "$DF_VERIFY_ROLE" "$0" >>"$_SE_RECORD"
"""


class LibSourceContractTest(unittest.TestCase):
    def make_tmpdir(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        return Path(tmp.name)

    def setUp(self):
        self.tmpdir = self.make_tmpdir()
        self.cwd = self.make_tmpdir()

    def env(self, extra_env=None):
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in (*CALLER_GLOBALS, KEEPALIVE_FD) and not k.startswith("GIT_")
        }
        env["TMPDIR"] = str(self.tmpdir)
        env["_SE_LIB"] = str(LIB)
        env.update(extra_env or {})
        return env

    def run_bash(self, script, extra_env=None):
        return subprocess.run(
            ["bash", "-c", PRELUDE + script],
            cwd=self.cwd,
            env=self.env(extra_env),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
        )

    def describe(self, proc):
        return f"rc={proc.returncode}\nstdout: {proc.stdout!r}\nstderr: {proc.stderr!r}"

    def test_sourcing_returns_control(self):
        proc = self.run_bash(SOURCE_LIB + "printf 'RETURNED\\n'\n")
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "RETURNED\n", self.describe(proc))

    def test_sourcing_installs_no_exit_trap(self):
        proc = self.run_bash(
            SOURCE_LIB + "printf 'TRAP=[%s]\\n' \"$(trap -p EXIT)\"\n"
        )
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "TRAP=[]\n", self.describe(proc))

    def test_sourcing_leaves_shell_options_unchanged(self):
        proc = self.run_bash(
            '_se_before="$(set +o; shopt -p)"\n'
            + SOURCE_LIB
            + '_se_after="$(set +o; shopt -p)"\n'
            '[ "$_se_before" = "$_se_after" ] && printf \'UNCHANGED\\n\' && exit 0\n'
            'diff <(printf \'%s\\n\' "$_se_before") <(printf \'%s\\n\' "$_se_after") || true\n'
            "exit 1\n"
        )
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "UNCHANGED\n", self.describe(proc))

    def test_sourcing_opens_no_fd(self):
        # Globbed by the shell itself: a `$(ls ...)` would list its own pipe too.
        proc = self.run_bash(
            "_se_before=(/proc/$$/fd/*)\n"
            + SOURCE_LIB
            + "_se_after=(/proc/$$/fd/*)\n"
            '[ "${_se_before[*]}" = "${_se_after[*]}" ] && printf \'UNCHANGED\\n\' && exit 0\n'
            'printf \'before: %s\\nafter: %s\\n\' "${_se_before[*]}" "${_se_after[*]}"\n'
            "exit 1\n"
        )
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "UNCHANGED\n", self.describe(proc))

    def test_sourcing_exports_no_keepalive_fd(self):
        proc = self.run_bash(
            SOURCE_LIB + "printf 'KEEPALIVE_FD=[%s]\\n' \"${REIFY_KEEPALIVE_FD-unset}\"\n"
        )
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "KEEPALIVE_FD=[unset]\n", self.describe(proc))

    def test_sourcing_creates_nothing_under_tmpdir(self):
        proc = self.run_bash(SOURCE_LIB + "printf 'RETURNED\\n'\n")
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(
            sorted(p.name for p in self.tmpdir.iterdir()),
            [],
            f"sourcing created entries under TMPDIR\n{self.describe(proc)}",
        )

    def test_sourced_helper_needs_no_caller_global(self):
        stub_dir = self.make_tmpdir()
        proc = self.run_bash(
            SOURCE_LIB + 'make_stub_bin "$_SE_STUB_DIR"\nprintf \'STUBBED\\n\'\n',
            extra_env={"_SE_STUB_DIR": str(stub_dir)},
        )
        self.assertEqual(proc.returncode, 0, self.describe(proc))
        self.assertEqual(proc.stdout, "STUBBED\n", self.describe(proc))
        for name in STUBS:
            with self.subTest(stub=name):
                stub = stub_dir / name
                self.assertTrue(stub.is_file(), f"make_stub_bin wrote no {name}")
                self.assertTrue(
                    os.access(stub, os.X_OK), f"make_stub_bin's {name} is not executable"
                )

    def make_scratch_root(self):
        """A root holding a copy of the lib and a verify.sh that only records its spawn."""
        root = self.make_tmpdir()
        infra = root / "tests" / "infra"
        infra.mkdir(parents=True)
        for name in LIB_FILES:
            shutil.copy(INFRA_DIR / name, infra)
        verify = root / "scripts" / "verify.sh"
        verify.parent.mkdir()
        verify.write_text(RECORDING_VERIFY_SH)
        return root

    def test_slot_drivers_spawn_the_libs_own_verify_and_need_no_caller_global(self):
        for call, roles in SLOT_DRIVER_RUNS:
            with self.subTest(driver=call.split()[0]):
                root = self.make_scratch_root()
                record = root / "record.txt"
                record.touch()
                proc = self.run_bash(
                    SOURCE_LIB + call + "\nprintf 'DROVE\\n'\n",
                    extra_env={
                        "_SE_LIB": str(root / "tests" / "infra" / LIB.name),
                        "_SE_RECORD": str(record),
                        "LC_ALL": "C",
                    },
                )
                self.assertEqual(proc.returncode, 0, self.describe(proc))
                self.assertEqual(proc.stdout, "DROVE\n", self.describe(proc))
                verify = root / "scripts" / "verify.sh"
                self.assertEqual(
                    record.read_text().splitlines(),
                    [f"{role} {verify}" for role in roles],
                    self.describe(proc),
                )
                # A driver goes on past a background slot holder that died of one.
                self.assertNotIn("unbound variable", proc.stderr, self.describe(proc))


if __name__ == "__main__":
    unittest.main()
