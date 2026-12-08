#!/usr/bin/env python3
"""
test_merge_verify_trim_units.py — stdlib unittest for a verify host's
_merge-verify cargo-target trim: deploy/systemd/reify-merge-verify-trim.{service,timer}
running scripts/prune-unconsulted-target.sh (task 9246).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_merge_verify_trim_units.sh.

DEPLOY CONTRACT: dark_factory's scripts/deploy/install_laptop_merge_verify_trim.sh
(task 7042) installs these files and refuses to when its step-1 checks fail;
DeployContract mirrors those checks so that refusal is caught here first.

HERMETIC: ExecStartRuns resolves the service's own argv the way a systemd
--user manager would, with a drop-in pointing REIFY_WORKTREE_BASE at a temp
worktree base, and refuses to spawn while any path argument lies outside that
fixture. `findmnt` (relatime) and `df` (ample free space, unless a test swaps in
a scarce one) are PATH stubs. SharedWorktreeBase runs gc-worktree-targets.sh in
dry-run under a fixture HOME, with `du` stubbed so it sizes nothing.
"""

import configparser
import fcntl
import os
import re
import shlex
import subprocess
import tempfile
import time
import unittest
from datetime import datetime, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DEPLOY_DIR = REPO_ROOT / "deploy" / "systemd"
SERVICE_NAME = "reify-merge-verify-trim.service"
TIMER_NAME = "reify-merge-verify-trim.timer"
SERVICE = DEPLOY_DIR / SERVICE_NAME
TIMER = DEPLOY_DIR / TIMER_NAME
PRUNE_SCRIPT = REPO_ROOT / "scripts" / "prune-unconsulted-target.sh"
GC_SCRIPT = REPO_ROOT / "scripts" / "gc-worktree-targets.sh"

INSTALLED_PRUNE = "%h/.local/lib/reify-verify-host/prune-unconsulted-target.sh"
LAPTOP_CHECKOUT = "/home/leo/src/reify"
LAPTOP_WORKTREES = f"{LAPTOP_CHECKOUT}/.worktrees"
LANE_LOCKS = {f"{LAPTOP_WORKTREES}/_merge-verify.lock", f"{LAPTOP_WORKTREES}/.merge_verify.lock"}
PROFILES = [f"{LAPTOP_WORKTREES}/_merge-verify/target/debug",
            f"{LAPTOP_WORKTREES}/_merge-verify/target/release"]
VALUED_FLAGS = ("--window-days", "--atime-probe", "--lock", "--free-floor-gib", "--protect-hours")

HOUR = 3600
DAY = 24 * HOUR
ANCHOR = datetime(2026, 3, 10, tzinfo=timezone.utc).timestamp()

STUB_FINDMNT = """#!/bin/sh
echo "rw,relatime"
"""

STUB_DF = """#!/bin/sh
echo "Avail"
echo "10995116277760"
"""

STUB_DF_ONE_GIB = """#!/bin/sh
echo "Avail"
echo "1073741824"
"""

# The _merge-verify target is a symlink onto the disk that also holds the
# task-verify lane, and the trim's df follows it, so the service's floor guards
# that disk. The lane drops its kept build below its 150 GiB floor
# (task_verify_lane_min_free_gib in the private verify-hosts roster); 250 is
# that floor plus one lane build.
LANE_DISK_FREE_TARGET_GIB = 250

STUB_DF_ONE_GIB_UNDER_LANE_DISK_TARGET = f"""#!/bin/sh
echo "Avail"
echo "{(LANE_DISK_FREE_TARGET_GIB - 1) * 2**30}"
"""


def read_unit(path):
    parser = configparser.ConfigParser(interpolation=None, strict=False)
    parser.optionxform = str
    with open(path, encoding="utf-8") as unit:
        parser.read_file(unit)
    return parser


def list_directive(unit, section, key):
    """The entries a list directive such as Environment= or ExecStart= holds
    after every `key` line of `section` applies in file order, an empty
    assignment resetting the list. read_unit's configparser keeps only the
    last line of a repeated key, so it cannot represent these."""
    entries, current = [], None
    for line in Path(unit).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1]
            continue
        name, separator, value = line.partition("=")
        if current == section and separator and name.strip() == key:
            value = value.strip()
            entries = entries + [value] if value else []
    return entries


VARIABLE_REFERENCE = re.compile(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}")


