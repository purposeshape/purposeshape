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
from dataclasses import dataclass
from fnmatch import fnmatchcase
from pathlib import Path, PurePosixPath
from types import MappingProxyType

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from reify_audit_build_record import GIT_ENV_REMOVED  # noqa: E402  (after sys.path manipulation)

PROG = "check-manifest-fixture-citations"
DEFAULT_ROOT = Path(__file__).resolve().parents[1]

MANIFEST = re.compile(r"docs/prds/(?:.+/)?[^/]+\.capability-manifest\.(?:md|yaml)")

# Bare stems collide with ordinary identifiers too readily to be looked up
# under every fixtures directory.
STEM_CITED_DIR = "tests/prd-gate/fixtures/"

# The delivered_check values a machine reads literally: a grep needle, and
# the files a delivered capability will leave behind.
MACHINE_INPUT_KEYS = ("pattern", "paths")
MACHINE_INPUT = re.compile(
    rf"\s*(?:-\s+)?(?P<key>{'|'.join(MACHINE_INPUT_KEYS)}):(?!\S)(?:\s+(?P<value>[^\s#]))?"
)
YAML_COMMENT = re.compile(r"\s*#")
GREP_NEEDLE = re.compile(r"grep\s+`[^`]*`")

FULL_PATH = "full-path"
PINNED = "pinned"
BARE_FIXTURES_DIR = "bare-fixtures-dir"
BARE_NAME = "bare-name"
BARE_STEM = "bare-stem"
UNRESOLVED = "unresolved"

# The lookbehind rejects the tail of a longer word or path, so an absolute
# path never matches. A comma joins names only inside braces.
_START = r"(?<![\w./{}*-])"
_END = r"(?![\w/]|\.\w)"
_SEGMENT = r"(?:[\w.*-]|\{[\w.,*-]*\})+"
PATH_TOKEN = re.compile(
    rf"{_START}(?:{_SEGMENT}/)*fixtures/(?:{_SEGMENT}/)*{_SEGMENT}\.ri{_END}"
)
NAME_TOKEN = re.compile(rf"{_START}{_SEGMENT}\.ri{_END}")
STEM_TOKEN = re.compile(rf"{_START}[A-Za-z_][\w-]*(?![\w/{{}}*-]|\.\w)")
AFTER_OPEN_BRACE = re.compile(r"\{[\w.,*-]*$")
BRACE_GROUP = re.compile(r"\{([^{}]*)\}")
MARKDOWN_BOLD = re.compile(r"\*\*(?!/)")

# What may surround a full path that git does not track at HEAD.
PIN_BEFORE = re.compile(r"(?<!\w)([0-9a-f]{7,40}):$")
PENDING_AFTER = re.compile(r"[`'\"]?\s*\(#\d+\s+pending\)")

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
    pin: str | None = None  # the commit a PINNED token is read at
    is_pending: bool = False  # a FULL_PATH marked as still to be created

    def as_json(self):
        return {
            "path": self.path,
            "line": self.line,
            "col": self.col,
            "token": self.token,
            "form": self.form,
        }

    def pinned_objects(self):
        """The `<sha>:<path>` git object names this citation depends on."""
        if self.form != PINNED:
            return ()
        return tuple(f"{self.pin}:{path}" for path in expand_braces(self.token))


