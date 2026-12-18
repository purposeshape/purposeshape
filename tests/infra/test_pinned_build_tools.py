#!/usr/bin/env python3
"""tests/infra/test_pinned_build_tools.py — task 12401.

Subject: the public functions of scripts/lib_pinned_build_tools.sh, the one
home of the sccache and tree-sitter-cli versions every build host installs
(scripts/setup-dev.sh calls it):
  - PINNED_SCCACHE_VERSION and PINNED_TREE_SITTER_CLI_VERSION;
  - ensure_pinned_cargo_tool <crate> <binary> <version>, the shared primitive;
  - ensure_pinned_sccache, which also restarts a running sccache.service when
    it changed the installed version;
  - ensure_pinned_tree_sitter_cli.

The pins are READ from the lib, never written here, so a pin bump is a
one-line edit in the lib.

Hermetic by construction: every run gets a scratch HOME and cwd, a minimal
environment, and PATH="<stubs>:/usr/bin:/bin" where <stubs> holds a recording
`cargo` (its `install` writes a fake tool binary into <stubs>) and a recording
`systemctl` answered from a scratch dir. Nothing reaches ~/.cargo, crates.io
or the user manager.

stdlib unittest only (tests/infra policy); run through the thin
test_pinned_build_tools.sh wrapper.
"""

import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
LIB = REPO_ROOT / "scripts" / "lib_pinned_build_tools.sh"
BASH = shutil.which("bash", path="/usr/bin:/bin") or "/bin/bash"
FUNCTIONS = ("ensure_pinned_cargo_tool", "ensure_pinned_sccache", "ensure_pinned_tree_sitter_cli")
SEMVER = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
RESTART = "systemctl --user restart sccache.service"

# Every call is logged as `<program> <args>` to one shared log, so the relative
# order of cargo and systemctl calls is observable.
#
# cargo: `install --locked --version <V> <crate>` writes an executable <binary>
# into $STUB_DIR that answers `--version` with `<binary> <V>`.
# $STUB_INSTALLED_VERSION overrides <V> (a shadowed or wrong install);
# $STUB_CARGO_FAIL=1 makes cargo exit 1 and write nothing.
CARGO_STUB = """#!/usr/bin/env bash
printf '%s\\n' "cargo $*" >> "$STUB_LOG"
[ "${STUB_CARGO_FAIL:-}" = 1 ] && exit 1
if [ "$#" -eq 5 ] && [ "$1 $2 $3" = "install --locked --version" ]; then
    case "$5" in
        tree-sitter-cli) bin=tree-sitter ;;
        *) bin="$5" ;;
    esac
    version="${STUB_INSTALLED_VERSION:-$4}"
    printf '#!/usr/bin/env bash\\necho "%s %s"\\n' "$bin" "$version" > "$STUB_DIR/$bin"
    chmod 755 "$STUB_DIR/$bin"
fi
exit 0
"""

# systemctl: sccache.service is active only while $STUB_ANSWERS/active exists;
# a restart fails while $STUB_ANSWERS/restart-fails exists.
SYSTEMCTL_STUB = """#!/usr/bin/env bash
printf '%s\\n' "systemctl $*" >> "$STUB_LOG"
case "$*" in
    "--user is-active --quiet sccache.service")
        [ -f "$STUB_ANSWERS/active" ] && exit 0
        exit 3 ;;
    "--user restart sccache.service")
        [ -f "$STUB_ANSWERS/restart-fails" ] && exit 1
        exit 0 ;;
esac
exit 0
"""


class Tool:
    def __init__(self, entry: str, crate: str, binary: str, pin_variable: str):
        self.entry = entry
        self.crate = crate
        self.binary = binary
        self.pin_variable = pin_variable

    def __repr__(self) -> str:
        return self.entry


SCCACHE = Tool("ensure_pinned_sccache", "sccache", "sccache", "PINNED_SCCACHE_VERSION")
TREE_SITTER = Tool("ensure_pinned_tree_sitter_cli", "tree-sitter-cli", "tree-sitter", "PINNED_TREE_SITTER_CLI_VERSION")
TOOLS = (SCCACHE, TREE_SITTER)


