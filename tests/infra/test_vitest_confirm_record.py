#!/usr/bin/env python3
"""
test_vitest_confirm_record.py — the gui vitest step's confirm record (task
12227).

In a run that records for --confirm-failed, the gui vitest reporter
(gui/vitest-confirm-failed-reporter.ts) appends one JSON event line per hook,
and after the step scripts/vitest-confirm-record.py reduces that stream, with
the step's exit status, to a tree-pinned record the confirm reads back
(schema: scripts/reify_verify/vitestrecord.py).

The seam pinned here is the recorder as the plan step runs it, a process:
`python3 -I -B scripts/vitest-confirm-record.py --step-rc N --events E
--record R`, with its cwd in a throwaway one-commit git repo whose tree the
record must carry. Covered: a red run, a wall kill with tests and modules in
flight, a kill before vitest wrote anything, a green run over a stale red
record, the last of several runs winning, a module that failed with no failed
test, a kill mid-append, a malformed stream, and in-flight entries of a run
that ended. In process, the confirm's side of the module: which recorded
entries a rerun still fails, the modules it reruns, and the wire id it prints.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_vitest_confirm_record.sh.
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
RECORDER = REPO_ROOT / "scripts" / "vitest-confirm-record.py"
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from reify_verify.vitestrecord import Entry, GuiRecord, rerun_specs, still_failing, wire_id  # noqa: E402

RECORD_KEYS = {"v", "tree_oid", "timestamp", "step_exit", "run_ended", "failed", "unfinished"}

A = "src/__tests__/a.test.ts"
B = "src/__tests__/b.test.ts"
C = "src/__tests__/c.test.ts"


def git_env(**extra: str) -> dict[str, str]:
    """git isolated from the invoking user's config and from a hook's GIT_* env."""
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", **extra)
    return env


def ev(event: str, **fields) -> str:
    return json.dumps({"v": 1, "event": event, **fields})


def run_start() -> str:
    return ev("run_start")


def module_start(module: str) -> str:
    return ev("module_start", module=module)


def test_start(module: str, test: str) -> str:
    return ev("test_start", module=module, test=test)


def test_end(module: str, test: str, state: str) -> str:
    return ev("test_end", module=module, test=test, state=state)


def module_end(module: str, state: str, errors: int = 0) -> str:
    return ev("module_end", module=module, state=state, errors=errors)


def run_end(reason: str = "failed", unhandled_errors: int = 0) -> str:
    return ev("run_end", reason=reason, unhandled_errors=unhandled_errors)


def ran(module: str, test: str, state: str) -> list[str]:
    """One test that started and finished."""
    return [test_start(module, test), test_end(module, test, state)]


def entry(module: str, test: str | None) -> dict:
    return {"module": module, "test": test}


class RecorderCase(unittest.TestCase):
    """A throwaway one-commit repo to run the recorder in, and its tree."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="vitest-confirm-record.")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        self.git("init", "-q")
        (self.repo / "file.txt").write_text("content\n")
        self.git("add", "file.txt")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "one")
        self.tree = self.git("rev-parse", "HEAD:").strip()
        self.events = self.tmp / "events.jsonl"
        self.record = self.tmp / "record.json"

    def git(self, *args: str) -> str:
        return subprocess.run(
            ["git", *args], cwd=self.repo, env=git_env(), check=True, capture_output=True, text=True
        ).stdout

    def write_events(self, *lines: str, tail: str = "\n") -> None:
        self.events.write_text("\n".join(lines) + tail)

    def recorder(self, step_rc: int, *, cwd: Path | None = None, record: Path | None = None,
                 env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["/usr/bin/python3", "-I", "-B", str(RECORDER), "--step-rc", str(step_rc),
             "--events", str(self.events), "--record", str(record or self.record)],
            cwd=cwd or self.repo, env=env or git_env(), capture_output=True, text=True,
        )

    def recorded(self, step_rc: int, **kwargs) -> dict:
        """Run the recorder, require a write, and return the record it wrote."""
        done = self.recorder(step_rc, **kwargs)
        self.assertEqual(done.returncode, 0, msg=f"stdout={done.stdout!r} stderr={done.stderr!r}")
        self.assertEqual(done.stdout, "", msg="diagnostics go to stderr only")
        record = json.loads((kwargs.get("record") or self.record).read_text())
        self.assertEqual(set(record), RECORD_KEYS)
        self.assertEqual(record["v"], 1)
        self.assertIsNotNone(datetime.fromisoformat(record["timestamp"]).utcoffset())
        return record


