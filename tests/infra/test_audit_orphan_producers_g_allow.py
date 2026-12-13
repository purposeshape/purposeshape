#!/usr/bin/env python3
"""
test_audit_orphan_producers_g_allow.py — stdlib unittest holding
scripts/audit-orphan-producers.sh to the shared G-allow marker grammar.

The grammar's cases live in ONE corpus, tests/infra/fixtures/g_allow_grammar.txt.
Its Rust reader, crate::source_shape::g_allow_marker_for in crates/reify-audit,
is held to the same corpus by a unit test that include_str!s it; this file is
the script half (task 8812, B10). A case whose expectation is a body must land
in the script's allowed[] with exactly that allow_reason; a NONE case must land
in orphans[].

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_audit_orphan_producers_g_allow.sh.

The fixture is a hermetic git repo under a tempfile dir: every case becomes one
caller-less `pub fn <case name>() {}` in crates/reify-fixture/src/lib.rs, its
corpus lines directly above it and a separator code line above those, so no
upward walk can reach a neighbouring case. The REAL script runs there through
its public CLI.
"""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

REPO_ROOT = Path(__file__).resolve().parents[2]
AUDIT = REPO_ROOT / "scripts" / "audit-orphan-producers.sh"
CORPUS = REPO_ROOT / "tests" / "infra" / "fixtures" / "g_allow_grammar.txt"

SEPARATOR = "const _: () = ();"


@dataclass(frozen=True)
class Case:
    name: str
    expected: Optional[str]
    above: tuple


class CorpusError(ValueError):
    pass


def _is_rust_identifier(name):
    return (
        name != ""
        and (name[0].isascii() and (name[0].isalpha() or name[0] == "_"))
        and all(c.isascii() and (c.isalnum() or c == "_") for c in name)
    )


def _corpus_lines(text):
    """The corpus's lines as Rust's str::lines splits them: on `\\n`, with one
    trailing `\\r` dropped and no empty line after a final newline."""
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    return [line[:-1] if line.endswith("\r") else line for line in lines]


def _open_case(header, at):
    name, sep, expected = header.partition(" => ")
    if not sep:
        raise CorpusError(f"corpus line {at}: no ` => ` in {header!r}")
    if not _is_rust_identifier(name):
        raise CorpusError(f"corpus line {at}: {name!r} is not a Rust identifier")
    return Case(name, None if expected == "NONE" else expected, ())


def parse_corpus(text):
    """Parse the `@@` corpus format its own header documents into Cases, raising
    CorpusError on any malformed line, exactly where the Rust parser panics."""
    cases = []
    open_case = None
    above = []
    for at, line in enumerate(_corpus_lines(text), start=1):
        directive = line[2:] if line.startswith("@@") else None
        if open_case is not None:
            if directive is None:
                above.append(line)
            elif directive == " decl":
                cases.append(Case(open_case.name, open_case.expected, tuple(above)))
                open_case, above = None, []
            elif directive == " trailing-whitespace":
                if not (above and above[-1][-1:].isspace()):
                    raise CorpusError(
                        f"corpus line {at}: the case line above has lost its "
                        "trailing whitespace")
            else:
                raise CorpusError(f"corpus line {at}: {directive!r} inside a case")
        elif directive is None:
            if line.strip():
                raise CorpusError(f"corpus line {at}: text outside a case: {line!r}")
        elif directive.startswith(" case "):
            open_case = _open_case(directive[len(" case "):], at)
        elif not (directive == " --" or directive.startswith(" -- ")):
            raise CorpusError(f"corpus line {at}: unknown directive {directive!r}")
    if open_case is not None:
        raise CorpusError("the corpus ends inside a case")
    return cases


def fixture_source(cases):
    lines = []
    for case in cases:
        lines.append(SEPARATOR)
        lines.extend(case.above)
        lines.append(f"pub fn {case.name}() {{}}")
    return "\n".join(lines) + "\n"


