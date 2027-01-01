#!/usr/bin/env python3
"""
test_test_programs_build.py — scripts/name-test-programs.py,
scripts/build-test-programs.py and scripts/describe-test-programs.py against a
real cargo and nextest (tasks 12926 and 12928, skip-unchanged-tests α1 and β1;
PRD docs/prds/v0_6/skip-unchanged-tests.md).

The gate splits each Rust test pass into naming its programs, building them
(`cargo nextest list --list-type binaries-only` over the programs' target
words), and listing and running them from the build's binaries metadata. This
member is the gate-resident proof that the split names, builds and lists
exactly what one default `cargo nextest list <selection>` does, over a tiny
offline workspace written to a tempdir:

- alpha: a lib with a test that depends on beta, bin `alpha-bin` with a test,
  integration tests `common` (which embeds beta/data/shared.txt) and
  `only_alpha`, and the harness unit `harness_topic` with a `mod part;` member;
- beta: a lib that embeds src/extra.txt under the feature `extra`, an
  integration test `common` (alpha's name too), bin `beta-extra`, which
  requires `extra`, and a build script declaring build.rs, data/ and BETA_KNOB;
- gamma: a lib only, with a dependency on alpha that only Windows builds take.

The run then goes through reify's own target runner under the test-unit cache's
stand-in client (task 12929, β2), so its prefix is shown on what nextest really
sets and does.

After a pass is named, built and listed, describe-test-programs.py writes its
begin and open documents (A8.4); the fixture carries stand-ins for reify's
launch files, so the documents describe a checkout laid out like reify.

No package has a dependency outside the fixture or one this host's platform
takes, so it builds offline in seconds in its own CARGO_TARGET_DIR and
CARGO_HOME, its target dir inside the workspace as reify's is. It skips when
`cargo nextest` is not on PATH. No assertion bounds wall-clock time.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_test_programs_build.sh.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
import xml.etree.ElementTree as ElementTree
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
RUNNER = REPO_ROOT / ".cargo" / "run-with-occt.sh"
NAME_SCRIPT = REPO_ROOT / "scripts" / "name-test-programs.py"
BUILD_SCRIPT = REPO_ROOT / "scripts" / "build-test-programs.py"
DESCRIBE_SCRIPT = REPO_ROOT / "scripts" / "describe-test-programs.py"
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from units_client_stand_in import StandIn  # noqa: E402

import harness_layout  # noqa: E402
import rust_lexed_source  # noqa: E402
from canon_run import STAMP_NAME  # noqa: E402
from reify_verify import programs, testcounts, testunits  # noqa: E402
from reify_verify.attestation import TestCounts  # noqa: E402

# The fixture sits outside the repo, where rustup would pick each host's floating default. Cargo's
# target layout and records are its version's own (1.98 builds test binaries in deps/, 1.100 does
# not), so the fixture builds with the toolchain the gate's passes build with.
PINNED_RUST_CHANNEL = tomllib.loads((REPO_ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"))["toolchain"]["channel"]

LAUNCH_FILES = [".cargo/config.toml", ".cargo/run-with-occt.sh", "scripts/lib_native_ld_path.sh"]
OPEN_ONLY_KEYS = {"path", "tests", "inputs", "input_dirs", "input_env"}
CANON_ROOT = "/canon-root-never-read/ws"

FIXTURE = {
    # No debuginfo and an unoptimised release keep the fixture's compiles cheap; which targets and
    # profiles build, all the comparison reads, does not depend on either.
    "Cargo.toml": (
        '[workspace]\nmembers = ["alpha", "beta", "gamma"]\nresolver = "2"\n\n'
        "[profile.dev]\ndebug = 0\n\n[profile.release]\nopt-level = 0\n"
    ),
    "alpha/Cargo.toml": (
        '[package]\nname = "alpha"\nversion = "0.1.0"\nedition = "2021"\n\n'
        '[dependencies]\nbeta = { path = "../beta" }\n\n'
        '[[bin]]\nname = "alpha-bin"\npath = "src/main.rs"\n'
    ),
    "alpha/src/lib.rs": "pub use beta::BETA;\n\n#[test]\nfn alpha_lib() {}\n",
    "alpha/src/main.rs": "fn main() {}\n\n#[test]\nfn alpha_bin() {}\n",
    # An input embedded from another package: only dep-info names it (A8.4 inputs).
    "alpha/tests/common.rs": (
        'const SHARED: &str = include_str!("../../beta/data/shared.txt");\n\n'
        "#[test]\nfn alpha_common() {\n    assert!(!SHARED.is_empty());\n}\n"
    ),
    "alpha/tests/only_alpha.rs": "#[test]\nfn only_alpha() {}\n",
    "alpha/tests/harness_topic/main.rs": "mod part;\n",
    "alpha/tests/harness_topic/part.rs": "#[test]\nfn harness_part() {}\n",
    "beta/Cargo.toml": (
        '[package]\nname = "beta"\nversion = "0.1.0"\nedition = "2021"\n\n'
        "[features]\nextra = []\n\n"
        '[[bin]]\nname = "beta-extra"\npath = "src/bin/beta-extra.rs"\nrequired-features = ["extra"]\n'
    ),
    "beta/build.rs": (
        "fn main() {\n"
        '    println!("cargo:rerun-if-changed=build.rs");\n'
        '    println!("cargo:rerun-if-changed=data");\n'
        '    println!("cargo:rerun-if-env-changed=BETA_KNOB");\n'
        "}\n"
    ),
    "beta/data/shared.txt": "shared\n",
    "beta/data/more/note.txt": "note\n",
    # Built only with `extra`: one crate, two builds side by side, and only one names this file.
    "beta/src/extra.txt": "extra\n",
    "beta/src/lib.rs": (
        'pub const BETA: &str = "beta";\n\n'
        '#[cfg(feature = "extra")]\npub const EXTRA: &str = include_str!("extra.txt");\n\n'
        "#[test]\nfn beta_lib() {}\n"
    ),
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

# Stand-ins for reify's launch files and native lock, so a document describes a checkout laid out
# like reify. The config names no static library and sets no runner, so no build or listing changes.
STAND_INS = {
    ".cargo/config.toml": "# fixture stand-in for reify's .cargo/config.toml: no static library, no runner\n",
    ".cargo/run-with-occt.sh": (REPO_ROOT / ".cargo" / "run-with-occt.sh"),
    "scripts/lib_native_ld_path.sh": (REPO_ROOT / "scripts" / "lib_native_ld_path.sh"),
    "environment.linux-64.lock": "",
}
NEXTEST_CONFIG = '[profile.default]\ndefault-filter = "all()"\n'


def fixture_env(root: Path) -> dict[str, str]:
    env = dict(os.environ)
    for name in ("RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER", "CARGO_BUILD_TARGET_DIR", "CARGO_TARGET_DIR"):
        env.pop(name, None)
    env.pop("BETA_KNOB", None)
    env.update(
        RUSTUP_TOOLCHAIN=PINNED_RUST_CHANNEL,
        CARGO_HOME=str(root / "cargo-home"),
        CARGO_TARGET_DIR=str(root / "ws" / "target"),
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
    for relative, source in STAND_INS.items():
        path = Fixture.workspace / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(source, Path):
            shutil.copy(source, path)
        else:
            path.write_text(source, encoding="utf-8")
    (Fixture.root / "nextest-config.toml").write_text(NEXTEST_CONFIG, encoding="utf-8")
    FixtureWorkspace.cargo(["generate-lockfile", "--offline"])


class FixtureWorkspace(unittest.TestCase):
    """Runs the scripts and cargo in the shared fixture. A selection's split and old listing are made once."""

    # What a class adds to the fixture's environment, for every command it runs.
    extra_env: dict[str, str] = {}

    @classmethod
    def run_in_fixture(cls, argv: list[str]) -> subprocess.CompletedProcess:
        env = {**Fixture.env, **cls.extra_env}
        return subprocess.run(argv, env=env, cwd=Fixture.workspace, capture_output=True, text=True)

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
                ("run_args", "run-args.txt"),
                ("binaries", "binaries.json"),
                ("cargo_metadata", "cargo-metadata.json"),
                ("tests", "tests.json"),
                ("begin", "begin.json"),
                ("open", "open.json"),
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
                "--run-args",
                str(files["run_args"]),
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

    def describe_begin(self, files: dict[str, Path], selection: tuple[str, ...], config: Path,
                       *options: str) -> subprocess.CompletedProcess:
        return self.run_in_fixture(
            ["python3", "-I", "-B", str(DESCRIBE_SCRIPT), "begin", "--pass", "debug",
             "--programs", str(files["programs"]), "--document", str(files["begin"]),
             "--config-file", str(config), *options, "--", *selection]
        )

    def describe_open(self, files: dict[str, Path]) -> subprocess.CompletedProcess:
        return self.run_in_fixture(
            ["python3", "-I", "-B", str(DESCRIBE_SCRIPT), "open", "--begin", str(files["begin"]),
             "--binaries-metadata", str(files["binaries"]), "--cargo-metadata", str(files["cargo_metadata"]),
             "--tests", str(files["tests"]), "--document", str(files["open"])]
        )

    def assert_no_open_document(self, files: dict[str, Path], outcome: subprocess.CompletedProcess, named: str):
        """open exited 0, wrote nothing, and said why in one line holding `named`."""
        self.assertEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)
        self.assertFalse(files["open"].exists())
        lines = (outcome.stdout + outcome.stderr).splitlines()
        self.assertEqual(len(lines), 1, lines)
        self.assertIn(named, lines[0])

    def described(self, tag: str, selection: tuple[str, ...]) -> tuple[dict[str, Path], dict, dict]:
        """Name, build and list `selection`'s pass (once), then describe it: (files, begin, open)."""
        files = self.split(tag, selection)
        files["tests"].write_text(json.dumps(self.split_listing(files)), encoding="utf-8")
        began = self.describe_begin(files, selection, self.root / "nextest-config.toml")
        self.assertEqual(began.returncode, 0, began.stdout + began.stderr)
        self.assertTrue(files["begin"].is_file(), began.stdout + began.stderr)
        opened = self.describe_open(files)
        self.assertEqual(opened.returncode, 0, opened.stdout + opened.stderr)
        self.assertTrue(files["open"].is_file(), opened.stdout + opened.stderr)
        return (files, json.loads(files["begin"].read_text(encoding="utf-8")),
                json.loads(files["open"].read_text(encoding="utf-8")))

    def old_listing(self, selection: tuple[str, ...]) -> dict:
        key = " ".join(selection)
        if key not in Fixture.old_listings:
            outcome = self.cargo(["nextest", "list", *selection, "--message-format", "json"])
            Fixture.old_listings[key] = json.loads(outcome.stdout)
        return Fixture.old_listings[key]