def resolved_exec_start(home, drop_in_environment=None, unit=SERVICE):
    """The service's ExecStart argv as a systemd --user manager runs it for a
    user whose home is `home`. Environment= values get %h expanded; the
    drop-in's assignments apply after them, as systemd parses a drop-in after
    the unit; then each ExecStart word gets %h expanded and every ${NAME}
    replaced by its value in effect ('' if unset), staying one argument."""
    assignments = [token.split("=", 1)
                   for line in list_directive(unit, "Service", "Environment")
                   for token in shlex.split(line)]
    assignments += list((drop_in_environment or {}).items())
    environment = {name: value.replace("%h", home) for name, value in assignments}
    commands = list_directive(unit, "Service", "ExecStart")
    if len(commands) != 1:
        raise AssertionError(f"the model resolves exactly one ExecStart= command; "
                             f"{unit} has {len(commands)}")
    return [VARIABLE_REFERENCE.sub(lambda ref: environment.get(ref.group(1), ""),
                                   word.replace("%h", home))
            for word in shlex.split(commands[0])]


def merge_verify_paths(base):
    """(lane locks, [debug, release] profiles) of the _merge-verify lane under
    worktree base `base`."""
    return ({f"{base}/_merge-verify.lock", f"{base}/.merge_verify.lock"},
            [f"{base}/_merge-verify/target/debug", f"{base}/_merge-verify/target/release"])


def parse_prune_argv(argv):
    """(flags, positionals) of a prune-unconsulted-target.sh argv: flags maps
    each valued flag to the list of its values, in order."""
    flags, positionals, args = {}, [], iter(argv[1:])
    for arg in args:
        if arg in VALUED_FLAGS:
            flags.setdefault(arg, []).append(next(args))
        else:
            positionals.append(arg)
    return flags, positionals


class ExecStartModel(unittest.TestCase):
    """resolved_exec_start against synthetic units: the systemd list semantics
    a later edit of the real unit may come to rely on."""

    def resolve(self, service_section):
        tmp = tempfile.TemporaryDirectory(prefix="test-exec-start-model-")
        self.addCleanup(tmp.cleanup)
        unit = Path(tmp.name) / SERVICE_NAME
        unit.write_text(f"[Unit]\nDescription=model probe\n\n[Service]\n{service_section}",
                        encoding="utf-8")
        return resolved_exec_start("/home/u", unit=unit)

    def test_every_environment_line_applies_in_order_and_an_empty_one_resets_the_list(self):
        argv = self.resolve(
            "Environment=STALE=1\n"
            "Environment=\n"
            'Environment="REIFY_WORKTREE_BASE=%h/src/reify/.worktrees" RUST_LOG=info\n'
            "Environment=RUST_LOG=debug\n"
            "ExecStart=%h/bin/probe ${REIFY_WORKTREE_BASE}/x ${STALE}/y ${RUST_LOG}\n")

        self.assertEqual(argv, ["/home/u/bin/probe", "/home/u/src/reify/.worktrees/x", "/y",
                                "debug"])

    def test_a_second_exec_start_command_is_beyond_the_model(self):
        with self.assertRaisesRegex(AssertionError, "exactly one ExecStart= command"):
            self.resolve("ExecStart=/bin/true\nExecStart=/bin/false\n")


class DeployContract(unittest.TestCase):
    """dark_factory install_laptop_merge_verify_trim.sh step 1: the checks the
    other classes do not already imply. File existence, and the service naming
    the installed copy, follow from UnitFiles' stronger argv[0] assertion."""

    def test_the_prune_script_is_executable(self):
        self.assertTrue(os.access(PRUNE_SCRIPT, os.X_OK))

    def test_the_prune_script_sources_nothing(self):
        sourcing = re.compile(r"^[ \t\v\f\r]*(source|\.)[ \t\v\f\r]")
        lines = PRUNE_SCRIPT.read_text(encoding="utf-8").splitlines()
        self.assertEqual([line for line in lines if sourcing.search(line)], [])

    def test_the_gc_script_knows_merge_verify(self):
        # The installer's text check only; test_gc_worktree_targets.py is the
        # behavioural guard of the exemption.
        self.assertIn("_merge-verify", GC_SCRIPT.read_text(encoding="utf-8"))


