#!/usr/bin/env python3
"""
check-manifest-fixture-citations.py — fail on a capability manifest that cites
a `.ri` fixture by anything but a resolvable full repo-relative path.

Reads every TRACKED docs/prds/**/*.capability-manifest.{md,yaml} under --root
(default: this repo) from the working tree, and resolves its citations against
`git ls-files`, so an untracked copy on disk does not satisfy one.

What counts as a citation, and the spellings allowed for a path that is not
tracked: tests/prd-gate/README.md "Where fixtures live".

Exit contract:
  0  every citation resolves
  1  violations, one `path:line:col: kind: token — remedy` line each on stdout
  2  cannot check: usage, git or I/O error, no tracked manifest, or manifests
     that hold no citation at all (the scan has stopped seeing them)

--json prints {"manifests": N, "citations": [...], "violations": [...]}
instead. A citation is {path, line, col, token, form}; a violation adds
{kind, candidates, remedy}. Lines and columns count from 1.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from collections.abc import Mapping
from dataclasses import asdict, dataclass
from pathlib import Path, PurePosixPath
from types import MappingProxyType

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from reify_audit_build_record import GIT_ENV_REMOVED  # noqa: E402  (after sys.path manipulation)

PROG = "check-manifest-fixture-citations"
DEFAULT_ROOT = Path(__file__).resolve().parents[1]

MANIFEST = re.compile(r"docs/prds/(?:.+/)?[^/]+\.capability-manifest\.(?:md|yaml)")

FULL_PATH = "full-path"
BARE_FIXTURES_DIR = "bare-fixtures-dir"
UNRESOLVED = "unresolved"

# The lookbehind rejects the tail of a longer word or path, so an absolute
# path never matches. A comma joins names only inside braces.
_START = r"(?<![\w./{},*-])"
_END = r"(?![\w/]|\.\w)"
_SEGMENT = r"(?:[\w.*-]|\{[\w.,*-]*\})+"
PATH_TOKEN = re.compile(
    rf"{_START}(?:{_SEGMENT}/)*fixtures/(?:{_SEGMENT}/)*{_SEGMENT}\.ri{_END}"
)

EXIT_CLEAN = 0
EXIT_VIOLATIONS = 1
EXIT_CANNOT_CHECK = 2


class CannotCheck(Exception):
    """The checker has no verdict to give."""


@dataclass(frozen=True)
class Citation:
    path: str
    line: int
    col: int
    token: str
    form: str


@dataclass(frozen=True)
class Violation:
    citation: Citation
    kind: str
    candidates: tuple[str, ...]
    remedy: str

    def as_json(self):
        return {
            **asdict(self.citation),
            "kind": self.kind,
            "candidates": self.candidates,
            "remedy": self.remedy,
        }

    def as_text(self):
        at = self.citation
        return f"{at.path}:{at.line}:{at.col}: {self.kind}: {at.token} — {self.remedy}"


@dataclass(frozen=True)
class TrackedIndex:
    """What git tracks, as far as a fixture citation can depend on it."""

    ri_paths: frozenset[str]
    fixtures_by_name: Mapping[str, tuple[str, ...]]  # basename -> tracked paths

    @classmethod
    def of(cls, tracked):
        ri_paths = frozenset(path for path in tracked if path.endswith(".ri"))
        by_name = {}
        for path in sorted(filter(is_fixture, ri_paths)):
            by_name.setdefault(PurePosixPath(path).name, []).append(path)
        return cls(
            ri_paths=ri_paths,
            fixtures_by_name=MappingProxyType(
                {name: tuple(paths) for name, paths in by_name.items()}
            ),
        )


def is_fixture(path):
    return "fixtures" in PurePosixPath(path).parts[:-1]


def tracked_paths(root):
    env = {name: value for name, value in os.environ.items() if name not in GIT_ENV_REMOVED}
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z"], env=env, capture_output=True,
        )
    except OSError as err:
        raise CannotCheck(f"git: {err.strerror or err}") from err
    if proc.returncode != 0:
        stderr = proc.stderr.decode(errors="replace").strip()
        raise CannotCheck(f"{root}: git ls-files failed: {stderr}")
    listing = proc.stdout.decode(errors="surrogateescape")
    return tuple(path for path in listing.split("\0") if path)


def read_manifest(root, path):
    try:
        return (root / path).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as err:
        raise CannotCheck(f"{path}: cannot read manifest: {err}") from err


def scan_line(path, number, text):
    for match in PATH_TOKEN.finditer(text):
        token = match.group()
        form = BARE_FIXTURES_DIR if token.startswith("fixtures/") else FULL_PATH
        yield Citation(path, number, match.start() + 1, token, form)


def scan_manifest(path, text):
    for number, line in enumerate(text.split("\n"), start=1):
        yield from scan_line(path, number, line)


def classify(citation, index):
    """The Violation `citation` commits, or None."""
    if citation.form == FULL_PATH and citation.token in index.ri_paths:
        return None
    kind = UNRESOLVED if citation.form == FULL_PATH else citation.form
    candidates = index.fixtures_by_name.get(PurePosixPath(citation.token).name, ())
    return Violation(citation, kind, candidates, remedy(candidates))


def remedy(candidates):
    if not candidates:
        return "no tracked fixture has this name"
    return f"cite the full path: {' or '.join(candidates)}"


def parse_args(argv):
    parser = argparse.ArgumentParser(
        prog=PROG,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        description=__doc__,
    )
    parser.add_argument(
        "--root", type=Path, default=DEFAULT_ROOT,
        help="checkout to check (default: the one holding this script)",
    )
    parser.add_argument("--json", action="store_true", help="print the JSON report")
    return parser.parse_args(argv)


def check(root):
    """(manifest paths, citations, violations) for the checkout at `root`."""
    tracked = tracked_paths(root)
    manifests = [path for path in tracked if MANIFEST.fullmatch(path)]
    if not manifests:
        raise CannotCheck(f"{root}: no tracked capability manifest under docs/prds/")
    citations = [
        citation
        for path in manifests
        for citation in scan_manifest(path, read_manifest(root, path))
    ]
    if not citations:
        raise CannotCheck(f"0 fixture citations in {len(manifests)} capability manifests")
    index = TrackedIndex.of(tracked)
    verdicts = (classify(citation, index) for citation in citations)
    return manifests, citations, [verdict for verdict in verdicts if verdict]


def main(argv=None):
    args = parse_args(argv)
    try:
        manifests, citations, violations = check(args.root)
    except CannotCheck as err:
        print(f"{PROG}: cannot check: {err}", file=sys.stderr)
        return EXIT_CANNOT_CHECK
    if args.json:
        json.dump(
            {
                "manifests": len(manifests),
                "citations": [asdict(citation) for citation in citations],
                "violations": [violation.as_json() for violation in violations],
            },
            sys.stdout, indent=2, ensure_ascii=False,
        )
        print()
    else:
        for violation in violations:
            print(violation.as_text())
    print(
        f"{PROG}: {len(manifests)} manifests, {len(citations)} fixture citations, "
        f"{len(violations)} violations",
        file=sys.stderr,
    )
    return EXIT_VIOLATIONS if violations else EXIT_CLEAN


if __name__ == "__main__":
    sys.exit(main())
