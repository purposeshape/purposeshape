#!/usr/bin/env python3
"""
test_warm_base_build_config_stamp.py — the end-to-end contract of the warm
base's one build-config stamp between its one writer and its two readers
(task 9317).

scripts/refresh-warm-base.sh writes <base>.gen.<N>.buildconfig beside every gen
it promotes, before the swap: one RUSTFLAGS= and one INVOCATION= line.
scripts/seed-warm-lane.sh compares a lane's RUSTFLAGS and
REIFY_WARM_LANE_INVOCATION against the stamp of the concrete gen it seeds from
and refuses without it; scripts/warm-lane-preflight.sh Checks 4/5 compare
against the stamp of the gen the base resolves to. Each reader parses the
stamp itself, so this suite reds on any drift between the writer's format and
either reader.

FIXTURE: a throwaway repo whose clean checkout plays _merge-verify and holds an
advancing target/ stamped as built from HEAD's tree (reify-verify-attempt.json),
and a linked-worktree lane at HEAD (tests/infra/seed_warm_lane_harness.py Pool).
The refresh is a copy staged with no-op siblings and a reflink-dropping `cp`
(tests/infra/refresh_warm_base_harness.py); the seed and the preflight are the
shipped scripts run in place, the preflight behind a `mountpoint` stub.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_warm_base_build_config_stamp.sh.
"""

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from refresh_warm_base_harness import (  # noqa: E402
    install_cp_stub, stage_refresh, stamp_built_tree)
from seed_warm_lane_harness import (  # noqa: E402
    REPO_ROOT, Pool, run, write_executable, write_file)

PREFLIGHT = REPO_ROOT / "scripts" / "warm-lane-preflight.sh"
# Seed prints every path it touches, so no fixture path may contain a value
# these cases grep for: the tempdir prefix and names below avoid all of them.
BUILD_ROOT_NAME = "build-root-playing-merge-verify"
RUSTFLAGS_STAMPED = "--cfg=e2e_alpha_flag"
RUSTFLAGS_OTHER = "--cfg=e2e_omega_flag"
FINGERPRINT = "sha256:e2e-fingerprint-0042"
NO_STAMP = "no build-config stamp"


class BuildConfigStampContract(unittest.TestCase):
    """One promoted gen per case: refresh -> seed / preflight."""

    def setUp(self):
        tmp = Path(tempfile.mkdtemp(prefix="test-wbcs-")).resolve()
        self.addCleanup(shutil.rmtree, tmp, True)
        self.tmp = tmp
        self.pool = Pool(tmp, BUILD_ROOT_NAME)
        self.pool.write_build_root({"src/lib.rs": "pub fn f() {}\n"})
        self.pool.commit_build_root()
        self.advancing = self.pool.build_root / "target"
        write_file(self.advancing / "debug" / ".fingerprint" / "alpha-1" / "dep-lib-alpha", "")
        stamp_built_tree(self.pool.build_root, self.advancing)

        # The refresh's and the preflight's PATH stubs: the reflink-dropping
        # `cp` and, for the preflight's Check 1, a `mountpoint` that says yes.
        self.stubs = tmp / "refresh-preflight-stubs"
        self.stubs.mkdir()
        install_cp_stub(self.stubs)
        write_executable(self.stubs / "mountpoint", "#!/bin/sh\nexit 0\n")
        self.refresh = stage_refresh(tmp / "refresh-scripts")

        self.base = self.pool.gen.parent / "target"
        self.base.parent.mkdir(parents=True)
        promoted = self.run_refresh()
        self.assertEqual(promoted.returncode, 0, promoted.stderr)
        self.assertEqual(self.base.resolve(), self.pool.gen, promoted.stderr)
        self.stamp = Path(f"{self.pool.gen}.buildconfig")

    def stubbed_env(self, rustflags):
        """The pool's hermetic env under `rustflags`, with the refresh/preflight stubs first."""
        return dict(self.pool.env, RUSTFLAGS=rustflags,
                    PATH=f"{self.stubs}:{self.pool.env['PATH']}")

    def run_refresh(self):
        return run(["bash", self.refresh, self.advancing, self.base,
                    "--landed-commit", self.pool.base_commit, "--invocation", FINGERPRINT],
                   self.pool.build_root, self.stubbed_env(RUSTFLAGS_STAMPED))

    def seed(self, lane_name, rustflags):
        """Seed a new lane from the CONCRETE gen (the D8 resolve convention)
        under `rustflags` and the stamped fingerprint."""
        lane = self.pool.add_lane(lane_name)
        self.pool.env.update(RUSTFLAGS=rustflags, REIFY_WARM_LANE_INVOCATION=FINGERPRINT)
        return lane, self.pool.seed(lane)

    def preflight(self, rustflags):
        return run(["bash", PREFLIGHT, "--mount", self.tmp, "--base-dir", self.base,
                    "--invocation", FINGERPRINT], self.tmp, self.stubbed_env(rustflags))

    def test_refresh_stamps_the_promoted_gen_with_its_build_config(self):
        self.assertTrue(self.stamp.is_file(), f"{self.stamp} is absent")
        self.assertEqual(self.stamp.read_text(),
                         f"RUSTFLAGS={RUSTFLAGS_STAMPED}\nINVOCATION={FINGERPRINT}\n")

    def test_seed_of_the_concrete_gen_under_its_build_config_succeeds(self):
        lane, seeded = self.seed("_lane-1", RUSTFLAGS_STAMPED)

        self.assertEqual(seeded.returncode, 0, seeded.stderr)
        self.assertEqual(seeded.stdout, f"{lane / 'target'}\n", seeded.stderr)

    def test_seed_under_other_rustflags_is_refused_naming_both(self):
        lane, seeded = self.seed("_lane-1", RUSTFLAGS_OTHER)

        self.assertEqual(seeded.returncode, 1, seeded.stderr)
        self.assertEqual(seeded.stdout, "", seeded.stderr)
        self.assertIn(RUSTFLAGS_STAMPED, seeded.stderr)
        self.assertIn(RUSTFLAGS_OTHER, seeded.stderr)
        self.assertFalse((lane / "target").exists(), seeded.stderr)

    def test_seed_of_a_gen_without_its_stamp_is_refused_naming_it(self):
        self.stamp.unlink()
        # Legacy base-level files would grandfather the unstamped gen (seed's
        # bounded migration, test_seed_warm_lane_guards.sh Block GF): none may exist.
        for legacy in (".rustflags", ".invocation"):
            Path(f"{self.base}{legacy}").unlink(missing_ok=True)

        _, seeded = self.seed("_lane-1", RUSTFLAGS_STAMPED)

        self.assertEqual(seeded.returncode, 1, seeded.stderr)
        self.assertEqual(seeded.stdout, "", seeded.stderr)
        self.assertIn(NO_STAMP, seeded.stderr)
        self.assertIn(str(self.stamp), seeded.stderr)

    def test_preflight_passes_under_the_stamped_build_config(self):
        checked = self.preflight(RUSTFLAGS_STAMPED)

        self.assertEqual(checked.returncode, 0, checked.stderr)
        self.assertIn("all checks passed", checked.stderr)

    def test_preflight_under_other_rustflags_fails_naming_both(self):
        checked = self.preflight(RUSTFLAGS_OTHER)

        self.assertNotEqual(checked.returncode, 0, checked.stderr)
        self.assertIn(RUSTFLAGS_STAMPED, checked.stderr)
        self.assertIn(RUSTFLAGS_OTHER, checked.stderr)


if __name__ == "__main__":
    unittest.main()
