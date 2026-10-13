#!/usr/bin/env python3
"""Kinematics typed-dispatch adoption ratchet: PRD
docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md §4 C10 (INV
candidate 5).

Run through the sibling wrapper test_kinematics_typed_dispatch_ratchet.sh,
which run_all.sh discovers. A leaf that changes a row's count sets that row's
baseline to the measured count in the same diff; run
`python3 tests/infra/test_kinematics_typed_dispatch_ratchet.py` to see the
counts.
"""

import bisect
import os
import posixpath
import re
import subprocess
import tempfile
import unittest
from dataclasses import dataclass
from enum import Enum
from itertools import accumulate
from pathlib import Path, PurePosixPath

REPO_ROOT = Path(__file__).resolve().parents[2]
LEXER_LIB = REPO_ROOT / "scripts" / "lib_rust_production_view.sh"
SCAN_ROOTS = ("crates/*/src", "gui/src-tauri/src")


# --- needles: the string literals whose contents the rows read ------------------

JOINT_KIND_TAGS = ("prismatic", "revolute", "coupling", "fixed", "cylindrical",
                   "planar", "spherical")
JOINT_KIND_LITERALS = JOINT_KIND_TAGS + tuple(tag.capitalize() for tag in JOINT_KIND_TAGS)
RELATION_NAMES = ("coincident", "on", "parallel", "antiparallel", "perpendicular",
                  "concentric", "flush", "offset", "tangent", "fasten", "angle",
                  "distance")
RELATION_LITERALS = RELATION_NAMES + tuple("std::" + name for name in RELATION_NAMES)
RECORD_KEYS = ("path_a", "path_b", "chain_a", "chain_b", "closing_joint", "loop_closures")
NEEDLES = JOINT_KIND_LITERALS + RELATION_LITERALS + RECORD_KEYS
NEEDLE_INDEX = {needle: index for index, needle in enumerate(NEEDLES)}
if len(NEEDLE_INDEX) != len(NEEDLES):
    raise ValueError(f"duplicate needle in {NEEDLES}")

NEEDLE_LITERAL_RE = re.compile(
    r'"(?<![\w#\\]")(' + "|".join(map(re.escape, NEEDLES)) + r')"')
TAGGED_RE = re.compile(r'"" __c10_(\d+)__ ""')


def tag_needles(text):
    """Rewrite each `"needle"` into `"" __c10_<i>__ ""`: an identifier between
    two empty strings, so the lexer's state after it is unchanged. The lexer
    then keeps it in code, drops it in a comment and blanks it in a raw string."""
    return NEEDLE_LITERAL_RE.sub(
        lambda match: f'"" __c10_{NEEDLE_INDEX[match.group(1)]}__ ""', text)


# --- the scan: discovery, one lexer pass, test code ---------------------------------

class View(Enum):
    PRODUCTION = "production"
    ALL = "all"


class ScanError(Exception):
    """The scan could not run faithfully; the message names the file or input."""


def discover(root):
    found = {}
    for pattern in SCAN_ROOTS:
        for src in sorted(root.glob(pattern)):
            for path in sorted(src.rglob("*.rs")):
                rel = path.relative_to(root)
                if "tests" not in rel.parts and path.is_file():
                    found[rel.as_posix()] = path
    if not found:
        raise ScanError(f"{root}: no .rs file under {' or '.join(SCAN_ROOTS)}")
    return found


def read_text(rel, path):
    try:
        return path.read_bytes().decode("utf-8", "surrogateescape")
    except OSError as error:
        raise ScanError(f"{rel}: unreadable: {error}") from None


def split_lines(text):
    """The lines awk reads: no empty record after a final newline."""
    lines = text.split("\n")
    return tuple(lines[:-1] if lines[-1] == "" else lines)


