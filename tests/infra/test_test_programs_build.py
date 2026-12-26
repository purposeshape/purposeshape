#!/usr/bin/env python3
"""
test_test_programs_build.py — scripts/name-test-programs.py and
scripts/build-test-programs.py against a real cargo and nextest (task 12926,
skip-unchanged-tests α1; PRD docs/prds/v0_6/skip-unchanged-tests.md).

The gate splits each Rust test pass into naming its programs, building them
(`cargo nextest list --list-type binaries-only` over the programs' target
words), and listing and running them from the build's binaries metadata. This
member is the gate-resident proof that the split names, builds and lists
exactly what one default `cargo nextest list <selection>` does, over a tiny
offline workspace written to a tempdir:

- alpha: a lib with a test, bin `alpha-bin` with a test, and integration
  tests `common` and `only_alpha`;
- beta: a lib, an integration test `common` (alpha's name too), and bin
  `beta-extra`, which requires the feature `extra`;
- gamma: a lib only, with a dependency on alpha that only Windows builds take.

No package has a dependency outside the fixture or one this host's platform
takes, so it builds offline in seconds in its own CARGO_TARGET_DIR and
CARGO_HOME. It skips when `cargo nextest` is not on
PATH. No assertion bounds wall-clock time.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_test_programs_build.sh.
"""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
NAME_SCRIPT = REPO_ROOT / "scripts" / "name-test-programs.py"
BUILD_SCRIPT = REPO_ROOT / "scripts" / "build-test-programs.py"

FIXTURE = {
    # No debuginfo and an unoptimised release keep the fixture's compiles cheap; which targets and
    # profiles build, all the comparison reads, does not depend on either.
    "Cargo.toml": (
        '[workspace]\nmembers = ["alpha", "beta", "gamma"]\nresolver = "2"\n\n'
        "[profile.dev]\ndebug = 0\n\n[profile.release]\nopt-level = 0\n"
    ),
    "alpha/Cargo.toml": (
        '[package]\nname = "alpha"\nversion = "0.1.0"\nedition = "2021"\n\n'
        '[[bin]]\nname = "alpha-bin"\npath = "src/main.rs"\n'
    ),
    "alpha/src/lib.rs": "#[test]\nfn alpha_lib() {}\n",
    "alpha/src/main.rs": "fn main() {}\n\n#[test]\nfn alpha_bin() {}\n",
    "alpha/tests/common.rs": "#[test]\nfn alpha_common() {}\n",
    "alpha/tests/only_alpha.rs": "#[test]\nfn only_alpha() {}\n",
    "beta/Cargo.toml": (
        '[package]\nname = "beta"\nversion = "0.1.0"\nedition = "2021"\n\n'
        "[features]\nextra = []\n\n"
        '[[bin]]\nname = "beta-extra"\npath = "src/bin/beta-extra.rs"\nrequired-features = ["extra"]\n'
    ),
    "beta/src/lib.rs": "#[test]\nfn beta_lib() {}\n",
    "beta/src/bin/beta-extra.rs": "fn main() {}\n\n#[test]\nfn beta_extra() {}\n",
    "beta/tests/common.rs": "#[test]\nfn beta_common() {}\n",
    # A dependency only another platform takes: nextest's own cargo metadata, filtered to the build's
    # platform, drops it from the resolve, and an unfiltered one keeps it (TestCargoMetadata).
    "gamma/Cargo.toml": (
        '[package]\nname = "gamma"\nversion = "0.1.0"\nedition = "2021"\n\n'
        "[target.'cfg(windows)'.dependencies]\nalpha = { path = \"../alpha\" }\n"
    ),
    "gamma/src/lib.rs": "#[test]\nfn gamma_lib() {}\n",
}

SELECTIONS = {
    "workspace": ("--workspace",),
    "alpha": ("-p", "alpha"),
    "beta-extra": ("-p", "beta", "--features", "extra"),
    "workspace-release": ("--workspace", "--release"),
}

