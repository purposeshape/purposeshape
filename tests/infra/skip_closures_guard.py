#!/usr/bin/env python3
"""
skip_closures_guard.py — computes each content-skip member's closure, and lints
tests/infra/run-all-skip-closures.manifest (tasks 9780, 12224; PRD
merge-gate-riders §4.1, K3).

run_all.sh's content-skip engine skips a mapped member when no path of its
closure changed since the member last passed. A closure that omits a tracked
path the member depends on is unsound: a change to that path leaves the
closure byte-identical and the member is wrongly skipped. So the closure is
COMPUTED here from the member's own source, and run_all.sh reads it through
`--print-closures` (one `<member> <path>` line per pathspec, repo-relative,
verbatim, sorted and unique). A manifest row is the member's opt-in plus the
extras its strace audit found (the skip_closure_trace.py tool beside this
module; named without its path because the code walk below would otherwise
read the mention as a reference, and this module never runs it); a member
without a row, or whose file is missing, gets no closure and is never skipped.

A rowed member's closure is the union of:
- DIRECT: its direct files (its own file and a tracked same-basename .py
  sibling) and their direct names, minus the literal exemptions below. The
  direct names are every anchored repo path token in a direct file's whole
  text, comments included, plus that file's NAMES (below). A token is
  anchored by a top-level entry of the tracked tree (a path under a top-level
  dir, or a top-level file's name), by FLOOR_DIRS / FLOOR_FILES, or is any
  `*.toml` name. A directory or glob token of the whole text is kept as
  written, so git matches it as a pathspec.
- CODE WALK: every tracked code file (*.sh, *.py, or mode 100755) reachable
  from the direct files. A walked file references another code file through
  an anchored token, a script-dir ref, or a Python import (_ImportLines). A
  script-dir ref is `$VAR/<f>` or `${VAR}/<f>`, resolved against the dir VAR
  names: SCRIPT_DIR and _SCRIPT_DIR name the file's own dir unless the file
  binds them, and a variable the file binds to
  `$(cd "$(dirname "${BASH_SOURCE[0]}")<up>" && pwd)` names its own dir, or
  the ancestor a `/..` <up> names; that expression followed by `/<f>` is a
  ref too. A Python import: `import a.b` and
  `from a.b import n` give each package level's `.py` and `__init__.py`, and
  n as a possible submodule, resolved against the file's own dir and, when
  the file is inside a package, the parent of its outermost package;
  `from .a import n` and `from . import n` resolve against the file's own
  package (one level up per extra dot). A parenthesised import list may span
  lines. Full-line comments are skipped.
- WALKED NAMES: the NAMES of every walked code file (the runner's code
  included).
- RUNNER REACH: the code walked from the runner's own code files in IMPLICIT.
- IMPLICIT, prefixed by the infra dir's repo-relative path, and the member's
  own file.
- The row's declared extras.
Every entry is normalised; one that is empty or normalises outside the repo
(`scripts/../../x`) is dropped.

A code file's NAMES are the paths named on its non-comment lines the same way
the walk finds references: anchored tokens, script-dir refs and import
resolutions. A named path is kept whether it is present or absent at HEAD, so
deleting a file a member sources, imports or reads is a delta, and a
`<dir>/<module>.py` that would shadow an import is watched before it exists.
A glob, `.` and every tracked directory are left out of NAMES: a production
script's sweeps and pattern strings are not this member's inputs, and a sweep
a trace shows is a real input is an extra.

What the computation cannot see: reads through variables, git objects, the
binaries a member executes, directory sweeps in walked code, and an import
resolved through a sys.path entry the code adds at run time
(`sys.path.insert(0, ...)` naming another dir). Those inputs
need trace-audited extras in the member's row (or an AUDITED-NO-ROW record
when they are E1-E4 inputs), and the engine's age/merge backstop covers the
rest (PRD §4.2(5)).

The lint (audit(), the default CLI) reports:
- glob-in-row: a closures-row entry containing `*`, `?` or `[`. A row records
  the files and directories a trace saw, never a pattern.
- LITERAL EXEMPTIONS (tests/infra/run-all-skip-literals.manifest) remove
  direct names a member writes into its own fixtures or uses as match
  patterns from its closure. They never remove a name of a tracked code file
  (literal-shadows-code) or a walked file, and a pattern that matches no
  direct name (stale-literal) or belongs to no guarded row (orphan-literal)
  is itself a finding.
- EXCLUSION RECORDS (`# AUDITED-NO-ROW <member> E<1-4> <reason>` lines in the
  closures manifest): a record naming a rowed member (rowed-and-excluded) or
  a member with no file (excluded-member-missing), and a line with the record
  prefix that does not parse (malformed-exclusion), are findings.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it.
test_run_all_skip_closures.sh is the gate member over both roles.
"""

