#!/usr/bin/env python3
"""
test_lib_lane_seed.py — scripts/lib_lane_seed.sh, warm-lane-gc.sh's
"unchanged since its last seed on the current generation?" probe (task 9611).

Every case drives the lib's public seam, sourced in a fresh bash:
`lane_seed_unchanged LANE CURRENT_GEN`. Its exit code is the verdict (0 means
unchanged, so gc skips the lane; anything else means reset) and
LANE_SEED_REASON is the reason. The fixture is a base symlink onto a gen dir
and a lane whose target/ dirs are all aged to NOW-100; most stamps are
hand-written with exited_at NOW-50, so a "written since" case sets its mtimes
explicitly rather than racing the kernel's coarse file clock. NOW is a whole
second, so every mtime set here reads back exactly.

WriterSeamTests writes its stamp with the REAL scripts/verify-ledger.py
seed-stamp, so a drift between the writer's and the lib's spelling of the
schema, the stamp suffix or a field reds here.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin
wrapper tests/infra/test_lib_lane_seed.sh.
"""

import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

REPO_ROOT = Path(__file__).resolve().parents[2]
LIB = REPO_ROOT / "scripts" / "lib_lane_seed.sh"
TOOL = REPO_ROOT / "scripts" / "verify-ledger.py"
BASH = shutil.which("bash")

SEAM = 'source "$1"; lane_seed_unchanged "$2" "$3"; rc=$?; printf %s "$LANE_SEED_REASON"; exit $rc'

TARGET_DIRS = (
    "debug/deps",
    "debug/.fingerprint",
    "debug/build",
    "debug/incremental",
    "tmp",
    "x86_64-unknown-linux-gnu/debug/deps",
    "x86_64-unknown-linux-gnu/debug/.fingerprint",
)

LOGGING_PYTHON3 = """#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$PYTHON3_STUB_LOG"
exit 127
"""


