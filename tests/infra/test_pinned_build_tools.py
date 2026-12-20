#!/usr/bin/env python3
"""tests/infra/test_pinned_build_tools.py — task 12401.

Subject: the public functions of scripts/lib_pinned_build_tools.sh, the one
home of the sccache and tree-sitter-cli versions scripts/setup-dev.sh installs
on every build host (setup-dev.sh calls it):
  - PINNED_SCCACHE_VERSION and PINNED_TREE_SITTER_CLI_VERSION;
  - ensure_pinned_cargo_tool <crate> <binary> <version>, the shared primitive;
  - ensure_pinned_sccache, which also restarts an active sccache.service when
    it changed the installed version or when the running server does not
    report the pin;
  - ensure_pinned_tree_sitter_cli, which points bindgen at gcc's stdbool.h.

The pins are READ from the lib, never written here, so a pin bump is a
one-line edit in the lib.

Hermetic by construction: every run gets a scratch HOME and cwd, a minimal
environment, and PATH="<stubs>:/usr/bin:/bin" where <stubs> holds a recording
`cargo` (its `install` writes a fake tool binary into <stubs>, keeping an
install record the way cargo's tracker does) and a recording `systemctl`
answered from a scratch dir. A fake sccache hands `--show-stats` to a stub
server answered from the same dir. Nothing reaches ~/.cargo, crates.io, the
user manager or a real sccache server.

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
SERVER_QUERY = "sccache --show-stats --stats-format json"
# A hang guard for each child process, not a timing assertion. Same value as the
# sibling test_redeploy_jobserver_unit.py, so the two suites share one convention.
HANG_GUARD_S = 120
# The crate that installs each binary, where the two names differ.
CRATE_OF = {"tree-sitter": "tree-sitter-cli"}

# Every stub logs each call as `<program> <args>` to one shared log, so the
# relative order of cargo, sccache-server and systemctl calls is observable.
# Stubs are written with `#!@BASH@` filled in (no `env` hop) and use bash
# builtins where they can: each process spawn costs real time on a loaded host.
#
# A tool binary: `--version` prints `@BIN@ @VERSION@` and exits @STATUS@; any
# `--show-stats` call is handed to the sccache-server stub. Fixture.preinstall
# and the cargo stub both fill in this one template.
TOOL_TEMPLATE = r"""#!@BASH@
if [ "${1:-}" = --show-stats ]; then exec "@SERVER@" "$@"; fi
echo "@BIN@ @VERSION@"
exit @STATUS@
"""

# cargo: `install --locked --version <V> <crate>` writes <binary> from the tool
# template at <V> and records `<crate> <V>` in $STUB_RECORDS. Like cargo's
# install tracker without --force, it installs nothing when $STUB_RECORDS
# already lists `<crate> <V>` and the binary exists. Each call also logs
# BINDGEN_EXTRA_CLANG_ARGS, or <unset>, to $STUB_CARGO_ENV_LOG.
# $STUB_INSTALLED_VERSION overrides the version written (a shadowed or wrong
# install); $STUB_CARGO_FAIL=1 makes cargo exit 1 and write nothing.
CARGO_STUB = r"""#!@BASH@
printf '%s\n' "cargo $*" >> "$STUB_LOG"
printf 'BINDGEN_EXTRA_CLANG_ARGS=%s\n' "${BINDGEN_EXTRA_CLANG_ARGS-<unset>}" >> "$STUB_CARGO_ENV_LOG"
[ "${STUB_CARGO_FAIL:-}" = 1 ] && exit 1
if [ "$#" -eq 5 ] && [ "$1 $2 $3" = "install --locked --version" ]; then
    version=$4 crate=$5
    case "$crate" in
        tree-sitter-cli) bin=tree-sitter ;;
        *) bin="$crate" ;;
    esac
    recorded="" kept=()
    while read -r record_crate record_version; do
        if [ "$record_crate" = "$crate" ]; then
            recorded=$record_version
        else
            kept+=("$record_crate $record_version")
        fi
    done < "$STUB_RECORDS"
    if [ -e "$STUB_DIR/$bin" ] && [ "$recorded" = "$version" ]; then
        echo "     Ignored package \`$crate v$version\` is already installed, use --force to override" >&2
        exit 0
    fi
    IFS= read -r -d '' tool < "$STUB_TOOL_TEMPLATE" || true
    tool=${tool//@BIN@/$bin}
    tool=${tool//@VERSION@/${STUB_INSTALLED_VERSION:-$version}}
    tool=${tool//@STATUS@/0}
    printf '%s' "$tool" > "$STUB_DIR/$bin"
    chmod 755 "$STUB_DIR/$bin"
    printf '%s\n' "${kept[@]}" "$crate $version" > "$STUB_RECORDS"
fi
exit 0
"""

# sccache-server: answers `sccache --show-stats --stats-format json` the way
# sccache.service's running server would, by printing $STUB_ANSWERS/server-json.
# With no such answer it fails, as a server whose reply the client cannot read
# (another sccache's wire format, say) does.
SERVER_STUB = r"""#!@BASH@
printf '%s\n' "sccache $*" >> "$STUB_LOG"
[ "$*" = "--show-stats --stats-format json" ] || exit 2
[ -f "$STUB_ANSWERS/server-json" ] || { echo "error: failed to get stats from server" >&2; exit 2; }
IFS= read -r -d '' answer < "$STUB_ANSWERS/server-json" || true
printf '%s' "$answer"
"""

# systemctl: sccache.service is active only while $STUB_ANSWERS/active exists;
# a restart fails while $STUB_ANSWERS/restart-fails exists.
SYSTEMCTL_STUB = r"""#!@BASH@
printf '%s\n' "systemctl $*" >> "$STUB_LOG"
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
        self.cargo_env_log = self.root / "cargo-env.log"
        self.records = self.root / "cargo-records"
        self.tool_template = self.root / "tool-template"
        self.server = self.root / "sccache-server"
        for directory in (self.home, self.stubs, self.answers):
            directory.mkdir()
        for path in (self.log, self.cargo_env_log, self.records):
            path.touch()
        self._executable(self.stubs / "cargo", CARGO_STUB)
        self._executable(self.stubs / "systemctl", SYSTEMCTL_STUB)
        self._executable(self.server, SERVER_STUB)
        self.tool_template.write_text(TOOL_TEMPLATE.replace("@BASH@", BASH).replace("@SERVER@", str(self.server)))

    @staticmethod
    def _executable(path: Path, text: str) -> None:
        path.write_text(text.replace("@BASH@", BASH))
        path.chmod(0o755)

    def preinstall(self, binary: str, version: str, *, status: int = 0, recorded: str | None = None) -> None:
        """A tool binary already on PATH whose `--version` prints `version` and exits
        `status`, and which cargo's install record lists at `recorded` (default: `version`)."""
        tool = self.tool_template.read_text()
        for placeholder, value in (("@BIN@", binary), ("@VERSION@", version), ("@STATUS@", str(status))):
            tool = tool.replace(placeholder, value)
        self._executable(self.stubs / binary, tool)
        with self.records.open("a") as records:
            records.write(f"{CRATE_OF.get(binary, binary)} {recorded or version}\n")

    def answer(self, name: str) -> None:
        (self.answers / name).touch()

    def serve(self, version: str) -> None:
        """sccache.service's server answers the stats query reporting `version`."""
        self.serve_json(
            '{"stats":{"cache_hits":{"counts":{}},"cache_misses":{"counts":{}}},'
            f'"cache_location":"Local disk","version":"{version}","basedirs":[]}}'
        )

    def serve_json(self, text: str) -> None:
        (self.answers / "server-json").write_text(text + "\n")

    def env(self, **extra: str) -> dict[str, str]:
        env = {
            "PATH": f"{self.stubs}:/usr/bin:/bin",
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "STUB_LOG": str(self.log),
            "STUB_DIR": str(self.stubs),
            "STUB_ANSWERS": str(self.answers),
            "STUB_CARGO_ENV_LOG": str(self.cargo_env_log),
            "STUB_RECORDS": str(self.records),
            "STUB_TOOL_TEMPLATE": str(self.tool_template),
        }
        env.update(extra)
        return env

    def bash(self, script: str, *args: str, **extra: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [BASH, "-c", f'set -euo pipefail; source "$1"; {script}', "_", str(LIB), *args],
            env=self.env(**extra), cwd=self.root, capture_output=True, text=True, timeout=HANG_GUARD_S,
        )

    def calls(self) -> list[str]:
        return self.log.read_text().splitlines()

    def cargo_calls(self) -> list[str]:
        return [call for call in self.calls() if call.startswith("cargo ")]

    def systemctl_calls(self) -> list[str]:
        return [call for call in self.calls() if call.startswith("systemctl ")]

    def cargo_env(self) -> list[str]:
        """BINDGEN_EXTRA_CLANG_ARGS as each cargo call saw it, in call order."""
        return self.cargo_env_log.read_text().splitlines()

    def reported_version(self, binary: str) -> str:
        outcome = subprocess.run(
            [binary, "--version"], env=self.env(), cwd=self.root, capture_output=True, text=True, timeout=HANG_GUARD_S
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
                # cargo's record lists another version, so cargo really reinstalls it.
                fixture.preinstall(tool.binary, pin, status=1, recorded=bump_patch(pin))
                outcome = fixture.bash(tool.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])
                self.assertEqual(fixture.reported_version(tool.binary), pin)

    def test_an_unreadable_tool_cargo_records_at_the_pin_fails_naming_cargo_uninstall(self):
        for tool in TOOLS:
            with self.subTest(tool=tool):
                pin = self.pins[tool.pin_variable]
                fixture = Fixture(self.addCleanup)
                # cargo's record already lists the pin, so without --force it installs nothing.
                fixture.preinstall(tool.binary, pin, status=1, recorded=pin)
                outcome = fixture.bash(tool.entry)
                combined = outcome.stdout + outcome.stderr
                self.assertNotEqual(outcome.returncode, 0, combined)
                self.assertEqual(fixture.cargo_calls(), [install_call(tool.crate, pin)])
                self.assertIn(f"cargo uninstall {tool.crate}", combined)
                self.assertNotIn("shadow", combined)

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
        # Even a server answer on the pin (sccache's own answer when no server is
        # reachable) does not stop the restart a reinstall calls for.
        fixture.serve(self.pin)
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        calls = fixture.calls()
        self.assertIn(RESTART, calls)
        self.assertLess(calls.index(install_call("sccache", self.pin)), calls.index(RESTART))

    def test_an_on_pin_sccache_whose_server_reports_the_pin_does_not_restart_it(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", self.pin)
        fixture.answer("active")
        fixture.serve(self.pin)
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertIn(SERVER_QUERY, fixture.calls())
        self.assertNotIn(RESTART, fixture.calls())

    def test_an_on_pin_client_restarts_a_server_that_is_not_on_the_pin(self):
        # The client is already on the pin (an earlier run whose restart failed, or a
        # hand-run `cargo install`), but the running server is another version, or
        # its version cannot be read: the server is restarted.
        cases = {
            "server reports another version": lambda fixture: fixture.serve(bump_patch(self.pin)),
            "server query fails": lambda fixture: None,
            "server answer is not JSON": lambda fixture: fixture.serve_json("not json"),
            "server answer has no version": lambda fixture: fixture.serve_json('{"stats":{}}'),
        }
        for case, arrange in cases.items():
            with self.subTest(case=case):
                fixture = Fixture(self.addCleanup)
                fixture.preinstall("sccache", self.pin)
                fixture.answer("active")
                arrange(fixture)
                outcome = fixture.bash(SCCACHE.entry)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(fixture.cargo_calls(), [])
                calls = fixture.calls()
                self.assertIn(RESTART, calls)
                self.assertLess(calls.index(SERVER_QUERY), calls.index(RESTART))

    def test_a_rerun_after_a_failed_restart_restarts_the_old_server(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", bump_patch(self.pin))
        fixture.answer("active")
        fixture.answer("restart-fails")
        # The old server keeps running and keeps answering with its own version.
        fixture.serve(bump_patch(self.pin))
        first = fixture.bash(SCCACHE.entry)
        self.assertEqual(first.returncode, 0, first.stderr)
        (fixture.answers / "restart-fails").unlink()
        restarts_before_rerun = fixture.calls().count(RESTART)
        second = fixture.bash(SCCACHE.entry)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(fixture.calls().count(RESTART), restarts_before_rerun + 1)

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

    def test_an_inactive_service_is_not_queried(self):
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", self.pin)
        fixture.serve(bump_patch(self.pin))
        outcome = fixture.bash(SCCACHE.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertNotIn(SERVER_QUERY, fixture.calls())
        self.assertNotIn(RESTART, fixture.calls())

    def test_the_tree_sitter_entry_point_never_calls_systemctl(self):
        tree_sitter_pin = pins(self)[TREE_SITTER.pin_variable]
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("tree-sitter", bump_patch(tree_sitter_pin))
        fixture.answer("active")
        outcome = fixture.bash(TREE_SITTER.entry)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(fixture.systemctl_calls(), [])


def host_stdbool_dir() -> str:
    """The directory the lib hands bindgen, found the lib's way: the first
    stdbool.h directory `find /usr/lib/gcc` prints, or "" when there is none."""
    found = subprocess.run(
        ["find", "/usr/lib/gcc", "-name", "stdbool.h", "-printf", "%h\\n"],
        capture_output=True, text=True, timeout=HANG_GUARD_S,
    )
    lines = found.stdout.splitlines()
    return lines[0] if lines else ""


class TestBindgenIncludePath(unittest.TestCase):
    def test_only_the_tree_sitter_install_points_bindgen_at_gccs_stdbool_dir(self):
        found = pins(self)
        fixture = Fixture(self.addCleanup)
        fixture.preinstall("sccache", bump_patch(found[SCCACHE.pin_variable]))
        fixture.preinstall("tree-sitter", bump_patch(found[TREE_SITTER.pin_variable]))
        outcome = fixture.bash(f"{SCCACHE.entry}; {TREE_SITTER.entry}")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(
            fixture.cargo_calls(),
            [
                install_call(SCCACHE.crate, found[SCCACHE.pin_variable]),
                install_call(TREE_SITTER.crate, found[TREE_SITTER.pin_variable]),
            ],
        )
        stdbool_dir = host_stdbool_dir()
        expected_tree_sitter = f"-I{stdbool_dir}" if stdbool_dir else "<unset>"
        self.assertEqual(
            fixture.cargo_env(),
            ["BINDGEN_EXTRA_CLANG_ARGS=<unset>", f"BINDGEN_EXTRA_CLANG_ARGS={expected_tree_sitter}"],
        )


if __name__ == "__main__":
    unittest.main()
