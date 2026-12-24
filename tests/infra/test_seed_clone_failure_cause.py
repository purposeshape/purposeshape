#!/usr/bin/env python3
"""
test_seed_clone_failure_cause.py — a failed reflink clone in
scripts/seed-warm-lane.sh names the cause cp actually reported, as one
`cause=<token>` error line per cause, instead of blaming missing reflink
support for every cp failure (task 11078; esc-5802-2).

Every case runs the SHIPPED seed through the shared fixture
tests/infra/seed_warm_lane_harness.py, then overwrites the pool's stub `cp`
with a variant that misbehaves only when its destination is the clone's
<lane>/target. Every other cp the seed runs is a plain physical copy, so the
seed reaches its clone step exactly as in production. The exit status and
the empty stdout (PRD §9.5 inv.13: the caller discards the lane) are the same
for every cause. cp's own errors reach the seed's stderr as cp writes them,
ahead of the cause lines.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_seed_clone_failure_cause.sh.
"""

import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from seed_warm_lane_harness import (  # noqa: E402
    SEED, STUB_CP, SUBPROCESS_TIMEOUT_SECS, Pool, write_executable, write_file)

BUILD_ROOT_NAME = "build-root-playing-merge-verify"
FINGERPRINT = "debug/.fingerprint/alpha-1"
MISDIAGNOSIS = "does not support reflinks"
CAUSE = re.compile(r"cause=([a-z-]+)")

HARNESS_COPY = 'exec /bin/cp -a "$src" "$dest"\n'


def failing_clone_stub(clone_dest, misbehaviour):
    """harness.STUB_CP, argument parse and all, with its copy kept for every
    destination but `clone_dest`, where `misbehaviour` runs and cp exits 1."""
    if not STUB_CP.endswith(HARNESS_COPY):
        raise AssertionError("seed_warm_lane_harness.STUB_CP no longer ends with "
                             f"{HARNESS_COPY!r}; re-derive failing_clone_stub from it")
    parse = STUB_CP[:-len(HARNESS_COPY)]
    return (f'{parse}if [ "$dest" != {shlex.quote(str(clone_dest))} ]; then\n'
            f'    {HARNESS_COPY}fi\n{misbehaviour}\nexit 1\n')


CONCURRENT_WRITER = f"""/bin/cp -a "$src" "$dest"
echo "cp: cannot create directory '$dest/{FINGERPRINT}': File exists" >&2
echo "cp: cannot create directory '$dest/debug/.fingerprint': File exists" >&2"""

NO_REFLINK = """echo "cp: failed to clone '$dest' from '$src': Operation not supported" >&2"""

NO_SPACE = """echo "cp: error writing '$dest/debug/x': No space left on device" >&2"""

UNCLASSIFIED = """echo "cp: error reading '$src/debug/x': Input/output error" >&2"""

# cp reports the collision first; the cause lines still follow the table's order.
CONCURRENT_WRITER_AND_NO_SPACE = f"""/bin/cp -a "$src" "$dest"
echo "cp: cannot create directory '$dest/{FINGERPRINT}': File exists" >&2
echo "cp: error writing '$dest/debug/x': No space left on device" >&2"""

# What an OOM kill leaves: cp dies of SIGKILL having printed nothing.
SILENTLY_KILLED = "exit 137"

# GNU cp's wording follows the locale it runs under; this one is German's.
LOCALIZED_CONCURRENT_WRITER = f"""/bin/cp -a "$src" "$dest"
if [ "${{LC_ALL:-}}" = C ]; then
    echo "cp: cannot create directory '$dest/{FINGERPRINT}': File exists" >&2
else
    echo "cp: Verzeichnis '$dest/{FINGERPRINT}' kann nicht angelegt werden: Die Datei existiert bereits" >&2
fi"""