def write_executable(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def age_tree(root, when):
    for dirpath, _dirnames, _filenames in os.walk(root):
        os.utime(dirpath, (when, when))


class Fixture:
    """base/target -> target.gen.1, and pool/lane/target with every dir aged."""

    def __init__(self, add_cleanup):
        self.root = Path(os.path.realpath(tempfile.mkdtemp(prefix="lane-seed-")))
        add_cleanup(shutil.rmtree, self.root, True)
        self.now = float(int(time.time()))
        self.aged = self.now - 100
        self.exited = self.now - 50
        self.base = self.root / "base"
        self.gen1 = self.base / "target.gen.1"
        self.gen1.mkdir(parents=True)
        (self.base / "target").symlink_to("target.gen.1")
        self.pool = self.root / "pool"
        self.lane = self.pool / "lane"
        self.target = self.lane / "target"
        for rel in TARGET_DIRS:
            (self.target / rel).mkdir(parents=True)
        age_tree(self.target, self.aged)
        self.stubs = self.root / "stubs"
        self.stubs.mkdir()
        self.python3_log = self.root / "python3.log"

    @property
    def current_gen(self):
        return os.path.realpath(self.base / "target")

    @property
    def stamp_path(self):
        return Path(os.path.realpath(self.lane) + ".seed-stamp.json")

    def stamp_fields(self, **overrides):
        stamp = {
            "schema": "reify.lane-seed/1",
            "seed_id": "0123456789abcdef",
            "lane_dir": os.path.realpath(self.lane),
            "mode": "fresh-checkout",
            "started_at": self.exited - 10,
            "exited_at": self.exited,
            "base_gen": self.current_gen,
        }
        stamp.update(overrides)
        return stamp

    def write_stamp(self, **overrides):
        self.stamp_path.write_text(json.dumps(self.stamp_fields(**overrides)) + "\n")

    def write_stamp_text(self, text):
        self.stamp_path.write_text(text)

    def install_logging_python3(self):
        write_executable(self.stubs / "python3", LOGGING_PYTHON3)

    def probe(self, lane=None, current_gen=None):
        env = dict(os.environ)
        env["PATH"] = f"{self.stubs}{os.pathsep}{os.environ['PATH']}"
        env["PYTHON3_STUB_LOG"] = str(self.python3_log)
        run = subprocess.run(
            [BASH, "-c", SEAM, "_", str(LIB), str(lane or self.lane),
             self.current_gen if current_gen is None else current_gen],
            env=env,
            capture_output=True,
            text=True,
        )
        return run.returncode, run.stdout


class LaneSeedCase(unittest.TestCase):
    def setUp(self):
        self.fixture = Fixture(self.addCleanup)

    def assertUnchanged(self, **probe_args):
        rc, reason = self.fixture.probe(**probe_args)
        self.assertEqual(rc, 0, reason)
        return reason

    def assertReset(self, **probe_args):
        rc, reason = self.fixture.probe(**probe_args)
        self.assertNotEqual(rc, 0, reason)
        return reason


class WriterSeamTests(LaneSeedCase):
    def test_a_stamp_from_the_real_writer_reads_as_unchanged(self):
        written = subprocess.run(
            ["python3", str(TOOL), "seed-stamp", "--lane-dir", str(self.fixture.lane),
             "--mode", "fresh-checkout", "--started-at", str(self.fixture.exited),
             "--base-gen", str(self.fixture.gen1)],
            env=hermetic_env(), capture_output=True, text=True,
        )
        self.assertEqual(written.returncode, 0, written.stderr)
        self.assertTrue(self.fixture.stamp_path.exists())
        reason = self.assertUnchanged()
        self.assertIn(str(self.fixture.gen1), reason)


class UnchangedTests(LaneSeedCase):
    def test_a_valid_stamp_over_an_untouched_target_is_unchanged(self):
        self.fixture.write_stamp()
        reason = self.assertUnchanged()
        self.assertIn(self.fixture.current_gen, reason)

    def test_a_lane_reached_through_a_symlinked_pool_finds_its_realpath_stamp(self):
        self.fixture.write_stamp()
        pool_link = self.fixture.root / "pool-link"
        pool_link.symlink_to(self.fixture.pool)
        self.assertUnchanged(lane=pool_link / "lane")


class WrittenSinceTheSeedTests(LaneSeedCase):
    def setUp(self):
        super().setUp()
        self.fixture.write_stamp()

    def test_a_new_file_in_debug_deps(self):
        (self.fixture.target / "debug" / "deps" / "libnew.rlib").write_text("x")
        self.assertIn("target/debug/deps written", self.assertReset())

    def test_a_new_unit_dir_in_debug_fingerprint(self):
        (self.fixture.target / "debug" / ".fingerprint" / "new-unit-0123").mkdir()
        self.assertIn("target/debug/.fingerprint written", self.assertReset())

    def test_a_new_build_script_dir_in_debug_build(self):
        (self.fixture.target / "debug" / "build" / "new-crate-0123456789abcdef").mkdir()
        self.assertIn("target/debug/build written", self.assertReset())

    def test_a_new_session_dir_in_debug_incremental(self):
        (self.fixture.target / "debug" / "incremental" / "new_crate-0abc123").mkdir()
        self.assertIn("target/debug/incremental written", self.assertReset())

    def test_a_new_unit_dir_in_a_target_triple_fingerprint(self):
        (self.fixture.target / "x86_64-unknown-linux-gnu" / "debug" / ".fingerprint" / "new-unit-0123").mkdir()
        self.assertIn(
            "target/x86_64-unknown-linux-gnu/debug/.fingerprint written", self.assertReset()
        )

    def test_a_new_file_in_target_tmp(self):
        (self.fixture.target / "tmp" / "scratch").write_text("x")
        self.assertIn("target/tmp written", self.assertReset())

    def test_a_new_file_in_a_target_triple_profile(self):
        (self.fixture.target / "x86_64-unknown-linux-gnu" / "debug" / "deps" / "libnew.rlib").write_text("x")
        self.assertIn("target/x86_64-unknown-linux-gnu/debug/deps written", self.assertReset())

    def test_target_itself_touched(self):
        os.utime(self.fixture.target, (self.fixture.now, self.fixture.now))
        self.assertReset()

    def test_an_mtime_exactly_at_exited_at_resets(self):
        deps = self.fixture.target / "debug" / "deps"
        os.utime(deps, (self.fixture.exited, self.fixture.exited))
        self.assertEqual(deps.stat().st_mtime, self.fixture.exited)
        self.assertIn("target/debug/deps written", self.assertReset())


class GenerationTests(LaneSeedCase):
    def test_the_base_moved_to_a_new_gen(self):
        self.fixture.write_stamp()
        (self.fixture.base / "target.gen.2").mkdir()
        link = self.fixture.base / "target"
        link.unlink()
        link.symlink_to("target.gen.2")
        self.assertTrue(self.fixture.current_gen.endswith("target.gen.2"))
        self.assertReset()

    def test_an_empty_current_gen(self):
        self.fixture.write_stamp()
        self.assertReset(current_gen="")


class StampReadingTests(LaneSeedCase):
    def test_no_target_dir(self):
        self.fixture.write_stamp()
        shutil.rmtree(self.fixture.target)
        self.assertIn("no target/", self.assertReset())

    def test_a_truncated_stamp(self):
        text = json.dumps(self.fixture.stamp_fields())
        self.fixture.write_stamp_text(text[: len(text) // 2])
        self.assertReset()

    def test_a_stamp_that_is_a_json_array(self):
        self.fixture.write_stamp_text(json.dumps([self.fixture.stamp_fields()]))
        self.assertReset()

    def test_a_newer_schema(self):
        self.fixture.write_stamp(schema="reify.lane-seed/2")
        self.assertReset()

    def test_no_base_gen_key(self):
        stamp = self.fixture.stamp_fields()
        del stamp["base_gen"]
        self.fixture.write_stamp_text(json.dumps(stamp))
        self.assertReset()

    def test_an_empty_base_gen(self):
        self.fixture.write_stamp(base_gen="")
        self.assertReset()

    def test_a_base_gen_spelled_through_the_symlink_is_not_normalised(self):
        self.fixture.write_stamp(base_gen=os.path.realpath(self.fixture.base) + "/target")
        self.assertReset()


class ExitedAtTests(LaneSeedCase):
    def test_a_string(self):
        self.fixture.write_stamp(exited_at=str(self.fixture.exited))
        self.assertReset()

    def test_a_boolean(self):
        self.fixture.write_stamp(exited_at=True)
        self.assertReset()

    def test_in_the_future(self):
        self.fixture.write_stamp(exited_at=self.fixture.now + 3600)
        self.assertReset()

    def test_nan(self):
        self.fixture.write_stamp(exited_at=float("nan"))
        self.assertIn('"exited_at": NaN', self.fixture.stamp_path.read_text())
        self.assertReset()

    def test_infinity(self):
        self.fixture.write_stamp(exited_at=float("inf"))
        self.assertIn('"exited_at": Infinity', self.fixture.stamp_path.read_text())
        self.assertReset()


class InterpreterTests(LaneSeedCase):
    def test_python3_absent_resets(self):
        self.fixture.write_stamp()
        self.fixture.install_logging_python3()
        reason = self.assertReset()
        self.assertIn("127", reason)
        self.assertTrue(self.fixture.python3_log.exists())
        self.assertNotEqual(self.fixture.python3_log.read_text(), "")

    def test_no_stamp_resets_silently_without_starting_python3(self):
        self.fixture.install_logging_python3()
        rc, reason = self.fixture.probe()
        self.assertNotEqual(rc, 0)
        self.assertEqual(reason, "")
        self.assertFalse(self.fixture.python3_log.exists())


if __name__ == "__main__":
    unittest.main()
