"""infra_test_map — the rows of scripts/verify-pipeline-infra-tests.txt, read as the planner reads them.

The planner's parser is scripts/reify_verify/selection.py::_map_rows, itself a
copy of bash's `read -r _artifact _glob`: a blank line or a `#` line is
skipped, and a row is its first field and the rest of the line, split once on
spaces and tabs, both non-empty. This module is that parser for tests/infra
members that must not import reify_verify (test_verify_narrow_merge_gate.py
plans through the public CLI only); a member reads the map through it rather
than parsing the file itself.
"""

import re
from pathlib import Path

INFRA_MAP = "scripts/verify-pipeline-infra-tests.txt"

_SKIPPED = re.compile(r"\s*(#.*)?", re.ASCII)
_FIELD_SEPARATOR = re.compile(r"[ \t]+")


def parse_rows(text: str) -> list[tuple[str, str]]:
    """(artifact, glob) for every active row of map text `text`, in file order."""
    rows = []
    for line in text.split("\n"):
        if _SKIPPED.fullmatch(line):
            continue
        fields = _FIELD_SEPARATOR.split(line.strip(" \t"), maxsplit=1)
        if len(fields) == 2 and fields[0] and fields[1]:
            rows.append((fields[0], fields[1]))
    return rows


def map_rows(root: Path) -> list[tuple[str, str]]:
    """The active rows of the infra map in the tree rooted at `root`."""
    return parse_rows((root / INFRA_MAP).read_text(encoding="utf-8"))
