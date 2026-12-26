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

import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
ENGINE = REPO_ROOT / "scripts" / "harness_layout.py"
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from reify_verify.render import LD_SCRUB  # noqa: E402
VERDICT_LINE = re.compile(r"^HARNESS_LAYOUT (FAIL|WARN|PASS|SUMMARY) ")
SUMMARY_PREFIX = "HARNESS_LAYOUT SUMMARY "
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


def run(argv, cwd=None, env_overrides=None) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(arg) for arg in argv],
        cwd=cwd,
        env={**child_env(), **(env_overrides or {})},
        capture_output=True,
        text=True,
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


CRATE_SET_LIB = "tests/infra/harness-layout-lib.sh"


def crate_set_lib(crates) -> str:
    """A harness-layout-lib.sh whose harness_layout_consolidatable_crates prints `crates`."""
    return f"harness_layout_consolidatable_crates() {{\n    printf '%s\\n' {' '.join(crates)}\n}}\n"


def entry(name: str, path: str | None) -> dict[str, str]:
    return {"name": name} if path is None else {"name": name, "path": path}


class FixtureRepo:
    """A cargo workspace committed on branch main of a fresh git repo, with its consolidatable-crate lib."""

    def __init__(self, root: Path):
        self.root = root

    @classmethod
    def create(
        cls, root: Path, manifests: dict[str, str], files=(), branch="main", consolidatable=("consol",)
    ) -> "FixtureRepo":
        repo = cls(root)
        members = ", ".join(f'"{name}"' for name in manifests)
        repo.write("Cargo.toml", f'[workspace]\nresolver = "2"\nmembers = [{members}]\n')
        repo.write(CRATE_SET_LIB, crate_set_lib(consolidatable))
        for name, manifest in manifests.items():
            repo.write(f"{name}/Cargo.toml", manifest)
            repo.write(f"{name}/lib.rs")
        for path in files:
            repo.write(path)
        repo.git("init", "-q", "-b", branch)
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

    def rev(self, ref: str) -> str:
        return self.git("rev-parse", "--verify", ref).strip()

    def engine(self, subcommand: str, *args, env_overrides=None) -> subprocess.CompletedProcess:
        argv = [sys.executable, "-I", "-B", ENGINE, subcommand, *args, "--root", self.root]
        return run(argv, env_overrides=env_overrides)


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

    def assert_unavailable(self, result, file: str | None = None) -> None:
        """Exit 2 and one metadata-unavailable FAIL, naming `file` (as the engine shell-quotes it) when given."""
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assert_grammar(result)
        fails = self.fail_lines(result)
        self.assertEqual(len(fails), 1, result.stdout)
        self.assertIn(" reason=metadata-unavailable ", fails[0])
        if file is not None:
            self.assertTrue(fails[0].startswith(unavailable_prefix(file)), fails[0])


def unavailable_prefix(file: str) -> str:
    return f"HARNESS_LAYOUT FAIL crate=- unit=- file={shlex.quote(file)} reason=metadata-unavailable "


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

    def crate_set_check(self, consolidatable) -> subprocess.CompletedProcess:
        repo = FixtureRepo.create(
            self.scratch,
            {
                "consol": package_manifest("consol", autotests=False, tests=CONSOL_ENTRIES),
                "plain": package_manifest("plain"),
            },
            CONSOL_FILES,
            consolidatable=consolidatable,
        )
        result = repo.engine("check")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assert_grammar(result)
        return result

    def test_a_listed_crate_without_autotests_false_disagrees(self):
        result = self.crate_set_check(("consol", "plain"))
        self.assertEqual(
            self.fail_lines(result),
            [
                f"HARNESS_LAYOUT FAIL crate=plain unit=- file={CRATE_SET_LIB} "
                "reason=crate-set-disagrees detail=listed-not-explicit"
            ],
        )

    def test_an_autotests_false_crate_missing_from_the_set_disagrees(self):
        result = self.crate_set_check(())
        self.assertEqual(
            self.fail_lines(result),
            [
                f"HARNESS_LAYOUT FAIL crate=consol unit=- file={CRATE_SET_LIB} "
                "reason=crate-set-disagrees detail=explicit-not-listed"
            ],
        )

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


HARNESS_A = entry("harness_a", "tests/harness_a/main.rs")


def flat(name: str) -> dict[str, str]:
    return entry(name, f"tests/{name}.rs")


def flat_file(name: str) -> str:
    return f"consol/tests/{name}.rs"


def added_line(name: str, base: str, path: str | None = None) -> str:
    return (
        f"HARNESS_LAYOUT FAIL crate=consol unit={name} file={path or flat_file(name)} "
        f"reason=standalone-added base={base[:12]}"
    )


CANNOT_DERIVE = "HARNESS_LAYOUT FAIL crate=- unit=- file=- reason=cannot-derive-diff "


