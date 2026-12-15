#!/usr/bin/env python3
"""Construct ratchets for the check surface.

PRD docs/prds/v0_6/check-surface-subject-and-measurement-context.md §8; engine in
tests/infra/rust_construct_ratchet.py, whose contract suite is
tests/infra/test_rust_construct_ratchet.py. The discovered member is the wrapper
tests/infra/test_check_surface_ratchets.sh. Later S12 leaves add or lower their
rows in this file. Run this file directly to print each row's measured count.
"""

import re
import sys
import unittest
from pathlib import Path
from typing import NamedTuple

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]

sys.path.insert(0, str(INFRA_DIR))

import rust_construct_ratchet as rcr  # noqa: E402
from rust_construct_ratchet_fixtures import (  # noqa: E402
    TempRoot, appended_sample, cfg_test_module, reverted_edit, rust_fn, write_file)

LSP = "crates/reify-lsp/src/diagnostics.rs"
CHECKER = "crates/reify-constraints/src/lib.rs"
ENGINE_CONSTRAINTS = "crates/reify-eval/src/engine_constraints.rs"
UNMEASURED = "crates/reify-eval/src/unmeasured_attribution.rs"
TOLERANCE_COMBINE = "crates/reify-eval/src/tolerance_combine.rs"
GRAPH = "crates/reify-eval/src/graph.rs"
INVARIANTS = "crates/reify-eval/src/invariants.rs"
GUI_ENGINE = "gui/src-tauri/src/engine.rs"
BOM_REPORT = "crates/reify-eval/src/bom_report.rs"
ENGINE_BUILD = "crates/reify-eval/src/engine_build.rs"

ROWS = (
    # §8 C3: the LSP's rebuilt-message skip-set.
    rcr.Row(row_id="C3",
            construct=re.compile(r"\bviolated_messages\b"),
            view=rcr.View.CODE,
            paths=(LSP,),
            baseline=2, target=2,
            lowered_by="frozen: no S12 leaf lowers it (PRD §8, rulings of 2026-11-26)"),
    # §8 C4: verdict-grammar format strings.
    rcr.Row(row_id="C4",
            construct=re.compile(r'"constraint \{[^"{}]*\} (?:violated|indeterminate)\b'),
            view=rcr.View.STARTS_IN_CODE,
            paths=(CHECKER, ENGINE_CONSTRAINTS, UNMEASURED, LSP),
            baseline=7, target=7,
            lowered_by="frozen: β #9024 cancelled, γ #9025 narrowed "
                       "(PRD §8, rulings of 2026-11-26)"),
    # §8 C5: the achieved table's string-keyed membership test.
    rcr.Row(row_id="C5",
            construct=re.compile(r"\brealization_belongs_to\b"),
            view=rcr.View.CODE,
            paths=(TOLERANCE_COMBINE,),
            baseline=2, target=0, lowered_by="ε2 #9020"),
    # §8 C7: the name-keyed conformance walk beside satisfies_trait_bound.
    rcr.Row(row_id="C7",
            construct=re.compile(r"\bconforms_to_(?:trait|output)\b"),
            view=rcr.View.CODE,
            paths=(BOM_REPORT, ENGINE_BUILD, TOLERANCE_COMBINE, GUI_ENGINE),
            baseline=0, target=0, lowered_by="μ #9018"),
    # §8 C8: guard-value Bool(true|false) match arms.
    rcr.Row(row_id="C8",
            construct=re.compile(r"\bBool\((?:true|false)\)\)?\s*=>"),
            view=rcr.View.CODE,
            paths=(ENGINE_CONSTRAINTS, GRAPH, INVARIANTS),
            baseline=6, target=0, lowered_by="κ #9029"),
    # §8 C9: inline trait_registry / template_by_name inserts.
    rcr.Row(row_id="C9",
            construct=re.compile(r"\b(?:trait_registry|template_by_name)\.insert\("),
            view=rcr.View.CODE,
            paths=(ENGINE_CONSTRAINTS,),
            baseline=0, target=0, lowered_by="#5524 step 6 (7d3fff1eec), before α"),
    # §8 C11: the GUI's free-string diagnostic codes.
    rcr.Row(row_id="C11",
            construct=re.compile(r'"(?:unresolved-source|hot-reload-error)"'),
            view=rcr.View.STARTS_IN_CODE,
            paths=(GUI_ENGINE,),
            baseline=3, target=0, lowered_by="δ #9028"),
    # §8 C13: "DFMSeverity" recognition.
    rcr.Row(row_id="C13",
            construct=re.compile(r'"DFMSeverity"'),
            view=rcr.View.STARTS_IN_CODE,
            paths=(ENGINE_CONSTRAINTS,),
            baseline=2, target=1, lowered_by="θ #9027"),
)

