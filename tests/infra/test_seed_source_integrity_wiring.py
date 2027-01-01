#!/usr/bin/env python3
"""
test_seed_source_integrity_wiring.py — scripts/seed-warm-lane.sh
--fresh-checkout runs scripts/warm-lane-source-integrity.sh --record on the
lane it seeded (task 9182).

Every case runs the SHIPPED seed and the SHIPPED detector with real git,
through the shared fixture tests/infra/seed_warm_lane_harness.py. What counts
as a sighting and what a record line says are the detector's own, pinned by
tests/infra/test_warm_lane_source_integrity.sh; this suite pins that the seed
asks, about the lane it was given, and neither fails nor repairs the lane over
the answer.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_seed_source_integrity_wiring.sh.
"""

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from seed_warm_lane_harness import SEED, Pool, run, write_file  # noqa: E402

BUILD_ROOT_NAME = "build-root-playing-merge-verify"
VANISHED = "src/gone.rs"
# The colon and space tell a record from the detector's own file name.
RECORD_PREFIX = "source-integrity: "


class SeedRunsTheVanishedSourceDetector(unittest.TestCase):
    """One pool and one lane on task/1 per case."""

    def setUp(self):
        tmp = Path(tempfile.mkdtemp(prefix="test-ssiw-")).resolve()
        self.addCleanup(shutil.rmtree, tmp, True)
        self.pool = Pool(tmp, BUILD_ROOT_NAME)
        self.pool.write_build_root({"tracked.txt": "v1\n", VANISHED: "x\n"})
        self.pool.commit_build_root()
        built = tmp / "built-target"
        write_file(built / "debug" / "a.txt", "")
        self.pool.stamp_gen(built)
        self.lane = self.pool.add_lane("_lane-1", branch="task/1")

    def records(self):
        """The store log's source-integrity lines, without the log's own prefix."""
        log = self.pool.build_root / ".git" / "reify-main-gate.log"
        if not log.exists():
            return []
        return [line[line.index(RECORD_PREFIX):] for line in log.read_text().splitlines()
                if RECORD_PREFIX in line]

    def assert_seeded(self, seeded):
        self.assertEqual(seeded.returncode, 0, seeded.stderr)
        self.assertEqual(seeded.stdout, f"{self.lane / 'target'}\n", seeded.stderr)

    def assert_vanish_recorded(self, seeded):
        head = self.pool.git(self.lane, "rev-parse", "HEAD")
        self.assertEqual(self.records(), [
            f"{RECORD_PREFIX}deleted=1 phantom=0 lane={self.lane} branch=task/1 head={head}",
            f"{RECORD_PREFIX}deleted: {VANISHED} lane={self.lane}",
        ], seeded.stderr)

    def test_a_vanished_tracked_file_is_recorded_and_left_missing(self):
        (self.lane / VANISHED).unlink()

        seeded = self.pool.seed(self.lane)

        self.assert_seeded(seeded)
        self.assert_vanish_recorded(seeded)
        self.assertFalse((self.lane / VANISHED).exists(), "the seed restored the evidence")

    def test_a_clean_lane_records_nothing(self):
        seeded = self.pool.seed(self.lane)

        self.assert_seeded(seeded)
        self.assertEqual(self.records(), [], seeded.stderr)

    def test_an_inherited_git_index_does_not_hide_the_vanish(self):
        sibling = self.pool.add_lane("_lane-2", branch="task/2")
        sibling_index = self.pool.git(
            sibling, "rev-parse", "--path-format=absolute", "--git-path", "index")
        (self.lane / VANISHED).unlink()

        seeded = run(["bash", SEED, self.pool.gen, self.lane, "--fresh-checkout"], self.lane,
                     dict(self.pool.env, GIT_INDEX_FILE=sibling_index))

        self.assert_seeded(seeded)
        self.assert_vanish_recorded(seeded)


if __name__ == "__main__":
    unittest.main()