class TestRegistration(EngineCase):
    """BT6: the standalone set of an explicit package never grows (membership, fail closed)."""

    BASE_ENTRIES = (HARNESS_A, flat("s1"), flat("s2"), flat("s3"))
    BASE_FILES = ("consol/tests/harness_a/main.rs", *(flat_file(n) for n in ("s1", "s2", "s3")))

    def explicit_repo(self, entries=BASE_ENTRIES, files=BASE_FILES) -> FixtureRepo:
        return FixtureRepo.create(
            self.scratch,
            {
                "consol": package_manifest("consol", autotests=False, tests=entries),
                "plain": package_manifest("plain"),
            },
            files,
        )

    def on_task_branch(self, repo: FixtureRepo, consol: str, add=(), remove=()) -> None:
        repo.git("checkout", "-q", "-b", "task")
        repo.write("consol/Cargo.toml", consol)
        for path in add:
            repo.write(path)
        for path in remove:
            (repo.root / path).unlink()
        repo.commit("task")

    def registration(self, repo: FixtureRepo, *args):
        result = repo.engine("check-registration", *args)
        self.assert_grammar(result)
        return result

    def assert_added(self, result, expected: list[str]) -> None:
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(sorted(self.fail_lines(result)), sorted(expected))

    def assert_clean(self, result) -> None:
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])

    def test_an_added_and_a_renamed_standalone_red_and_a_removal_does_not(self):
        repo = self.explicit_repo()
        base = repo.rev("main")
        entries = (HARNESS_A, flat("s_renamed"), flat("s2"), flat("s_new"))
        self.on_task_branch(
            repo,
            package_manifest("consol", autotests=False, tests=entries),
            add=(flat_file("s_renamed"), flat_file("s_new"), "plain/tests/new.rs"),
            remove=(flat_file("s1"), flat_file("s3")),
        )
        self.assert_added(
            self.registration(repo), [added_line("s_new", base), added_line("s_renamed", base)]
        )

    def test_a_removal_alone_passes(self):
        repo = self.explicit_repo()
        entries = (HARNESS_A, flat("s1"), flat("s2"))
        self.on_task_branch(
            repo, package_manifest("consol", autotests=False, tests=entries), remove=(flat_file("s3"),)
        )
        self.assert_clean(self.registration(repo))

    def test_a_new_harness_unit_is_not_a_standalone(self):
        repo = self.explicit_repo()
        entries = (*self.BASE_ENTRIES, entry("harness_b", "tests/harness_b/main.rs"))
        self.on_task_branch(
            repo,
            package_manifest("consol", autotests=False, tests=entries),
            add=("consol/tests/harness_b/main.rs",),
        )
        self.assert_clean(self.registration(repo))

    def test_a_new_old_shape_root_is_a_standalone(self):
        repo = self.explicit_repo()
        base = repo.rev("main")
        entries = (*self.BASE_ENTRIES, flat("harness_c"))
        self.on_task_branch(
            repo,
            package_manifest("consol", autotests=False, tests=entries),
            add=(flat_file("harness_c"),),
        )
        self.assert_added(self.registration(repo), [added_line("harness_c", base)])

    def test_packages_on_autotests_at_both_sides_are_never_reported(self):
        repo = self.explicit_repo()
        repo.git("checkout", "-q", "-b", "task")
        repo.write("plain/tests/grown.rs")
        repo.write("plain/tests/suite/main.rs")
        repo.commit("plain grows")
        self.assert_clean(self.registration(repo))

    def transition_repo(self) -> FixtureRepo:
        return FixtureRepo.create(
            self.scratch,
            {"consol": package_manifest("consol"), "plain": package_manifest("plain")},
            ("consol/tests/harness_a/main.rs", flat_file("s1")),
        )

    def test_turning_autotests_off_with_the_same_targets_passes(self):
        repo = self.transition_repo()
        self.on_task_branch(
            repo, package_manifest("consol", autotests=False, tests=(HARNESS_A, flat("s1")))
        )
        self.assert_clean(self.registration(repo))

    def test_turning_autotests_off_and_growing_reds_the_growth_only(self):
        repo = self.transition_repo()
        base = repo.rev("main")
        self.on_task_branch(
            repo,
            package_manifest("consol", autotests=False, tests=(HARNESS_A, flat("s1"), flat("s_new"))),
            add=(flat_file("s_new"),),
        )
        self.assert_added(self.registration(repo), [added_line("s_new", base)])

    def test_turning_autotests_back_on_and_growing_reds(self):
        repo = self.explicit_repo((HARNESS_A, flat("s1")), ("consol/tests/harness_a/main.rs", flat_file("s1")))
        base = repo.rev("main")
        self.on_task_branch(
            repo,
            package_manifest("consol", tests=(HARNESS_A, flat("s1"))),
            add=(flat_file("s_new"),),
        )
        self.assert_added(self.registration(repo), [added_line("s_new", base)])

    def side_repo(self) -> FixtureRepo:
        """main and a branch `side` that adds standalone s_side; main then adds s_main at the front."""
        repo = self.explicit_repo((HARNESS_A, flat("s1")), ("consol/tests/harness_a/main.rs", flat_file("s1")))
        repo.git("checkout", "-q", "-b", "side")
        repo.write(
            "consol/Cargo.toml",
            package_manifest("consol", autotests=False, tests=(HARNESS_A, flat("s1"), flat("s_side"))),
        )
        repo.write(flat_file("s_side"))
        repo.commit("side adds s_side")
        repo.git("checkout", "-q", "main")
        return repo

    def test_during_a_merge_the_base_is_head(self):
        repo = self.side_repo()
        base = repo.rev("main")
        repo.git("merge", "-q", "--no-commit", "--no-ff", "side")
        self.assert_added(self.registration(repo), [added_line("s_side", base)])

    def merged_repo(self) -> FixtureRepo:
        repo = self.side_repo()
        repo.write(
            "consol/Cargo.toml",
            package_manifest("consol", autotests=False, tests=(flat("s_main"), HARNESS_A, flat("s1"))),
        )
        repo.write(flat_file("s_main"))
        repo.commit("main adds s_main")
        repo.git("merge", "-q", "--no-ff", "-m", "merge side", "side")
        return repo

    def test_on_a_merge_commit_the_base_is_the_first_parent(self):
        repo = self.merged_repo()
        self.assert_added(self.registration(repo), [added_line("s_side", repo.rev("HEAD^1"))])

    def test_an_explicit_base_is_honoured_over_derivation(self):
        repo = self.merged_repo()
        root = repo.git("rev-list", "--max-parents=0", "HEAD").strip()
        self.assert_added(
            self.registration(repo, "--base", root),
            [added_line("s_main", root), added_line("s_side", root)],
        )

    def assert_cannot_derive(self, result) -> None:
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        fails = self.fail_lines(result)
        self.assertEqual(len(fails), 1, result.stdout)
        self.assertTrue(fails[0].startswith(CANNOT_DERIVE), fails[0])

    def test_no_main_no_merge_cannot_derive_a_diff(self):
        repo = FixtureRepo.create(
            self.scratch,
            {"consol": package_manifest("consol", autotests=False, tests=(HARNESS_A,))},
            ("consol/tests/harness_a/main.rs",),
            branch="trunk",
        )
        self.assert_cannot_derive(self.registration(repo))

    def test_an_unresolvable_base_cannot_derive_a_diff(self):
        repo = self.explicit_repo()
        self.assert_cannot_derive(self.registration(repo, "--base", "deadbeef"))

    PATHLESS_BASE = (HARNESS_A, entry("s1", None))
    PATHLESS_FILES = ("consol/tests/harness_a/main.rs", flat_file("s1"))

    def test_a_pathless_entry_on_both_sides_is_not_an_addition(self):
        repo = self.explicit_repo(self.PATHLESS_BASE, self.PATHLESS_FILES)
        entries = (*self.PATHLESS_BASE, entry("harness_b", "tests/harness_b/main.rs"))
        self.on_task_branch(
            repo,
            package_manifest("consol", autotests=False, tests=entries),
            add=("consol/tests/harness_b/main.rs",),
        )
        self.assert_clean(self.registration(repo))

    def test_spelling_out_a_pathless_entrys_inferred_path_is_not_an_addition(self):
        repo = self.explicit_repo(self.PATHLESS_BASE, self.PATHLESS_FILES)
        self.on_task_branch(repo, package_manifest("consol", autotests=False, tests=(HARNESS_A, flat("s1"))))
        self.assert_clean(self.registration(repo))


class TestUnreadableInputs(EngineCase):
    """An input the engine cannot read exits 2 with one metadata-unavailable FAIL; nothing passes silently."""

    def fixture(self) -> FixtureRepo:
        return FixtureRepo.create(
            self.scratch,
            {"consol": package_manifest("consol", autotests=False, tests=CONSOL_ENTRIES)},
            CONSOL_FILES,
        )

    def test_a_glob_workspace_member_is_unreadable(self):
        repo = self.fixture()
        repo.write("Cargo.toml", '[workspace]\nresolver = "2"\nmembers = ["con*"]\n')
        self.assert_unavailable(repo.engine("check-registration"), "Cargo.toml")

    def test_a_malformed_tree_manifest_is_unreadable_to_both_subcommands(self):
        repo = self.fixture()
        repo.write("consol/Cargo.toml", "[package\n")
        self.assert_unavailable(repo.engine("check"))
        self.assert_unavailable(repo.engine("check-registration"), "consol/Cargo.toml")

    def test_a_missing_crate_set_lib_is_unreadable(self):
        repo = self.fixture()
        repo.git("rm", "-q", "--", CRATE_SET_LIB)
        repo.commit("no crate-set lib")
        self.assert_unavailable(repo.engine("check"), CRATE_SET_LIB)

    def test_a_git_that_cannot_run_is_unreadable(self):
        repo = self.fixture()
        empty_path = self.scratch / "empty-path"
        empty_path.mkdir()
        result = repo.engine("check-registration", env_overrides={"PATH": str(empty_path)})
        self.assert_unavailable(result, "git")


