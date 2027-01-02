#!/usr/bin/env python3
"""
test_verify_unit_documents.py — reify_verify.unitdocuments in process: what the
report of a test-unit cache session counts (task 12930, skip-unchanged-tests β3;
PRD docs/prds/v0_6/skip-unchanged-tests.md; the document is dark-factory's,
plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4).

Every report here is built by units_client_stand_in.session_report, in the shape
dark-factory's client writes. What verify does with the counts is
test_verify_test_units.py's; the answers of begin and open, the other documents
the module loads, are checked there too, through the calls that read them.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_unit_documents.sh.
"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from units_client_stand_in import session_report  # noqa: E402

from reify_verify.programs import PassName  # noqa: E402
from reify_verify.unitdocuments import SessionCounts, UnitClass, UnitCounts, read_session_counts  # noqa: E402

RUST, INFRA = UnitClass.RUST, UnitClass.INFRA
# Two passes, and each of the three decisions.
DECIDED = {
    "alpha@debug$a": "replay",
    "alpha@debug$b": "replay",
    "alpha::bin/tool@debug$a": "would_replay",
    "alpha@debug+gui$a": "would_replay",
    "beta@debug+gui$a": "run",
    "beta@debug+gui$m::b": "run",
}
ONE = {"alpha@debug$a": "run"}


class SessionCountsCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="verify-unit-documents-")
        self.addCleanup(scratch.cleanup)
        self.report = Path(scratch.name) / "report.json"

    def counts(self, document: dict | list | str) -> SessionCounts:
        """What the reader makes of a report holding `document`, a str as it is."""
        text = document if isinstance(document, str) else json.dumps(document)
        self.report.write_text(text, encoding="utf-8")
        return read_session_counts(self.report)


class TestCounts(SessionCountsCase):
    """What ran, what was replayed and what would have been, by class and by pass."""

    def test_each_pass_has_its_own_counts_and_the_class_their_sum(self):
        counts = self.counts(session_report(DECIDED))
        self.assertEqual(counts.by_pass[PassName.DEBUG], UnitCounts(RUST, replayed=2, would_replay=1))
        self.assertEqual(counts.by_pass[PassName.DEBUG_GUI], UnitCounts(RUST, would_replay=1, ran=2))
        self.assertEqual(counts.by_class, (UnitCounts(RUST, replayed=2, would_replay=2, ran=2),))
        self.assertEqual(counts.left_out, {})

    def test_a_class_of_no_pass_counts_under_its_class_alone(self):
        counts = self.counts(session_report({"test_a.sh": "run", "test_b.sh": "replay"}, unit_class="infra"))
        self.assertEqual(counts.by_class, (UnitCounts(INFRA, replayed=1, ran=1),))
        self.assertEqual(counts.by_pass, dict.fromkeys(PassName, UnitCounts(RUST)))

    def test_the_classes_come_in_one_order_whatever_the_reports(self):
        infra, rust = session_report({"test_a.sh": "run"}, unit_class="infra"), session_report(ONE)
        both = {**infra, "units": [*infra["units"], *rust["units"]]}
        self.assertEqual([each.unit_class for each in self.counts(both).by_class], [RUST, INFRA])

    def test_a_report_of_no_unit_names_no_class(self):
        counts = self.counts(session_report({}))
        self.assertEqual((counts.by_class, counts.left_out), ((), {}))
        self.assertEqual(counts.by_pass[PassName.RELEASE], UnitCounts(RUST))

    def test_what_the_reader_does_not_use_may_change(self):
        """dark-factory's leaf E1 replaced the fields of `divergences` under the same schema."""
        document = session_report(DECIDED)
        expected = self.counts(document)
        document |= {"divergences": [{"of": "a shape of its own"}], "a later key": 1}
        for unit in document["units"]:
            unit["a later key"] = 1
            del unit["cites"]
        self.assertEqual(self.counts(document), expected)


class TestInfraScripts(SessionCountsCase):
    """The counts of the infra scripts one step starts, picked from the session's by a pattern of their ids."""

    SCRIPTS = {
        "tests/infra/test_a.sh": "replay", "tests/infra/test_ab.sh": "would_replay", "tests/infra/test_b.sh": "run",
        "tests/sync_comments_test.sh": "run",
    }

    def test_a_pattern_counts_the_scripts_it_matches(self):
        document = session_report(DECIDED)
        document["units"] += session_report(self.SCRIPTS, unit_class="infra")["units"]
        counts = self.counts(document)
        for pattern, expected in (
            ("tests/infra/test_*.sh", UnitCounts(INFRA, replayed=1, would_replay=1, ran=1)),
            ("tests/infra/test_a*.sh", UnitCounts(INFRA, replayed=1, would_replay=1)),
            ("tests/sync_comments_test.sh", UnitCounts(INFRA, ran=1)),
            ("tests/infra/test_c*.sh", UnitCounts(INFRA)),
        ):
            with self.subTest(pattern):
                self.assertEqual(counts.of_infra(pattern), expected)

    def test_a_test_of_another_class_is_never_counted(self):
        self.assertEqual(self.counts(session_report(DECIDED)).of_infra("*"), UnitCounts(INFRA))

    def test_the_decisions_cannot_be_written(self):
        counts = self.counts(session_report(self.SCRIPTS, unit_class="infra"))
        self.assertEqual(dict(counts.infra), self.SCRIPTS)
        with self.assertRaises(TypeError):
            counts.infra["tests/infra/test_a.sh"] = "run"


