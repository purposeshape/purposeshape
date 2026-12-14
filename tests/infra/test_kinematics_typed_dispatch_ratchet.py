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
import functools
import os
import posixpath
import re
import shutil
import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from enum import Enum
from itertools import accumulate
from pathlib import Path, PurePosixPath
from unittest import mock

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
# The lib's LOCALE CONTRACT: a UTF-8 locale, never LC_ALL=C, whatever the caller exported.
LEXER_LOCALE = {"LC_ALL": "C.UTF-8"}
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


MULTIBYTE_PROBE = 'BEGIN { print length("é") }'


def require_multibyte_awk(env, lexer_lib):
    """The LOCALE CONTRACT's precondition: awk counts "é" as one character.
    A byte-mode awk (mawk under any locale) mis-lexes non-ASCII char literals."""
    try:
        probe = subprocess.run(["awk", MULTIBYTE_PROBE.encode("utf-8")],
                               capture_output=True, env=env, check=False)
    except OSError as error:
        raise ScanError(f"awk: could not start: {error}") from None
    answer = probe.stdout.decode("utf-8", "replace").strip()
    if probe.returncode != 0 or answer != "1":
        found = shutil.which("awk", path=env.get("PATH")) or "awk"
        raise ScanError(
            f"{found}: {MULTIBYTE_PROBE!r} under {LEXER_LOCALE} printed {answer!r} "
            f"(exit {probe.returncode}), not 1; the shared lexer needs a multibyte-aware "
            f"awk such as gawk, per the LOCALE CONTRACT in {lexer_lib}")


def lex(sources, lexer_lib):
    """Every file's lexed lines, from ONE run of the shared lexer."""
    env = {**os.environ, **LEXER_LOCALE}
    require_multibyte_awk(env, lexer_lib)
    try:
        result = subprocess.run(
            ["bash", "-c", LEXER_SPAWN, "bash", str(lexer_lib), LEXER_DRIVER],
            input=lexer_stream(sources).encode("utf-8", "surrogateescape"),
            capture_output=True, env=env, check=False)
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


# --- row patterns: (SourceFile, View) -> iterable of (offset, label) ---------------

JOINT_KIND_COUNT = len(JOINT_KIND_LITERALS)
RELATION_INDICES = frozenset(NEEDLE_INDEX[name] for name in RELATION_LITERALS)
RECORD_KEY_INDICES = frozenset(NEEDLE_INDEX[key] for key in RECORD_KEYS)

FN_HEAD_RE = re.compile(r"\bfn\s+([A-Za-z_]\w*)")
VALUE_ITEM_HEAD_RE = re.compile(r"(?<!')\b(const|static)\s+(?:mut\s+)?([A-Za-z_]\w*)\s*:(?!:)")
SIGNATURE_TOKEN_RE = re.compile(r"[()\[\]{};]")
VALUE_ITEM_TOKEN_RE = re.compile(r"->|[()\[\]{}<>,;=]")


def fn_item(text, head):
    """The [start, end) of a `fn NAME` from its keyword to the close of its
    body, or None when it has no body (a `;` comes first)."""
    depth = 0
    for token in SIGNATURE_TOKEN_RE.finditer(text, head.end()):
        char = token.group()
        if char in "([":
            depth += 1
        elif char in ")]":
            depth -= 1
        elif depth == 0:
            close = matching_close(text, token.start()) if char == "{" else None
            return None if close is None else (head.start(), close + 1)
    return None


def value_item(text, head):
    """The [start, end) of a `const|static NAME: T = …;` item, or None for a
    const-generic parameter (a depth-0 `>`, `,` or `{` before any `=`)."""
    depth, initialised = 0, False
    for token in VALUE_ITEM_TOKEN_RE.finditer(text, head.end()):
        char = token.group()
        if char == "->":
            continue
        if char in "([{" or (char == "<" and not initialised):
            if char == "{" and depth == 0 and not initialised:
                return None
            depth += 1
        elif char in ")]}" or (char == ">" and not initialised):
            if depth == 0:
                return None
            depth -= 1
        elif depth == 0 and not initialised:
            if char != "=":
                return None
            initialised = True
        elif depth == 0 and char == ";":
            return (head.start(), token.end())
    return None