PLAIN_FILES = ("plain/tests/suite/main.rs", "plain/tests/harness_p/main.rs", "plain/tests/flat.rs")


class TestUnitCount(EngineCase):
    """Both subcommands' SUMMARY units= counts the workspace's tests/harness_*/main.rs targets and nothing else"""

    def fixture(self) -> FixtureRepo:
        return FixtureRepo.create(
            self.scratch,
            {
                "consol": package_manifest("consol", autotests=False, tests=CONSOL_ENTRIES),
                "plain": package_manifest("plain"),
            },
            (*CONSOL_FILES, *PLAIN_FILES),
        )

    def assert_units(self, result, units: int) -> None:
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])
        self.assert_grammar(result)
        self.assertEqual(summary_counts(result.stdout)["units"], units, result.stdout)

    def test_check_counts_harness_units_only(self):
        self.assert_units(self.fixture().engine("check"), 2)

    def test_check_registration_counts_the_same_units(self):
        self.assert_units(self.fixture().engine("check-registration"), 2)


NEXTEST_CONFIG = ".config/nextest.toml"
HEAVY_LIB = "scripts/heavy-test-filter-lib.sh"
FIRST_OVERRIDE = "profile.default.overrides[0].filter"


def nextest_config(*filters: str) -> str:
    """A .config/nextest.toml with one [[profile.default.overrides]] table per filter."""
    return "".join(f"[[profile.default.overrides]]\nfilter = '{text}'\n\n" for text in filters)


def heavy_lib(value: str) -> str:
    return f"export REIFY_HEAVY_NEXTEST_FILTER='{value}'\n"


def fields(line: str) -> dict[str, str]:
    """A verdict line's key=value fields, split as a shell splits them (the engine shell-quotes values)."""
    return dict(word.split("=", 1) for word in shlex.split(line) if "=" in word)


class TestStaleSelector(EngineCase):
    """BT12: no selector names a binary that does not exist (PRD §6 BT-2, contract invariant I3).

    The fixture has two autotests packages: `p`, whose one harness unit harness_x holds the
    member moved.rs, and `other`. Their targets are p, harness_x and other.
    """

    def check(self, surfaces: dict[str, str], env_overrides=None) -> subprocess.CompletedProcess:
        repo = FixtureRepo.create(
            self.scratch,
            {"p": package_manifest("p"), "other": package_manifest("other")},
            consolidatable=(),
        )
        repo.write("p/tests/harness_x/main.rs", "mod moved;\n")
        repo.write("p/tests/harness_x/moved.rs")
        for path, text in surfaces.items():
            repo.write(path, text)
        repo.commit("surfaces")
        return repo.engine("check", env_overrides=env_overrides)

    def stale(self, result, count: int) -> list[dict[str, str]]:
        """The run's FAILs as field dicts, once it exited 1 with `count` FAILs, every one stale-selector."""
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assert_grammar(result)
        fails = [fields(line) for line in self.fail_lines(result)]
        self.assertEqual(len(fails), count, result.stdout)
        for fail in fails:
            self.assertEqual(fail["reason"], "stale-selector", result.stdout)
        return fails

    def assert_clean(self, result) -> dict[str, int]:
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_grammar(result)
        self.assertEqual(self.fail_lines(result), [])
        return summary_counts(result.stdout)

    def test_a_structured_atom_naming_no_target_is_stale(self):
        result = self.check({NEXTEST_CONFIG: nextest_config("binary(gone)", "package(p) & binary(harness_x)")})
        [fail] = self.stale(result, 1)
        self.assertEqual(
            fail,
            {
                "crate": "-",
                "unit": "gone",
                "file": NEXTEST_CONFIG,
                "reason": "stale-selector",
                "rule": "structured",
                "atom": "binary(gone)",
                "key": FIRST_OVERRIDE,
            },
        )
        self.assertEqual(summary_counts(result.stdout)["structured_atoms"], 2, result.stdout)

    def test_b_a_target_of_another_package_is_stale(self):
        result = self.check({NEXTEST_CONFIG: nextest_config("package(other) & binary(harness_x)")})
        [fail] = self.stale(result, 1)
        self.assertEqual((fail["crate"], fail["unit"]), ("other", "harness_x"), fail)

    def test_c_an_atom_inside_a_parenthesised_disjunct_keeps_its_package(self):
        disjunction = "(package(p) & binary(harness_x)) | (package(p) & binary(gone))"
        result = self.check({NEXTEST_CONFIG: nextest_config(disjunction)})
        [fail] = self.stale(result, 1)
        self.assertEqual((fail["crate"], fail["unit"], fail["atom"]), ("p", "gone", "binary(gone)"), fail)

    def test_d_binary_arguments_use_nextests_name_matchers(self):
        result = self.check({NEXTEST_CONFIG: nextest_config("binary(=gone)", "package(p) & binary(harness_*)")})
        [fail] = self.stale(result, 1)
        self.assertEqual((fail["atom"], fail["key"]), ("binary(=gone)", FIRST_OVERRIDE), fail)

    def test_e_the_heavy_export_is_a_structured_surface(self):
        result = self.check({HEAVY_LIB: heavy_lib("(package(p) & binary(gone_heavy))")})
        [fail] = self.stale(result, 1)
        self.assertEqual(
            (fail["file"], fail["key"], fail["crate"], fail["unit"], fail["rule"]),
            (HEAVY_LIB, "REIFY_HEAVY_NEXTEST_FILTER", "p", "gone_heavy", "structured"),
            fail,
        )

    def test_e_an_inherited_bash_env_is_not_sourced_before_the_heavy_lib(self):
        bash_env = self.scratch / "bash_env.sh"
        bash_env.write_text("readonly REIFY_HEAVY_NEXTEST_FILTER='binary(gone)'\nexport REIFY_HEAVY_NEXTEST_FILTER\n")
        result = self.check(
            {HEAVY_LIB: heavy_lib("package(p) & binary(harness_x)")}, env_overrides={"BASH_ENV": str(bash_env)}
        )
        self.assertEqual(self.assert_clean(result)["structured_atoms"], 1, result.stdout)

    def test_f_an_unparseable_filter_is_unreadable(self):
        self.assert_unavailable(self.check({NEXTEST_CONFIG: nextest_config("(binary(gone)")}), NEXTEST_CONFIG)

    def test_f_a_heavy_lib_that_fails_to_source_is_unreadable(self):
        self.assert_unavailable(self.check({HEAVY_LIB: "exit 3\n"}), HEAVY_LIB)

    def test_f_an_empty_heavy_export_is_unreadable(self):
        self.assert_unavailable(self.check({HEAVY_LIB: heavy_lib("")}), HEAVY_LIB)

    def test_g_a_tree_without_either_surface_checks_clean(self):
        counts = self.assert_clean(self.check({}))
        self.assertEqual(counts["structured_atoms"], 0, counts)
        self.assertEqual(counts["member_stems"], 1, counts)

    def test_h_a_subtracted_package_does_not_narrow_the_scope(self):
        self.assert_clean(self.check({NEXTEST_CONFIG: nextest_config("package(p) - package(other) & binary(harness_x)")}))

    def test_i_a_negated_package_does_not_narrow_the_scope(self):
        negations = ("not package(other) & binary(harness_x)", "!package(other) & binary(harness_x)")
        self.assert_clean(self.check({NEXTEST_CONFIG: nextest_config(*negations)}))

    def test_j_a_regex_argument_keeps_its_close_paren(self):
        self.assert_clean(self.check({NEXTEST_CONFIG: nextest_config(r"package(p) & test(/^a\)b/) & binary(harness_x)")}))

    def test_k_contains_and_glob_matchers_name_a_target(self):
        self.assert_clean(self.check({NEXTEST_CONFIG: nextest_config("binary(~arness_)", "binary(#harness_?)")}))

    def test_k_a_regex_matcher_naming_no_target_is_stale(self):
        [fail] = self.stale(self.check({NEXTEST_CONFIG: nextest_config("binary(/^gone$/)")}), 1)
        self.assertEqual((fail["atom"], fail["rule"]), ("binary(/^gone$/)", "structured"), fail)

    def test_l_a_default_filter_is_a_structured_surface(self):
        [fail] = self.stale(self.check({NEXTEST_CONFIG: "[profile.ci]\ndefault-filter = 'binary(gone)'\n"}), 1)
        self.assertEqual((fail["key"], fail["atom"]), ("profile.ci.default-filter", "binary(gone)"), fail)

    def test_text_a_prose_naming_a_member_stem_is_stale(self):
        result = self.check({"scripts/run.sh": "# see binary(some_prose)\n# see binary(moved)\n"})
        [fail] = self.stale(result, 1)
        self.assertEqual(
            fail,
            {
                "crate": "-",
                "unit": "moved",
                "file": "scripts/run.sh",
                "reason": "stale-selector",
                "rule": "free-text",
                "atom": "binary(moved)",
                "line": "2",
            },
        )

    def test_text_b_a_test_target_option_naming_a_member_stem_is_stale(self):
        result = self.check({"tests/infra/run.sh": "cargo test -p p --test moved\n"})
        [fail] = self.stale(result, 1)
        self.assertEqual((fail["file"], fail["atom"], fail["rule"]), ("tests/infra/run.sh", "--test moved", "free-text"))

    def test_text_c_a_units_main_rs_contributes_no_stem(self):
        self.assert_clean(self.check({"scripts/run.sh": "cargo test -p p --test main\n# binary(main)\n"}))

    def test_text_d_a_unit_name_is_not_a_member_stem(self):
        self.assert_clean(self.check({"scripts/run.sh": "# binary(harness_x)\n"}))

    def test_text_e_the_members_own_file_is_not_scanned(self):
        self.assert_clean(self.check({"tests/infra/test_harness_layout.py": "# binary(moved)\n"}))

    def test_text_f_an_atom_a_structured_value_carries_is_judged_once(self):
        lib = f"# The heavy set selects binary(moved).\n{heavy_lib('(package(p) & binary(moved))')}"
        [fail] = self.stale(self.check({HEAVY_LIB: lib}), 1)
        self.assertEqual((fail["rule"], fail["key"], fail["crate"]), ("structured", "REIFY_HEAVY_NEXTEST_FILTER", "p"))

    def test_text_g_nextest_configs_non_filter_lines_are_free_text(self):
        [fail] = self.stale(self.check({NEXTEST_CONFIG: "# binary(moved)\n"}), 1)
        self.assertEqual((fail["file"], fail["rule"], fail["line"]), (NEXTEST_CONFIG, "free-text", "1"))


