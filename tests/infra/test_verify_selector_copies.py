#!/usr/bin/env python3
"""
test_verify_selector_copies.py — scripts/reify_verify/selection.py's copies of
reify-audit's ptodo, pdiag, pdoccover and pdrop predicates select what the
Rust source reads (S18 β, task 9097; pdrop, task 13055; PRD
docs/prds/v0_6/verify-structured-plan-and-role-table.md §2.3, §8, D13).

Every selector check drives a public seam as a subprocess, `python3 -I -B
scripts/verify.py ... --print-scope`, in B1's shared clone; this module never
imports reify_verify. The corpora are derived from the Rust source by
tests/infra/reify_audit_inputs.py, whose corpus reader
TestPolarityCorpusReader checks over synthetic test modules, with no clone. A reify-audit predicate edit selects this
member alone, not the narrowing and selection parity suite.

The shared clone and the hermetic env live in
tests/infra/scope_record_harness.py.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_selector_copies.sh.
"""

import sys
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
import reify_audit_inputs  # noqa: E402
from scope_record_harness import (  # noqa: E402
    STAGED_SCOPE,
    InClone,
    base_env,
    discard_clone,
    leaf_globs,
    scope_record,
)

PTODO_LEAF = "tests/infra/test_reify_audit_ptodo.sh"
PDIAG_LEAF = "tests/infra/test_reify_audit_pdiag.sh"
PDOCCOVER_LEAF = "tests/infra/test_reify_audit_pdoccover.sh"
PDROP_LEAF = "tests/infra/test_reify_audit_pdrop.sh"


def tearDownModule():
    discard_clone()


def unnested_batches(paths):
    """`paths` split, in order, into batches in which no path is an ancestor directory of another,
    so each batch can be written to one tree (a corpus may name `a/src` as a file and `a/src/b.rs`)."""
    batches: list[list[str]] = []
    for path in paths:
        home = next(
            (
                batch
                for batch in batches
                if not any(other.startswith(f"{path}/") or path.startswith(f"{other}/") for other in batch)
            ),
            None,
        )
        if home is None:
            batches.append([path])
        else:
            home.append(path)
    return batches


class TestPolarityCorpusReader(unittest.TestCase):
    """reify_audit_inputs's corpus reader, over synthetic test modules: what it records, and that
    its read count falls short of the call count when it cannot attach an assert to a path list."""

    @staticmethod
    def read(text):
        return reify_audit_inputs._polarity_corpus(text.splitlines(), "pred")

    def test_a_one_line_array_closes_on_its_own_line(self):
        corpus = self.read(
            "mod tests {\n"
            "    fn one_line() {\n"
            '        for path in ["a.py", "b.toml"] {\n'
            "            other(path);\n"
            "        }\n"
            '        assert!(pred("lit"), "{path} is");\n'
            "    }\n"
            "    fn several_lines() {\n"
            "        for path in [\n"
            '            "x",\n'
            "        ] {\n"
            '            assert!(!pred(path), "{path} is not");\n'
            "        }\n"
            "    }\n"
            "}\n"
        )
        self.assertEqual((corpus.accepted, corpus.refused), (("lit",), ("x",)), corpus)
        self.assertEqual((corpus.read_calls, corpus.test_calls), (2, 2), corpus)

    def test_an_assert_inside_an_unclosed_array_is_not_counted_read(self):
        corpus = self.read(
            "mod tests {\n"
            "    fn unclosed() {\n"
            "        for path in [\n"
            '            "a",\n'
            "        ]\n"
            "        .into_iter() {\n"
            "            assert!(pred(path));\n"
            "        }\n"
            "    }\n"
            "}\n"
        )
        self.assertEqual((corpus.read_calls, corpus.test_calls), (0, 1), corpus)


