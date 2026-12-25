#!/usr/bin/env python3
"""
test_prune_unconsulted_target.py — stdlib unittest for
scripts/prune-unconsulted-target.sh, the fingerprint-consult liveness trim of a
cargo profile's deps/ (task 9246; the rule itself is #8352's).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_prune_unconsulted_target.sh.

HERMETIC: `findmnt` is a PATH stub that appends its argv to a calls file and
prints $REIFY_TEST_FINDMNT_OPTIONS (default rw,relatime) as the mount's option
list; REIFY_TEST_FINDMNT_FAIL=1 makes it fail. The real mount options of the
temp filesystem never decide a case.

FIXTURE TIMES: fixed past dates, applied with os.utime to each fingerprint file
LAST, and no fixture file is opened afterwards (reading one under relatime would
move its atime, which is the very evidence under test).

FIXTURE RULE (from tests/infra/test_refresh_warm_base.sh Block LIVE): every
profile with a dead unit also carries a unit consulted at its ANCHOR. Without
one the dead unit is the newest consult, becomes the anchor and is correctly
kept, so a 'gone' assertion would fail for the wrong reason.
"""

import fcntl
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
import refresh_warm_base_harness as refresh_harness  # noqa: E402
from refresh_warm_base_harness import env_without, write_executable  # noqa: E402

REPO_ROOT = INFRA_DIR.parents[1]
SCRIPT = REPO_ROOT / "scripts" / "prune-unconsulted-target.sh"

HOUR = 3600
DAY = 24 * HOUR
ANCHOR = datetime(2026, 3, 10, tzinfo=timezone.utc).timestamp()

STUB_FINDMNT = """#!/bin/sh
echo "findmnt $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
if [ "${REIFY_TEST_FINDMNT_FAIL:-}" = "1" ]; then
    echo "findmnt: SIMULATED failure (REIFY_TEST_FINDMNT_FAIL=1)" >&2
    exit 1
fi
echo "${REIFY_TEST_FINDMNT_OPTIONS-rw,relatime}"
exit 0
"""

# df stub: the Nth call prints the Nth byte value of $REIFY_TEST_DF_SEQ_FILE (one
# per line), repeating the last once the sequence is exhausted.
STUB_DF = """#!/bin/sh
echo "df $*" >> "$REIFY_TEST_CALLS_FILE"
if [ "${REIFY_TEST_DF_FAIL:-}" = "1" ]; then
    echo "df: SIMULATED failure (REIFY_TEST_DF_FAIL=1)" >&2
    exit 1
fi
n=$(grep -c '^df ' "$REIFY_TEST_CALLS_FILE")
total=$(wc -l < "$REIFY_TEST_DF_SEQ_FILE")
[ "$n" -le "$total" ] || n=$total
echo "Avail"
sed -n "${n}p" "$REIFY_TEST_DF_SEQ_FILE"
"""

GIB = 1024 ** 3


def make_unit(profile, pkg, hash16, last_use, deps_names, size=None):
    """One cargo unit: <profile>/.fingerprint/<pkg>-<hash16>/lib-<pkg> last
    read and written at `last_use`, plus each named file under <profile>/deps,
    each exactly `size` bytes when given. Returns the deps paths."""
    return make_unit_files(profile, pkg, hash16, {f"lib-{pkg}": (last_use, last_use)},
                           deps_names, last_use, size=size)


def fingerprint_names(pkg):
    """cargo's real file names in a lib unit's .fingerprint dir: the hash file
    cargo reads on every freshness check, its JSON record, its dep-info and the
    build's start stamp."""
    return {"hash": f"lib-{pkg}", "json": f"lib-{pkg}.json", "dep": f"dep-lib-{pkg}",
            "invoked": "invoked.timestamp"}


def make_unit_files(profile, pkg, hash16, files, deps_names, deps_time, size=None):
    """One cargo unit whose .fingerprint/<pkg>-<hash16>/ holds each file of
    `files`, a map of file name -> (atime, mtime), plus each named file under
    <profile>/deps at `deps_time`, each exactly `size` bytes when given. Every
    fingerprint time is applied LAST (FIXTURE TIMES), so this is the one
    builder that encodes that ordering. Returns the deps paths."""
    deps = profile / "deps"
    deps.mkdir(parents=True, exist_ok=True)
    paths = []
    for name in deps_names:
        path = deps / name
        path.write_text(f"deps {name}\n" if size is None else "x" * size)
        os.utime(path, (deps_time, deps_time))
        paths.append(path)
    unit_dir = profile / ".fingerprint" / f"{pkg}-{hash16}"
    unit_dir.mkdir(parents=True, exist_ok=True)
    for name in files:
        (unit_dir / name).write_text(f"{name} of {pkg}-{hash16}\n")
    for name, (atime, mtime) in files.items():
        os.utime(unit_dir / name, (atime, mtime))
    return paths


def make_anchor(profile, anchor=ANCHOR):
    """The unit consulted at the profile's anchor (FIXTURE RULE)."""
    return make_unit(profile, "anchor", "00000000000000a1", anchor,
                     ["libanchor-00000000000000a1.rlib"])


def make_sized_unit(profile, pkg, hash16, last_use, count, size):
    """A unit whose first `count` deps files of (.rlib, .rmeta, .d) each hold
    exactly `size` bytes. Returns the deps paths."""
    names = [f"lib{pkg}-{hash16}.rlib", f"lib{pkg}-{hash16}.rmeta", f"{pkg}-{hash16}.d"]
    return make_unit(profile, pkg, hash16, last_use, names[:count], size=size)


def make_core(profile):
    """The core shape: one stem with a live variant (anchor - 1d) and a
    superseded one (anchor - 5d), each extensionless + .d, plus a hashed deps
    file whose hash has no fingerprint dir at all."""
    anchor = make_anchor(profile)
    live = make_unit(profile, "widget", "1111111111111111", ANCHOR - 1 * DAY,
                     ["widget-1111111111111111", "widget-1111111111111111.d"])
    superseded = make_unit(profile, "widget", "2222222222222222", ANCHOR - 5 * DAY,
                           ["widget-2222222222222222", "widget-2222222222222222.d"])
    orphan = profile / "deps" / "liborphan-3333333333333333.rlib"
    orphan.write_text("no fingerprint dir for this hash\n")
    os.utime(orphan, (ANCHOR - 30 * DAY, ANCHOR - 30 * DAY))
    return {"kept": anchor + live + [orphan], "superseded": superseded}


def record_file(profile, pkg, hash16):
    """The fingerprint file make_unit writes for <pkg>-<hash16>."""
    return profile / ".fingerprint" / f"{pkg}-{hash16}" / f"lib-{pkg}"


def make_shard(profile, unit_stem, cgu_token, when, cgu_index=0):
    """One split-debuginfo shard of `unit_stem`, at depth 1 of deps/ in the
    shape split-debuginfo = "unpacked" writes:
    <unit_stem>.<crate>.<cgu_token>-cgu.<cgu_index>.rcgu.dwo. Returns the path."""
    crate = unit_stem.rsplit("-", 1)[0]
    deps = profile / "deps"
    deps.mkdir(parents=True, exist_ok=True)
    path = deps / f"{unit_stem}.{crate}.{cgu_token}-cgu.{cgu_index}.rcgu.dwo"
    path.write_text(f"shard of {unit_stem}\n")
    os.utime(path, (when, when))
    return path


def make_build_script_unit(profile, pkg, hash16, last_use):
    """A build-script run unit: its record
    .fingerprint/<pkg>-<hash16>/run-build-script-build-script-build at
    `last_use` and its output build/<pkg>-<hash16>/out/generated.rs, and NO
    deps file. Returns [record, output]."""
    output = profile / "build" / f"{pkg}-{hash16}" / "out" / "generated.rs"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("// generated by a build script\n")
    os.utime(output, (last_use, last_use))
    record = profile / ".fingerprint" / f"{pkg}-{hash16}" / "run-build-script-build-script-build"
    record.parent.mkdir(parents=True, exist_ok=True)
    record.write_text(f"fingerprint {pkg}-{hash16}\n")
    os.utime(record, (last_use, last_use))
    return [record, output]