# Floors, not pins: each is re-derived by `python3 scripts/harness_layout.py check`'s
# SUMMARY line on the real checkout. `explicit` counts the crates that declare their
# test targets (`autotests = false`): every consolidatable crate does.
# `structured_atoms` counts the binary() atoms of .config/nextest.toml's filters and of
# REIFY_HEAVY_NEXTEST_FILTER (PRD §7 BT13). `member_stems` counts the tracked .rs files of
# every harness unit's directory other than main.rs, the names the free-text rule rejects.
LIVE_FLOORS = {"packages": 37, "units": 45, "explicit": 5, "structured_atoms": 18, "member_stems": 300}


def summary_counts(stdout: str) -> dict[str, int]:
    summary = stdout.splitlines()[-1]
    fields = dict(token.split("=", 1) for token in summary.removeprefix(SUMMARY_PREFIX).split())
    return {key: int(value) for key, value in fields.items() if value.isdigit()}


class TestLiveCheckout(EngineCase):
    """BT13: the real checkout passes `check`, over a non-vacuous set of packages and units."""

    def test_the_checkout_passes_check(self):
        result = run([sys.executable, "-I", "-B", ENGINE, "check"])
        sys.stdout.write(result.stdout)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.fail_lines(result), [])
        self.assert_grammar(result)
        counts = summary_counts(result.stdout)
        for key, floor in LIVE_FLOORS.items():
            self.assertGreaterEqual(counts[key], floor, f"{key} below its floor: {result.stdout}")


SECOND_NS = 10**9
SOURCE_NS = 1_700_000_000 * SECOND_NS
FRESH_NS = SOURCE_NS + 10 * SECOND_NS
LATER_NS = SOURCE_NS + 20 * SECOND_NS
UNIT_DIR = "consol/tests/harness_a"
UNIT_MAIN = f"{UNIT_DIR}/main.rs"
UNIT_MEMBER = f"{UNIT_DIR}/m.rs"
UNIT_SOURCES = (UNIT_MAIN, UNIT_MEMBER)
UNIT_FILES = ((UNIT_MAIN, "mod m;\n"), (UNIT_MEMBER, ""))
BUILD_ROOT_STAMP = ".reify-build-root"


def set_mtime(path: Path, ns: int) -> None:
    os.utime(path, ns=(ns, ns))


def write_dep_info(
    target: Path, unit: str, prerequisites, *, digest="0000000000000001", mtime_ns=FRESH_NS, closed=None
) -> Path:
    """A rustc-shaped <target>/debug/deps/<unit>-<digest>.d: the .d's own rule, the output's mirror rule,
    one empty rule per prerequisite (only the first `closed` of them, as a mid-write file is cut), then an
    env-dep comment; its mtime set to mtime_ns."""
    deps = target / "debug" / "deps"
    deps.mkdir(parents=True, exist_ok=True)
    dep_info = deps / f"{unit}-{digest}.d"
    listed = " ".join(prerequisites)
    closing = prerequisites if closed is None else prerequisites[:closed]
    lines = [f"{dep_info}: {listed}", "", f"{deps / f'{unit}-{digest}'}: {listed}", ""]
    lines += [f"{prerequisite}:" for prerequisite in closing]
    if closed is None:
        lines += ["", "# env-dep:CARGO_PKG_NAME=consol"]
    dep_info.write_text("\n".join(lines) + "\n")
    set_mtime(dep_info, mtime_ns)
    return dep_info