LEXER_SPAWN = 'source "$1" && prog="$RUST_LEXER_AWK\n$2" && shift 2 && awk "$prog" "$@"'
FILE_MARK, CODE_MARK, OPEN_MARK = "\x01", "|", "\x02"
LEXER_DRIVER = r"""
function _report_open(file,   state) {
    state = _lexer_open_state()
    if (state != "") print "\002" file "\t" state
}
substr($0, 1, 1) == "\001" {
    if (NR > 1) _report_open(current)
    _lexer_reset()
    current = substr($0, 2)
    print
    next
}
{ print "|" _strip_line($0) }
END { if (NR > 0) _report_open(current) }
"""


def lexer_stream(sources):
    return "".join(FILE_MARK + rel + "\n" + "".join(line + "\n" for line in lines)
                   for rel, lines in sources.items())


def lex(sources, lexer_lib):
    """Every file's lexed lines, from ONE run of the shared lexer."""
    try:
        result = subprocess.run(
            ["bash", "-c", LEXER_SPAWN, "bash", str(lexer_lib), LEXER_DRIVER],
            input=lexer_stream(sources).encode("utf-8", "surrogateescape"),
            capture_output=True, env={**os.environ, "LC_ALL": "C"}, check=False)
    except OSError as error:
        raise ScanError(f"{lexer_lib}: could not start the lexer: {error}") from None
    stderr = result.stderr.decode("utf-8", "replace").strip()
    if result.returncode != 0 or stderr:
        raise ScanError(f"{lexer_lib}: lexer exited {result.returncode}: {stderr}")
    return split_records(result.stdout.decode("utf-8", "surrogateescape"), sources)


def split_records(output, sources):
    lexed = {}
    current = None
    for record in output.split("\n")[:-1]:
        mark, body = record[:1], record[1:]
        if mark == FILE_MARK:
            current = lexed.setdefault(body, [])
        elif mark == CODE_MARK and current is not None:
            current.append(body)
        elif mark == OPEN_MARK:
            name, state = body.rsplit("\t", 1)
            raise ScanError(f"{name}: lexer state unbalanced at EOF ({state})")
        else:
            raise ScanError(f"unexpected lexer output record {record!r}")
    for rel, lines in sources.items():
        emitted = len(lexed.get(rel, ()))
        if emitted != len(lines):
            raise ScanError(f"{rel}: lexer emitted {emitted} lines for {len(lines)}")
    return {rel: tuple(lines) for rel, lines in lexed.items()}


ATTRIBUTE_OR_BRACE_RE = re.compile(r"[{}]|#\s*\[")
NEXT_ATTRIBUTE_RE = re.compile(r"\s*#\s*\[")
TEST_CFG_RE = re.compile(r"\s*cfg\s*\(\s*(?:all\s*\(\s*)?test\s*[,)]")
PATH_ATTRIBUTE_RE = re.compile(r'\s*path\s*=\s*""\s*')
RAW_PATH_ATTRIBUTE_RE = re.compile(r'#\s*\[\s*path\s*=\s*"([^"\\]*)"\s*\]')
MODULE_HEAD_RE = re.compile(r"\s*(?:pub\b(?:\s*\([^()]*\))?\s*)?mod\s+([A-Za-z_]\w*)\s*([{;])")
CLOSERS = {"[": re.compile(r"[\[\]]"), "{": re.compile(r"[{}]"), "(": re.compile(r"[()]")}
MOD_ROOTS = frozenset({"lib.rs", "main.rs", "mod.rs"})


def matching_close(text, open_index):
    """Offset of the bracket closing the `[`, `{` or `(` at open_index."""
    opener = text[open_index]
    depth = 0
    for match in CLOSERS[opener].finditer(text, open_index):
        depth += 1 if match.group() == opener else -1
        if depth == 0:
            return match.start()
    return None


def outer_attributes(text, pos):
    """The [start, end) contents of the run of outer attributes at pos, and
    the offset just after the run."""
    contents = []
    while (attribute := NEXT_ATTRIBUTE_RE.match(text, pos)) is not None:
        close = matching_close(text, attribute.end() - 1)
        if close is None:
            break
        contents.append((attribute.end(), close))
        pos = close + 1
    return contents, pos