PACKAGE_FILTERS = {"alpha": "package(alpha)", "beta-extra": "package(beta)"}


def fixture_env(root: Path) -> dict[str, str]:
    env = dict(os.environ)
    for name in ("RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER", "CARGO_BUILD_TARGET_DIR", "CARGO_TARGET_DIR"):
        env.pop(name, None)
    env.update(
        CARGO_HOME=str(root / "cargo-home"),
        CARGO_TARGET_DIR=str(root / "target"),
        CARGO_NET_OFFLINE="true",
        CARGO_TERM_COLOR="never",
        NEXTEST_HIDE_PROGRESS_BAR="1",
    )
    return env


def listed(listing: dict) -> tuple[dict[str, frozenset[str]], frozenset[str]]:
    """A listing's filter-matching test names per binary id, and its binary paths."""
    suites = listing["rust-suites"]
    matched = {
        binary_id: frozenset(
            name for name, case in suite["testcases"].items() if case["filter-match"]["status"] == "matches"
        )
        for binary_id, suite in suites.items()
    }
    return matched, frozenset(suite["binary-path"] for suite in suites.values())


class Fixture:
    """The one fixture workspace every test here shares, written and locked once (setUpModule)."""

    root: Path
    workspace: Path
    env: dict[str, str]
    splits: dict[str, dict[str, Path]] = {}
    old_listings: dict[str, dict] = {}


def setUpModule():
    scratch = tempfile.mkdtemp(prefix="test-programs-build.")
    unittest.addModuleCleanup(shutil.rmtree, scratch, True)
    Fixture.root = Path(scratch)
    Fixture.workspace = Fixture.root / "ws"
    Fixture.env = fixture_env(Fixture.root)
    (Fixture.root / "cargo-home").mkdir()
    probe = subprocess.run(
        ["cargo", "nextest", "--version"], env=Fixture.env, cwd=Fixture.root, capture_output=True, text=True
    )
    if probe.returncode != 0:
        raise unittest.SkipTest(f"cargo nextest is not available: {probe.stderr.strip()[:200]}")
    for relative, text in FIXTURE.items():
        path = Fixture.workspace / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    FixtureWorkspace.cargo(["generate-lockfile", "--offline"])


class FixtureWorkspace(unittest.TestCase):
    """Runs the scripts and cargo in the shared fixture. A selection's split and old listing are made once."""

    @staticmethod
    def run_in_fixture(argv: list[str]) -> subprocess.CompletedProcess:
        return subprocess.run(argv, env=Fixture.env, cwd=Fixture.workspace, capture_output=True, text=True)

    @staticmethod
    def cargo(args: list[str]) -> subprocess.CompletedProcess:
        outcome = FixtureWorkspace.run_in_fixture(["cargo", *args])
        if outcome.returncode != 0:
            raise AssertionError(f"cargo {' '.join(args)} exited {outcome.returncode}:\n{outcome.stderr}")
        return outcome

    @property
    def root(self) -> Path:
        return Fixture.root

    @property
    def workspace(self) -> Path:
        return Fixture.workspace

    def files(self, tag: str) -> dict[str, Path]:
        directory = self.root / "pass" / tag
        directory.mkdir(parents=True, exist_ok=True)
        return {
            name: directory / file
            for name, file in (
                ("programs", "programs.txt"),
                ("left_out", "left-out.txt"),
                ("binaries", "binaries.json"),
                ("cargo_metadata", "cargo-metadata.json"),
            )
        }

    def name(self, files: dict[str, Path], selection: tuple[str, ...]) -> subprocess.CompletedProcess:
        return self.run_in_fixture(
            [
                "python3",
                "-I",
                "-B",
                str(NAME_SCRIPT),
                "--programs",
                str(files["programs"]),
                "--left-out",
                str(files["left_out"]),
                "--",
                *selection,
            ]
        )

    def build(self, files: dict[str, Path], selection: tuple[str, ...]) -> subprocess.CompletedProcess:
        return self.run_in_fixture(
            [
                "python3",
                "-I",
                "-B",
                str(BUILD_SCRIPT),
                "--programs",
                str(files["programs"]),
                "--binaries-metadata",
                str(files["binaries"]),
                "--cargo-metadata",
                str(files["cargo_metadata"]),
                "--",
                *selection,
            ]
        )

    def reuse(self, files: dict[str, Path], subcommand: str, *args: str) -> subprocess.CompletedProcess:
        return self.run_in_fixture(
            [
                "cargo",
                "nextest",
                subcommand,
                "--binaries-metadata",
                str(files["binaries"]),
                "--cargo-metadata",
                str(files["cargo_metadata"]),
                *args,
            ]
        )

    def split(self, tag: str, selection: tuple[str, ...]) -> dict[str, Path]:
        """Name and build `selection`'s programs once; every later call reads the same files."""
        if tag in Fixture.splits:
            return Fixture.splits[tag]
        files = self.files(tag)
        named = self.name(files, selection)
        self.assertEqual(named.returncode, 0, named.stdout + named.stderr)
        built = self.build(files, selection)
        self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
        Fixture.splits[tag] = files
        return files

    def split_listing(self, files: dict[str, Path], *args: str) -> dict:
        listing = self.reuse(files, "list", *args, "--message-format", "json")
        self.assertEqual(listing.returncode, 0, listing.stderr)
        return json.loads(listing.stdout)

    def old_listing(self, selection: tuple[str, ...]) -> dict:
        key = " ".join(selection)
        if key not in Fixture.old_listings:
            outcome = self.cargo(["nextest", "list", *selection, "--message-format", "json"])
            Fixture.old_listings[key] = json.loads(outcome.stdout)
        return Fixture.old_listings[key]