DEAD_HASH = "dddd000000009614"
LIVE_HASH = "1111000000009614"
GUARDED_HASH = "6a00000000009614"
NODEPS_HASH = "0d00000000009614"


def make_record_shapes(profile):
    """Every shape --prune-dead-unit-records must tell apart, in one profile:
    the anchor; a live unit (ANCHOR - 1d); and, dead at ANCHOR - 37d, a
    compile unit `gone`, a build-script unit, a unit `guarded` that also has a
    build/ dir, and a record `nodeps` with no deps file. Shards set the cgu
    token trap both ways: gone's carry the LIVE hash as their cgu token, the
    live unit's carries the DEAD one. Returns path lists keyed by fate."""
    dead_at, live_at = ANCHOR - 37 * DAY, ANCHOR - 1 * DAY
    gone, kept = f"gone-{DEAD_HASH}", f"kept-{LIVE_HASH}"
    guarded, nodeps = f"guarded-{GUARDED_HASH}", f"nodeps-{NODEPS_HASH}"

    anchor = make_anchor(profile)
    live = make_unit(profile, "kept", LIVE_HASH, live_at, [f"libkept-{LIVE_HASH}.rlib"])
    live_shard = make_shard(profile, kept, DEAD_HASH, live_at)

    gone_deps = make_unit(profile, "gone", DEAD_HASH, dead_at,
                          [f"libgone-{DEAD_HASH}.rlib", f"{gone}.d"])
    gone_shards = [make_shard(profile, gone, LIVE_HASH, dead_at, cgu_index=i) for i in (0, 1)]

    build_script = make_build_script_unit(profile, "bscript", "b500000000009614", dead_at)

    guarded_output = profile / "build" / guarded / "output"
    guarded_output.parent.mkdir(parents=True, exist_ok=True)
    guarded_output.write_text("build-script output keyed on guarded's hash\n")
    guarded_deps = make_unit(profile, "guarded", GUARDED_HASH, dead_at,
                             [f"libguarded-{GUARDED_HASH}.rlib"])
    guarded_shard = make_shard(profile, guarded, "0123456789abcdef", dead_at)

    make_unit(profile, "nodeps", NODEPS_HASH, dead_at, [])
    nodeps_shard = make_shard(profile, nodeps, "fedcba9876543210", dead_at)

    orphan_shard = make_shard(profile, "orphan-0e00000000009614", DEAD_HASH, dead_at)
    nested_shard = profile / "deps" / "nested" / f"{gone}.gone.{LIVE_HASH}-cgu.0.rcgu.dwo"
    nested_shard.parent.mkdir(parents=True, exist_ok=True)
    nested_shard.write_text("below deps/ depth 1\n")
    os.utime(nested_shard, (dead_at, dead_at))

    return {
        "live": anchor + live + [record_file(profile, "anchor", "00000000000000a1"),
                                 record_file(profile, "kept", LIVE_HASH)],
        "live_shard": [live_shard],
        "gone_deps": gone_deps,
        "gone_shards": gone_shards,
        "gone_record_dir": [profile / ".fingerprint" / gone],
        "gone_record_file": [record_file(profile, "gone", DEAD_HASH)],
        "build_script": build_script,
        "guarded_deps": guarded_deps,
        "guarded_kept": [record_file(profile, "guarded", GUARDED_HASH), guarded_shard,
                         guarded_output],
        "nodeps_kept": [record_file(profile, "nodeps", NODEPS_HASH), nodeps_shard],
        "stray_shards": [orphan_shard, nested_shard],
    }


