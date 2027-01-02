#!/usr/bin/env python3
"""
test_verify_docs_readers.py — an edit of a doc that a compiled test reads runs
that test's crate (task 6077; docs/prds/verify-scope-contract.md §3).

docs/ is inert to the verify planner, so a doc that crates/, tree-sitter-reify/
or gui/ sources open must be registered, or a docs-only change plans no run of
the reader. The readers are derived: every mention docs_reader_census.py finds
in those trees' Rust, TypeScript and JavaScript, less its NOT_A_LIVE_READ
table. Each doc they read is then staged alone in the shared clone, and the
Python planner's --print-scope record must run each reader: its package is in
the affected closure, or vitest runs.

The merge lane's rule for the same mentions is
tests/infra/test_narrow_merge_gate_policy.py's. This module never imports
reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_docs_readers.sh.
"""

import json
import subprocess
import sys
import tempfile
import tomllib
import unittest
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from cargo_metadata_replay import ReplayMode  # noqa: E402
from docs_reader_census import (  # noqa: E402
    DOCS_TREE,
    THIS_FILE as CENSUS,
    census_paths,
    crate_root,
    docstring_lines,
    is_comment_line,
    named_paths,
    not_a_live_read,
    read_sites,
)
from infra_test_map import INFRA_MAP, map_rows  # noqa: E402
from scope_record_harness import (  # noqa: E402
    STAGED_SCOPE,
    InClone,
    base_env,
    discard_clone,
    scope_record,
)

sys.path.insert(0, str(INFRA_DIR.parents[1] / "scripts"))
from reify_path_attribution import COMPILED_DOC_READERS  # noqa: E402

ATTRIBUTION = "scripts/reify_path_attribution.py"
CLASSIFIER = "scripts/reify_verify/scope.py::_classify"
DOC_SYNC_PATHS = "scripts/doc-sync-paths.txt"
COMPILED_TREES = ("crates/", "tree-sitter-reify/", "gui/")
RUST = ".rs"
SCRIPTS = (".ts", ".tsx", ".js", ".mjs", ".cjs")


def tearDownModule():
    discard_clone()


class CensusMatching(unittest.TestCase):
    """docs_reader_census.py's rules for when a line names a doc, over literal lines."""

    COVERED = frozenset({"docs/a.md", "docs/prds/b.toml", "ROOT.md"})

    def test_every_supported_spelling_names_its_doc(self):
        for text, doc in (
            ('include_str!("docs/a.md")', "docs/a.md"),
            ("see docs/a.md.", "docs/a.md"),
            ('open("ROOT.md")', "ROOT.md"),
            ('cat "$REPO_ROOT/docs/a.md"', "docs/a.md"),
            ("'../../docs/a.md'", "docs/a.md"),
            ('concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/a.md")', "docs/a.md"),
            ("path.join(root, 'docs', 'a.md')", "docs/a.md"),
            ('ROOT / "docs" / "prds" / "b.toml"', "docs/prds/b.toml"),
            ('Path("docs") / "a.md"', "docs/a.md"),
            ('root.join("docs").join("prds").join("b.toml")', "docs/prds/b.toml"),
        ):
            with self.subTest(text=text):
                self.assertEqual(named_paths(text, self.COVERED), {doc})

    def test_a_longer_path_or_split_prose_names_no_doc(self):
        for text in (
            '"xdocs/a.md"',
            '"docs/a.mdx"',
            '"docs/a.md/b"',
            '"docs/uncovered.md"',
            '"docs" and "a.md"',
            '"docs", dir, "a.md"',
        ):
            with self.subTest(text=text):
                self.assertEqual(named_paths(text, self.COVERED), set())

    def test_a_comment_line_is_told_by_its_files_language(self):
        for site, text, comment in (
            ("crates/x/src/lib.rs", "    // docs/a.md", True),
            ("crates/x/src/lib.rs", "#[path = \"docs/a.md\"]", False),
            ("crates/x/src/lib.rs", 'read("docs/a.md"); // why', False),
            ("scripts/x.sh", "# docs/a.md", True),
            ("gui/src/x.ts", " * docs/a.md", True),
            ("gui/src/x.json", "# docs/a.md", False),
        ):
            with self.subTest(site=site, text=text):
                self.assertEqual(is_comment_line(site, text), comment)

    def test_only_a_docstring_is_prose_in_python(self):
        source = (
            '"""Module prose,\ndocs/a.md."""\n'
            'DOC = "docs/a.md"\n'
            'def f():\n    """docs/a.md"""\n    return "docs/a.md"\n'
        )
        with tempfile.TemporaryDirectory() as scratch:
            (Path(scratch) / "x.py").write_text(source, encoding="utf-8")
            self.assertEqual(docstring_lines(Path(scratch), "x.py"), {1, 2, 5})


