#!/usr/bin/env python3
"""Count regex occurrences in the production code of Rust files against
per-row baselines, read through the one lexer scripts/lib_rust_production_view.sh
exports; tested by tests/infra/test_rust_construct_ratchet.py.
"""

from __future__ import annotations

import fnmatch
import os
import re
import subprocess
from collections import Counter
from collections.abc import Mapping
from dataclasses import dataclass
from enum import Enum
from functools import cache
from pathlib import Path, PurePosixPath
from types import MappingProxyType

LEXER_LIB = Path(__file__).resolve().parents[2] / "scripts" / "lib_rust_production_view.sh"

_EXPORTS = ("RUST_LEXER_AWK", "RUST_PRODUCTION_VIEW_AWK")
_LOAD = ('source "$1" && printf "' + "\\0".join(["%s"] * len(_EXPORTS)) + '" '
         + " ".join(f'"${name}"' for name in _EXPORTS))

_FILE_MARK = "\x01"

# Each file operand's 1-based position, the key both passes report files by.
_OPERAND_INDEX = r'''
BEGIN { for (operand = 1; operand < ARGC; operand++) operand_index[ARGV[operand]] = operand }
'''

_PRODUCTION_DRIVER = _OPERAND_INDEX + f'BEGIN {{ file_mark = "\\{ord(_FILE_MARK):03o}" }}\n' + r'''
FILENAME != marked_file {
    printf "%s%d\n", file_mark, operand_index[FILENAME]
    marked_file = FILENAME
}
{ printf "%d\t%s\n", FNR, code }
'''

_PROBE_DRIVER = _OPERAND_INDEX + r'''
BEGIN {
    while ((getline probe < "/dev/stdin") > 0) {
        split(probe, probe_at, " ")
        probe_cols[probe_at[1], probe_at[2]] = probe_cols[probe_at[1], probe_at[2]] " " probe_at[3]
    }
}
function replay_to_line_start(   k) {
    _lexer_reset()
    for (k = 1; k <= n_since_balanced; k++) _strip_line(since_balanced[k])
}
# The lexer is balanced just before a token that starts code, and lexing the
# line split there reads exactly as lexing it whole. A split inside a token
# reads differently: it hides a char literal's closing-quote look-ahead, or
# cuts a prefixed literal's opener (r#", br") from its letters, so its quote
# lexes as an ordinary string. A probe on an opener's hashes or quote
# therefore splits where the identifier characters and hashes attached to it
# start. Hashes with no identifier before them belong to no opener (they may
# close an earlier raw literal), so the split stays put.
function opener_token_start(col) {
    if (substr($0, col) ~ /^#*"/ && match(substr($0, 1, col - 1), /[A-Za-z0-9_]+#*$/))
        return RSTART
    return col
}
function starts_code_at(col,   split_code, split_state) {
    col = opener_token_start(col)
    replay_to_line_start()
    split_code = _strip_line(substr($0, 1, col - 1))
    if (_lexer_open_state() != "" || comment_tail != "") return 0
    split_code = split_code _strip_line(substr($0, col))
    split_state = _lexer_open_state()
    replay_to_line_start()
    return split_code == _strip_line($0) && split_state == _lexer_open_state()
}
FNR == 1 {
    file_index = operand_index[FILENAME]
    _lexer_reset()
    n_since_balanced = 0
}
(file_index, FNR) in probe_cols {
    n_cols = split(probe_cols[file_index, FNR], line_cols, " ")
    for (p = 1; p <= n_cols; p++)
        if (starts_code_at(line_cols[p])) print file_index ":" FNR ":" line_cols[p]
    replay_to_line_start()
}
{
    _strip_line($0)
    if (_lexer_open_state() == "") n_since_balanced = 0
    else since_balanced[++n_since_balanced] = $0
}
'''


class LexError(RuntimeError):
    """A source file the shared lexer could not read faithfully."""


class View(Enum):
    """CODE matches the lexed line: comments dropped, literal contents blanked.
    STARTS_IN_CODE matches the raw line and counts a match whose first byte the
    lexer reads as production code, so a literal's opening quote counts and
    text inside a comment or another literal does not."""
    CODE = "code"
    STARTS_IN_CODE = "starts_in_code"


@dataclass(frozen=True)
class Row:
    """A row's view is its files' production lines minus every item one of its
    `cut_items` headers opens, from the line the header matches on through the
    line on which the braces opened after the match close; headers and braces
    are read on the lexed code. A cut drops whole lines. An item's braces must
    open on its header's line: a header with no `{` after it there cuts that
    line alone, so a header should reach its item's opening brace."""
    row_id: str
    construct: re.Pattern
    view: View
    paths: tuple[str, ...]
    baseline: int
    target: int
    lowered_by: str
    cut_items: tuple[re.Pattern, ...] = ()

    def __post_init__(self):
        problem = _row_problem(self)
        if problem:
            raise ValueError(f"row {self.row_id!r}: {problem}")


