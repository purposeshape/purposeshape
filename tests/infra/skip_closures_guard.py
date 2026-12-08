#!/usr/bin/env python3
"""
skip_closures_guard.py — the under-declaration guard over
tests/infra/run-all-skip-closures.manifest (task 9780; PRD §4.1, K3).

run_all.sh's content-skip engine skips a mapped member when no path of its
closure changed since the member last passed. A closure that omits a tracked
path the member depends on is unsound: a change to that path leaves the
closure byte-identical and the member is wrongly skipped. This module reports
every omission it can see.

A member's closure is its declared row plus the engine's implicit closure
(IMPLICIT, prefixed by the infra dir's repo-relative path). Two rules decide
what that closure must cover:
- DIRECT: every anchored repo path token in the member's direct source (its
  own file and a tracked same-basename .py sibling), comments included. A
  token is anchored by a top-level entry of the tracked tree (a path under a
  top-level dir, or a top-level file's name), by FLOOR_DIRS / FLOOR_FILES, or
  is any `*.toml` name.
- CODE WALK: every tracked code file (*.sh, *.py, or mode 100755) reachable
  from the direct files or from the implicit code files (the runner's own
  code). A walked file references another code file through an anchored
  token, `$SCRIPT_DIR/<f>` or `${SCRIPT_DIR}/<f>` resolved against its own
  dir, or a Python `import X` / `from X import` resolved to X.py or
  X/__init__.py beside it. Full-line comments are skipped, and data or
  nonexistent paths in walked files are not required: a walked production
  script's pattern strings and doc citations are not reads.
A closures-row entry containing `*`, `?` or `[` is reported as glob-in-row:
run_all.sh word-splits rows unquoted, so bash expands the glob before git
sees it (the closures manifest header has the full reason).

LITERAL EXEMPTIONS (tests/infra/run-all-skip-literals.manifest, read only
here) excuse direct tokens a member writes into its own fixtures or uses as
match patterns. They never excuse a token naming a tracked code file
(literal-shadows-code) or a walked file, and a pattern that matches no
direct token (stale-literal) or belongs to no guarded row (orphan-literal)
is itself a finding.

EXCLUSION RECORDS (`# AUDITED-NO-ROW <member> E<1-4> <reason>` lines in the
closures manifest) are checked too: a record naming a rowed member
(rowed-and-excluded) or a member with no file (excluded-member-missing), and
a line with the record prefix that does not parse (malformed-exclusion), are
findings.

What it cannot see: reads through variables, git objects or tools, and the
binaries a member executes. A clean guard is a net, not a proof; adding a row
needs the member's strace audit as well (see the closures manifest header).

Not a test module itself (no `test_` prefix): run_all.sh never discovers it.
test_run_all_skip_closures.sh is the gate member; the CLI below is the dry-run
an audit uses before editing the real manifest.
"""

from __future__ import annotations

import argparse
import fnmatch
import posixpath
import re
import sys
from collections import deque
from dataclasses import dataclass
from enum import StrEnum
from functools import cache
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from tree_under_test import scratch_git  # noqa: E402

CLOSURES_MANIFEST = "run-all-skip-closures.manifest"
LITERALS_MANIFEST = "run-all-skip-literals.manifest"

# Mirrors tests/infra/run_all.sh _ra_skip_closure_specs (the member's own file is implicit too).
IMPLICIT = (
    "test_helpers.sh",
    "run_all.sh",
    "run-all-classification-lib.sh",
    "load_tolerance_lib.sh",
    "run-all-classification.manifest",
    "run-all-ambient-vars.manifest",
)

# Anchors even a tree that does not track them tokenizes with (a fixture repo);
# Repo.of adds every top-level entry of the tracked tree to these.
FLOOR_DIRS = ("scripts", "tests", "crates", "hooks", "docs", "gui", ".config", ".github")
FLOOR_FILES = (
    "dark-factory-orchestrator.yaml",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".gitignore",
)
GLOB_CHARS = frozenset("*?[")
_TRAILING = re.compile(r"[./,:;)]+$")
_EXCLUSION_PREFIX = "# AUDITED-NO-ROW "
_EXCLUSION = re.compile(r"# AUDITED-NO-ROW (\S+) (E[1-4]) \S")
_SCRIPT_DIR_REF = re.compile(r"\$\{?SCRIPT_DIR\}?/([A-Za-z0-9_./-]+)")
_FROM_IMPORT = re.compile(r"^\s*from\s+([A-Za-z_]\w*)[\w.]*\s+import\b")
_IMPORT = re.compile(r"^\s*import\s+([A-Za-z_][\w.]*(?:\s+as\s+\w+)?(?:\s*,\s*[A-Za-z_][\w.]*(?:\s+as\s+\w+)?)*)")


