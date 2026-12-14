#!/usr/bin/env python3
"""tests/infra/test_redeploy_jobserver_unit.py — task 7335.

Subject: reify-jobserver.service's one rendering site, setup-dev.sh's
sourceable library block (resolve_jobserver_dir, render_jobserver_unit), and
scripts/redeploy-jobserver-unit.sh, which re-renders the unit, restarts it and
corroborates the LIVE unit plus the balancer's published PSI path.

Hermetic by construction: every run gets a scratch HOME, a recording stub for
systemctl (and for every installer a sourced setup-dev.sh could reach) first on
PATH, a scratch REIFY_REDEPLOY_PUBLISHED_PSI_PATH, REIFY_MAIN_CHECKOUT naming a
scratch main checkout whose two jobserver scripts are executable stubs, and no
GIT_* variable. Nothing here reaches the user manager or the real
~/.config/systemd/user.

stdlib unittest only (tests/infra policy); run through the thin
test_redeploy_jobserver_unit.sh wrapper.
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SETUP_DEV = REPO_ROOT / "scripts" / "setup-dev.sh"
REDEPLOY = REPO_ROOT / "scripts" / "redeploy-jobserver-unit.sh"
UNIT = "reify-jobserver.service"
SLICE = "df-reify.slice"
SENTINEL_ENV = "REIFY_JOBSERVER_PSI_PROC_PATH=@own-slice"
PUBLISHED_PSI_PATH = "/tmp/reify-jobserver-held-back.psi-path"
LIVE_SLICE_PRESSURE = f"/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/df.slice/{SLICE}/cpu.pressure"
STUBBED_PROGRAMS = ("apt-get", "sudo", "curl", "rustup", "cargo", "systemctl")
CANARY_UNITS = ("reify-jobserver-canary.service", "reify-jobserver-canary.timer")

# One stub for every program: log the call, and for systemctl answer
# `--user show reify-jobserver.service -p <Prop> --value` from $STUB_ANSWERS/<Prop>.
# A restart publishes $STUB_ANSWERS/published as the live balancer's PSI path,
# the way the real daemon does at startup.
STUB = """#!/usr/bin/env bash
printf '%s\\n' "${0##*/} $*" >> "$STUB_LOG"
[ "${0##*/}" = systemctl ] || exit 0
if [ "$1 $2 $3 $4 $6" = "--user show reify-jobserver.service -p --value" ]; then
    cat "$STUB_ANSWERS/$5"
elif [ "$1 $2" = "--user restart" ] && [ -f "$STUB_ANSWERS/published" ]; then
    cp "$STUB_ANSWERS/published" "$REIFY_REDEPLOY_PUBLISHED_PSI_PATH"