def _row_problem(row: Row) -> str | None:
    if not row.row_id:
        return "row_id is empty"
    if not row.lowered_by:
        return f"lowered_by {row.lowered_by!r} is empty"
    if not row.paths:
        return f"paths {row.paths!r} is empty"
    for path in row.paths:
        pure = PurePosixPath(path)
        if not path or pure.is_absolute() or ".." in pure.parts:
            return f"path {path!r} must be a non-empty repo-relative glob without '..'"
    if not 0 <= row.target <= row.baseline:
        return f"needs 0 <= target <= baseline, got target {row.target}, baseline {row.baseline}"
    for header in row.cut_items:
        if header.search(""):
            return (f"cut item {header.pattern!r} matches the empty string, "
                    "so it would cut every line")
    return None


@dataclass(frozen=True)
class RowResult:
    row: Row
    files: tuple[str, ...]
    missing_paths: tuple[str, ...]
    hits: tuple[str, ...]

    @property
    def count(self) -> int:
        return len(self.hits)

    @property
    def violation(self) -> str | None:
        row = self.row
        prefix = f"construct ratchet: row {row.row_id} (lowered by {row.lowered_by})"
        parts = [f"{prefix}: path '{glob}' matches no file" for glob in self.missing_paths]
        measured = f"{prefix}: {self.count} occurrence(s)"
        if self.count > row.baseline:
            parts.append(f"{measured}, baseline {row.baseline} (target {row.target}): "
                         f"{', '.join(self.hits)}")
        elif self.count < row.baseline:
            parts.append(f"{measured}, below baseline {row.baseline} (target {row.target}); "
                         f"lower the row's baseline to {self.count}")
        return "\n".join(parts) or None

    @property
    def summary(self) -> str:
        row = self.row
        return (f"{row.row_id} {self.count}/{row.baseline} "
                f"(target {row.target}, lowered by {row.lowered_by})")


def is_excluded(path: str, excluded, excluded_names=()) -> bool:
    """Whether `path` equals an excluded file entry, lies under an excluded
    directory entry (one ending in '/'), or has a file name matching an
    excluded name pattern."""
    name = path.rsplit("/", 1)[-1]
    return (any(path.startswith(entry) if entry.endswith("/") else path == entry
                for entry in excluded)
            or any(fnmatch.fnmatchcase(name, pattern) for pattern in excluded_names))


def scan_set(root, globs, excluded=(), excluded_names=()) -> tuple[str, ...]:
    """The sorted repo-relative posix paths of the files the globs match, minus
    every path is_excluded drops: a row's `paths` for a production scope the
    lexer cannot cut, such as a file a parent declares `#[cfg(test)] mod x;`."""
    root = Path(root)
    matched = {path.relative_to(root).as_posix()
               for glob in globs for path in root.glob(glob) if path.is_file()}
    return tuple(sorted(path for path in matched
                        if not is_excluded(path, excluded, excluded_names)))


def _batch_label(paths: list[Path]) -> str:
    """One file by its path; several by count and common directory, so no
    innocent file reads as a failure's subject."""
    if len(paths) == 1:
        return str(paths[0])
    return f"{len(paths)} files under {os.path.commonpath(map(os.path.abspath, paths))}"


@cache
def _lexer_programs() -> Mapping[str, str]:
    """The lib's two awk program texts by export name, read by one bash run per
    process. A failed load raises and is not cached, so the next call retries."""
    try:
        proc = subprocess.run(["bash", "-c", _LOAD, "bash", str(LEXER_LIB)],
                              stdin=subprocess.DEVNULL, capture_output=True)
    except OSError as error:
        raise LexError(f"could not launch bash to load {LEXER_LIB}: {error}") from error
    texts = proc.stdout.decode("utf-8", "surrogateescape").split("\0")
    if proc.returncode != 0 or proc.stderr or len(texts) != len(_EXPORTS) or not all(texts):
        raise LexError(f"loading {LEXER_LIB} exited {proc.returncode} without both of "
                       f"{', '.join(_EXPORTS)}: {proc.stderr.decode('utf-8', 'replace').strip()}")
    return MappingProxyType(dict(zip(_EXPORTS, texts)))


