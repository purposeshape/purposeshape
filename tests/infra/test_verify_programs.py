#!/usr/bin/env python3
"""
test_verify_programs.py — reify_verify.programs in process: how a Rust test
pass's programs are named from a decoded `cargo metadata` dict, and the files
a pass's steps share (task 12926, skip-unchanged-tests α1; PRD
docs/prds/v0_6/skip-unchanged-tests.md).

Every metadata dict here is built by hand, so no cargo runs. The subject is
the naming rule alone: which lib, bin and integration-test targets are a
pass's programs, nextest's binary id for each, the cargo target words that
build exactly those, and every shape the rule refuses because no target word
could build it exactly. tests/infra/test_test_programs_build.py proves the
same rule against a real cargo and nextest over a fixture workspace.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_programs.sh.
"""

import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from reify_verify import programs  # noqa: E402
from reify_verify.programs import (  # noqa: E402
    PassFiles,
    PassName,
    Program,
    ProgramKind,
    Selection,
)

WORKSPACE = Selection(packages=None, features=(), release=False)


def target(name, kind, *, test=True, required=()):
    """One `cargo metadata` target, as cargo prints it."""
    return {
        "name": name,
        "kind": [kind],
        "crate_types": ["bin" if kind in ("bin", "test", "example", "bench") else kind],
        "required-features": list(required),
        "test": test,
        "doctest": kind == "lib",
        "edition": "2024",
        "src_path": f"/ws/{name}.rs",
    }


def package(name, targets, *, features=None, dependencies=()):
    """One workspace package, as `cargo metadata --no-deps` prints it."""
    return {
        "name": name,
        "id": f"path+file:///ws/{name}#0.1.0",
        "targets": list(targets),
        "features": dict(features or {}),
        "dependencies": list(dependencies),
        "manifest_path": f"/ws/{name}/Cargo.toml",
    }


def dependency(name, *, features=(), kind=None):
    return {
        "name": name,
        "source": None,
        "req": "*",
        "kind": kind,
        "rename": None,
        "optional": False,
        "uses_default_features": True,
        "features": list(features),
        "target": None,
        "path": f"/ws/{name}",
    }


def metadata(*packages):
    return {
        "packages": list(packages),
        "workspace_members": [p["id"] for p in packages],
        "workspace_default_members": [p["id"] for p in packages],
        "target_directory": "/ws/target",
        "workspace_root": "/ws",
        "version": 1,
    }


def gui_package():
    """reify-gui's shape: a lib, a bin requiring `gui`, integration tests, a build script."""
    return package(
        "reify-gui",
        [
            target("reify_gui", "lib"),
            target("reify-gui", "bin", required=("gui",)),
            target("command_line", "test"),
            target("rpath_smoke", "test"),
            target("build-script-build", "custom-build", test=False),
        ],
        features={"embedded-frontend": ["gui", "tauri/custom-protocol"], "gui": ["dep:tauri"]},
    )


def tree():
    """Three packages: a lib with a bin and tests, a lib sharing a test name, and reify-gui."""
    return metadata(
        package(
            "alpha",
            [
                target("alpha", "lib"),
                target("alpha-bin", "bin"),
                target("common", "test"),
                target("only_alpha", "test"),
            ],
        ),
        package("beta", [target("beta", "lib"), target("common", "test")]),
        gui_package(),
    )


def ids(found):
    return [program.binary_id for program in found]


