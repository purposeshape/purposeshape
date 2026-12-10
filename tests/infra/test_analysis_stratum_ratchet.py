#!/usr/bin/env python3
"""Analysis-stratum ratchet rows.

PRD docs/prds/v0_6/analysis-stratum.md §10 "Ratchet rows". The discovered
member is the sibling wrapper tests/infra/test_analysis_stratum_ratchet.sh.
This file names only the `wire-codec-copy` row; later S5 leaves add their rows
to ROWS. Run this file directly to print each row's measured count.

A row counts pattern matches in each scanned file's production text: the file
cut at its first top-level `#[cfg(test)]`, read as a column-0 `#[cfg(test)]`
attributing an inline `mod NAME {` block. A column-0 `#[cfg(test)]` on an
out-of-line `mod NAME;` or on any other item does not cut, so an early
`#[cfg(test)] mod test_support;` cannot hide the rest of its file.
"""

import re
import tempfile
import unittest
from dataclasses import dataclass, replace
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

RUST_SOURCES = "crates/*/src/**/*.rs"
GUI_SOURCES = "gui/src-tauri/src/**/*.rs"


@dataclass(frozen=True)
class Row:
    row_id: str
    pattern: re.Pattern
    scan: tuple[str, ...]
    excluded: tuple[str, ...]
    baseline: int
    lowered_by: str

    def __post_init__(self):
        if not self.row_id:
            raise ValueError("ratchet row has an empty row_id")
        if not self.scan:
            raise ValueError(f"ratchet row {self.row_id}: empty scan")
        if not self.lowered_by:
            raise ValueError(f"ratchet row {self.row_id}: empty lowered_by")
        if self.baseline < 0:
            raise ValueError(f"ratchet row {self.row_id}: negative baseline {self.baseline}")


@dataclass(frozen=True)
class RowResult:
    row: Row
    vacuous_globs: tuple[str, ...]
    hits: tuple[str, ...]

    @property
    def count(self) -> int:
        return len(self.hits)

    @property
    def violation(self) -> str | None:
        row = self.row
        prefix = f"analysis-stratum ratchet: row {row.row_id} (lowered by {row.lowered_by})"
        parts = [f"{prefix}: scan '{glob}' matches no file" for glob in self.vacuous_globs]
        measured = f"{prefix}: {self.count} occurrence(s)"
        if self.count > row.baseline:
            parts.append(f"{measured}, baseline {row.baseline}: {', '.join(self.hits)}")
        elif self.count < row.baseline:
            parts.append(f"{measured}, below baseline {row.baseline}; stale baseline: "
                         f"lower `{row.row_id}` to {self.count} in the same diff")
        return "\n".join(parts) or None

    @property
    def summary(self) -> str:
        row = self.row
        return f"{row.row_id} {self.count}/{row.baseline} (lowered by {row.lowered_by})"


CFG_TEST_LINE = re.compile(r"#\[cfg\(test\)\][ \t]*")
ATTRIBUTE_LINE = re.compile(r"[ \t]*#!?\[")
INLINE_MOD_LINE = re.compile(r"[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+\w+[ \t]*\{")


def production_text(text: str) -> str:
    """`text` cut at its first column-0 `#[cfg(test)]` whose attributed item
    (the next non-blank, non-attribute line) opens an inline `mod NAME {`."""
    lines = text.splitlines(keepends=True)
    for index, line in enumerate(lines):
        if not CFG_TEST_LINE.fullmatch(line.rstrip("\r\n")):
            continue
        item = next((later for later in lines[index + 1:]
                     if later.strip() and not ATTRIBUTE_LINE.match(later)), "")
        if INLINE_MOD_LINE.match(item):
            return "".join(lines[:index])
    return text


def is_excluded(path: str, excluded: tuple[str, ...]) -> bool:
    return any(path.startswith(entry) if entry.endswith("/") else path == entry
               for entry in excluded)


def glob_files(root: Path, glob: str, excluded: tuple[str, ...]) -> set[str]:
    return {path.relative_to(root).as_posix() for path in root.glob(glob)
            if path.is_file() and not is_excluded(path.relative_to(root).as_posix(), excluded)}


