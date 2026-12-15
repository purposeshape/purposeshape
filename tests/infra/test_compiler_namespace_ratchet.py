#!/usr/bin/env python3
"""Namespace ratchet for reify-compiler glob re-exports, glob imports and
crate-root re-export paths.

The discovered gate member is the sibling test_compiler_namespace_ratchet.sh.
Contract: PRD docs/prds/v0_6/compiler-module-namespace.md §4 C7.
"""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(INFRA_DIR))

import source_count_ratchet as scr  # noqa: E402

COMPILER_SRC = "crates/reify-compiler/src"
BASELINE_REL = "tests/infra/compiler-namespace-ratchet-baseline.txt"
BASELINE = REPO_ROOT / BASELINE_REL
GLOB_COUNTERS = (
    scr.Counter(
        "glob_reexports",
        r"^pub(\([^)]*\))?\s+use\s[^;]*\*",
        allowed=frozenset({(f"{COMPILER_SRC}/lib.rs", "pub use types::*;")}),
    ),
    scr.Counter("glob_imports", r"^use\s[^;]*\*"),
)

DENY_WILDCARD_IMPORTS = re.compile(
    r"^#!\[deny\(([^)\]]*,)?\s*clippy::wildcard_imports\s*[,)]", re.MULTILINE)


def denies_wildcard_imports(lib_rs: Path) -> bool:
    return DENY_WILDCARD_IMPORTS.search(scr.code_text(lib_rs)) is not None


def counters(src: Path) -> tuple:
    return (*GLOB_COUNTERS,
            scr.CrateRootPathCounter("crate_root_reexport_paths", COMPILER_SRC,
                                     scr.root_use_names(src)))


def namespace_ratchet(root: Path, baseline: Path) -> scr.Report:
    src = root / COMPILER_SRC
    return scr.check(root, (src,), counters(src), baseline)