class TestRecorder(RecorderCase):
    def test_a_red_run_records_its_failed_tests(self):
        self.write_events(
            run_start(),
            module_start(B), *ran(B, "b > fails", "failed"), module_end(B, "failed"),
            module_start(A), *ran(A, "a > passes", "passed"), *ran(A, "a > fails", "failed"),
            module_end(A, "failed"),
            run_end("failed"),
        )
        record = self.recorded(1)
        self.assertEqual(record["step_exit"], 1)
        self.assertIs(record["run_ended"], True)
        self.assertEqual(record["failed"], [entry(A, "a > fails"), entry(B, "b > fails")])
        self.assertEqual(record["unfinished"], [])
        self.assertEqual(record["tree_oid"], self.tree)

    def test_a_wall_kill_records_what_failed_and_what_was_in_flight(self):
        self.write_events(
            run_start(),
            module_start(A), *ran(A, "a > times out", "failed"), module_end(A, "failed"),
            module_start(B), *ran(B, "b > passes", "passed"), test_start(B, "b > hangs"),
            module_start(C),
        )
        record = self.recorded(124)
        self.assertEqual(record["step_exit"], 124)
        self.assertIs(record["run_ended"], False)
        self.assertEqual(record["failed"], [entry(A, "a > times out")])
        self.assertEqual(record["unfinished"], [entry(B, "b > hangs"), entry(C, None)])
        self.assertEqual(record["tree_oid"], self.tree)

    def test_a_kill_before_vitest_still_records_the_exit(self):
        self.assertFalse(self.events.exists())
        record_path = self.tmp / "not" / "yet" / "record.json"
        record = self.recorded(124, record=record_path)
        self.assertEqual(record["step_exit"], 124)
        self.assertIs(record["run_ended"], False)
        self.assertEqual(record["failed"], [])
        self.assertEqual(record["unfinished"], [])
        self.assertEqual(record["tree_oid"], self.tree)

    def test_a_green_run_records_nothing_and_replaces_a_stale_record(self):
        self.write_events(run_start(), module_start(A), *ran(A, "a > flaked", "failed"))
        self.recorded(1)
        self.write_events(
            run_start(), module_start(A), *ran(A, "a > flaked", "failed"), module_end(A, "failed"),
            run_end("failed"),
        )
        record = self.recorded(0)
        self.assertEqual(record["step_exit"], 0)
        self.assertEqual(record["failed"], [])
        self.assertEqual(record["unfinished"], [])

    def test_the_last_run_in_the_stream_wins(self):
        self.write_events(
            run_start(),
            module_start(A), *ran(A, "a > rpc flake", "failed"), module_end(A, "failed"),
            run_end("failed"),
            run_start(),
            module_start(B), *ran(B, "b > fails", "failed"), module_end(B, "failed"),
            run_end("failed"),
        )
        record = self.recorded(1)
        self.assertEqual(record["failed"], [entry(B, "b > fails")])
        self.assertEqual(record["unfinished"], [])

    def test_a_module_that_failed_with_no_failed_test_is_recorded_at_module_level(self):
        self.write_events(
            run_start(),
            module_start(A), *ran(A, "a > passes", "passed"), module_end(A, "failed", errors=1),
            module_start(B), *ran(B, "b > fails", "failed"), module_end(B, "failed", errors=1),
            run_end("failed"),
        )
        record = self.recorded(1)
        self.assertEqual(record["failed"], [entry(A, None), entry(B, "b > fails")])

    def test_a_truncated_final_line_is_ignored(self):
        complete = [run_start(), module_start(A), *ran(A, "a > fails", "failed"), module_start(B)]
        self.write_events(*complete, test_start(B, "b > next")[:20], tail="")
        record = self.recorded(137)
        self.assertEqual(record["failed"], [entry(A, "a > fails")])
        self.assertEqual(record["unfinished"], [entry(B, None)])

    def test_a_malformed_line_before_the_last_leaves_the_record_untouched(self):
        self.record.write_text("stale record bytes\n")
        for bad in ("{not json", ev("test_end", module=A, test="a > fails"), ev("no_such_event"),
                    json.dumps({"v": 2, "event": "run_start"})):
            with self.subTest(bad=bad):
                self.write_events(run_start(), bad, module_start(A))
                done = self.recorder(1)
                self.assertNotEqual(done.returncode, 0)
                self.assertEqual(done.stdout, "")
                self.assertIn("line 2", done.stderr)
                self.assertEqual(self.record.read_text(), "stale record bytes\n")

    def test_in_flight_entries_are_ignored_once_the_run_ended(self):
        self.write_events(
            run_start(), module_start(A), test_start(A, "a > never ended"), module_start(B),
            run_end("interrupted"),
        )
        record = self.recorded(1)
        self.assertIs(record["run_ended"], True)
        self.assertEqual(record["failed"], [])
        self.assertEqual(record["unfinished"], [])

    def test_a_tree_git_cannot_name_is_recorded_empty(self):
        outside = self.tmp / "outside"
        outside.mkdir()
        record = self.recorded(1, cwd=outside, env=git_env(GIT_CEILING_DIRECTORIES=str(self.tmp)))
        self.assertEqual(record["tree_oid"], "")