def dep_info_fail(reason: str, file: str, unit: str = "harness_a", dep_info: str | None = None) -> str:
    detail = "" if dep_info is None else f" dep_info={dep_info}"
    return f"HARNESS_LAYOUT FAIL crate=consol unit={unit} file={file} reason={reason}{detail}"


class DepInfoCase(EngineCase):
    """A one-unit `consol` workspace whose sources are all stamped SOURCE_NS, with an ignored target/."""

    def fixture(self, files=(), entries=CONSOL_ENTRIES, unit_files=UNIT_FILES) -> FixtureRepo:
        repo = FixtureRepo.create(
            self.scratch.resolve(),
            {"consol": package_manifest("consol", autotests=False, tests=entries)},
            CONSOL_FILES,
        )
        repo.write(".gitignore", "/target\n")
        for path, text in (*unit_files, *files):
            repo.write(path, text)
        repo.commit("unit sources")
        for path in (repo.root / "consol").rglob("*"):
            if path.is_file():
                set_mtime(path, SOURCE_NS)
        return repo

    def target(self, repo: FixtureRepo) -> Path:
        return repo.root / "target"

    def layout(self, repo: FixtureRepo, subcommand: str = "check-dep-info", *extra) -> subprocess.CompletedProcess:
        result = repo.engine(subcommand, "--target-dir", self.target(repo), *extra)
        self.assert_grammar(result)
        return result

    def left_out_file(self, *binary_ids: str) -> Path:
        """A left-out file outside the fixture repo, one binary id per line."""
        directory = tempfile.TemporaryDirectory(prefix="harness-layout-left-out-")
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "left-out.txt"
        path.write_text("".join(f"{binary_id}\n" for binary_id in binary_ids))
        return path

    def dep_info_rel(self, dep_info: Path, repo: FixtureRepo) -> str:
        return dep_info.relative_to(repo.root).as_posix()

    def assert_clean(self, result: subprocess.CompletedProcess) -> None:
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [])
        self.assertEqual(summary_counts(result.stdout)["violations"], 0, result.stdout)