class ScratchTree(unittest.TestCase):
    """A per-test temp dir standing in for the repo root."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def src(self, rel, text):
        return self.write(f"{COMPILER_SRC}/{rel}", text)

    def baseline(self, text):
        return self.write(BASELINE_REL, text)

    def append(self, rel, text):
        path = self.root / COMPILER_SRC / rel
        path.write_text(path.read_text(encoding="utf-8") + text, encoding="utf-8")

    def report(self):
        return namespace_ratchet(self.root, self.root / BASELINE_REL)

    def census(self):
        return scr.census(self.root, (self.root / COMPILER_SRC,), GLOB_COUNTERS)

    def hits(self, name):
        return [str(site) for site in self.census().hits[name]]

    def skipped(self):
        return self.census().skipped


class CountingRules(ScratchTree):

    def test_column0_glob_imports_count_at_their_lines(self):
        self.src("a.rs", "fn f() {}\nuse super::*;\nuse crate::*;\nuse checker::*;\n")
        self.assertEqual(self.hits("glob_imports"), [
            f"{COMPILER_SRC}/a.rs:2",
            f"{COMPILER_SRC}/a.rs:3",
            f"{COMPILER_SRC}/a.rs:4",
        ])
        self.assertEqual(self.hits("glob_reexports"), [])

    def test_indented_and_commented_globs_do_not_count(self):
        self.src("a.rs", "fn f() {}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n}\n"
                         "// use super::*;\n")
        self.assertEqual(self.hits("glob_imports"), [])

    def test_function_local_glob_in_production_code_does_not_count(self):
        self.src("a.rs", "fn f() {\n    use reify_core::PortDirection::*;\n}\n")
        self.assertEqual(self.hits("glob_imports"), [])

    def test_glob_anywhere_before_the_first_semicolon_counts(self):
        self.src("a.rs", "use super::{*, x};\nuse std::ops::Mul; // a * b\n")
        self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/a.rs:1"])

    def test_glob_on_a_continuation_line_counts_at_the_statement_start(self):
        self.src("a.rs", "use crate::{\n    types::*,\n    Foo,\n};\n"
                         "pub(crate) use crate::{\n    a::*,\n};\n")
        self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/a.rs:1"])
        self.assertEqual(self.hits("glob_reexports"), [f"{COMPILER_SRC}/a.rs:5"])

    def test_comments_inside_a_braced_use_are_not_code(self):
        self.src("a.rs", "use crate::{\n    a, // *not* a glob\n};\n"
                         "use crate::{\n    b, // a ; in a comment\n    c::*,\n};\n")
        self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/a.rs:4"])

    def test_block_comments_and_raw_strings_are_read_as_code(self):
        cases = {
            "block comment inside a use": ("use a::{b /* note */};\n", 1),
            "column-0 use inside a block comment": ("/*\nuse a::*;\n*/\n", 2),
            "column-0 use inside a raw string": ('const RI: &str = r"\nuse a::*;\n";\n', 2),
        }
        for label, (text, line) in cases.items():
            with self.subTest(label):
                self.src("a.rs", text)
                self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/a.rs:{line}"])

    def test_cfg_test_item_in_a_production_file_counts(self):
        self.src("a.rs", "#[cfg(test)]\nuse super::*;\n")
        self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/a.rs:2"])

    def test_multi_line_statement_ends_at_its_first_semicolon(self):
        self.src("a.rs", "use crate::{\n    a,\n    b,\n};\nfn f(x: i32) -> i32 { x * 2 }\n"
                         "pub use crate::{\n    c,\n};\nconst P: *const u8 = 0 as *const u8;\n")
        self.assertEqual(self.hits("glob_imports"), [])
        self.assertEqual(self.hits("glob_reexports"), [])

    def test_visibility_qualified_globs_are_reexports_not_imports(self):
        self.src("a.rs", "pub(crate) use a::*;\npub(super) use a::*;\n"
                         "pub(in crate::m) use a::*;\npub use a::*;\n")
        self.assertEqual(self.hits("glob_reexports"),
                         [f"{COMPILER_SRC}/a.rs:{n}" for n in (1, 2, 3, 4)])
        self.assertEqual(self.hits("glob_imports"), [])

    def test_allowlist_is_exactly_lib_rs_pub_use_types(self):
        self.src("lib.rs", "pub use types::*; // D9\npub(crate) use types::*;\npub use other::*;\n")
        self.src("a.rs", "pub use types::*;\n")
        self.assertEqual(self.hits("glob_reexports"), [
            f"{COMPILER_SRC}/a.rs:1",
            f"{COMPILER_SRC}/lib.rs:2",
            f"{COMPILER_SRC}/lib.rs:3",
        ])

    def test_files_outside_the_compiler_source_root_are_not_scanned(self):
        self.write("crates/other/src/lib.rs", "use super::*;\npub use a::*;\n")
        self.src("lib.rs", "mod a;\n")
        self.assertEqual(self.hits("glob_imports"), [])
        self.assertEqual(self.hits("glob_reexports"), [])


class CrateRootReexportPaths(ScratchTree):
    """A `crate::X` head whose X the crate root binds by `use` hides X's home module."""

    def hits(self, name="crate_root_reexport_paths"):
        src = self.root / COMPILER_SRC
        return [str(site) for site in scr.census(self.root, (src,), counters(src)).hits[name]]

    def at(self, rel, *lines):
        return [f"{COMPILER_SRC}/{rel}:{line}" for line in lines]

    def test_path_through_a_root_reexport_counts_and_the_home_path_does_not(self):
        self.src("lib.rs", "mod m;\npub use m::Name;\n")
        self.src("a.rs", "use crate::Name;\nuse crate::m::Name;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1))

    def test_only_depth_one_heads_of_a_brace_list_count_each_at_its_own_line(self):
        self.src("lib.rs", "mod m;\nmod types;\npub use m::{Name, Other};\npub use types::*;\n")
        self.src("types.rs", "pub struct T;\npub struct T2;\n")
        self.src("a.rs", "use crate::{Name, m::Other, types::{T}};\n")
        self.src("b.rs", "use crate::{\n    Name,\n    T2,\n};\n")
        self.assertEqual(self.hits(), [*self.at("a.rs", 1), *self.at("b.rs", 2, 3)])

    def test_an_alias_binds_the_alias_not_the_original(self):
        self.src("lib.rs", "mod m;\npub use m::Orig as Alias;\n")
        self.src("a.rs", "use crate::Alias;\nuse crate::Orig;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1))

    def test_a_root_glob_binds_the_visibility_qualified_column0_items_of_its_module(self):
        self.src("lib.rs", "mod types;\npub use types::*;\n")
        self.src("types.rs", "pub struct A;\npub(crate) fn b() {}\npub use ext::{C, D as E};\n"
                             "struct F;\nimpl A {\n    pub fn g() {}\n}\n"
                             "pub const fn h() {}\npub(super) enum K {}\npub trait Tr {}\n")
        names = ("A", "b", "C", "E", "F", "g", "h", "K", "Tr", "D")
        self.src("a.rs", "".join(f"use crate::{name};\n" for name in names))
        self.assertEqual(self.hits(), self.at("a.rs", 1, 2, 3, 4, 7, 8, 9))

    def test_a_glob_module_path_resolves_through_crate_self_and_mod_rs(self):
        self.src("lib.rs", "mod kinds;\npub use self::kinds::*;\npub use crate::kinds::inner::*;\n")
        self.src("kinds/mod.rs", "pub mod inner;\npub struct A;\n")
        self.src("kinds/inner.rs", "pub struct B;\n")
        self.src("a.rs", "use crate::A;\nuse crate::B;\nuse crate::inner;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1, 2, 3))

    def test_a_root_declaration_shadows_a_glob_item_of_the_same_name(self):
        self.src("lib.rs", "mod types;\nmod scope;\npub use types::*;\npub fn compile() {}\n")
        self.src("types.rs", "pub fn compile() {}\npub fn scope() {}\n")
        self.src("a.rs", "fn f() {\n    crate::compile();\n    crate::scope::X;\n}\n")
        self.assertEqual(self.hits(), [])

    def test_a_super_chain_counts_only_when_it_climbs_to_the_crate_root(self):
        self.src("lib.rs", "mod a;\nmod m;\npub use m::Name;\n")
        self.src("a.rs", "use super::Name;\nuse super::{m, Name};\n\n"
                         "mod tests {\n    use super::Name;\n    use super::super::Name;\n}\n")
        self.src("a/b.rs", "use super::Name;\nuse super::super::Name;\n")
        self.assertEqual(self.hits(), [*self.at("a.rs", 1, 2, 6), *self.at("a/b.rs", 2)])

    def test_a_file_outside_the_counted_crate_is_an_input_error(self):
        self.src("lib.rs", "mod m;\npub use m::Name;\n")
        self.write("crates/other/src/lib.rs", "fn f() {}\n")
        src = self.root / COMPILER_SRC
        with self.assertRaises(scr.RatchetInputError) as caught:
            scr.census(self.root, (src, self.root / "crates/other/src"), counters(src))
        self.assertIn("crates/other/src/lib.rs", str(caught.exception))
        self.assertIn(COMPILER_SRC, str(caught.exception))

    def test_a_root_import_behind_attributes_counts(self):
        self.src("lib.rs", "mod m;\n#[doc(hidden)] pub use m::Hidden;\n"
                           "#[doc(hidden)] #[allow(unused)] pub use m::Both;\n"
                           "#[doc(hidden)]\npub use m::Above;\n")
        self.src("a.rs", "use crate::Hidden;\nuse crate::Both;\nuse crate::Above;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1, 2, 3))

    def test_root_imports_of_any_visibility_count(self):
        self.src("lib.rs", "mod m;\nuse reify_core::SourceSpan;\npub(crate) use m::Inner;\n")
        self.src("a.rs", "use crate::SourceSpan;\nuse crate::Inner;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1, 2))

    def test_comments_and_longer_identifiers_do_not_count_inline_test_code_does(self):
        self.src("lib.rs", "mod a;\nmod m;\npub use m::Name;\n")
        self.src("a.rs", "// crate::Name\n/// [`crate::Name`]\nuse my_crate::Name;\n\n"
                         "#[cfg(test)]\nmod tests {\n    use crate::Name;\n}\n\n"
                         "#[cfg(test)]\nmod t;\n")
        self.src("a/t.rs", "use crate::Name;\n")
        self.assertEqual(self.hits(), self.at("a.rs", 7))

    def names(self):
        return scr.root_use_names(self.root / COMPILER_SRC)

    def test_a_self_leaf_binds_its_parent_and_an_underscore_import_binds_nothing(self):
        self.src("lib.rs", "pub use reify_core::units::{self, Unit};\npub use reify_core::Tr as _;\n")
        self.assertEqual(self.names(), frozenset({"units", "Unit"}))

    def test_a_glob_reexport_inside_a_globbed_module_contributes_no_names(self):
        self.src("lib.rs", "mod types;\npub use types::*;\n")
        self.src("types.rs", "pub struct A;\npub use inner::*;\nmod inner;\n")
        self.src("types/inner.rs", "pub struct Deep;\n")
        self.assertEqual(self.names(), frozenset({"A"}))

    def test_whitespace_around_the_path_separator_still_counts(self):
        self.src("lib.rs", "mod m;\npub use m::{Name, Other};\n")
        self.src("a.rs", "use crate :: Name;\nuse crate ::{ Other };\n")
        self.assertEqual(self.hits(), self.at("a.rs", 1, 2))

    def test_a_malformed_root_use_tree_names_lib_rs_and_its_line(self):
        self.src("lib.rs", "mod m;\npub use m::{a b};\n")
        with self.assertRaises(scr.RatchetInputError) as caught:
            self.names()
        self.assertIn(f"{self.root / COMPILER_SRC / 'lib.rs'}:2", str(caught.exception))
        self.assertIn("cannot read use tree", str(caught.exception))

    def test_an_unresolvable_root_glob_names_lib_rs_and_its_line(self):
        self.src("lib.rs", "mod a;\npub use nowhere::*;\n")
        self.src("a.rs", "fn f() {}\n")
        with self.assertRaises(scr.RatchetInputError) as caught:
            self.hits()
        self.assertIn(f"{self.root / COMPILER_SRC / 'lib.rs'}:2", str(caught.exception))
        self.assertIn("nowhere", str(caught.exception))

    def test_a_missing_crate_root_names_its_path(self):
        self.src("a.rs", "fn f() {}\n")
        with self.assertRaises(scr.RatchetInputError) as caught:
            self.hits()
        self.assertIn(str(self.root / COMPILER_SRC / "lib.rs"), str(caught.exception))


class WildcardImportsDeny(ScratchTree):
    """The predicate behind LiveTree's lint-attribute anchor."""

    def test_only_a_crate_level_deny_of_the_lint_is_recognised(self):
        cases = {
            "#![deny(clippy::wildcard_imports)]": True,
            "#![deny(warnings, clippy::wildcard_imports)]": True,
            "#![deny(clippy::wildcard_imports, warnings)]": True,
            "#![deny( clippy::wildcard_imports )]": True,
            "// #![deny(clippy::wildcard_imports)]": False,
            "#![warn(clippy::wildcard_imports)]": False,
            "#![allow(clippy::wildcard_imports)]": False,
            "#[deny(clippy::wildcard_imports)]": False,
            "#![deny(clippy::wildcard_imports_extra)]": False,
            "    #![deny(clippy::wildcard_imports)]": False,
        }
        for line, recognised in cases.items():
            with self.subTest(line):
                lib_rs = self.src("lib.rs", f"//! crate docs\n{line}\nmod a;\n")
                self.assertEqual(denies_wildcard_imports(lib_rs), recognised)


def child(rel, declared_in, line):
    return scr.CfgTestChild(f"{COMPILER_SRC}/{rel}", scr.Site(f"{COMPILER_SRC}/{declared_in}", line))


class CfgTestChildren(ScratchTree):
    """Only files declared under #[cfg(test)] are skipped; each names its declaration."""

    def assert_counted(self, *rels):
        self.assertEqual(self.skipped(), ())
        self.assertEqual(self.hits("glob_imports"), [f"{COMPILER_SRC}/{rel}:1" for rel in rels])

    def test_child_declared_under_cfg_test_is_skipped_naming_its_declaration(self):
        self.src("a.rs", "fn f() {}\n\n#[cfg(test)]\nmod tests;\n")
        self.src("a/tests.rs", "use super::*;\n")
        self.assertEqual(self.skipped(), (child("a/tests.rs", "a.rs", 4),))
        self.assertEqual(self.hits("glob_imports"), [])

    def test_child_declared_without_the_attribute_is_counted(self):
        self.src("a.rs", "mod tests;\n")
        self.src("a/tests.rs", "use super::*;\n")
        self.assert_counted("a/tests.rs")

    def test_undeclared_tests_file_is_counted(self):
        self.src("a.rs", "fn f() {}\n")
        self.src("a/tests.rs", "use super::*;\n")
        self.assert_counted("a/tests.rs")

    def test_recognised_attribute_blocks_are_skipped(self):
        blocks = {
            "extra attribute below": "#[cfg(test)]\n#[allow(clippy::all)]\nmod tests;\n",
            "extra attribute above": "#[allow(clippy::all)]\n#[cfg(test)]\nmod tests;\n",
            "inner whitespace": "#[cfg( test )]\nmod tests;\n",
            "visibility-qualified mod": "#[cfg(test)]\npub(crate) mod tests;\n",
            "comment between": "#[cfg(test)]\n// the tests\nmod tests;\n",
            "doc comment between": "#[cfg(test)]\n/// unit tests\nmod tests;\n",
            "blank line between": "#[cfg(test)]\n\nmod tests;\n",
            "comment after the attribute": "#[cfg(test)] // unit tests\nmod tests;\n",
            "same-line attribute": "#[cfg(test)] mod tests;\n",
            "two attributes on one line": "#[allow(clippy::all)] #[cfg(test)]\nmod tests;\n",
        }
        for label, block in blocks.items():
            with self.subTest(label):
                self.src("a.rs", block)
                self.src("a/tests.rs", "use super::*;\n")
                self.assertEqual(self.skipped(),
                                 (child("a/tests.rs", "a.rs", block.count("\n")),))
                self.assertEqual(self.hits("glob_imports"), [])

    def test_attribute_separated_from_the_declaration_is_counted(self):
        self.src("a.rs", "#[cfg(test)]\nuse x::y;\nmod tests;\n")
        self.src("a/tests.rs", "use super::*;\n")
        self.assert_counted("a/tests.rs")

    def test_sibling_child_declared_in_lib_rs_is_skipped(self):
        self.src("lib.rs", "#[cfg(test)]\nmod engine_tests;\n")
        self.src("engine_tests.rs", "use super::*;\n")
        self.assertEqual(self.skipped(), (child("engine_tests.rs", "lib.rs", 2),))
        self.assertEqual(self.hits("glob_imports"), [])

    def test_child_of_a_mod_rs_parent_is_skipped(self):
        self.src("conformance/mod.rs", "#[cfg(test)]\nmod tests;\n")
        self.src("conformance/tests.rs", "use super::*;\n")
        self.assertEqual(self.skipped(), (child("conformance/tests.rs", "conformance/mod.rs", 2),))
        self.assertEqual(self.hits("glob_imports"), [])

    def test_directory_module_child_and_its_descendants_are_skipped(self):
        self.src("a.rs", "#[cfg(test)]\nmod tests;\n")
        self.src("a/tests/mod.rs", "use super::*;\nmod helpers;\n")
        self.src("a/tests/helpers.rs", "use super::*;\n")
        self.assertEqual(self.skipped(), (
            child("a/tests/helpers.rs", "a.rs", 2),
            child("a/tests/mod.rs", "a.rs", 2),
        ))
        self.assertEqual(self.hits("glob_imports"), [])

    def test_nested_cfg_test_child_is_skipped_once_naming_the_outermost(self):
        self.src("a.rs", "#[cfg(test)]\nmod tests;\n")
        self.src("a/tests/mod.rs", "#[cfg(test)]\nmod helpers;\n")
        self.src("a/tests/helpers.rs", "use super::*;\n")
        self.assertEqual(self.skipped(), (
            child("a/tests/helpers.rs", "a.rs", 2),
            child("a/tests/mod.rs", "a.rs", 2),
        ))

    def test_indented_declaration_is_not_recognised(self):
        self.src("a.rs", "mod inner {\n    #[cfg(test)]\n    mod tests;\n}\n")
        self.src("a/inner/tests.rs", "use super::*;\n")
        self.assert_counted("a/inner/tests.rs")

    def test_unrecognised_declaration_shapes_fall_to_production(self):
        shapes = {
            "block comment between": "#[cfg(test)]\n/* the tests */\nmod tests;\n",
            "indented declaration": "#[cfg(test)]\n    mod tests;\n",
            "compound cfg": "#[cfg(all(test, feature = \"x\"))]\nmod tests;\n",
            "path attribute": "#[cfg(test)]\n#[path = \"a/tests.rs\"]\nmod tests;\n",
            "same-line path attribute": "#[cfg(test)] #[path = \"a/tests.rs\"] mod tests;\n",
        }
        for label, block in shapes.items():
            with self.subTest(label):
                self.src("a.rs", block)
                self.src("a/tests.rs", "use super::*;\n")
                self.assert_counted("a/tests.rs")


SEED_BASELINE = "# header comment\nglob_reexports 1\nglob_imports 1\ncrate_root_reexport_paths 0\n"


class Verdicts(ScratchTree):
    """The baseline is exact: growth and a stale row are both red."""

    def seed(self):
        self.src("lib.rs", "mod a;\nmod b;\npub use types::*;\npub(crate) use a::*;\n")
        self.src("a.rs", "use super::*;\n")
        self.src("b.rs", "use crate::x;\n")
        self.src("types.rs", "pub struct T;\n")
        self.baseline(SEED_BASELINE)

    def single_violation(self):
        violations = self.report().violations
        self.assertEqual(len(violations), 1, violations)
        return violations[0]

    def assert_green(self):
        report = self.report()
        self.assertEqual(report.violations, (), "\n".join(report.violations))

    def test_seed_is_green_and_reports_counts(self):
        self.seed()
        report = self.report()
        self.assertEqual(report.violations, ())
        self.assertEqual(report.count_lines,
                         ("glob_reexports 1", "glob_imports 1", "crate_root_reexport_paths 0"))

    def test_added_glob_import_is_red_naming_every_counted_line(self):
        self.seed()
        self.append("b.rs", "use super::*;\n")
        violation = self.single_violation()
        for fragment in ("glob_imports: 2 counted", "'glob_imports 1'",
                         f"{COMPILER_SRC}/a.rs:1", f"{COMPILER_SRC}/b.rs:2"):
            self.assertIn(fragment, violation)

    def test_added_glob_reexport_is_red(self):
        self.seed()
        self.append("lib.rs", "pub(crate) use b::*;\n")
        violation = self.single_violation()
        self.assertIn("glob_reexports", violation)
        self.assertIn(f"{COMPILER_SRC}/lib.rs:5", violation)

    def test_allowlisted_line_outside_lib_rs_is_red(self):
        self.seed()
        self.append("a.rs", "pub use types::*;\n")
        violation = self.single_violation()
        self.assertIn("glob_reexports", violation)
        self.assertIn(f"{COMPILER_SRC}/a.rs:2", violation)

    def test_added_crate_root_reexport_path_is_red(self):
        self.seed()
        self.append("b.rs", "use crate::T;\n")
        violation = self.single_violation()
        for fragment in ("crate_root_reexport_paths: 1 counted", f"{COMPILER_SRC}/b.rs:2"):
            self.assertIn(fragment, violation)

    def test_removed_glob_is_red_until_baseline_lowered_then_green(self):
        self.seed()
        self.assert_green()
        self.append("b.rs", "use super::*;\n")
        self.assertIn("glob_imports", self.single_violation())
        self.src("b.rs", "use crate::x;\n")
        self.assert_green()
        self.src("a.rs", "fn f() {}\n")
        violation = self.single_violation()
        for fragment in ("'glob_imports 1'", f"({BASELINE_REL}:3)", "'glob_imports 0'"):
            self.assertIn(fragment, violation)
        self.baseline("# header comment\nglob_reexports 1\nglob_imports 0\n"
                      "crate_root_reexport_paths 0\n")
        self.assert_green()

    def test_report_names_skipped_children(self):
        self.seed()
        self.append("a.rs", "#[cfg(test)]\nmod tests;\n")
        self.src("a/tests.rs", "use super::*;\n")
        report = self.report()
        self.assertEqual(report.violations, ())
        self.assertEqual(report.skipped, (child("a/tests.rs", "a.rs", 3),))

    def test_baseline_input_errors_name_the_input(self):
        path = self.root / BASELINE_REL
        cases = {
            "malformed count": ("# h\nglob_reexports 1\nglob_imports twenty\n", f"{path}:3"),
            "extra field": ("# h\nglob_reexports 1\nglob_imports 1 extra\n", f"{path}:3"),
            "negative count": ("# h\nglob_reexports 1\nglob_imports -1\n", f"{path}:3"),
            "leading zero": ("# h\nglob_reexports 1\nglob_imports 01\n", f"{path}:3"),
            "duplicate row": ("# h\nglob_reexports 1\nglob_imports 1\nglob_imports 1\n",
                              f"{path}:4"),
            "unknown counter": ("glob_reexports 1\nglob_imports 1\nglob_other 1\n", f"{path}:3"),
            "missing counter row": ("# h\nglob_reexports 1\n", "glob_imports"),
        }
        self.seed()
        for label, (text, fragment) in cases.items():
            with self.subTest(label):
                self.baseline(text)
                with self.assertRaises(scr.RatchetInputError) as caught:
                    self.report()
                self.assertIn(str(path), str(caught.exception))
                self.assertIn(fragment, str(caught.exception))
        with self.subTest("missing baseline file"):
            path.unlink()
            with self.assertRaises(scr.RatchetInputError) as caught:
                self.report()
            self.assertIn(str(path), str(caught.exception))

    def test_missing_source_root_names_it(self):
        self.baseline(SEED_BASELINE)
        with self.assertRaises(scr.RatchetInputError) as caught:
            self.report()
        self.assertIn(f"{self.root / COMPILER_SRC}: source root is not a directory",
                      str(caught.exception))


class LiveTree(unittest.TestCase):

    def test_compiler_tree_matches_committed_baseline(self):
        report = namespace_ratchet(REPO_ROOT, BASELINE)
        skipped = [f"skipped {c.path} (#[cfg(test)] mod at {c.declared_at})" for c in report.skipped]
        print("\n" + "\n".join([*report.count_lines, *skipped]), file=sys.stderr, flush=True)
        self.assertEqual(report.violations, (), "\n".join(report.violations))

    def test_compiler_crate_denies_wildcard_imports(self):
        lib_rs = REPO_ROOT / COMPILER_SRC / "lib.rs"
        self.assertTrue(
            denies_wildcard_imports(lib_rs),
            f"{lib_rs.relative_to(REPO_ROOT)} must carry the inner attribute "
            "#![deny(clippy::wildcard_imports)] (PRD D10): it makes a new glob import a "
            "construction-time error under the gate's `cargo clippy --all-targets -- -D warnings`, "
            "the redundant half of this ratchet's count")


if __name__ == "__main__":
    unittest.main()
