#!/usr/bin/env python3
"""
test_verify_audit_scope.py — which paths feed reify-audit's PTODO, PDIAG,
PDOCCOVER and PDROP ratchets is read from crates/reify-audit/scope-predicates.toml,
the file reify-audit embeds, and selection picks a ratchet's leaf by it (S18 φ,
task 9314).

TestParse calls reify_verify.auditscope.parse in process. Its probes and its
refused texts are the ones crates/reify-audit/src/scope_predicates.rs tests
its own reader with, and parsing the committed file checks every example in it,
so the two readers are held to one meaning.

TestSelectionReadsTheScopeFile drives `python3 -I -B scripts/verify.py ...
--print-scope` as a subprocess in scope_record_harness.py's shared clone, with
the clone's scope file as committed, edited, deleted and invalid.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_audit_scope.sh.
"""

import sys
import tomllib
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from reify_verify import auditscope  # noqa: E402
from scope_record_harness import (  # noqa: E402
    BRANCH_SCOPE,
    STAGED_SCOPE,
    InClone,
    base_env,
    discard_clone,
    leaf_globs,
    scope_record,
)

SCOPE_FILE = "crates/reify-audit/scope-predicates.toml"
PTODO_LEAF = "tests/infra/test_reify_audit_ptodo.sh"
PDIAG_LEAF = "tests/infra/test_reify_audit_pdiag.sh"
PDOCCOVER_LEAF = "tests/infra/test_reify_audit_pdoccover.sh"
PDROP_LEAF = "tests/infra/test_reify_audit_pdrop.sh"
BRANCH_RATCHETS = (PDIAG_LEAF, PDOCCOVER_LEAF, PDROP_LEAF)


def tearDownModule():
    discard_clone()


ANY_SCOPE = """\
roots = ["src/"]
extensions = [".rs"]
examples_inside = ["src/a.rs"]
examples_outside = ["docs/a.rs"]
"""

# A small valid file: each table's header and body.
VALID = {
    "[ptodo]": """\
swept_extensions = [
    { extension = ".rs", language = "rust" },
    { extension = ".sh", language = "hash-comment" },
]
""",
    "[test_path]": """\
contains = ["/tests/", ".test."]
ends_with = ["_test.rs", "/tests.rs", "_tests.rs", "/tests", "_tests"]
examples_inside = ["tests/a.rs"]
examples_outside = ["src/a.rs"]
""",
    "[pdiag]": 'baseline = "crates/x/pdiag.txt"\n',
    "[pdiag.swept]": ANY_SCOPE,
    "[pdoccover]": 'census = ["crates/x/src/names.rs"]\nbaseline = "crates/x/pdoccover.txt"\n',
    "[pdoccover.chunks]": ANY_SCOPE,
    "[[pdoccover.oracle]]": ANY_SCOPE,
    "[pdrop]": 'baseline = "crates/x/pdrop.txt"\n',
    "[stdlib_census]": ANY_SCOPE,
    "[declaration_scope]": ANY_SCOPE,
}


def text_with(header, body):
    """VALID with the body of the table `header` opens replaced."""
    assert header in VALID, header
    return "".join(f"{h}\n{valid if h != header else body}\n" for h, valid in VALID.items())


def edited(text, old, new):
    """`text` with its one `old` replaced."""
    assert text.count(old) == 1, f"{old!r} occurs {text.count(old)} times"
    return text.replace(old, new)