class TestSelectorCopiesMatchReifyAudit(InClone):
    """selection.py's copies of reify-audit's predicates select what the Rust source reads.

    The corpora are derived as test_verify_scope.sh's PT-DRIFT and
    test_verify_scope_branch.sh's PDIAG-DRIFT and PDOCCOVER-DRIFT derive them,
    so the copies cannot drift from
    ptodo.rs, pdiag.rs or pdoccover.rs alone. PDROP's corpora (stdlib_census.rs,
    declaration_scope.rs, source_shape.rs, pdrop_baseline.rs) are derived here
    only. Each path that must select a leaf runs alone; the paths that must not
    run together, since any one of them selecting it is the failure.
    """

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.clone.reset()
        cls.extensions = reify_audit_inputs.ptodo_swept_extensions(cls.clone.root)
        cls.pdiag = reify_audit_inputs.pdiag_corpus(cls.clone.root)
        cls.pdoccover = reify_audit_inputs.pdoccover_inputs(cls.clone.root)
        cls.pdrop = reify_audit_inputs.pdrop_inputs(cls.clone.root)
        cls.test_path = reify_audit_inputs.test_path_corpus(cls.clone.root)

    def test_premise_the_corpora_are_not_vacuous(self):
        self.assertTrue(self.extensions, "is_swept_ext yielded no extension")
        self.assertTrue(self.pdiag.excluded_prefixes, self.pdiag)
        self.assertTrue(self.pdoccover.roots, self.pdoccover)
        self.assertEqual(len(self.pdoccover.exact), 2, self.pdoccover)
        self.assertEqual(
            self.pdoccover.oracle_pairs, self.pdoccover.oracle_starts, "an in_oracle_scope root the scrape cannot read"
        )
        for field in ("stdlib_prefix", "stdlib_suffix", "baseline", "self_crate"):
            self.assertTrue(getattr(self.pdrop, field), f"pdrop_inputs found no {field}: {self.pdrop}")
        for predicate, corpus in (
            ("is_swept_path", self.pdiag.swept),
            ("in_scope", self.pdrop.declaration_scope),
            ("is_test_path", self.test_path),
        ):
            with self.subTest(predicate=predicate):
                self.assertTrue(corpus.accepted and corpus.refused, corpus)
                self.assertEqual(corpus.read_calls, corpus.test_calls, f"an {predicate} test the scrape cannot read")

    def test_every_swept_extension_selects_the_ptodo_gate(self):
        paths = [f"docs/pt_probe.{extension}" for extension in self.extensions]
        for path, outcome in self.clone.read_each_staged_alone(paths, STAGED_SCOPE).items():
            with self.subTest(path=path):
                self.assertIn(PTODO_LEAF, leaf_globs(scope_record(outcome)))

    def test_no_unswept_extension_selects_the_ptodo_gate(self):
        """The reverse direction: no other extension of a tracked file selects the PTODO leaf.

        With test_every_swept_extension_selects_the_ptodo_gate this holds the
        copy EQUAL to is_swept_ext over every extension the tree carries.
        """
        tracked = (path for path in self.clone.git("ls-files", "-z").split("\0") if path)
        basenames = (path.rsplit("/", 1)[-1] for path in tracked)
        universe = {name.rsplit(".", 1)[1].lower() for name in basenames if "." in name}
        unswept = sorted(universe - set(self.extensions))
        self.assertIn("md", unswept, f"the unswept-extension corpus is vacuous: {unswept}")
        self.clone.reset()
        probes = [f"docs/pt_probe.{extension}" for extension in unswept]
        for path in probes:
            self.clone.stage(path)
        outcome = self.clone.py(STAGED_SCOPE, base_env())
        self.assertNotIn(
            PTODO_LEAF, leaf_globs(scope_record(outcome)), f"one of {probes} selected the PTODO gate"
        )

    def test_is_swept_path_corpus_selects_the_pdiag_ratchet(self):
        for path in self.pdiag.swept.accepted:
            with self.subTest(swept=path):
                self.assertIn(PDIAG_LEAF, self.clone.branch_leaves([path]))
        refused = [
            *self.pdiag.swept.refused,
            *(f"{prefix}src/pdiag_drift_probe.rs" for prefix in self.pdiag.excluded_prefixes),
        ]
        self.assertNotIn(
            PDIAG_LEAF, self.clone.branch_leaves(refused), f"one of {refused} selected the PDIAG ratchet"
        )

    def test_every_pdoccover_input_selects_the_pdoccover_ratchet(self):
        inputs = [
            *(f"{prefix}pdoccover_drift/probe{suffix}" for _, prefix, suffix in self.pdoccover.roots),
            *(path for _, path in self.pdoccover.exact),
        ]
        for path in inputs:
            with self.subTest(input=path):
                self.assertIn(PDOCCOVER_LEAF, self.clone.branch_leaves([path]))
        refused = [
            *(f"{prefix}pdoccover_drift_probe{suffix}.orig" for _, prefix, suffix in self.pdoccover.roots),
            *(f"{path}.orig" for _, path in self.pdoccover.exact),
        ]
        self.assertNotIn(
            PDOCCOVER_LEAF, self.clone.branch_leaves(refused), f"one of {refused} selected the PDOCCOVER ratchet"
        )

    def test_every_pdrop_input_selects_the_pdrop_ratchet(self):
        inputs = [
            f"{self.pdrop.stdlib_prefix}pdrop_drift/probe{self.pdrop.stdlib_suffix}",
            self.pdrop.baseline,
            *self.pdrop.declaration_scope.accepted,
        ]
        for path in inputs:
            with self.subTest(input=path):
                self.assertIn(PDROP_LEAF, self.clone.branch_leaves([path]))

    def test_no_pdrop_non_input_selects_the_pdrop_ratchet(self):
        refused = [
            *self.pdrop.declaration_scope.refused,
            f"crates/{self.pdrop.self_crate}/src/declaration_scope_drift_probe.rs",
            f"{self.pdrop.stdlib_prefix}pdrop_drift_probe{self.pdrop.stdlib_suffix}.orig",
            f"{self.pdrop.baseline}.orig",
        ]
        for batch in unnested_batches(refused):
            with self.subTest(batch=batch):
                self.assertNotIn(
                    PDROP_LEAF, self.clone.branch_leaves(batch), f"one of {batch} selected the PDROP ratchet"
                )

    def test_is_test_path_corpus_draws_both_ratchets_production_line(self):
        """pdiag.rs::is_swept_path and declaration_scope.rs::in_scope both end in `!is_test_path`.

        No path in is_test_path's accepted corpus selects either ratchet. That
        half pins only the test-path rules a `.rs` path under a
        `crates/<crate>/src/` root can reach: a corpus row that is not `.rs`,
        or that lies outside such a root, fails both copies' own gates before
        the shared test-path line is consulted, so dropping the rule it
        exercises from that line only over-selects, and goes unseen here.
        The narrowing direction, the one that would drop a ratchet, is pinned
        over every `.rs` row of the refused corpus: each, re-homed under a
        directory in_scope's own corpus accepts, selects both. It fired none
        of is_test_path's directory rules, and its basename rules survive the
        move.
        """
        for batch in unnested_batches(self.test_path.accepted):
            with self.subTest(test_paths=batch):
                leaves = self.clone.branch_leaves(batch)
                self.assertNotIn(PDIAG_LEAF, leaves, f"one of {batch} selected the PDIAG ratchet")
                self.assertNotIn(PDROP_LEAF, leaves, f"one of {batch} selected the PDROP ratchet")
        home = self.pdrop.declaration_scope.accepted[0].rsplit("/", 1)[0]
        production = [
            f"{home}/{path.rsplit('/', 1)[-1]}" for path in self.test_path.refused if path.endswith(".rs")
        ]
        self.assertTrue(production, f"is_test_path refuses no .rs path: {self.test_path}")
        for path in production:
            with self.subTest(production=path):
                leaves = self.clone.branch_leaves([path])
                self.assertIn(PDIAG_LEAF, leaves)
                self.assertIn(PDROP_LEAF, leaves)


if __name__ == "__main__":
    unittest.main(verbosity=2)