@dataclass(frozen=True)
class TestModuleDecl:
    """An out-of-line `#[cfg(test)] mod NAME;` at a file's top level."""
    name: str
    path_value: str | None


@dataclass(frozen=True)
class TestCode:
    """A file's inline test-module spans and its out-of-line test modules."""
    spans: tuple[tuple[int, int], ...]
    declarations: tuple[TestModuleDecl, ...]


def declared_path(rel, raw, text, contents):
    """The `#[path = "…"]` value among an attribute run, read from the RAW
    line because the lexed view blanks it; None when there is none."""
    for start, end in contents:
        if PATH_ATTRIBUTE_RE.fullmatch(text, start, end):
            line = text.count("\n", 0, start)
            value = RAW_PATH_ATTRIBUTE_RE.search(raw[line])
            if value is None:
                raise ScanError(f"{rel}:{line + 1}: unreadable #[path] on a test module")
            return value.group(1)
    return None


def find_test_code(rel, raw, text):
    spans, declarations = [], []
    depth = pos = 0
    while (match := ATTRIBUTE_OR_BRACE_RE.search(text, pos)) is not None:
        pos = match.end()
        if match.group() in "{}":
            depth += 1 if match.group() == "{" else -1
            continue
        contents, after = outer_attributes(text, match.start())
        pos = max(pos, after)
        if not any(TEST_CFG_RE.match(text, start, end) for start, end in contents):
            continue
        module = MODULE_HEAD_RE.match(text, after)
        if module is None:
            continue
        if module.group(2) == "{":
            close = matching_close(text, module.end() - 1)
            if close is None:
                raise ScanError(f"{rel}: unclosed test module {module.group(1)}")
            spans.append((match.start(), close + 1))
            pos = close + 1
        elif depth == 0:
            declarations.append(
                TestModuleDecl(module.group(1), declared_path(rel, raw, text, contents)))
    return TestCode(tuple(spans), tuple(declarations))


def module_dir(declaring):
    """Where the out-of-line modules a file declares live."""
    return declaring.parent if declaring.name in MOD_ROOTS else declaring.parent / declaring.stem


def out_of_line_test_files(test_code):
    """Files of every out-of-line test module: the declared file, and every
    file under its module directory."""
    files, dirs = set(), set()
    for rel, code in test_code.items():
        declaring = PurePosixPath(rel)
        for decl in code.declarations:
            if decl.path_value is None:
                files.add(module_dir(declaring) / f"{decl.name}.rs")
                dirs.add(module_dir(declaring) / decl.name)
            else:
                files.add(PurePosixPath(
                    posixpath.normpath(str(declaring.parent / decl.path_value))))
    return frozenset(rel for rel in test_code
                     if PurePosixPath(rel) in files
                     or not dirs.isdisjoint(PurePosixPath(rel).parents))


def blank(text):
    return "\n".join(" " * len(line) for line in text.split("\n"))


def production_view(text, spans, test_only):
    """text with its test code blanked, offsets and lines preserved."""
    if test_only:
        return blank(text)
    pieces, last = [], 0
    for start, end in spans:
        pieces += [text[last:start], blank(text[start:end])]
        last = end
    pieces.append(text[last:])
    return "".join(pieces)


@dataclass(frozen=True)
class SourceFile:
    """One scanned file as the shared lexer reads it, with needle literals
    in code surviving as tags. Views share offsets and lines."""
    path: str
    all_text: str
    production_text: str
    line_starts: tuple[int, ...]

    def text(self, view):
        return self.all_text if view is View.ALL else self.production_text

    def line_of(self, offset):
        """The 1-based line of an offset into either view."""
        return bisect.bisect_right(self.line_starts, offset)

    def literals(self, view):
        return tuple((self.line_of(match.start()), NEEDLES[int(match.group(1))])
                     for match in TAGGED_RE.finditer(self.text(view)))


@dataclass(frozen=True)
class Tree:
    root: Path
    files: tuple[SourceFile, ...]

    def file(self, rel):
        return next((source for source in self.files if source.path == rel), None)