class FindingKind(StrEnum):
    UNCOVERED = "uncovered"
    GLOB_IN_ROW = "glob-in-row"
    STALE_LITERAL = "stale-literal"
    ORPHAN_LITERAL = "orphan-literal"
    LITERAL_SHADOWS_CODE = "literal-shadows-code"
    ROWED_AND_EXCLUDED = "rowed-and-excluded"
    EXCLUDED_MEMBER_MISSING = "excluded-member-missing"
    MALFORMED_EXCLUSION = "malformed-exclusion"


@dataclass(frozen=True)
class Finding:
    member: str
    token: str
    kind: FindingKind
    via: str | None = None

    def line(self) -> str:
        return f"{self.member} {self.token} {self.kind}" + (f" via={self.via}" if self.via else "")


def read_rows(path) -> dict[str, tuple[str, ...]]:
    """Closure rows by member, parsed as run_all.sh _ra_skip_read_closures parses them."""
    rows: dict[str, tuple[str, ...]] = {}
    for raw in Path(path).read_text().splitlines():
        fields = raw.split()
        if not fields or fields[0].startswith("#"):
            continue
        rows[fields[0]] = tuple(fields[1:])
    return rows


def _token_pattern(top_dirs, top_files) -> re.Pattern:
    def alternation(names):
        return "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))

    dirs = alternation({*FLOOR_DIRS, *top_dirs})
    files = alternation({*FLOOR_FILES, *top_files})
    return re.compile(rf"(?:{dirs})/[A-Za-z0-9_./*-]+|(?:{files})|[A-Za-z0-9_.-]+\.toml")


def _is_glob(path: str) -> bool:
    return not GLOB_CHARS.isdisjoint(path)


def covered(token: str, patterns) -> bool:
    """True iff a pattern matches token (`*` spans `/`) or token lies under it.

    Never the reverse: a directory or glob token is not covered by an entry beneath it.
    """
    t = token.removesuffix("/")
    for pattern in patterns:
        p = pattern.removesuffix("/")
        if p and (fnmatch.fnmatchcase(t, p) or fnmatch.fnmatchcase(t, p + "/*")):
            return True
    return False


@dataclass(frozen=True)
class Repo:
    """The tracked tree an audit reads; every path in it is toplevel-relative."""

    toplevel: Path
    prefix: str
    tracked: frozenset[str]
    code: frozenset[str]
    token_pattern: re.Pattern

    @classmethod
    def of(cls, infra_dir) -> Repo:
        toplevel, _, prefix = (
            scratch_git(infra_dir, "rev-parse", "--show-toplevel", "--show-prefix")
            .decode()
            .partition("\n")
        )
        tracked, code = set(), set()
        for entry in scratch_git(toplevel, "ls-files", "-s", "-z").decode().split("\0"):
            meta, _, path = entry.partition("\t")
            if not path:
                continue
            tracked.add(path)
            if path.endswith((".sh", ".py")) or meta.split(" ", 1)[0] == "100755":
                code.add(path)
        top_dirs = {path.split("/", 1)[0] for path in tracked if "/" in path}
        top_files = {path for path in tracked if "/" not in path}
        return cls(
            Path(toplevel),
            prefix.strip(),
            frozenset(tracked),
            frozenset(code),
            _token_pattern(top_dirs, top_files),
        )

    def text(self, path: str) -> str:
        file = self.toplevel / path
        return file.read_text(errors="replace") if file.is_file() else ""

    def tokens(self, text: str) -> list[str]:
        """The anchored repo path tokens in text, trailing punctuation stripped, sorted and unique."""
        stripped = (_TRAILING.sub("", m.group(0)) for m in self.token_pattern.finditer(text))
        return sorted({t for t in stripped if t})


class CodeGraph:
    """References between a Repo's code files, extracted once per file."""

    def __init__(self, repo: Repo):
        self.repo = repo
        self.refs = cache(self._refs)

    def _refs(self, path: str) -> tuple[str, ...]:
        here = posixpath.dirname(path)
        found: dict[str, None] = {}
        for line in self.repo.text(path).splitlines():
            if line.lstrip().startswith("#"):
                continue
            for candidate in (*self.repo.tokens(line), *_script_dir_refs(here, line), *_imports(here, line)):
                if candidate in self.repo.code and candidate != path:
                    found[candidate] = None
        return tuple(found)

    def reach(self, roots) -> dict[str, str]:
        """Each code file reachable from roots (roots excluded), mapped to the file referencing it."""
        via: dict[str, str] = {}
        seen = set(roots)
        queue = deque(roots)
        while queue:
            source = queue.popleft()
            for target in self.refs(source):
                if target not in seen:
                    seen.add(target)
                    via[target] = source
                    queue.append(target)
        return via


def _script_dir_refs(here: str, line: str):
    for match in _SCRIPT_DIR_REF.finditer(line):
        rel = _TRAILING.sub("", match.group(1))
        if rel:
            yield posixpath.normpath(posixpath.join(here, rel))