class TestFixtureToolchain(FixtureWorkspace):
    """The premise of every test here: the fixture is built as the gate's passes are."""

    def test_the_fixture_builds_with_the_pinned_toolchain(self):
        for tool in ("cargo", "rustc"):
            with self.subTest(tool=tool):
                version = self.run_in_fixture([tool, "--version"])
                self.assertEqual(version.returncode, 0, version.stderr)
                self.assertRegex(version.stdout, rf"^{tool} {re.escape(PINNED_RUST_CHANNEL)}\b")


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
            ["alpha", "alpha::bin/alpha-bin", "alpha::common", "alpha::harness_topic", "alpha::only_alpha"],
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


class TestNarrowedBuild(FixtureWorkspace):
    """A pass that leaves programs out (task 12929): what is built with those chosen, and a build of nothing."""

    def named(self, tag: str) -> tuple[dict[str, Path], tuple[programs.Program, ...]]:
        """A pass of its own over the workspace, named and not yet built."""
        files = self.files(tag)
        outcome = self.name(files, SELECTIONS["workspace"])
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        return files, programs.read_programs(files["programs"])

    def nothing_built(self) -> dict[str, Path]:
        """A pass whose programs file was emptied after its naming, built."""
        if "nothing" not in Fixture.splits:
            files, _ = self.named("nothing")
            programs.write_programs(files["programs"], ())
            built = self.build(files, SELECTIONS["workspace"])
            self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
            Fixture.splits["nothing"] = files
        return Fixture.splits["nothing"]

    def test_a_chosen_program_is_built_with_exactly_those_that_share_its_target_word(self):
        files, named = self.named("one-chosen")
        together = programs.built_together((programs.Program.parse("alpha::common"),), named)
        programs.write_programs(files["programs"], together)
        built = self.build(files, SELECTIONS["workspace"])
        self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
        self.assertEqual(set(binary_paths(files["binaries"])), {"alpha::common", "beta::common"})
        self.assertEqual({program.binary_id for program in together}, {"alpha::common", "beta::common"})

    def test_an_empty_programs_file_builds_nothing_and_leaves_what_a_listing_reads(self):
        files = self.nothing_built()
        self.assertEqual(binary_paths(files["binaries"]), {})
        self.assertTrue(json.loads(files["cargo_metadata"].read_text(encoding="utf-8"))["packages"])
        self.assertEqual(self.split_listing(files)["test-count"], 0)

    def test_a_run_of_nothing_fails_unless_it_is_told_that_no_test_is_expected(self):
        files = self.nothing_built()
        refused = self.reuse(files, "run")
        self.assertEqual(refused.returncode, 4, refused.stderr)
        allowed = self.reuse(files, "run", "--no-tests=pass")
        self.assertEqual(allowed.returncode, 0, allowed.stderr)

    def test_a_run_of_nothing_leaves_a_report_of_no_test(self):
        """So a pass whose every program was left out still counts, and a missing report is a fault (task 12930)."""
        config = Fixture.root / "nothing-config.toml"
        config.write_text('[profile.default.junit]\npath = "nothing.xml"\n', encoding="utf-8")
        report = Fixture.workspace / "target" / "nextest" / "default" / "nothing.xml"
        report.unlink(missing_ok=True)
        outcome = self.reuse(self.nothing_built(), "run", "--no-tests=pass", "--config-file", str(config))
        self.assertEqual(testcounts.nextest_counts(report, outcome.returncode), TestCounts(0, 0), outcome.stderr)

    def test_open_describes_a_build_of_nothing(self):
        files = self.nothing_built()
        source, begin, _ = self.described("workspace", SELECTIONS["workspace"])
        shutil.copy(source["begin"], files["begin"])
        files["tests"].write_text(json.dumps(self.split_listing(files)), encoding="utf-8")
        opened = self.describe_open(files)
        self.assertEqual(opened.returncode, 0, opened.stdout + opened.stderr)
        self.assertTrue(files["open"].is_file(), opened.stdout + opened.stderr)
        document = json.loads(files["open"].read_text(encoding="utf-8"))
        self.assertEqual((document["programs"], document["launch"]), ([], begin["launch"]))

    def test_naming_empties_the_runs_extra_words(self):
        files = self.files("older-run-args")
        files["run_args"].write_text("--no-tests=pass\n", encoding="utf-8")
        outcome = self.name(files, SELECTIONS["alpha"])
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(files["run_args"].read_text(encoding="utf-8"), "")


