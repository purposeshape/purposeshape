#!/usr/bin/env python3
"""
prd-gate-fixture-census.py — classify every TRACKED tests/prd-gate/fixtures/
.ri file as referenced, kept or orphan.

A fixture is REFERENCED when a citation token in one of REFERENCE_CLASSES (a
probe set, a *.rs, the GUI pin file, or a doc under docs/) resolves to it. A
token resolves after its leading ./ and ../ segments are stripped, and only
when exactly one tracked .ri in the whole repo equals it or ends with "/" plus
it, and that one path is a fixture. A bare basename shared by two tracked .ri
files therefore resolves to neither.

A fixture is KEPT when tests/prd-gate/fixtures-keep-list.toml lists it with a
reason. Every other fixture is an ORPHAN. A keep entry is DANGLING when it
names no tracked fixture, and STALE when its fixture is referenced anyway.

Exit 0 when there is no finding, 1 on any finding, 2 on a usage, keep-list or
git error, or when the census read no tracked fixture at all.

This is a report, not a merge gate: see tests/prd-gate/README.md.
"""

import argparse
import os
import subprocess
import sys
import tomllib
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from types import MappingProxyType

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from reify_audit_build_record import GIT_ENV_REMOVED  # noqa: E402  (after sys.path manipulation)

PROG = "prd-gate-fixture-census"
FIXTURES_DIR = "tests/prd-gate/fixtures/"
DEFAULT_KEEP_LIST = "tests/prd-gate/fixtures-keep-list.toml"

# The referencing rule: (class name, git pathspecs). Nothing else decides
# what counts as a citation.
REFERENCE_CLASSES = (
    ("probe_set", (":(glob)tests/prd-gate/*.json",)),
    ("rust", ("*.rs",)),
    ("gui_pin", ("gui/src/__tests__/reifyGrammarCorpus.expected-clean.json",)),
    ("doc", ("docs/",)),
)

CITATION_PATTERN = r"[A-Za-z0-9_./-]+\.ri\b"

# GIT_LITERAL_PATHSPECS would turn the class pathspecs literal and silently
# empty a class. The tests import this tuple rather than restate it.
GIT_ENV_SCRUBBED = GIT_ENV_REMOVED + ("GIT_LITERAL_PATHSPECS",)

# A user's grep.lineNumber, grep.column or color.grep would prefix or wrap
# every `git grep -o` token, and a wrapped token resolves to nothing.
_GREP_OUTPUT_PINNED = ("--no-line-number", "--no-column", "--no-color")

KEEP_KEYS = frozenset({"fixture", "reason"})

EXIT_CLEAN = 0
EXIT_FINDINGS = 1
EXIT_ERROR = 2


class CensusError(Exception):
    """A usage, keep-list or git error: the census cannot give a verdict."""


@dataclass(frozen=True)
class KeepEntry:
    fixture: str
    reason: str


@dataclass(frozen=True)
class Census:
    fixtures: tuple[str, ...]
    referenced: Mapping[str, tuple[str, ...]]  # fixture -> class names
    kept: tuple[str, ...]
    orphans: tuple[str, ...]
    dangling: tuple[str, ...]
    stale: tuple[tuple[str, tuple[str, ...]], ...]  # (fixture, class names)

    def findings(self):
        lines = [f"orphan: {path}" for path in self.orphans]
        lines += [f"dangling keep entry: {path}" for path in self.dangling]
        lines += [
            f"stale keep entry: {path} (referenced by {', '.join(classes)})"
            for path, classes in self.stale
        ]
        return lines

    def summary(self):
        return (
            f"census: {len(self.fixtures)} tracked fixtures, "
            f"{len(self.referenced)} referenced, {len(self.kept)} kept, "
            f"{len(self.orphans)} orphan, {len(self.dangling)} dangling keep, "
            f"{len(self.stale)} stale keep"
        )


def git_env():
    env = dict(os.environ)
    for name in GIT_ENV_SCRUBBED:
        env.pop(name, None)
    return env


def run_git(repo, *args, ok_codes=(0,)):
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        env=git_env(), capture_output=True,
    )
    if proc.returncode not in ok_codes:
        message = proc.stderr.decode("utf-8", "replace").strip()
        raise CensusError(
            f"git {' '.join(args[:2])} failed (exit {proc.returncode}): {message}"
        )
    return proc


def tracked_ri_paths(repo):
    proc = run_git(repo, "ls-files", "-z", "--", "*.ri")
    out = proc.stdout.decode("utf-8", "surrogateescape")
    return tuple(sorted(path for path in out.split("\0") if path))


def is_fixture(path):
    return path.startswith(FIXTURES_DIR)


def suffix_index(paths):
    """Map every trailing path-component suffix of each path to the paths
    that end with it."""
    index = {}
    for path in paths:
        parts = PurePosixPath(path).parts
        for start in range(len(parts)):
            index.setdefault("/".join(parts[start:]), set()).add(path)
    return index


def normalize_token(token):
    parts = token.split("/")
    while parts and parts[0] in (".", ".."):
        parts.pop(0)
    return "/".join(parts)


