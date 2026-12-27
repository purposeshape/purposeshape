"""
reify_audit_inputs.py — the paths reify-audit's PTODO, PDIAG, PDOCCOVER and
PDROP ratchets read, derived from its Rust source as probe corpora for the
infra selectors that copy those predicates.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom.

The PTODO, PDIAG and PDOCCOVER derivations read the same definitions
tests/infra/test_verify_scope.sh's PT-DRIFT and
tests/infra/test_verify_scope_branch.sh's PDIAG-DRIFT and PDOCCOVER-DRIFT
scrape, so every copy of a predicate is probed against the one Rust source.
PDROP's derivation and test_path_corpus (task 13055) have no bash DRIFT twin:
this module is the one reader of stdlib_census.rs, declaration_scope.rs,
pdrop_baseline.rs and source_shape.rs. source_shape.rs::is_test_path is called
by both pdiag.rs::is_swept_path and declaration_scope.rs::in_scope, so its
corpus is a derivation of its own, which the PDIAG and PDROP probes share. A
derivation that finds nothing returns an empty corpus or ""; the caller asserts
it is not.
"""

import re
from dataclasses import dataclass
from pathlib import Path

PTODO_RS = "crates/reify-audit/src/ptodo.rs"
PDIAG_RS = "crates/reify-audit/src/pdiag.rs"
PDOCCOVER_RS = "crates/reify-audit/src/pdoccover.rs"
PDOCCOVER_BASELINE_RS = "crates/reify-audit/src/pdoccover_baseline.rs"
STDLIB_CENSUS_RS = "crates/reify-audit/src/stdlib_census.rs"
DECLARATION_SCOPE_RS = "crates/reify-audit/src/declaration_scope.rs"
SOURCE_SHAPE_RS = "crates/reify-audit/src/source_shape.rs"
PDROP_BASELINE_RS = "crates/reify-audit/src/pdrop_baseline.rs"

_SWEPT_EXTENSION_ROW = re.compile(r'\("\.([a-z]*)",')
_TEST_FN = re.compile(r"\s*fn [a-z0-9_]+\(\)")
_ARRAY_START = re.compile(r"for path in \[")
_ARRAY_END = re.compile(r"\s*\] \{")
_QUOTED = re.compile(r'"([^"]*)"')
_EXCLUDE_ENTRY = re.compile(r'\s*"([^"]*)",')
_CHUNK_SUFFIX = re.compile(r'starts_with\(CHUNKS_PREFIX\) && path\.ends_with\("([^"]*)"\)')
_ORACLE_PAIR = re.compile(r'starts_with\("([^"]*)"\) && path\.ends_with\("([^"]*)"\)')
_STDLIB_SUFFIX = re.compile(r'starts_with\(STDLIB_PREFIX\) && path\.ends_with\("([^"]*)"\)')


def _lines(root: Path, path: str) -> list[str]:
    return (root / path).read_text(encoding="utf-8").splitlines()


def _live_lines(root: Path, path: str) -> list[str]:
    """The file's lines less every `//` comment line (doc comments included)."""
    return [line for line in _lines(root, path) if not line.lstrip().startswith("//")]


def _block(lines: list[str], start: str, end: str) -> list[str]:
    """The first run of lines from one starting `start` to the next starting `end` (sed's /a/,/b/)."""
    for n, line in enumerate(lines):
        if line.startswith(start):
            for m in range(n + 1, len(lines)):
                if lines[m].startswith(end):
                    return lines[n : m + 1]
            return lines[n:]
    return []


def _const(lines: list[str], name: str) -> str:
    """A `pub const`, `pub(crate) const` or private `const NAME: &str = "...";` literal, or "" when absent."""
    pattern = re.compile(rf'(?:pub(?:\(crate\))? )?const {name}: &str = "([^"]*)";')
    found = [match[1] for match in map(pattern.fullmatch, lines) if match]
    return found[0] if found else ""


def ptodo_swept_extensions(root: Path) -> list[str]:
    """ptodo.rs::SWEPT_EXTENSIONS, the table is_swept_ext looks paths up in; without the dot."""
    table = _block(_lines(root, PTODO_RS), "const SWEPT_EXTENSIONS", "];")
    return sorted({ext for line in table for ext in _SWEPT_EXTENSION_ROW.findall(line)})


@dataclass(frozen=True)
class PolarityCorpus:
    """A predicate's own unit-test corpus, by the polarity its asserts state."""

    accepted: tuple[str, ...]
    refused: tuple[str, ...]
    test_calls: int
    read_calls: int