class TestBuildRefusals(FixtureWorkspace):
    """The build script fails loudly, and leaves no binaries or cargo metadata a later step could read."""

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


def binary_paths(binaries: Path) -> dict[str, str]:
    """Each binary id's path in a build's binaries metadata."""
    built = json.loads(binaries.read_text(encoding="utf-8"))["rust-binaries"]
    return {entry["binary-id"]: entry["binary-path"] for entry in built.values()}


def entries(document: dict) -> dict[str, dict]:
    return {entry["program"]: entry for entry in document["programs"]}


class TestDescribeDocuments(FixtureWorkspace):
    """describe-test-programs.py writes a pass's A8.4 begin and open documents (task 12928)."""

    def test_begin_names_every_program_with_one_selection_and_one_set_of_facts(self):
        for tag, packages in (("workspace", "workspace"), ("alpha", "alpha")):
            with self.subTest(selection=tag):
                files, begin, _ = self.described(tag, SELECTIONS[tag])
                ids = files["programs"].read_text(encoding="utf-8").splitlines()
                self.assertEqual((begin["schema"], begin["class"]), ("df.verify-programs/1", "rust"))
                self.assertEqual(begin["launch"]["files"], LAUNCH_FILES)
                self.assertEqual([entry["program"] for entry in begin["programs"]], [f"{i}@debug" for i in ids])
                self.assertEqual(len({entry["selection"] for entry in begin["programs"]}), 1)
                self.assertEqual(len({json.dumps(entry["facts"], sort_keys=True) for entry in begin["programs"]}), 1)
                self.assertEqual(begin["programs"][0]["facts"]["packages"], packages)
                for entry in begin["programs"]:
                    self.assertFalse(OPEN_ONLY_KEYS & set(entry), entry["program"])

    def test_open_gives_every_built_program_its_path_and_tests(self):
        files, begin, opened = self.described("workspace", SELECTIONS["workspace"])
        matched, _ = listed(json.loads(files["tests"].read_text(encoding="utf-8")))
        self.assertEqual(set(entries(opened)), set(entries(begin)))
        for name, entry in entries(opened).items():
            with self.subTest(program=name):
                binary_id = name.removesuffix("@debug")
                self.assertFalse(entry["path"].startswith("/"), entry["path"])
                self.assertTrue((self.workspace / entry["path"]).is_file(), entry["path"])
                self.assertEqual(set(entry["tests"]), matched[binary_id])
                self.assertEqual(entry["selection"], entries(begin)[name]["selection"])

    def test_an_embedded_file_of_another_package_is_an_input(self):
        _, _, opened = self.described("workspace", SELECTIONS["workspace"])
        common = entries(opened)["alpha::common@debug"]
        self.assertTrue(
            {"beta/data/shared.txt", "alpha/tests/common.rs", "alpha/src/lib.rs", "beta/src/lib.rs"}
            <= set(common["inputs"]),
            common.get("inputs"),
        )
        self.assertTrue({"alpha", "beta"} <= set(common["input_dirs"]), common["input_dirs"])

    def test_a_build_scripts_declarations_are_inputs(self):
        _, _, opened = self.described("workspace", SELECTIONS["workspace"])
        for name in ("beta@debug", "beta::common@debug"):
            with self.subTest(program=name):
                entry = entries(opened)[name]
                self.assertTrue(
                    {"beta/build.rs", "beta/data/shared.txt", "beta/data/more/note.txt"} <= set(entry["inputs"]),
                    entry.get("inputs"),
                )
                self.assertIn("beta/data", entry["input_dirs"])
                self.assertIn("BETA_KNOB", entry["input_env"])
                self.assertIsNone(entry["input_env"]["BETA_KNOB"])

    def test_a_harness_unit_carries_the_check_inputs(self):
        _, _, opened = self.described("workspace", SELECTIONS["workspace"])
        harness = entries(opened)["alpha::harness_topic@debug"]
        flat = entries(opened)["alpha::only_alpha@debug"]
        self.assertIn("alpha/tests/harness_topic/part.rs", harness["inputs"])
        self.assertTrue(set(harness_layout.DEP_INFO_CHECK_INPUTS) <= set(harness["inputs"]))
        lexer = rust_lexed_source.LEXER_LIB.relative_to(REPO_ROOT).as_posix()
        self.assertIn(lexer, harness["inputs"], "the lexer behind the code-line cap decides the verdict too")
        self.assertFalse(set(harness_layout.DEP_INFO_CHECK_INPUTS) & set(flat["inputs"]))

    def test_each_pass_reads_the_build_of_a_crate_it_linked(self):
        """The `extra` pass builds beta again, later: a newest-dep-info rule would give its file to both."""
        workspace, _, _ = self.described("workspace", SELECTIONS["workspace"])
        _, _, extra = self.described("beta-extra", SELECTIONS["beta-extra"])
        again = self.describe_open(workspace)
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        reread = entries(json.loads(workspace["open"].read_text(encoding="utf-8")))
        for name in ("beta@debug", "beta::common@debug"):
            with self.subTest(program=name):
                self.assertNotIn("beta/src/extra.txt", reread[name]["inputs"])
                self.assertIn("beta/src/extra.txt", entries(extra)[name]["inputs"])

    def test_a_build_without_any_library_program_builds_every_other_at_the_same_path(self):
        """PRD open question 1: every library program can be left out together."""
        full = binary_paths(self.split("workspace", SELECTIONS["workspace"])["binaries"])
        files = self.files("no-libraries")
        named = self.name(files, SELECTIONS["workspace"])
        self.assertEqual(named.returncode, 0, named.stderr)
        kept = [line for line in files["programs"].read_text(encoding="utf-8").splitlines() if "::" in line]
        self.assertTrue(kept and len(kept) < len(full), kept)
        files["programs"].write_text("".join(f"{line}\n" for line in kept), encoding="utf-8")
        built = self.build(files, SELECTIONS["workspace"])
        self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
        narrowed = binary_paths(files["binaries"])
        self.assertEqual(set(narrowed), set(kept))
        self.assertEqual({binary: narrowed[binary] for binary in kept}, {binary: full[binary] for binary in kept})

    def test_a_failed_build_writes_no_open_document(self):
        source, _, _ = self.described("workspace", SELECTIONS["workspace"])
        files = self.files("failed-build")
        for key in ("programs", "begin", "tests", "cargo_metadata"):
            shutil.copy(source[key], files[key])
        files["open"].write_text("{}", encoding="utf-8")
        files["binaries"].unlink(missing_ok=True)
        self.assert_no_open_document(files, self.describe_open(files), str(files["binaries"]))

    def test_an_unreadable_config_writes_no_begin_document(self):
        source = self.split("workspace", SELECTIONS["workspace"])
        files = self.files("no-config")
        shutil.copy(source["programs"], files["programs"])
        files["begin"].write_text("{}", encoding="utf-8")
        missing = self.root / "no-such-nextest-config.toml"
        outcome = self.describe_begin(files, SELECTIONS["workspace"], missing)
        self.assertEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)
        self.assertFalse(files["begin"].exists())
        lines = (outcome.stdout + outcome.stderr).splitlines()
        self.assertEqual(len(lines), 1, lines)
        self.assertIn(str(missing), lines[0])

    @unittest.skipIf(os.geteuid() == 0, "root reads a directory of any mode")
    def test_a_fingerprint_dir_that_cannot_be_read_writes_no_open_document(self):
        files, _, _ = self.described("workspace", SELECTIONS["workspace"])
        unrelated = self.workspace / "target" / "debug" / ".fingerprint" / "unrelated-00000000000000ff"
        unrelated.mkdir(mode=0o000)
        self.addCleanup(unrelated.rmdir)
        self.assert_no_open_document(files, self.describe_open(files), str(unrelated))

    def test_a_listing_of_another_shape_writes_no_open_document(self):
        source, _, _ = self.described("workspace", SELECTIONS["workspace"])
        files = self.files("listing-shape")
        for key in ("begin", "binaries", "cargo_metadata"):
            shutil.copy(source[key], files[key])
        files["tests"].write_text(json.dumps({"rust-suites": []}), encoding="utf-8")
        self.assert_no_open_document(files, self.describe_open(files), "malformed")

    def test_an_unknown_option_is_a_usage_error(self):
        files = self.files("usage")
        outcome = self.run_in_fixture(
            ["python3", "-I", "-B", str(DESCRIBE_SCRIPT), "open", "--begin", str(files["begin"]),
             "--binaries-metadata", str(files["binaries"]), "--cargo-metadata", str(files["cargo_metadata"]),
             "--tests", str(files["tests"]), "--document", str(files["open"]), "--bogus", "x"]
        )
        self.assertEqual(outcome.returncode, 2, outcome.stderr)
        self.assertIn("--bogus", outcome.stderr)
        self.assertFalse(files["open"].exists())


