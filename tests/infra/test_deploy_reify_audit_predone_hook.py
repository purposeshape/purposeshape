#!/usr/bin/env python3
"""
test_deploy_reify_audit_predone_hook.py — stdlib unittest for
scripts/deploy-reify-audit-predone-hook.sh: it refuses before installing or
writing anything while the unit itself still carries the hook line, it
delegates its install to scripts/reify-audit-reinstall.sh --no-escalate, a
failed install stops the deploy before it touches the drop-in or the service,
step 4 writes the predone-hook-reify.conf drop-in (backing up a differing one,
leaving an identical one alone; --dry-run prints that content and writes
nothing), and its step-6 end-to-end probe of the wrapper fails the deploy when
the binary the wrapper judges after the restart is missing or stale, runs with
the posture knobs fused-memory.service's Environment sets (never the deploying
shell's), and fails the deploy when that property cannot be read or split.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_deploy_reify_audit_predone_hook.sh.

HOW IT IS DRIVEN: each test builds the committed workspace of
tests/infra/reify_audit_closure_fixture.py and places in it, untracked, a copy
of every tracked file under this tree's scripts/ plus a
crates/reify-audit/src/p5_phantom_done.rs without the vacuous bail. The deploy
copy in that workspace then runs as a subprocess, so its REPO_ROOT, the
expected main checkout (REIFY_DEPLOY_MAIN_CHECKOUT) and the installer's main
checkout (REIFY_MAIN_CHECKOUT) are all the workspace, against
  - a temp unit file with no hook line (a migrated unit; the refusal tests
    rewrite it to carry the hook line, naming the raw binary or the wrapper)
    and, beside it, the unit's `.d` drop-in dir where step 4 writes
    predone-hook-reify.conf;
  - HOME in the temp dir, so the binary and the installer's cache land there;
  - an untracked .mcp.json naming a StubEscalationServer;
  - a PATH of /usr/bin:/bin behind a stub dir holding that module's StubCargo,
    a `logger` that only records its argv (so no advisory reaches the real
    journal), and a `systemctl` that records its argv, reports the unit
    active, serves the Environment property in systemd's `show` shape (one
    line joining the assignments of the unit's and then its *.conf drop-ins'
    Environment= lines, prefixed `Environment=` unless `--value`), fails a
    `show --value` while a per-test `show-value-fails` marker exists, and on
    `restart` runs an optional per-test `on-restart` hook that changes the
    world the probe sees.
The installer builds a shared clone of committed main, so the untracked
scripts/ copies never reach its build. No real build, journal write, unit
or drop-in edit, reload, restart or escalation can happen.
"""

import itertools
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]
FIXTURE_MODULE = HERE / "reify_audit_closure_fixture.py"

sys.path.insert(0, str(HERE))

from reify_audit_closure_fixture import StubCargo, git_env, make_workspace  # noqa: E402
from stub_escalation_mcp import StubEscalationServer  # noqa: E402