class TestPassPrograms(unittest.TestCase):
    """(a) A pass's programs: every tested lib, bin and integration test with its features enabled."""

    def test_workspace_names_every_tested_target(self):
        self.assertEqual(
            ids(programs.pass_programs(tree(), WORKSPACE)),
            sorted(
                [
                    "alpha",
                    "alpha::bin/alpha-bin",
                    "alpha::common",
                    "alpha::only_alpha",
                    "beta",
                    "beta::common",
                    "reify-gui",
                    "reify-gui::command_line",
                    "reify-gui::rpath_smoke",
                ]
            ),
        )

    def test_a_required_features_bin_is_out_of_a_workspace_pass(self):
        self.assertNotIn("reify-gui::bin/reify-gui", ids(programs.pass_programs(tree(), WORKSPACE)))

    def test_the_gui_pass_enables_its_bin(self):
        gui = Selection(packages=("reify-gui",), features=("gui",), release=False)
        self.assertEqual(
            ids(programs.pass_programs(tree(), gui)),
            [
                "reify-gui",
                "reify-gui::bin/reify-gui",
                "reify-gui::command_line",
                "reify-gui::rpath_smoke",
            ],
        )

    def test_a_feature_enabled_through_the_features_table_counts(self):
        meta = metadata(
            package(
                "p",
                [target("p", "lib"), target("tool", "bin", required=("deep",))],
                features={"top": ["mid"], "mid": ["deep"], "deep": []},
            )
        )
        selection = Selection(packages=("p",), features=("top",), release=False)
        self.assertIn("p::bin/tool", ids(programs.pass_programs(meta, selection)))

    def test_a_feature_enabled_through_default_counts(self):
        meta = metadata(
            package(
                "p",
                [target("p", "lib"), target("tool", "bin", required=("deep",))],
                features={"default": ["mid"], "mid": ["deep"], "deep": []},
            )
        )
        self.assertIn("p::bin/tool", ids(programs.pass_programs(meta, WORKSPACE)))

    def test_a_feature_the_table_does_not_reach_stays_out(self):
        meta = metadata(
            package(
                "p",
                [target("p", "lib"), target("tool", "bin", required=("deep",))],
                features={"default": ["mid"], "mid": [], "deep": []},
            )
        )
        self.assertNotIn("p::bin/tool", ids(programs.pass_programs(meta, WORKSPACE)))

    def test_a_required_features_test_needs_every_feature(self):
        meta = metadata(
            package(
                "p",
                [target("p", "lib"), target("both", "test", required=("a", "b"))],
                features={"a": [], "b": []},
            )
        )
        only_a = Selection(packages=("p",), features=("a",), release=False)
        both = Selection(packages=("p",), features=("a", "b"), release=False)
        self.assertNotIn("p::both", ids(programs.pass_programs(meta, only_a)))
        self.assertIn("p::both", ids(programs.pass_programs(meta, both)))

    def test_release_names_the_same_programs(self):
        released = Selection(packages=None, features=(), release=True)
        self.assertEqual(
            programs.pass_programs(tree(), released), programs.pass_programs(tree(), WORKSPACE)
        )

    def test_build_scripts_are_no_programs(self):
        self.assertFalse(
            [p for p in programs.pass_programs(tree(), WORKSPACE) if "build-script" in p.binary_id]
        )