def _imports(here: str, line: str):
    modules = []
    if match := _FROM_IMPORT.match(line):
        modules.append(match.group(1))
    elif match := _IMPORT.match(line):
        modules.extend(item.split()[0].split(".")[0] for item in match.group(1).split(","))
    for module in modules:
        yield posixpath.join(here, module + ".py")
        yield posixpath.join(here, module, "__init__.py")


def _direct_files(repo: Repo, own: str) -> tuple[str, ...]:
    sibling = own.removesuffix(".sh") + ".py"
    return (own, sibling) if own.endswith(".sh") and sibling in repo.tracked else (own,)


class RowAuditor:
    """Audits closures rows against one repo; the runner's reach is computed once for all rows."""

    def __init__(self, infra_dir):
        self.repo = Repo.of(infra_dir)
        self.graph = CodeGraph(self.repo)
        self.implicit = tuple(self.repo.prefix + name for name in IMPLICIT)
        self.runner_reach = self.graph.reach([p for p in self.implicit if p in self.repo.code])

    def findings(self, member: str, declared, literals) -> list[Finding]:
        own = self.repo.prefix + member
        closure = (*declared, own, *self.implicit)
        direct = _direct_files(self.repo, own)
        tokens = sorted({token for path in direct for token in self.repo.tokens(self.repo.text(path))})
        code_tokens = [token for token in tokens if token in self.repo.code]
        exempt = {t for t in tokens if t not in self.repo.code and covered(t, literals)}
        missed = [t for t in tokens if t not in exempt and not covered(t, closure)]
        reached = {**self.runner_reach, **{path: own for path in direct[1:]}, **self.graph.reach(direct)}
        return [
            *(Finding(member, entry, FindingKind.GLOB_IN_ROW) for entry in declared if _is_glob(entry)),
            *(Finding(member, token, FindingKind.UNCOVERED) for token in missed),
            *(
                Finding(member, path, FindingKind.UNCOVERED, via)
                for path, via in sorted(reached.items())
                if path not in missed and not covered(path, closure)
            ),
            *(Finding(member, t, FindingKind.LITERAL_SHADOWS_CODE) for t in code_tokens if covered(t, literals)),
            *(
                Finding(member, pattern, FindingKind.STALE_LITERAL)
                for pattern in literals
                if not any(covered(token, (pattern,)) for token in tokens)
            ),
        ]


def _exclusion_findings(infra: Path, manifest_path, rows) -> list[Finding]:
    found = []
    lines = Path(manifest_path).read_text().splitlines()
    for number, line in enumerate((raw.strip() for raw in lines), 1):
        if not line.startswith(_EXCLUSION_PREFIX):
            continue
        if not (record := _EXCLUSION.match(line)):
            fields = line.split()
            where = f"{Path(manifest_path).name}:{number}"
            found.append(Finding(fields[2], where, FindingKind.MALFORMED_EXCLUSION))
            continue
        member, rubric = record.groups()
        if member in rows:
            found.append(Finding(member, rubric, FindingKind.ROWED_AND_EXCLUDED))
        if not (infra / member).is_file():
            found.append(Finding(member, rubric, FindingKind.EXCLUDED_MEMBER_MISSING))
    return found


def _literal_rows(manifest_path, literals_path) -> dict[str, tuple[str, ...]]:
    if literals_path is not None:
        return read_rows(literals_path)
    beside = Path(manifest_path).with_name(LITERALS_MANIFEST)
    return read_rows(beside) if beside.is_file() else {}


def audit(infra_dir, manifest_path, literals_path=None) -> list[Finding]:
    """Every finding for manifest_path's rows whose member exists in infra_dir, its exclusion
    records, and its literals.

    literals_path defaults to LITERALS_MANIFEST beside manifest_path, read when present.
    """
    infra = Path(infra_dir)
    auditor = RowAuditor(infra)
    literals = _literal_rows(manifest_path, literals_path)
    rows = read_rows(manifest_path)
    guarded = {m: d for m, d in rows.items() if (infra / m).is_file()}
    return [
        *(f for m, d in guarded.items() for f in auditor.findings(m, d, literals.get(m, ()))),
        *_exclusion_findings(infra, manifest_path, rows),
        *(
            Finding(member, pattern, FindingKind.ORPHAN_LITERAL)
            for member, patterns in literals.items()
            if member not in guarded
            for pattern in patterns
        ),
    ]


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Report every tracked path a skip-closures row omits; exit 1 if any.",
    )
    parser.add_argument("--infra-dir", type=Path, default=INFRA_DIR)
    parser.add_argument("--manifest", type=Path, help=f"default: <infra-dir>/{CLOSURES_MANIFEST}")
    parser.add_argument("--literals", type=Path, help=f"default: {LITERALS_MANIFEST} beside --manifest")
    args = parser.parse_args(argv)
    manifest = args.manifest or args.infra_dir / CLOSURES_MANIFEST
    findings = audit(args.infra_dir, manifest, args.literals)
    for finding in findings:
        print(finding.line())
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
