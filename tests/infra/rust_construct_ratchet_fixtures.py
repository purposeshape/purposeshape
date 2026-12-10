"""Hermetic Rust-source fixtures shared by the suites built on
tests/infra/rust_construct_ratchet.py: source-text builders and a per-test temp
dir standing in for the repo root.

Not a test module (no test_ prefix), so no runner collects it.
"""

import tempfile
import unittest
from contextlib import contextmanager
from pathlib import Path

import rust_construct_ratchet as rcr

TEST_MODULE = "#[cfg(test)]\nmod tests {\n    fn t() {\n%s    }\n}\n"


def rust_fn(*body_lines):
    return "fn fixture() {\n" + "".join(line + "\n" for line in body_lines) + "}\n"


def cfg_test_module(*body_lines):
    return TEST_MODULE % "".join(f"        {line}\n" for line in body_lines)


def write_file(root, rel, text, mode="w"):
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open(mode, encoding="utf-8") as handle:
        handle.write(text)
    return path


@contextmanager
def reverted_edit(root, rel, text, mode="a"):
    """Write `text` to `rel` through write_file for the block's duration, then
    restore the file's bytes, or remove the file and every directory the write
    created, even when the block raises. Yields the written path."""
    path = root / rel
    before = path.read_bytes() if path.exists() else None
    created = []
    parent = path.parent
    while not parent.exists():
        created.append(parent)
        parent = parent.parent
    try:
        yield write_file(root, rel, text, mode)
    finally:
        if before is None:
            path.unlink(missing_ok=True)
            for directory in created:
                directory.rmdir()
        else:
            path.write_bytes(before)


@contextmanager
def appended_sample(root, rel, line):
    """Append `line` to `rel` inside one more rust_fn for the block's duration,
    yielding the 'path:line' it lands on: the line after the fn's opening line."""
    start = (root / rel).read_text(encoding="utf-8").count("\n")
    with reverted_edit(root, rel, rust_fn(line)):
        yield f"{rel}:{start + 2}"


class TempRoot(unittest.TestCase):
    """A per-test temp dir standing in for the repo root."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def write(self, rel, text):
        return write_file(self.root, rel, text)

    def fresh_root(self):
        return Path(tempfile.mkdtemp(dir=self.root))

    def evaluate_one(self, row):
        (result,) = rcr.evaluate((row,), self.root)
        return result
