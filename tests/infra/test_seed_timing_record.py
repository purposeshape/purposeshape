#!/usr/bin/env python3
"""
test_seed_timing_record.py — stdlib unittest for scripts/seed_timing_record.py,
the codec of the one REIFY_SEED_TIMING record scripts/seed-warm-lane.sh writes
on stderr at the end of every successful seed (task 11508).

Every case drives the codec through its CLI: `emit` (what the seed calls) and
`extract` (what an analysis runs over a log). Records fed to `extract` are made
by `emit`, never typed as JSON literals, so producer and reader meet only
through the module's own grammar. SeedEmitsOneRecord runs the REAL seed through
the shared fixture tests/infra/seed_warm_lane_harness.py and reads its stderr
with `extract`; two of its failure cases run a copy of the seed staged beside a
sibling stubbed to exit 1, as test_drop_canon_invocation_files.py stages one.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_seed_timing_record.sh.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
import seed_warm_lane_harness as seed_harness  # noqa: E402  (imported after sys.path manipulation)

REPO_ROOT = Path(__file__).resolve().parents[2]
CODEC = REPO_ROOT / "scripts" / "seed_timing_record.py"
PREFIX = "REIFY_SEED_TIMING "
FIELD_ORDER = ["schema", "started_at", "clone_started_at", "clone_secs", "seed_secs",
               "lane", "base", "base_gen", "mode"]

INSTANTS = {
    "--started-at": "1700000000.000000",
    "--clone-started-at": "1700000001.250000",
    "--clone-ended-at": "1700000003.750000",
    "--ended-at": "1700000010.500000",
}


def scratch(test):
    tmp = tempfile.TemporaryDirectory(prefix="test-seed-timing-record-")
    test.addCleanup(tmp.cleanup)
    return Path(os.path.realpath(tmp.name))


def codec(*args, stdin=b""):
    return subprocess.run([sys.executable, "-I", str(CODEC), *map(str, args)],
                          input=stdin, capture_output=True, check=False)


def diag(completed):
    return (f"\n--- exit {completed.returncode} ---\n--- stdout ---\n"
            f"{completed.stdout.decode(errors='replace')}\n--- stderr ---\n"
            f"{completed.stderr.decode(errors='replace')}")


def emit_args(lane, base, mode="fresh-checkout", **instants):
    merged = {**INSTANTS, **instants}
    args = ["emit"]
    for flag, value in merged.items():
        args += [flag, value]
    return [*args, "--lane", lane, "--base", base, "--mode", mode]


class CodecPresent(unittest.TestCase):
    def setUp(self):
        self.assertTrue(CODEC.is_file(), f"{CODEC} is missing, and python3 exits 2 for that too")
        self.tmp = scratch(self)
        self.lane = self.tmp / "lanes" / "_lane-1"
        self.lane.mkdir(parents=True)
        self.gen = self.tmp / "base" / "target.gen.7"
        self.gen.mkdir(parents=True)

    def emitted(self, lane=None, base=None, mode="fresh-checkout", **instants):
        """The one record line `emit` prints, without its newline."""
        result = codec(*emit_args(lane or self.lane, base or self.gen, mode, **instants))
        self.assertEqual(result.returncode, 0, diag(result))
        lines = result.stdout.decode().splitlines()
        self.assertEqual(len(lines), 1, diag(result))
        return lines[0]


def decoded(line):
    return json.loads(line[line.index(PREFIX) + len(PREFIX):])


def reencoded(line, drop=(), **changes):
    """`line`'s record with the keys in `drop` removed and `changes` applied."""
    record = {key: value for key, value in decoded(line).items() if key not in drop}
    return PREFIX + json.dumps({**record, **changes})