class TestSelectionRefusals(unittest.TestCase):
    """(b) A Packages selection names only its packages; every inexpressible shape is refused, named."""

    def assert_refused(self, meta, selection, *words):
        with self.assertRaises(ValueError) as caught:
            programs.pass_programs(meta, selection)
        for word in words:
            self.assertIn(word, str(caught.exception))

    def test_packages_name_only_their_programs(self):
        selection = Selection(packages=("beta",), features=(), release=False)
        self.assertEqual(ids(programs.pass_programs(tree(), selection)), ["beta", "beta::common"])

    def test_two_packages_name_both(self):
        selection = Selection(packages=("alpha", "beta"), features=(), release=True)
        self.assertEqual(
            ids(programs.pass_programs(tree(), selection)),
            ["alpha", "alpha::bin/alpha-bin", "alpha::common", "alpha::only_alpha", "beta", "beta::common"],
        )

    def test_a_package_outside_the_workspace_is_refused(self):
        self.assert_refused(tree(), Selection(packages=("nope",), features=(), release=False), "nope")

    def test_features_with_the_workspace_are_refused(self):
        self.assert_refused(
            tree(), Selection(packages=None, features=("gui",), release=False), "--features", "gui"
        )

    def test_a_dependency_feature_requirement_is_refused(self):
        meta = metadata(
            package("p", [target("p", "lib"), target("tool", "bin", required=("serde/derive",))])
        )
        self.assert_refused(meta, WORKSPACE, "tool", "serde/derive")

    def test_an_untested_lib_is_refused(self):
        meta = metadata(package("p", [target("p_lib", "lib", test=False), target("t", "test")]))
        self.assert_refused(meta, WORKSPACE, "p_lib")

    def test_an_untested_bin_is_refused(self):
        meta = metadata(package("p", [target("p", "lib"), target("quiet", "bin", test=False)]))
        self.assert_refused(meta, WORKSPACE, "quiet")

    def test_a_tested_example_is_refused(self):
        meta = metadata(package("p", [target("p", "lib"), target("demo", "example", test=True)]))
        self.assert_refused(meta, WORKSPACE, "demo")

    def test_a_tested_bench_is_refused(self):
        meta = metadata(package("p", [target("p", "lib"), target("speed", "bench", test=True)]))
        self.assert_refused(meta, WORKSPACE, "speed")

    def test_an_untested_example_is_refused(self):
        """review:12926:288ad7e0fb31 — a default test build compiles every example, and no target word here does."""
        meta = metadata(package("p", [target("p", "lib"), target("demo", "example", test=False)]))
        self.assert_refused(meta, WORKSPACE, "demo", "p", "example")

    def test_an_untested_bench_is_no_program_and_no_refusal(self):
        meta = metadata(package("p", [target("p", "lib"), target("speed", "bench", test=False)]))
        self.assertEqual(ids(programs.pass_programs(meta, WORKSPACE)), ["p"])

    def test_an_example_outside_the_selected_packages_does_not_fire(self):
        meta = metadata(
            package("p", [target("p", "lib")]),
            package("q", [target("q", "lib"), target("demo", "example", test=False)]),
        )
        selection = Selection(packages=("p",), features=(), release=False)
        self.assertEqual(ids(programs.pass_programs(meta, selection)), ["p"])

    def test_refusals_outside_the_selected_packages_do_not_fire(self):
        meta = metadata(
            package("p", [target("p", "lib")]),
            package("q", [target("q_lib", "lib", test=False)]),
        )
        selection = Selection(packages=("p",), features=(), release=False)
        self.assertEqual(ids(programs.pass_programs(meta, selection)), ["p"])

    def test_a_target_word_that_would_also_build_a_non_program_is_refused(self):
        """`--test common` would build q's untested `common` too: no word builds exactly p's."""
        meta = metadata(
            package("p", [target("p", "lib"), target("common", "test")]),
            package("q", [target("q", "lib"), target("common", "test", test=False)]),
        )
        self.assert_refused(meta, WORKSPACE, "q", "common")

    def test_a_shared_name_whose_twin_lacks_its_features_is_refused(self):
        meta = metadata(
            package("p", [target("p", "lib"), target("tool", "bin")]),
            package(
                "q",
                [target("q", "lib"), target("tool", "bin", required=("x",))],
                features={"x": []},
            ),
        )
        self.assert_refused(meta, WORKSPACE, "q", "tool")

    def test_a_dependency_that_enables_features_on_a_required_features_package_is_refused(self):
        """Feature unification could enable the bin's feature; the table alone cannot say."""
        meta = metadata(
            package(
                "p",
                [target("p", "lib"), target("tool", "bin", required=("x",))],
                features={"x": []},
            ),
            package("q", [target("q", "lib")], dependencies=[dependency("p", features=("x",))]),
        )
        self.assert_refused(meta, WORKSPACE, "p", "tool")

    def test_a_featureless_dependency_on_reify_gui_is_no_refusal(self):
        """reify-cli dev-depends on reify-gui with no features: the gui pass still names its bin."""
        meta = metadata(
            gui_package(),
            package("reify-cli", [target("reify_cli", "lib")], dependencies=[dependency("reify-gui", kind="dev")]),
        )
        gui = Selection(packages=("reify-gui",), features=("gui",), release=False)
        self.assertIn("reify-gui::bin/reify-gui", ids(programs.pass_programs(meta, gui)))