class TestDescribeOpenOnAStampedTarget(FixtureWorkspace):
    """open as every warm-lane verify runs it.

    The target dir is stamped with the root cargo built it at, and nextest's
    and cargo's JSON spell every path under that root, which does not exist
    for this step. The fixture's one real build is respelled and stamped
    here, so its unstamped open document is the expected one.
    """

    def setUp(self):
        self.source, _, self.unstamped = self.described("workspace", SELECTIONS["workspace"])
        stamp = self.workspace / "target" / STAMP_NAME
        stamp.write_text(f"{CANON_ROOT}\n", encoding="utf-8")
        self.addCleanup(stamp.unlink)

    def respelled(self, tag: str) -> dict[str, Path]:
        """A copy of the pass's files whose build and listing JSON name the stamp's root, not the checkout."""
        files = self.files(tag)
        shutil.copy(self.source["begin"], files["begin"])
        files["open"].unlink(missing_ok=True)
        for key in ("binaries", "cargo_metadata", "tests"):
            text = self.source[key].read_text(encoding="utf-8")
            self.assertIn(str(self.workspace), text, f"{key} names no path of the checkout")
            files[key].write_text(text.replace(str(self.workspace), CANON_ROOT), encoding="utf-8")
        return files

    def edit(self, path: Path, change):
        decoded = json.loads(path.read_text(encoding="utf-8"))
        change(decoded)
        path.write_text(json.dumps(decoded), encoding="utf-8")

    def opened(self, files: dict[str, Path]) -> dict:
        outcome = self.describe_open(files)
        self.assertEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)
        self.assertTrue(files["open"].is_file(), outcome.stdout + outcome.stderr)
        return json.loads(files["open"].read_text(encoding="utf-8"))

    def test_paths_under_the_stamps_root_are_read_as_the_checkouts(self):
        for name, entry in entries(self.unstamped).items():
            self.assertIn("inputs", entry, f"{name} has no inputs unstamped: the comparison proves less")
        self.assertEqual(self.opened(self.respelled("stamped")), self.unstamped)

    def test_a_built_program_the_listing_omits_has_no_tests_and_no_inputs(self):
        files = self.respelled("stamped-omitted")
        self.edit(files["tests"], lambda listing: listing["rust-suites"].pop("alpha::common"))
        opened, expected = entries(self.opened(files)), entries(self.unstamped)
        omitted = opened.pop("alpha::common@debug")
        whole = expected.pop("alpha::common@debug")
        self.assertEqual(OPEN_ONLY_KEYS & set(omitted), {"path", "tests"})
        self.assertEqual((omitted["path"], omitted["tests"]), (whole["path"], []))
        self.assertEqual(opened, expected)

    def test_a_build_in_another_target_dir_writes_no_document(self):
        files = self.respelled("stamped-elsewhere")
        elsewhere = f"{CANON_ROOT}/other-target"
        self.edit(
            files["binaries"], lambda binaries: binaries["rust-build-meta"].update({"target-directory": elsewhere})
        )
        self.assert_no_open_document(files, self.describe_open(files), "other-target")