def bump_patch(version: str) -> str:
    major, minor, patch = version.split(".")
    return f"{major}.{minor}.{int(patch) + 1}"


class Fixture:
    """A scratch HOME/cwd, a stub dir first on PATH, an answers dir and one call log."""

    def __init__(self, cleanup):
        scratch = tempfile.TemporaryDirectory(prefix="test-pinned-build-tools-")
        cleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.home = self.root / "home"
        self.stubs = self.root / "stubs"
        self.answers = self.root / "answers"
        self.log = self.root / "calls.log"
        for directory in (self.home, self.stubs, self.answers):
            directory.mkdir()
        self.log.touch()
        self._executable(self.stubs / "cargo", CARGO_STUB)
        self._executable(self.stubs / "systemctl", SYSTEMCTL_STUB)

    @staticmethod
    def _executable(path: Path, text: str) -> None:
        path.write_text(text)
        path.chmod(0o755)

    def preinstall(self, binary: str, version: str) -> None:
        """A tool binary already on PATH that reports `version`."""
        self._executable(self.stubs / binary, f'#!/usr/bin/env bash\necho "{binary} {version}"\n')

    def preinstall_broken(self, binary: str, printed_version: str) -> None:
        """A tool binary whose `--version` exits non-zero, even though it prints a version."""
        self._executable(self.stubs / binary, f'#!/usr/bin/env bash\necho "{binary} {printed_version}"\nexit 1\n')

    def answer(self, name: str) -> None:
        (self.answers / name).touch()

    def env(self, **extra: str) -> dict[str, str]:
        env = {
            "PATH": f"{self.stubs}:/usr/bin:/bin",
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "STUB_LOG": str(self.log),
            "STUB_DIR": str(self.stubs),
            "STUB_ANSWERS": str(self.answers),
        }
        env.update(extra)
        return env

    def bash(self, script: str, *args: str, **extra: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [BASH, "-c", f'set -euo pipefail; source "$1"; {script}', "_", str(LIB), *args],
            env=self.env(**extra), cwd=self.root, capture_output=True, text=True, timeout=60,
        )

    def calls(self) -> list[str]:
        return self.log.read_text().splitlines()

    def cargo_calls(self) -> list[str]:
        return [call for call in self.calls() if call.startswith("cargo ")]

    def systemctl_calls(self) -> list[str]:
        return [call for call in self.calls() if call.startswith("systemctl ")]

    def reported_version(self, binary: str) -> str:
        outcome = subprocess.run(
            [binary, "--version"], env=self.env(), cwd=self.root, capture_output=True, text=True, timeout=60
        )
        if outcome.returncode != 0:
            raise AssertionError(f"`{binary} --version` exits {outcome.returncode}\n{outcome.stderr}")
        return outcome.stdout.split()[1]


def pins(test: unittest.TestCase) -> dict[str, str]:
    """The lib's two pins, read by sourcing it in a throwaway fixture."""
    fixture = Fixture(test.addCleanup)
    outcome = fixture.bash('printf "%s\\n" "$PINNED_SCCACHE_VERSION" "$PINNED_TREE_SITTER_CLI_VERSION"')
    if outcome.returncode != 0:
        raise AssertionError(f"premise: sourcing {LIB} and echoing its pins exits 0\n{outcome.stderr}")
    sccache, tree_sitter = outcome.stdout.splitlines()
    return {SCCACHE.pin_variable: sccache, TREE_SITTER.pin_variable: tree_sitter}


def install_call(crate: str, version: str) -> str:
    return f"cargo install --locked --version {version} {crate}"


def skip_if_a_real_tool_is_on_the_base_path(test: unittest.TestCase, binary: str) -> None:
    if shutil.which(binary, path="/usr/bin:/bin"):
        test.skipTest(f"a real {binary} is installed in /usr/bin or /bin, so the tool cannot be absent")