def _hermetic_env():
    """The caller's environment minus GIT_*: under a git hook GIT_DIR or
    GIT_WORK_TREE would point the script's `git rev-parse --show-toplevel` back
    at the outer checkout instead of the fixture repo."""
    return {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}


def run_audit_over(cases):
    """Run the real script over a fixture repo holding `cases`; return its
    parsed JSON envelope."""
    with tempfile.TemporaryDirectory(prefix="g-allow-grammar-") as tmp:
        env = _hermetic_env()
        subprocess.run(["git", "init", "-q", tmp], check=True, env=env)
        src = Path(tmp, "crates", "reify-fixture", "src")
        src.mkdir(parents=True)
        (src / "lib.rs").write_text(fixture_source(cases), encoding="utf-8")
        proc = subprocess.run(
            ["bash", str(AUDIT), "--format", "json", "--quiet",
             "--scope", "crates/reify-*/src"],
            cwd=tmp, env=env, capture_output=True, text=True,
        )
    if proc.returncode != 0:
        raise AssertionError(
            f"audit-orphan-producers.sh exited {proc.returncode}\n"
            f"stderr:\n{proc.stderr}")
    return json.loads(proc.stdout)


class CorpusParserTest(unittest.TestCase):

    def test_reads_cases_with_verbatim_lines(self):
        text = (
            "@@ -- a comment\n"
            "\n"
            "@@ case keeps_trailing_space => body\n"
            "// G-allow: body   \n"
            "@@ trailing-whitespace\n"
            "\n"
            "@@ decl\n"
            "@@ case none_case => NONE\n"
            "@@ decl\n"
        )
        self.assertEqual(parse_corpus(text), [
            Case("keeps_trailing_space", "body", ("// G-allow: body   ", "")),
            Case("none_case", None, ()),
        ])

    def test_rejects_malformed_corpora(self):
        for text in (
            "stray text\n",
            "@@ case open => NONE\n",
            "@@ case bad-name => NONE\n@@ decl\n",
            "@@ case no_arrow\n@@ decl\n",
            "@@ case c => NONE\n@@ -- comment inside\n@@ decl\n",
            "@@ unknown\n",
            "@@ case c => NONE\n// G-allow:\n@@ trailing-whitespace\n@@ decl\n",
            "@@ case c => NONE\n@@ trailing-whitespace\n@@ decl\n",
        ):
            with self.subTest(text=text):
                with self.assertRaises(CorpusError):
                    parse_corpus(text)


@unittest.skipUnless(shutil.which("git"), "git not on PATH")
class ScriptAgreesWithCorpusTest(unittest.TestCase):

    @classmethod
    def setUpClass(cls):
        cls.cases = parse_corpus(CORPUS.read_text(encoding="utf-8"))
        if not cls.cases:
            raise AssertionError(f"{CORPUS} parsed to zero cases")
        cls.envelope = run_audit_over(cls.cases)

    def test_case_names_are_unique(self):
        names = [case.name for case in self.cases]
        self.assertEqual(len(names), len(set(names)))

    def test_every_case_is_scanned_exactly_once(self):
        listed = sorted(row["name"] for key in ("orphans", "allowed")
                        for row in self.envelope[key])
        self.assertEqual(listed, sorted(case.name for case in self.cases))
        self.assertEqual(self.envelope["total_pub_fns_scanned"], len(self.cases))

    def test_each_case_lands_where_the_corpus_expects(self):
        orphans = {row["name"] for row in self.envelope["orphans"]}
        allowed = {row["name"]: row["allow_reason"] for row in self.envelope["allowed"]}
        for case in self.cases:
            with self.subTest(case=case.name):
                if case.expected is None:
                    self.assertIn(case.name, orphans)
                    self.assertNotIn(case.name, allowed)
                else:
                    self.assertNotIn(case.name, orphans)
                    self.assertEqual(allowed.get(case.name), case.expected)


if __name__ == "__main__":
    unittest.main()