class EmitTests(CodecPresent):
    def test_a_full_emit_prints_one_prefixed_line_with_fixed_field_order_and_realpaths(self):
        link = self.tmp / "lane-link"
        link.symlink_to(self.lane)
        result = codec(*emit_args(link, self.gen))
        self.assertEqual(result.returncode, 0, diag(result))
        self.assertEqual(result.stderr, b"", diag(result))
        lines = result.stdout.decode().split("\n")
        self.assertEqual(len(lines), 2, diag(result))
        self.assertEqual(lines[1], "", diag(result))
        self.assertTrue(lines[0].startswith(PREFIX), diag(result))
        record = json.loads(lines[0][len(PREFIX):])
        self.assertEqual(list(record), FIELD_ORDER)
        self.assertEqual(record, {
            "schema": "reify.seed-timing/1",
            "started_at": 1700000000.0,
            "clone_started_at": 1700000001.25,
            "clone_secs": 2.5,
            "seed_secs": 10.5,
            "lane": os.path.realpath(self.lane),
            "base": os.path.realpath(self.gen),
            "base_gen": 7,
            "mode": "fresh-checkout",
        })

    def test_a_base_with_no_gen_suffix_has_a_null_base_gen(self):
        plain = self.tmp / "base" / "target"
        plain.mkdir()
        record = decoded(self.emitted(base=plain))
        self.assertIsNone(record["base_gen"])
        self.assertEqual(record["base"], str(plain))

    def test_reset_in_place_is_accepted_and_echoed(self):
        self.assertEqual(decoded(self.emitted(mode="reset-in-place"))["mode"], "reset-in-place")

    def assert_refused(self, result):
        self.assertNotEqual(result.returncode, 0, diag(result))
        self.assertEqual(result.stdout, b"", diag(result))
        return result.stderr.decode()

    def test_an_unknown_mode_is_refused(self):
        stderr = self.assert_refused(codec(*emit_args(self.lane, self.gen, mode="warm-reuse")))
        self.assertIn("--mode", stderr)

    def test_a_non_numeric_instant_is_refused(self):
        stderr = self.assert_refused(codec(*emit_args(self.lane, self.gen, **{"--started-at": "soon"})))
        self.assertIn("--started-at", stderr)

    def test_a_clone_starting_before_the_seed_is_refused_naming_both_instants(self):
        stderr = self.assert_refused(codec(*emit_args(
            self.lane, self.gen, **{"--clone-started-at": "1699999999.5"})))
        self.assertIn("clone_started_at >= started_at", stderr)
        self.assertIn("1699999999.5", stderr)
        self.assertIn("1700000000.0", stderr)

    def test_a_clone_ending_after_the_seed_is_refused_naming_both_ends(self):
        stderr = self.assert_refused(codec(*emit_args(
            self.lane, self.gen, **{"--clone-ended-at": "1700000012.0"})))
        self.assertIn("clone_started_at + clone_secs <= started_at + seed_secs", stderr)
        self.assertIn("1700000012.0", stderr)
        self.assertIn("1700000010.5", stderr)


def relay(record_line):
    """A seed stderr line as warm-lane-gc.sh relays it: `warn "  [seed] $line"`."""
    return f"\x1b[1;33m[warn]\x1b[0m    [seed] {record_line}"