def rust_items(text):
    """Every fn, const and static item of a file as (start, end, label)."""
    found = []
    for head in FN_HEAD_RE.finditer(text):
        if (span := fn_item(text, head)) is not None:
            found.append((*span, f"fn {head.group(1)}"))
    for head in VALUE_ITEM_HEAD_RE.finditer(text):
        if (span := value_item(text, head)) is not None:
            found.append((*span, f"{head.group(1)} {head.group(2)}"))
    return found


def innermost(spans, offset):
    containing = [span for span in spans if span[0] <= offset < span[1]]
    return max(containing, default=None)


MODULE_SCOPE = (None, "<module scope>")


def joint_kind_dispatch_items(source, view):
    """One hit per innermost fn/const/static item holding >= 2 distinct joint
    kinds (case-folded), at the item's start; literals outside any item form
    one pseudo-item, at its first literal."""
    text = source.text(view)
    kinds = [(match.start(), NEEDLES[int(match.group(1))].lower())
             for match in TAGGED_RE.finditer(text) if int(match.group(1)) < JOINT_KIND_COUNT]
    if len({kind for _, kind in kinds}) < 2:
        return []
    spans = rust_items(text)
    held = {}
    for offset, kind in kinds:
        owner = innermost(spans, offset)
        held.setdefault(MODULE_SCOPE if owner is None else (owner[0], owner[2]),
                        []).append((offset, kind))
    hits = []
    for (start, label), literals in held.items():
        found = sorted({kind for _, kind in literals})
        if len(found) >= 2:
            at = min(offset for offset, _ in literals) if start is None else start
            hits.append((at, f"{label} {{{', '.join(found)}}}"))
    return hits


JOINT_KIND_SET_RE = re.compile(r"\b(JOINT_KINDS|DRIVING_JOINT_KINDS|MULTI_DOF_KINDS)\b")
NAMED_EVAL_BUILTIN_RE = re.compile(r'\beval_builtin\s*\(\s*""')
STRIP_WORLD_SENTINEL_RE = re.compile(r"\bfn\s+strip_world_sentinel\b")


def joint_kind_set_uses(source, view):
    return [(match.start(), match.group(1))
            for match in JOINT_KIND_SET_RE.finditer(source.text(view))]


def named_eval_builtin_calls(source, view):
    return [(match.start(), "eval_builtin(\"…\")")
            for match in NAMED_EVAL_BUILTIN_RE.finditer(source.text(view))]


def strip_world_sentinel_defs(source, view):
    return [(match.start(), "fn strip_world_sentinel")
            for match in STRIP_WORLD_SENTINEL_RE.finditer(source.text(view))]


def tagged_literals(source, view, indices):
    return [(match.start(), f'"{NEEDLES[int(match.group(1))]}"')
            for match in TAGGED_RE.finditer(source.text(view))
            if int(match.group(1)) in indices]


def record_key_literals(source, view):
    return tagged_literals(source, view, RECORD_KEY_INDICES)


DISPATCH_AFTER_RE = re.compile(r"\s*(?:=>|\|(?!\|)|if\b|[=!]=)")
DISPATCH_BEFORE_RE = re.compile(r"(?:(?<!\|)\||[=!]=)\s*\Z")
CLOSURE_HEAD_BEFORE_RE = re.compile(r'\|[^|"{};=]*\|\s*\Z')
CONTAINS_BEFORE_RE = re.compile(r"\bcontains\s*\(\s*\Z")
CLOSE_PAREN_RE = re.compile(r"\s*\)")
BEFORE_WINDOW = 64


