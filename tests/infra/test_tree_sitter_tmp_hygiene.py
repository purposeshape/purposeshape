#!/usr/bin/env python3
"""
test_tree_sitter_tmp_hygiene.py — the tree-sitter infra members leave no fixture
in TMPDIR (task 9247). Discovered through the thin wrapper
tests/infra/test_tree_sitter_tmp_hygiene.sh.

For each member, one cheap case that copies tree-sitter-reify or scripts/ files
into a temp fixture is run as a child process under a private TMPDIR, which must
end empty after a clean run, after a run that fails partway, and after a run
killed by SIGTERM or SIGINT. A `cp` shim on PATH makes the real copy and then
succeeds, fails or blocks, so every verdict is about a fixture that held a copy.
"""

import contextlib
import os
import select
import shlex
import shutil
import signal
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA = REPO_ROOT / "tests" / "infra"

# (member, a case of it that builds the member's fixture shape and runs no build)
MEMBERS = (
    ("test_tree_sitter_generate_stamp.sh",
     "test_generate_fixture_helper_allocates_no_temp_of_its_own"),
    ("test_tree_sitter_build_rs.sh",
     "test_normalize_lane_mtimes_stamps_the_copies_not_the_fixture_root"),
    ("test_tree_sitter_pipeline.sh",
     "test_verify_fixture_helper_allocates_no_temp_of_its_own"),
    ("test_tree_sitter_freshness.sh",
     "test_freshness_script_lists_all_compiled_inputs"),
)

# tests/infra/README.md, "Signals ignored on entry": a sweep started with a bare
# `&` hands down an ignored INT, which bash cannot reset.
AT_DEFAULT_SIGNALS = ("env", "--default-signal=INT,TERM")

# test_helpers.sh's capture file, one per assert: any suite killed inside an
# assert can leave it. It is not a fixture.
ASSERT_CAPTURE_PREFIX = "reify-assert."

# Only a hang guard: no assertion is about elapsed time.
HANG_GUARD_SECS = 600

READY = b"ready\n"

# What the shim does once the real copy into the run's TMPDIR is made.
AFTER_COPY = {
    "record": "exit 0",
    "fail": "exit 1",
    "block": 'printf "ready\\n" >&"$READY_FD"; read -r _ <&"$HOLD_FD"; exit 1',
}

CP_SHIM = """\
#!/usr/bin/env bash
{real_cp} "$@" || exit
dest="${{@: -1}}"
case "$dest" in
    {tmp}/*) printf '%s\\n' "$dest" >> {copies}; {after_copy} ;;
esac
"""

# Answers test_tree_sitter_build_rs.sh's registry preflight, so no run here needs
# a registry; any other cargo call is a case that is not cheap.
CARGO_STUB = """\
#!/bin/sh
[ "$1" = fetch ] && exit 0
echo "cargo stub: unexpected call: cargo $*" >&2
exit 97
"""


class Sandbox:
    """A private TMPDIR for member runs, and the shims that watch copies into it."""

    def __init__(self, root, after_copy):
        self.tmp = root / "tmp"
        self.output = root / "output"
        self.copies = root / "copies"
        self.bin = root / "bin"
        self.tmp.mkdir()
        self.bin.mkdir()
        self._shim("cp", CP_SHIM.format(
            real_cp=shlex.quote(shutil.which("cp")),
            tmp=shlex.quote(str(self.tmp)),
            copies=shlex.quote(str(self.copies)),
            after_copy=AFTER_COPY[after_copy],
        ))
        self._shim("cargo", CARGO_STUB)

    def _shim(self, name, text):
        path = self.bin / name
        path.write_text(text)
        path.chmod(0o755)

    def spawn(self, member, case, env=None, pass_fds=()):
        """Start `<member> <case>` in its own process group, under this TMPDIR."""
        self.copies.write_text("")
        # ~/.cargo/bin last: tree_sitter_test_lib.sh sources ~/.cargo/env, which
        # prepends it ahead of the shims unless PATH already holds it.
        path = [str(self.bin), os.environ["PATH"], str(Path.home() / ".cargo" / "bin")]
        with open(self.output, "wb") as out:
            return subprocess.Popen(
                [*AT_DEFAULT_SIGNALS, "bash", str(INFRA / member), case],
                stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                cwd=REPO_ROOT, start_new_session=True, pass_fds=pass_fds,
                env={**os.environ, "TMPDIR": str(self.tmp),
                     "PATH": os.pathsep.join(path), **(env or {})},
            )

    def leftovers(self):
        return sorted(os.listdir(self.tmp))

    def report(self, what):
        """<what>, then the run's output tail, each line behind "  | "."""
        tail = self.output.read_text(errors="replace").splitlines()[-40:]
        return "\n".join([what, *(f"  | {line}" for line in tail)])


