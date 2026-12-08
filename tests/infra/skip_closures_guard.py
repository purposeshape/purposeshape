#!/usr/bin/env python3
"""
skip_closures_guard.py — the under-declaration guard over
tests/infra/run-all-skip-closures.manifest (task 9780; PRD §4.1, K3).

run_all.sh's content-skip engine skips a mapped member when no path of its
closure changed since the member last passed. A closure that omits a tracked
path the member depends on is unsound: a change to that path leaves the
closure byte-identical and the member is wrongly skipped. This module reports
every omission it can see.

What it sees: every anchored repo path token in a member's own source must be
covered by the member's closure, which is its declared row plus the engine's
implicit closure (IMPLICIT, prefixed by the infra dir's repo-relative path).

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
import re
import sys
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from tree_under_test import scratch_git  # noqa: E402

CLOSURES_MANIFEST = "run-all-skip-closures.manifest"

# Mirrors tests/infra/run_all.sh _ra_skip_closure_specs (the member's own file is implicit too).
IMPLICIT = (
    "test_helpers.sh",
    "run_all.sh",
    "run-all-classification-lib.sh",
    "load_tolerance_lib.sh",
    "run-all-classification.manifest",
    "run-all-ambient-vars.manifest",
)

_TOKEN = re.compile(
    r"(?:scripts|tests|crates|hooks|docs|gui|\.config|\.github)/[A-Za-z0-9_./*-]+"
    r"|dark-factory-orchestrator\.yaml"
    r"|Cargo\.(?:toml|lock)"
    r"|rust-toolchain(?:\.toml)?"
    r"|[A-Za-z0-9_.-]+\.toml"
    r"|\.gitignore"
)
_TRAILING = re.compile(r"[./,:;)]+$")


@dataclass(frozen=True)
class Finding:
    member: str
    token: str
    kind: str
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


def path_tokens(text: str) -> list[str]:
    """The anchored repo path tokens in text, trailing punctuation stripped, sorted and unique."""
    stripped = (_TRAILING.sub("", m.group(0)) for m in _TOKEN.finditer(text))
    return sorted({t for t in stripped if t})


def covered(token: str, patterns) -> bool:
    """True iff a pattern matches token (`*` spans `/`), token lies under it, or it lies under token."""
    t = token.removesuffix("/")
    for pattern in patterns:
        p = pattern.removesuffix("/")
        if not p:
            continue
        if (
            fnmatch.fnmatchcase(t, p)
            or fnmatch.fnmatchcase(t, p + "/*")
            or fnmatch.fnmatchcase(p, t + "/*")
        ):
            return True
    return False


def repo_prefix(infra_dir) -> str:
    """infra_dir relative to its repo's toplevel, with a trailing slash, or ''."""
    return scratch_git(infra_dir, "rev-parse", "--show-prefix").decode().strip()


def audit(infra_dir, manifest_path, literals_path=None) -> list[Finding]:
    """Every finding for the rows of manifest_path whose member exists in infra_dir."""
    infra = Path(infra_dir)
    prefix = repo_prefix(infra)
    implicit = tuple(prefix + name for name in IMPLICIT)
    findings: list[Finding] = []
    for member, declared in read_rows(manifest_path).items():
        source = infra / member
        if not source.is_file():
            continue
        closure = (*declared, prefix + member, *implicit)
        findings.extend(
            Finding(member, token, "uncovered")
            for token in path_tokens(source.read_text(errors="replace"))
            if not covered(token, closure)
        )
    return findings


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Report every tracked path a skip-closures row omits; exit 1 if any.",
    )
    parser.add_argument("--infra-dir", type=Path, default=INFRA_DIR)
    parser.add_argument("--manifest", type=Path, help=f"default: <infra-dir>/{CLOSURES_MANIFEST}")
    parser.add_argument("--literals", type=Path)
    args = parser.parse_args(argv)
    manifest = args.manifest or args.infra_dir / CLOSURES_MANIFEST
    findings = audit(args.infra_dir, manifest, args.literals)
    for finding in findings:
        print(finding.line())
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