class UnitFiles(unittest.TestCase):
    def test_service_is_a_timer_activated_oneshot(self):
        service = read_unit(SERVICE)

        self.assertEqual(service["Service"]["Type"], "oneshot")
        self.assertNotIn("Install", service.sections())

    def test_on_leo_laptop_every_path_resolves_to_todays_literal(self):
        argv = resolved_exec_start("/home/leo")
        flags, positionals = parse_prune_argv(argv)

        # dark_factory's installer greps the unit text for INSTALLED_PRUNE.
        self.assertEqual(shlex.split(read_unit(SERVICE)["Service"]["ExecStart"])[0],
                         INSTALLED_PRUNE)
        self.assertEqual(argv[0], "/home/leo/.local/lib/reify-verify-host/prune-unconsulted-target.sh",
                         "nothing may run from a checkout")
        self.assertGreaterEqual(int(flags["--window-days"][-1]), 3)
        self.assertIn("--free-floor-gib", flags)
        # relatime's up-to-24 h atime lag, plus one build.
        self.assertGreaterEqual(int(flags["--protect-hours"][-1]), 26)
        self.assertEqual(set(flags["--lock"]), LANE_LOCKS)
        self.assertEqual(positionals, PROFILES)

    def test_on_verify_trial_every_path_resolves_under_the_verify_users_reify_worktrees(self):
        flags, positionals = parse_prune_argv(resolved_exec_start("/home/verify"))

        self.assertEqual((set(flags["--lock"]), positionals),
                         merge_verify_paths("/home/verify/src/reify/.worktrees"))

    def test_a_drop_in_setting_reify_worktree_base_moves_every_path_there(self):
        flags, positionals = parse_prune_argv(resolved_exec_start(
            "/home/verify", {"REIFY_WORKTREE_BASE": "/srv/reify-ci/worktrees"}))

        self.assertEqual((set(flags["--lock"]), positionals),
                         merge_verify_paths("/srv/reify-ci/worktrees"))

    def test_timer_is_persistent_owns_the_service_and_installs_into_timers(self):
        timer = read_unit(TIMER)

        self.assertTrue(timer["Timer"].get("OnCalendar", "").strip())
        self.assertEqual(timer["Timer"]["Persistent"], "true")
        self.assertEqual(timer["Timer"]["Unit"], SERVICE_NAME)
        self.assertEqual(timer["Install"]["WantedBy"], "timers.target")


def make_unit(profile, pkg, hash16, last_use):
    """One cargo unit consulted at `last_use`; returns its deps file."""
    deps_file = profile / "deps" / f"lib{pkg}-{hash16}.rlib"
    deps_file.parent.mkdir(parents=True, exist_ok=True)
    deps_file.write_text(f"deps {pkg}-{hash16}\n")
    fingerprint = profile / ".fingerprint" / f"{pkg}-{hash16}" / f"lib-{pkg}"
    fingerprint.parent.mkdir(parents=True, exist_ok=True)
    fingerprint.write_text(f"fingerprint {pkg}-{hash16}\n")
    os.utime(fingerprint, (last_use, last_use))
    return deps_file