LSP_TESTS = "crates/reify-lsp/src/diagnostics/tests.rs"
TOLERANCE_COMBINE_TESTS = (
    "crates/reify-eval/src/tolerance_combine/compute_representation_bounds_tests.rs")
ENGINE_CONSTRAINTS_TESTS = "crates/reify-eval/src/engine_constraints/thickness_pair_tests.rs"
GUI_ENGINE_TESTS = "gui/src-tauri/src/tests/engine_tests.rs"
STDLIB_DFM = "crates/reify-stdlib/src/dfm.rs"

FIXTURE_LINES = {
    "C3": "    let violated_messages: HashSet<String> = HashSet::new();",
    "C4": '    let m = format!("constraint {} violated", id);',
    "C5": "    if realization_belongs_to(k, name) {}",
    "C7": '    if conforms_to_trait(bounds, defs, "Buy") {}',
    "C8": "    match g { Some(Value::Bool(true)) => {} _ => {} }",
    "C9": "    trait_registry.insert(t.name.clone(), t);",
    "C11": '    d.code = Some("hot-reload-error".to_owned());',
    "C13": '    if type_name == "DFMSeverity" {}',
}


def sample_file(row):
    return row.paths[0]


def write_clean_twin(root):
    """Every row's scope, holding exactly `baseline` samples per row."""
    for rel in dict.fromkeys(rel for row in ROWS for rel in row.paths):
        write_file(root, rel, rust_fn())
    for row in ROWS:
        if row.baseline:
            samples = [FIXTURE_LINES[row.row_id]] * row.baseline
            write_file(root, sample_file(row), rust_fn(*samples), mode="a")


def rows_by_id():
    return {row.row_id: row for row in ROWS}


class Case(NamedTuple):
    text: str
    rel: str | None = None