def kill_group(proc):
    with contextlib.suppress(ProcessLookupError):
        os.killpg(proc.pid, signal.SIGKILL)
    proc.wait()


def read_within_guard(fd):
    """The next bytes on <fd>, b"" at EOF, or None when the hang guard expires."""
    readable, _, _ = select.select([fd], [], [], HANG_GUARD_SECS)
    return os.read(fd, len(READY)) if readable else None


class TmpHygieneTest(unittest.TestCase):
    def setUp(self):
        base = tempfile.TemporaryDirectory(prefix="reify-ts-hygiene.")
        self.addCleanup(base.cleanup)
        self.base = Path(base.name)

    def sandbox(self, after_copy):
        return Sandbox(Path(tempfile.mkdtemp(dir=self.base)), after_copy)

    def spawn(self, box, *args, **kwargs):
        proc = box.spawn(*args, **kwargs)
        self.addCleanup(kill_group, proc)
        return proc

    def assert_copied(self, box):
        self.assertTrue(box.copies.read_text(),
                        box.report("the case copied nothing into TMPDIR"))

    def test_clean_runs_leave_tmpdir_empty(self):
        for member, case in MEMBERS:
            with self.subTest(member=member):
                box = self.sandbox("record")
                for run in ("first", "second"):
                    rc = self.spawn(box, member, case).wait(timeout=HANG_GUARD_SECS)
                    self.assertEqual(rc, 0, box.report(f"{run} run"))
                    self.assert_copied(box)
                    self.assertEqual(box.leftovers(), [], box.report(f"{run} run"))

    def test_a_run_failing_partway_leaves_tmpdir_empty(self):
        for member, case in MEMBERS:
            with self.subTest(member=member):
                box = self.sandbox("fail")
                rc = self.spawn(box, member, case).wait(timeout=HANG_GUARD_SECS)
                self.assertEqual(rc, 1, box.report("run whose first copy fails"))
                self.assert_copied(box)
                self.assertEqual(box.leftovers(), [], box.report("run whose first copy fails"))

    def test_a_killed_run_leaves_no_fixture(self):
        for member, case in MEMBERS:
            for signum in (signal.SIGTERM, signal.SIGINT):
                with self.subTest(member=member, signal=signum.name):
                    self.kill_while_holding_a_fixture(member, case, signum)

    def kill_while_holding_a_fixture(self, member, case, signum):
        box = self.sandbox("block")
        ready, child_ready = os.pipe()
        self.addCleanup(os.close, ready)
        child_hold, hold = os.pipe()
        self.addCleanup(os.close, hold)
        try:
            proc = self.spawn(
                box, member, case, pass_fds=(child_ready, child_hold),
                env={"READY_FD": str(child_ready), "HOLD_FD": str(child_hold)},
            )
        finally:
            os.close(child_ready)
            os.close(child_hold)

        self.assertEqual(read_within_guard(ready), READY,
                         box.report("the run never held a copy (b'' is an exit, None a hang)"))
        self.assert_copied(box)
        self.assertNotEqual(box.leftovers(), [], box.report("no fixture in TMPDIR to clean up"))

        os.killpg(proc.pid, signum)
        self.assertEqual(proc.wait(timeout=HANG_GUARD_SECS), -signum,
                         box.report(f"the member did not die of {signum.name}"))
        # Every process of the run holds the write end, so EOF means all are gone.
        self.assertEqual(read_within_guard(ready), b"",
                         box.report("a process of the killed run is still alive"))
        fixtures = [n for n in box.leftovers() if not n.startswith(ASSERT_CAPTURE_PREFIX)]
        self.assertEqual(fixtures, [], box.report(f"left behind by {signum.name}"))


if __name__ == "__main__":
    unittest.main()