class TestSplitListsWhatTheOldListingLists(FixtureWorkspace):
    """The split's listing selects the same tests from the same binaries as one default listing."""

    def test_every_selection(self):
        for tag, selection in SELECTIONS.items():
            with self.subTest(selection=tag):
                old_tests, old_paths = listed(self.old_listing(selection))
                files = self.split(tag, selection)
                split_tests, split_paths = listed(self.split_listing(files))
                self.assertEqual(split_tests, old_tests)
                self.assertEqual(split_paths, old_paths)
                self.assertTrue(old_tests, "the old listing selected nothing: the comparison proves nothing")

    def test_a_package_filter_selects_the_same_set(self):
        for tag, expression in PACKAGE_FILTERS.items():
            selection = SELECTIONS[tag]
            with self.subTest(selection=tag):
                old_tests, _ = listed(self.old_listing(selection))
                files = self.split(tag, selection)
                filtered, _ = listed(self.split_listing(files, "-E", expression))
                self.assertEqual(
                    {binary: tests for binary, tests in filtered.items() if tests},
                    {binary: tests for binary, tests in old_tests.items() if tests},
                )

    def test_the_shared_test_name_is_built_for_both_packages(self):
        files = self.split("workspace", SELECTIONS["workspace"])
        tests, _ = listed(self.split_listing(files))
        self.assertEqual(tests["alpha::common"], {"alpha_common"})
        self.assertEqual(tests["beta::common"], {"beta_common"})
        self.assertNotIn("beta::bin/beta-extra", tests)

    def test_the_feature_pass_builds_its_required_features_bin(self):
        files = self.split("beta-extra", SELECTIONS["beta-extra"])
        tests, _ = listed(self.split_listing(files))
        self.assertEqual(tests["beta::bin/beta-extra"], {"beta_extra"})

    def test_left_out_names_the_other_packages_programs(self):
        files = self.split("alpha", SELECTIONS["alpha"])
        self.assertEqual(
            files["left_out"].read_text(encoding="utf-8").splitlines(),
            ["beta", "beta::common", "gamma"],
        )
        self.assertEqual(
            files["programs"].read_text(encoding="utf-8").splitlines(),
            ["alpha", "alpha::bin/alpha-bin", "alpha::common", "alpha::only_alpha"],
        )

    def test_a_run_whose_filter_matches_nothing_exits_4(self):
        files = self.split("alpha", SELECTIONS["alpha"])
        outcome = self.reuse(files, "run", "-E", "test(=no_such_test)")
        self.assertEqual(outcome.returncode, 4, outcome.stderr)


