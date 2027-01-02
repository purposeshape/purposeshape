#!/usr/bin/env python3
"""
test_warm_lane_pool_harness_lib.py — substrate teardown in
tests/infra/warm_lane_pool_harness_lib.sh, the harness of the warm-lane pool
gate (task 8723).

The real gate provisions a loopback only with REIFY_RUN_WARM_LANE_GATE=1 and
sudo, so no gate run reaches release_substrates' umounts. Here a stub provision
script and a recording sudo stand in for both, and a stub cp decides whether a
directory reflinks.

Every case goes through run_all_lib_probe.run_lib: a fresh strict bash that
sources only the lib. run_all.sh discovers `test_*.sh` only; the gate runs this
file through tests/infra/test_warm_lane_pool_harness_lib.sh.
"""

import os
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from run_all_lib_probe import run_lib  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "warm_lane_pool_harness_lib.sh"

# Detects both substrates as the gate does, reports them, then tears down.
DETECT_AND_RELEASE = """
PROVISION_SCRIPT="$1"
detect_substrate
detect_private_substrate
printf '%s\\n' "$_GATE_DIR" "$_B11_GATE_DIR"
release_substrates
"""


class WarmLanePoolHarnessLib(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="reify-pool-harness-lib.")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.tmpdir = self.mkdir("tmpdir")

    def mkdir(self, name):
        path = self.root / name
        path.mkdir()
        return path

    def script(self, path, body):
        path.write_text("#!/usr/bin/env bash\n" + body)
        path.chmod(0o755)
        return path

    def run_lib(self, body, *args, reflink_ok=False, mount="", provision="", **env):
        """run_lib on LIB with a stub cp and both substrate knobs pinned."""
        stubs = self.root / "stubs"
        stubs.mkdir(exist_ok=True)
        self.script(stubs / "cp", "exit 0\n" if reflink_ok else "exit 1\n")
        proc = run_lib(
            LIB, body, *args,
            PATH=f"{stubs}:{os.environ['PATH']}",
            TMPDIR=str(self.tmpdir),
            REIFY_WARM_LANE_MOUNT=str(mount),
            REIFY_RUN_WARM_LANE_GATE=provision,
            **env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        return proc.stdout

    def detect_and_release(self, loopback, **kwargs):
        """(both gate dirs as detected, the commands release_substrates ran as root)."""
        provision = self.script(self.root / "provision.sh", f"echo '{loopback}'\n")
        log = self.root / "sudo.log"
        sudo = self.script(self.root / "sudo", f"echo \"$*\" >> '{log}'\n")
        out = self.run_lib(
            DETECT_AND_RELEASE, provision, REIFY_WARM_LANE_SUDO=str(sudo), **kwargs
        )
        return out.splitlines(), log.read_text().splitlines() if log.exists() else []

    def test_sourcing_sets_no_trap_and_mints_nothing(self):
        self.assertEqual(self.run_lib("trap -p EXIT"), "")
        self.assertEqual(list(self.tmpdir.iterdir()), [])

    def test_a_loopback_both_detectors_provisioned_is_unmounted_once(self):
        loopback = self.mkdir("loopback")
        dirs, ran = self.detect_and_release(loopback, provision="1")
        self.assertEqual(dirs, [str(loopback)] * 2)
        self.assertEqual(ran, [f"umount {loopback}"])

    def test_only_the_private_mount_goes_when_the_gate_ran_in_tmpdir(self):
        loopback = self.mkdir("loopback")
        dirs, ran = self.detect_and_release(loopback, provision="1", reflink_ok=True)
        self.assertEqual(dirs, [str(self.tmpdir), str(loopback)])
        self.assertEqual(ran, [f"umount {loopback}"])

    def test_a_caller_supplied_mount_is_never_unmounted(self):
        mount = self.mkdir("mount")
        dirs, ran = self.detect_and_release(
            self.mkdir("loopback"), provision="1", reflink_ok=True, mount=mount
        )
        self.assertEqual(dirs, [str(mount)] * 2)
        self.assertEqual(ran, [])


if __name__ == "__main__":
    unittest.main()
