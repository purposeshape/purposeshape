#!/usr/bin/env python3
"""Analysis-stratum ratchet rows.

PRD docs/prds/v0_6/analysis-stratum.md §10 "Ratchet rows". The discovered
member is the sibling wrapper tests/infra/test_analysis_stratum_ratchet.sh.
This file names only the `wire-codec-copy` row; later S5 leaves add their rows
to ROWS. The row engine, with the production-text rule every row counts over,
is tests/infra/analysis_stratum_ratchet_engine.py; the RowEngine cases pin it.
Run this file directly to print each row's measured count.
"""

import re
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))

from analysis_stratum_ratchet_engine import Row, RowResult, evaluate, production_text  # noqa: E402

RUST_SOURCES = "crates/*/src/**/*.rs"
GUI_SOURCES = "gui/src-tauri/src/**/*.rs"

VISIBILITY = r"(?:pub(?:\([^)]*\))?[ \t]+)?"
# The wire primitives reify-core's persistent_cache defines, exactly once each.
WIRE_CODEC_FNS = ("read_slab", "write_slab", "severity_to_u8", "severity_from_u8")
WIRE_CODEC_CONST = "MAX_SLAB_ELEMENTS"
# What a copy outside reify-core looks like: any slab codec, typed or generic
# (`read_slab`, a revived `read_f64_slab`, a `write_u32x3_slab`), the severity
# pair, and the slab cap under its current or its retired name.
SLAB_CODEC_FAMILY = r"(?:read|write)_(?:\w+_)?slab"
WIRE_CODEC_CONSTS = (WIRE_CODEC_CONST, "MAX_F64_ELEMENTS")
WIRE_CODEC_COPY = Row(
    row_id="wire-codec-copy",
    pattern=re.compile(
        rf"^[ \t]*{VISIBILITY}(?:(?:const|unsafe|async)[ \t]+)*fn[ \t]+"
        rf"(?:{SLAB_CODEC_FAMILY}|severity_to_u8|severity_from_u8)\b"
        rf"|^[ \t]*{VISIBILITY}const[ \t]+(?:{'|'.join(WIRE_CODEC_CONSTS)})\b",
        re.MULTILINE),
    scan=(RUST_SOURCES, GUI_SOURCES),
    excluded=("crates/reify-core/",),
    baseline=0,
    lowered_by="α #8984",
)

ROWS = (WIRE_CODEC_COPY,)

WIRE_CODEC_HOME = "crates/reify-core/src/persistent_cache.rs"


class LiveTree(unittest.TestCase):

    def test_every_exclusion_names_a_live_path(self):
        for row in ROWS:
            for entry in row.excluded:
                with self.subTest(row=row.row_id, entry=entry):
                    self.assertTrue((REPO_ROOT / entry).exists(), f"{entry} names no path")


def _live_row_test(row: Row):
    def test(self):
        (result,) = evaluate((row,), REPO_ROOT)
        print(result.summary)
        self.assertIsNone(result.violation, result.violation)
    return test


for _row in ROWS:
    setattr(LiveTree, f"test_row_{_row.row_id.replace('-', '_')}", _live_row_test(_row))


class WireCodecHome(unittest.TestCase):

    def test_reify_core_defines_each_wire_primitive_exactly_once(self):
        home = replace(WIRE_CODEC_COPY, row_id="wire-codec-home", scan=(WIRE_CODEC_HOME,),
                       excluded=())
        text = production_text((REPO_ROOT / WIRE_CODEC_HOME).read_text(encoding="utf-8"))
        names = sorted(re.search(r"\w+$", match.group(0)).group(0)
                       for match in home.pattern.finditer(text))
        self.assertEqual(names, sorted(WIRE_CODEC_FNS + (WIRE_CODEC_CONST,)))
        (result,) = evaluate((home,), REPO_ROOT)
        self.assertEqual(result.vacuous_globs, ())
        self.assertEqual(result.count, 5, result.hits)