@dataclass(frozen=True)
class Violation:
    citation: Citation
    kind: str
    candidates: tuple[str, ...]
    remedy: str

    def as_json(self):
        return {
            **self.citation.as_json(),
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
    citable_names: frozenset[str]  # the basenames that identify a fixture on their own
    citable_stems: frozenset[str]

    @classmethod
    def of(cls, tracked):
        ri_paths = frozenset(path for path in tracked if path.endswith(".ri"))
        by_name = {}
        for path in sorted(filter(is_fixture, ri_paths)):
            by_name.setdefault(PurePosixPath(path).name, []).append(path)
        other_names = {PurePosixPath(path).name for path in ri_paths if not is_fixture(path)}
        return cls(
            ri_paths=ri_paths,
            fixtures_by_name=MappingProxyType(
                {name: tuple(paths) for name, paths in by_name.items()}
            ),
            citable_names=frozenset(
                name for name in by_name
                if is_compound(name.removesuffix(".ri")) and name not in other_names
            ),
            citable_stems=frozenset(
                PurePosixPath(path).stem for path in ri_paths
                if path.startswith(STEM_CITED_DIR) and is_compound(PurePosixPath(path).stem)
            ),
        )

    def tracks(self, path):
        if "*" in path:
            return any(fnmatchcase(tracked, path) for tracked in self.ri_paths)
        return path in self.ri_paths

    def fixtures_named(self, name):
        if "*" not in name:
            return self.fixtures_by_name.get(name, ())
        return tuple(
            path for tracked, paths in self.fixtures_by_name.items()
            if fnmatchcase(tracked, name) for path in paths
        )

    def identified_by(self, token):
        """The fixtures a bare `<name>.ri` token identifies on its own."""
        return tuple(
            path
            for name in expand_braces(token) if is_compound(name.removesuffix(".ri"))
            for path in self.fixtures_named(name)
            if PurePosixPath(path).name in self.citable_names
        )


def is_fixture(path):
    return "fixtures" in PurePosixPath(path).parts[:-1]


def is_compound(stem):
    """Whether a stem is distinctive enough to be a fixture's name in prose."""
    return "_" in stem or "-" in stem


def expand_braces(token):
    group = BRACE_GROUP.search(token)
    if not group:
        return (token,)
    head, tail = token[:group.start()], token[group.end():]
    return tuple(
        expansion
        for alternative in group[1].split(",")
        for expansion in expand_braces(head + alternative + tail)
    )


def run_git(root, *args, stdin=""):
    env = {name: value for name, value in os.environ.items() if name not in GIT_ENV_REMOVED}
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), *args],
            env=env, input=stdin.encode(), capture_output=True,
        )
    except OSError as err:
        raise CannotCheck(f"git: {err.strerror or err}") from err
    if proc.returncode != 0:
        stderr = proc.stderr.decode(errors="replace").strip()
        raise CannotCheck(f"{root}: git {args[0]} failed: {stderr}")
    return proc.stdout.decode(errors="surrogateescape")


def tracked_paths(root):
    return tuple(path for path in run_git(root, "ls-files", "-z").split("\0") if path)


def existing_blobs(root, objects):
    """Those of `objects`, `<sha>:<path>` names, that git resolves to a file."""
    if not objects:
        return frozenset()
    replies = run_git(
        root, "cat-file", "--batch-check=%(objecttype)",
        stdin="".join(f"{name}\n" for name in objects),
    )
    return frozenset(
        name for name, reply in zip(objects, replies.splitlines(), strict=True)
        if reply == "blob"
    )


def read_manifest(root, path):
    try:
        return (root / path).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as err:
        raise CannotCheck(f"{path}: cannot read manifest: {err}") from err


def find_tokens(pattern, text):
    """Matches of `pattern`, less those that start on an alternative inside braces."""
    return [
        match for match in pattern.finditer(text)
        if not AFTER_OPEN_BRACE.search(text, 0, match.start())
    ]


def blank(matches, text):
    for match in matches:
        text = text[:match.start()] + " " * len(match.group()) + text[match.end():]
    return text


def path_citation(path, number, text, match):
    """`text` runs on into the next line, where a wrapped pending marker stands."""
    pin = PIN_BEFORE.search(text, 0, match.start())
    if match.group().startswith("fixtures/"):
        form = BARE_FIXTURES_DIR
    else:
        form = PINNED if pin else FULL_PATH
    return Citation(
        path, number, match.start() + 1, match.group(), form,
        pin=pin[1] if form == PINNED else None,
        is_pending=form == FULL_PATH and bool(PENDING_AFTER.match(text, match.end())),
    )