class TestDepInfo(DepInfoCase):
    """BT7-BT9: check-dep-info locates each harness unit's newest complete dep-info and proves it fresh."""

    def test_a_fresh_dep_info_listing_every_member_passes(self):
        repo = self.fixture()
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        result = self.layout(repo)
        self.assert_clean(result)
        counts = summary_counts(result.stdout)
        self.assertEqual((counts["units"], counts["measured"]), (1, 1), result.stdout)

    def assert_missing(self, result: subprocess.CompletedProcess) -> None:
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [dep_info_fail("dep-info-missing", UNIT_MAIN)])
        self.assertNotIn("HARNESS_LAYOUT PASS ", result.stdout)
        self.assertNotIn("SKIP", result.stdout + result.stderr)
        hints = [line for line in result.stderr.splitlines() if line.startswith("[hint] dep-info-missing:")]
        self.assertEqual(len(hints), 1, result.stderr)
        self.assertIn("cargo nextest run --no-run -p", hints[0])
        self.assertEqual(summary_counts(result.stdout)["measured"], 0, result.stdout)

    def test_bt9_an_absent_target_dir_is_dep_info_missing(self):
        self.assert_missing(self.layout(self.fixture()))

    def test_bt9_an_empty_target_dir_is_dep_info_missing(self):
        repo = self.fixture()
        (self.target(repo) / "debug" / "deps").mkdir(parents=True)
        self.assert_missing(self.layout(repo))

    def test_a_newer_dep_info_of_another_root_is_not_the_units(self):
        repo = self.fixture()
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES, digest="0000000000000001")
        write_dep_info(
            self.target(repo), "harness_a", ("consol/tests/harness_a.rs",), digest="0000000000000002",
            mtime_ns=LATER_NS,
        )
        self.assert_clean(self.layout(repo))

    def test_a_newer_incomplete_dep_info_is_skipped(self):
        repo = self.fixture()
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES, digest="0000000000000001")
        write_dep_info(
            self.target(repo), "harness_a", (*UNIT_SOURCES, f"{UNIT_DIR}/gone.rs"),
            digest="0000000000000002", mtime_ns=LATER_NS, closed=1,
        )
        self.assert_clean(self.layout(repo))

    def test_relative_and_absolute_in_root_prerequisites_are_normalised(self):
        common = "consol/tests/common/x.rs"
        repo = self.fixture(files=((UNIT_MAIN, 'mod m;\n#[path = "../common/x.rs"]\nmod x;\n'), (common, "")))
        write_dep_info(
            self.target(repo), "harness_a",
            (UNIT_MAIN, f"{repo.root}/{UNIT_MEMBER}", f"{UNIT_DIR}/../common/x.rs"),
        )
        self.assert_clean(self.layout(repo))

    def test_a_listed_file_that_does_not_exist_is_dep_info_missing_file(self):
        repo = self.fixture()
        gone = f"{UNIT_DIR}/gone.rs"
        dep_info = write_dep_info(self.target(repo), "harness_a", (*UNIT_SOURCES, gone))
        result = self.layout(repo)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            self.fail_lines(result),
            [dep_info_fail("dep-info-missing-file", gone, dep_info=self.dep_info_rel(dep_info, repo))],
        )

    def test_bt7_stale_beats_undeclared(self):
        repo = self.fixture(files=((f"{UNIT_DIR}/extra.rs", ""),))
        dep_info = write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        set_mtime(repo.root / UNIT_MEMBER, LATER_NS)
        result = self.layout(repo)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            self.fail_lines(result),
            [dep_info_fail("dep-info-stale", UNIT_MEMBER, dep_info=self.dep_info_rel(dep_info, repo))],
        )
        self.assertNotIn("undeclared-member", result.stdout)

    def test_a_newer_data_prerequisite_is_not_stale(self):
        data = f"{UNIT_DIR}/data.ri"
        repo = self.fixture(files=((data, "part p {}\n"),))
        write_dep_info(self.target(repo), "harness_a", (*UNIT_SOURCES, data))
        set_mtime(repo.root / data, LATER_NS)
        self.assert_clean(self.layout(repo))

    def test_bt8_each_tracked_member_absent_from_dep_info_is_undeclared(self):
        orphan, gated = f"{UNIT_DIR}/orphan.rs", f"{UNIT_DIR}/gated.rs"
        repo = self.fixture(files=((UNIT_MAIN, "mod m;\n#[cfg(any())]\nmod gated;\n"), (orphan, ""), (gated, "")))
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        result = self.layout(repo)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            sorted(self.fail_lines(result)),
            sorted(dep_info_fail("undeclared-member", path) for path in (orphan, gated)),
        )
        hints = [line for line in result.stderr.splitlines() if line.startswith("[hint] undeclared-member:")]
        self.assertEqual(len(hints), 1, result.stderr)
        self.assertIn("#![cfg(", hints[0])

    def test_an_untracked_file_under_the_unit_dir_is_not_a_member(self):
        repo = self.fixture()
        repo.write(f"{UNIT_DIR}/scratch.rs", "")
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        self.assert_clean(self.layout(repo))

    def test_an_absolute_prerequisite_under_the_stamped_build_root_is_in_the_workspace(self):
        """canon_run.py builds a stamped target at the canonical path its stamp names, so a member
        rustc read by an absolute path is recorded there; the engine runs outside that mount."""
        repo = self.fixture()
        built_at = "/nonexistent-reify-canon/ws"
        self.target(repo).mkdir()
        (self.target(repo) / BUILD_ROOT_STAMP).write_text(f"{built_at}\n")
        write_dep_info(self.target(repo), "harness_a", (UNIT_MAIN, f"{built_at}/{UNIT_MEMBER}"))
        self.assert_clean(self.layout(repo))

    def test_an_unreadable_build_root_stamp_is_unreadable(self):
        repo = self.fixture()
        stamp = self.target(repo) / BUILD_ROOT_STAMP
        stamp.mkdir(parents=True)
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        self.assert_unavailable(self.layout(repo), str(stamp))

    def test_an_undecodable_dep_info_is_unreadable(self):
        repo = self.fixture()
        dep_info = write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        with dep_info.open("ab") as appended:
            appended.write(b"# \xff\xfe not UTF-8\n")
        self.assert_unavailable(self.layout(repo), str(dep_info))

    def test_a_member_the_lexer_cannot_balance_is_unreadable(self):
        repo = self.fixture(files=((UNIT_MEMBER, "/* a block comment never closed\n"),))
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        result = self.layout(repo)
        self.assert_unavailable(result, "rust lexer")
        self.assertIn(f"/{UNIT_MEMBER}: lexer state unbalanced at EOF", self.fail_lines(result)[0])

    def test_a_left_out_unit_with_no_dep_info_is_not_reported(self):
        """Task 12926: a unit the build says it did not build is skipped, and counted."""
        repo = self.fixture()
        result = self.layout(repo, "check-dep-info", "--left-out", self.left_out_file("consol::harness_a"))
        self.assert_clean(result)
        counts = summary_counts(result.stdout)
        self.assertEqual((counts["left_out"], counts["measured"]), (1, 0), result.stdout)

    def test_a_left_out_stale_unit_is_not_reported(self):
        repo = self.fixture()
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        set_mtime(repo.root / UNIT_MEMBER, LATER_NS)
        result = self.layout(repo, "check-dep-info", "--left-out", self.left_out_file("consol::harness_a"))
        self.assert_clean(result)
        self.assertEqual(summary_counts(result.stdout)["left_out"], 1, result.stdout)

    def test_a_stale_unit_not_named_still_reds(self):
        unit_b = "consol/tests/harness_b/main.rs"
        repo = self.fixture(files=((unit_b, ""),), entries=(*CONSOL_ENTRIES, unit_entry("harness_b")))
        result = self.layout(repo, "check-dep-info", "--left-out", self.left_out_file("consol::harness_a"))
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(self.fail_lines(result), [dep_info_fail("dep-info-missing", unit_b, unit="harness_b")])
        self.assertEqual(summary_counts(result.stdout)["left_out"], 1, result.stdout)

    def test_left_out_programs_that_are_no_harness_unit_are_valid_and_not_counted(self):
        """The lib and a flat test are programs too: valid ids, though no harness unit to skip."""
        repo = self.fixture()
        write_dep_info(self.target(repo), "harness_a", UNIT_SOURCES)
        result = self.layout(repo, "check-dep-info", "--left-out", self.left_out_file("consol", "consol::old"))
        self.assert_clean(result)
        counts = summary_counts(result.stdout)
        self.assertEqual((counts["left_out"], counts["measured"]), (0, 1), result.stdout)

    def test_a_left_out_id_naming_no_workspace_program_is_an_input_error(self):
        for unknown in ("consol::nope", "nopkg", "consol::bin/nope", "consol::example/x"):
            with self.subTest(unknown=unknown):
                repo = self.fixture()
                left_out = self.left_out_file("consol::harness_a", unknown)
                result = self.layout(repo, "check-dep-info", "--left-out", left_out)
                self.assert_unavailable(result, str(left_out))
                self.assertIn(unknown, self.fail_lines(result)[0])

    def test_an_empty_left_out_file_is_no_option(self):
        repo = self.fixture()
        result = self.layout(repo, "check-dep-info", "--left-out", self.left_out_file())
        self.assert_missing(result)
        self.assertEqual(summary_counts(result.stdout)["left_out"], 0, result.stdout)

    def test_measure_skips_a_left_out_unit(self):
        unit_b = "consol/tests/harness_b/main.rs"
        repo = self.fixture(files=((unit_b, ""),), entries=(*CONSOL_ENTRIES, unit_entry("harness_b")))
        write_dep_info(self.target(repo), "harness_b", (unit_b,))
        result = self.layout(repo, "measure", "--left-out", self.left_out_file("consol::harness_a"))
        self.assert_clean(result)
        self.assertEqual([line.split()[3] for line in verdicts(result, "PASS")], ["unit=harness_b"])
        self.assertEqual(summary_counts(result.stdout)["left_out"], 1, result.stdout)


CAP = 12000
CODE_LINE = "const _: u8 = 0;"


def unit_entry(name: str) -> dict[str, str]:
    return entry(name, f"tests/{name}/main.rs")


def lines(*blocks) -> str:
    return "".join(f"{line}\n" for block in blocks for line in block)


def over_cap_files(unit: str) -> tuple[tuple[str, str], ...]:
    """main.rs (`mod big;`) and big.rs: 12,001 code lines, comment- and blank-padded to 20,000 raw."""
    big = lines([CODE_LINE] * 12000, ["// padding"] * 4000, [""] * 3999)
    return ((f"consol/tests/{unit}/main.rs", "mod big;\n"), (f"consol/tests/{unit}/big.rs", big))


def near_cap_files(unit: str) -> tuple[tuple[str, str], ...]:
    """main.rs (`mod big;`) and big.rs: 11,999 code lines and 30,000 raw, 18,001 of them comments and
    the interior of a raw string literal."""
    big = lines(
        ['const S: &str = r#"'], ["interior of a raw string"] * 6001, ['"#;'],
        ["// comment", "/// doc comment", CODE_LINE] * 6000, [CODE_LINE] * 5996,
    )
    return ((f"consol/tests/{unit}/main.rs", "mod big;\n"), (f"consol/tests/{unit}/big.rs", big))


def at_cap_files(unit: str) -> tuple[tuple[str, str], ...]:
    """main.rs (`mod big;`) and big.rs: exactly CAP code lines."""
    big = lines([CODE_LINE] * (CAP - 1))
    return ((f"consol/tests/{unit}/main.rs", "mod big;\n"), (f"consol/tests/{unit}/big.rs", big))


