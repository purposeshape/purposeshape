#!/usr/bin/env python3
"""
test_cpu_gov_cycle_lib.py — tests/infra/cpu_gov_cycle_lib.sh, alone
(task 8707, run-all-runner κ).

The lib is the per-run substrate the cpu-load-governance ROW cycles share:
the run lifecycle (cpu_gov_cycle_begin, the EXIT-trap _cleanup_all) and the
confined-quota derivation (_row4_confine_*).

Every case runs `bash -c 'set -euo pipefail; source "$LIB"; ...'` with WORK,
SCRIPT_DIR, LIB_CGROUP and FIXTURE scrubbed from the environment, so under
`set -u` any read of a test_cpu_load_governance.sh global aborts the case: the
lib must not reach back into the suite that sources it. A logging `systemctl`
stub first on PATH records every call, one argv per line, so no real unit is
touched. REIFY_GOVTEST_TEST_MODE is unset.

No case writes a time bound. The teardown case's waits end with its
registered processes' own lifetime (CHILD_LIFETIME_S): a teardown that never
killed them shows up as a normal exit, not as a timeout.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_cpu_gov_cycle_lib.sh.
"""

import ctypes
import os
import signal
import subprocess
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
LIB = INFRA_DIR / "cpu_gov_cycle_lib.sh"
SCRUBBED = ("WORK", "SCRIPT_DIR", "LIB_CGROUP", "FIXTURE", "REIFY_GOVTEST_TEST_MODE",
            "REIFY_CPU_GOV_TEST_CONFINE_CORES", "REIFY_CPU_GOV_TEST_CONFINE_CPUS")
PR_SET_CHILD_SUBREAPER = 36
CHILD_LIFETIME_S = 60


class CycleLibCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-cpu-gov-cycle-lib.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(self._tmp.name)
        self.bin = self.base / "bin"
        self.bin.mkdir()
        self.log = self.base / "systemctl.log"
        self.log.write_text("")
        stub = self.bin / "systemctl"
        stub.write_text('#!/bin/bash\nprintf \'%s\\n\' "$*" >> "$CPU_GOV_STUB_LOG"\n')
        stub.chmod(0o755)

    def run_lib(self, body, extra_env=None, **kwargs):
        env = {k: v for k, v in os.environ.items() if k not in SCRUBBED}
        env["PATH"] = f"{self.bin}:{env.get('PATH', '/usr/bin:/bin')}"
        env["CPU_GOV_STUB_LOG"] = str(self.log)
        env["LIB"] = str(LIB)
        env.update(extra_env or {})
        script = 'set -euo pipefail\nsource "$LIB"\n' + body
        return subprocess.run(
            ["bash", "-c", script], env=env, capture_output=True, text=True, check=False, **kwargs
        )

    def systemctl_calls(self):
        return self.log.read_text().splitlines()


