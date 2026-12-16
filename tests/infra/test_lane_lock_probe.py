#!/usr/bin/env python3
"""
test_lane_lock_probe.py — stdlib unittest for scripts/lib_lane_lock.sh.

The lib owns the per-lane warm-lane mutex, `<lane_dir>.lock`: the path
derivation (lane_lock_path), the exclusive acquire/release on one fixed FD
(lane_lock_acquire / lane_lock_release, LANE_LOCK_FD), the shared read-only
probe (lane_lock_probe), and the held-assertion built on it
(lane_lock_assert_held). Each function has its own TestCase below.

The probe is shared by scripts/warm-lane-audit.sh (`_probe_live`) and
scripts/warm-lane-lock-guard.sh (`_probe`). It answers one question — does an
exclusive holder occupy this lane's lock inode — in three states,
IDLE / BUSY / UNMEASURABLE, and carries NO fail direction: each caller maps
UNMEASURABLE its own way (the guard fails OPEN, the audit fails CLOSED). The
reasoning lives in docs/design/merge-verify-lane-dispatch-seam.md §3. The probe
cases therefore assert the MEASUREMENT and the two invariants both callers
share — A1 non-mutating, A2 shared/non-blocking/released-at-once — plus the
tri-state discrimination itself. The per-caller fail directions are asserted in
the callers' own suites (test_warm_lane_lock_guard.sh Block D,
test_warm_lane_audit.sh Block T).

WHAT RUNS THIS: not the gate directly. run_all.sh discovers `test_*.sh` only,
so the discovered member is the thin wrapper tests/infra/test_lane_lock_probe.sh,
which invokes this file. A bare .py here would be silently never run.

HOW HOLDERS ARE TAKEN: in-process, with fcntl.flock on a file this process
opens. Python's open() sets O_CLOEXEC by default, so the probe subprocess opens
a genuinely independent OFD and contends for real — and there is no background
child, pid file or READY handshake to flake on. flock(2) is per-OFD, so a
second open() in THIS process is also an independent contender, which is how
"the holder still holds it afterwards" is checked.

Fixtures live under tempfile dirs; nothing is committed.
"""

import fcntl
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
LIB_PATH = REPO_ROOT / "scripts" / "lib_lane_lock.sh"

# Errexit is ON deliberately: both real callers run under `set -euo pipefail`,
# so a probe that returned non-zero would abort them instead of degrading. And
# `set -u` is what makes "the lib always sets BOTH output variables" an
# assertion rather than an aspiration — an unset one aborts the shell.
_PREAMBLE = 'set -euo pipefail; source "$1";'
_EPILOGUE = 'printf "%s\\n%s" "$LANE_LOCK_PROBE_STATE" "$LANE_LOCK_PROBE_DETAIL"'

IDLE, BUSY, UNMEASURABLE = "IDLE", "BUSY", "UNMEASURABLE"


class ProbeResult:
    """One (state, detail, returncode, stderr) observation of lane_lock_probe."""

    def __init__(self, completed):
        self.returncode = completed.returncode
        self.stderr = completed.stderr
        state, _, detail = completed.stdout.partition("\n")
        self.state = state
        self.detail = detail


# Shell helpers for the acquire/release/assert drivers, which must observe the
# lock WHILE the driving shell still holds it, so they look from inside it:
#   ofd_probe <lock> — a separate PROCESS takes LOCK_EX -n on its own,
#       independent OFD, with the driver's FD 8 closed so the child holds no
#       dup. `held` comes only from flock's conflict status (-E 124), so a
#       broken probe reads as `errorN`, never as a held lock.
#   fd_target — what the driver shell's LANE_LOCK_FD points at, or `closed`.
#       `$$` is the driver shell's own pid even inside `$( )`.
_SHELL_HELPERS = r"""
ofd_probe() {
    local r=0
    bash -c 'exec 7<"$1" || exit 3; flock -n -x -E 124 7' _ "$1" 8>&- 2>/dev/null || r=$?
    case "$r" in 0) echo free ;; 124) echo held ;; *) echo "error$r" ;; esac
}
fd_target() { readlink "/proc/$$/fd/$LANE_LOCK_FD" 2>/dev/null || echo closed; }
"""