def source_file(rel, lexed, spans, test_only):
    text = "\n".join(lexed)
    return SourceFile(
        path=rel,
        all_text=text,
        production_text=production_view(text, spans, test_only),
        line_starts=tuple(accumulate((len(line) + 1 for line in lexed[:-1]), initial=0)))


def scan_tree(root, lexer_lib=LEXER_LIB):
    paths = discover(root)
    texts = {rel: read_text(rel, path) for rel, path in paths.items()}
    raw = {rel: split_lines(text) for rel, text in texts.items()}
    lexed = lex({rel: split_lines(tag_needles(text)) for rel, text in texts.items()},
                lexer_lib)
    test_code = {rel: find_test_code(rel, raw[rel], "\n".join(lexed[rel])) for rel in paths}
    test_only = out_of_line_test_files(test_code)
    return Tree(root, tuple(
        source_file(rel, lexed[rel], test_code[rel].spans, rel in test_only)
        for rel in paths))


# --- tests ------------------------------------------------------------------------

class FixtureTree(unittest.TestCase):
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


class ScanRule(FixtureTree):
    """C10's scan rule, clause by clause, on hermetic trees."""

    def scanned(self, rel):
        source = scan_tree(self.root).file(rel)
        self.assertIsNotNone(source, rel)
        return source

    def test_a_cfg_test_module_is_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   'fn production() -> &\'static str {\n'
                   '    "path_b"\n'
                   '}\n'
                   '\n'
                   '#[cfg(test)]\n'
                   'mod tests {\n'
                   '    fn helper() -> &\'static str {\n'
                   '        "path_a"\n'
                   '    }\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((2, "path_b"),))
        self.assertEqual(source.literals(View.ALL), ((2, "path_b"), (8, "path_a")))

    def test_b_cfg_all_test_module_is_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(all(test, feature = "x"))]\n'
                   'mod t {\n'
                   '    const K: &str = "path_a";\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ())
        self.assertEqual(source.literals(View.ALL), ((3, "path_a"),))

    def test_c_file_level_cfg_test_use_keeps_the_file_production(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(test)]\n'
                   'use std::fmt;\n'
                   '\n'
                   'fn production() -> &\'static str {\n'
                   '    "path_a"\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((5, "path_a"),))

    def test_d_comments_and_raw_strings_yield_no_literal(self):
        self.write("crates/fixture/src/lib.rs",
                   '// "path_a"\n'
                   'fn f() {\n'
                   '    x(); // "path_a"\n'
                   '    /* "path_a" */\n'
                   '    /*\n'
                   '       "path_a"\n'
                   '    */\n'
                   '    let r = r#" leading "path_a" trailing "#;\n'
                   '    let genuine = "path_a";\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.ALL), ((9, "path_a"),))
        self.assertEqual(source.literals(View.PRODUCTION), ((9, "path_a"),))

    def test_e_braces_in_literals_do_not_end_a_test_module(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(test)]\n'
                   'mod tests {\n'
                   "    const C: char = '}';\n"
                   '    const S: &str = "}";\n'
                   '    const K: &str = "path_a";\n'
                   '}\n'
                   'fn production() -> &\'static str { "path_b" }\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((7, "path_b"),))

    def test_f_files_under_a_tests_directory_are_not_scanned(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        self.write("crates/fixture/src/tests/helpers.rs", 'const K: &str = "path_a";\n')
        self.write("gui/src-tauri/src/tests/x.rs", 'const K: &str = "path_a";\n')
        self.write("gui/src-tauri/src/engine.rs", 'const K: &str = "path_a";\n')
        tree = scan_tree(self.root)
        self.assertIsNone(tree.file("crates/fixture/src/tests/helpers.rs"))
        self.assertIsNone(tree.file("gui/src-tauri/src/tests/x.rs"))
        engine = tree.file("gui/src-tauri/src/engine.rs")
        self.assertIsNotNone(engine)
        self.assertEqual(engine.literals(View.PRODUCTION), ((1, "path_a"),))

    def test_g_out_of_line_test_modules_are_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   'mod prod;\n'
                   '#[cfg(test)]\n'
                   'mod kin_tests;\n'
                   '#[cfg(test)]\n'
                   '#[path = "elsewhere.rs"]\n'
                   'mod other;\n')
        seeded = 'const K: &str = "path_a";\n'
        for rel in ("crates/fixture/src/kin_tests.rs",
                    "crates/fixture/src/kin_tests/deep.rs",
                    "crates/fixture/src/elsewhere.rs",
                    "crates/fixture/src/prod.rs"):
            self.write(rel, seeded)
        tree = scan_tree(self.root)
        for rel in ("crates/fixture/src/kin_tests.rs",
                    "crates/fixture/src/kin_tests/deep.rs",
                    "crates/fixture/src/elsewhere.rs"):
            with self.subTest(rel=rel):
                source = tree.file(rel)
                self.assertEqual(source.literals(View.PRODUCTION), ())
                self.assertEqual(source.literals(View.ALL), ((1, "path_a"),))
        prod = tree.file("crates/fixture/src/prod.rs")
        self.assertEqual(prod.literals(View.PRODUCTION), ((1, "path_a"),))

    def test_h_multi_line_calls_are_joined(self):
        self.write("crates/fixture/src/lib.rs",
                   'fn f() {\n'
                   '    eval_builtin(\n'
                   '        "snapshot",\n'
                   '        &[]);\n'
                   '}\n')
        text = self.scanned("crates/fixture/src/lib.rs").text(View.PRODUCTION)
        self.assertEqual(len(re.findall(r'\beval_builtin\s*\(\s*""', text)), 1)

    def test_i_unterminated_string_fails_loud_naming_the_file(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        self.write("crates/fixture/src/broken.rs", 'const K: &str = "open;\n')
        with self.assertRaises(ScanError) as caught:
            scan_tree(self.root)
        self.assertIn("crates/fixture/src/broken.rs", str(caught.exception))

    def test_i_missing_lexer_lib_fails_loud(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        with self.assertRaises(ScanError):
            scan_tree(self.root, lexer_lib=self.root / "no-such-lexer.sh")

    def test_i_a_tree_with_no_rust_file_fails_loud(self):
        self.write("crates/fixture/README.md", "no rust here\n")
        with self.assertRaises(ScanError):
            scan_tree(self.root)


C10_ROW_IDS = frozenset({
    "joint-kind-string-dispatch", "joint-kinds-const", "internal-eval-builtin",
    "relation-name-match", "record-key-literal", "strip-world-sentinel",
})


def synthetic_row(**fields):
    defaults = dict(row_id="synthetic", scope=None, exempt=(), view=View.PRODUCTION,
                    pattern=lambda source, view: (), baseline=2, target=0,
                    lowered_by="the test")
    return Row(**{**defaults, **fields})


class RowContract(unittest.TestCase):
    """Row invariants, and the verdict each measurement earns."""

    def test_a_row_rejects_an_unreachable_or_unowned_target(self):
        for fields in (dict(baseline=1, target=2), dict(target=-1),
                       dict(lowered_by="")):
            with self.subTest(**{key: str(value) for key, value in fields.items()}):
                with self.assertRaises(ValueError) as caught:
                    synthetic_row(**fields)
                self.assertIn("synthetic", str(caught.exception))

    def test_rows_are_exactly_the_six_c10_rows(self):
        ids = [entry.row_id for entry in ROWS]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(set(ids), C10_ROW_IDS)
        for row_id in C10_ROW_IDS:
            self.assertEqual(row(row_id).row_id, row_id)

    def test_verdicts(self):
        subject = synthetic_row(baseline=2)
        hits = ("a.rs:1 one", "b.rs:2 two", "c.rs:3 three")
        ok = verdict(subject, Measurement(hits[:2], files_in_scope=3))
        self.assertIs(ok.status, Status.OK)
        self.assertEqual(ok.count, 2)
        grew = verdict(subject, Measurement(hits, files_in_scope=3))
        self.assertIs(grew.status, Status.GREW)
        self.assertEqual(grew.count, 3)
        for hit in hits:
            self.assertIn(hit, grew.message)
        stale = verdict(subject, Measurement(hits[:1], files_in_scope=3))
        self.assertIs(stale.status, Status.STALE)
        self.assertEqual(stale.count, 1)
        vacuous = verdict(subject, Measurement((), files_in_scope=0))
        self.assertIs(vacuous.status, Status.VACUOUS_SCOPE)


JOINT_DISPATCH_FN = (
    'fn kind_code(tag: &str) -> u8 {\n'
    '    match tag {\n'
    '        "prismatic" => 1,\n'
    '        "Revolute" => 2,\n'
    '        _ => 0,\n'
    '    }\n'
    '}\n')


def in_test_module(text):
    return "#[cfg(test)]\nmod tests {\n" + text + "}\n"


class SeededFixtures(FixtureTree):
    """Per row: a seeded construct is exactly one hit, for that row only, and
    reds the row on top of the real tree; each clear twin is no hit."""

    def scan_files(self, files):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        for rel, text in files.items():
            path = Path(tmp.name) / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return scan_tree(Path(tmp.name))

    def count(self, row_id, files):
        return len(measure(row(row_id), self.scan_files(files)).hits)

    def assert_seeded(self, row_id, rel, text, line):
        tree = self.scan_files({rel: text})
        seeded = measure(row(row_id), tree)
        self.assertEqual(len(seeded.hits), 1, seeded.hits)
        self.assertTrue(seeded.hits[0].startswith(f"{rel}:{line} "), seeded.hits)
        for other in ROWS:
            if other.row_id != row_id:
                with self.subTest(independent_of=other.row_id):
                    self.assertEqual(measure(other, tree).hits, ())
        real = measure(row(row_id), real_tree())
        grown = Measurement(real.hits + seeded.hits, real.files_in_scope)
        self.assertIs(verdict(row(row_id), grown).status, Status.GREW)

    def assert_clear(self, row_id, twins):
        for name, files in twins.items():
            with self.subTest(twin=name):
                self.assertEqual(self.count(row_id, files), 0)

    def test_joint_kind_string_dispatch(self):
        row_id = "joint-kind-string-dispatch"
        self.assert_seeded(row_id, "crates/reify-stdlib/src/fixture.rs",
                           JOINT_DISPATCH_FN, 1)
        with self.subTest(seed="const array"):
            self.assertEqual(self.count(row_id, {
                "crates/reify-stdlib/src/fixture.rs":
                    'const KINDS: [&str; 2] = ["planar", "spherical"];\n'}), 1)
        self.assert_clear(row_id, {
            "one kind, two spellings": {
                "crates/reify-stdlib/src/fixture.rs":
                    'fn f(t: &str) -> bool { t == "prismatic" || t == "Prismatic" }\n'},
            "one kind per fn": {
                "crates/reify-stdlib/src/fixture.rs":
                    'fn f() -> &\'static str { "prismatic" }\n'
                    'fn g() -> &\'static str { "revolute" }\n'},
            "reify-ir joint_kind.rs home": {
                "crates/reify-ir/src/joint_kind.rs": JOINT_DISPATCH_FN},
            "stdlib Joint home": {
                "crates/reify-stdlib/src/joints/joint.rs": JOINT_DISPATCH_FN},
            "test module": {
                "crates/reify-stdlib/src/fixture.rs": in_test_module(JOINT_DISPATCH_FN)},
        })

    def test_joint_kinds_const(self):
        row_id = "joint-kinds-const"
        self.assert_seeded(row_id, "crates/reify-stdlib/src/fixture.rs", in_test_module(
            'fn every() -> usize { DRIVING_JOINT_KINDS.len() }\n'), 3)
        self.assert_clear(row_id, {
            "comment": {"crates/reify-stdlib/src/fixture.rs": '// JOINT_KINDS\nfn f() {}\n'},
            "string": {"crates/reify-stdlib/src/fixture.rs":
                           'const S: &str = "JOINT_KINDS";\n'},
        })

    def test_internal_eval_builtin(self):
        row_id = "internal-eval-builtin"
        seeded_call = ('fn f() {\n'
                       '    eval_builtin(\n'
                       '        "snapshot", &[]);\n'
                       '}\n')
        self.assert_seeded(row_id, "crates/reify-stdlib/src/sweep.rs", seeded_call, 2)
        self.assert_clear(row_id, {
            "builtin named by a variable": {
                "crates/reify-stdlib/src/sweep.rs":
                    'fn f(name: &str) { eval_builtin(name, &[]); }\n'},
            "out-of-scope module": {"crates/reify-stdlib/src/geometry.rs": seeded_call},
            "test module": {"crates/reify-stdlib/src/sweep.rs": in_test_module(seeded_call)},
        })

    def test_relation_name_match(self):
        row_id = "relation-name-match"
        rel = "crates/reify-constraints/src/solvespace.rs"
        self.assert_seeded(row_id, rel,
                           'fn f(qn: &str) -> bool {\n'
                           '    qn.contains("antiparallel")\n'
                           '}\n', 2)
        with self.subTest(seed="alternation arm"):
            self.assertEqual(self.count(row_id, {rel:
                'fn g(name: &str) -> u8 {\n'
                '    match name {\n'
                '        "coincident" | "std::on" => 1,\n'
                '        _ => 0,\n'
                '    }\n'
                '}\n'}), 2)
        with self.subTest(seed="equality"):
            self.assertEqual(self.count(row_id, {rel:
                'fn h(name: &str) -> bool { name == "fasten" }\n'}), 1)
        self.assert_clear(row_id, {
            "phrase output": {rel: 'fn p() -> String { "parallel".to_string() }\n'},
            "not a relation name": {rel:
                'fn f(qn: &str) -> bool { qn.contains("pt_pt_distance") }\n'},
            "out-of-scope file": {"crates/reify-constraints/src/other.rs":
                'fn f(qn: &str) -> bool { qn.contains("antiparallel") }\n'},
        })

    def test_record_key_literal(self):
        row_id = "record-key-literal"
        seeded_get = ('fn f(m: &Map) -> Option<&Value> {\n'
                      '    m.get("chain_a")\n'
                      '}\n')
        self.assert_seeded(row_id, "crates/reify-eval/src/modal_ops.rs", seeded_get, 2)
        self.assert_clear(row_id, {
            "mechanism.rs home": {"crates/reify-stdlib/src/mechanism.rs": seeded_get},
            "loop_closure_record.rs home": {
                "crates/reify-stdlib/src/loop_closure_record.rs": seeded_get},
            "comment": {"crates/reify-eval/src/modal_ops.rs":
                            'fn f() {}\n// "chain_a"\n'},
        })

    def test_strip_world_sentinel(self):
        row_id = "strip-world-sentinel"
        definition = 'fn strip_world_sentinel() {}\n'
        self.assert_seeded(row_id, "crates/reify-stdlib/src/snapshot.rs", definition, 1)
        self.assert_clear(row_id, {
            "test module": {"crates/reify-stdlib/src/snapshot.rs": in_test_module(definition)},
        })


class RealTreeRows(unittest.TestCase):
    """The six gate cases: each row's count on the real tree is its baseline."""

    def assert_row_ok(self, row_id):
        subject = row(row_id)
        outcome = verdict(subject, measure(subject, real_tree()))
        self.assertIs(outcome.status, Status.OK, outcome.message)

    def test_joint_kind_string_dispatch(self):
        self.assert_row_ok("joint-kind-string-dispatch")

    def test_joint_kinds_const(self):
        self.assert_row_ok("joint-kinds-const")

    def test_internal_eval_builtin(self):
        self.assert_row_ok("internal-eval-builtin")

    def test_relation_name_match(self):
        self.assert_row_ok("relation-name-match")

    def test_record_key_literal(self):
        self.assert_row_ok("record-key-literal")

    def test_strip_world_sentinel(self):
        self.assert_row_ok("strip-world-sentinel")


if __name__ == "__main__":
    unittest.main()