class Lifecycle(CycleLibCase):
    def test_begin_sets_up_work_registries_and_trap(self):
        proc = self.run_lib(
            'cpu_gov_cycle_begin\n'
            '[ -d "$WORK" ] && echo "work-dir"\n'
            'echo "mix=${_ALL_MIX_PIDS+set}:${_ALL_MIX_PIDS}"\n'
            'echo "burn=${_ROW4_BURN_PIDS+set}:${_ROW4_BURN_PIDS}"\n'
            'trap -p EXIT\n'
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        lines = proc.stdout.splitlines()
        self.assertIn("work-dir", lines)
        self.assertIn("mix=set:", lines)
        self.assertIn("burn=set:", lines)
        self.assertTrue(any("_cleanup_all" in line and "EXIT" in line for line in lines), proc.stdout)

    def test_exit_teardown_kills_registered_pids_removes_work_and_stops_slices(self):
        self._become_child_subreaper()
        # Each registered process is double-forked out of a command
        # substitution, so from the moment it is registered its parent is this
        # test process (a child subreaper), never the bash under test: bash
        # cannot reap it, and only this process collects how it ended. The
        # shell waits until each has exec'd, so the teardown's kill meets a
        # running process, not a fork-before-exec clone (that case is Cycle
        # CLEANUP-CLONE's). That wait ends once the pid's exe is not bash's,
        # which a gone or zombie pid also satisfies, so it too is bounded by
        # the process's own lifetime.
        proc = self.run_lib(
            'cpu_gov_cycle_begin\n'
            '_bash_exe="$(readlink "/proc/$$/exe")"\n'
            '_await_exec() { while [ "$(readlink "/proc/$1/exe" 2>/dev/null)" = "$_bash_exe" ]; do sleep 0.01; done; }\n'
            f'_ALL_MIX_PIDS="$(sleep {CHILD_LIFETIME_S} >/dev/null 2>&1 & echo "$!")"\n'
            f'_ROW4_BURN_PIDS="$(sleep {CHILD_LIFETIME_S} >/dev/null 2>&1 & echo "$!")"\n'
            '_await_exec "$_ALL_MIX_PIDS"\n'
            '_await_exec "$_ROW4_BURN_PIDS"\n'
            'echo "$WORK $_ALL_MIX_PIDS $_ROW4_BURN_PIDS $$"\n'
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        work, mix_pid, burn_pid, shell_pid = proc.stdout.split()
        for role, pid in (("mix", int(mix_pid)), ("burn", int(burn_pid))):
            with self.subTest(role=role):
                # Returns as soon as the process has ended: at once if the
                # teardown killed it, after CHILD_LIFETIME_S if it did not.
                _, status = os.waitpid(pid, 0)
                self.assertTrue(
                    os.WIFSIGNALED(status),
                    f"the registered {role} process exited on its own (status {status:#x}): _cleanup_all did not kill it",
                )
                self.assertEqual(os.WTERMSIG(status), signal.SIGTERM)
        self.assertFalse(Path(work).exists(), "WORK survived the EXIT teardown")
        self.assertIn(f"--user stop reify-govtest{shell_pid}.slice", self.systemctl_calls())

    def _become_child_subreaper(self):
        """Orphans of the bash under test reparent to this process until cleanup resets the bit."""
        libc = ctypes.CDLL(None, use_errno=True)

        def set_subreaper(on):
            # prctl is variadic and reads unsigned longs: pass them as such.
            args = (ctypes.c_ulong(int(on)),) + (ctypes.c_ulong(0),) * 3
            if libc.prctl(PR_SET_CHILD_SUBREAPER, *args) != 0:
                errno = ctypes.get_errno()
                raise OSError(errno, f"prctl(PR_SET_CHILD_SUBREAPER, {int(on)}): {os.strerror(errno)}")

        set_subreaper(True)
        self.addCleanup(set_subreaper, False)
        self.addCleanup(self._reap_adopted_sleeps)

    @staticmethod
    def _reap_adopted_sleeps():
        """Failure path only: kill and reap any `sleep` still parented to this
        process. A child this process has not reaped keeps its pid, so the pid
        cannot have been reused; on the success path waitpid already reaped
        both and there is nothing to do."""
        me = os.getpid()
        for entry in Path("/proc").iterdir():
            if not entry.name.isdigit():
                continue
            try:
                stat = (entry / "stat").read_text()
                comm = (entry / "comm").read_text().strip()
            except OSError:
                continue
            ppid = int(stat.rsplit(")", 1)[1].split()[1])
            if ppid != me or comm != "sleep":
                continue
            pid = int(entry.name)
            try:
                os.kill(pid, signal.SIGKILL)
                os.waitpid(pid, 0)
            except (ProcessLookupError, ChildProcessError):
                pass


class ConfinedQuota(CycleLibCase):
    def test_quota_and_workers_follow_confine_cores(self):
        env = {"REIFY_CPU_GOV_TEST_CONFINE_CORES": "3"}
        quota = self.run_lib("_row4_confine_quota\n", env)
        workers = self.run_lib("_row4_confine_workers\n", env)
        self.assertEqual((quota.returncode, quota.stdout.strip()), (0, "300%"), quota.stderr)
        self.assertEqual((workers.returncode, workers.stdout.strip()), (0, "3"), workers.stderr)

    def test_cpus_override_expands_ranges(self):
        proc = self.run_lib("_row4_confine_cpus\n", {"REIFY_CPU_GOV_TEST_CONFINE_CPUS": "5-7,30"})
        self.assertEqual((proc.returncode, proc.stdout.strip()), (0, "5,6,7,30"), proc.stderr)

    def test_a_malformed_cpus_override_exits_64_with_no_stdout(self):
        proc = self.run_lib("_row4_confine_cpus\n", {"REIFY_CPU_GOV_TEST_CONFINE_CPUS": "a,b"})
        self.assertEqual(proc.returncode, 64, proc.stderr)
        self.assertEqual(proc.stdout, "")

    def test_apply_quota_sets_a_runtime_property_through_lib_cgroup(self):
        proc = self.run_lib("_row4_confine_apply_quota reify-govtest1.slice 200%\n")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("--user set-property --runtime reify-govtest1.slice CPUQuota=200%", self.systemctl_calls())


if __name__ == "__main__":
    unittest.main()
