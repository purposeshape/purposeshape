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

The only time bound is an anti-hang guard on waiting for killed processes.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_cpu_gov_cycle_lib.sh.
"""

import os
import select
import subprocess
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
LIB = INFRA_DIR / "cpu_gov_cycle_lib.sh"
SCRUBBED = ("WORK", "SCRIPT_DIR", "LIB_CGROUP", "FIXTURE", "REIFY_GOVTEST_TEST_MODE",
            "REIFY_CPU_GOV_TEST_CONFINE_CORES", "REIFY_CPU_GOV_TEST_CONFINE_CPUS")
HANG_GUARD_S = 120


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
        read_fd, write_fd = os.pipe()
        self.addCleanup(os.close, read_fd)
        # Each registered process holds the pipe's write end: EOF on the read
        # end means every holder has exited. The shell waits until both have
        # exec'd sleep, so the teardown's kill meets a running process, not a
        # fork-before-exec clone (that case is Cycle CLEANUP-CLONE's).
        proc = self.run_lib(
            'cpu_gov_cycle_begin\n'
            '_await_exec() { until [ "$(cat "/proc/$1/comm" 2>/dev/null)" = sleep ]; do sleep 0.01; done; }\n'
            'sleep 1000 >/dev/null 2>&1 &\n'
            '_ALL_MIX_PIDS="$!"\n'
            'sleep 1000 >/dev/null 2>&1 &\n'
            '_ROW4_BURN_PIDS="$!"\n'
            '_await_exec "$_ALL_MIX_PIDS"\n'
            '_await_exec "$_ROW4_BURN_PIDS"\n'
            f'exec {write_fd}>&-\n'
            'echo "$WORK $_ALL_MIX_PIDS $_ROW4_BURN_PIDS $$"\n',
            pass_fds=(write_fd,),
        )
        os.close(write_fd)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        work, mix_pid, burn_pid, shell_pid = proc.stdout.split()
        self.addCleanup(self._reap, int(mix_pid), int(burn_pid))
        ready, _, _ = select.select([read_fd], [], [], HANG_GUARD_S)
        self.assertTrue(ready, "registered processes still hold the pipe: _cleanup_all did not kill them")
        self.assertEqual(os.read(read_fd, 1), b"")
        self.assertFalse(Path(work).exists(), "WORK survived the EXIT teardown")
        self.assertIn(f"--user stop reify-govtest{shell_pid}.slice", self.systemctl_calls())

    @staticmethod
    def _reap(*pids):
        for pid in pids:
            try:
                os.kill(pid, 9)
            except ProcessLookupError:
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