def sources_of(files) -> tuple[str, ...]:
    return tuple(path for path, _ in files)


def verdicts(result: subprocess.CompletedProcess, verdict: str) -> list[str]:
    return [line for line in result.stdout.splitlines() if line.startswith(f"HARNESS_LAYOUT {verdict} ")]


class TestCap(DepInfoCase):
    """BT10: the cap counts lexed code lines; comments, blank lines and string interiors are not code."""

    def test_bt10_over_the_cap_fails_and_just_under_it_warns(self):
        over, near = over_cap_files("harness_a"), near_cap_files("harness_b")
        repo = self.fixture(
            files=near, entries=(*CONSOL_ENTRIES, unit_entry("harness_b")), unit_files=over
        )
        for (path, _), raw in ((over[1], 19999), (near[1], 29999)):
            self.assertEqual(len((repo.root / path).read_text().splitlines()), raw, path)
        write_dep_info(self.target(repo), "harness_a", sources_of(over))
        write_dep_info(self.target(repo), "harness_b", sources_of(near))
        result = self.layout(repo)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            self.fail_lines(result),
            [
                f"HARNESS_LAYOUT FAIL crate=consol unit=harness_a file={UNIT_MAIN} reason=exceeds-cap "
                f"code_lines=12001 cap={CAP} root_lines=1 module_lines=12000 module_files=1 "
                "external_lines=0 external_files=0 data_files=0"
            ],
        )
        self.assertEqual(
            verdicts(result, "WARN"),
            [f"HARNESS_LAYOUT WARN crate=consol unit=harness_b reason=approaching-cap code_lines=11999 cap={CAP}"],
        )
        self.assertEqual(summary_counts(result.stdout)["warnings"], 1, result.stdout)
        self.assertIn("[hint] exceeds-cap:", result.stderr)

    def test_bt10_exactly_the_cap_is_within_it_with_no_headroom(self):
        at = at_cap_files("harness_a")
        repo = self.fixture(unit_files=at)
        write_dep_info(self.target(repo), "harness_a", sources_of(at))
        check = self.layout(repo)
        self.assert_clean(check)
        self.assertEqual(
            verdicts(check, "WARN"),
            [f"HARNESS_LAYOUT WARN crate=consol unit=harness_a reason=approaching-cap code_lines={CAP} cap={CAP}"],
        )
        measured = self.layout(repo, "measure")
        self.assert_clean(measured)
        self.assertEqual(
            verdicts(measured, "PASS"),
            [
                f"HARNESS_LAYOUT PASS crate=consol unit=harness_a code_lines={CAP} cap={CAP} root_lines=1 "
                f"module_lines={CAP - 1} module_files=1 external_lines=0 external_files=0 data_files=0 headroom=0"
            ],
        )

    def test_a_warning_never_gates(self):
        near = near_cap_files("harness_a")
        repo = self.fixture(unit_files=near)
        write_dep_info(self.target(repo), "harness_a", sources_of(near))
        result = self.layout(repo)
        self.assert_clean(result)
        self.assertEqual(len(verdicts(result, "WARN")), 1, result.stdout)
        self.assertEqual(summary_counts(result.stdout)["warnings"], 1, result.stdout)


COMMON = "consol/tests/common/x.rs"
FIXTURE_DATA = "consol/tests/harness_c/fixture.ri"


def includer_main(unit: str) -> tuple[str, str]:
    return (f"consol/tests/{unit}/main.rs", '#[path = "../common/x.rs"]\nmod x;\n')


def pass_line(unit: str, code: int, root: int, external: int = 0, external_files: int = 0, data: int = 0) -> str:
    return (
        f"HARNESS_LAYOUT PASS crate=consol unit={unit} code_lines={code} cap={CAP} root_lines={root} "
        f"module_lines=0 module_files=0 external_lines={external} external_files={external_files} "
        f"data_files={data} headroom={CAP - code}"
    )


class TestMeasure(DepInfoCase):
    """BT11: a shared external .rs counts once per including unit; include_str! data is not code."""

    def fixture_with_shared_external(self) -> FixtureRepo:
        repo = self.fixture(
            files=(
                includer_main("harness_b"),
                (COMMON, lines([CODE_LINE] * 500, ["// shared helper"] * 20)),
                ("consol/tests/harness_c/main.rs", 'const FIXTURE: &str = include_str!("fixture.ri");\n'),
                (FIXTURE_DATA, lines(["part p {}"] * 5000)),
            ),
            entries=(*CONSOL_ENTRIES, unit_entry("harness_b"), unit_entry("harness_c")),
            unit_files=(includer_main("harness_a"),),
        )
        for unit in ("harness_a", "harness_b"):
            write_dep_info(
                self.target(repo), unit, (f"consol/tests/{unit}/main.rs", f"consol/tests/{unit}/../common/x.rs")
            )
        write_dep_info(self.target(repo), "harness_c", ("consol/tests/harness_c/main.rs", FIXTURE_DATA))
        return repo

    def test_bt11_measure_attributes_externals_per_unit_and_excludes_data(self):
        result = self.layout(self.fixture_with_shared_external(), "measure")
        self.assert_clean(result)
        self.assertEqual(
            verdicts(result, "PASS"),
            [
                pass_line("harness_a", 502, 2, external=500, external_files=1),
                pass_line("harness_b", 502, 2, external=500, external_files=1),
                pass_line("harness_c", 1, 1, data=1),
            ],
        )
        counts = summary_counts(result.stdout)
        self.assertEqual((counts["measured"], counts["externals"]), (3, 2), result.stdout)

    def test_check_dep_info_prints_no_pass_line(self):
        result = self.layout(self.fixture_with_shared_external())
        self.assert_clean(result)
        self.assertEqual(verdicts(result, "PASS"), [])


PLANNER = ("/usr/bin/python3", "-I", "-B", "scripts/verify.py")
PLANNED_ROLES = {"task", "merge", "background", "offline"}
ENGINE_PATH = "scripts/harness_layout.py"
LEXER_PATH = "scripts/rust_lexed_source.py"
REG_RENDER_TAIL = f"python3 -I -B {ENGINE_PATH} check-registration"
# Since task 12926 the check names the programs its debug pass left out, so it runs for a role whose
# debug pass is narrowed too.
DEP_INFO_RENDER_TAIL = (
    f"python3 -I -B {ENGINE_PATH} check-dep-info --left-out target/reify-verify/debug/left-out.txt"
)
# Ground truth, not read from the policy: the roles that check harness dep-info after their debug build.
DEP_INFO_ROLES = {"merge", "background", "task"}
DEPS_PREFLIGHT = "scripts/check-manifold-deps.sh"
PROBE_SOURCE = "crates/reify-eval/src/zz_9403_probe.rs"
PROBE_DOC = "docs/notes/zz_9403_probe.md"
PROBE_BLOB_SOURCE = "HEAD:crates/reify-eval/Cargo.toml"


def planner_env(**extra: str) -> dict[str, str]:
    """The caller's env without any REIFY_*, DF_* or GIT_* key (run_all sets REIFY_INFRA_SUITE_ACTIVE)."""
    stripped = ("REIFY_", "DF_", "GIT_")
    env = {key: value for key, value in os.environ.items() if not key.startswith(stripped)}
    env.update(extra)
    return env


