#!/usr/bin/env python3
"""The row engine of the analysis-stratum ratchet member.

PRD docs/prds/v0_6/analysis-stratum.md §10 "Ratchet rows". The rows and the
tests live in the member, tests/infra/test_analysis_stratum_ratchet.py.

A row counts pattern matches in the production text of each file its scan
globs match, minus its exclusions. Production text is the file with every
inline test module blanked: a column-0 `#[cfg(test)]` whose attributed item
(the next non-blank, non-attribute line) opens an inline `mod NAME {`, through
the brace that closes that module. A lexer skips comments and string, raw
string and char literals, so a brace inside one does not end the module. The
blanked text keeps its newlines, so hits keep their line numbers, and the
items after the module still count. A module that never closes is blanked to
the end of the file. A column-0 `#[cfg(test)]` on any other item is not
blanked. A file named by a column-0 `#[cfg(test)] mod NAME;` (no `#[path]`)
in another scanned file is test-only and is not scanned
(source_count_ratchet.cfg_test_children).
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from source_count_ratchet import cfg_test_children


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


CFG_TEST_INLINE_MOD = re.compile(
    r"^#\[cfg\(test\)\][ \t]*\r?\n"
    r"(?:[ \t]*(?:#!?\[[^\n]*)?\r?\n)*"
    r"[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+\w+[ \t]*\{",
    re.MULTILINE)

RUST_TOKEN = re.compile(
    r"//[^\n]*"
    r"|/\*"
    r"|(?<!\w)[bc]?r(?P<raw_hashes>#*)\""
    r"|[bc]?\"(?:[^\"\\]|\\.)*\""
    r"|'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,6}\}|.))'"
    r"|[{}]",
    re.DOTALL)
BLOCK_COMMENT_DELIMITER = re.compile(r"/\*|\*/")


def block_comment_end(text: str, after_opener: int) -> int:
    depth = 1
    for delimiter in BLOCK_COMMENT_DELIMITER.finditer(text, after_opener):
        depth += 1 if delimiter.group(0) == "/*" else -1
        if depth == 0:
            return delimiter.end()
    return len(text)


def token_end(text: str, token: re.Match) -> int:
    if token.group(0) == "/*":
        return block_comment_end(text, token.end())
    hashes = token.group("raw_hashes")
    if hashes is not None:
        closer = text.find('"' + hashes, token.end())
        return len(text) if closer < 0 else closer + 1 + len(hashes)
    return token.end()


def block_end(text: str, open_brace: int) -> int:
    """Offset just past the brace closing the `{` at `open_brace`, or the end of
    `text` when the block never closes."""
    depth = 0
    position = open_brace
    while (token := RUST_TOKEN.search(text, position)) is not None:
        if token.group(0) == "{":
            depth += 1
        elif token.group(0) == "}":
            depth -= 1
            if depth == 0:
                return token.end()
        position = token_end(text, token)
    return len(text)


def production_text(text: str) -> str:
    kept = []
    position = 0
    for module in CFG_TEST_INLINE_MOD.finditer(text):
        if module.start() < position:
            continue
        end = block_end(text, module.end() - 1)
        kept.append(text[position:module.start()])
        kept.append("\n" * text.count("\n", module.start(), end))
        position = end
    kept.append(text[position:])
    return "".join(kept)


def is_excluded(path: str, excluded: tuple[str, ...]) -> bool:
    return any(path.startswith(entry) if entry.endswith("/") else path == entry
               for entry in excluded)


def glob_files(root: Path, glob: str, excluded: tuple[str, ...]) -> set[str]:
    return {path.relative_to(root).as_posix() for path in root.glob(glob)
            if path.is_file() and not is_excluded(path.relative_to(root).as_posix(), excluded)}


def evaluate_row(row: Row, root: Path) -> RowResult:
    per_glob = {glob: glob_files(root, glob, row.excluded) for glob in row.scan}
    texts = {root / rel: (root / rel).read_text(encoding="utf-8")
             for rel in sorted(set().union(*per_glob.values()))}
    test_only = {child.path for child in cfg_test_children(root, texts)}
    hits = []
    for path, text in texts.items():
        rel = path.relative_to(root).as_posix()
        if rel in test_only:
            continue
        production = production_text(text)
        hits.extend(f"{rel}:{production.count(chr(10), 0, match.start()) + 1}"
                    for match in row.pattern.finditer(production))
    return RowResult(row=row,
                     vacuous_globs=tuple(glob for glob in row.scan if not per_glob[glob]),
                     hits=tuple(hits))


def evaluate(rows, root) -> tuple[RowResult, ...]:
    return tuple(evaluate_row(row, Path(root)) for row in rows)