def gui_record(failed=(), unfinished=(), step_exit: int = 1) -> GuiRecord:
    return GuiRecord("tree", "2026-12-17T00:00:00+00:00", step_exit, not unfinished, tuple(failed), tuple(unfinished))


class TestTheConfirmSide(unittest.TestCase):
    """What the confirm reads off a detect record and its rerun's record."""

    def test_a_test_entry_still_fails_when_the_rerun_fails_the_same_pair(self):
        recorded = gui_record([Entry(A, "a > one"), Entry(A, "a > two")])
        rerun = gui_record([Entry(A, "a > two"), Entry(B, "a > one")])
        self.assertEqual(still_failing(recorded, rerun), (Entry(A, "a > two"),))

    def test_a_test_entry_still_fails_when_the_rerun_fails_its_module_as_a_whole(self):
        recorded = gui_record([Entry(A, "a > one")])
        self.assertEqual(still_failing(recorded, gui_record([Entry(A, None)])), (Entry(A, "a > one"),))
        self.assertEqual(still_failing(recorded, gui_record(unfinished=[Entry(A, None)])), (Entry(A, "a > one"),))

    def test_a_module_entry_still_fails_when_the_rerun_names_anything_in_it(self):
        recorded = gui_record(unfinished=[Entry(C, None)])
        self.assertEqual(still_failing(recorded, gui_record([Entry(C, "c > x")])), (Entry(C, None),))
        self.assertEqual(still_failing(recorded, gui_record([Entry(A, "a > x")])), ())

    def test_an_unfinished_rerun_entry_counts_as_still_failing(self):
        recorded = gui_record([Entry(A, "a > hangs")])
        self.assertEqual(still_failing(recorded, gui_record(unfinished=[Entry(A, "a > hangs")])), (Entry(A, "a > hangs"),))

    def test_a_clean_rerun_clears_everything(self):
        recorded = gui_record([Entry(A, "a > one")], [Entry(C, None)])
        self.assertEqual(still_failing(recorded, gui_record(step_exit=0)), ())

    def test_the_rerun_specs_are_the_recorded_modules_sorted_and_unique(self):
        recorded = gui_record([Entry(B, "b > x"), Entry(A, "a > x"), Entry(B, None)], [Entry(C, "c > y")])
        self.assertEqual(rerun_specs(recorded), (A, B, C))

    def test_the_wire_id_names_the_module_and_the_test_on_one_line(self):
        self.assertEqual(wire_id(Entry(A, "outer > inner")), f"gui/{A} > outer > inner")
        self.assertEqual(wire_id(Entry(A, None)), f"gui/{A}")
        self.assertEqual(wire_id(Entry(A, "two\r\nlines\nhere")), f"gui/{A} > two  lines here")


if __name__ == "__main__":
    unittest.main()