class TestParse(unittest.TestCase):
    """auditscope.parse: the committed file, the grammar, and one refusal per invariant."""

    def assert_scope(self, rules, inside, outside):
        """The path scope `rules` declares holds each of `inside` and none of `outside`."""
        body = f"{rules}\nexamples_inside = {inside[:1]}\nexamples_outside = {outside[:1]}\n"
        scope = auditscope.parse(text_with("[stdlib_census]", body)).stdlib_census
        for expected, paths in ((True, inside), (False, outside)):
            for path in paths:
                with self.subTest(rules=rules, path=path):
                    self.assertIs(scope.contains(path), expected)

    def assert_refused(self, text, *named):
        with self.assertRaises(auditscope.InvalidScopeFile) as refusal:
            auditscope.parse(text)
        for value in named:
            self.assertIn(value, str(refusal.exception))

    def test_the_committed_file_parses(self):
        auditscope.parse((REPO_ROOT / SCOPE_FILE).read_text(encoding="utf-8"))

    def test_a_literal_root_is_a_string_prefix(self):
        self.assert_scope(
            'roots = ["a/b/"]\nextensions = [".rs"]',
            ["a/b/c.rs", "a/b/c/d.rs"],
            ["a/bc.rs", "a/b.rs", "x/a/b/c.rs", "a//b/c.rs"],
        )

    def test_a_star_root_segment_stands_for_exactly_one_segment(self):
        self.assert_scope(
            'roots = ["crates/*/src/"]\nextensions = [".rs"]',
            ["crates/x/src/a.rs", "crates/x/src/deep/a.rs", "crates//src/a.rs"],
            ["crates/x/y/src/a.rs", "crates/src/a.rs", "crates/x/src.rs", "crates/x/src"],
        )

    def test_an_extension_anchors_at_the_end_of_the_path(self):
        self.assert_scope(
            'roots = ["a/"]\nextensions = [".rs", ".ri"]',
            ["a/b.rs", "a/b.ri", "a/b.x.rs"],
            ["a/b.rs.orig", "a/b.rs/c", "a/b.RS", "a/brs"],
        )

    def test_an_excluded_prefix_is_a_string_prefix(self):
        self.assert_scope(
            'roots = ["a/"]\nextensions = [".rs"]\nexclude_prefixes = ["a/no/"]',
            ["a/b.rs", "a/not/b.rs", "a/x/a/no/b.rs"],
            ["a/no/b.rs"],
        )

    def test_test_paths_are_outside_only_a_scope_that_excludes_them(self):
        rules = 'roots = ["a/"]\nextensions = [".rs"]'
        self.assert_scope(rules, ["a/b.rs", "a/tests/b.rs"], ["nowhere"])
        self.assert_scope(f"{rules}\nexclude_test_paths = false", ["a/b.rs", "a/tests/b.rs"], ["nowhere"])
        self.assert_scope(f"{rules}\nexclude_test_paths = true", ["a/b.rs"], ["a/tests/b.rs"])

    def test_test_path_entries_are_tested_against_the_path_with_a_leading_slash(self):
        test_path = auditscope.TestPathRule(
            contains=("/tests/", ".test."),
            ends_with=("_test.rs", "/tests.rs", "_tests.rs", "/tests", "_tests"),
        )
        for path in (
            "tests/foo.rs",
            "crates/x/tests/a.rs",
            "crates/x/src/foo/tests.rs",
            "x_tests.rs",
            "crates/x/tests",
            "crates/x/src/foo_tests",
        ):
            with self.subTest(path=path):
                self.assertTrue(test_path.holds(path))
        for path in ("crates/x/src/tests_support.rs", "latest.rs", "tests.rs.rs"):
            with self.subTest(path=path):
                self.assertFalse(test_path.holds(path))

    def test_a_ptodo_extension_is_matched_case_insensitively(self):
        scopes = auditscope.parse(text_with("[pdrop]", VALID["[pdrop]"]))
        for path in ("a.rs", "X.RS", "d/a.Sh"):
            with self.subTest(path=path):
                self.assertTrue(scopes.ptodo_swept(path))
        for path in ("a.md", "a.rs.orig"):
            with self.subTest(path=path):
                self.assertFalse(scopes.ptodo_swept(path))

    def test_a_text_outside_the_schema_is_refused(self):
        self.assert_refused("[ptodo\n", "line 1")
        self.assert_refused(text_with("[pdrop]", ""), "pdrop", "baseline")
        self.assert_refused(text_with("[pdrop]", 'baseline = "b.txt"\nledger = "c.txt"'), "pdrop", "ledger")
        self.assert_refused(text_with("[pdrop]", "baseline = 3"), "pdrop", "baseline")
        self.assert_refused("ledger = 3\n" + text_with("[pdrop]", VALID["[pdrop]"]), "ledger")
        self.assert_refused(text_with("[pdiag.swept]", ANY_SCOPE + "exclude_test_paths = 1"), "exclude_test_paths")
        self.assert_refused(
            text_with("[ptodo]", 'swept_extensions = [{ extension = ".rs", language = "cobol" }]'), "cobol"
        )

    def test_a_root_that_is_not_a_repo_relative_directory_of_whole_segments_is_refused(self):
        for root in ("src", "", "/src/", "/", "cr*tes/", "crates/x*/src/", "**/"):
            with self.subTest(root=root):
                body = edited(ANY_SCOPE, '"src/"', f'"{root}"')
                self.assert_refused(text_with("[pdiag.swept]", body), "pdiag.swept", repr(root))

    def test_an_empty_list_is_refused_by_table_and_key(self):
        for header, table, key in (
            ("[pdiag.swept]", "pdiag.swept", "roots"),
            ("[pdoccover.chunks]", "pdoccover.chunks", "extensions"),
            ("[stdlib_census]", "stdlib_census", "examples_inside"),
            ("[declaration_scope]", "declaration_scope", "examples_outside"),
            ("[test_path]", "test_path", "contains"),
            ("[test_path]", "test_path", "ends_with"),
            ("[test_path]", "test_path", "examples_inside"),
            ("[test_path]", "test_path", "examples_outside"),
        ):
            with self.subTest(table=table, key=key):
                lines = VALID[header].splitlines()
                body = "\n".join(f"{key} = []" if line.startswith(f"{key} = ") else line for line in lines)
                self.assert_refused(text_with(header, body), table, key, "empty")
        self.assert_refused(text_with("[ptodo]", "swept_extensions = []"), "ptodo", "swept_extensions", "empty")
        self.assert_refused(text_with("[pdoccover]", 'census = []\nbaseline = "b.txt"'), "pdoccover", "census", "empty")

    def test_an_extension_that_is_not_one_dotted_suffix_is_refused(self):
        for extension in ("rs", ".", "", ".d.ts", "./rs"):
            with self.subTest(extension=extension):
                body = edited(ANY_SCOPE, '".rs"', f'"{extension}"')
                self.assert_refused(text_with("[pdoccover.chunks]", body), "pdoccover.chunks", repr(extension))
                row = f'swept_extensions = [{{ extension = "{extension}", language = "rust" }}]'
                self.assert_refused(text_with("[ptodo]", row), "ptodo", repr(extension))

    def test_a_ptodo_extension_that_is_upper_case_or_listed_twice_is_refused(self):
        upper = 'swept_extensions = [{ extension = ".Rs", language = "rust" }]'
        self.assert_refused(text_with("[ptodo]", upper), "'.Rs'")
        twice = edited(VALID["[ptodo]"], '".sh"', '".rs"')
        self.assert_refused(text_with("[ptodo]", twice), "'.rs'", "twice")

    def test_a_ledger_or_census_path_that_names_no_one_file_is_refused(self):
        for path in ("", "/a.txt", "a/", "a/*.txt"):
            for header, body, key in (
                ("[pdiag]", f'baseline = "{path}"', "pdiag.baseline"),
                ("[pdrop]", f'baseline = "{path}"', "pdrop.baseline"),
                ("[pdoccover]", f'census = ["a.rs"]\nbaseline = "{path}"', "pdoccover.baseline"),
                ("[pdoccover]", f'census = ["a.rs", "{path}"]\nbaseline = "b.txt"', "pdoccover.census"),
            ):
                with self.subTest(key=key, path=path):
                    self.assert_refused(text_with(header, body), key, repr(path))

    def test_an_example_its_table_contradicts_is_refused(self):
        inside = edited(ANY_SCOPE, '["src/a.rs"]', '["src/a.rs", "docs/b.rs"]')
        self.assert_refused(
            text_with("[[pdoccover.oracle]]", f"{ANY_SCOPE}[[pdoccover.oracle]]\n{inside}"),
            "pdoccover.oracle[1]",
            "'docs/b.rs'",
        )
        outside = edited(ANY_SCOPE, '["docs/a.rs"]', '["docs/a.rs", "src/b.rs"]')
        self.assert_refused(text_with("[declaration_scope]", outside), "declaration_scope", "'src/b.rs'")
        for old, new in (("tests/a.rs", "a.rs"), ("src/a.rs", "src/tests")):
            with self.subTest(example=new):
                body = edited(VALID["[test_path]"], f'"{old}"', f'"{new}"')
                self.assert_refused(text_with("[test_path]", body), "test_path", repr(new))