class TestCargoMetadata(FixtureWorkspace):
    """The cargo metadata the build writes is the one nextest computes for itself.

    nextest's own call, read from an strace of `cargo nextest list` (task 12926,
    docs/notes/nextest-split-pass-comparison.md), is `cargo metadata --format-version=1
    --all-features --filter-platform <the build's target triple>`, so the listing and run read
    the package graph the old single command read.
    """

    def test_it_is_filtered_to_the_platform_the_build_targeted(self):
        files = self.split("workspace", SELECTIONS["workspace"])
        metadata = json.loads(files["cargo_metadata"].read_text(encoding="utf-8"))
        binaries = json.loads(files["binaries"].read_text(encoding="utf-8"))
        gamma = next(package["id"] for package in metadata["packages"] if package["name"] == "gamma")
        node = next(node for node in metadata["resolve"]["nodes"] if node["id"] == gamma)
        self.assertEqual(node["deps"], [], "gamma's Windows-only dependency is in the resolve")
        self.assertEqual(len(binaries["rust-build-meta"]["target-platforms"]), 1)


class TestBuildRefusals(FixtureWorkspace):
    """The build script fails loudly, and leaves no binaries or cargo metadata a later step could read."""

    def test_an_empty_programs_file_is_refused_by_name(self):
        files = self.files("empty")
        files["programs"].write_text("", encoding="utf-8")
        outcome = self.build(files, SELECTIONS["workspace"])
        self.assertNotEqual(outcome.returncode, 0)
        self.assertIn(str(files["programs"]), outcome.stderr)
        self.assertFalse(files["binaries"].exists())

    def test_a_program_no_target_builds_is_refused_by_name(self):
        files = self.files("nonexistent")
        files["programs"].write_text("alpha\nalpha::nonexistent\n", encoding="utf-8")
        outcome = self.build(files, SELECTIONS["alpha"])
        self.assertNotEqual(outcome.returncode, 0)
        self.assertIn("nonexistent", outcome.stderr)
        self.assertFalse(files["binaries"].exists())
        self.assertFalse(files["cargo_metadata"].exists())

    def test_a_program_named_but_not_built_is_refused_by_name(self):
        """`--test common` builds alpha's and beta's `common`, never gamma's, so the check names it."""
        files = self.files("not-built")
        files["programs"].write_text("alpha::common\ngamma::common\n", encoding="utf-8")
        outcome = self.build(files, SELECTIONS["workspace"])
        self.assertNotEqual(outcome.returncode, 0)
        self.assertIn("gamma::common", outcome.stderr)
        self.assertFalse(files["binaries"].exists())
        self.assertFalse(files["cargo_metadata"].exists())

    def test_a_failed_build_leaves_no_earlier_output(self):
        files = self.split("broken", SELECTIONS["workspace"])
        self.assertTrue(files["binaries"].exists() and files["cargo_metadata"].exists())
        gamma = self.workspace / "gamma" / "src" / "lib.rs"
        original = gamma.read_text(encoding="utf-8")
        gamma.write_text(original + "\nfn broken( {\n", encoding="utf-8")
        try:
            outcome = self.build(files, SELECTIONS["workspace"])
        finally:
            gamma.write_text(original, encoding="utf-8")
        self.assertNotEqual(outcome.returncode, 0)
        self.assertFalse(files["binaries"].exists())
        self.assertFalse(files["cargo_metadata"].exists())

    def test_an_unknown_selection_word_is_a_usage_error(self):
        files = self.files("usage")
        outcome = self.name(files, ("--workspace", "--bogus"))
        self.assertEqual(outcome.returncode, 2, outcome.stderr)
        self.assertIn("--bogus", outcome.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