class TestUnitsPrefix(FixtureWorkspace):
    """A run through reify's target runner, in a test-unit cache session, under a real nextest (task 12929)."""

    CONFIG = '[profile.default]\nretries = 0\n\n[profile.default.junit]\npath = "units-prefix.xml"\nstore-success-output = true\n'

    @classmethod
    def setUpClass(cls):
        cls.policy = tomllib.loads((REPO_ROOT / testunits.POLICY_FILE).read_text(encoding="utf-8"))
        cls.config = Fixture.root / "units-prefix-config.toml"
        cls.config.write_text(cls.CONFIG, encoding="utf-8")
        cls.report = Fixture.workspace / "target" / "nextest" / "default" / "units-prefix.xml"

    def setUp(self):
        self.files_ = self.split("workspace", SELECTIONS["workspace"])
        host = json.loads(self.files_["binaries"].read_text(encoding="utf-8"))["rust-build-meta"]["target-platforms"][0]
        scratch = tempfile.mkdtemp(prefix="units-prefix.", dir=self.root)
        self.stand_in = StandIn(Path(scratch))
        self.report.unlink(missing_ok=True)
        type(self).extra_env = {
            f"CARGO_TARGET_{host['triple'].upper().replace('-', '_')}_RUNNER": str(RUNNER),
            **self.stand_in.env,
            testunits.PASS_ENV: "debug",
            testunits.POLICY_ENV: str(REPO_ROOT / testunits.POLICY_FILE),
            testunits.LIMIT_ENV: "1200",
        }
        self.addCleanup(setattr, type(self), "extra_env", {})

    def run_tests(self) -> subprocess.CompletedProcess:
        return self.reuse(self.files_, "run", "--no-fail-fast", "--config-file", str(self.config))

    def cases(self) -> dict[str, ElementTree.Element]:
        """The JUnit report's testcases by unit id."""
        return {
            f"{case.get('classname')}@debug${case.get('name')}": case
            for case in ElementTree.parse(self.report).iter("testcase")
        }

    def units(self) -> set[str]:
        """The listing's tests as unit ids."""
        matched, _ = listed(self.split_listing(self.files_))
        return {f"{binary_id}@debug${test}" for binary_id, tests in matched.items() for test in tests}

    def test_each_test_is_one_run_call_and_a_listing_or_cargo_run_is_none(self):
        units = self.units()
        self.assertTrue(units)
        started = self.cargo(["run", "--quiet", "-p", "alpha", "--bin", "alpha-bin"])
        self.assertEqual((started.returncode, self.stand_in.calls()), (0, ()))
        outcome = self.run_tests()
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(sorted(call.value("--unit") for call in self.stand_in.calls()), sorted(units))
        self.assertEqual({call.value("--attempt") for call in self.stand_in.calls()}, {"1"})
        self.assertEqual({unit: list(case) for unit, case in self.cases().items() if case.find("failure") is not None}, {})

    def test_nextest_sets_each_of_its_variables_the_policy_removes(self):
        removed = {row["name"] for row in self.policy["remove"] if row["name"].startswith("NEXTEST_")}
        self.assertTrue(removed)
        self.assertEqual(self.run_tests().returncode, 0)
        for call in self.stand_in.calls():
            self.assertEqual(removed - set(call.env), set(), call.value("--unit"))

    def test_a_replayed_test_is_a_pass_nextest_reports(self):
        self.stand_in.replays()
        outcome = self.run_tests()
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(set(self.cases()), self.units())
        every = len(self.units())
        self.assertEqual(testcounts.nextest_counts(self.report, 0), TestCounts(every, every))
        for unit, case in self.cases().items():
            with self.subTest(unit=unit):
                self.assertIsNone(case.find("failure"))
                self.assertNotIn("running 1 test", case.findtext("system-out", ""), "the test itself never started")

    def test_a_client_that_fails_before_the_test_is_one_failed_test_never_started(self):
        self.stand_in.refuses_to_run(1)
        outcome = self.run_tests()
        self.assertEqual(outcome.returncode, 100, outcome.stderr)
        self.assertEqual(len(self.stand_in.calls()), len(self.units()))
        for unit, case in self.cases().items():
            with self.subTest(unit=unit):
                self.assertIsNotNone(case.find("failure"))
                self.assertNotIn("running 1 test", case.findtext("system-out", ""))


if __name__ == "__main__":
    unittest.main(verbosity=2)