class TestSelectionReadsTheScopeFile(InClone):
    """What the clone's scope file says decides which changed path selects which ratchet leaf."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.clone.reset()
        cls.scope_file = cls.clone.root / SCOPE_FILE
        cls.text = cls.scope_file.read_text(encoding="utf-8")
        cls.declared = tomllib.loads(cls.text)

    def rewrite(self, old, new):
        """Edit the clone's working-tree scope file, unstaged."""
        self.scope_file.write_text(edited(self.text, old, new), encoding="utf-8")

    def staged_outcome(self, path):
        self.clone.stage(path)
        return self.clone.py(STAGED_SCOPE, base_env())

    def branch_outcome(self, path):
        """The record of a branch whose one change is `path`, over the tree as committed."""
        self.clone.start_branch()
        self.clone.stage(path)
        return self.clone.py(BRANCH_SCOPE, base_env())

    def assert_one_scope_file_warning(self, outcome):
        lines = [line for line in outcome.stderr.splitlines() if SCOPE_FILE in line]
        self.assertEqual(len(lines), 1, outcome.stderr)
        self.assertTrue(lines[0].startswith("verify.sh: WARNING — "), lines[0])

    def ratchets(self):
        """Each branch ratchet's leaf, its path scopes as parsed, the tables that declare them and its own files."""
        scopes = auditscope.parse(self.text)
        pdiag, pdoccover = self.declared["pdiag"], self.declared["pdoccover"]
        yield PDIAG_LEAF, (scopes.pdiag_swept,), [pdiag["swept"]], [pdiag["baseline"]]
        yield (
            PDOCCOVER_LEAF,
            scopes.pdoccover_scopes,
            [pdoccover["chunks"], *pdoccover["oracle"]],
            [*pdoccover["census"], pdoccover["baseline"]],
        )
        yield (
            PDROP_LEAF,
            (scopes.stdlib_census, scopes.declaration_scope),
            [self.declared["stdlib_census"], self.declared["declaration_scope"]],
            [self.declared["pdrop"]["baseline"]],
        )

    def test_an_extension_added_to_the_file_selects_the_ptodo_gate(self):
        self.assertNotIn(PTODO_LEAF, leaf_globs(scope_record(self.staged_outcome("docs/probe.zz"))))
        row = '    { extension = ".py", language = "hash-comment" },\n'
        self.rewrite(row, f'{row}    {{ extension = ".zz", language = "hash-comment" }},\n')
        self.assertIn(PTODO_LEAF, leaf_globs(scope_record(self.clone.py(STAGED_SCOPE, base_env()))))

    def test_a_root_added_to_the_file_selects_the_pdiag_ratchet(self):
        """The edit is committed before the branch starts: a changed scope file selects the ratchets itself."""
        self.assertNotIn(PDIAG_LEAF, leaf_globs(scope_record(self.branch_outcome("tools/x/src/a.rs"))))
        self.clone.reset()
        roots = 'roots = ["crates/*/src/", "gui/src-tauri/src/"]'
        self.rewrite(roots, 'roots = ["crates/*/src/", "gui/src-tauri/src/", "tools/*/src/"]')
        self.clone.git("commit", "-q", "-a", "-m", "scope-file probe: a root")
        self.assertIn(PDIAG_LEAF, leaf_globs(scope_record(self.branch_outcome("tools/x/src/a.rs"))))

    def test_each_scope_and_each_ledger_or_census_file_selects_its_ratchet(self):
        for leaf, _, tables, files in self.ratchets():
            for path in (*(table["examples_inside"][0] for table in tables), *files):
                with self.subTest(leaf=leaf, path=path):
                    self.assertIn(leaf, self.clone.branch_leaves([path]))

    def test_no_path_outside_a_ratchets_scopes_selects_it(self):
        """A path one table refuses may be in another of the ratchet's scopes or be its own file: that one is left out.

        The scopes and files are asked one by one. AuditScopes' pdiag_input,
        pdoccover_input and pdrop_input combine them for selection, so they are
        under test here and do not choose their own probes.
        """
        for leaf, path_scopes, tables, files in self.ratchets():
            outside = [
                path
                for table in tables
                for path in table["examples_outside"]
                if path not in files and not any(scope.contains(path) for scope in path_scopes)
            ]
            with self.subTest(leaf=leaf):
                self.assertTrue(outside)
                self.assertNotIn(leaf, self.clone.branch_leaves(outside), f"one of {outside} selected it")

    def test_no_neighbour_of_a_ledger_or_census_file_selects_a_ratchet(self):
        neighbours = [f"{path}.orig" for *_, files in self.ratchets() for path in files]
        leaves = self.clone.branch_leaves(neighbours)
        self.assertFalse(set(BRANCH_RATCHETS) & set(leaves), f"one of {neighbours} selected a ratchet: {leaves}")

    def test_every_declared_extension_selects_the_ptodo_gate_in_either_case(self):
        extensions = [row["extension"] for row in self.declared["ptodo"]["swept_extensions"]]
        swept = [f"docs/probe{ext}" for lower in extensions for ext in (lower, lower.upper())]
        unswept = "docs/probe.md"
        for path, outcome in self.clone.read_each_staged_alone([*swept, unswept], STAGED_SCOPE).items():
            with self.subTest(path=path):
                self.assertEqual(PTODO_LEAF in leaf_globs(scope_record(outcome)), path != unswept)

    def test_a_missing_file_selects_the_ptodo_gate_for_any_path_with_one_warning(self):
        self.scope_file.unlink()
        outcome = self.staged_outcome("docs/readme.md")
        self.assertIn(PTODO_LEAF, leaf_globs(scope_record(outcome)))
        self.assert_one_scope_file_warning(outcome)

    def test_an_invalid_file_selects_every_branch_ratchet_for_any_path_with_one_warning(self):
        self.scope_file.write_text("[ptodo]\nswept_extensions = []\n", encoding="utf-8")
        self.clone.git("commit", "-q", "-a", "-m", "scope-file probe: invalid")
        outcome = self.branch_outcome("docs/x.md")
        self.assertLessEqual(set(BRANCH_RATCHETS), set(leaf_globs(scope_record(outcome))))
        self.assert_one_scope_file_warning(outcome)

    def test_the_committed_file_warns_of_nothing(self):
        for outcome in (self.staged_outcome("docs/readme.md"), self.branch_outcome("docs/x.md")):
            self.assertNotIn(SCOPE_FILE, outcome.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