fi
exit 0
"""

LIVE_ANSWERS = {
    "Slice": SLICE,
    "Environment": f"REIFY_JOBSERVER_TOKENS=32 {SENTINEL_ENV} LANG=C.UTF-8",
    "ActiveState": "active",
    "published": LIVE_SLICE_PRESSURE,
}


def unit_sections(text: str) -> dict[str, list[tuple[str, str]]]:
    """A systemd unit's sections as {name: [(key, value), ...]}, keeping duplicate keys
    (configparser would collapse them)."""
    sections: dict[str, list[tuple[str, str]]] = {}
    entries: list[tuple[str, str]] = []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith(("#", ";")):
            continue
        if line.startswith("[") and line.endswith("]"):
            entries = sections.setdefault(line[1:-1], [])
            continue
        key, _, value = line.partition("=")
        entries.append((key, value))
    return sections


def values(sections: dict[str, list[tuple[str, str]]], section: str, key: str) -> list[str]:
    return [value for name, value in sections.get(section, []) if name == key]


class Fixture:
    """A scratch HOME, stub PATH, answers dir and main checkout; `cleanup` registers its removal."""

    def __init__(self, cleanup):
        scratch = tempfile.TemporaryDirectory(prefix="test-redeploy-jobserver-unit-")
        cleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.home = self.root / "home"
        self.units = self.home / ".config" / "systemd" / "user"
        self.stubs = self.root / "stubs"
        self.answers = self.root / "answers"
        self.log = self.root / "calls.log"
        self.published = self.root / "held-back.psi-path"
        self.main = self.root / "main"
        for directory in (self.home, self.stubs, self.answers, self.main / "scripts"):
            directory.mkdir(parents=True)
        self.log.touch()
        for program in STUBBED_PROGRAMS:
            self._executable(self.stubs / program, STUB)
        for script in ("jobserver-balancer.py", "jobserver-canary.sh"):
            self._executable(self.main / "scripts" / script, "#!/usr/bin/env bash\nexit 0\n")
        self.answer(**LIVE_ANSWERS)

    @staticmethod
    def _executable(path: Path, text: str) -> None:
        path.write_text(text)
        path.chmod(0o755)

    def answer(self, **answers: str) -> None:
        for name, value in answers.items():
            (self.answers / name).write_text(value)

    def unpublish(self) -> None:
        (self.answers / "published").unlink()

    def env(self, **extra: str) -> dict[str, str]:
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.startswith(("GIT_", "REIFY_JOBSERVER_", "REIFY_REDEPLOY_", "REIFY_MAIN_CHECKOUT"))
        }
        env.update(
            HOME=str(self.home),
            PATH=f"{self.stubs}:{os.environ['PATH']}",
            STUB_LOG=str(self.log),
            STUB_ANSWERS=str(self.answers),
            REIFY_REDEPLOY_PUBLISHED_PSI_PATH=str(self.published),
            REIFY_MAIN_CHECKOUT=str(self.main),
        )
        env.update(extra)
        return env

    def bash(self, script: str, *args: str, **extra: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["bash", "-c", script, "_", *args],
            env=self.env(**extra), cwd=REPO_ROOT, capture_output=True, text=True, timeout=120,
        )

    def render(self) -> str:
        outcome = self.bash('source "$1"; render_jobserver_unit "$2"', str(SETUP_DEV), str(self.main))
        if outcome.returncode != 0:
            raise AssertionError(f"premise: render_jobserver_unit exits 0\n{outcome.stderr}")
        return outcome.stdout

    def redeploy(self, **extra: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["bash", str(REDEPLOY)],
            env=self.env(**extra), cwd=self.root, capture_output=True, text=True, timeout=120,
        )

    def calls(self) -> list[str]:
        return self.log.read_text().splitlines()


class TestSourcingSetupDevIsSideEffectFree(unittest.TestCase):
    def test_sourcing_defines_the_library_and_stops_before_the_installer(self):
        fixture = Fixture(self.addCleanup)
        outcome = fixture.bash(
            'source "$1" extra-arg; declare -F render_jobserver_unit resolve_jobserver_dir', str(SETUP_DEV)
        )
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stdout.splitlines(), ["render_jobserver_unit", "resolve_jobserver_dir"])
        self.assertEqual(fixture.calls(), [], "no installer program ran")


class TestRenderJobserverUnit(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.fixture = Fixture(cls.addClassCleanup)
        cls.unit = unit_sections(cls.fixture.render())

    def test_the_balancer_runs_in_the_project_slice(self):
        self.assertEqual(values(self.unit, "Service", "Slice"), [SLICE])

    def test_the_balancer_reads_its_own_slice(self):
        self.assertIn(SENTINEL_ENV, values(self.unit, "Service", "Environment"))

    def test_an_orchestrator_restart_still_reseeds_the_pools(self):
        self.assertEqual(values(self.unit, "Unit", "PartOf"), ["orchestrator-reify.service"])

    def test_execstart_names_the_given_checkout(self):
        self.assertEqual(
            values(self.unit, "Service", "ExecStart"), [f"{self.fixture.main}/scripts/jobserver-balancer.py"]
        )

    def test_start_and_stop_remove_the_published_psi_path(self):
        for key in ("ExecStartPre", "ExecStopPost"):
            with self.subTest(key=key):
                (line,) = values(self.unit, "Service", key)
                self.assertIn(PUBLISHED_PSI_PATH, line.split())


class TestRedeploy(unittest.TestCase):
    def test_a_matching_live_unit_redeploys(self):
        fixture = Fixture(self.addCleanup)
        fixture.units.mkdir(parents=True)
        canaries = {name: f"# pre-existing {name}\n" for name in CANARY_UNITS}
        for name, text in canaries.items():
            (fixture.units / name).write_text(text)

        outcome = fixture.redeploy()

        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual((fixture.units / UNIT).read_text(), fixture.render(), "one rendering site (INV-5)")
        calls = fixture.calls()
        reload, restart = "systemctl --user daemon-reload", f"systemctl --user restart {UNIT}"
        self.assertIn(reload, calls)
        self.assertIn(restart, calls)
        self.assertLess(calls.index(reload), calls.index(restart))
        for call in calls:
            with self.subTest(call=call):
                words = call.split()
                self.assertNotIn("enable", words)
                self.assertNotIn("disable", words)
                self.assertNotIn("canary", call)
        for name, text in canaries.items():
            with self.subTest(unit=name):
                self.assertEqual((fixture.units / name).read_text(), text)

    def assert_mismatch(self, outcome: subprocess.CompletedProcess, expected: str, actual: str):
        self.assertNotEqual(outcome.returncode, 0, outcome.stderr)
        lines = [line for line in outcome.stderr.splitlines() if "MISMATCH" in line]
        self.assertTrue(lines, outcome.stderr)
        self.assertTrue(any(expected in line and actual in line for line in lines), outcome.stderr)

    def test_a_unit_outside_the_project_slice_fails(self):
        fixture = Fixture(self.addCleanup)
        fixture.answer(Slice="app.slice")
        self.assert_mismatch(fixture.redeploy(), SLICE, "app.slice")

    def test_a_unit_without_the_sentinel_fails(self):
        fixture = Fixture(self.addCleanup)
        fixture.answer(Environment="REIFY_JOBSERVER_TOKENS=32")
        self.assert_mismatch(fixture.redeploy(), SENTINEL_ENV, "REIFY_JOBSERVER_TOKENS=32")

    def test_an_inactive_unit_fails(self):
        fixture = Fixture(self.addCleanup)
        fixture.answer(ActiveState="failed")
        self.assert_mismatch(fixture.redeploy(), "active", "failed")

    def test_a_balancer_reading_the_host_fails(self):
        fixture = Fixture(self.addCleanup)
        fixture.answer(published="/proc/pressure/cpu")
        self.assert_mismatch(fixture.redeploy(), f"/{SLICE}/cpu.pressure", "/proc/pressure/cpu")

    def test_a_balancer_that_never_publishes_fails(self):
        fixture = Fixture(self.addCleanup)
        fixture.unpublish()
        outcome = fixture.redeploy(REIFY_REDEPLOY_PUBLISH_WAIT_SECS="0")
        self.assert_mismatch(outcome, f"/{SLICE}/cpu.pressure", "<absent>")

    def test_the_callers_held_back_file_does_not_move_the_oracle(self):
        # The live daemon's held-back path comes from the unit, not this shell:
        # a stale publication beside an inherited one must not vouch for it.
        fixture = Fixture(self.addCleanup)
        fixture.unpublish()
        inherited = fixture.root / "inherited-held-back"
        Path(f"{inherited}.psi-path").write_text(LIVE_SLICE_PRESSURE)
        outcome = fixture.redeploy(
            REIFY_JOBSERVER_HELD_BACK_FILE=str(inherited), REIFY_REDEPLOY_PUBLISH_WAIT_SECS="0"
        )
        self.assert_mismatch(outcome, f"/{SLICE}/cpu.pressure", "<absent>")


if __name__ == "__main__":
    unittest.main()