def _run_awk(export: str, driver: str, paths: list[Path], stdin: bytes = b"") -> list[str]:
    """One awk run of the lib's `export` plus `driver` over `paths`. Operands are
    absolute, so no file name reads as an awk assignment or option."""
    operands = [os.path.abspath(path) for path in paths]
    try:
        program = _lexer_programs()[export] + "\n" + driver
        proc = subprocess.run(["awk", program, *operands],
                              input=stdin, capture_output=True, env={**os.environ, "LC_ALL": "C"})
    except LexError as error:
        raise LexError(f"{_batch_label(paths)}: {error}") from error
    except OSError as error:
        raise LexError(f"{_batch_label(paths)}: could not launch the shared lexer: "
                       f"{error}") from error
    if proc.returncode != 0 or proc.stderr:
        diagnostic = proc.stderr.decode("utf-8", "replace").strip() or "no diagnostic"
        raise LexError(f"shared lexer exited {proc.returncode} lexing "
                       f"{_batch_label(paths)}: {diagnostic}")
    return proc.stdout.decode("utf-8", "surrogateescape").split("\n")[:-1]


_ProductionLines = tuple[tuple[int, str], ...]
_Probe = tuple[int, int]


def _production_view(paths: list[Path]) -> dict[Path, _ProductionLines]:
    """Every file's production lines as (line number, lexed code), in one pass."""
    if not paths:
        return {}
    view: dict[Path, list[tuple[int, str]]] = {path: [] for path in paths}
    current: list[tuple[int, str]] = []
    for record in _run_awk("RUST_PRODUCTION_VIEW_AWK", _PRODUCTION_DRIVER, paths):
        if record.startswith(_FILE_MARK):
            current = view[paths[int(record[1:]) - 1]]
        else:
            number, code = record.split("\t", 1)
            current.append((int(number), code))
    return {path: tuple(lines) for path, lines in view.items()}


def _probe_verdicts(probes: dict[Path, list[_Probe]]) -> dict[Path, set[_Probe]]:
    """Which (line, byte column) probes start production code, in one pass. A
    verdict depends only on the file and the position, never on a row."""
    paths = list(probes)
    if not paths:
        return {}
    records = "".join(f"{ordinal} {number} {column}\n"
                      for ordinal, path in enumerate(paths, 1)
                      for number, column in probes[path])
    in_code: dict[Path, set[_Probe]] = {path: set() for path in paths}
    for record in _run_awk("RUST_LEXER_AWK", _PROBE_DRIVER, paths, records.encode()):
        ordinal, number, column = map(int, record.split(":"))
        in_code[paths[ordinal - 1]].add((number, column))
    return in_code


def _byte_column(line: str, index: int) -> int:
    return len(line[:index].encode("utf-8", "surrogateescape")) + 1


class _RawLines(dict):
    """Each file's raw lines, read at most once per evaluate()."""

    def __missing__(self, path: Path) -> tuple[str, ...]:
        lines = self[path] = tuple(
            path.read_bytes().decode("utf-8", "surrogateescape").split("\n"))
        return lines


@dataclass(frozen=True)
class _ScopedRow:
    row: Row
    files: tuple[Path, ...]
    missing_paths: tuple[str, ...]
    lexed: tuple[Path, ...]


def _needs_lexing(row: Row, raw: _RawLines, path: Path) -> bool:
    """A STARTS_IN_CODE hit is a raw-line match, so a file with no matching raw
    line has none. A CODE line can spell text the raw file does not (a blanked
    literal reads ""), so CODE always lexes."""
    if row.view is View.CODE:
        return True
    return any(row.construct.search(line) for line in raw[path])


def _scope_rows(rows: tuple[Row, ...], root: Path, raw: _RawLines) -> tuple[_ScopedRow, ...]:
    @cache
    def expand(glob: str) -> tuple[Path, ...]:
        return tuple(sorted(p for p in root.glob(glob) if p.is_file()))

    scoped = []
    for row in rows:
        files: dict[Path, None] = {}
        missing = []
        for glob in row.paths:
            matched = expand(glob)
            if not matched:
                missing.append(glob)
            files.update(dict.fromkeys(matched))
        lexed = tuple(path for path in files if _needs_lexing(row, raw, path))
        scoped.append(_ScopedRow(row, tuple(files), tuple(missing), lexed))
    return tuple(scoped)


def _brace_walk(code: str, start: int, depth: int) -> tuple[int, int | None]:
    """Walk `code` from `start` inside an item at brace depth `depth`. Returns
    the depth at the line's end and None while the item is open, or depth 0
    and the index just past the `}` that ends it: the one closing its braces,
    or, before they open, one closing a block around its header."""
    for index in range(start, len(code)):
        if code[index] == "{":
            depth += 1
        elif code[index] == "}":
            if depth <= 1:
                return 0, index + 1
            depth -= 1
    return depth, None