class PruneHarness(unittest.TestCase):
    """A temp target dir with debug/ and release/ slots, a stub bin first on
    PATH and an empty TMPDIR the script's summary file must not outlive."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-prune-unconsulted-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.stub_dir = self.tmp / "stub-bin"
        self.stub_dir.mkdir()
        self.write_stub("findmnt", STUB_FINDMNT)
        self.write_stub("df", STUB_DF)
        self.calls_file = self.tmp / "calls.log"
        self.calls_file.touch()
        self.scratch_tmp = self.tmp / "scratch-tmp"
        self.scratch_tmp.mkdir()
        self.target = self.tmp / "target"
        self.debug = self.target / "debug"
        self.release = self.target / "release"

    def write_stub(self, name, body):
        write_executable(self.stub_dir / name, body)

    def run_prune(self, *args, script=SCRIPT, env=None):
        run_env = env_without("REIFY_TEST_", "GIT_")
        run_env["PATH"] = f"{self.stub_dir}{os.pathsep}{run_env.get('PATH', '')}"
        run_env["REIFY_TEST_CALLS_FILE"] = str(self.calls_file)
        run_env["TMPDIR"] = str(self.scratch_tmp)
        run_env.update(env or {})
        return subprocess.run(["bash", str(script), *map(str, args)],
                              capture_output=True, text=True, env=run_env, check=False)

    def tree(self):
        if not self.target.exists():
            return []
        return sorted(str(p.relative_to(self.target))
                      for p in self.target.rglob("*") if p.is_file())

    def findmnt_calls(self):
        return self.calls_of("findmnt")

    def calls_of(self, tool):
        return [line for line in self.calls_file.read_text().splitlines()
                if line.startswith(f"{tool} ")]

    def assertPresent(self, paths):
        missing = [str(p) for p in paths if not p.is_file()]
        self.assertEqual(missing, [], "files that should have survived are gone")

    def assertAbsent(self, paths):
        present = [str(p) for p in paths if p.exists()]
        self.assertEqual(present, [], "files that should have been pruned remain")

    def assertProbed(self, probe):
        pattern = re.compile(rf"^findmnt( .*)? -T {re.escape(str(probe))}( |$)")
        self.assertTrue(any(pattern.search(c) for c in self.findmnt_calls()),
                        f"no `findmnt -T {probe}` in {self.findmnt_calls()}")

    def assertNotProbed(self, probe):
        pattern = re.compile(rf" -T {re.escape(str(probe))}( |$)")
        self.assertFalse(any(pattern.search(c) for c in self.findmnt_calls()),
                         f"findmnt was asked about {probe}: {self.findmnt_calls()}")

    def assertPruneLine(self, stderr, profile, files, victim_bytes=None, records=None, dwo=None):
        bytes_re = r"\d+" if victim_bytes is None else str(victim_bytes)
        pattern = (rf"prune deps={re.escape(str(profile / 'deps'))} "
                   rf"files={files} victim_bytes={bytes_re}")
        if records is not None or dwo is not None:
            records_re = r"\d+" if records is None else str(records)
            dwo_re = r"\d+" if dwo is None else str(dwo)
            pattern += rf" records={records_re} dwo={dwo_re}"
        self.assertRegex(stderr, re.compile(pattern + "( |$)", re.M))


class CorePredicate(PruneHarness):
    def test_superseded_variant_is_pruned_in_every_profile_and_nothing_else(self):
        debug = make_core(self.debug)
        release = make_core(self.release)
        victim_bytes = sum(p.stat().st_size for p in debug["superseded"])

        result = self.run_prune("--window-days", 3, self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(debug["superseded"] + release["superseded"])
        self.assertPresent(debug["kept"] + release["kept"])
        self.assertEqual(result.stdout, "")
        self.assertPruneLine(result.stderr, self.debug, 2, victim_bytes)
        self.assertPruneLine(result.stderr, self.release, 2, victim_bytes)
        self.assertEqual(list(self.scratch_tmp.iterdir()), [],
                         "the summary temp file outlived the run")

    def test_fingerprint_dirs_are_never_pruned(self):
        make_core(self.debug)
        fingerprints = sorted(p for p in (self.debug / ".fingerprint").rglob("*") if p.is_file())

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(fingerprints)

    def test_window_edge_keeps_units_inside_it_and_prunes_units_outside_it(self):
        make_anchor(self.debug)
        inside = make_unit(self.debug, "inside", "4444444444444444", ANCHOR - 2 * DAY,
                           ["libinside-4444444444444444.rlib"])
        outside = make_unit(self.debug, "outside", "5555555555555555", ANCHOR - 4 * DAY,
                            ["liboutside-5555555555555555.rlib"])

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(inside)
        self.assertAbsent(outside)

    def test_each_profile_is_anchored_on_its_own_newest_consult(self):
        make_core(self.debug)
        release_anchor = ANCHOR - 20 * DAY
        anchor = make_anchor(self.release, release_anchor)
        live = make_unit(self.release, "rel", "6666666666666666", release_anchor - 1 * DAY,
                         ["librel-6666666666666666.rlib"])
        dead = make_unit(self.release, "rel", "7777777777777777", release_anchor - 5 * DAY,
                         ["librel-7777777777777777.rlib"])

        result = self.run_prune("--window-days", 3, self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(anchor + live)
        self.assertAbsent(dead)


class ConsultWitness(PruneHarness):
    """Which fingerprint-file times count as a consult: every file's mtime,
    but the atime of cargo's hash file only (no '.' in its name, no 'dep-'
    prefix). refresh's evict-dirty step reads every *.json and
    relocate-depinfo-paths.py every dep-*, so their atime is no consult."""

    OLD = ANCHOR - 5 * DAY
    RECENT = ANCHOR - 1 * DAY

    def make_witness_unit(self, hash16, overrides):
        """A unit `wit` whose four fingerprint files are all at OLD, except the
        (atime, mtime) pairs `overrides` gives by fingerprint_names key.
        Returns its deps paths."""
        names = fingerprint_names("wit")
        times = {key: (self.OLD, self.OLD) for key in names}
        times.update(overrides)
        return make_unit_files(self.debug, "wit", hash16,
                               {names[key]: when for key, when in times.items()},
                               [f"libwit-{hash16}.rlib", f"wit-{hash16}.d"], self.OLD)

    def test_a_recent_read_of_only_the_json_and_dep_info_does_not_keep_the_unit(self):
        anchor = make_anchor(self.debug)
        unit = self.make_witness_unit("a000000000009520", {
            "json": (self.RECENT, self.OLD),
            "dep": (self.RECENT, self.OLD),
        })

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(unit)
        self.assertPresent(anchor)

    def test_a_recent_read_of_the_hash_file_keeps_the_unit(self):
        anchor = make_anchor(self.debug)
        unit = self.make_witness_unit("b000000000009520", {"hash": (self.RECENT, self.OLD)})

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(unit + anchor)

    def test_a_recent_write_of_any_fingerprint_file_keeps_the_unit(self):
        for key in ("invoked", "json", "dep"):
            with self.subTest(key):
                shutil.rmtree(self.target, ignore_errors=True)
                anchor = make_anchor(self.debug)
                unit = self.make_witness_unit("c000000000009520", {key: (self.OLD, self.RECENT)})

                result = self.run_prune("--window-days", 3, self.debug)

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertPresent(unit + anchor)

    def test_a_json_read_newer_than_every_consult_does_not_move_the_anchor(self):
        anchor = make_anchor(self.debug)
        live = make_unit(self.debug, "live", "d000000000009520", ANCHOR - 2 * DAY,
                         ["liblive-d000000000009520.rlib"])
        names = fingerprint_names("third")
        third = make_unit_files(self.debug, "third", "e000000000009520", {
            names["hash"]: (self.RECENT, self.RECENT),
            names["json"]: (ANCHOR + 20 * DAY, self.RECENT),
        }, ["libthird-e000000000009520.rlib"], self.RECENT)

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(live + anchor + third)


def lane_target(tmp, lane):
    """An evidence target laid out like a lane's: <tmp>/<lane>/target."""
    return tmp / lane / "target"


def make_evidence(target, profile, pkg, hash16, last_use):
    """A consult of <pkg>-<hash16> recorded in an evidence target's
    <profile>/.fingerprint, with an empty deps/."""
    make_unit(target / profile, pkg, hash16, last_use, [])


def unreadable(test, path):
    """chmod 000 `path` for the rest of the test (restored by addCleanup), or
    skip the test when that does not stop a read (running as root)."""
    path.chmod(0)
    test.addCleanup(path.chmod, 0o755)
    if os.access(path, os.R_OK | os.X_OK):
        test.skipTest(f"chmod 000 does not deny reads of {path} here (root?)")