def evaluate_row(row: Row, root: Path) -> RowResult:
    per_glob = {glob: glob_files(root, glob, row.excluded) for glob in row.scan}
    files = sorted(set().union(*per_glob.values()))
    hits = []
    for rel in files:
        text = production_text((root / rel).read_text(encoding="utf-8"))
        hits.extend(f"{rel}:{text.count(chr(10), 0, match.start()) + 1}"
                    for match in row.pattern.finditer(text))
    return RowResult(row=row,
                     vacuous_globs=tuple(glob for glob in row.scan if not per_glob[glob]),
                     hits=tuple(hits))


def evaluate(rows, root) -> tuple[RowResult, ...]:
    return tuple(evaluate_row(row, Path(root)) for row in rows)


VISIBILITY = r"(?:pub(?:\([^)]*\))?[ \t]+)?"
WIRE_CODEC_FNS = ("read_f64_slab", "write_f64_slab", "severity_to_u8", "severity_from_u8")
WIRE_CODEC_CONST = "MAX_F64_ELEMENTS"
WIRE_CODEC_COPY = Row(
    row_id="wire-codec-copy",
    pattern=re.compile(
        rf"^[ \t]*{VISIBILITY}(?:(?:const|unsafe|async)[ \t]+)*fn[ \t]+"
        rf"(?:{'|'.join(WIRE_CODEC_FNS)})\b"
        rf"|^[ \t]*{VISIBILITY}const[ \t]+{WIRE_CODEC_CONST}\b",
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
    "pub fn read_f64_slab<R: Read>(r: &mut R, len: usize) {}\n"
    "fn write_f64_slab<W: Write>(w: &mut W, slab: &[f64]) {}\n"
    "pub(crate) fn severity_to_u8(s: Severity) -> u8 { 0 }\n"
    "fn severity_from_u8(b: u8) {}\n"
    "pub const MAX_F64_ELEMENTS: u64 = 1 << 24;\n"
)
SEEDED_FILE = "crates/x/src/lib.rs"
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

    def test_definitions_under_reify_core_are_not_counted(self):
        self.write("crates/reify-core/src/persistent_cache.rs", SEEDED_DEFINITIONS)
        result = self.evaluate()
        self.assertEqual(result.count, 0)
        self.assertIsNone(result.violation)

    def test_definition_inside_inline_cfg_test_module_is_not_counted(self):
        self.write(SEEDED_FILE, "fn production() {}\n#[cfg(test)]\nmod tests {\n"
                                "    fn read_f64_slab() {}\n}\n")
        self.assertEqual(self.evaluate().count, 0)

    def test_attributes_between_cfg_test_and_inline_module_still_cut(self):
        self.write(SEEDED_FILE, "#[cfg(test)]\n#[allow(dead_code)]\n\npub(crate) mod tests {\n"
                                "    fn read_f64_slab() {}\n}\n")
        self.assertEqual(self.evaluate().count, 0)

    def test_cfg_test_on_out_of_line_module_or_indented_does_not_cut(self):
        for prelude in ("#[cfg(test)]\nmod tests;\n", "    #[cfg(test)]\nmod tests {\n}\n",
                        "#[cfg(test)]\nfn helper() {}\n"):
            with self.subTest(prelude=prelude):
                self.write(SEEDED_FILE, prelude + "fn read_f64_slab() {}\n")
                result = self.evaluate()
                self.assertEqual(result.count, 1)
                line = prelude.count("\n") + 1
                self.assertEqual(result.hits, (f"{SEEDED_FILE}:{line}",))

    def test_non_definitions_are_not_counted(self):
        self.write(SEEDED_FILE,
                   "// fn read_f64_slab\n"
                   "use reify_core::persistent_cache::read_f64_slab;\n"
                   "fn decode() { let v = read_f64_slab(&mut r, n)?; }\n"
                   "fn check() { check_len(\"x\", n, MAX_F64_ELEMENTS)?; }\n"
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