def in_dispatch_position(text, start, end):
    """A literal that is a match arm (`=>`, `|`, guard `if`), an operand of
    `==`/`!=`, or the sole argument of `contains(…)`; a closure's output
    (`|x| "name"`) is no arm."""
    window = max(0, start - BEFORE_WINDOW)
    return bool(DISPATCH_AFTER_RE.match(text, end)
                or (DISPATCH_BEFORE_RE.search(text, window, start)
                    and not CLOSURE_HEAD_BEFORE_RE.search(text, window, start))
                or (CONTAINS_BEFORE_RE.search(text, window, start)
                    and CLOSE_PAREN_RE.match(text, end)))


def relation_name_dispatch(source, view):
    text = source.text(view)
    return [(match.start(), f'"{NEEDLES[int(match.group(1))]}"')
            for match in TAGGED_RE.finditer(text)
            if int(match.group(1)) in RELATION_INDICES
            and in_dispatch_position(text, match.start(), match.end())]


# --- rows, measurement, verdict ------------------------------------------------------

class Status(Enum):
    OK = "ok"
    GREW = "grew"
    STALE = "stale"
    VACUOUS_SCOPE = "vacuous scope"


@dataclass(frozen=True)
class Row:
    """One C10 row: what it counts, where, and the count it holds today.
    Every `scope` entry must match a scanned file; a `planned_scope` entry
    names a split destination ahead of time and may match nothing yet."""
    row_id: str
    scope: tuple[str, ...] | None
    exempt: tuple[str, ...]
    view: View
    pattern: Callable[[SourceFile, View], Iterable[tuple[int, str]]]
    baseline: int
    target: int
    lowered_by: str
    planned_scope: tuple[str, ...] = ()

    def __post_init__(self):
        if not self.row_id or not self.lowered_by:
            raise ValueError(f"row {self.row_id!r}: row_id and lowered_by must be "
                             f"non-empty (lowered_by={self.lowered_by!r})")
        if not 0 <= self.target <= self.baseline:
            raise ValueError(f"row {self.row_id!r}: need 0 <= target <= baseline, "
                             f"got target={self.target} baseline={self.baseline}")
        if self.scope is None and self.planned_scope:
            raise ValueError(f"row {self.row_id!r}: a planned_scope needs a scope "
                             f"(planned_scope={self.planned_scope})")


@dataclass(frozen=True)
class Measurement:
    hits: tuple[str, ...]
    files_in_scope: int
    missing_scope: tuple[str, ...] = ()
    pending_scope: tuple[str, ...] = ()


@dataclass(frozen=True)
class RowVerdict:
    status: Status
    count: int
    message: str


def scanned_matches(tree, scanned, entry):
    return {path.relative_to(tree.root).as_posix() for path in tree.root.glob(entry)} & scanned


def measure(row, tree):
    scanned = {source.path: source for source in tree.files}
    entries = () if row.scope is None else row.scope + row.planned_scope
    matched = {entry: scanned_matches(tree, scanned.keys(), entry) for entry in entries}
    paths = set(scanned) if row.scope is None else set().union(*matched.values())
    sources = [scanned[path] for path in sorted(paths - set(row.exempt))]
    hits = tuple(f"{source.path}:{source.line_of(offset)} {label}"
                 for source in sources
                 for offset, label in sorted(row.pattern(source, row.view)))
    return Measurement(
        hits, len(sources),
        missing_scope=tuple(entry for entry in row.scope or () if not matched[entry]),
        pending_scope=tuple(entry for entry in row.planned_scope if not matched[entry]))


def pending_note(measurement):
    if not measurement.pending_scope:
        return ""
    return ("\n  planned scope entries matching no scanned file yet (code moved anywhere "
            f"else has left the scope): {', '.join(measurement.pending_scope)}")