class CloneFailureNamesItsCause(unittest.TestCase):
    """One pool per case; its stub cp fails the clone in one way."""

    def setUp(self):
        tmp = Path(tempfile.mkdtemp(prefix="test-scfc-")).resolve()
        self.addCleanup(shutil.rmtree, tmp, True)
        self.tmp = tmp
        self.pool = Pool(tmp, BUILD_ROOT_NAME)
        self.pool.write_build_root({"examples/x.ri": "v1\n"})
        self.pool.commit_build_root()
        built = tmp / "built-target"
        write_file(built / FINGERPRINT / "dep-lib-alpha", "")
        self.pool.stamp_gen(built)
        self.lane = self.pool.add_lane("_lane-1")

    def install_failing_clone(self, misbehaviour):
        write_executable(self.tmp / "stubs" / "cp",
                         failing_clone_stub(self.lane / "target", misbehaviour))

    def seed_with_failing_clone(self, misbehaviour):
        self.install_failing_clone(misbehaviour)
        seeded = self.pool.seed(self.lane)
        self.assertNotEqual(seeded.returncode, 0, seeded.stderr)
        self.assertEqual(seeded.stdout, "", seeded.stderr)
        return seeded

    @staticmethod
    def reap(proc):
        if proc.poll() is None:
            proc.kill()
        proc.communicate(timeout=SUBPROCESS_TIMEOUT_SECS)

    def assert_sole_cause(self, seeded, token):
        self.assertEqual(CAUSE.findall(seeded.stderr), [token], seeded.stderr)

    def test_file_exists_collision_names_a_concurrent_writer(self):
        seeded = self.seed_with_failing_clone(CONCURRENT_WRITER)

        self.assert_sole_cause(seeded, "concurrent-writer")
        self.assertNotIn(MISDIAGNOSIS, seeded.stderr)

    def test_unsupported_clone_names_missing_reflink_support(self):
        seeded = self.seed_with_failing_clone(NO_REFLINK)

        self.assert_sole_cause(seeded, "no-reflink")

    def test_out_of_space_names_no_space(self):
        seeded = self.seed_with_failing_clone(NO_SPACE)

        self.assert_sole_cause(seeded, "no-space")
        self.assertNotIn(MISDIAGNOSIS, seeded.stderr)

    def test_unrecognised_failure_reports_unclassified(self):
        seeded = self.seed_with_failing_clone(UNCLASSIFIED)

        self.assert_sole_cause(seeded, "unclassified")
        self.assertNotIn(MISDIAGNOSIS, seeded.stderr)

    def test_every_cause_present_is_named_in_table_order(self):
        seeded = self.seed_with_failing_clone(CONCURRENT_WRITER_AND_NO_SPACE)

        self.assertEqual(CAUSE.findall(seeded.stderr), ["no-space", "concurrent-writer"],
                         seeded.stderr)

    def test_a_silent_kill_is_named_as_a_signal_not_as_errors_above(self):
        seeded = self.seed_with_failing_clone(SILENTLY_KILLED)

        self.assert_sole_cause(seeded, "unclassified")
        self.assertIn("killed by signal 9", seeded.stderr)
        self.assertNotIn("errors above", seeded.stderr)

    def test_cp_errors_are_forwarded_before_the_cause(self):
        seeded = self.seed_with_failing_clone(CONCURRENT_WRITER)

        forwarded = (f"cp: cannot create directory '{self.lane / 'target' / FINGERPRINT}': "
                     "File exists")
        self.assertIn(forwarded, seeded.stderr)
        self.assertLess(seeded.stderr.index(forwarded),
                        seeded.stderr.index("cause=concurrent-writer"), seeded.stderr)

    def test_cp_errors_reach_stderr_while_cp_still_runs(self):
        # The stub reports a collision, then holds the clone open until the
        # test releases it (or a liveness cap passes), marking when it exits.
        released, exited = self.tmp / "released", self.tmp / "cp-exited"
        self.install_failing_clone(
            f"""echo "cp: cannot create directory '$dest/{FINGERPRINT}': File exists" >&2
for _ in $(seq 600); do [ -e {shlex.quote(str(released))} ] && break; sleep 0.1; done
: > {shlex.quote(str(exited))}""")
        seed = subprocess.Popen(
            ["bash", str(SEED), str(self.pool.gen), str(self.lane), "--fresh-checkout"],
            cwd=self.lane, env=self.pool.env, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.addCleanup(self.reap, seed)
        self.addCleanup(released.touch)

        seen = []
        for line in iter(seed.stderr.readline, ""):
            seen.append(line)
            if "File exists" in line:
                break
        cp_had_exited = exited.exists()
        released.touch()
        rest = seed.stderr.read()
        stdout = seed.stdout.read()
        returncode = seed.wait(timeout=SUBPROCESS_TIMEOUT_SECS)
        stderr = "".join(seen) + rest

        self.assertIn("File exists", "".join(seen), stderr)
        self.assertFalse(cp_had_exited,
                         "cp's error reached the seed's stderr only after cp exited:\n" + stderr)
        self.assertNotEqual(returncode, 0, stderr)
        self.assertEqual(stdout, "", stderr)
        self.assert_sole_cause(subprocess.CompletedProcess([], returncode, stdout, stderr),
                               "concurrent-writer")

    def test_cause_survives_a_localized_caller_locale(self):
        self.pool.env.update(LC_ALL="de_DE.UTF-8", LANG="de_DE.UTF-8")

        seeded = self.seed_with_failing_clone(LOCALIZED_CONCURRENT_WRITER)

        self.assert_sole_cause(seeded, "concurrent-writer")


if __name__ == "__main__":
    unittest.main()