class ExtractTests(CodecPresent):
    def setUp(self):
        super().setUp()
        self.records = [
            self.emitted(lane=self.make_lane(n), **{"--started-at": f"170000000{n}.000000",
                                                    "--clone-started-at": f"170000000{n}.500000",
                                                    "--clone-ended-at": f"170000000{n}.750000",
                                                    "--ended-at": f"170000000{n}.900000"})
            for n in range(6)
        ]

    def make_lane(self, n):
        lane = self.tmp / "lanes" / f"_lane-{10 + n}"
        lane.mkdir()
        return lane

    def log_parts(self):
        """Two chunks of log text, together holding every record in self.records in order."""
        r = self.records
        df_stderr = (relay(r[3]) + "\n"
                     + "\x1b[1;34m[info]\x1b[0m  Clone complete: /x/target\n"
                     + relay(r[4]) + "\n")
        first = (r[0] + "\n"
                 + relay(r[1]) + "\n"
                 + "Dec  9 02:37:00 host warm-lane-gc-sweep.sh[123]: "
                 + "#033[1;33m[warn]#033[0m    [seed] " + r[2] + "\n").encode()
        second = ("Dec  9 02:37:01 host python3[456]: warm-lane gc: script exited 1 (stderr="
                  + repr(df_stderr) + ")\n"
                  + "Dec  9 02:37:02 host systemd[1]: Started something unrelated.\n").encode()
        second += b"\xff not utf-8 " + r[5].encode() + b"\n"
        return first, second

    def assert_every_record_in_order(self, result):
        self.assertEqual(result.returncode, 0, diag(result))
        self.assertEqual(result.stderr, b"", diag(result))
        found = [json.loads(line) for line in result.stdout.decode().splitlines()]
        self.assertEqual(found, [decoded(line) for line in self.records], diag(result))

    def test_every_embedding_is_found_in_order_from_stdin(self):
        first, second = self.log_parts()
        self.assert_every_record_in_order(codec("extract", stdin=first + second))

    def test_every_embedding_is_found_in_order_from_files_in_argument_order(self):
        first, second = self.log_parts()
        paths = [self.tmp / "syslog.2", self.tmp / "syslog.1"]
        paths[0].write_bytes(first)
        paths[1].write_bytes(second)
        self.assert_every_record_in_order(codec("extract", *paths))

    def test_malformed_records_are_reported_by_line_and_the_good_one_still_printed(self):
        good = self.records[0]
        wrong_schema = self.records[1].replace("reify.seed-timing/1", "reify.seed-timing/0")
        self.assertNotEqual(wrong_schema, self.records[1])
        refused = {
            "a missing key": (reencoded(self.records[2], drop=("base_gen",)), "base_gen"),
            "a negative clone": (reencoded(self.records[3], clone_secs=-0.25), "clone_secs"),
            "a relative lane": (reencoded(self.records[4], lane="lanes/_lane-14"), "lane"),
            "a bool base gen": (reencoded(self.records[5], base_gen=True), "base_gen"),
            "a NaN instant": (reencoded(self.records[0], started_at=float("nan")), "started_at"),
            "a non-object value": (PREFIX + "[1]", "object"),
        }
        log = self.tmp / "syslog"
        log.write_text(good + "\n"
                       + "an unrelated line\n"
                       + PREFIX + '{"schema": "reify.seed-timing/1", "started_at": 17\n'
                       + wrong_schema + "\n"
                       + "".join(line + "\n" for line, _ in refused.values()))
        result = codec("extract", log)
        self.assertEqual(result.returncode, 1, diag(result))
        self.assertEqual([json.loads(line) for line in result.stdout.decode().splitlines()],
                         [decoded(good)], diag(result))
        reports = [line.split(": ", 1) for line in result.stderr.decode().splitlines()]
        self.assertEqual([where for where, _ in reports],
                         [f"{log}:{n}" for n in range(3, 5 + len(refused))], diag(result))
        for (case, (_, named)), (_, reason) in zip(refused.items(), reports[2:]):
            with self.subTest(case=case):
                self.assertIn(named, reason, diag(result))

    def test_an_unreadable_file_exits_2_naming_it(self):
        missing = self.tmp / "no-such-syslog"
        result = codec("extract", missing)
        self.assertEqual(result.returncode, 2, diag(result))
        self.assertEqual(result.stdout, b"", diag(result))
        self.assertIn(str(missing), result.stderr.decode(), diag(result))


DROPPER = "drop-canon-invocation-files.py"