def verdict(row, measurement):
    count = len(measurement.hits)
    listing = "".join(f"\n  {hit}" for hit in measurement.hits)
    if measurement.missing_scope or measurement.files_in_scope == 0:
        vacant = measurement.missing_scope or row.scope
        return RowVerdict(Status.VACUOUS_SCOPE, count,
                          f"{row.row_id}: no scanned file matches scope {vacant}; "
                          "re-point the scope at the renamed or split files")
    if count > row.baseline:
        return RowVerdict(Status.GREW, count,
                          f"{row.row_id}: {count} hits, above its baseline {row.baseline} "
                          f"(target {row.target}, lowered by {row.lowered_by}):{listing}")
    if count < row.baseline:
        return RowVerdict(Status.STALE, count,
                          f"{row.row_id}: {count} hits, below its baseline {row.baseline}; "
                          f"set baseline to {count} in this diff:{listing}"
                          f"{pending_note(measurement)}")
    return RowVerdict(Status.OK, count,
                      f"{row.row_id}: {count} hits{listing}{pending_note(measurement)}")


STDLIB = "crates/reify-stdlib/src"

ROWS = (
    Row(
        row_id="joint-kind-string-dispatch",
        scope=None,
        exempt=("crates/reify-ir/src/joint_kind.rs", f"{STDLIB}/joints/joint.rs"),
        view=View.PRODUCTION,
        pattern=joint_kind_dispatch_items,
        baseline=22,
        target=0,
        lowered_by="β#8829 δ#8831 ι#8836 λ₀#8838 μ#8840 ο#8843 σ#8847 ψ₁#8852",
    ),
    Row(
        row_id="joint-kinds-const",
        scope=None,
        exempt=(),
        view=View.ALL,
        pattern=joint_kind_set_uses,
        baseline=30,
        target=0,
        lowered_by="β#8829 ι#8836 ψ₁#8852",
    ),
    Row(
        row_id="internal-eval-builtin",
        scope=tuple(f"{STDLIB}/{module}" for module in (
            "joints.rs", "loop_closure.rs", "loop_closure_solver.rs", "snapshot.rs",
            "sweep.rs", "dynamics/eval.rs")),
        planned_scope=tuple(f"{STDLIB}/{module}" for module in (
            "joints/**/*.rs", "loop_closure_record.rs", "newton.rs", "snapshot_queries.rs",
            "bindings.rs", "dynamics/tree.rs", "dynamics/com.rs")),
        exempt=(),
        view=View.PRODUCTION,
        pattern=named_eval_builtin_calls,
        baseline=26,
        target=0,
        lowered_by="ζ#8833 ι#8836 λ#8839 μ#8840 ξ#8842 σ#8847 ψ₁#8852",
    ),
    Row(
        row_id="relation-name-match",
        scope=("crates/reify-constraints/src/relate_solve.rs",
               "crates/reify-constraints/src/solvespace.rs",
               "crates/reify-constraints/src/classifier.rs",
               "crates/reify-eval/src/relate_solve.rs"),
        exempt=(),
        view=View.PRODUCTION,
        pattern=relation_name_dispatch,
        baseline=39,
        target=0,
        lowered_by="γ#8830",
    ),
    Row(
        row_id="record-key-literal",
        scope=None,
        exempt=(f"{STDLIB}/loop_closure_record.rs", f"{STDLIB}/mechanism.rs"),
        view=View.PRODUCTION,
        pattern=record_key_literals,
        baseline=15,
        target=0,
        lowered_by="κ#8837 ρ#8845",
    ),
    Row(
        row_id="strip-world-sentinel",
        scope=None,
        exempt=(),
        view=View.PRODUCTION,
        pattern=strip_world_sentinel_defs,
        baseline=2,
        target=1,
        lowered_by="κ#8837",
    ),
)
ROW_BY_ID = {entry.row_id: entry for entry in ROWS}
if len(ROW_BY_ID) != len(ROWS):
    raise ValueError(f"duplicate row id in {[entry.row_id for entry in ROWS]}")