class ConsultEvidence(PruneHarness):
    """--evidence-target TARGET_DIR...: another target's consults of the same
    hash, read from <TARGET_DIR>/<basename PROFILE_DIR>/.fingerprint, extend a
    unit's last_use. Evidence never moves the anchor, never makes a deps file a
    candidate, and an unreadable target loses only its own evidence."""

    def evidence_args(self, *targets):
        return [arg for target in targets for arg in ("--evidence-target", target)]

    def run_evidence(self, *targets, profiles=None):
        return self.run_prune("--window-days", 3, *self.evidence_args(*targets),
                              *(profiles or [self.debug]))

    def test_a_unit_an_evidence_target_consulted_inside_the_window_is_kept(self):
        anchor = make_anchor(self.debug)
        kept = make_unit(self.debug, "evid", "a100000000009520", ANCHOR - 5 * DAY,
                         ["libevid-a100000000009520.rlib"])
        control = make_unit(self.debug, "ctl", "a200000000009520", ANCHOR - 5 * DAY,
                            ["libctl-a200000000009520.rlib"])
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "evid", "a100000000009520", ANCHOR - 1 * DAY)

        result = self.run_evidence(lane)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(kept + anchor)
        self.assertAbsent(control)

    def test_evidence_is_read_from_the_same_named_profile(self):
        hash16 = "b100000000009520"
        for consulted, other in (("release", "debug"), ("debug", "release")):
            with self.subTest(consulted=consulted):
                shutil.rmtree(self.target, ignore_errors=True)
                shutil.rmtree(self.tmp / "lane-a", ignore_errors=True)
                units = {}
                for name in ("debug", "release"):
                    profile = self.target / name
                    make_anchor(profile)
                    units[name] = make_unit(profile, "both", hash16, ANCHOR - 5 * DAY,
                                            [f"libboth-{hash16}.rlib"])
                lane = lane_target(self.tmp, "lane-a")
                make_evidence(lane, consulted, "both", hash16, ANCHOR - 1 * DAY)

                result = self.run_evidence(lane, profiles=[self.debug, self.release])

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertPresent(units[consulted])
                self.assertAbsent(units[other])

    def test_evidence_never_moves_the_anchor(self):
        anchor = make_anchor(self.debug)
        live = make_unit(self.debug, "live", "c100000000009520", ANCHOR - 2 * DAY,
                         ["liblive-c100000000009520.rlib"])
        other = make_unit(self.debug, "other", "c200000000009520", ANCHOR - 1 * DAY,
                          ["libother-c200000000009520.rlib"])
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "other", "c200000000009520", ANCHOR + 20 * DAY)
        make_evidence(lane, "debug", "stranger", "c300000000009520", ANCHOR + 20 * DAY)

        result = self.run_evidence(lane)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(live + other + anchor)

    def make_witness_evidence(self, hash16, recent_keys):
        """A primary unit `wit` last used at ANCHOR-5d, and lane-a's record of
        the same hash whose hash, JSON and dep-info files are all written at
        ANCHOR-5d and read then too, except that each fingerprint_names key in
        `recent_keys` was read at ANCHOR-1d. Returns the primary deps paths."""
        old, recent = ANCHOR - 5 * DAY, ANCHOR - 1 * DAY
        unit = make_unit(self.debug, "wit", hash16, old, [f"libwit-{hash16}.rlib"])
        names = fingerprint_names("wit")
        make_unit_files(lane_target(self.tmp, "lane-a") / "debug", "wit", hash16, {
            names[key]: (recent if key in recent_keys else old, old)
            for key in ("hash", "json", "dep")
        }, [], old)
        return unit

    def test_a_recent_read_of_only_the_evidence_json_and_dep_info_is_no_consult(self):
        # Every seeded lane inherits its gen's *.json atimes from refresh Step 3c
        # and relocate-depinfo-paths.py reads every lane dep-*: were their atime
        # evidence, every unit would be kept forever.
        anchor = make_anchor(self.debug)
        unit = self.make_witness_evidence("a400000000009520", ("json", "dep"))

        result = self.run_evidence(lane_target(self.tmp, "lane-a"))

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(unit)
        self.assertPresent(anchor)

    def test_a_recent_read_of_only_the_evidence_hash_file_is_a_consult(self):
        anchor = make_anchor(self.debug)
        unit = self.make_witness_evidence("a500000000009520", ("hash",))

        result = self.run_evidence(lane_target(self.tmp, "lane-a"))

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(unit + anchor)

    def test_an_older_evidence_consult_never_shortens_last_use(self):
        anchor = make_anchor(self.debug)
        live = make_unit(self.debug, "live", "d100000000009520", ANCHOR - 1 * DAY,
                         ["liblive-d100000000009520.rlib"])
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "live", "d100000000009520", ANCHOR - 30 * DAY)

        result = self.run_evidence(lane)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(live + anchor)

    def test_evidence_never_makes_a_file_a_candidate(self):
        anchor = make_anchor(self.debug)
        orphan = self.debug / "deps" / "liborphan-e100000000009520.rlib"
        orphan.write_text("no fingerprint dir for this hash in the pruned profile\n")
        os.utime(orphan, (ANCHOR - 30 * DAY, ANCHOR - 30 * DAY))
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "orphan", "e100000000009520", ANCHOR - 30 * DAY)

        result = self.run_evidence(lane)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent([orphan] + anchor)

    def test_an_absent_or_unreadable_evidence_target_loses_only_its_own_evidence(self):
        anchor = make_anchor(self.debug)
        control = make_unit(self.debug, "ctl", "f100000000009520", ANCHOR - 5 * DAY,
                            ["libctl-f100000000009520.rlib"])
        kept = make_unit(self.debug, "kept", "f200000000009520", ANCHOR - 5 * DAY,
                         ["libkept-f200000000009520.rlib"])
        absent = lane_target(self.tmp, "lane-gone")
        locked = lane_target(self.tmp, "lane-locked")
        make_evidence(locked, "debug", "ctl", "f100000000009520", ANCHOR - 1 * DAY)
        readable = lane_target(self.tmp, "lane-ok")
        make_evidence(readable, "debug", "kept", "f200000000009520", ANCHOR - 1 * DAY)
        unreadable(self, locked / "debug" / ".fingerprint")

        result = self.run_evidence(absent, locked, readable)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(control)
        self.assertPresent(kept + anchor)

    def test_reading_evidence_never_moves_its_atimes(self):
        probe = self.tmp / "atime-probe"
        probe.write_text("does a read move atime on this mount?\n")
        os.utime(probe, (ANCHOR, ANCHOR))
        probe_atime = probe.stat().st_atime_ns
        probe.read_text()
        if probe.stat().st_atime_ns == probe_atime:
            self.skipTest("a read does not move atime on this mount (noatime?)")

        anchor = make_anchor(self.debug)
        live = make_unit(self.debug, "live", "a300000000009520", ANCHOR - 5 * DAY,
                         ["liblive-a300000000009520.rlib"])
        lane = lane_target(self.tmp, "lane-a")
        names = fingerprint_names("live")
        make_unit_files(lane / "debug", "live", "a300000000009520", {
            names["hash"]: (ANCHOR - 1 * DAY, ANCHOR - 3 * DAY),
            names["json"]: (ANCHOR - 2 * DAY, ANCHOR - 3 * DAY),
            names["dep"]: (ANCHOR - 2 * DAY, ANCHOR - 3 * DAY),
            names["invoked"]: (ANCHOR - 3 * DAY, ANCHOR - 3 * DAY),
        }, [], ANCHOR - 3 * DAY)
        evidence_files = sorted(p for p in (lane / "debug" / ".fingerprint").rglob("*")
                                if p.is_file())
        before = {p: (p.stat().st_atime_ns, p.stat().st_mtime_ns) for p in evidence_files}

        result = self.run_evidence(lane)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(live + anchor)
        after = {p: (p.stat().st_atime_ns, p.stat().st_mtime_ns) for p in evidence_files}
        self.assertEqual(after, before, "reading the evidence moved its times")

    def evidence_lines(self, stderr):
        return re.findall(r"^.*\bevidence deps=\S+ .*$", stderr, re.M)

    def test_the_evidence_line_reports_targets_and_failures(self):
        for name in ("debug", "release"):
            make_anchor(self.target / name)
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "anchor", "00000000000000a1", ANCHOR)
        make_evidence(lane, "release", "anchor", "00000000000000a1", ANCHOR)
        absent = lane_target(self.tmp, "lane-gone")
        locked = lane_target(self.tmp, "lane-locked")
        make_evidence(locked, "debug", "anchor", "00000000000000a1", ANCHOR)
        unreadable(self, locked / "debug" / ".fingerprint")

        result = self.run_evidence(lane, absent, locked, profiles=[self.debug, self.release])

        self.assertEqual(result.returncode, 0, result.stderr)
        for profile, records, failed in ((self.debug, 2, 1), (self.release, 1, 0)):
            deps = re.escape(str(profile / "deps"))
            self.assertRegex(result.stderr, re.compile(
                rf"evidence deps={deps} targets=3 with_records={records} failed={failed}"
                r" elapsed_s=\d+$",
                re.M))
        self.assertEqual(len(self.evidence_lines(result.stderr)), 2, result.stderr)

    def test_no_evidence_line_without_an_evidence_target(self):
        make_core(self.debug)

        result = self.run_evidence()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.evidence_lines(result.stderr), [])


# An rm that fails, deleting nothing, on any call carrying an argument equal to
# $REIFY_TEST_RM_FAIL_ON, and is the real rm otherwise.
STUB_FAILING_RM = """#!/usr/bin/env bash
echo "rm $*" >> "$REIFY_TEST_CALLS_FILE"
if [ -n "${{REIFY_TEST_RM_FAIL_ON:-}}" ]; then
    for a in "$@"; do
        if [ "$a" = "$REIFY_TEST_RM_FAIL_ON" ]; then
            echo "rm: SIMULATED failure on $a (REIFY_TEST_RM_FAIL_ON)" >&2
            exit 1
        fi
    done
fi
exec {real_rm} "$@"
"""


