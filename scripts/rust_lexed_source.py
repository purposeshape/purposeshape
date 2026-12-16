"""
rust_lexed_source.py — the one Python seam over the shared Rust lexer in
scripts/lib_rust_production_view.sh.

lex_files(files) lexes every file in one lexer process and returns each as a
Source, line for line: as written, and as the lexer's production-code view
(comments dropped, string contents blanked). A missing or unreadable file, a
lexer that cannot start or exits non-zero, and a file whose lexer state is
unbalanced at EOF each raise LexError naming the input.

The lexer runs in a UTF-8 locale whatever the caller exported, as the lib's
LOCALE CONTRACT requires.

Importers run under `python3 -I`, so each inserts its own directory on sys.path
before importing this module: scripts/assert-module-scc.py and
scripts/harness_layout.py.
"""

from __future__ import annotations

import bisect
import os
import subprocess
from collections.abc import Sequence
from dataclasses import dataclass
from functools import cached_property
from itertools import accumulate
from pathlib import Path


class LexError(Exception):
    """A file or lexer run the lexed view cannot trust. Always names the input."""


LEXER_LIB = Path(__file__).resolve().parent / "lib_rust_production_view.sh"
LEXER_SPAWN = 'source "$1" && prog="$RUST_LEXER_AWK\n$2" && shift 2 && awk "$prog" "$@"'
# The lib's LOCALE CONTRACT: a UTF-8 locale, never LC_ALL=C, whatever the caller exported.
LEXER_LOCALE = {"LC_ALL": "C.UTF-8"}
FILE_MARK, CODE_MARK, OPEN_MARK = "\x01", "|", "\x02"
LEXER_DRIVER = r"""
function _report_open(file,   state) {
    state = _lexer_open_state()
    if (state != "") print "\002" file "\t" state
}
FNR == 1 {
    if (NR > 1) _report_open(previous)
    _lexer_reset()
    previous = FILENAME
    print "\001" FILENAME
}
{ print "|" _strip_line($0) }
END { if (NR > 0) _report_open(previous) }
"""


@dataclass(frozen=True)
class Source:
    """One file, line for line: as written, and as the shared lexer's
    production-code view (comments dropped, string contents blanked)."""
    raw: tuple[str, ...]
    lexed: tuple[str, ...]

    @cached_property
    def text(self) -> str:
        return "\n".join(self.lexed)

    @cached_property
    def line_starts(self) -> list[int]:
        return list(accumulate((len(line) + 1 for line in self.lexed[:-1]), initial=0))

    def line_of(self, offset: int) -> int:
        """The 1-based line of an offset into text."""
        return bisect.bisect_right(self.line_starts, offset)


def read_source(path: Path) -> bytes:
    try:
        return path.read_bytes()
    except FileNotFoundError:
        raise LexError(f"{path}: missing source file") from None
    except OSError as error:
        raise LexError(f"{path}: unreadable source file: {error.strerror}") from None


def split_lines(data: bytes) -> tuple[str, ...]:
    """The lines awk reads: no empty line after a final newline."""
    lines = data.decode("utf-8", errors="replace").split("\n")
    return tuple(lines[:-1] if lines[-1] == "" else lines)


def lex_files(files: Sequence[Path]) -> dict[Path, Source]:
    if not files:
        return {}
    raw = {path: split_lines(read_source(path)) for path in files}
    try:
        result = subprocess.run(
            ["bash", "-c", LEXER_SPAWN, "bash", str(LEXER_LIB), LEXER_DRIVER,
             *map(str, files)],
            capture_output=True, env={**os.environ, **LEXER_LOCALE},
        )
    except OSError as error:
        raise LexError(f"{LEXER_LIB.name}: could not start the lexer: {error}") from None
    if result.returncode != 0:
        raise LexError(
            f"{LEXER_LIB.name}: lexer exited {result.returncode}: "
            f"{result.stderr.decode('utf-8', errors='replace').strip()}")
    by_name: dict[str, list[str]] = {}
    current: list[str] = []
    for record in result.stdout.decode("utf-8", errors="replace").split("\n")[:-1]:
        mark, body = record[:1], record[1:]
        if mark == FILE_MARK:
            current = by_name.setdefault(body, [])
        elif mark == CODE_MARK:
            current.append(body)
        elif mark == OPEN_MARK:
            name, state = body.rsplit("\t", 1)
            raise LexError(f"{name}: lexer state unbalanced at EOF ({state})")
        else:
            raise LexError(f"unexpected lexer output record {record!r}")
    sources = {}
    for path in files:
        lexed = by_name.get(str(path), [])
        if len(lexed) != len(raw[path]):
            raise LexError(
                f"{path}: lexer emitted {len(lexed)} lines for {len(raw[path])}")
        sources[path] = Source(raw=raw[path], lexed=tuple(lexed))
    return sources