def _polarity_corpus(live: list[str], predicate: str) -> PolarityCorpus:
    """A `for path in [...]` array, closed on its own line or a later one, takes the polarity of
    the `assert!(<predicate>(path)` or `assert!(!<predicate>(path)` after it; a literal assert, its
    own. `live` is a file's _live_lines, so a `//` comment line is never read, and only its test
    module (`mod tests {` onward) is. test_calls counts the module's `<predicate>(` lines;
    read_calls the asserts this reader recorded, an array assert only when a path list was
    pending. An assert the reader swallowed, or could not attach to a path list, counts in the
    first and not the second, so a reshaped test cannot drop out unseen."""
    starts = [n for n, line in enumerate(live) if line.startswith("mod tests {")]
    tests = live[starts[0]:] if starts else []
    name = re.escape(predicate)
    literal_assert = re.compile(rf'assert!\((!?){name}\("([^"]*)"')
    any_call = re.compile(rf"\b{name}\(")
    accepted: list[str] = []
    refused: list[str] = []
    pending: list[str] = []
    in_array = False
    read_calls = 0
    for line in tests:
        if _TEST_FN.match(line):
            pending = []
        if start := _ARRAY_START.search(line):
            body, closed, _ = line[start.end() :].partition("] {")
            pending = _QUOTED.findall(body)
            in_array = not closed
        elif in_array:
            if _ARRAY_END.match(line):
                in_array = False
            else:
                pending.extend(_QUOTED.findall(line))
        elif pending and f"assert!({predicate}(path)" in line:
            accepted.extend(pending)
            pending = []
            read_calls += 1
        elif pending and f"assert!(!{predicate}(path)" in line:
            refused.extend(pending)
            pending = []
            read_calls += 1
        elif literal := literal_assert.search(line):
            (refused if literal[1] else accepted).append(literal[2])
            read_calls += 1
    return PolarityCorpus(
        accepted=tuple(accepted),
        refused=tuple(refused),
        test_calls=sum(bool(any_call.search(line)) for line in tests),
        read_calls=read_calls,
    )


@dataclass(frozen=True)
class PdiagCorpus:
    """What the PDIAG probe reads: is_swept_path's own unit-test corpus and SCOPE_EXCLUDE_PREFIXES."""

    swept: PolarityCorpus
    excluded_prefixes: tuple[str, ...]


def pdiag_corpus(root: Path) -> PdiagCorpus:
    """is_swept_path's corpus (_polarity_corpus) and SCOPE_EXCLUDE_PREFIXES."""
    live = _live_lines(root, PDIAG_RS)
    excluded = _block(live, "const SCOPE_EXCLUDE_PREFIXES", "];")
    return PdiagCorpus(
        swept=_polarity_corpus(live, "is_swept_path"),
        excluded_prefixes=tuple(match[1] for match in map(_EXCLUDE_ENTRY.match, excluded) if match),
    )


def test_path_corpus(root: Path) -> PolarityCorpus:
    """source_shape.rs::is_test_path's own unit-test corpus: is_swept_path and in_scope both end
    in `!is_test_path`, so it is the PDIAG and PDROP probes' shared test-path line."""
    return _polarity_corpus(_live_lines(root, SOURCE_SHAPE_RS), "is_test_path")


@dataclass(frozen=True)
class PdoccoverInputs:
    """What the PDOCCOVER scanner reads: (symbol, prefix, suffix) roots and (symbol, path) exact paths."""

    roots: tuple[tuple[str, str, str], ...]
    exact: tuple[tuple[str, str], ...]
    oracle_starts: int
    oracle_pairs: int


def pdoccover_inputs(root: Path) -> PdoccoverInputs:
    """is_chunk_path and in_oracle_scope's prefix/suffix roots; REGISTRY_CENSUS_PATH and BASELINE_PATH.
    oracle_starts counts in_oracle_scope's starts_with calls, oracle_pairs those read here."""
    lines = _lines(root, PDOCCOVER_RS)
    chunks_prefix = _const(lines, "CHUNKS_PREFIX")
    chunk_body = _block(lines, "fn is_chunk_path(", "}")
    chunk_suffixes = [suffix for line in chunk_body for suffix in _CHUNK_SUFFIX.findall(line)]
    oracle_body = _block(lines, "fn in_oracle_scope(", "}")
    pairs = [pair for line in oracle_body for pair in _ORACLE_PAIR.findall(line)]
    chunk_roots = [("is_chunk_path", chunks_prefix, suffix) for suffix in chunk_suffixes if chunks_prefix]
    exact = (
        ("REGISTRY_CENSUS_PATH", _const(lines, "REGISTRY_CENSUS_PATH")),
        ("BASELINE_PATH", _const(_lines(root, PDOCCOVER_BASELINE_RS), "BASELINE_PATH")),
    )
    return PdoccoverInputs(
        roots=(*chunk_roots, *(("in_oracle_scope", prefix, suffix) for prefix, suffix in pairs)),
        exact=tuple((symbol, path) for symbol, path in exact if path),
        oracle_starts=sum(line.count("starts_with(") for line in oracle_body),
        oracle_pairs=len(pairs),
    )


@dataclass(frozen=True)
class PdropInputs:
    """What the PDROP scanner reads: the stdlib census (prefix, suffix), the ledger, and the
    declaration scope, with in_scope's own corpus. Its test-path line is test_path_corpus."""

    stdlib_prefix: str
    stdlib_suffix: str
    baseline: str
    self_crate: str
    declaration_scope: PolarityCorpus


def pdrop_inputs(root: Path) -> PdropInputs:
    """stdlib_census.rs's STDLIB_PREFIX and read_census's suffix filter; pdrop_baseline.rs's
    BASELINE_PATH; declaration_scope.rs's SELF_CRATE and in_scope corpus."""
    census = _lines(root, STDLIB_CENSUS_RS)
    suffixes = [suffix for line in census for suffix in _STDLIB_SUFFIX.findall(line)]
    scope = _live_lines(root, DECLARATION_SCOPE_RS)
    return PdropInputs(
        stdlib_prefix=_const(census, "STDLIB_PREFIX"),
        stdlib_suffix=suffixes[0] if suffixes else "",
        baseline=_const(_lines(root, PDROP_BASELINE_RS), "BASELINE_PATH"),
        self_crate=_const(scope, "SELF_CRATE"),
        declaration_scope=_polarity_corpus(scope, "in_scope"),
    )