ENV_VAR = "FUSED_MEMORY_PREDONE_HOOK_REIFY"
SERVICE = "fused-memory.service"
DROPIN_NAME = "predone-hook-reify.conf"
MIGRATED_UNIT = "[Service]\nExecStart=/usr/bin/true\n"
PROBE_TASK_ID = "7192"
STUB_SYSTEMCTL = """#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$(dirname "$0")/systemctl.log"
case " $* " in
    *" is-active "*) echo active; exit 0 ;;
    *" show "*)
        if [ -e "$(dirname "$0")/show-value-fails" ] && [[ " $* " == *" --value "* ]]; then
            echo "Failed to get properties: stub show-value-fails" >&2
            exit 1
        fi
        assignments=()
        while IFS= read -r line; do
            assignments+=("${line#Environment=}")
        done < <(cat "$REIFY_PREDONE_UNIT_FILE" "$REIFY_PREDONE_UNIT_FILE".d/*.conf 2>/dev/null | grep '^Environment=')
        case " $* " in
            *" --value "*) printf '%s\\n' "${assignments[*]}" ;;
            *) printf 'Environment=%s\\n' "${assignments[*]}" ;;
        esac
        exit 0
        ;;
    *" restart "*)
        hook="$(dirname "$0")/on-restart"
        if [ -x "$hook" ]; then "$hook"; fi
        exit 0
        ;;
esac
exit 0
"""
STUB_LOGGER = """#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$(dirname "$0")/logger.log"
"""
P5_FIXED_SOURCE = "// fixture: #6345's P5 vacuity fix is present\n"
_AMBIENT_KNOBS = (
    "XDG_CACHE_HOME",
    "REIFY_AUDIT_REINSTALL_HOME",
    "REIFY_AUDIT_REINSTALL_NICE",
    "REIFY_AUDIT_INSTALL_TARGET_DIR",
    "REIFY_PREDONE_SERVICE",
    "CARGO_TARGET_DIR",
    "REIFY_AUDIT_FRESHNESS_STRICT",
    "REIFY_AUDIT_PREDONE_WARN_ONLY",
    "REIFY_AUDIT_RUNS_DB",
    "REIFY_DEPLOY_ACTIVE_WAIT_SECS",
    "FUSED_MEMORY_URL",
)


def copy_tracked_scripts(source_tree, dest_tree):
    """Copy every file git tracks under `source_tree`/scripts to the same path in `dest_tree`."""
    listed = subprocess.run(
        ["git", "-C", str(source_tree), "ls-files", "-z", "--", "scripts"],
        env=git_env(),
        capture_output=True,
        check=True,
    ).stdout
    for raw in filter(None, listed.split(b"\0")):
        relpath = os.fsdecode(raw)
        dest = Path(dest_tree) / relpath
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(Path(source_tree) / relpath, dest)


def write_executable(path, text):
    path.write_text(text)
    path.chmod(0o755)


class DeployTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name).resolve()
        self.ws = self.tmp / "ws"
        make_workspace(self.ws)
        copy_tracked_scripts(REPO_ROOT, self.ws)
        (self.ws / "crates" / "reify-audit" / "src" / "p5_phantom_done.rs").write_text(P5_FIXED_SOURCE)
        self.deploy = self.ws / "scripts" / "deploy-reify-audit-predone-hook.sh"
        self.wrapper = self.ws / "scripts" / "reify-audit-predone-wrapper.sh"
        self.server = StubEscalationServer()
        self.addCleanup(self.server.close)
        mcp_config = {"mcpServers": {"escalation": {"type": "http", "url": self.server.url}}}
        (self.ws / ".mcp.json").write_text(json.dumps(mcp_config))
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.audit_bin = self.home / ".cargo" / "bin" / "reify-audit"
        self.cache = self.home / ".cache" / "reify-audit-install"
        self.unit_file = self.tmp / SERVICE
        self.unit_file.write_text(MIGRATED_UNIT)
        self.dropin_dir = self.tmp / f"{SERVICE}.d"
        self.dropin = self.dropin_dir / DROPIN_NAME
        self.raw_binary_line = self.hook_line(self.audit_bin)
        self.desired_dropin = "[Service]\n" + self.hook_line(self.wrapper)
        self.cargo = StubCargo(self.tmp / "stub-bin", allowed_root=self.tmp)
        write_executable(self.cargo.bin_dir / "systemctl", STUB_SYSTEMCTL)
        write_executable(self.cargo.bin_dir / "logger", STUB_LOGGER)
        self.systemctl_log = self.cargo.bin_dir / "systemctl.log"
        self.on_restart = self.cargo.bin_dir / "on-restart"
        self.advisory_sentinel = self.tmp / "advisory-sentinel"
        self.env = git_env()
        for name in _AMBIENT_KNOBS:
            self.env.pop(name, None)
        self.env.update(
            HOME=str(self.home),
            PATH=f"{self.cargo.bin_dir}:/usr/bin:/bin",
            REIFY_DEPLOY_MAIN_CHECKOUT=str(self.ws),
            REIFY_PREDONE_UNIT_FILE=str(self.unit_file),
            REIFY_AUDIT_BIN=str(self.audit_bin),
            REIFY_MAIN_CHECKOUT=str(self.ws),
            REIFY_AUDIT_ADVISORY_SENTINEL=str(self.advisory_sentinel),
            REIFY_DEPLOY_PROBE_RETRIES="2",
        )

    @staticmethod
    def hook_line(target):
        return f'Environment="{ENV_VAR}={target} --task {{id}} --pre-done"\n'

    def run_deploy(self, *args):
        return subprocess.run(
            ["bash", str(self.deploy), *args],
            env=self.env,
            cwd=self.tmp,
            capture_output=True,
            text=True,
        )

    def set_on_restart(self, command):
        write_executable(self.on_restart, f"#!/usr/bin/env bash\n{command}\n")

    def install_posture_echoing_binary(self):
        """After the restart, the binary prints the pre-done posture its own environment selects.

        The mapping (literal `1` -> warn-only, anything else -> refuse) is the
        binary's, pinned by crates/reify-audit/tests/cli.rs. Its build record is
        untouched and does not pin the bytes, so the binary stays fresh.
        """
        self.set_on_restart(
            'cat > "$REIFY_AUDIT_BIN" <<\'EOF\'\n'
            "#!/bin/sh\n"
            'if [ "${REIFY_AUDIT_PREDONE_WARN_ONLY-}" = 1 ]; then posture=warn-only; else posture=refuse; fi\n'
            'echo "reify-audit: pre-done posture: refusal=$posture" >&2\n'
            "echo stub-reify-audit\n"
            "EOF"
        )

    def add_unit_lines(self, *lines):
        self.unit_file.write_text(MIGRATED_UNIT + "".join(f"{line}\n" for line in lines))

    def systemctl_calls(self):
        return self.systemctl_log.read_text().splitlines() if self.systemctl_log.exists() else []

    def fatal_lines(self, result):
        return [line for line in result.stderr.splitlines() if "FATAL:" in line]

    def assert_service_untouched(self, unit_before):
        self.assertEqual(self.unit_file.read_bytes(), unit_before)
        for call in self.systemctl_calls():
            self.assertNotIn("daemon-reload", call)
            self.assertNotIn("restart", call)

    def assert_no_dropin(self):
        self.assertFalse(self.dropin_dir.exists(), sorted(map(str, self.dropin_dir.glob("*"))))

    def dropin_backups(self):
        return sorted(self.dropin_dir.glob(f"{DROPIN_NAME}.bak.*"))

    @staticmethod
    def lines_naming(text, *needles):
        return [line for line in text.splitlines() if all(needle in line for needle in needles)]

    def planned_lines(self, result):
        return [line for line in result.stdout.splitlines() if "[dry-run] would run:" in line]

    def assert_prints_the_desired_dropin(self, result):
        printed = "\n".join(line.strip() for line in result.stdout.splitlines())
        self.assertIn(self.desired_dropin.rstrip("\n"), printed, result.stdout)

    def assert_every_unmigrated_unit_refuses(self, *args):
        """Unit naming the raw binary or the wrapper, crossed with no drop-in or the desired one."""
        for hook_target, dropin_text in itertools.product((self.audit_bin, self.wrapper), (None, self.desired_dropin)):
            with self.subTest(unit_names=hook_target.name, dropin_present=dropin_text is not None):
                self.unit_file.write_text("[Service]\n" + self.hook_line(hook_target))
                shutil.rmtree(self.dropin_dir, ignore_errors=True)
                if dropin_text is not None:
                    self.dropin_dir.mkdir()
                    self.dropin.write_text(dropin_text)
                self.systemctl_log.unlink(missing_ok=True)
                unit_before = self.unit_file.read_bytes()

                result = self.run_deploy(*args)

                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertTrue(any("13022" in line for line in self.fatal_lines(result)), result.stderr)
                self.assertIn("dark_factory", result.stderr)
                self.assertEqual(self.cargo.builds(), [])
                self.assertFalse(self.audit_bin.exists())
                if dropin_text is None:
                    self.assert_no_dropin()
                else:
                    self.assertEqual(self.dropin.read_text(), dropin_text)
                    self.assertEqual(sorted(self.dropin_dir.iterdir()), [self.dropin])
                self.assert_service_untouched(unit_before)

    def test_dry_run_plans_the_installer_and_runs_nothing(self):
        unit_before = self.unit_file.read_bytes()
        result = self.run_deploy("--dry-run")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        planned = self.planned_lines(result)
        self.assertTrue(any("scripts/reify-audit-reinstall.sh" in line for line in planned), result.stdout)
        self.assertFalse(any("cargo install" in line for line in result.stdout.splitlines()), result.stdout)
        self.assertEqual(self.cargo.builds(), [])
        self.assertFalse(self.cache.exists())
        self.assertFalse(self.audit_bin.exists())
        self.assert_prints_the_desired_dropin(result)
        self.assert_no_dropin()
        self.assert_service_untouched(unit_before)

    def test_dry_run_over_a_differing_dropin_plans_the_backup_and_writes_nothing(self):
        old_dropin = "[Service]\n" + self.raw_binary_line
        self.dropin_dir.mkdir()
        self.dropin.write_text(old_dropin)
        unit_before = self.unit_file.read_bytes()
        result = self.run_deploy("--dry-run")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(any(f"{self.dropin}.bak." in line for line in self.planned_lines(result)), result.stdout)
        self.assert_prints_the_desired_dropin(result)
        self.assertEqual(self.dropin.read_text(), old_dropin)
        self.assertEqual(self.dropin_backups(), [])
        self.assertEqual(sorted(self.dropin_dir.iterdir()), [self.dropin])
        self.assert_service_untouched(unit_before)

    def test_a_failed_install_stops_the_deploy_before_the_unit_and_files_nothing(self):
        unit_before = self.unit_file.read_bytes()
        self.cargo.set_fail(True)
        result = self.run_deploy()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(
            any("reify-audit-reinstall.sh failed" in line for line in self.fatal_lines(result)), result.stderr
        )
        self.assertEqual(len(self.cargo.builds()), 1)
        self.assertFalse(self.audit_bin.exists())
        self.assert_no_dropin()
        self.assert_service_untouched(unit_before)
        self.assertEqual(self.server.tool_calls(), [])

    def test_a_fresh_binary_after_the_restart_completes_the_deploy(self):
        unit_before = self.unit_file.read_bytes()
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("probe exit 0", result.stdout)
        self.assertIn("Deploy complete", result.stdout)
        self.assertEqual(self.dropin.read_text(), self.desired_dropin)
        self.assertEqual(self.unit_file.read_bytes(), unit_before)
        calls = self.systemctl_calls()
        self.assertEqual(calls.count("--user daemon-reload"), 1, calls)
        self.assertEqual(calls.count(f"--user restart {SERVICE}"), 1, calls)
        self.assertFalse(self.advisory_sentinel.exists())
        self.assertEqual(
            len(self.lines_naming(result.stdout, "REIFY_AUDIT_FRESHNESS_STRICT", "freshness=fail-open")),
            1,
            result.stdout,
        )
        warn_only_lines = self.lines_naming(result.stdout, "REIFY_AUDIT_PREDONE_WARN_ONLY")
        self.assertEqual(len(warn_only_lines), 1, result.stdout)
        self.assertIn("printed no", warn_only_lines[0])
        self.assertNotIn("refusal=", warn_only_lines[0])

    def assert_probe_reports(self, result, freshness, refusal):
        self.assertIn("probe exit 0", result.stdout)
        self.assertEqual(
            len(self.lines_naming(result.stdout, "REIFY_AUDIT_FRESHNESS_STRICT", f"freshness={freshness}")),
            1,
            result.stdout,
        )
        self.assertEqual(
            len(self.lines_naming(result.stdout, "REIFY_AUDIT_PREDONE_WARN_ONLY", f"refusal={refusal}")),
            1,
            result.stdout,
        )

    def test_the_probe_runs_under_the_services_postures_not_the_deploy_shells(self):
        self.add_unit_lines("Environment=REIFY_AUDIT_PREDONE_WARN_ONLY=1", "Environment=REIFY_AUDIT_FRESHNESS_STRICT=1")
        self.install_posture_echoing_binary()
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_probe_reports(result, freshness="strict", refusal="warn-only")
        self.assertFalse(self.advisory_sentinel.exists())

    def test_the_deploy_shells_postures_never_reach_the_probe(self):
        self.env["REIFY_AUDIT_FRESHNESS_STRICT"] = "1"
        self.env["REIFY_AUDIT_PREDONE_WARN_ONLY"] = "1"
        self.install_posture_echoing_binary()
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_probe_reports(result, freshness="fail-open", refusal="refuse")

    def test_an_unsplittable_service_environment_fails_the_deploy(self):
        self.add_unit_lines('Environment="REIFY_AUDIT_PREDONE_WARN_ONLY=1')
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(
            any(SERVICE in line and "Environment" in line for line in self.fatal_lines(result)), result.stderr
        )
        self.assertNotIn("probe exit", result.stdout)

    def test_an_unreadable_service_environment_fails_the_deploy(self):
        self.env["REIFY_AUDIT_PREDONE_WARN_ONLY"] = "1"
        (self.cargo.bin_dir / "show-value-fails").touch()
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(
            any(SERVICE in line and "Environment" in line for line in self.fatal_lines(result)), result.stderr
        )
        self.assertNotIn("probe exit", result.stdout)

    def test_an_existing_dropin_is_backed_up_and_rewritten(self):
        old_dropin = "[Service]\n" + self.raw_binary_line
        self.dropin_dir.mkdir()
        self.dropin.write_text(old_dropin)
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.dropin.read_text(), self.desired_dropin)
        backups = self.dropin_backups()
        self.assertEqual(len(backups), 1, backups)
        self.assertEqual(backups[0].read_text(), old_dropin)
        self.assertEqual(sorted(self.dropin_dir.glob("*.conf")), [self.dropin])

    def test_a_dropin_already_naming_the_wrapper_is_left_unchanged(self):
        self.dropin_dir.mkdir()
        self.dropin.write_text(self.desired_dropin)
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.dropin.read_text(), self.desired_dropin)
        self.assertEqual(self.dropin_backups(), [])

    def test_an_unmigrated_unit_refuses_before_the_install_naming_dark_factory_task_13022(self):
        self.assert_every_unmigrated_unit_refuses(PROBE_TASK_ID)

    def test_dry_run_on_an_unmigrated_unit_refuses_too(self):
        self.assert_every_unmigrated_unit_refuses("--dry-run")

    def test_a_binary_removed_after_the_restart_fails_the_deploy_on_the_first_probe(self):
        self.set_on_restart('rm -f "$REIFY_AUDIT_BIN"')
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(
            any("finds no runnable reify-audit" in line for line in self.fatal_lines(result)), result.stderr
        )
        self.assertNotIn("probe attempt", result.stdout)

    def test_a_source_change_after_the_restart_fails_the_deploy(self):
        self.set_on_restart(
            shlex.join(
                [
                    "python3",
                    str(FIXTURE_MODULE),
                    "commit",
                    str(self.ws),
                    "crates/reify-audit/src/lib.rs",
                    "pub fn audit() { /* changed after the deploy */ }\n",
                    "post-deploy source change",
                ]
            )
        )
        result = self.run_deploy(PROBE_TASK_ID)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(any("STALE after the deploy" in line for line in self.fatal_lines(result)), result.stderr)


if __name__ == "__main__":
    unittest.main()