NOT_COUNTED = {
    "C3": (
        Case(rust_fn("    // violated_messages.contains(&diag.message)")),
        Case(rust_fn("    /// violated_messages is the skip-set")),
        Case(rust_fn('    let s = "violated_messages";')),
        Case(rust_fn("    let my_violated_messages = 0;")),
        Case(rust_fn("    let violated_messages_count = 0;")),
        Case(cfg_test_module("let violated_messages = 0;")),
        Case(rust_fn("    let violated_messages = 0;"), rel=LSP_TESTS),
    ),
    "C4": (
        Case(rust_fn('    // format!("constraint {} violated", id)')),
        Case(rust_fn('    /// e.g. "constraint {id} indeterminate: {reason}"')),
        Case(rust_fn('    f(); /* "constraint {} violated" */')),
        Case(rust_fn(r'    let q = "code \"constraint {} violated\"";')),
        Case(rust_fn('    let doc = r#"see', '    "constraint {} violated" here"#;')),
        Case(rust_fn('    let m = format!("constraint {} evaluated to non-boolean value", id);')),
        Case(rust_fn('    let m = format!("constraint violated: {}", label);')),
        Case(rust_fn('    let m = format!("Conforms INDETERMINATE: {reason}");')),
        Case(rust_fn('    let m = format!("constraint {} indeterminately", id);')),
        Case(cfg_test_module('let m = format!("constraint {} violated", id);')),
        Case(rust_fn('    let m = format!("constraint {} violated", id);'), rel=LSP_TESTS),
    ),
    "C5": (
        Case(rust_fn("    // realization_belongs_to(k, name)")),
        Case(rust_fn("    /// realization_belongs_to keys the achieved table")),
        Case(rust_fn('    let s = "realization_belongs_to";')),
        Case(rust_fn("    if realization_belongs_to_all(k) {}")),
        Case(rust_fn("    if my_realization_belongs_to(k) {}")),
        Case(cfg_test_module("assert!(realization_belongs_to(k, name));")),
        Case(rust_fn("    if realization_belongs_to(k, name) {}"), rel=TOLERANCE_COMBINE_TESTS),
    ),
    "C7": (
        Case(rust_fn('    // conforms_to_trait(bounds, defs, "Buy")')),
        Case(rust_fn("    /// conforms_to_output gates the export driver")),
        Case(rust_fn('    let s = "conforms_to_trait";')),
        Case(rust_fn('    if my_conforms_to_trait(bounds, defs, "Buy") {}')),
        Case(rust_fn("    if conforms_to_traits(bounds, defs) {}")),
        Case(cfg_test_module('assert!(conforms_to_trait(bounds, defs, "Buy"));')),
        Case(rust_fn('    if conforms_to_trait(bounds, defs, "Buy") {}'), rel=GUI_ENGINE_TESTS),
    ),
    "C8": (
        Case(rust_fn("    // Some(Value::Bool(true)) => {}")),
        Case(rust_fn("    /// Value::Bool(false) => skip")),
        Case(rust_fn('    let s = "Bool(true) =>";')),
        Case(rust_fn("    let e = CompiledExpr::literal(Value::Bool(true), Type::Bool);")),
        Case(rust_fn("    let pair = (Value::Bool(false), state);")),
        Case(rust_fn("    match g { MyBool(true) => {} _ => {} }")),
        Case(cfg_test_module("match g { Value::Bool(true) => {} _ => {} }")),
        Case(rust_fn("    match g { Value::Bool(true) => {} _ => {} }"),
             rel=ENGINE_CONSTRAINTS_TESTS),
    ),
    "C9": (
        Case(rust_fn("    // trait_registry.insert(t.name.clone(), t);")),
        Case(rust_fn("    /// template_by_name.insert(name, t)")),
        Case(rust_fn('    let s = "trait_registry.insert(";')),
        Case(rust_fn("    trait_registry_insert(t);")),
        Case(rust_fn("    my_trait_registry.insert(t);")),
        Case(rust_fn("    old_template_by_name.insert(n, t);")),
        Case(rust_fn("    registry.insert(k, v);")),
        Case(cfg_test_module("template_by_name.insert(n, t);")),
        Case(rust_fn("    trait_registry.insert(t.name.clone(), t);"),
             rel=ENGINE_CONSTRAINTS_TESTS),
    ),
    "C11": (
        Case(rust_fn('    // d.code = Some("hot-reload-error".to_owned());')),
        Case(rust_fn('    /// "unresolved-source" marks a dangling source')),
        Case(rust_fn('    f(); /* "hot-reload-error" */')),
        Case(rust_fn(r'    let q = "code \"hot-reload-error\"";')),
        Case(rust_fn('    let doc = r#"see', '    "unresolved-source" here"#;')),
        Case(rust_fn('    let c = "hot-reload-errors";')),
        Case(cfg_test_module('assert_eq!(code, "hot-reload-error");')),
        Case(rust_fn('    d.code = Some("unresolved-source".to_owned());'), rel=GUI_ENGINE_TESTS),
    ),
    "C13": (
        Case(rust_fn('    // if type_name == "DFMSeverity" {}')),
        Case(rust_fn('    /// "DFMSeverity" names the severity enum')),
        Case(rust_fn('    f(); /* "DFMSeverity" */')),
        Case(rust_fn(r'    let q = "type \"DFMSeverity\"";')),
        Case(rust_fn('    let doc = r#"see', '    "DFMSeverity" here"#;')),
        Case(rust_fn('    if type_name == "DFMSeverityBridge" {}')),
        Case(cfg_test_module('assert_eq!(type_name, "DFMSeverity");')),
        Case(rust_fn('    if type_name == "DFMSeverity" {}'), rel=ENGINE_CONSTRAINTS_TESTS),
        Case(rust_fn('    if type_name == "DFMSeverity" {}'), rel=STDLIB_DFM),
    ),
}