def _cut_line_numbers(lines: _ProductionLines, headers: tuple[re.Pattern, ...]
                      ) -> frozenset[int]:
    """The numbers of the lines inside an item a header opens: the line the
    header matches on through the line on which the braces opened after the
    match close. Both are read on the lexed code, so a header or a brace inside
    a comment or a literal neither opens nor moves a cut. The walk starts at
    the earliest header match on a line and stops at the item's closing brace,
    so code after it on that line is cut with the line but extends nothing;
    the rest of that line is searched for the next header."""
    cut = set()
    depth = 0
    for number, code in lines:
        position: int | None = 0
        if depth > 0:
            cut.add(number)
            depth, position = _brace_walk(code, 0, depth)
        while depth == 0 and position is not None:
            starts = [match.start() for header in headers
                      if (match := header.search(code, position))]
            if not starts:
                break
            cut.add(number)
            depth, position = _brace_walk(code, min(starts), 0)
    return frozenset(cut)


_RowViews = dict[tuple[str, Path], _ProductionLines]


def _row_views(scoped: tuple[_ScopedRow, ...],
               production: dict[Path, _ProductionLines]) -> _RowViews:
    """Each row's view of each file it lexes: the production lines minus the
    lines its cut items cover, cut once per file and header tuple."""
    @cache
    def cut_view(path: Path, headers: tuple[re.Pattern, ...]) -> _ProductionLines:
        cut = _cut_line_numbers(production[path], headers)
        return tuple(line for line in production[path] if line[0] not in cut)

    return {(entry.row.row_id, path): (cut_view(path, tuple(entry.row.cut_items))
                                       if entry.row.cut_items else production[path])
            for entry in scoped for path in entry.lexed}


def _starts_in_code_candidates(scoped: tuple[_ScopedRow, ...], raw: _RawLines,
                               views: _RowViews) -> dict[tuple[str, Path], list[_Probe]]:
    """Each STARTS_IN_CODE row's raw-line matches on the lines of its view, per file."""
    return {(entry.row.row_id, path): [
                (number, _byte_column(raw[path][number - 1], match.start()))
                for number, _ in views[entry.row.row_id, path]
                for match in entry.row.construct.finditer(raw[path][number - 1])]
            for entry in scoped if entry.row.view is View.STARTS_IN_CODE
            for path in entry.lexed}


def _probes_by_file(candidates: dict[tuple[str, Path], list[_Probe]]
                    ) -> dict[Path, list[_Probe]]:
    merged: dict[Path, set[_Probe]] = {}
    for (_, path), probes in candidates.items():
        merged.setdefault(path, set()).update(probes)
    return {path: sorted(probes) for path, probes in merged.items() if probes}


def _row_result(entry: _ScopedRow, root: Path, views: _RowViews,
                candidates: dict[tuple[str, Path], list[_Probe]],
                in_code: dict[Path, set[_Probe]]) -> RowResult:
    construct = entry.row.construct
    hits = []
    for path in entry.lexed:
        if entry.row.view is View.CODE:
            numbers = [number for number, code in views[entry.row.row_id, path]
                       for _ in construct.finditer(code)]
        else:
            verdicts = in_code.get(path, set())
            numbers = [number for number, column in candidates[entry.row.row_id, path]
                       if (number, column) in verdicts]
        rel = path.relative_to(root).as_posix()
        hits.extend(f"{rel}:{number}" for number in numbers)
    files = tuple(path.relative_to(root).as_posix() for path in entry.files)
    return RowResult(entry.row, files, entry.missing_paths, tuple(hits))


def _reject_duplicate_ids(rows: tuple[Row, ...]) -> None:
    duplicates = sorted(row_id for row_id, uses in Counter(row.row_id for row in rows).items()
                        if uses > 1)
    if duplicates:
        raise ValueError(f"duplicate row_id(s): {', '.join(map(repr, duplicates))}")


def evaluate(rows, root: Path) -> tuple[RowResult, ...]:
    """Every row's result, from at most two awk runs: one production-view pass
    over every file a row needs lexed, and one probe pass over every file
    holding a STARTS_IN_CODE candidate."""
    rows = tuple(rows)
    _reject_duplicate_ids(rows)
    root = Path(root)
    raw = _RawLines()
    scoped = _scope_rows(rows, root, raw)
    production = _production_view(list(dict.fromkeys(
        path for entry in scoped for path in entry.lexed)))
    views = _row_views(scoped, production)
    candidates = _starts_in_code_candidates(scoped, raw, views)
    in_code = _probe_verdicts(_probes_by_file(candidates))
    return tuple(_row_result(entry, root, views, candidates, in_code)
                 for entry in scoped)