class TestProgramIds(unittest.TestCase):
    """(c) Program.binary_id is nextest's id; Program.parse reads it back and refuses other forms."""

    def test_binary_ids(self):
        self.assertEqual(Program("alpha", ProgramKind.LIB, "alpha").binary_id, "alpha")
        self.assertEqual(Program("alpha", ProgramKind.BIN, "alpha-bin").binary_id, "alpha::bin/alpha-bin")
        self.assertEqual(Program("alpha", ProgramKind.TEST, "common").binary_id, "alpha::common")

    def test_a_lib_is_named_by_its_package(self):
        found = programs.pass_programs(tree(), Selection(packages=("reify-gui",), features=(), release=False))
        self.assertIn(Program("reify-gui", ProgramKind.LIB, "reify-gui"), found)

    def test_parse_round_trips(self):
        for program in programs.pass_programs(tree(), WORKSPACE) + (
            Program("reify-gui", ProgramKind.BIN, "reify-gui"),
        ):
            with self.subTest(program=program):
                self.assertEqual(Program.parse(program.binary_id), program)

    def test_target_program_names_each_lib_bin_and_test_target(self):
        """The one target-to-program rule pass_programs and harness_layout share."""
        cases = (
            (target("alpha", "lib"), Program("alpha", ProgramKind.LIB, "alpha")),
            (target("alpha_macros", "proc-macro"), Program("alpha", ProgramKind.LIB, "alpha")),
            (target("alpha-bin", "bin"), Program("alpha", ProgramKind.BIN, "alpha-bin")),
            (target("common", "test"), Program("alpha", ProgramKind.TEST, "common")),
            (target("quiet", "bin", test=False), Program("alpha", ProgramKind.BIN, "quiet")),
        )
        for raw, expected in cases:
            with self.subTest(target=raw["name"]):
                self.assertEqual(programs.target_program("alpha", raw), expected)

    def test_target_program_is_none_for_an_example_bench_or_build_script(self):
        for raw in (
            target("demo", "example"),
            target("demo", "example", test=False),
            target("speed", "bench"),
            target("build-script-build", "custom-build", test=False),
        ):
            with self.subTest(target=raw["name"], test=raw["test"]):
                self.assertIsNone(programs.target_program("alpha", raw))

    def test_target_program_refuses_an_unknown_kind(self):
        with self.assertRaises(ValueError) as caught:
            programs.target_program("alpha", target("odd", "wasm-thing"))
        for word in ("odd", "alpha", "wasm-thing"):
            self.assertIn(word, str(caught.exception))

    def test_parse_refuses_other_forms(self):
        for bad in ("alpha::example/demo", "alpha::bench/speed", "alpha::", "", "::common", "a::b::c", "a b"):
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError) as caught:
                    Program.parse(bad)
                self.assertIn(repr(bad), str(caught.exception))


class TestTargetArgs(unittest.TestCase):
    """(d) The cargo target words that build exactly the named programs."""

    def test_words_for_the_workspace(self):
        self.assertEqual(
            programs.target_args(programs.pass_programs(tree(), WORKSPACE)),
            (
                "--lib",
                "--bin",
                "alpha-bin",
                "--test",
                "command_line",
                "--test",
                "common",
                "--test",
                "only_alpha",
                "--test",
                "rpath_smoke",
            ),
        )

    def test_a_shared_test_name_is_named_once(self):
        found = programs.pass_programs(tree(), Selection(packages=("alpha", "beta"), features=(), release=False))
        self.assertEqual(programs.target_args(found).count("common"), 1)

    def test_no_lib_means_no_lib_word(self):
        found = (Program("alpha", ProgramKind.TEST, "common"), Program("alpha", ProgramKind.BIN, "b"))
        self.assertEqual(programs.target_args(found), ("--bin", "b", "--test", "common"))

    def test_order_does_not_depend_on_input_order(self):
        found = programs.pass_programs(tree(), WORKSPACE)
        self.assertEqual(programs.target_args(tuple(reversed(found))), programs.target_args(found))


class TestLeftOut(unittest.TestCase):
    """(e) The workspace's programs a pass does not name."""

    def test_the_workspace_pass_leaves_nothing_out(self):
        self.assertEqual(programs.left_out(tree(), programs.pass_programs(tree(), WORKSPACE)), ())

    def test_a_packages_pass_leaves_out_every_other_package(self):
        alpha = programs.pass_programs(tree(), Selection(packages=("alpha",), features=(), release=False))
        self.assertEqual(
            ids(programs.left_out(tree(), alpha)),
            ["beta", "beta::common", "reify-gui", "reify-gui::command_line", "reify-gui::rpath_smoke"],
        )


