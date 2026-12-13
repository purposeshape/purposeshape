#!/usr/bin/env python3
"""
test_harness_layout.py — the member for the harness-layout engine,
scripts/harness_layout.py. The layout it enforces is specified in
docs/contributor/harness-layout-contract.md.

Each hermetic case builds a tiny cargo workspace in a git repo of its own and
runs the engine on it with `--root`. run_all.sh discovers `test_*.sh` only;
the gate runs this file through its wrapper tests/infra/test_harness_layout.sh,
which lets the engine's HARNESS_LAYOUT lines through at column 0.
"""

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
ENGINE = REPO_ROOT / "scripts" / "harness_layout.py"
VERDICT_LINE = re.compile(r"^HARNESS_LAYOUT (FAIL|WARN|PASS|SUMMARY) ")
SUMMARY_PREFIX = "HARNESS_LAYOUT SUMMARY "
# Guards against a hung child only; no test asserts on elapsed time.
CHILD_TIMEOUT_SECONDS = 600
IDENTITY = {
    "GIT_AUTHOR_NAME": "harness-layout-fixture",
    "GIT_AUTHOR_EMAIL": "harness-layout-fixture@example.invalid",
    "GIT_COMMITTER_NAME": "harness-layout-fixture",
    "GIT_COMMITTER_EMAIL": "harness-layout-fixture@example.invalid",
}
GIT_ISOLATION = ("-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false")


def child_env() -> dict[str, str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(IDENTITY)
    return env


def run(argv, cwd=None) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(arg) for arg in argv],
        cwd=cwd,
        env=child_env(),
        capture_output=True,
        text=True,
        timeout=CHILD_TIMEOUT_SECONDS,
        check=False,
    )


def package_manifest(name: str, *, autotests: bool = True, tests=(), tail: str = "") -> str:
    """A package Cargo.toml; each of `tests` is a dict of one [[test]] entry's keys, `tail` closing TOML."""
    lines = ["[package]", f'name = "{name}"', 'version = "0.1.0"', 'edition = "2021"']
    if not autotests:
        lines.append("autotests = false")
    lines += ["", "[lib]", 'path = "lib.rs"']
    for entry in tests:
        lines += ["", "[[test]]", *(f'{key} = "{value}"' for key, value in entry.items())]
    return "\n".join(lines) + "\n" + tail


def entry(name: str, path: str | None) -> dict[str, str]:
    return {"name": name} if path is None else {"name": name, "path": path}


class FixtureRepo:
    """A cargo workspace committed on branch main of a fresh git repo."""

    def __init__(self, root: Path):
        self.root = root

    @classmethod
    def create(cls, root: Path, manifests: dict[str, str], files=()) -> "FixtureRepo":
        repo = cls(root)
        members = ", ".join(f'"{name}"' for name in manifests)
        repo.write("Cargo.toml", f'[workspace]\nresolver = "2"\nmembers = [{members}]\n')
        for name, manifest in manifests.items():
            repo.write(f"{name}/Cargo.toml", manifest)
            repo.write(f"{name}/lib.rs")
        for path in files:
            repo.write(path)
        repo.git("init", "-q", "-b", "main")
        repo.commit("fixture base")
        return repo

    def write(self, rel: str, text: str = "") -> None:
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def git(self, *args) -> str:
        result = run(["git", "-C", self.root, *GIT_ISOLATION, *args])
        if result.returncode != 0:
            raise AssertionError(f"git {' '.join(args)} failed: {result.stderr}")
        return result.stdout

    def commit(self, message: str) -> None:
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", message)

    def engine(self, subcommand: str, *args) -> subprocess.CompletedProcess:
        return run([sys.executable, "-I", "-B", ENGINE, subcommand, *args, "--root", self.root])


class EngineCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="harness-layout-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)

    def assert_grammar(self, result: subprocess.CompletedProcess) -> None:
        lines = result.stdout.splitlines()
        self.assertTrue(lines, f"no stdout; stderr={result.stderr}")
        for line in lines:
            self.assertRegex(line, VERDICT_LINE)
        self.assertTrue(lines[-1].startswith(SUMMARY_PREFIX), lines[-1])

    def fail_lines(self, result: subprocess.CompletedProcess) -> list[str]:
        return [line for line in result.stdout.splitlines() if line.startswith("HARNESS_LAYOUT FAIL ")]


CONSOL_ENTRIES = (
    entry("harness_a", "tests/harness_a/main.rs"),
    entry("old", "tests/old.rs"),
)
CONSOL_FILES = ("consol/tests/harness_a/main.rs", "consol/tests/old.rs")
STRAYS = ("tests/stray.rs", "tests/harness_new/main.rs")