def planner(args, **extra: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        [*PLANNER, *args],
        cwd=REPO_ROOT,
        env=planner_env(**extra),
        capture_output=True,
        text=True,
        check=False,
    )


def json_lines(text: str) -> list[dict]:
    return [json.loads(line) for line in text.splitlines() if line.strip()]


def plan_steps(args, **extra: str) -> list[dict]:
    result = planner([*args, "--print-plan=json"], **extra)
    if result.returncode != 0:
        raise AssertionError(f"verify.py {' '.join(args)} exited {result.returncode}: {result.stderr}")
    return [record for record in json_lines(result.stdout) if record.get("record") == "step"]


def scripts_of(command: dict):
    """Every Script node of a step's command tree."""
    if command.get("type") == "Script":
        yield command
    for value in command.values():
        if isinstance(value, dict):
            yield from scripts_of(value)
        elif isinstance(value, list):
            for item in value:
                if isinstance(item, dict):
                    yield from scripts_of(item)


def runs_engine(subcommand: str, *args: str):
    def predicate(step: dict) -> bool:
        command = step["command"]
        return (
            command.get("type") == "Script"
            and command.get("path") == ENGINE_PATH
            and command.get("args") == [subcommand, *args]
            and command.get("launcher") == "python"
        )

    return predicate


is_registration = runs_engine("check-registration")
is_dep_info_check = runs_engine("check-dep-info", "--left-out", "target/reify-verify/debug/left-out.txt")


def first_index(steps: list[dict], predicate) -> int | None:
    return next((step["index"] for step in steps if predicate(step)), None)


def runs_script(path: str, args=None):
    def predicate(step: dict) -> bool:
        return any(
            script["path"] == path and (args is None or script["args"] == args)
            for script in scripts_of(step["command"])
        )

    return predicate


class TestPlannerSeams(unittest.TestCase):
    """BT14: the planner emits check-registration wherever the old diff gate ran, before the costly poles,
    and check-dep-info right after the debug nextest pass of the roles whose pass builds every test target."""

    def roles(self) -> set[str]:
        result = planner(["--print-role-policy"])
        self.assertEqual(result.returncode, 0, result.stderr)
        return {record["role"] for record in json_lines(result.stdout) if record.get("kind") == "role"}

    def test_every_role_plans_the_registration_step_early(self):
        roles = self.roles()
        self.assertTrue(PLANNED_ROLES <= roles, roles)
        for role in sorted(roles):
            with self.subTest(role=role):
                steps = plan_steps(["all", "--scope", "all", "--profile", "both"], DF_VERIFY_ROLE=role)
                registration = [step for step in steps if is_registration(step)]
                self.assertEqual(len(registration), 1, [step["gate_path"] for step in steps])
                (step,) = registration
                self.assertEqual((step["kind"], step["phase"]), ("tool", "preflight"))
                self.assertTrue(step["render"].startswith(LD_SCRUB), step["render"])
                self.assertTrue(step["render"].endswith(REG_RENDER_TAIL), step["render"])
                deps = first_index(steps, runs_script(DEPS_PREFLIGHT))
                self.assertIsNotNone(deps)
                self.assertLess(step["index"], deps)
                for later in (
                    runs_script("scripts/verify.sh", ["psi-gate"]),
                    runs_script("tests/infra/run_all.sh"),
                ):
                    index = first_index(steps, later)
                    if index is not None:
                        self.assertLess(step["index"], index)

    def test_merge_background_and_task_plan_the_dep_info_check_right_after_the_debug_build(self):
        roles = self.roles()
        self.assertTrue(DEP_INFO_ROLES <= roles, roles)
        for role in sorted(roles):
            with self.subTest(role=role):
                steps = plan_steps(["all", "--scope", "all", "--profile", "both"], DF_VERIFY_ROLE=role)
                checks = [step for step in steps if is_dep_info_check(step)]
                if role not in DEP_INFO_ROLES:
                    self.assertEqual(checks, [])
                    continue
                self.assertEqual(len(checks), 1, [step["gate_path"] for step in steps])
                (step,) = checks
                self.assertEqual((step["kind"], step["phase"]), ("tool", "postflight"))
                self.assertTrue(step["render"].startswith(LD_SCRUB), step["render"])
                self.assertTrue(step["render"].endswith(DEP_INFO_RENDER_TAIL), step["render"])
                debug = [later["index"] for later in steps if later["phase"] == "debug_nextest_build"]
                self.assertEqual(len(debug), 1, debug)
                self.assertEqual(step["index"], debug[0] + 1)
                listing = [later["index"] for later in steps if later["phase"] == "debug_nextest_list"]
                self.assertEqual(listing, [step["index"] + 1])

    def test_a_release_only_merge_request_still_plans_the_dep_info_check(self):
        steps = plan_steps(["all", "--scope", "all", "--profile", "release"], DF_VERIFY_ROLE="merge")
        checks = [step for step in steps if is_dep_info_check(step)]
        self.assertEqual(len(checks), 1, [step["gate_path"] for step in steps])
        (step,) = checks
        debug = [later["index"] for later in steps if later["phase"] == "debug_nextest_build"]
        self.assertEqual(len(debug), 1, debug)
        self.assertEqual(step["index"], debug[0] + 1)

    def staged_plan(self, path: str) -> list[dict]:
        scratch = tempfile.TemporaryDirectory(prefix="harness-layout-index-")
        self.addCleanup(scratch.cleanup)
        index = str(Path(scratch.name) / "index")
        git = ["git", "-C", str(REPO_ROOT)]
        env = planner_env(GIT_INDEX_FILE=index)
        blob = subprocess.run(
            [*git, "rev-parse", PROBE_BLOB_SOURCE], env=env, capture_output=True, text=True, check=True
        ).stdout.strip()
        subprocess.run([*git, "read-tree", "HEAD"], env=env, capture_output=True, check=True)
        subprocess.run(
            [*git, "update-index", "--add", "--cacheinfo", f"100644,{blob},{path}"],
            env=env,
            capture_output=True,
            check=True,
        )
        return plan_steps(
            ["all", "--profile", "debug", "--scope", "staged", "--include-infra"], GIT_INDEX_FILE=index
        )

    def test_a_staged_source_change_plans_the_registration_step(self):
        steps = self.staged_plan(PROBE_SOURCE)
        self.assertEqual(sum(is_registration(step) for step in steps), 1)

    def test_a_staged_docs_change_plans_neither_static_gate(self):
        steps = self.staged_plan(PROBE_DOC)
        self.assertFalse(any(is_registration(step) for step in steps))
        self.assertIsNone(first_index(steps, runs_script(DEPS_PREFLIGHT)))

    def test_the_engine_and_the_lexer_module_require_the_full_gate(self):
        for path in (ENGINE_PATH, LEXER_PATH):
            with self.subTest(path=path):
                result = subprocess.run(
                    ["bash", "scripts/verify-pipeline-guard.sh", "requires-full-gate", path],
                    cwd=REPO_ROOT,
                    env=planner_env(),
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