class TestProgramFile(unittest.TestCase):
    """(f) The programs file: one binary id per line, sorted."""

    def test_round_trip(self):
        found = programs.pass_programs(tree(), WORKSPACE)
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "programs.txt"
            programs.write_programs(path, tuple(reversed(found)))
            lines = path.read_text(encoding="utf-8").splitlines()
            self.assertEqual(lines, sorted(ids(found)))
            self.assertEqual(programs.read_programs(path), found)

    def test_an_empty_list_writes_an_empty_file(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "left-out.txt"
            programs.write_programs(path, ())
            self.assertEqual(path.read_text(encoding="utf-8"), "")
            self.assertEqual(programs.read_programs(path), ())

    def test_a_malformed_line_is_refused_by_number(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "programs.txt"
            path.write_text("alpha\nalpha::example/demo\n", encoding="utf-8")
            with self.assertRaises(ValueError) as caught:
                programs.read_programs(path)
            self.assertIn("line 2", str(caught.exception))
            self.assertIn(str(path), str(caught.exception))


class TestPassFiles(unittest.TestCase):
    """(g) A pass's shared files, at fixed paths under target/reify-verify/<pass>/."""

    def test_pass_names(self):
        self.assertEqual([name.value for name in PassName], ["debug", "release", "debug+gui"])

    def test_paths(self):
        for name in PassName:
            with self.subTest(name=name):
                files = PassFiles(name)
                root = f"target/reify-verify/{name.value}"
                self.assertEqual(
                    (files.programs, files.left_out, files.binaries, files.cargo_metadata, files.tests),
                    (
                        f"{root}/programs.txt",
                        f"{root}/left-out.txt",
                        f"{root}/binaries.json",
                        f"{root}/cargo-metadata.json",
                        f"{root}/tests.json",
                    ),
                )


class TestParseCargoArgs(unittest.TestCase):
    """(h) The selection a test pass's cargo words name."""

    def test_workspace(self):
        self.assertEqual(programs.parse_cargo_args(("--workspace",)), WORKSPACE)

    def test_packages_and_release(self):
        self.assertEqual(
            programs.parse_cargo_args(("-p", "a", "-p", "b", "--release")),
            Selection(packages=("a", "b"), features=(), release=True),
        )

    def test_packages_and_features(self):
        self.assertEqual(
            programs.parse_cargo_args(("-p", "reify-gui", "--features", "gui")),
            Selection(packages=("reify-gui",), features=("gui",), release=False),
        )

    def test_comma_joined_features(self):
        self.assertEqual(
            programs.parse_cargo_args(("-p", "p", "--features", "a,b")),
            Selection(packages=("p",), features=("a", "b"), release=False),
        )

    def test_refusals(self):
        for argv in (
            ("--workspace", "--bogus"),
            ("--all-features", "--workspace"),
            ("-p",),
            ("--features",),
            ("--workspace", "-p", "a"),
            (),
            ("--release",),
        ):
            with self.subTest(argv=argv):
                with self.assertRaises(ValueError):
                    programs.parse_cargo_args(argv)

    def test_an_unknown_word_is_named(self):
        with self.assertRaises(ValueError) as caught:
            programs.parse_cargo_args(("--workspace", "--bogus"))
        self.assertIn("--bogus", str(caught.exception))


class TestSplitScriptArgv(unittest.TestCase):
    """(i) The naming and build scripts' argv: their own options, then `--`, then cargo's words."""

    def test_the_first_separator_splits(self):
        self.assertEqual(
            programs.split_script_argv(["--programs", "p", "--", "-p", "a", "--", "x"]),
            (["--programs", "p"], True, ["-p", "a", "--", "x"]),
        )

    def test_no_separator_is_all_own_words(self):
        self.assertEqual(programs.split_script_argv(["--programs", "p"]), (["--programs", "p"], False, []))

    def test_a_trailing_separator_has_no_cargo_words(self):
        self.assertEqual(programs.split_script_argv(["--"]), ([], True, []))


if __name__ == "__main__":
    unittest.main(verbosity=2)