def parse_kv(stdout):
    """`key=value` lines printed by a driver script, as a dict."""
    return dict(
        line.split("=", 1) for line in stdout.splitlines() if "=" in line
    )


def contended_lines(stderr):
    return [ln for ln in stderr.splitlines() if "LANE_LOCK_CONTENDED:" in ln]


def run_lib(script, *args, bash="bash", env=None):
    """Run `script` in a fresh bash that has sourced the lib under errexit.

    `$1` is the lib; `args` follow as `$2`, `$3`, ...
    """
    return subprocess.run(
        [bash, "-c", f"{_PREAMBLE} {script}", "_", str(LIB_PATH),
         *(str(a) for a in args)],
        capture_output=True, text=True, check=False, env=env,
    )


class LaneLockFixtures(unittest.TestCase):
    """Shared fixtures; defines no tests of its own."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmpdir = Path(tmp.name)

    def make_lock(self, name="lane.lock", content="") -> Path:
        lock = self.tmpdir / name
        lock.write_text(content)
        return lock

    def hold(self, lock: Path, mode=fcntl.LOCK_EX) -> int:
        """Take a real flock on `lock` for the rest of the test."""
        fd = os.open(str(lock), os.O_RDONLY)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, mode | fcntl.LOCK_NB)
        return fd

    def exclusive_lock_is_takeable(self, lock: Path) -> bool:
        """True iff an INDEPENDENT OFD can take LOCK_EX on `lock` right now."""
        fd = os.open(str(lock), os.O_RDONLY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return False
        else:
            fcntl.flock(fd, fcntl.LOCK_UN)
            return True
        finally:
            os.close(fd)

    def make_stub(self, name: str, exit_code: int) -> Path:
        """An executable flock stand-in that exits with a fixed status."""
        stub = self.tmpdir / name
        stub.write_text(f"#!/usr/bin/env bash\nexit {exit_code}\n")
        stub.chmod(0o755)
        return stub


class LaneLockProbeTestCase(LaneLockFixtures):
    # ── fixture helpers ──────────────────────────────────────────────────
    def probe(self, lock_path, flock_bin="flock"):
        """Drive lane_lock_probe in a fresh bash, returning a ProbeResult.

        flock_bin=None omits the second argument entirely, exercising the
        documented default.
        """
        if flock_bin is None:
            script = f'{_PREAMBLE} lane_lock_probe "$2"; {_EPILOGUE}'
            argv = ["bash", "-c", script, "_", str(LIB_PATH), str(lock_path)]
        else:
            script = f'{_PREAMBLE} lane_lock_probe "$2" "$3"; {_EPILOGUE}'
            argv = [
                "bash", "-c", script, "_",
                str(LIB_PATH), str(lock_path), str(flock_bin),
            ]
        return ProbeResult(
            subprocess.run(argv, capture_output=True, text=True, check=False)
        )

    def assertProbe(self, result: ProbeResult, expected_state: str):
        self.assertEqual(
            0, result.returncode,
            f"lane_lock_probe must always return 0; stderr={result.stderr!r}",
        )
        self.assertEqual(
            expected_state, result.state,
            f"detail={result.detail!r} stderr={result.stderr!r}",
        )
        # P11, asserted on every observation rather than once: DETAIL is
        # non-empty iff the state is UNMEASURABLE.
        if expected_state == UNMEASURABLE:
            self.assertNotEqual("", result.detail.strip())
        else:
            self.assertEqual("", result.detail.strip())

    # ── P1-P4: the tri-state discrimination ──────────────────────────────
    def test_p1_unheld_existing_lock_is_idle(self):
        self.assertProbe(self.probe(self.make_lock()), IDLE)

    def test_p1b_flock_bin_argument_is_optional(self):
        self.assertProbe(self.probe(self.make_lock(), flock_bin=None), IDLE)

    def test_p2_absent_lock_is_idle_and_is_never_created(self):
        # A1: a missing lock POSITIVELY means no consumer ever took this lane.
        # It is IDLE, and neither it nor its parent may be materialized.
        parent = self.tmpdir / "no-such-mount"
        lock = parent / "lane.lock"
        self.assertProbe(self.probe(lock), IDLE)
        self.assertFalse(lock.exists(), "the probe created the lock file")
        self.assertFalse(parent.exists(), "the probe created the lock's parent")

    def test_p2b_absent_lock_beats_an_unresolvable_flock(self):
        # Ordering pin: "no consumer ever took this lane" is a POSITIVE answer
        # that needs no flock, so it must be reached before the tool check. A
        # caller that probes a whole pool (the audit) would otherwise report
        # every lockless lane as occupied the moment flock broke.
        lock = self.tmpdir / "never-taken.lock"
        missing = self.tmpdir / "nowhere" / "flock"
        self.assertProbe(self.probe(lock, missing), IDLE)
        self.assertProbe(self.probe(lock, self.make_stub("f1c", 1)), IDLE)
        self.assertFalse(lock.exists())

    def test_p3_exclusive_holder_is_busy(self):
        lock = self.make_lock()
        self.hold(lock, fcntl.LOCK_EX)
        self.assertProbe(self.probe(lock), BUSY)

    def test_p4_shared_holder_is_idle(self):
        # Pins `-s`, not `-x`. A shared holder is not an occupant: every real
        # lane consumer holds an EXCLUSIVE flock while live, and two readers
        # (a second audit run, the lock guard) must never contend. The audit
        # suite's Block Q and the guard's B5a/B5b both rely on this.
        lock = self.make_lock()
        self.hold(lock, fcntl.LOCK_SH)
        self.assertProbe(self.probe(lock), IDLE)

    # ── P5-P6: A2, released at once and never stolen ─────────────────────
    def test_p5_idle_probe_releases_the_lock(self):
        lock = self.make_lock()
        self.assertProbe(self.probe(lock), IDLE)
        self.assertTrue(
            self.exclusive_lock_is_takeable(lock),
            "the probe retained the lock after reporting IDLE",
        )

    def test_p6_busy_probe_neither_steals_nor_retains(self):
        lock = self.make_lock()
        self.hold(lock, fcntl.LOCK_EX)
        self.assertProbe(self.probe(lock), BUSY)
        self.assertFalse(
            self.exclusive_lock_is_takeable(lock),
            "the holder lost its lock across the probe",
        )

    # ── P7-P9: UNMEASURABLE, by each of its three causes ─────────────────
    def test_p7_tool_fault_is_unmeasurable_even_against_a_real_holder(self):
        # Non-vacuous, mirroring the guard suite's D1: a REAL exclusive holder
        # is present, so the only thing distinguishing this from P3 is the
        # stub's bare exit 1. A tool fault must never be laundered into
        # evidence of contention.
        lock = self.make_lock()
        self.hold(lock, fcntl.LOCK_EX)
        stub = self.make_stub("flock_broken", 1)
        self.assertProbe(self.probe(lock, stub), UNMEASURABLE)

    def test_p8_unresolvable_flock_is_unmeasurable(self):
        lock = self.make_lock()
        missing = self.tmpdir / "nowhere" / "flock"
        self.assertProbe(self.probe(lock, missing), UNMEASURABLE)

    @unittest.skipIf(os.geteuid() == 0, "root bypasses file permissions")
    def test_p9_unreadable_lock_is_unmeasurable(self):
        lock = self.make_lock()
        # Restore BEFORE the tmpdir teardown, which a mode-000 file left in
        # place could otherwise wedge.
        self.addCleanup(lock.chmod, 0o644)
        lock.chmod(0o000)
        self.assertProbe(self.probe(lock), UNMEASURABLE)

    # ── P10: the -E conflict-status plumbing ─────────────────────────────
    def test_p10_conflict_status_is_busy(self):
        # Pins LANE_LOCK_PROBE_CONFLICT_RC and the `-E` request together: no
        # holder exists here, so BUSY can only come from the stub's status.
        lock = self.make_lock()
        stub = self.make_stub("flock_conflict", 124)
        self.assertProbe(self.probe(lock, stub), BUSY)

    def test_p10b_conflict_rc_constant_is_exported_and_matches(self):
        out = subprocess.run(
            ["bash", "-c",
             'set -euo pipefail; source "$1"; printf "%s" "$LANE_LOCK_PROBE_CONFLICT_RC"',
             "_", str(LIB_PATH)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(0, out.returncode, out.stderr)
        self.assertEqual("124", out.stdout)

    def test_p10c_a_bare_one_is_not_read_as_would_block(self):
        # The whole reason `-E` exists: `flock -n` returns a bare 1 on
        # contention, indistinguishable from "flock itself failed". Exit 1
        # must land on UNMEASURABLE, never BUSY — the complement of P10 on the
        # identical fixture.
        lock = self.make_lock()
        self.assertProbe(self.probe(lock, self.make_stub("f1", 1)), UNMEASURABLE)
        self.assertProbe(self.probe(lock, self.make_stub("f124", 124)), BUSY)

    # ── P11: DETAIL is a reason, and only for the state that has one ─────
    def test_p11_detail_is_non_empty_iff_unmeasurable(self):
        # assertProbe checks this on EVERY observation in the file; this case
        # states the invariant once in its own right, over all three states.
        lock = self.make_lock()
        self.assertEqual("", self.probe(lock).detail.strip())
        self.assertEqual(
            "", self.probe(lock, self.make_stub("f124b", 124)).detail.strip()
        )
        self.assertNotEqual(
            "", self.probe(lock, self.make_stub("f1b", 1)).detail.strip()
        )

    # ── P12-P13: A1 byte-level, and the source guard ─────────────────────
    def test_p12_probe_does_not_mutate_the_lock_file(self):
        lock = self.make_lock(content="seeded\n")
        before = os.stat(str(lock))
        self.assertProbe(self.probe(lock), IDLE)
        after = os.stat(str(lock))
        self.assertEqual(before.st_mode, after.st_mode)
        self.assertEqual(before.st_ino, after.st_ino)
        self.assertEqual(before.st_size, after.st_size)
        self.assertEqual("seeded\n", lock.read_text())

    def test_p13_double_sourcing_is_a_no_op(self):
        lock = self.make_lock()
        out = subprocess.run(
            ["bash", "-c",
             'set -euo pipefail; source "$1"; source "$1"; '
             'lane_lock_probe "$2"; ' + _EPILOGUE,
             "_", str(LIB_PATH), str(lock)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(0, out.returncode, out.stderr)
        self.assertEqual(IDLE, out.stdout.partition("\n")[0])


class LaneLockPathTestCase(LaneLockFixtures):
    """lane_lock_path, the one reify-side derivation of a lane's lock path,
    and LANE_LOCK_FD, the one FD every acquirer holds it on."""

    def lock_path_of(self, lane_dir):
        result = run_lib('lane_lock_path "$2"', lane_dir)
        self.assertEqual(0, result.returncode, result.stderr)
        return result.stdout

    def test_l1_lock_is_the_lanes_sibling(self):
        self.assertEqual("/x/y/_lane-3.lock\n", self.lock_path_of("/x/y/_lane-3"))

    def test_l2_a_trailing_slash_still_names_the_sibling(self):
        # Never a path INSIDE the lane: `<lane>/.lock` would be wiped by the
        # very reseed the lock exists to serialise.
        self.assertEqual("/x/y/_lane-3.lock\n", self.lock_path_of("/x/y/_lane-3/"))

    def test_l3_byte_parity_with_dark_factory_lane_lock_path(self):
        # dark-factory verify_cancel.py::lane_lock_path is
        # `lane_dir.with_name(lane_dir.name + '.lock')`; both sides must name
        # the same inode or the mutex is two mutexes.
        for lane_dir in (
            "/home/u/src/warm-lanes/worktrees/_lane-37",
            "/srv/pool/_merge-verify",
            "/srv/pool/lane.v2",
            "rel/worktrees/_lane-9",
        ):
            with self.subTest(lane_dir=lane_dir):
                reference = str(Path(lane_dir).with_name(Path(lane_dir).name + ".lock"))
                self.assertEqual(reference + "\n", self.lock_path_of(lane_dir))

    def test_l4_lane_lock_fd_is_8(self):
        result = run_lib('printf "%s" "$LANE_LOCK_FD"')
        self.assertEqual(0, result.returncode, result.stderr)
        self.assertEqual("8", result.stdout)


class LaneFixtures(LaneLockFixtures):
    """A lane `_lane-3` (never created: only its lock matters) and a driver
    that runs a script against it with `$2` = lane, `$3` = lock, `$4`.. =
    extra args. Every driver runs under errexit, so a function whose non-zero
    return aborted the shell shows up as a driver failure, not a wrong rc."""

    def setUp(self):
        super().setUp()
        self.lane = self.tmpdir / "_lane-3"
        self.lock = self.tmpdir / "_lane-3.lock"

    def drive(self, body, *extra, env=None, bash="bash"):
        """Returns (key=value dict, completed process)."""
        done = run_lib(
            f"{_SHELL_HELPERS} {body}", self.lane, self.lock, *extra,
            bash=bash, env=env,
        )
        self.assertEqual(0, done.returncode, f"driver aborted: {done.stderr!r}")
        return parse_kv(done.stdout), done


class LaneLockAcquireTestCase(LaneFixtures):
    """lane_lock_acquire <lane_dir> <0|N|unlimited>: 0 held, 75 contended,
    64 bad wait, 1 any other failure."""

    def acquire(self, wait, *, env=None, bash="bash", observe=True):
        """Run one acquire; returns (key=value dict, completed process).

        observe=False uses builtins only, for PATHs that hold no flock.
        """
        if observe:
            tail = 'echo "fd=$(fd_target)"; echo "probe=$(ofd_probe "$3")"'
        else:
            tail = ('if [ -e "/proc/$$/fd/8" ]; then echo fd=open; '
                    'else echo fd=closed; fi')
        return self.drive(
            f'rc=0; lane_lock_acquire "$2" "$4" || rc=$?; echo "rc=$rc"; {tail}',
            wait, env=env, bash=bash,
        )

    def stub_path(self, exit_code):
        """PATH with a `flock` that exits `exit_code` ahead of the real one."""
        stub_dir = self.tmpdir / f"stub-flock-{exit_code}"
        stub_dir.mkdir()
        self.make_stub(f"{stub_dir.name}/flock", exit_code)
        return {**os.environ, "PATH": f"{stub_dir}:{os.environ['PATH']}"}

    def recording_stub_path(self, exit_code):
        """Like stub_path, but the stub also appends its argv, one call per
        line, to a log. Returns (env, log path)."""
        stub_dir = self.tmpdir / f"rec-flock-{exit_code}"
        stub_dir.mkdir()
        argv_log = self.tmpdir / f"rec-flock-{exit_code}.argv"
        stub = stub_dir / "flock"
        stub.write_text(
            "#!/usr/bin/env bash\n"
            'printf "%s\\n" "$*" >> "$TEST_FLOCK_ARGV_LOG"\n'
            f"exit {exit_code}\n"
        )
        stub.chmod(0o755)
        env = {**os.environ, "PATH": f"{stub_dir}:{os.environ['PATH']}",
               "TEST_FLOCK_ARGV_LOG": str(argv_log)}
        return env, argv_log

    def test_a1_free_lane_without_a_lock_file_is_acquired_on_fd_8(self):
        self.assertFalse(self.lock.exists())
        kv, _ = self.acquire("0")
        self.assertEqual("0", kv["rc"])
        self.assertTrue(self.lock.exists(), "acquire did not create the lock")
        # Ties LANE_LOCK_FD to the literal FD the lib really opens.
        self.assertEqual(str(self.lock), kv["fd"])
        self.assertEqual("held", kv["probe"])

    def test_a2_contention_without_wait_is_75_with_one_contended_line(self):
        self.lock.write_text("")
        self.hold(self.lock)
        kv, done = self.acquire("0")
        self.assertEqual("75", kv["rc"])
        lines = contended_lines(done.stderr)
        self.assertEqual(1, len(lines), done.stderr)
        self.assertIn(str(self.lock), lines[0])
        self.assertEqual("closed", kv["fd"], "a refused acquire left FD 8 open")
        self.assertFalse(
            self.exclusive_lock_is_takeable(self.lock),
            "the holder lost its lock across the refused acquire",
        )

    def test_a3_contention_after_a_bounded_wait_is_75_naming_the_wait(self):
        # No holder and no wall-clock wait: a PATH-stub flock records its argv
        # and answers with the conflict status, which pins the `-w N` arm's
        # dispatch, the 75 mapping and the CONTENDED wording together.
        env, argv_log = self.recording_stub_path(124)
        kv, done = self.acquire("1", env=env, observe=False)
        self.assertEqual("75", kv["rc"])
        calls = argv_log.read_text().splitlines()
        self.assertEqual(1, len(calls), calls)
        argv = calls[0].split()
        for flag in ("-x", "-w", "-E"):
            self.assertIn(flag, argv)
        self.assertEqual("1", argv[argv.index("-w") + 1], argv)
        self.assertEqual("124", argv[argv.index("-E") + 1], argv)
        self.assertEqual("8", argv[-1], argv)
        lines = contended_lines(done.stderr)
        self.assertEqual(1, len(lines), done.stderr)
        self.assertIn("waiting 1s", lines[0])
        self.assertIn(str(self.lock), lines[0])
        self.assertEqual("closed", kv["fd"])

    def test_a3b_deadline_under_test_a_real_holder_outlasts_a_bounded_wait(self):
        # DEADLINE UNDER TEST: this case deliberately spends ~1s of wall clock.
        # It is the one bounded-wait case against a REAL holder, and pins what
        # A3's stub cannot: real `flock -w N -E 124` reports an expired
        # deadline with the conflict status, so the 75 mapping holds against
        # the real tool. It asserts no elapsed-time bound.
        self.lock.write_text("")
        self.hold(self.lock)
        kv, done = self.acquire("1")
        self.assertEqual("75", kv["rc"])
        self.assertEqual(1, len(contended_lines(done.stderr)), done.stderr)
        self.assertEqual("closed", kv["fd"])
        self.assertFalse(
            self.exclusive_lock_is_takeable(self.lock),
            "the holder lost its lock across the timed-out acquire",
        )

    def test_a4_unlimited_wait_on_a_free_lane_is_acquired(self):
        kv, _ = self.acquire("unlimited")
        self.assertEqual("0", kv["rc"])
        self.assertEqual("held", kv["probe"])

    def test_a5_a_bad_wait_is_64_and_touches_nothing(self):
        for wait in ("-1", "abc", "1.5", "", "UNLIMITED"):
            with self.subTest(wait=wait):
                kv, done = self.acquire(wait)
                self.assertEqual("64", kv["rc"])
                self.assertNotEqual("", done.stderr.strip())
                self.assertFalse(self.lock.exists(), "a bad wait created the lock")
                self.assertEqual("closed", kv["fd"])

    def test_a6_an_unopenable_lock_is_1_not_contention(self):
        self.lock.mkdir()
        kv, done = self.acquire("0")
        self.assertEqual("1", kv["rc"])
        self.assertEqual([], contended_lines(done.stderr))
        self.assertEqual("closed", kv["fd"])

    def test_a7_missing_flock_is_1_and_creates_nothing(self):
        empty_bin = self.tmpdir / "empty-bin"
        empty_bin.mkdir()
        kv, done = self.acquire(
            "0", bash=shutil.which("bash"), env={"PATH": str(empty_bin)},
            observe=False,
        )
        self.assertEqual("1", kv["rc"])
        self.assertEqual([], contended_lines(done.stderr))
        self.assertFalse(self.lock.exists())
        self.assertEqual("closed", kv["fd"])

    def test_a8_only_the_conflict_status_reads_as_contention(self):
        # Mirrors the probe's P10c: `flock -n` returns a bare 1 on contention
        # AND on a tool fault, so only -E's distinct status may become 75.
        kv, done = self.acquire("0", env=self.stub_path(1), observe=False)
        self.assertEqual("1", kv["rc"])
        self.assertEqual([], contended_lines(done.stderr))
        self.assertEqual("closed", kv["fd"])

        kv, done = self.acquire("0", env=self.stub_path(124), observe=False)
        self.assertEqual("75", kv["rc"])
        self.assertEqual(1, len(contended_lines(done.stderr)), done.stderr)
        self.assertEqual("closed", kv["fd"])

    def test_a9_a_second_acquire_in_the_same_shell_is_refused(self):
        # One lock per shell: re-opening FD 8 would close, and so release,
        # the first lane's lock.
        other_lane = self.tmpdir / "_lane-4"
        other_lock = self.tmpdir / "_lane-4.lock"
        kv, done = self.drive(
            'lane_lock_acquire "$2" 0; '
            'rc=0; lane_lock_acquire "$4" 0 || rc=$?; '
            'echo "rc=$rc"; echo "fd=$(fd_target)"; echo "probe=$(ofd_probe "$3")"',
            other_lane,
        )
        self.assertEqual("1", kv["rc"])
        self.assertIn(str(self.lock), done.stderr)
        self.assertEqual(str(self.lock), kv["fd"])
        self.assertEqual("held", kv["probe"])
        self.assertFalse(other_lock.exists())


class LaneLockReleaseTestCase(LaneFixtures):
    """lane_lock_release: drops ONLY a lock lane_lock_acquire took in this
    very shell, and drops it for the whole open file description.

    Mutation notes: making release unconditional reds R3 (a lock this shell
    inherited from its caller would be released); dropping the $BASHPID
    comparison reds R4 (a subshell would release its parent's lock)."""

    def test_r1_release_frees_the_lock_and_closes_fd_8(self):
        kv, _ = self.drive(
            'lane_lock_acquire "$2" 0; rc=0; lane_lock_release || rc=$?; '
            'echo "rc=$rc"; echo "fd=$(fd_target)"; echo "probe=$(ofd_probe "$3")"'
        )
        self.assertEqual("0", kv["rc"])
        self.assertEqual("closed", kv["fd"])
        self.assertEqual("free", kv["probe"])

    def test_r2_release_drops_the_lock_for_every_dup_of_the_ofd(self):
        # Task #5705 at lib level: a detached child that inherited FD 8 and
        # never closes it still holds a dup of the OFD. Only an explicit
        # LOCK_UN frees the lock while it lives; closing FD 8 would not.
        kv, _ = self.drive(
            'lane_lock_acquire "$2" 0; '
            'sleep 300 </dev/null >/dev/null 2>&1 & sq=$!; '
            "trap 'kill \"$sq\" 2>/dev/null || true' EXIT; "
            'echo "squatter_fd=$(readlink "/proc/$sq/fd/8" || echo closed)"; '
            'rc=0; lane_lock_release || rc=$?; echo "rc=$rc"; '
            'if kill -0 "$sq"; then echo squatter=alive; else echo squatter=gone; fi; '
            'echo "probe=$(ofd_probe "$3")"'
        )
        self.assertEqual(str(self.lock), kv["squatter_fd"], "fixture is vacuous")
        self.assertEqual("0", kv["rc"])
        self.assertEqual("alive", kv["squatter"])
        self.assertEqual("free", kv["probe"])

    def test_r3_a_lock_the_lib_did_not_acquire_survives_release(self):
        # The --assume-lane-lock-held shape: FD 8 is the CALLER's lock,
        # inherited, never acquired through the lib in this shell.
        kv, _ = self.drive(
            'exec 8>"$3"; flock -x 8; '
            'rc=0; lane_lock_release || rc=$?; '
            'echo "rc=$rc"; echo "fd=$(fd_target)"; echo "probe=$(ofd_probe "$3")"'
        )
        self.assertEqual("0", kv["rc"])
        self.assertEqual(str(self.lock), kv["fd"])
        self.assertEqual("held", kv["probe"])

    def test_r4_a_subshell_is_not_the_acquiring_shell(self):
        kv, _ = self.drive(
            'lane_lock_acquire "$2" 0; '
            'rc=0; ( lane_lock_release ) || rc=$?; echo "sub_rc=$rc"; '
            'echo "after_sub=$(ofd_probe "$3")"; '
            'lane_lock_release; echo "after_parent=$(ofd_probe "$3")"'
        )
        self.assertEqual("0", kv["sub_rc"])
        self.assertEqual("held", kv["after_sub"])
        self.assertEqual("free", kv["after_parent"])

    def test_r5_release_without_a_held_lock_is_a_silent_no_op(self):
        kv, done = self.drive(
            'never=0; lane_lock_release || never=$?; '
            'lane_lock_acquire "$2" 0; '
            'first=0; lane_lock_release || first=$?; '
            'twice=0; lane_lock_release || twice=$?; '
            'echo "never=$never"; echo "first=$first"; echo "twice=$twice"'
        )
        self.assertEqual(("0", "0", "0"), (kv["never"], kv["first"], kv["twice"]))
        self.assertEqual("", done.stderr)

    def test_r6_release_clears_ownership_so_the_shell_can_acquire_again(self):
        kv, _ = self.drive(
            'lane_lock_acquire "$2" 0; lane_lock_release; '
            'rc=0; lane_lock_acquire "$2" 0 || rc=$?; '
            'echo "rc=$rc"; echo "probe=$(ofd_probe "$3")"'
        )
        self.assertEqual("0", kv["rc"])
        self.assertEqual("held", kv["probe"])


class LaneLockAssertHeldTestCase(LaneFixtures):
    """lane_lock_assert_held <lane_dir>: 0 iff SOME process holds the lane
    lock exclusively, else 1 with LANE_LOCK_ASSERT_DETAIL saying why. It is
    the probe on lane_lock_path's output, so it inherits A1: it never creates
    or changes the lock or its parent."""

    _ASSERT = ('rc=0; lane_lock_assert_held "$4" || rc=$?; '
               'echo "rc=$rc"; echo "detail=$LANE_LOCK_ASSERT_DETAIL"')

    def assert_held(self, lane=None, prefix=""):
        return self.drive(prefix + self._ASSERT, lane or self.lane)

    def test_h1_an_exclusive_holder_elsewhere_is_held(self):
        self.lock.write_text("")
        self.hold(self.lock, fcntl.LOCK_EX)
        kv, _ = self.assert_held()
        self.assertEqual("0", kv["rc"])
        self.assertEqual("", kv["detail"])

    def test_h2_the_asserting_shells_own_inherited_fd_8_is_held(self):
        # The seed-inherits-caller shape: the lock arrives on FD 8 and the
        # probe's fresh OFD contends with it even inside one process.
        kv, _ = self.assert_held(prefix='exec 8>"$3"; flock -x 8; ')
        self.assertEqual("0", kv["rc"])
        self.assertEqual("", kv["detail"])

    def test_h3_an_unheld_existing_lock_is_not_held(self):
        self.lock.write_text("")
        kv, _ = self.assert_held()
        self.assertEqual("1", kv["rc"])
        self.assertIn(str(self.lock), kv["detail"])

    def test_h4_a_shared_holder_is_not_held(self):
        # Every real consumer holds the lock EXCLUSIVELY; a reader is not one.
        self.lock.write_text("")
        self.hold(self.lock, fcntl.LOCK_SH)
        kv, _ = self.assert_held()
        self.assertEqual("1", kv["rc"])
        self.assertNotEqual("", kv["detail"])

    def test_h5_an_absent_lock_is_not_held_and_is_never_created(self):
        parent = self.tmpdir / "no-such-mount"
        lane = parent / "_lane-3"
        kv, _ = self.assert_held(lane=lane)
        self.assertEqual("1", kv["rc"])
        self.assertIn(str(parent / "_lane-3.lock"), kv["detail"])
        self.assertFalse((parent / "_lane-3.lock").exists())
        self.assertFalse(parent.exists(), "the assertion created the lock's parent")

    @unittest.skipIf(os.geteuid() == 0, "root bypasses file permissions")
    def test_h6_an_unreadable_lock_is_not_held_with_the_probes_reason(self):
        self.lock.write_text("")
        self.addCleanup(self.lock.chmod, 0o644)
        self.lock.chmod(0o000)
        kv, _ = self.assert_held()
        self.assertEqual("1", kv["rc"])
        self.assertIn("cannot open the lock file for reading", kv["detail"])

    def test_h7_the_assertion_does_not_mutate_the_lock_file(self):
        self.lock.write_text("seeded\n")
        before = os.stat(str(self.lock))
        self.assert_held()
        after = os.stat(str(self.lock))
        self.assertEqual(before.st_mode, after.st_mode)
        self.assertEqual(before.st_ino, after.st_ino)
        self.assertEqual(before.st_size, after.st_size)
        self.assertEqual("seeded\n", self.lock.read_text())

    def test_h8_the_source_time_detail_is_the_loud_value(self):
        # A caller that reads the detail without asserting must not see the
        # empty, held-looking value.
        kv, _ = self.drive('echo "detail=$LANE_LOCK_ASSERT_DETAIL"')
        self.assertNotEqual("", kv["detail"])


if __name__ == "__main__":
    unittest.main()