class SeedEmitsOneRecord(unittest.TestCase):
    """The REAL seed-warm-lane.sh ends every successful seed with one record on
    stderr, and a seed refused before its clone or failing after it with none;
    an emit that fails leaves the seed's success and stdout as they were. Pool
    built as test_drop_canon_invocation_files.py SeedStep builds its pool: a
    hand-made built target and no cargo."""

    def setUp(self):
        self.assertTrue(CODEC.is_file(), f"{CODEC} is missing")
        self.tmp = scratch(self)
        self.pool = seed_harness.Pool(self.tmp, "build-root-playing-merge-verify")
        self.pool.write_build_root({"tracked.txt": "v1\n"})
        self.pool.commit_build_root()
        built = self.tmp / "built-target"
        seed_harness.write_file(built / "debug" / "base_artifact.a", "base artifact\n")
        self.pool.stamp_gen(built)

    def seed_diag(self, result):
        return (f"\n--- seed exit {result.returncode} ---\n--- stdout ---\n{result.stdout}"
                f"\n--- stderr ---\n{result.stderr}")

    def seed_copy(self, failing):
        """A copy of the seed beside the siblings it sources and runs (the
        lane-lock lib included), `failing` stubbed to exit 1 and the dropper,
        whose import closure is not staged, to exit 0."""
        copy_dir = self.tmp / "seed-copy"
        copy_dir.mkdir()
        for name in (seed_harness.SEED.name, "lib_lane_lock.sh", "relocate-depinfo-paths.py",
                     "cargo_depinfo.py", CODEC.name):
            shutil.copy2(seed_harness.SEED.parent / name, copy_dir / name)
        for name, status in ((DROPPER, 0), (failing, 1)):
            (copy_dir / name).write_text(f"raise SystemExit({status})\n")
        return copy_dir / seed_harness.SEED.name

    def records_of(self, result):
        """The records `extract` reads from the seed's stderr, as decoded JSON."""
        found = codec("extract", stdin=result.stderr.encode())
        self.assertEqual(found.returncode, 0, diag(found) + self.seed_diag(result))
        return [json.loads(line) for line in found.stdout.decode().splitlines()]

    def the_one_record(self, result):
        self.assertEqual(result.returncode, 0, self.seed_diag(result))
        carrying = [line for line in result.stderr.splitlines() if PREFIX in line]
        self.assertEqual(len(carrying), 1, self.seed_diag(result))
        records = self.records_of(result)
        self.assertEqual(len(records), 1, self.seed_diag(result))
        return records[0]

    def test_a_fresh_checkout_seed_ends_with_one_record_inside_its_own_run(self):
        lane = self.pool.add_lane("_lane-1")
        before = time.time()
        result = self.pool.seed(lane)
        after = time.time()
        record = self.the_one_record(result)
        self.assertEqual(result.stdout, f"{lane / 'target'}\n")
        self.assertEqual(
            (record["lane"], record["base"], record["base_gen"], record["mode"]),
            (os.path.realpath(lane), os.path.realpath(self.pool.gen), 1, "fresh-checkout"))
        self.assertLessEqual(before, record["started_at"])
        self.assertLessEqual(record["started_at"], record["clone_started_at"])
        self.assertGreaterEqual(record["clone_secs"], 0)
        clone_end = record["clone_started_at"] + record["clone_secs"]
        seed_end = record["started_at"] + record["seed_secs"]
        self.assertLessEqual(clone_end, seed_end)
        self.assertLessEqual(seed_end, after + 1e-6)

    def test_the_record_joins_the_lane_seed_stamp_exactly(self):
        lane = self.pool.add_lane("_lane-1")
        record = self.the_one_record(self.pool.seed(lane))
        stamp = json.loads(Path(f"{os.path.realpath(lane)}.seed-stamp.json").read_text())
        self.assertEqual((stamp["lane_dir"], stamp["started_at"]), (record["lane"], record["started_at"]))

    def test_a_reset_in_place_seed_ends_with_one_record_of_its_mode(self):
        lane = self.pool.add_lane("_lane-2")
        record = self.the_one_record(self.pool.seed(lane, mode="--reset-in-place"))
        self.assertEqual(record["mode"], "reset-in-place")

    def assert_no_record(self, result):
        self.assertEqual([line for line in result.stderr.splitlines() if PREFIX in line], [],
                         self.seed_diag(result))

    def test_a_seed_refused_before_its_clone_emits_no_record(self):
        lane = self.pool.add_lane("_lane-3")
        result = self.pool.seed(lane, gen=self.tmp / "no-such-base" / "target.gen.9")
        self.assertNotEqual(result.returncode, 0, self.seed_diag(result))
        self.assert_no_record(result)

    def test_a_seed_failing_after_its_clone_emits_no_record(self):
        lane = self.pool.add_lane("_lane-4")
        result = self.pool.seed(lane, seed_script=self.seed_copy(failing=DROPPER))
        self.assertNotEqual(result.returncode, 0, self.seed_diag(result))
        self.assertTrue((lane / "target" / "debug" / "base_artifact.a").is_file(),
                        "the clone never ran" + self.seed_diag(result))
        self.assertIn(DROPPER, result.stderr, self.seed_diag(result))
        self.assertEqual(result.stdout, "", self.seed_diag(result))
        self.assert_no_record(result)

    def test_a_failing_emit_warns_and_the_seed_still_succeeds_with_its_one_stdout_line(self):
        lane = self.pool.add_lane("_lane-5")
        result = self.pool.seed(lane, seed_script=self.seed_copy(failing=CODEC.name))
        self.assertEqual(result.returncode, 0, self.seed_diag(result))
        self.assertEqual(result.stdout, f"{lane / 'target'}\n", self.seed_diag(result))
        self.assertIn("seed timing record not emitted", result.stderr, self.seed_diag(result))
        self.assert_no_record(result)


if __name__ == "__main__":
    unittest.main()