def row(row_id):
    return ROW_BY_ID[row_id]


@functools.cache
def real_tree():
    return scan_tree(REPO_ROOT)


# --- tests ------------------------------------------------------------------------

def write_file(root, rel, text):
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def temp_root(case):
    """A temp dir standing in for the repo root, removed when the test ends."""
    tmp = tempfile.TemporaryDirectory()
    case.addCleanup(tmp.cleanup)
    return Path(tmp.name)


class FixtureTree(unittest.TestCase):
    """A per-test temp dir standing in for the repo root."""

    def setUp(self):
        self.root = temp_root(self)

    def write(self, rel, text):
        return write_file(self.root, rel, text)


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

    def test_e_non_ascii_char_literal_beside_a_brace_does_not_end_a_test_module(self):
        for brace in ("}", "{"):
            for caller_env in ({}, {"LC_ALL": "C"}):
                with self.subTest(brace=brace, caller_env=caller_env):
                    self.write("crates/fixture/src/lib.rs",
                               '#[cfg(test)]\n'
                               'mod tests {\n'
                               f"    const C: [char; 2] = ['é','{brace}'];\n"
                               '    const K: &str = "chain_a";\n'
                               '}\n'
                               'fn production() -> &\'static str { "path_b" }\n')
                    with mock.patch.dict(os.environ, caller_env):
                        source = self.scanned("crates/fixture/src/lib.rs")
                    self.assertEqual(source.literals(View.PRODUCTION), ((6, "path_b"),))
                    self.assertEqual(source.literals(View.ALL),
                                     ((4, "chain_a"), (6, "path_b")))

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

    def test_i_a_byte_mode_awk_fails_loud_naming_the_locale_contract(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        byte_mode_awk = self.write("bin/awk", '#!/bin/sh\necho 2\n')
        byte_mode_awk.chmod(0o755)
        path = f"{byte_mode_awk.parent}{os.pathsep}{os.environ.get('PATH', '')}"
        with mock.patch.dict(os.environ, {"PATH": path}):
            with self.assertRaises(ScanError) as caught:
                scan_tree(self.root)
        self.assertIn("LOCALE CONTRACT", str(caught.exception))
        self.assertIn(str(byte_mode_awk), str(caught.exception))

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
                       dict(lowered_by=""), dict(planned_scope=("later.rs",))):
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
        renamed = verdict(subject, Measurement(hits[:2], files_in_scope=3,
                                               missing_scope=("gone.rs",)))
        self.assertIs(renamed.status, Status.VACUOUS_SCOPE)
        self.assertIn("gone.rs", renamed.message)
        for count in (1, 2):
            with self.subTest(pending_in=count):
                pending = verdict(subject, Measurement(hits[:count], files_in_scope=3,
                                                       pending_scope=("later.rs",)))
                self.assertIn("later.rs", pending.message)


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


def scan_files(case, files):
    root = temp_root(case)
    for rel, text in files.items():
        write_file(root, rel, text)
    return scan_tree(root)