class TestProgramsLeftOut(SessionCountsCase):
    """A program left out is a replay of every test it holds, though no runner reported one."""

    LEFT = {"beta@debug": ["a", "m::b"]}

    def test_its_tests_are_replays_that_no_runner_reported(self):
        counts = self.counts(session_report(ONE, self.LEFT))
        expected = UnitCounts(RUST, replayed=2, ran=1, programs_left_out=1, tests_left_out=2)
        self.assertEqual((counts.by_pass[PassName.DEBUG], counts.by_class), (expected, (expected,)))
        self.assertEqual(counts.left_out, {"beta@debug": frozenset({"a", "m::b"})})
        self.assertEqual(counts.by_pass[PassName.RELEASE], UnitCounts(RUST))

    def test_its_tests_listed_as_units_too_count_once(self):
        """The shape dark-factory's leaf G may give."""
        listed = {**ONE, "beta@debug$a": "replay", "beta@debug$m::b": "replay"}
        self.assertEqual(self.counts(session_report(listed, self.LEFT)), self.counts(session_report(ONE, self.LEFT)))

    def test_a_program_of_no_test_is_a_program(self):
        counts = self.counts(session_report({}, {"beta@debug": []}))
        self.assertEqual(counts.by_class, (UnitCounts(RUST, programs_left_out=1),))
        self.assertEqual(counts.left_out, {"beta@debug": frozenset()})


class TestRefusals(SessionCountsCase):
    """A report that cannot be counted is a ValueError naming what is wrong with it; a missing one an OSError."""

    def assert_refused(self, label: str, document: dict | list | str, part: str) -> None:
        with self.subTest(label):
            with self.assertRaises(ValueError) as refused:
                self.counts(document)
            self.assertIn(part, str(refused.exception))

    def test_a_document_that_is_no_complete_report(self):
        whole = session_report(ONE)
        self.assert_refused("no JSON", '{"schema": ', "JSON")
        self.assert_refused("no object", [], "object")
        self.assert_refused("another schema", {**whole, "schema": "df.verify-report/2"}, "df.verify-report/2")
        self.assert_refused("incomplete", session_report(ONE, complete=False), "complete")
        self.assert_refused(
            "no word on that", {key: value for key, value in whole.items() if key != "complete"}, "complete"
        )

    def test_units_it_cannot_count(self):
        whole = session_report(ONE)
        (unit,) = whole["units"]
        for label, units, part in (
            ("no list", {"alpha@debug$a": "run"}, "units"),
            ("no object", ["alpha@debug$a"], "units"),
            ("no id", [{key: value for key, value in unit.items() if key != "test_unit"}], "test_unit"),
            ("an id that is no text", [{**unit, "test_unit": 7}], "test_unit"),
            ("an unknown decision", [{**unit, "decision": "skip"}], "decision"),
            ("a decision that is no text", [{**unit, "decision": ["run"]}], "decision"),
            ("an unknown class", [{**unit, "class": "docs"}], "class"),
            ("a Rust unit of no test", [{**unit, "test_unit": "alpha@debug"}], "alpha@debug"),
            ("a Rust unit of no pass", [{**unit, "test_unit": "alpha$a"}], "'alpha'"),
            ("a Rust unit of an unknown pass", [{**unit, "test_unit": "alpha@bench$a"}], "alpha@bench"),
            ("one unit twice", [unit, {**unit, "decision": "replay"}], "alpha@debug$a"),
        ):
            self.assert_refused(label, {**whole, "units": units}, part)

    def test_programs_left_out_it_cannot_count(self):
        whole = session_report(ONE)
        for label, left_out, part in (
            ("no list", {"beta@debug": ["a"]}, "left_out"),
            ("no tests", [{"program": "beta@debug"}], "left_out"),
            ("tests that are no names", [{"program": "beta@debug", "tests": [1]}], "left_out"),
            ("a program of an unknown pass", [{"program": "beta@bench", "tests": ["a"]}], "beta@bench"),
            ("a program whose test ran", [{"program": "alpha@debug", "tests": ["a"]}], "alpha@debug$a"),
        ):
            self.assert_refused(label, {**whole, "left_out": left_out}, part)

    def test_no_report(self):
        with self.assertRaises(OSError):
            read_session_counts(self.report)


if __name__ == "__main__":
    unittest.main()