def scan_line(path, number, text, below, index):
    """The citations of the line `text`; `below` is the line after it."""
    text = blank(MARKDOWN_BOLD.finditer(text), text)
    paths = find_tokens(PATH_TOKEN, text)
    for match in paths:
        yield path_citation(path, number, f"{text}\n{below}", match)

    text = blank(paths, text)
    names = find_tokens(NAME_TOKEN, text)
    for match in names:
        if index.identified_by(match.group()):
            yield Citation(path, number, match.start() + 1, match.group(), BARE_NAME)

    for match in find_tokens(STEM_TOKEN, blank(names, text)):
        if match.group() in index.citable_stems:
            yield Citation(path, number, match.start() + 1, match.group(), BARE_STEM)


def continues_value(line, key):
    """Whether the non-blank `line` is still inside the value of the
    MACHINE_INPUT match `key`: a wrapped scalar or flow list, or a block list."""
    if YAML_COMMENT.match(line) and not key["value"]:
        return False  # among list items; inside a scalar a `#` may be literal
    body = line.lstrip()
    indent, column = len(line) - len(body), key.start("key")
    return indent > column or (indent == column and body.startswith("- "))


def prose_lines(path, lines):
    """The (number, line) pairs of a manifest that may hold citations: YAML
    machine inputs are left out, and grep needles are blanked."""
    is_yaml = path.endswith(".yaml")
    key = None  # the last machine input, until a line outside its value
    for number, line in enumerate(lines, start=1):
        if is_yaml and line.strip():
            if key and continues_value(line, key):
                continue
            if not YAML_COMMENT.match(line):
                key = MACHINE_INPUT.match(line)
                if key:
                    continue
        yield number, blank(GREP_NEEDLE.finditer(line), line)


def scan_manifest(path, text, index):
    lines = text.split("\n")
    for number, line in prose_lines(path, lines):
        below = lines[number] if number < len(lines) else ""
        yield from sorted(
            scan_line(path, number, line, below, index), key=lambda found: found.col,
        )


def classify(citation, index, blobs):
    """The Violation `citation` commits, or None. `blobs` holds the pinned
    objects that exist."""
    if citation.form not in (FULL_PATH, PINNED):
        candidates = full_paths(citation, index)
        return Violation(citation, citation.form, candidates, cite_instead(candidates))
    if citation.form == PINNED:
        missing = [name for name in citation.pinned_objects() if name not in blobs]
    else:
        missing = [path for path in expand_braces(citation.token) if not index.tracks(path)]
    if not missing or citation.is_pending:
        return None
    candidates = tuple(dict.fromkeys(
        found for path in missing for found in index.fixtures_named(PurePosixPath(path).name)
    ))
    return Violation(
        citation, UNRESOLVED, candidates,
        f"not tracked: {', '.join(missing)}; {cite_instead(candidates)}, mark a fixture "
        "still to be created `<path> (#NNNN pending)`, or pin a deleted one `<sha>:<path>`",
    )


def full_paths(citation, index):
    """The full-path spellings a bare citation could have meant."""
    if citation.form == BARE_STEM:
        return (f"{STEM_CITED_DIR}{citation.token}.ri",)
    name = PurePosixPath(citation.token).name
    named = (path for each in expand_braces(name) for path in index.fixtures_named(each))
    return tuple(sorted({f"{PurePosixPath(path).parent}/{name}" for path in named}))


def cite_instead(candidates):
    return f"cite the full path {' or '.join(candidates) or 'of a tracked fixture'}"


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
    index = TrackedIndex.of(tracked)
    citations = [
        citation
        for path in manifests
        for citation in scan_manifest(path, read_manifest(root, path), index)
    ]
    if not citations:
        raise CannotCheck(f"0 fixture citations in {len(manifests)} capability manifests")
    blobs = existing_blobs(
        root, [name for citation in citations for name in citation.pinned_objects()]
    )
    verdicts = (classify(citation, index, blobs) for citation in citations)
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
                "citations": [citation.as_json() for citation in citations],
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