@dataclass(frozen=True)
class Reader:
    """One line of a compiled source that reads `doc`; `package` owns it, or is None when vitest runs it."""

    doc: str
    site: str
    line: int
    package: str | None

    def runs_under(self, record: dict) -> bool:
        if self.package is None:
            return record["narrowing"]["run_gui_vitest"] == 1
        return record["scope"]["run_rust"] == 1 and self.package in record["narrowing"]["closure"]

    def unrun(self, record: dict) -> str:
        """Why the run `record` describes misses this reader, and what to do about it."""
        scope, narrowing = record["scope"], record["narrowing"]
        if self.package is None:
            runner, remedy = "vitest", f"give the doc a gui arm in {CLASSIFIER}"
        else:
            runner = self.package
            remedy = f"name {self.package} in the doc's COMPILED_DOC_READERS row in {ATTRIBUTION}"
        return (
            f"{self.doc} is read at {self.site}:{self.line}, but an edit of it does not run {runner} "
            f"(run_rust={scope['run_rust']} closure={narrowing['closure']} "
            f"run_gui_vitest={narrowing['run_gui_vitest']}): {remedy}, or, if that line does not read the doc, "
            f"add a NOT_A_LIVE_READ entry with its reason to {CENSUS}"
        )


class DocsReaders(InClone):
    CARGO_METADATA_REPLAY = ReplayMode.SERVE

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        root = cls.clone.root
        cls.tracked = frozenset(filter(None, cls.clone.git("ls-files", "-z").split("\0")))
        cls.readers = [
            Reader(doc, site, line, cls.package_of(site))
            for doc, sites in read_sites(root, cls.tracked, census_paths(cls.tracked)).items()
            if doc.startswith(DOCS_TREE)
            for site, line in sites
            if site.startswith(COMPILED_TREES)
            and site.endswith((RUST, *SCRIPTS))
            and not not_a_live_read(site, doc)
        ]
        docs = sorted({reader.doc for reader in cls.readers})
        outcomes = cls.clone.read_each_staged_alone(docs, STAGED_SCOPE)
        cls.records = {doc: scope_record(outcome) for doc, outcome in outcomes.items()}

    @classmethod
    def package_of(cls, site: str) -> str | None:
        """The package whose tests run `site`; None for a script, which vitest runs."""
        if not site.endswith(RUST):
            return None
        manifest = cls.clone.root / crate_root(site, cls.tracked) / "Cargo.toml"
        return tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]["name"]

    def registered_crates(self) -> dict[str, set[str]]:
        """{tracked docs/ file: the crates the path attribution gives it}, a doc it gives none left out."""
        docs = sorted(path for path in self.tracked if path.startswith(DOCS_TREE))
        answer = subprocess.run(
            [sys.executable, str(self.clone.root / ATTRIBUTION), "attribute", "--format", "json"],
            input="".join(f"{doc}\n" for doc in docs), capture_output=True, text=True, env=base_env(), check=True,
        )
        records = [json.loads(line) for line in answer.stdout.splitlines()]
        self.assertEqual([record["path"] for record in records], docs, "premise: one record per doc")
        crates = {record["path"]: {*record["seed_crates"], *record["unioned_crates"]} for record in records}
        return {doc: named for doc, named in crates.items() if named}

    def test_every_reader_runs_when_its_doc_is_edited(self):
        self.assertTrue(any(reader.package for reader in self.readers), "premise: the census finds a Rust reader")
        self.assertTrue(any(not reader.package for reader in self.readers), "premise: and a TypeScript one")
        missed = [reader.unrun(self.records[reader.doc]) for reader in self.readers
                  if not reader.runs_under(self.records[reader.doc])]
        if missed:
            self.fail("\n".join(missed))

    def test_only_a_doc_a_script_reads_is_a_frontend_path(self):
        script_read = {reader.doc for reader in self.readers if reader.package is None}
        frontend = {doc for doc, record in self.records.items() if record["scope"]["gui_path_signal"]}
        self.assertTrue(set(self.records) - script_read, "premise: some doc has only Rust readers")
        self.assertEqual(
            sorted(frontend), sorted(script_read),
            f"{CLASSIFIER} sets gui_path_signal, which runs the whole vitest suite, exactly for the docs "
            "TypeScript or JavaScript reads",
        )

    def test_every_registered_reader_still_reads(self):
        readers = defaultdict(set)
        for reader in self.readers:
            readers[reader.doc].add(reader.package)
        registered = self.registered_crates()
        self.assertTrue(registered, f"premise: {ATTRIBUTION} gives some doc a crate")
        stale = [
            f"{ATTRIBUTION} says {crate} reads {doc}, but no source line of it does: drop the crate from the row"
            for doc, crates in sorted(registered.items())
            for crate in sorted(crates - readers[doc])
        ]
        if stale:
            self.fail("\n".join(stale))

    def test_every_registered_doc_exists(self):
        doc_sync = (self.clone.root / DOC_SYNC_PATHS).read_text(encoding="utf-8").splitlines()
        registries = {
            ATTRIBUTION: COMPILED_DOC_READERS,
            INFRA_MAP: [artifact for artifact, _ in map_rows(self.clone.root)],
            DOC_SYNC_PATHS: [line.strip() for line in doc_sync if line.strip() and not line.startswith("#")],
        }
        for registry, paths in registries.items():
            docs = {path for path in paths if path.startswith(DOCS_TREE)}
            with self.subTest(registry=registry):
                self.assertTrue(docs, "premise: the registry names a doc")
                self.assertEqual(sorted(docs - self.tracked), [], f"{registry} names a doc that is not tracked")


if __name__ == "__main__":
    unittest.main()