class TestSourcing(unittest.TestCase):
    def test_sourcing_defines_the_pins_and_functions_and_runs_nothing(self):
        fixture = Fixture(self.addCleanup)
        outcome = fixture.bash(
            'printf "%s\\n" "$PINNED_SCCACHE_VERSION" "$PINNED_TREE_SITTER_CLI_VERSION"; declare -F "$2" "$3" "$4"',
            *FUNCTIONS,
        )
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        lines = outcome.stdout.splitlines()
        self.assertEqual(len(lines), 5, outcome.stdout)
        for pin in lines[:2]:
            self.assertRegex(pin, SEMVER)
        self.assertEqual(lines[2:], list(FUNCTIONS))
        self.assertEqual(fixture.calls(), [], "sourcing the lib ran no cargo or systemctl")


class TestEnsurePinnedTool(unittest.TestCase):
    """Cases run for both entry points."""

    def setUp(self):
        self.pins = pins(self)

    def test_an_absent_tool_is_installed_at_the_pin(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                skip_if_a_real_tool_is_on_the_base_path(self, tool.binary)
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                outcome = fixture.bash(tool.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])
                self.assertEqual(fixture.reported_version(tool.binary), pin)

    def test_a_tool_at_another_version_is_reinstalled_at_the_pin(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                fixture.preinstall(tool.binary, bump_patch(pin))
                outcome = fixture.bash(tool.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])
                self.assertEqual(fixture.reported_version(tool.binary), pin)

    def test_a_tool_at_the_pin_is_left_alone(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                fixture.preinstall(tool.binary, pin)
                outcome = fixture.bash(tool.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [])

    def test_a_tool_whose_version_query_fails_is_reinstalled(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                # It prints the pin, but exits non-zero: the version is unreadable, not on-pin.
                fixture.preinstall_broken(tool.binary, pin)
                outcome = fixture.bash(tool.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])

    def test_an_install_that_leaves_another_version_fails_naming_it(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                fixture.preinstall(tool.binary, bump_patch(pin))
                outcome = fixture.bash(tool.entry, STUB_INSTALLED_VERSION="9.9.9")
                self.assertNotEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)
                combined = outcome.stdout + outcome.stderr
                for needle in (tool.binary, pin, "9.9.9"):
                    self.assertIn(needle, combined)

    def test_a_failing_cargo_install_fails(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                fixture.preinstall(tool.binary, bump_patch(pin))
                outcome = fixture.bash(tool.entry, STUB_CARGO_FAIL="1")
                self.assertNotEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])


class TestEnsurePinnedCargoTool(unittest.TestCase):
    def test_the_primitive_installs_exactly_the_version_it_is_given(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("demo-tool", "1.0.0")
        outcome = fixture.bash('ensure_pinned_cargo_tool "$2" "$3" "$4"', "demo-tool", "demo-tool", "4.5.6")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(fixture.cargo_calls(), [install_call("demo-tool", "4.5.6")])
        self.assertEqual(fixture.reported_version("demo-tool"), "4.5.6")


class TestSccacheServerRestart(unittest.TestCase):
    def setUp(self):
        self.pin = pins(self)[SCCACHE.pin_variable]

    def test_an_off_pin_reinstall_restarts_an_active_service_after_installing(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", bump_patch(self.pin))
        fixture.answer("active")
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        calls = fixture.calls()
        self.assertIn(RESTART, calls)
        self.assertLess(calls.index(install_call("sccache", self.pin)), calls.index(RESTART))

    def test_an_on_pin_sccache_does_not_restart_an_active_service(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", self.pin)
        fixture.answer("active")
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertNotIn(RESTART, fixture.calls())

    def test_an_off_pin_reinstall_does_not_restart_an_inactive_service(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", bump_patch(self.pin))
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertIn(install_call("sccache", self.pin), fixture.calls())
        self.assertNotIn(RESTART, fixture.calls())

    def test_a_failed_restart_warns_and_does_not_fail(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", bump_patch(self.pin))
        fixture.answer("active")
        fixture.answer("restart-fails")
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertIn(RESTART, fixture.calls())
        self.assertIn("not restarted", outcome.stdout + outcome.stderr)

    def test_the_tree_sitter_entry_point_never_calls_systemctl(self):
        tree_sitter_pin = pins(self)[TREE_SITTER.pin_variable]
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("tree-sitter", bump_patch(tree_sitter_pin))
        fixture.answer("active")
        outcome = fixture.bash(TREE_SITTER.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(fixture.systemctl_calls(), [])


if __name__ == "__main__":
    unittest.main()
