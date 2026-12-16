"""attestation — the test-count attestation verify writes for dark-factory's verify cache.

When dark-factory names a path in TEST_COUNTS_ENV, a run that executed every
step of its plan writes there how many tests it selected and how many it
reported; the cache records a tree green only when the two agree. The
contract's home is dark-factory's
orchestrator/src/orchestrator/verify_cache/attested_counts.py: exactly the
fields schema, selected and reported, the counts non-negative ints. Why verify
writes it as it does: docs/notes/verify-pipeline-design.md, "Test-count
attestation".
"""

import json
import os
import tempfile
from dataclasses import dataclass
from pathlib import Path

TEST_COUNTS_ENV = "DF_VERIFY_TEST_COUNTS"
SCHEMA = "df.verify-test-counts/1"


def _check(selected, reported) -> None:
    def count(value) -> bool:
        return type(value) is int and value >= 0

    if not (count(selected) and count(reported) and reported <= selected):
        raise ValueError(
            "TestCounts: the counts are non-negative ints and no more are reported than selected "
            f"(selected={selected!r}, reported={reported!r})"
        )


@dataclass(frozen=True)
class TestCounts:
    """How many tests a run selected, and how many of them it reported."""

    selected: int
    reported: int

    def __post_init__(self):
        _check(self.selected, self.reported)

    def __add__(self, other: "TestCounts") -> "TestCounts":
        return TestCounts(self.selected + other.selected, self.reported + other.reported)


def write(path: Path, counts: TestCounts) -> None:
    """Write the attestation at `path` whole: a reader sees the old file or the new one, never a torn one.

    The text goes to a temporary file in the same directory, which then
    replaces `path`; on any failure the temporary file is removed and the
    error raised.
    """
    text = json.dumps({"schema": SCHEMA, "selected": counts.selected, "reported": counts.reported})
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise
