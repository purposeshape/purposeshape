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
for every cause.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_seed_clone_failure_cause.sh.
"""

import re
import shlex
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from seed_warm_lane_harness import Pool, write_executable, write_file  # noqa: E402

BUILD_ROOT_NAME = "build-root-playing-merge-verify"
FINGERPRINT = "debug/.fingerprint/alpha-1"
MISDIAGNOSIS = "does not support reflinks"
CAUSE = re.compile(r"cause=([a-z-]+)")

# The stub's argument parse is harness.STUB_CP's; only the clone misbehaves.
STUB_CP_TEMPLATE = """#!/usr/bin/env bash
src=""
dest=""
for arg in "$@"; do
    case "$arg" in
        -*) ;;
        *) if [ -z "$src" ]; then src="$arg"; else dest="$arg"; fi ;;
    esac
done
if [ "$dest" != {clone_dest} ]; then
    exec /bin/cp -a "$src" "$dest"
fi
{misbehaviour}
exit 1
"""

CONCURRENT_WRITER = f"""/bin/cp -a "$src" "$dest"
echo "cp: cannot create directory '$dest/{FINGERPRINT}': File exists" >&2
echo "cp: cannot create directory '$dest/debug/.fingerprint': File exists" >&2"""

NO_REFLINK = """echo "cp: failed to clone '$dest' from '$src': Operation not supported" >&2"""

NO_SPACE = """echo "cp: error writing '$dest/debug/x': No space left on device" >&2"""

UNCLASSIFIED = """echo "cp: error reading '$src/debug/x': Input/output error" >&2"""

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

    def seed_with_failing_clone(self, misbehaviour):
        clone_dest = shlex.quote(str(self.lane / "target"))
        write_executable(self.tmp / "stubs" / "cp",
                         STUB_CP_TEMPLATE.format(clone_dest=clone_dest,
                                                 misbehaviour=misbehaviour))
        seeded = self.pool.seed(self.lane)
        self.assertNotEqual(seeded.returncode, 0, seeded.stderr)
        self.assertEqual(seeded.stdout, "", seeded.stderr)
        return seeded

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

    def test_unrecognised_failure_asserts_no_cause(self):
        seeded = self.seed_with_failing_clone(UNCLASSIFIED)

        self.assert_sole_cause(seeded, "unclassified")
        self.assertNotIn(MISDIAGNOSIS, seeded.stderr)

    def test_cp_errors_are_forwarded(self):
        seeded = self.seed_with_failing_clone(CONCURRENT_WRITER)

        self.assertIn(f"cp: cannot create directory '{self.lane / 'target' / FINGERPRINT}': "
                      "File exists", seeded.stderr)

    def test_cause_survives_a_localized_caller_locale(self):
        self.pool.env.update(LC_ALL="de_DE.UTF-8", LANG="de_DE.UTF-8")

        seeded = self.seed_with_failing_clone(LOCALIZED_CONCURRENT_WRITER)

        self.assertIn("cause=concurrent-writer", seeded.stderr)


if __name__ == "__main__":
    unittest.main()