from __future__ import annotations

import argparse
import fnmatch
import os
import posixpath
import re
import subprocess
import sys
from collections import deque
from dataclasses import dataclass
from enum import StrEnum
from functools import cache
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent

CLOSURES_MANIFEST = "run-all-skip-closures.manifest"
LITERALS_MANIFEST = "run-all-skip-literals.manifest"

# The runner's own closure, appended to every member (its own file is appended too). Its code
# files are walked like a member's, and run_all.sh keeps no copy of this list.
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
# `$(cd "$(dirname "${BASH_SOURCE[0]}")<up>" && pwd)`: the dir of the file it is written in, or
# the ancestor <up> (`/..`) names; `pwd -P` and `2>/dev/null` are allowed.
_SOURCE_DIR = (
    r'\$\(\s*cd\s+"?\$\(\s*dirname\s+"?\$\{?BASH_SOURCE(?:\[0\])?\}?"?\s*\)(?P<up>[^"\s)]*)"?'
    r"(?:\s+2>/dev/null)?\s*&&\s*pwd(?:\s+-P)?(?:\s+2>/dev/null)?\s*\)"
)
_REL = r"(?P<rel>[A-Za-z0-9_./-]+)"
_SOURCE_DIR_REF = re.compile(_SOURCE_DIR + "/" + _REL)
_SOURCE_DIR_BINDING = re.compile(r'(?:^|[\s;])(?P<var>[A-Za-z_]\w*)="?' + _SOURCE_DIR + r'"?(?=$|[\s;|&#])')
_VAR_REF = re.compile(r"\$\{?(?P<var>[A-Za-z_]\w*)\}?/" + _REL)
# Names a file may use for its own dir without binding it (a lib the test that sets it sources).
_SCRIPT_DIR_NAMES = ("SCRIPT_DIR", "_SCRIPT_DIR")
_FROM_IMPORT = re.compile(r"^\s*from\s+(\.*)\s*([A-Za-z_][\w.]*)?\s+import\b(.*)$")
_IMPORT = re.compile(r"^\s*import\s+([A-Za-z_][\w.]*(?:\s+as\s+\w+)?(?:\s*,\s*[A-Za-z_][\w.]*(?:\s+as\s+\w+)?)*)")
_IDENTIFIER = re.compile(r"[A-Za-z_]\w*")


class FindingKind(StrEnum):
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

    def line(self) -> str:
        return f"{self.member} {self.token} {self.kind}"