COUNTED = {
    "C3": (2, Case(rust_fn(
        "    violated_messages.contains(m) || violated_messages.is_empty();"))),
    "C4": (2, Case(rust_fn(
        '    f(format!("constraint {} violated", a), '
        'format!("constraint {l} indeterminate: {r}"));'))),
    "C5": (2, Case(rust_fn(
        "    realization_belongs_to(a, x) && realization_belongs_to(b, y);"))),
    "C7": (2, Case(rust_fn(
        '    conforms_to_trait(a, d, "Buy") || conforms_to_output(b, d);'))),
    "C8": (2, Case(rust_fn(
        "    match g { Value::Bool(true) => {} Value::Bool(false) => {} _ => {} }"))),
    "C9": (2, Case(rust_fn(
        "    trait_registry.insert(a, x); self.template_by_name.insert(b, y);"))),
    "C11": (2, Case(rust_fn(
        '    let codes = ("unresolved-source", "hot-reload-error");'))),
    "C13": (2, Case(rust_fn(
        '    if a == "DFMSeverity" || b == "DFMSeverity" {}'))),
}


class EveryRowHasAFlagClearFixture(unittest.TestCase):

    def test_fixture_ids_match_row_ids(self):
        row_ids = sorted(row.row_id for row in ROWS)
        self.assertEqual(row_ids, sorted(FIXTURE_LINES))
        self.assertEqual(row_ids, sorted(NOT_COUNTED))
        self.assertEqual(row_ids, sorted(COUNTED))


class RowsNameExplicitFiles(unittest.TestCase):

    def test_every_path_is_one_rust_file(self):
        for row in ROWS:
            for path in row.paths:
                with self.subTest(row.row_id, path=path):
                    self.assertTrue(path.endswith(".rs"), path)
                    self.assertFalse(set(path) & set("*?[{"), path)


class RowsFlagAndClear(TempRoot):

    def setUp(self):
        super().setUp()
        write_clean_twin(self.root)

    def test_clean_twin_at_baseline_is_green(self):
        for result in rcr.evaluate(ROWS, self.root):
            with self.subTest(result.row.row_id):
                self.assertEqual(result.count, result.row.baseline)
                self.assertIsNone(result.violation, result.violation)

    def test_one_more_in_any_scope_file_reds(self):
        for row in ROWS:
            for path in row.paths:
                with self.subTest(row.row_id, path=path):
                    with appended_sample(self.root, path, FIXTURE_LINES[row.row_id]) as location:
                        result = self.evaluate_one(row)
                    self.assertEqual(result.count, row.baseline + 1)
                    self.assertIsNotNone(result.violation)
                    self.assertIn(row.row_id, result.violation)
                    self.assertIn(location, result.violation)


class RowExclusions(TempRoot):

    def setUp(self):
        super().setUp()
        write_clean_twin(self.root)

    def evaluate_case(self, row, case):
        with reverted_edit(self.root, case.rel or sample_file(row), case.text):
            return self.evaluate_one(row)

    def test_excluded_spellings_do_not_count(self):
        rows = rows_by_id()
        for row_id, cases in NOT_COUNTED.items():
            for case in cases:
                with self.subTest(row_id, text=case.text, rel=case.rel):
                    result = self.evaluate_case(rows[row_id], case)
                    self.assertEqual(result.count, rows[row_id].baseline)
                    self.assertIsNone(result.violation, result.violation)

    def test_counted_spellings_count_every_occurrence(self):
        rows = rows_by_id()
        for row_id, (added, case) in COUNTED.items():
            with self.subTest(row_id, text=case.text):
                result = self.evaluate_case(rows[row_id], case)
                self.assertEqual(result.count, rows[row_id].baseline + added)


class LiveTree(unittest.TestCase):

    def test_every_row_sits_exactly_at_its_baseline(self):
        for result in rcr.evaluate(ROWS, REPO_ROOT):
            print(result.summary)
            with self.subTest(result.row.row_id):
                self.assertIsNone(result.violation, result.violation)


if __name__ == "__main__":
    unittest.main()
