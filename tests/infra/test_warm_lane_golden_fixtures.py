#!/usr/bin/env python3
"""
test_warm_lane_golden_fixtures.py — stdlib unittest for the golden-derived
fixture builder tests/infra/warm_lane_golden_fixtures.py (task 8709).

The builder substitutes only field values into dark-factory's vendored golden
records (tests/infra/fixtures/warm_lane_golden/). Its refusals are what turn a
dark-factory field rename red when a fixture is built, instead of masking it
under the old key name. This suite drives every refusal against temp goldens
derived from the vendored ones: each exits 1 with empty stdout and a stderr
line naming the golden, the offending key or value, and PROVENANCE.md. A usage
error exits 2. Positive controls show the unmutated goldens build, and that
the builder never adds or drops a key.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_warm_lane_golden_fixtures.sh.
"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
BUILDER = INFRA_DIR / "warm_lane_golden_fixtures.py"
GOLDEN_DIR = INFRA_DIR / "fixtures" / "warm_lane_golden"
PROVENANCE = "tests/infra/fixtures/warm_lane_golden/PROVENANCE.md"

GOLDEN_PLAN = GOLDEN_DIR / "plan.json"
GOLDEN_ASSIGNED = GOLDEN_DIR / "lane-state.json"
GOLDEN_RELEASED = GOLDEN_DIR / "lane-state-released.json"
GOLDEN_STATES = GOLDEN_DIR / "lane-states.json"

EXIT_FIXTURE = 1
EXIT_USAGE = 2

# A SPEC list that names both plan arrays, so every template is used.
PLAN_SPECS = ["prereq:pre-1:done:", "step:step-1:done:abc123", "step:step-2:pending:"]


def load(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def build(*args):
    """Run the builder as the suite does (`python3 -I`); return the CompletedProcess."""
    return subprocess.run(
        [sys.executable, "-I", str(BUILDER), *map(str, args)],
        capture_output=True,
        text=True,
        check=False,
    )


class _TempGoldens(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="warm-lane-golden-fixtures-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)

    def write_golden(self, name, doc):
        """Write DOC as a temp golden named NAME and return its path."""
        path = self.tmp / name
        path.write_text(json.dumps(doc, indent=2), encoding="utf-8")
        return path

    def write_raw(self, name, text):
        path = self.tmp / name
        path.write_text(text, encoding="utf-8")
        return path

    def assert_refused(self, proc, golden, *needles):
        """The builder refused: exit 1, nothing on stdout, and one stderr line
        naming GOLDEN, every NEEDLE and PROVENANCE.md."""
        self.assertEqual(proc.returncode, EXIT_FIXTURE, proc.stderr)
        self.assertEqual(proc.stdout, "")
        lines = proc.stderr.splitlines()
        self.assertEqual(len(lines), 1, proc.stderr)
        self.assertIn(str(golden), lines[0])
        for needle in needles:
            self.assertIn(needle, lines[0])
        self.assertIn(PROVENANCE, lines[0])

    def assert_usage(self, proc):
        self.assertEqual(proc.returncode, EXIT_USAGE, proc.stderr)
        self.assertEqual(proc.stdout, "")
        self.assertTrue(proc.stderr.startswith("usage: "), proc.stderr)


class PlanRefusals(_TempGoldens):
    def mutated_plan(self, mutate):
        doc = load(GOLDEN_PLAN)
        mutate(doc)
        return self.write_golden("plan.json", doc)

    def test_a_renamed_commit_in_the_first_step_is_refused(self):
        def rename(doc):
            doc["steps"][0]["sha"] = doc["steps"][0].pop("commit")

        golden = self.mutated_plan(rename)
        self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                            golden, "'steps'", "'commit'")

    def test_a_renamed_commit_in_the_first_prerequisite_is_refused(self):
        def rename(doc):
            doc["prerequisites"][0]["sha"] = doc["prerequisites"][0].pop("commit")

        golden = self.mutated_plan(rename)
        self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                            golden, "'prerequisites'", "'commit'")

    def test_each_substituted_entry_key_is_required(self):
        for field in ("id", "status", "commit"):
            with self.subTest(field=field):
                golden = self.mutated_plan(lambda doc: doc["steps"][0].pop(field))
                self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                                    golden, "'steps'", repr(field))

    def test_a_missing_top_level_key_is_refused(self):
        for key in ("task_id", "prerequisites", "steps"):
            with self.subTest(key=key):
                golden = self.mutated_plan(lambda doc: doc.pop(key))
                self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                                    golden, repr(key))

    def test_an_empty_template_array_is_refused(self):
        for key in ("prerequisites", "steps"):
            with self.subTest(key=key):
                golden = self.mutated_plan(lambda doc: doc.__setitem__(key, []))
                self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                                    golden, repr(key), "non-empty list")

    def test_a_template_array_that_is_not_a_list_is_refused(self):
        golden = self.mutated_plan(lambda doc: doc.__setitem__("steps", {"id": "step-1"}))
        self.assert_refused(build("plan", golden, "indented", "9001", *PLAN_SPECS),
                            golden, "'steps'", "non-empty list")

    def test_a_top_level_that_is_not_an_object_is_refused(self):
        golden = self.write_golden("plan.json", [load(GOLDEN_PLAN)])
        self.assert_refused(build("plan", golden, "indented", "9001"), golden, "not an object")

    def test_an_unknown_shape_is_refused(self):
        self.assert_refused(build("plan", GOLDEN_PLAN, "bogus", "9001", *PLAN_SPECS),
                            GOLDEN_PLAN, "'bogus'")

    def test_a_malformed_spec_is_refused(self):
        cases = {
            "three-part": "step:step-1:done",
            "unknown-array": "nope:step-1:done:abc123",
            "empty-id": "step::done:abc123",
            "empty-status": "step:step-1::abc123",
        }
        for name, spec in cases.items():
            with self.subTest(case=name):
                self.assert_refused(build("plan", GOLDEN_PLAN, "indented", "9001", spec),
                                    GOLDEN_PLAN, "malformed SPEC", repr(spec))


class LaneStateRefusals(_TempGoldens):
    def test_each_substituted_key_is_required(self):
        for source in (GOLDEN_ASSIGNED, GOLDEN_RELEASED):
            for field in ("state", "task_id", "branch"):
                with self.subTest(golden=source.name, field=field):
                    doc = load(source)
                    doc["renamed_" + field] = doc.pop(field)
                    golden = self.write_golden(source.name, doc)
                    self.assert_refused(build("lane-state", golden, "indented", "assigned", "7001"),
                                        golden, repr(field))

    def test_a_top_level_that_is_not_an_object_is_refused(self):
        golden = self.write_golden("lane-state.json", [load(GOLDEN_ASSIGNED)])
        self.assert_refused(build("lane-state", golden, "indented", "assigned"),
                            golden, "not an object")

    def test_an_empty_state_value_is_refused(self):
        self.assert_refused(build("lane-state", GOLDEN_ASSIGNED, "indented", ""),
                            GOLDEN_ASSIGNED, "<state>", "empty")

    def test_a_plan_only_shape_is_refused(self):
        for shape in ("commit-first", "steps-first", "bogus"):
            with self.subTest(shape=shape):
                self.assert_refused(build("lane-state", GOLDEN_ASSIGNED, shape, "assigned"),
                                    GOLDEN_ASSIGNED, repr(shape))


class LaneStatesRefusals(_TempGoldens):
    def states_golden(self, doc):
        return self.write_golden("lane-states.json", doc)

    def test_a_top_level_that_is_not_a_list_is_refused(self):
        for name, doc in {"object": {"states": load(GOLDEN_STATES)}, "string": "seed"}.items():
            with self.subTest(top_level=name):
                golden = self.states_golden(doc)
                self.assert_refused(build("lane-states", golden), golden, "not a list")

    def test_a_value_holding_the_row_delimiter_is_refused(self):
        golden = self.states_golden(load(GOLDEN_STATES) + ["in:use"])
        self.assert_refused(build("lane-states", golden), golden, "'in:use'", "':'")

    def test_a_value_holding_a_control_character_is_refused(self):
        for value in ("in\tuse", "in\nuse", "\x1f"):
            with self.subTest(value=value):
                golden = self.states_golden(load(GOLDEN_STATES) + [value])
                self.assert_refused(build("lane-states", golden), golden, repr(value))

    def test_a_duplicate_value_is_refused(self):
        states = load(GOLDEN_STATES)
        golden = self.states_golden(states + [states[0]])
        self.assert_refused(build("lane-states", golden), golden, repr(states[0]), "twice")

    def test_an_empty_or_non_string_value_is_refused(self):
        for value in ("", None, 7, ["seed"]):
            with self.subTest(value=value):
                golden = self.states_golden(load(GOLDEN_STATES) + [value])
                self.assert_refused(build("lane-states", golden), golden,
                                    repr(value), "non-empty string")


class UnreadableGoldens(_TempGoldens):
    def test_a_missing_golden_is_refused_in_every_mode(self):
        missing = self.tmp / "absent.json"
        for mode, args in {
            "plan": ("plan", missing, "indented", "9001"),
            "lane-state": ("lane-state", missing, "indented", "assigned"),
            "lane-states": ("lane-states", missing),
        }.items():
            with self.subTest(mode=mode):
                self.assert_refused(build(*args), missing, "cannot read the golden")

    def test_a_golden_that_is_not_json_is_refused_in_every_mode(self):
        golden = self.write_raw("corrupt.json", "not json{")
        for mode, args in {
            "plan": ("plan", golden, "indented", "9001"),
            "lane-state": ("lane-state", golden, "indented", "assigned"),
            "lane-states": ("lane-states", golden),
        }.items():
            with self.subTest(mode=mode):
                self.assert_refused(build(*args), golden, "not JSON")


class UsageErrors(_TempGoldens):
    def test_a_usage_error_exits_2(self):
        cases = {
            "no-arguments": (),
            "unknown-mode": ("bogus", GOLDEN_PLAN),
            "plan-without-task-id": ("plan", GOLDEN_PLAN, "indented"),
            "lane-state-without-state": ("lane-state", GOLDEN_ASSIGNED, "indented"),
            "lane-state-with-an-extra-argument": (
                "lane-state", GOLDEN_ASSIGNED, "indented", "assigned", "7001", "task/7001", "extra"),
            "lane-states-without-a-golden": ("lane-states",),
            "lane-states-with-two-goldens": ("lane-states", GOLDEN_STATES, GOLDEN_STATES),
        }
        for name, args in cases.items():
            with self.subTest(case=name):
                self.assert_usage(build(*args))


class PositiveControls(unittest.TestCase):
    """The unmutated goldens build, and the builder substitutes values only."""

    def built(self, *args):
        proc = build(*args)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stderr, "")
        return proc.stdout

    def test_a_derived_plan_keeps_the_golden_key_set_in_every_shape(self):
        golden = load(GOLDEN_PLAN)
        templates = {key: golden[key][0] for key in ("prerequisites", "steps")}
        for shape in ("indented", "compact", "commit-first", "steps-first"):
            with self.subTest(shape=shape):
                doc = json.loads(self.built("plan", GOLDEN_PLAN, shape, "9001", *PLAN_SPECS))
                self.assertEqual(set(doc), set(golden))
                self.assertEqual(doc["task_id"], "9001")
                self.assertEqual(
                    [(e["id"], e["status"], e["commit"]) for e in doc["prerequisites"]],
                    [("pre-1", "done", None)])
                self.assertEqual(
                    [(e["id"], e["status"], e["commit"]) for e in doc["steps"]],
                    [("step-1", "done", "abc123"), ("step-2", "pending", None)])
                for key, template in templates.items():
                    for entry in doc[key]:
                        self.assertEqual(set(entry), set(template))
                        for field, value in template.items():
                            if field not in ("id", "status", "commit"):
                                self.assertEqual(entry[field], value)
                for field, value in golden.items():
                    if field not in ("task_id", "prerequisites", "steps"):
                        self.assertEqual(doc[field], value)

    def test_a_derived_lane_state_keeps_its_golden_key_set(self):
        for source in (GOLDEN_ASSIGNED, GOLDEN_RELEASED):
            golden = load(source)
            for shape in ("indented", "compact"):
                with self.subTest(golden=source.name, shape=shape):
                    doc = json.loads(self.built("lane-state", source, shape, "in_use", "7001", "task/7001"))
                    self.assertEqual(list(doc), list(golden))
                    self.assertEqual((doc["state"], doc["task_id"], doc["branch"]),
                                     ("in_use", "7001", "task/7001"))
                    for field, value in golden.items():
                        if field not in ("state", "task_id", "branch"):
                            self.assertEqual(doc[field], value)

    def test_an_omitted_task_id_and_branch_are_null(self):
        doc = json.loads(self.built("lane-state", GOLDEN_RELEASED, "indented", "seed"))
        self.assertEqual((doc["state"], doc["task_id"], doc["branch"]), ("seed", None, None))

    def test_lane_states_prints_the_golden_values_in_file_order(self):
        self.assertEqual(self.built("lane-states", GOLDEN_STATES).splitlines(), load(GOLDEN_STATES))


if __name__ == "__main__":
    unittest.main()