def git_output(repo, *args) -> bytes:
    """`git -C repo args` with hooks off and no inherited GIT_* variable (run_all.sh can run
    inside a merge hook, whose GIT_DIR or GIT_INDEX_FILE would redirect the call); stdout bytes.

    The guard runs on run_all.sh's production path, so it calls git here rather than through
    a test-fixture helper."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    return subprocess.run(
        ["git", "-C", str(repo), "-c", "core.hooksPath=/dev/null", *args],
        env=env,
        capture_output=True,
        check=True,
    ).stdout


def tracked_dirs(tracked) -> frozenset[str]:
    """`.` plus every proper ancestor directory of a tracked path: the tracked directories."""
    dirs = {"."}
    for path in tracked:
        parts = path.split("/")[:-1]
        dirs.update("/".join(parts[:n]) for n in range(1, len(parts) + 1))
    return frozenset(dirs)


def read_rows(path) -> dict[str, tuple[str, ...]]:
    """Closure rows by member: comment and blank lines skipped, the last row for a member wins."""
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


def _normal(path: str) -> str | None:
    """path normalised, or None when it is empty or normalises outside the repo."""
    if not path:
        return None
    norm = posixpath.normpath(path)
    return None if norm.startswith(("..", "/")) else norm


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
    dirs: frozenset[str]
    token_pattern: re.Pattern

    @classmethod
    def of(cls, infra_dir) -> Repo:
        toplevel, _, prefix = (
            git_output(infra_dir, "rev-parse", "--show-toplevel", "--show-prefix")
            .decode()
            .partition("\n")
        )
        tracked, code = set(), set()
        for entry in git_output(toplevel, "ls-files", "-s", "-z").decode().split("\0"):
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
            tracked_dirs(tracked),
            _token_pattern(top_dirs, top_files),
        )

    def text(self, path: str) -> str:
        file = self.toplevel / path
        return file.read_text(errors="replace") if file.is_file() else ""

    def tokens(self, text: str) -> list[str]:
        """The anchored repo path tokens in text, trailing punctuation stripped and normalised (one
        normalising outside the repo is dropped), sorted and unique."""
        stripped = (_normal(_TRAILING.sub("", m.group(0))) for m in self.token_pattern.finditer(text))
        return sorted({t for t in stripped if t})


class CodeGraph:
    """References from each of a Repo's code files, extracted once per file: the tracked code
    files it references (refs) and every path it names, present or absent at HEAD (names)."""

    def __init__(self, repo: Repo):
        self.repo = repo
        self._scan = cache(self._scan_file)

    def refs(self, path: str) -> tuple[str, ...]:
        return self._scan(path)[0]

    def names(self, path: str) -> tuple[str, ...]:
        return self._scan(path)[1]

    def _import_roots(self, here: str) -> tuple[str, ...]:
        """The dirs an absolute import in a file of `here` resolves against: `here` (a script's
        sys.path[0]) and, when `here` is inside a package (a tracked `__init__.py`), the parent
        of its outermost package."""
        top = here
        while top and posixpath.join(top, "__init__.py") in self.repo.tracked:
            top = posixpath.dirname(top)
        return (here,) if top == here else (here, top)

    def _scan_file(self, path: str) -> tuple[tuple[str, ...], tuple[str, ...]]:
        here = posixpath.dirname(path)
        imports = _ImportLines(here, self._import_roots(here))
        lines = [line for line in self.repo.text(path).splitlines() if not line.lstrip().startswith("#")]
        dirs = _dir_bindings(here, lines)
        code: dict[str, None] = {}
        names: dict[str, None] = {}
        for line in lines:
            for raw in (*self.repo.tokens(line), *_script_dir_refs(here, dirs, line), *imports.paths(line)):
                candidate = _normal(raw)
                if candidate is None or _is_glob(candidate) or candidate in self.repo.dirs:
                    continue
                names[candidate] = None
                if candidate in self.repo.code and candidate != path:
                    code[candidate] = None
        return tuple(code), tuple(names)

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


def _source_dir(here: str, up: str) -> str:
    return posixpath.normpath(posixpath.join(here, up.lstrip("/")))


def _dir_bindings(here: str, lines) -> dict[str, str]:
    """The dir each variable names: SCRIPT_DIR and _SCRIPT_DIR name `here` unless the file binds
    them, and a variable the file binds to a BASH_SOURCE dir expression names that dir."""
    dirs = dict.fromkeys(_SCRIPT_DIR_NAMES, here)
    for line in lines:
        for match in _SOURCE_DIR_BINDING.finditer(line):
            dirs[match["var"]] = _source_dir(here, match["up"])
    return dirs


def _script_dir_refs(here: str, dirs: dict[str, str], line: str):
    """The paths line names under a dir: `$VAR/<f>` or `${VAR}/<f>` for a VAR in dirs, and a
    BASH_SOURCE dir expression followed by `/<f>`."""
    refs = [(_source_dir(here, m["up"]), m["rel"]) for m in _SOURCE_DIR_REF.finditer(line)]
    refs += [(dirs[m["var"]], m["rel"]) for m in _VAR_REF.finditer(line) if m["var"] in dirs]
    for base, raw in refs:
        if rel := _TRAILING.sub("", raw):
            yield posixpath.normpath(posixpath.join(base, rel))


def _module_files(root: str, dotted: str):
    """The files importing `dotted` from `root` may load: for each prefix `a`, `a.b`, ... of
    it, `<root>/a.py` and `<root>/a/__init__.py` (a parent package's `__init__` runs first)."""
    parts = dotted.split(".")
    for n in range(1, len(parts) + 1):
        stem = posixpath.join(root, *parts[:n])
        yield stem + ".py"
        yield posixpath.join(stem, "__init__.py")


def _imported_names(text: str) -> list[str]:
    """The names an import list, or one continuation line of a parenthesised list, imports:
    comments, parentheses and `as` aliases dropped, `*` ignored."""
    body = text.split("#", 1)[0].replace("(", " ").replace(")", " ")
    return [w[0] for item in body.split(",") if (w := item.split()) and _IDENTIFIER.fullmatch(w[0])]


class _ImportLines:
    """The paths the Python imports on a file's lines resolve to, fed one non-comment line at a
    time, because a parenthesised `from X import (` list continues over lines.

    - `import a.b.c` and `from a.b.c import n`: each package level's `.py` and `__init__.py`
      (_module_files), from each absolute-import root;
    - `from X import n, ...`: also `X/n.py` and `X/n/__init__.py`, since n may be a submodule;
    - `from .X import n` / `from . import n`: the same, from the importing file's package
      (one `.` per level up), plus that package's `__init__.py`.
    """

    def __init__(self, here: str, roots: tuple[str, ...]):
        self.here = here
        self.roots = roots
        self.open: tuple[str, ...] = ()  # the packages a still-open paren list imports from

    def paths(self, line: str) -> list[str]:
        if self.open:
            packages = self.open
            if ")" in line.split("#", 1)[0]:
                self.open = ()
            return list(_submodules(packages, _imported_names(line)))
        if match := _FROM_IMPORT.match(line):
            return self._from(*match.groups())
        if match := _IMPORT.match(line):
            modules = [item.split()[0] for item in match.group(1).split(",")]
            return [p for root in self.roots for m in modules for p in _module_files(root, m)]
        return []

    def _from(self, dots: str, module: str | None, rest: str) -> list[str]:
        if dots:
            base = posixpath.join(self.here, *([".."] * (len(dots) - 1)))
            roots, found = (base,), [posixpath.join(base, "__init__.py")]
        elif module:
            roots, found = self.roots, []
        else:
            return []
        packages = tuple(posixpath.join(r, *module.split(".")) if module else r for r in roots)
        if module:
            found.extend(p for r in roots for p in _module_files(r, module))
        imported = rest.split("#", 1)[0]
        if "(" in imported and ")" not in imported:
            self.open = packages
        return [*found, *_submodules(packages, _imported_names(rest))]


def _submodules(packages, names):
    for package in packages:
        for name in names:
            yield posixpath.join(package, name + ".py")
            yield posixpath.join(package, name, "__init__.py")


def _direct_files(repo: Repo, own: str) -> tuple[str, ...]:
    sibling = own.removesuffix(".sh") + ".py"
    return (own, sibling) if own.endswith(".sh") and sibling in repo.tracked else (own,)


class RowAuditor:
    """Computes and lints closures rows against one repo; the runner's reach is computed once."""

    def __init__(self, infra_dir):
        self.repo = Repo.of(infra_dir)
        self.graph = CodeGraph(self.repo)
        self.implicit = tuple(self.repo.prefix + name for name in IMPLICIT)
        runner_code = [p for p in self.implicit if p in self.repo.code]
        self.runner_reach = (*runner_code, *self.graph.reach(runner_code))

    def _direct(self, member: str) -> tuple[tuple[str, ...], list[str]]:
        """member's direct files, and the one set of names they carry: the anchored tokens of
        their whole text plus the names a non-comment line of each gives (CodeGraph.names)."""
        direct = _direct_files(self.repo, self.repo.prefix + member)
        tokens = {token for path in direct for token in self.repo.tokens(self.repo.text(path))}
        return direct, sorted(tokens.union(*(self.graph.names(path) for path in direct)))

    def closure(self, member: str, declared, literals) -> tuple[str, ...]:
        """member's closure (see the module docstring): repo-relative pathspecs, sorted and unique."""
        direct, tokens = self._direct(member)
        kept = (t for t in tokens if t in self.repo.code or not covered(t, literals))
        walked = (*self.graph.reach(direct), *self.runner_reach)
        named = (path for code in walked for path in self.graph.names(code))
        entries = (*kept, *direct, *walked, *named, *self.implicit, *declared)
        return tuple(sorted({norm for entry in entries if (norm := _normal(entry))}))

    def findings(self, member: str, declared, literals) -> list[Finding]:
        _, tokens = self._direct(member)
        return [
            *(Finding(member, entry, FindingKind.GLOB_IN_ROW) for entry in declared if _is_glob(entry)),
            *(
                Finding(member, t, FindingKind.LITERAL_SHADOWS_CODE)
                for t in tokens
                if t in self.repo.code and covered(t, literals)
            ),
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


def _guarded_rows(infra: Path, rows) -> dict[str, tuple[str, ...]]:
    return {m: d for m, d in rows.items() if (infra / m).is_file()}


def closures(infra_dir, manifest_path, literals_path=None) -> dict[str, tuple[str, ...]]:
    """Each rowed member's closure, for members whose file exists in infra_dir; an absent
    manifest maps no member.

    literals_path defaults to LITERALS_MANIFEST beside manifest_path, read when present.
    """
    if not Path(manifest_path).is_file():
        return {}
    infra = Path(infra_dir)
    auditor = RowAuditor(infra)
    literals = _literal_rows(manifest_path, literals_path)
    guarded = _guarded_rows(infra, read_rows(manifest_path))
    return {m: auditor.closure(m, d, literals.get(m, ())) for m, d in guarded.items()}


def audit(infra_dir, manifest_path, literals_path=None) -> list[Finding]:
    """Every finding for manifest_path's rows whose member exists in infra_dir, its exclusion
    records, and its literals.

    literals_path defaults to LITERALS_MANIFEST beside manifest_path, read when present.
    """
    infra = Path(infra_dir)
    auditor = RowAuditor(infra)
    literals = _literal_rows(manifest_path, literals_path)
    rows = read_rows(manifest_path)
    guarded = _guarded_rows(infra, rows)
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
        description="Lint the skip-closures manifests (exit 1 on any finding), or print each "
        "rowed member's computed closure (--print-closures, exit 0).",
    )
    parser.add_argument("--infra-dir", type=Path, default=INFRA_DIR)
    parser.add_argument("--manifest", type=Path, help=f"default: <infra-dir>/{CLOSURES_MANIFEST}")
    parser.add_argument("--literals", type=Path, help=f"default: {LITERALS_MANIFEST} beside --manifest")
    parser.add_argument(
        "--print-closures",
        action="store_true",
        help="print one `<member> <path>` line per closure pathspec (what run_all.sh reads)",
    )
    args = parser.parse_args(argv)
    manifest = args.manifest or args.infra_dir / CLOSURES_MANIFEST
    if args.print_closures:
        for member, paths in closures(args.infra_dir, manifest, args.literals).items():
            for path in paths:
                print(f"{member} {path}")
        return 0
    findings = audit(args.infra_dir, manifest, args.literals)
    for finding in findings:
        print(finding.line())
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