class ExecStartRuns(unittest.TestCase):
    """The service's real argv, re-rooted onto a fixture worktree base."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-merge-verify-trim-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.worktrees = self.tmp / "worktrees"
        self.stub_dir = self.tmp / "stub-bin"
        self.stub_dir.mkdir()
        for name, body in (("findmnt", STUB_FINDMNT), ("df", STUB_DF)):
            self.write_stub(name, body)
        self.kept, self.superseded, self.outside_protect = [], [], []
        for profile in ("debug", "release"):
            root = self.worktrees / "_merge-verify" / "target" / profile
            self.kept.append(make_unit(root, "anchor", "00000000000000a1", ANCHOR))
            self.kept.append(make_unit(root, "widget", "1111111111111111", ANCHOR - 1 * DAY))
            self.superseded.append(make_unit(root, "widget", "2222222222222222", ANCHOR - 5 * DAY))
            self.outside_protect.append(
                make_unit(root, "widget", "3333333333333333", ANCHOR - 30 * HOUR))

    def write_stub(self, name, body):
        stub = self.stub_dir / name
        stub.write_text(body)
        stub.chmod(0o755)

    def records(self):
        return sorted(self.worktrees.glob("_merge-verify/target/*/.fingerprint/*/*"))

    def fixture_args(self):
        """The ExecStart arguments for a fixture user whose drop-in points
        REIFY_WORKTREE_BASE at the fixture (argv[0] dropped: the repo's own
        script runs in its place)."""
        argv = resolved_exec_start(str(self.tmp / "home"),
                                   {"REIFY_WORKTREE_BASE": str(self.worktrees)})
        flags, positionals = parse_prune_argv(argv)
        fixture = Path(os.path.realpath(self.tmp))
        outside = [path for path in flags["--lock"] + positionals
                   if not Path(os.path.realpath(path)).is_relative_to(fixture)]
        self.assertEqual(outside, [], "refusing to run the unit outside the fixture")
        return argv[1:]

    def hold(self, lock_name):
        fd = os.open(str(self.worktrees / lock_name), os.O_RDWR | os.O_CREAT, 0o644)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def run_unit(self):
        args = self.fixture_args()
        env = {k: v for k, v in os.environ.items() if not k.startswith("REIFY_TEST_")}
        env["PATH"] = f"{self.stub_dir}{os.pathsep}{env.get('PATH', '')}"
        return subprocess.run(["bash", str(PRUNE_SCRIPT), *args], capture_output=True,
                              text=True, env=env, check=False)

    def assertUntouched(self):
        self.assertEqual([str(p) for p in self.kept + self.superseded + self.outside_protect
                          if not p.is_file()], [])

    def test_a_held_lane_lock_succeeds_without_trimming(self):
        self.hold("_merge-verify.lock")

        result = self.run_unit()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertUntouched()

    def test_a_held_compat_co_lock_succeeds_without_trimming(self):
        self.hold(".merge_verify.lock")

        result = self.run_unit()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertUntouched()

    def test_with_both_locks_free_the_superseded_units_are_trimmed_from_both_profiles(self):
        result = self.run_unit()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([str(p) for p in self.superseded if p.exists()], [])
        self.assertEqual([str(p) for p in self.kept + self.outside_protect if not p.is_file()],
                         [], "with ample free space the trim evicted inside the age window")

    def assertEvictsOutsideTheProtectWindowOnly(self, df_stub):
        self.write_stub("df", df_stub)
        records = self.records()

        result = self.run_unit()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([str(p) for p in self.outside_protect if p.exists()], [])
        self.assertEqual([str(p) for p in self.kept if not p.is_file()], [])
        self.assertEqual([str(p) for p in records if not p.is_file()], [])

    def test_below_the_floor_the_service_evicts_units_outside_the_protect_window(self):
        self.assertEvictsOutsideTheProtectWindowOnly(STUB_DF_ONE_GIB)

    def test_one_gib_under_the_lane_disk_target_the_service_evicts_units_outside_the_protect_window(self):
        self.assertEvictsOutsideTheProtectWindowOnly(STUB_DF_ONE_GIB_UNDER_LANE_DISK_TARGET)

    def test_the_laptop_trim_never_removes_a_fingerprint_record(self):
        """On this persistent target a removed record is gone for good, and
        with it the liveness evidence the next trim reads."""
        records = self.records()
        self.assertEqual(len(records), 8)

        result = self.run_unit()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([str(p) for p in self.superseded if p.exists()], [],
                         "the trim did not run, so the records' survival proves nothing")
        self.assertEqual([str(p) for p in records if not p.is_file()], [])


STUB_DU_SIZES_NOTHING = """#!/bin/sh
for last; do :; done
printf '0\\t%s\\n' "$last"
"""


class SharedWorktreeBase(unittest.TestCase):
    """gc-worktree-targets.sh and the trim unit default the host's worktree
    base separately; their defaults must name the same directory."""

    def test_the_gc_sweep_defaults_to_the_worktree_base_the_trim_resolves(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-shared-worktree-base-")
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        home = root / "home"
        idle = home / "src" / "reify" / ".worktrees" / "task-idle" / "target"
        idle.mkdir(parents=True)
        two_days_ago = time.time() - 2 * DAY
        os.utime(idle, (two_days_ago, two_days_ago))
        stub_dir = root / "stub-bin"
        stub_dir.mkdir()
        du = stub_dir / "du"
        du.write_text(STUB_DU_SIZES_NOTHING)
        du.chmod(0o755)
        env = {k: v for k, v in os.environ.items()
               if not k.startswith("REIFY_") and k != "DRY_RUN"}
        env.update({"HOME": str(home), "DRY_RUN": "1",
                    "PATH": f"{stub_dir}{os.pathsep}{env.get('PATH', '')}"})

        result = subprocess.run(["bash", str(GC_SCRIPT)], capture_output=True, text=True,
                                env=env, cwd=root, check=False)

        _, positionals = parse_prune_argv(resolved_exec_start(str(home)))
        base = Path(positionals[0]).parents[2]
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"[dry-run] would remove {base}/task-idle/target", result.stdout)


if __name__ == "__main__":
    unittest.main()