class DeadUnitRecords(PruneHarness):
    """--prune-dead-unit-records: a hash with a deps file pruned in this pass
    and no build/ dir also loses its .fingerprint dir and its depth-1 .dwo
    shards, keyed on the shard name cut at its FIRST dot."""

    def run_records(self, *profiles, script=SCRIPT, env=None):
        return self.run_prune("--window-days", 3, "--prune-dead-unit-records", *profiles,
                              script=script, env=env)

    def all_paths(self):
        return {p.relative_to(self.target) for p in self.target.rglob("*")}

    def test_a_dead_compile_unit_loses_its_deps_shards_and_fingerprint_dir(self):
        shapes = make_record_shapes(self.debug)
        victim_bytes = sum(p.stat().st_size
                           for p in shapes["gone_deps"] + shapes["guarded_deps"])

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(shapes["gone_deps"] + shapes["gone_shards"] + shapes["gone_record_dir"])
        self.assertPresent(shapes["live"] + shapes["live_shard"])
        self.assertEqual(result.stdout, "")
        self.assertPruneLine(result.stderr, self.debug, 3, victim_bytes, records=1, dwo=2)
        self.assertEqual(list(self.scratch_tmp.iterdir()), [],
                         "the prune's work dir outlived the run")

    def test_a_dead_build_script_unit_keeps_its_record_and_build_outputs(self):
        shapes = make_record_shapes(self.debug)

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(shapes["build_script"])
        self.assertAbsent(shapes["gone_record_dir"])

    def test_a_dead_unit_with_a_build_dir_keeps_its_record_and_shards(self):
        shapes = make_record_shapes(self.debug)

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(shapes["guarded_deps"])
        self.assertPresent(shapes["guarded_kept"])

    def test_a_dead_unit_with_no_deps_pruned_this_pass_keeps_its_record(self):
        shapes = make_record_shapes(self.debug)

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(shapes["nodeps_kept"])

    def test_a_dead_looking_cgu_token_under_a_live_hash_survives(self):
        shapes = make_record_shapes(self.debug)

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(shapes["live_shard"])
        self.assertAbsent(shapes["gone_shards"])

    def test_shards_without_a_record_victim_or_below_depth_1_survive(self):
        shapes = make_record_shapes(self.debug)

        result = self.run_records(self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(shapes["stray_shards"])

    def test_an_evidence_kept_unit_keeps_its_record(self):
        shapes = make_record_shapes(self.debug)
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "gone", DEAD_HASH, ANCHOR - 1 * DAY)

        result = self.run_prune("--window-days", 3, "--prune-dead-unit-records",
                                "--evidence-target", lane, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent(shapes["gone_deps"] + shapes["gone_shards"]
                           + shapes["gone_record_file"])
        self.assertAbsent(shapes["guarded_deps"])

    def test_records_are_pruned_in_every_profile_given(self):
        debug = make_record_shapes(self.debug)
        release = make_record_shapes(self.release)

        result = self.run_records(self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        for shapes in (debug, release):
            self.assertAbsent(shapes["gone_deps"] + shapes["gone_shards"]
                              + shapes["gone_record_dir"])
            self.assertPresent(shapes["live"] + shapes["live_shard"])
        self.assertPruneLine(result.stderr, self.debug, 3, records=1, dwo=2)
        self.assertPruneLine(result.stderr, self.release, 3, records=1, dwo=2)

    def test_without_the_flag_exactly_todays_set_is_deleted(self):
        shapes = make_record_shapes(self.debug)
        deps_victims = shapes["gone_deps"] + shapes["guarded_deps"]
        victim_bytes = sum(p.stat().st_size for p in deps_victims)
        before = self.all_paths()

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(before - self.all_paths(),
                         {p.relative_to(self.target) for p in deps_victims})
        self.assertPruneLine(result.stderr, self.debug, 3, victim_bytes, records=0, dwo=0)

    def test_a_failed_unlink_leaves_the_fingerprint(self):
        self.write_stub("rm", STUB_FAILING_RM.format(real_rm=shutil.which("rm")))
        deps, fingerprint = self.debug / "deps", self.debug / ".fingerprint"
        # (failing kind, the stage's noun and dir, kinds an earlier stage removed,
        # kinds no stage reached)
        stages = (
            ("gone_deps", "deps files", deps, [], ["gone_shards"]),
            ("gone_shards", ".dwo shards", deps, ["gone_deps"], []),
            ("gone_record_dir", "fingerprint records", fingerprint,
             ["gone_deps", "gone_shards"], []),
        )
        for failing_kind, what, stage_dir, removed, untouched in stages:
            with self.subTest(what):
                shutil.rmtree(self.target, ignore_errors=True)
                shapes = make_record_shapes(self.debug)
                fail_on = shapes[failing_kind][0].name

                result = self.run_records(self.debug, env={"REIFY_TEST_RM_FAIL_ON": fail_on})

                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertPresent(shapes["gone_record_file"])
                for kind in removed:
                    self.assertAbsent(shapes[kind])
                for kind in untouched:
                    self.assertPresent(shapes[kind])
                self.assertRegex(result.stderr, re.compile(
                    rf"^\[error\] removing the {re.escape(what)} in "
                    rf"{re.escape(str(stage_dir))} failed", re.M))
                self.assertEqual(list(self.scratch_tmp.iterdir()), [],
                                 "the prune's work dir outlived the failed run")


class AtimeGuard(PruneHarness):
    def test_a_mount_without_atime_evidence_skips_the_trim(self):
        for label, env in (("noatime", {"REIFY_TEST_FINDMNT_OPTIONS": "rw,noatime"}),
                           ("findmnt fails", {"REIFY_TEST_FINDMNT_FAIL": "1"}),
                           ("empty option list", {"REIFY_TEST_FINDMNT_OPTIONS": ""})):
            with self.subTest(label):
                shutil.rmtree(self.target, ignore_errors=True)
                make_core(self.debug)
                before = self.tree()

                result = self.run_prune("--window-days", 3, self.debug, env=env)

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(self.tree(), before)
                self.assertRegex(result.stderr, re.compile("skip", re.I))

    def test_nodiratime_is_not_noatime(self):
        core = make_core(self.debug)

        result = self.run_prune("--window-days", 3, self.debug,
                                env={"REIFY_TEST_FINDMNT_OPTIONS": "rw,nodiratime"})

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(core["superseded"])

    def test_the_probe_defaults_to_the_profile_dir(self):
        make_core(self.debug)

        result = self.run_prune("--window-days", 3, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertProbed(self.debug)

    def test_atime_probe_names_the_mount_asked_about(self):
        make_core(self.debug)
        probe = self.tmp / "advancing"
        probe.mkdir()

        result = self.run_prune("--window-days", 3, "--atime-probe", probe, self.debug)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertProbed(probe)
        self.assertNotProbed(self.debug)


class SkippedProfiles(PruneHarness):
    def test_a_profile_without_fingerprints_is_skipped_and_the_others_still_pruned(self):
        debug = make_core(self.debug)
        (self.release / "deps").mkdir(parents=True)
        stray = self.release / "deps" / "libdead-abababababababab.rlib"
        stray.write_text("dead-looking\n")
        os.utime(stray, (ANCHOR - 300 * DAY, ANCHOR - 300 * DAY))

        result = self.run_prune("--window-days", 3, self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertPresent([stray])
        self.assertAbsent(debug["superseded"])
        self.assertNotProbed(self.release)
        self.assertRegex(result.stderr, re.compile("skip", re.I))

    def test_a_profile_without_deps_is_skipped(self):
        debug = make_core(self.debug)
        (self.release / ".fingerprint").mkdir(parents=True)

        result = self.run_prune("--window-days", 3, self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(debug["superseded"])
        self.assertNotProbed(self.release)

    def test_an_absent_profile_dir_is_skipped_and_the_others_still_pruned(self):
        debug = make_core(self.debug)

        result = self.run_prune("--window-days", 3, self.debug, self.release)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(self.release.exists())
        self.assertAbsent(debug["superseded"])
        self.assertRegex(result.stderr, re.compile("skip", re.I))


class Usage(PruneHarness):
    def test_usage_errors_exit_2_before_touching_the_tree(self):
        cases = (
            ("no --window-days", [self.debug]),
            ("non-integer window", ["--window-days", "abc", self.debug]),
            ("fractional window", ["--window-days", "1.5", self.debug]),
            ("zero window", ["--window-days", 0, self.debug]),
            ("negative window", ["--window-days", "-1", self.debug]),
            ("empty window", ["--window-days", "", self.debug]),
            ("--window-days without a value", ["--window-days"]),
            ("no PROFILE_DIR", ["--window-days", 3]),
            ("unknown flag", ["--window-days", 3, "--bogus", self.debug]),
            ("--evidence-target without a value", ["--window-days", 3, self.debug,
                                                   "--evidence-target"]),
            ("empty --evidence-target", ["--window-days", 3, "--evidence-target", "",
                                         self.debug]),
        )
        make_core(self.debug)
        before = self.tree()
        for label, args in cases:
            with self.subTest(label):
                result = self.run_prune(*args)

                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertEqual(self.tree(), before)
                self.assertEqual(self.findmnt_calls(), [])


class LaneLocks(PruneHarness):
    """--lock FILE...: dark_factory's lane lock and compat co-lock. A held lock
    is a normal contention and exits 0 having read nothing; a lock that cannot
    be opened is a misconfiguration and fails closed."""

    def setUp(self):
        super().setUp()
        self.worktree_base = self.tmp / "worktrees"
        self.worktree_base.mkdir()
        self.lane_lock = self.worktree_base / "_merge-verify.lock"
        self.compat_lock = self.worktree_base / ".merge_verify.lock"
        self.debug_core = make_core(self.debug)
        self.release_core = make_core(self.release)

    def hold(self, lock):
        """Take LOCK_EX on `lock` for the rest of the test, as dark_factory does."""
        fd = os.open(str(lock), os.O_RDWR | os.O_CREAT, 0o644)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def run_locked(self, *locks):
        lock_args = [arg for lock in locks for arg in ("--lock", lock)]
        return self.run_prune("--window-days", 3, *lock_args, self.debug, self.release)

    def assertHeldLockSkips(self, held):
        self.hold(held)
        before = self.tree()

        result = self.run_locked(self.lane_lock, self.compat_lock)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.tree(), before)
        self.assertIn(str(held), result.stderr)
        self.assertEqual(self.findmnt_calls(), [], "the tree was read under a held lock")

    def test_a_held_lane_lock_exits_0_having_read_and_deleted_nothing(self):
        self.assertHeldLockSkips(self.lane_lock)

    def test_a_held_compat_co_lock_exits_0_having_read_and_deleted_nothing(self):
        self.assertHeldLockSkips(self.compat_lock)

    def test_free_locks_let_the_trim_run_and_absent_lock_files_are_created(self):
        result = self.run_locked(self.lane_lock, self.compat_lock)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(self.debug_core["superseded"] + self.release_core["superseded"])
        self.assertPresent(self.debug_core["kept"] + self.release_core["kept"])
        self.assertTrue(self.lane_lock.is_file())
        self.assertTrue(self.compat_lock.is_file())

    def test_an_unopenable_lock_fails_closed_naming_it(self):
        unopenable = self.tmp / "no-such-dir" / "_merge-verify.lock"
        before = self.tree()

        result = self.run_locked(unopenable, self.compat_lock)

        self.assertNotEqual(result.returncode, 0)
        self.assertNotEqual(result.returncode, 2, "a lock fault is not a usage error")
        self.assertEqual(self.tree(), before)
        self.assertIn(str(unopenable), result.stderr)
        self.assertEqual(self.findmnt_calls(), [])


# FreeSpaceEviction's debug units: hours before ANCHOR each was last consulted
# -> (deps file count, bytes per file). The 30 h unit is the largest one outside
# a 26 h protect window, so a size-first ranking would take it before the 50 h.
AGED_UNITS = {50: (1, 4000), 40: (3, 1000), 30: (1, 8000), 20: (1, 5000), 10: (1, 6000)}
FLOOR_GIB = 50
PROTECT_HOURS = 26


def aged_hash(hours):
    return f"e{hours:015d}"


class FreeSpaceEviction(PruneHarness):
    """--free-floor-gib G --protect-hours H: after the age pass, while the
    filesystem of the FIRST PROFILE_DIR has less than G GiB available, evict
    whole units least recently consulted first, larger first on a tie, until
    the evicted deps bytes cover the deficit. A unit consulted within H hours of
    its own profile's anchor is never evicted. --window-days 3 throughout, so
    the age pass alone deletes nothing from these fixtures."""

    def setUp(self):
        super().setUp()
        self.df_seq = self.tmp / "df-seq"
        self.make_debug_units()

    def make_debug_units(self):
        self.anchor = make_anchor(self.debug)
        self.units = {
            hours: make_sized_unit(self.debug, f"aged{hours}", aged_hash(hours),
                                   ANCHOR - hours * HOUR, count, size)
            for hours, (count, size) in AGED_UNITS.items()
        }

    def unit_bytes(self, *hours):
        return sum(p.stat().st_size for h in hours for p in self.units[h])

    def run_evict(self, *args, df=(), env=None):
        """Run at --window-days 3; successive df calls report the byte values
        in `df`."""
        self.df_seq.write_text("".join(f"{value}\n" for value in df))
        run_env = {"REIFY_TEST_DF_SEQ_FILE": str(self.df_seq), **(env or {})}
        return self.run_prune("--window-days", 3, *args, env=run_env)

    def run_floor(self, *args, df=(), env=None):
        return self.run_evict("--free-floor-gib", FLOOR_GIB, "--protect-hours", PROTECT_HOURS,
                              *args, df=df, env=env)

    @staticmethod
    def short_by(deficit):
        """The free-space reading `deficit` bytes below the floor."""
        return FLOOR_GIB * GIB - deficit

    def assertEvicted(self, gone_hours):
        self.assertAbsent([p for h in gone_hours for p in self.units[h]])
        self.assertPresent([p for h, paths in self.units.items() if h not in gone_hours
                            for p in paths] + self.anchor)

    def eviction_lines(self, stderr):
        return re.findall(r"^.*prune deps=(\S+) .* free_floor_gib=.*$", stderr, re.M)

    def make_release(self):
        """release/, anchored 20 days before debug's anchor: units consulted
        30 h (outside the protect window) and 10 h (inside it) before ITS
        anchor. Against debug's anchor both would be evictable."""
        release_anchor = ANCHOR - 20 * DAY
        anchor = make_anchor(self.release, release_anchor)
        outside = make_sized_unit(self.release, "rel30", "f000000000000030",
                                  release_anchor - 30 * HOUR, 1, 3000)
        inside = make_sized_unit(self.release, "rel10", "f000000000000010",
                                 release_anchor - 10 * HOUR, 1, 3000)
        return anchor, outside, inside

    def test_without_a_floor_only_the_age_pass_runs_and_df_is_never_asked(self):
        result = self.run_evict(self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted(set())
        self.assertEqual(self.calls_of("df"), [])
        self.assertEqual(self.eviction_lines(result.stderr), [])

    def test_far_below_the_floor_every_unit_outside_the_protect_window_is_evicted(self):
        result = self.run_floor(self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40, 30})

    def test_a_deficit_the_least_recently_consulted_unit_covers_evicts_only_it(self):
        result = self.run_floor(self.debug, df=[self.short_by(self.unit_bytes(50))])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50})

    def test_one_byte_more_also_evicts_the_next_least_recently_consulted_unit(self):
        result = self.run_floor(self.debug, df=[self.short_by(self.unit_bytes(50) + 1)])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40})

    def test_on_a_last_use_tie_the_unit_with_more_summed_bytes_goes_first(self):
        # The larger unit by summed bytes has the smaller files and the greater
        # hash, so neither a per-file size nor a hash order picks it.
        shutil.rmtree(self.target)
        anchor = make_anchor(self.debug)
        tie_at = ANCHOR - 40 * HOUR
        larger = make_sized_unit(self.debug, "tiea", "f0000000000000aa", tie_at, 3, 100)
        smaller = make_sized_unit(self.debug, "tieb", "f000000000000011", tie_at, 1, 200)

        result = self.run_floor(self.debug, df=[self.short_by(1)])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertAbsent(larger)
        self.assertPresent(smaller + anchor)

    def test_a_units_deps_files_are_evicted_together(self):
        one_file_of_the_40h_unit = self.units[40][0].stat().st_size
        for label, deficit, gone in (
                ("covered by the 50 h unit", self.unit_bytes(50), {50}),
                ("covered by one more deps file", self.unit_bytes(50) + one_file_of_the_40h_unit,
                 {50, 40})):
            with self.subTest(label):
                shutil.rmtree(self.target)
                self.make_debug_units()

                result = self.run_floor(self.debug, df=[self.short_by(deficit)])

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEvicted(gone)

    def test_at_or_above_the_floor_nothing_is_evicted_and_df_measures_the_first_profile(self):
        make_anchor(self.release)
        for label, free in (("at", FLOOR_GIB * GIB), ("above", (FLOOR_GIB + 1) * GIB)):
            with self.subTest(label):
                self.calls_file.write_text("")

                result = self.run_floor(self.debug, self.release, df=[free])

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEvicted(set())
                self.assertEqual(self.calls_of("df"), [f"df -B1 --output=avail -- {self.debug}"])
                self.assertEqual(self.eviction_lines(result.stderr), [])

    def test_a_failed_df_evicts_nothing(self):
        result = self.run_floor(self.debug, df=[GIB], env={"REIFY_TEST_DF_FAIL": "1"})

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted(set())
        self.assertTrue(self.calls_of("df"), "df was never asked")

    def test_a_later_profile_is_untouched_once_the_floor_is_met(self):
        release_anchor, release_outside, release_inside = self.make_release()

        result = self.run_floor(self.debug, self.release, df=[GIB, 100 * GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40, 30})
        self.assertPresent(release_anchor + release_outside + release_inside)
        self.assertEqual(self.eviction_lines(result.stderr), [str(self.debug / "deps")])

    def test_still_below_the_floor_a_later_profile_is_evicted_against_its_own_anchor(self):
        release_anchor, release_outside, release_inside = self.make_release()

        result = self.run_floor(self.debug, self.release, df=[GIB, GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40, 30})
        self.assertAbsent(release_outside)
        self.assertPresent(release_anchor + release_inside)
        df_calls = self.calls_of("df")
        self.assertEqual(len(df_calls), 2, df_calls)
        for call in df_calls:
            self.assertTrue(call.endswith(f" {self.debug}"), call)
        self.assertEqual(self.eviction_lines(result.stderr),
                         [str(self.debug / "deps"), str(self.release / "deps")])

    def test_with_the_flag_an_evicted_unit_loses_its_record_and_shards(self):
        shard = make_shard(self.debug, f"aged50-{aged_hash(50)}", aged_hash(10),
                           ANCHOR - 50 * HOUR)

        result = self.run_floor("--prune-dead-unit-records", self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40, 30})
        self.assertAbsent([shard] + [self.debug / ".fingerprint" / f"aged{h}-{aged_hash(h)}"
                                     for h in (50, 40, 30)])
        self.assertPresent([record_file(self.debug, f"aged{h}", aged_hash(h)) for h in (20, 10)]
                           + [record_file(self.debug, "anchor", "00000000000000a1")])
        self.assertRegex(result.stderr, re.compile(
            r"prune deps=\S+ files=5 victim_bytes=\d+ records=3 dwo=1 "
            rf"free_floor_gib={FLOOR_GIB} protect_hours={PROTECT_HOURS}$", re.M))

    def test_an_evidence_consult_inside_the_protect_window_protects_the_unit(self):
        lane = lane_target(self.tmp, "lane-a")
        make_evidence(lane, "debug", "aged50", aged_hash(50), ANCHOR - 10 * HOUR)

        result = self.run_floor("--evidence-target", lane, self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({40, 30})

    def test_without_the_flag_an_evicted_unit_keeps_its_record(self):
        result = self.run_floor(self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted({50, 40, 30})
        self.assertPresent([record_file(self.debug, f"aged{h}", aged_hash(h))
                            for h in AGED_UNITS])

    def test_each_pass_writes_its_own_summary_line(self):
        evicted_bytes = self.unit_bytes(50, 40, 30)

        result = self.run_floor(self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        deps = re.escape(str(self.debug / "deps"))
        self.assertRegex(result.stderr, re.compile(
            rf"prune deps={deps} files=0 victim_bytes=0 records=0 dwo=0 window_days=3$", re.M))
        self.assertRegex(result.stderr, re.compile(
            rf"prune deps={deps} files=5 victim_bytes={evicted_bytes} records=0 dwo=0 "
            rf"free_floor_gib={FLOOR_GIB} protect_hours={PROTECT_HOURS}$", re.M))
        self.assertEqual(len(self.eviction_lines(result.stderr)), 1)

    def test_protect_hours_may_equal_the_age_window(self):
        result = self.run_evict("--free-floor-gib", FLOOR_GIB, "--protect-hours", 72,
                                self.debug, df=[GIB])

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEvicted(set())

    def test_eviction_usage_errors_exit_2_before_touching_the_tree(self):
        cases = (
            ("floor without protect", ["--free-floor-gib", 50]),
            ("protect without floor", ["--protect-hours", 26]),
            ("zero floor", ["--free-floor-gib", 0, "--protect-hours", 26]),
            ("non-integer floor", ["--free-floor-gib", "lots", "--protect-hours", 26]),
            ("zero protect", ["--free-floor-gib", 50, "--protect-hours", 0]),
            ("non-integer protect", ["--free-floor-gib", 50, "--protect-hours", "1.5"]),
            ("protect beyond the age window", ["--free-floor-gib", 50, "--protect-hours", 73]),
        )
        before = self.tree()
        for label, floor_args in cases:
            with self.subTest(label):
                result = self.run_evict(*floor_args, self.debug, df=[GIB])

                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertEqual(self.tree(), before)
                self.assertEqual(self.findmnt_calls(), [])
                self.assertEqual(self.calls_of("df"), [])

    def test_the_retired_min_window_days_is_an_unknown_flag(self):
        before = self.tree()

        result = self.run_evict("--free-floor-gib", FLOOR_GIB, "--min-window-days", 2,
                                self.debug, df=[GIB])

        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("Unknown flag: --min-window-days", result.stderr)
        self.assertEqual(self.tree(), before)
        self.assertEqual(self.calls_of("df"), [])


# A stand-in sibling for refresh-warm-base.sh: records its argv, one call per
# line, tab-separated, and prunes nothing.
RECORDING_PRUNE = """#!/bin/sh
printf '%s\t' "$@" >> "$REIFY_TEST_PRUNE_RECORD"
printf '\n' >> "$REIFY_TEST_PRUNE_RECORD"
exit 0
"""


class RefreshFixture(PruneHarness):
    """A staged copy of refresh-warm-base.sh, with the prune sibling left out,
    over a clean git lane <tmp>/lane whose untracked advancing/ target holds
    the anchor and a unit dead at ANCHOR - 37d. Holds no test itself."""

    def setUp(self):
        super().setUp()
        refresh_harness.install_cp_stub(self.stub_dir)
        self.lane = self.make_git_lane(self.tmp / "lane")
        self.advancing = self.lane / "advancing"
        refresh_harness.stamp_built_tree(self.lane, self.advancing)
        make_anchor(self.advancing / "debug")
        self.dead = make_unit(self.advancing / "debug", "dead", "deadbeef00009246",
                              ANCHOR - 37 * DAY, ["libdead-deadbeef00009246.rlib"])
        self.base = self.tmp / "base"
        self.scripts_dir = self.tmp / "scripts"
        self.refresh = refresh_harness.stage_refresh(self.scripts_dir, absent=(SCRIPT.name,))
        self.record = self.tmp / "prune-record"
        self.record.touch()

    def make_git_lane(self, lane):
        """A clean worktree whose HEAD is on main, with an untracked advancing/
        (mirrors mk_git_advancing in tests/infra/test_refresh_warm_base.sh)."""
        refresh_harness.init_lane(lane)
        (lane / ".placeholder").write_text("placeholder\n")
        refresh_harness.git(lane, "add", "--", ".placeholder")
        refresh_harness.commit(lane, "-m", "fixture: hermetic advancing lane")
        (lane / "advancing").mkdir()
        return lane

    def run_refresh(self):
        head = refresh_harness.git(self.lane, "rev-parse", "HEAD")
        return self.run_prune(self.advancing, self.base, "--landed-commit", head,
                              script=self.refresh,
                              env={"REIFY_TEST_PRUNE_RECORD": str(self.record)})

    def partials(self):
        return sorted(self.tmp.glob("base.gen.*.partial"))

    def recorded_calls(self):
        """Each RECORDING_PRUNE call's argv."""
        return [line.rstrip("\t").split("\t") for line in self.record.read_text().splitlines()]


class RefreshDelegation(RefreshFixture):
    """refresh-warm-base.sh's Step 3b prune comes ONLY from its sibling
    prune-unconsulted-target.sh: with a no-op sibling nothing is pruned, and
    with no sibling the refresh fails closed rather than skipping the prune.
    Staged by refresh_warm_base_harness with the prune sibling left out."""

    def test_the_prune_is_the_siblings_and_nothing_else_prunes(self):
        write_executable(self.scripts_dir / SCRIPT.name, RECORDING_PRUNE)

        result = self.run_refresh()

        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.record.read_text().splitlines()
        self.assertEqual(len(calls), 1, calls)
        argv = calls[0].rstrip("\t").split("\t")
        self.assertIn("--prune-dead-unit-records", argv)
        self.assertRegex(argv[-1], rf"^{re.escape(str(self.base))}\.gen\.\d+\.partial/debug$")
        gen = Path(os.readlink(self.base))
        self.assertPresent([gen / "debug" / "deps" / p.name for p in self.dead])

    def test_a_missing_sibling_fails_the_refresh_closed(self):
        result = self.run_refresh()

        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(os.path.lexists(self.base), "the base advanced without a prune")
        self.assertEqual(self.partials(), [])


LANE_HASH = "1a0e000000009520"


class RefreshConsultEvidence(RefreshFixture):
    """Step 3b passes, as --evidence-target, every sibling checkout of the
    advancing worktree (<pool>/*/<basename of the advancing target>, the pool
    being the worktree's parent) except the advancing target itself, so a unit
    only the lanes still build survives into the new gen."""

    def consumer(self, name):
        """A sibling checkout's target, same basename as the advancing one."""
        return self.tmp / name / self.advancing.name

    def make_consumers(self):
        """consumer-a and consumer-b, each with a debug/.fingerprint target
        named like the advancing one; `bare` without such a target, and
        `other` with a differently named one."""
        for name in ("consumer-a", "consumer-b"):
            make_evidence(self.consumer(name), "debug", "anchor", "00000000000000a1", ANCHOR)
        (self.tmp / "bare").mkdir()
        make_evidence(self.tmp / "other" / "other-name", "debug", "anchor",
                      "00000000000000a1", ANCHOR)

    def evidence_targets(self, argv):
        return sorted(os.path.realpath(argv[i + 1]) for i, arg in enumerate(argv)
                      if arg == "--evidence-target")

    def assertRecordedOneCall(self, result):
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.partials(), [])
        calls = self.recorded_calls()
        self.assertEqual(len(calls), 1, calls)
        argv = calls[0]
        self.assertRegex(argv[-1], rf"^{re.escape(str(self.base))}\.gen\.\d+\.partial/debug$")
        return argv

    def test_step_3b_passes_every_sibling_checkouts_target_as_evidence(self):
        write_executable(self.scripts_dir / SCRIPT.name, RECORDING_PRUNE)
        self.make_consumers()

        argv = self.assertRecordedOneCall(self.run_refresh())

        self.assertEqual(self.evidence_targets(argv),
                         sorted(os.path.realpath(self.consumer(name))
                                for name in ("consumer-a", "consumer-b")))

    def test_with_no_sibling_checkout_no_evidence_target_is_passed(self):
        write_executable(self.scripts_dir / SCRIPT.name, RECORDING_PRUNE)

        argv = self.assertRecordedOneCall(self.run_refresh())

        self.assertNotIn("--evidence-target", argv)

    def test_a_unit_a_sibling_lane_consulted_survives_into_the_new_gen(self):
        shutil.rmtree(self.scripts_dir)
        self.refresh = refresh_harness.stage_refresh(self.scripts_dir, real=(SCRIPT.name,))
        lane_kept = make_unit(self.advancing / "debug", "lanekept", LANE_HASH, ANCHOR - 37 * DAY,
                              [f"liblanekept-{LANE_HASH}.rlib"])
        consumer = self.consumer("consumer-a")
        make_evidence(consumer, "debug", "lanekept", LANE_HASH, ANCHOR - 1 * DAY)
        evidence_files = sorted(p for p in (consumer / "debug" / ".fingerprint").rglob("*")
                                if p.is_file())
        before = {p: (p.stat().st_atime_ns, p.stat().st_mtime_ns) for p in evidence_files}

        result = self.run_refresh()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.partials(), [])
        gen = Path(os.readlink(self.base))
        if not gen.is_absolute():
            gen = self.base.parent / gen
        gen_debug = gen / "debug"
        self.assertPresent([gen_debug / "deps" / p.name for p in lane_kept]
                           + [record_file(gen_debug, "lanekept", LANE_HASH)])
        self.assertAbsent([gen_debug / "deps" / p.name for p in self.dead]
                          + [gen_debug / ".fingerprint" / "dead-deadbeef00009246"])
        after = {p: (p.stat().st_atime_ns, p.stat().st_mtime_ns) for p in evidence_files}
        self.assertEqual(after, before, "the refresh moved the consumer's fingerprint times")


class Standalone(PruneHarness):
    def test_a_lone_copy_of_the_script_prunes_the_same_files(self):
        """The laptop installs this one file alone, with no sibling scripts."""
        lone_dir = self.tmp / "lone"
        lone_dir.mkdir()
        lone = lone_dir / SCRIPT.name
        shutil.copy2(SCRIPT, lone)
        debug = make_core(self.debug)
        release = make_core(self.release)

        result = self.run_prune("--window-days", 3, self.debug, self.release, script=lone)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(p.name for p in lone_dir.iterdir()), [SCRIPT.name])
        self.assertAbsent(debug["superseded"] + release["superseded"])
        self.assertPresent(debug["kept"] + release["kept"])

    def test_a_lone_copy_with_the_flag_prunes_the_same_records(self):
        lone_dir = self.tmp / "lone"
        lone_dir.mkdir()
        lone = lone_dir / SCRIPT.name
        shutil.copy2(SCRIPT, lone)
        shapes = make_record_shapes(self.debug)

        result = self.run_prune("--window-days", 3, "--prune-dead-unit-records", self.debug,
                                script=lone)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(p.name for p in lone_dir.iterdir()), [SCRIPT.name])
        self.assertAbsent(shapes["gone_deps"] + shapes["gone_shards"] + shapes["gone_record_dir"])
        self.assertPresent(shapes["live"] + shapes["live_shard"])


if __name__ == "__main__":
    unittest.main()