class SeededFixtures(unittest.TestCase):
    """Per row: a seeded construct is exactly one hit, for that row only, and
    reds the row on top of its baseline count; each clear twin is no hit."""

    def scan_files(self, files):
        return scan_files(self, files)

    def hits(self, row_id, files):
        return measure(row(row_id), self.scan_files(files)).hits

    def count(self, row_id, files):
        return len(self.hits(row_id, files))

    def assert_seeded(self, row_id, rel, text, line):
        tree = self.scan_files({rel: text})
        seeded = measure(row(row_id), tree)
        self.assertEqual(len(seeded.hits), 1, seeded.hits)
        self.assertTrue(seeded.hits[0].startswith(f"{rel}:{line} "), seeded.hits)
        for other in ROWS:
            if other.row_id != row_id:
                with self.subTest(independent_of=other.row_id):
                    self.assertEqual(measure(other, tree).hits, ())
        at_baseline = tuple(f"baseline:{index}" for index in range(row(row_id).baseline))
        grown = verdict(row(row_id), Measurement(at_baseline + seeded.hits, files_in_scope=1))
        self.assertIs(grown.status, Status.GREW, grown.message)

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
        rel = "crates/reify-stdlib/src/fixture.rs"
        with self.subTest(seed="module scope, reported at its own line"):
            self.assertEqual(self.hits(row_id, {rel:
                'fn a() -> &\'static str { "prismatic" }\n'
                'macro_rules! k { () => { ["revolute", "planar"] } }\n'}),
                (f"{rel}:2 <module scope> {{planar, revolute}}",))
        with self.subTest(seed="const of fn-pointer type"):
            self.assertEqual(self.hits(row_id, {rel:
                'fn a() -> &\'static str { "fixed" }\n'
                'const F: fn(&str) -> bool = |t| t == "prismatic" || t == "revolute";\n'
                'static G: &[(&str, fn() -> u8)] = &[("planar", one), ("spherical", one)];\n'}),
                (f"{rel}:2 const F {{prismatic, revolute}}",
                 f"{rel}:3 static G {{planar, spherical}}"))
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
        with self.subTest(seed="alternation after an arm of const paths"):
            self.assertEqual(self.count(row_id, {rel:
                'fn g(name: &str) -> u8 {\n'
                '    match name {\n'
                '        A | B => 2,\n'
                '        P | "parallel" => 1,\n'
                '        _ => 0,\n'
                '    }\n'
                '}\n'}), 1)
        with self.subTest(seed="equality"):
            self.assertEqual(self.count(row_id, {rel:
                'fn h(name: &str) -> bool { name == "fasten" }\n'}), 1)
        self.assert_clear(row_id, {
            "phrase output": {rel: 'fn p() -> String { "parallel".to_string() }\n'},
            "closure output": {rel:
                'fn p(v: &[u8]) -> Vec<&\'static str> {\n'
                '    v.iter().map(|_| "parallel").collect()\n'
                '}\n'},
            "typed closure output": {rel:
                'fn p(v: &[u8]) -> Vec<&\'static str> {\n'
                '    v.iter().map(move |b: &u8| "parallel").collect()\n'
                '}\n'},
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


EVAL_BUILTIN_LIVE_MODULES = ("joints.rs", "loop_closure.rs", "loop_closure_solver.rs",
                             "snapshot.rs", "sweep.rs", "dynamics/eval.rs")


class ScopeDrift(unittest.TestCase):
    """A scoped row reds when a module it counts in moves out from under it,
    rather than advising a lower baseline that blinds it to the moved file."""

    def internal_eval_builtin_verdict(self, modules):
        tree = scan_files(self, {f"{STDLIB}/{module}": "fn f() {}\n" for module in modules})
        subject = row("internal-eval-builtin")
        return verdict(subject, measure(subject, tree))

    def test_stale_advice_names_the_planned_destinations_not_yet_created(self):
        outcome = self.internal_eval_builtin_verdict(EVAL_BUILTIN_LIVE_MODULES)
        self.assertIs(outcome.status, Status.STALE, outcome.message)
        for destination in ("loop_closure_record.rs", "snapshot_queries.rs",
                            "dynamics/tree.rs"):
            self.assertIn(f"{STDLIB}/{destination}", outcome.message)

    def test_a_module_moved_into_a_directory_is_vacuous_scope(self):
        for module, moved in (("sweep.rs", "sweep/mod.rs"),
                              ("dynamics/eval.rs", "dynamics/eval/mod.rs")):
            with self.subTest(module=module):
                outcome = self.internal_eval_builtin_verdict(
                    [moved if live == module else live for live in EVAL_BUILTIN_LIVE_MODULES])
                self.assertIs(outcome.status, Status.VACUOUS_SCOPE, outcome.message)
                self.assertIn(f"{STDLIB}/{module}", outcome.message)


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