def resolve(token, index):
    """The fixture a token cites, or None when it resolves to no single
    tracked fixture."""
    matches = index.get(normalize_token(token), ())
    if len(matches) != 1:
        return None
    (path,) = matches
    return path if is_fixture(path) else None


def class_tokens(repo, pathspecs):
    proc = run_git(
        repo, "grep", *_GREP_OUTPUT_PINNED, "-I", "-h", "-o", "-E", CITATION_PATTERN,
        "--", *pathspecs,
        ok_codes=(0, 1),
    )
    out = proc.stdout.decode("utf-8", "surrogateescape")
    return {line for line in out.splitlines() if line}


def referencing_classes(repo, index):
    referenced = {}
    for name, pathspecs in REFERENCE_CLASSES:
        for token in class_tokens(repo, pathspecs):
            fixture = resolve(token, index)
            if fixture is not None:
                referenced.setdefault(fixture, []).append(name)
    return {path: tuple(dict.fromkeys(names)) for path, names in referenced.items()}


def load_keep_list(path):
    """Parse the keep-list. A missing file is an empty keep-list; any shape
    violation is a CensusError naming the entry and the rule it broke."""
    try:
        raw = Path(path).read_bytes()
    except FileNotFoundError:
        return ()
    except OSError as exc:
        raise CensusError(f"{path}: cannot read keep-list: {exc}") from exc
    try:
        data = tomllib.loads(raw.decode("utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as exc:
        raise CensusError(f"{path}: keep-list is not valid TOML: {exc}") from exc

    unknown_top = sorted(set(data) - {"keep"})
    if unknown_top:
        raise CensusError(
            f"{path}: unknown top-level key(s) {', '.join(unknown_top)}; "
            "only [[keep]] tables are allowed"
        )
    tables = data.get("keep", [])
    if not isinstance(tables, list) or not all(isinstance(t, dict) for t in tables):
        raise CensusError(f"{path}: `keep` must be an array of [[keep]] tables")

    entries = []
    seen = set()
    for number, table in enumerate(tables, start=1):
        fixture = table.get("fixture")
        label = f"{path}: [[keep]] entry {number}"
        if not isinstance(fixture, str) or not fixture.strip():
            raise CensusError(f"{label}: `fixture` must be a non-empty string")
        label = f"{label} ({fixture})"
        unknown = sorted(set(table) - KEEP_KEYS)
        if unknown:
            raise CensusError(
                f"{label}: unknown key(s) {', '.join(unknown)}; "
                "allowed keys are fixture and reason"
            )
        reason = table.get("reason")
        if not isinstance(reason, str) or not reason.strip():
            raise CensusError(f"{label}: `reason` must be a non-empty string")
        if fixture in seen:
            raise CensusError(f"{label}: duplicate entry for the same fixture")
        seen.add(fixture)
        entries.append(KeepEntry(fixture=fixture, reason=reason))
    return tuple(entries)


def take_census(repo, keep_list_path):
    ri_paths = tracked_ri_paths(repo)
    fixtures = tuple(path for path in ri_paths if is_fixture(path))
    if not fixtures:
        raise CensusError(
            f"census read nothing: no tracked .ri under {FIXTURES_DIR} in {repo}"
        )
    keep = load_keep_list(keep_list_path)
    referenced = referencing_classes(repo, suffix_index(ri_paths))

    fixture_set = set(fixtures)
    keep_names = {entry.fixture for entry in keep}
    kept = tuple(sorted(f for f in fixtures if f in keep_names and f not in referenced))
    orphans = tuple(f for f in fixtures if f not in referenced and f not in keep_names)
    dangling = tuple(sorted(name for name in keep_names if name not in fixture_set))
    stale = tuple(sorted(
        (name, referenced[name]) for name in keep_names if name in referenced
    ))
    return Census(
        fixtures=fixtures,
        referenced=MappingProxyType(referenced),
        kept=kept,
        orphans=orphans,
        dangling=dangling,
        stale=stale,
    )


def parse_args(argv):
    parser = argparse.ArgumentParser(
        prog=PROG,
        description=(
            "Report every tracked tests/prd-gate/fixtures/ .ri that no probe "
            "set, *.rs, GUI pin file or doc under docs/ cites and the "
            "keep-list does not list, plus every dangling or stale keep-list "
            "entry. A report, not a merge gate."
        ),
    )
    parser.add_argument(
        "--repo", default=None,
        help="repository to census (default: the checkout holding this script)",
    )
    parser.add_argument(
        "--keep-list", default=None,
        help=f"keep-list TOML (default: <repo>/{DEFAULT_KEEP_LIST}; "
             "a missing file counts as empty)",
    )
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    repo = Path(args.repo) if args.repo else Path(__file__).resolve().parents[1]
    keep_list = Path(args.keep_list) if args.keep_list else repo / DEFAULT_KEEP_LIST
    try:
        census = take_census(repo, keep_list)
    except CensusError as exc:
        print(f"{PROG}: {exc}", file=sys.stderr)
        return EXIT_ERROR
    findings = census.findings()
    for line in findings:
        print(line)
    print(census.summary())
    return EXIT_FINDINGS if findings else EXIT_CLEAN


if __name__ == "__main__":
    sys.exit(main())