SEEDED_DEFINITIONS = (
    "pub fn read_slab<T: SlabElement, R: Read>(r: &mut R, len: usize) {}\n"
    "fn write_slab<T: SlabElement, W: Write>(w: &mut W, slab: &[T]) {}\n"
    "pub(crate) fn severity_to_u8(s: Severity) -> u8 { 0 }\n"
    "fn severity_from_u8(b: u8) {}\n"
    "pub const MAX_SLAB_ELEMENTS: u64 = 1 << 24;\n"
)
SEEDED_FILE = "crates/x/src/lib.rs"
TEST_MODULE_WITH_LEXICAL_BRACES = r"""#[cfg(test)]
mod tests {
    // }
    /* } /* nested } */ } */
    const S: &str = "}\"}";
    const R: &str = r#"
"}
"#;
    const B: &[u8] = br"}";
    const C: char = '}';
    const E: char = '\'';
    const U: char = '\u{7D}';
    fn f<'a>(x: &'a str) -> &'a str { x }
    fn severity_to_u8() {}
}
fn severity_from_u8() {}
"""
GUI_PLACEHOLDER = "gui/src-tauri/src/main.rs"


class RowEngine(unittest.TestCase):

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.write(SEEDED_FILE, "")
        self.write(GUI_PLACEHOLDER, "fn main() {}\n")

    def write(self, rel: str, text: str):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def evaluate(self, row: Row = WIRE_CODEC_COPY) -> RowResult:
        (result,) = evaluate((row,), self.root)
        return result

    def test_seeded_copy_counts_every_definition_and_lists_each_hit(self):
        self.write(SEEDED_FILE, SEEDED_DEFINITIONS)
        result = self.evaluate()
        self.assertEqual(result.count, 5)
        for line in range(1, 6):
            self.assertIn(f"{SEEDED_FILE}:{line}", result.violation)

    def test_typed_slab_codec_copies_count_one_hit_per_line(self):
        self.write(SEEDED_FILE, "fn read_u32x3_slab<R: Read>(r: &mut R, len: usize) {}\n"
                                "pub(crate) fn write_i32x3_slab() {}\n")
        result = self.evaluate()
        self.assertEqual(result.count, 2)
        self.assertEqual(result.hits, (f"{SEEDED_FILE}:1", f"{SEEDED_FILE}:2"))

    def test_retired_names_still_count_as_copies(self):
        self.write(SEEDED_FILE, "fn read_f64_slab() {}\npub const MAX_F64_ELEMENTS: u64 = 1;\n")
        self.assertEqual(self.evaluate().count, 2)

    def test_definitions_under_reify_core_are_not_counted(self):
        self.write("crates/reify-core/src/persistent_cache.rs", SEEDED_DEFINITIONS)
        result = self.evaluate()
        self.assertEqual(result.count, 0)
        self.assertIsNone(result.violation)

    def test_definition_inside_inline_cfg_test_module_is_not_counted(self):
        self.write(SEEDED_FILE, "fn production() {}\n#[cfg(test)]\nmod tests {\n"
                                "    fn read_f64_slab() {}\n}\n")
        self.assertEqual(self.evaluate().count, 0)

    def test_attributes_between_cfg_test_and_inline_module_still_blank_it(self):
        self.write(SEEDED_FILE, "#[cfg(test)]\n#[allow(dead_code)]\n\npub(crate) mod tests {\n"
                                "    fn read_f64_slab() {}\n}\n")
        self.assertEqual(self.evaluate().count, 0)

    def test_cfg_test_on_out_of_line_module_or_indented_does_not_blank(self):
        for prelude in ("#[cfg(test)]\nmod tests;\n", "    #[cfg(test)]\nmod tests {\n}\n",
                        "#[cfg(test)]\nfn helper() {}\n"):
            with self.subTest(prelude=prelude):
                self.write(SEEDED_FILE, prelude + "fn read_f64_slab() {}\n")
                result = self.evaluate()
                self.assertEqual(result.count, 1)
                line = prelude.count("\n") + 1
                self.assertEqual(result.hits, (f"{SEEDED_FILE}:{line}",))

    def test_items_after_each_inline_cfg_test_module_count_at_their_own_line(self):
        self.write(SEEDED_FILE, "#[cfg(test)]\n#[allow(clippy::items_after_test_module)]\n"
                                "mod a {\n    fn read_f64_slab() {}\n}\n"
                                "pub fn write_f64_slab() {}\n"
                                "#[cfg(test)]\nmod b {\n    fn severity_to_u8() {}\n}\n"
                                "fn severity_from_u8() {}\n")
        self.assertEqual(self.evaluate().hits, (f"{SEEDED_FILE}:6", f"{SEEDED_FILE}:11"))

    def test_braces_in_comments_and_literals_do_not_close_a_test_module(self):
        self.write(SEEDED_FILE, TEST_MODULE_WITH_LEXICAL_BRACES)
        self.assertEqual(self.evaluate().hits, (f"{SEEDED_FILE}:16",))

    def test_unclosed_inline_cfg_test_module_blanks_to_end_of_file(self):
        self.write(SEEDED_FILE, "#[cfg(test)]\nmod tests {\n    fn read_f64_slab() {}\n"
                                "fn write_f64_slab() {}\n")
        self.assertEqual(self.evaluate().count, 0)

    def test_file_of_a_cfg_test_out_of_line_module_is_not_scanned(self):
        self.write(SEEDED_FILE, "#[cfg(test)]\nmod test_support;\nmod helpers;\n"
                                "#[cfg(test)]\n#[path = \"elsewhere.rs\"]\nmod pathed;\n")
        self.write("crates/x/src/test_support.rs", "pub fn read_f64_slab() {}\n")
        self.write("crates/x/src/test_support/deep.rs", "fn write_f64_slab() {}\n")
        self.write("crates/x/src/helpers.rs", "fn severity_to_u8() {}\n")
        self.write("crates/x/src/elsewhere.rs", "fn severity_from_u8() {}\n")
        self.assertEqual(self.evaluate().hits,
                         ("crates/x/src/elsewhere.rs:1", "crates/x/src/helpers.rs:1"))

    def test_non_definitions_are_not_counted(self):
        self.write(SEEDED_FILE,
                   "// fn read_slab\n"
                   "use reify_core::persistent_cache::read_slab;\n"
                   "fn decode() { let v = read_slab::<f64, _>(&mut r, n)?; }\n"
                   "fn check() { check_len(\"x\", n, MAX_SLAB_ELEMENTS)?; }\n"
                   "fn read_f64_slab_le() {}\n")
        result = self.evaluate()
        self.assertEqual(result.count, 0, result.hits)

    def test_count_below_baseline_reports_a_stale_baseline(self):
        result = self.evaluate(replace(WIRE_CODEC_COPY, baseline=1))
        self.assertEqual(result.count, 0)
        self.assertIn("wire-codec-copy", result.violation)
        self.assertIn("stale baseline: lower `wire-codec-copy` to 0 in the same diff",
                      result.violation)

    def test_scan_matching_no_file_reports_vacuity(self):
        row = replace(WIRE_CODEC_COPY, scan=("crates/absent/src/**/*.rs",))
        result = self.evaluate(row)
        self.assertIn("wire-codec-copy", result.violation)
        self.assertIn("scan 'crates/absent/src/**/*.rs' matches no file", result.violation)

    def test_row_rejects_malformed_fields_naming_the_row(self):
        for field, value in (("scan", ()), ("lowered_by", ""), ("baseline", -1)):
            with self.subTest(field=field):
                with self.assertRaisesRegex(ValueError, "wire-codec-copy"):
                    replace(WIRE_CODEC_COPY, **{field: value})
        with self.assertRaisesRegex(ValueError, "empty row_id"):
            replace(WIRE_CODEC_COPY, row_id="")


if __name__ == "__main__":
    unittest.main()