class TestRegistered(EngineCase):
    """BT4: every tracked tests/<f>.rs and tests/<d>/main.rs is a cargo test target."""

    def fixture(self, consol_entries=CONSOL_ENTRIES) -> FixtureRepo:
        return FixtureRepo.create(
            self.scratch,
            {
                "consol": package_manifest("consol", autotests=False, tests=consol_entries),
                "plain": package_manifest("plain"),
            },
            CONSOL_FILES,
        )

    def test_a_clean_fixture_passes(self):
        result = self.fixture().engine("check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_grammar(result)
        self.assertEqual(self.fail_lines(result), [])

    def test_an_unlisted_file_in_an_explicit_crate_is_unregistered(self):
        repo = self.fixture()
        for stray in STRAYS:
            repo.write(f"consol/{stray}")
        repo.commit("strays")
        result = repo.engine("check")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assert_grammar(result)
        self.assertEqual(
            sorted(self.fail_lines(result)),
            sorted(
                f"HARNESS_LAYOUT FAIL crate=consol unit=- file=consol/{stray} "
                "reason=unregistered-test-file"
                for stray in STRAYS
            ),
        )
        summary = result.stdout.splitlines()[-1]
        self.assertIn(" violations=2 ", f"{summary} ")
        self.assertIn(" warnings=0 ", f"{summary} ")

    def test_the_same_files_in_an_autotests_crate_are_targets(self):
        repo = self.fixture()
        for stray in STRAYS:
            repo.write(f"plain/{stray}")
        repo.commit("strays")
        result = repo.engine("check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_grammar(result)
        self.assertEqual(self.fail_lines(result), [])

    def test_an_entry_naming_an_untracked_file_is_an_orphan(self):
        repo = self.fixture((*CONSOL_ENTRIES, entry("ghost", "tests/ghost.rs")))
        result = repo.engine("check")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assert_grammar(result)
        self.assertEqual(
            self.fail_lines(result),
            [
                "HARNESS_LAYOUT FAIL crate=consol unit=ghost file=consol/tests/ghost.rs "
                "reason=orphan-test-target"
            ],
        )


def reify_scope(consolidatable: bool) -> str:
    return f"\n[package.metadata.reify-scope]\nharness_consolidatable = {str(consolidatable).lower()}\n"


def shape_line(crate: str, unit: str, detail: str, extra: str = "") -> str:
    return (
        f"HARNESS_LAYOUT FAIL crate={crate} unit={unit} file={crate}/Cargo.toml "
        f"reason=test-entry-shape detail={detail}{extra}"
    )


class TestEntryShape(EngineCase):
    """BT5: an explicit package's [[test]] entries have the shape the layout relies on."""

    def check(self, consol_entries=CONSOL_ENTRIES, consol_tail="", plain=None, files=()):
        repo = FixtureRepo.create(
            self.scratch,
            {
                "consol": package_manifest(
                    "consol", autotests=False, tests=consol_entries, tail=consol_tail
                ),
                "plain": plain or package_manifest("plain"),
            },
            (*CONSOL_FILES, *files),
        )
        result = repo.engine("check")
        self.assert_grammar(result)
        return result

    def assert_shape_fail(self, result, expected: str) -> None:
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [expected])

    def test_a_missing_path(self):
        result = self.check((*CONSOL_ENTRIES, entry("nopath", None)))
        self.assert_shape_fail(result, shape_line("consol", "nopath", "missing-path"))

    def test_b_a_name_that_is_not_the_stem(self):
        result = self.check((entry("harness_a", "tests/harness_a/main.rs"), entry("other", "tests/old.rs")))
        self.assert_shape_fail(
            result, shape_line("consol", "other", "name-mismatch", " path=tests/old.rs")
        )

    def test_c_a_unit_dir_not_named_harness(self):
        result = self.check(
            (*CONSOL_ENTRIES, entry("suite", "tests/suite/main.rs")),
            files=("consol/tests/suite/main.rs",),
        )
        self.assert_shape_fail(
            result, shape_line("consol", "suite", "unit-not-harness", " path=tests/suite/main.rs")
        )

    def test_d_a_path_of_neither_shape(self):
        result = self.check((*CONSOL_ENTRIES, entry("x", "t/x.rs")), files=("consol/t/x.rs",))
        self.assert_shape_fail(result, shape_line("consol", "x", "path-shape", " path=t/x.rs"))

    def test_e_a_scope_key_disagreeing_with_autotests_false(self):
        result = self.check(consol_tail=reify_scope(False))
        self.assert_shape_fail(
            result,
            shape_line("consol", "-", "scope-disagrees", " autotests=false harness_consolidatable=false"),
        )

    def test_f_a_scope_key_disagreeing_with_autotests_on(self):
        result = self.check(plain=package_manifest("plain", tail=reify_scope(True)))
        self.assert_shape_fail(
            result,
            shape_line("plain", "-", "scope-disagrees", " autotests=true harness_consolidatable=true"),
        )

    def test_g_no_scope_key_is_not_a_disagreement(self):
        result = self.check(consol_tail="\n[package.metadata.reify-scope]\nother = 1\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])

    def test_agreeing_scope_keys_pass(self):
        result = self.check(
            consol_tail=reify_scope(True), plain=package_manifest("plain", tail=reify_scope(False))
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])

    def test_an_autotests_package_is_not_shape_checked(self):
        odd = (
            entry("pathless", None),
            entry("w", "t/w.rs"),
            entry("suite", "tests/suite/main.rs"),
        )
        result = self.check(
            plain=package_manifest("plain", tests=odd),
            files=("plain/tests/pathless.rs", "plain/t/w.rs", "plain/tests/suite/main.rs"),
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])


if __name__ == "__main__":
    unittest.main()
