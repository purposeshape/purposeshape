#!/usr/bin/env python3
"""
test_await_merge_landing.py — stdlib unittest for scripts/await-merge-landing.py.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only; the member is the thin
wrapper tests/infra/test_await_merge_landing.sh.
"""

import contextlib
import functools
import importlib.util
import io
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOL_PATH = REPO_ROOT / "scripts" / "await-merge-landing.py"
GIT_ENV_SCRUB_LIB = REPO_ROOT / "scripts" / "lib_git_env_scrub.sh"

sys.path.insert(0, str(REPO_ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import escalation_mcp  # noqa: E402  (imported after sys.path manipulation)
from stub_escalation_mcp import (  # noqa: E402  (imported after sys.path manipulation)
    STUB_SESSION,
    STUB_TOOL_FAILURE,
    StubEscalationServer,
)


def _load_tool():
    spec = importlib.util.spec_from_file_location("await_merge_landing", TOOL_PATH)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {TOOL_PATH}")
    module = importlib.util.module_from_spec(spec)
    # Register before exec: @dataclass resolves a field's type through
    # sys.modules[cls.__module__], which is None for an unregistered module.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


aml = _load_tool()
Verdict = aml.Verdict

LIVE_STATES = ("queued", "verifying", "gate", "finalizing")
EPISTEMIC_STATES = ("unknown", "no_record", "stale_record", "journaled")
TERMINAL_STATES = ("done", "conflict", "blocked", "abandoned", "superseded")


class ClassifyMergeStatusTests(unittest.TestCase):
    def test_done_is_landed(self):
        self.assertIs(aml.classify_merge_status({"state": "done"}, attributed=True), Verdict.LANDED)

    def test_conflict_and_blocked_are_blocked(self):
        for state in ("conflict", "blocked"):
            with self.subTest(state=state):
                self.assertIs(aml.classify_merge_status({"state": state}, attributed=True),
                              Verdict.BLOCKED)

    def test_abandoned_and_superseded_are_failed(self):
        for state in ("abandoned", "superseded"):
            with self.subTest(state=state):
                self.assertIs(aml.classify_merge_status({"state": state}, attributed=True),
                              Verdict.FAILED)

    def test_live_states_keep_waiting(self):
        for state in LIVE_STATES:
            for attributed in (True, False):
                with self.subTest(state=state, attributed=attributed):
                    self.assertIsNone(aml.classify_merge_status(
                        {"state": state}, attributed=attributed))

    def test_epistemic_states_keep_waiting(self):
        for state in EPISTEMIC_STATES:
            for attributed in (True, False):
                with self.subTest(state=state, attributed=attributed):
                    self.assertIsNone(aml.classify_merge_status(
                        {"state": state}, attributed=attributed))

    def test_unrecognised_state_fails_open(self):
        self.assertIsNone(aml.classify_merge_status({"state": "brand_new_state"},
                                                    attributed=True))

    def test_missing_state_keeps_waiting(self):
        self.assertIsNone(aml.classify_merge_status({"request_id": "mr-1"},
                                                    attributed=True))

    def test_unattributed_terminal_states_are_unattributed(self):
        for state in TERMINAL_STATES:
            with self.subTest(state=state):
                self.assertIs(aml.classify_merge_status({"state": state},
                                                        attributed=False),
                              Verdict.UNATTRIBUTED)

    def test_only_a_request_id_names_one_request(self):
        self.assertTrue(aml.SelectorKind.REQUEST_ID.names_one_request)
        self.assertFalse(aml.SelectorKind.TASK_ID.names_one_request)
        self.assertFalse(aml.SelectorKind.BRANCH.names_one_request)

    def test_verdict_values_are_the_exit_code_contract(self):
        self.assertEqual(Verdict.LANDED, 0)
        self.assertEqual(Verdict.BLOCKED, 3)
        self.assertEqual(Verdict.FAILED, 4)
        self.assertEqual(Verdict.UNATTRIBUTED, 5)
        self.assertEqual(Verdict.PENDING, 75)

    def test_no_verdict_shares_a_crash_or_usage_exit_code(self):
        codes = [int(v) for v in Verdict]
        self.assertNotIn(1, codes, "1 is Python's uncaught-exception exit")
        self.assertNotIn(2, codes, "2 is argparse's usage exit")


class FakeClock:
    """`now` reads the fake time; `sleep` records the request and advances it.
    No real time passes, so nothing here bounds wall-clock."""

    def __init__(self):
        self.t = 0.0
        self.sleeps = []

    def now(self):
        return self.t

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.t += seconds


class ScriptedProbe:
    """Returns (or raises, for an exception instance) the scripted items in
    order, then repeats the last one forever."""

    def __init__(self, *items):
        self.items = list(items)
        self.calls = 0

    def __call__(self):
        item = self.items[min(self.calls, len(self.items) - 1)]
        self.calls += 1
        if isinstance(item, BaseException):
            raise item
        return item


class AwaitLandingLoopTests(unittest.TestCase):
    def _await(self, is_landed, merge_status, *, budget=540, interval=30,
               attributed=True):
        clock = FakeClock()
        outcome = aml.await_landing(
            is_landed, merge_status, merge_status_attributed=attributed,
            budget_seconds=budget, interval_seconds=interval,
            clock=clock.now, sleep=clock.sleep,
        )
        return outcome, clock

    def test_landed_on_first_round_short_circuits_merge_status(self):
        merge_status = ScriptedProbe({"state": "queued"})
        outcome, clock = self._await(ScriptedProbe(True), merge_status)
        self.assertIs(outcome.verdict, Verdict.LANDED)
        self.assertEqual(outcome.source, "git_ancestry")
        self.assertEqual(outcome.polls, 1)
        self.assertEqual(clock.sleeps, [])
        self.assertEqual(merge_status.calls, 0)

    def test_lands_after_two_waiting_rounds(self):
        outcome, clock = self._await(ScriptedProbe(False, False, True),
                                     ScriptedProbe({"state": "verifying"}))
        self.assertIs(outcome.verdict, Verdict.LANDED)
        self.assertEqual(outcome.source, "git_ancestry")
        self.assertEqual(outcome.polls, 3)
        self.assertEqual(clock.sleeps, [30, 30])

    def test_terminal_merge_status_ends_the_wait(self):
        for state, verdict in (("conflict", Verdict.BLOCKED),
                               ("abandoned", Verdict.FAILED)):
            with self.subTest(state=state):
                reply = {"state": state, "request_id": "mr-1"}
                outcome, _ = self._await(ScriptedProbe(False), ScriptedProbe(reply))
                self.assertIs(outcome.verdict, verdict)
                self.assertEqual(outcome.source, "merge_status")
                self.assertEqual(outcome.merge_status, reply)
                self.assertEqual(outcome.polls, 1)

    def test_done_lands_even_when_commit_is_not_an_ancestor(self):
        reply = {"state": "done", "merge_sha": "abc"}
        outcome, _ = self._await(ScriptedProbe(False), ScriptedProbe(reply))
        self.assertIs(outcome.verdict, Verdict.LANDED)
        self.assertEqual(outcome.source, "merge_status")
        self.assertEqual(outcome.merge_status, reply)

    def test_unattributed_terminal_state_never_reads_as_its_own_verdict(self):
        for state in TERMINAL_STATES:
            with self.subTest(state=state):
                reply = {"state": state, "request_id": "mr-earlier"}
                outcome, _ = self._await(ScriptedProbe(False), ScriptedProbe(reply),
                                         attributed=False)
                self.assertIs(outcome.verdict, Verdict.UNATTRIBUTED)
                self.assertEqual(outcome.source, "merge_status")
                self.assertEqual(outcome.merge_status, reply)
                self.assertEqual(outcome.polls, 1)

    def test_git_ancestry_lands_an_unattributed_wait(self):
        outcome, _ = self._await(ScriptedProbe(False, True),
                                 ScriptedProbe({"state": "verifying"}),
                                 attributed=False)
        self.assertIs(outcome.verdict, Verdict.LANDED)
        self.assertEqual(outcome.source, "git_ancestry")
        self.assertEqual(outcome.polls, 2)

    def test_ends_exactly_at_the_budget_and_never_starts_a_round_after_it(self):
        outcome, clock = self._await(ScriptedProbe(False),
                                     ScriptedProbe({"state": "verifying"}),
                                     budget=540, interval=30)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertIsNone(outcome.source)
        self.assertEqual(clock.t, 540)
        self.assertEqual(outcome.elapsed_seconds, 540)
        self.assertEqual(sum(clock.sleeps), 540)
        self.assertTrue(all(s <= 30 for s in clock.sleeps), clock.sleeps)
        self.assertEqual(outcome.polls, 19)

    def test_final_sleep_is_truncated_to_the_remaining_budget(self):
        outcome, clock = self._await(ScriptedProbe(False),
                                     ScriptedProbe({"state": "verifying"}),
                                     budget=545, interval=30)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(clock.sleeps[-1], 5)
        self.assertEqual(clock.t, 545)
        self.assertEqual(outcome.elapsed_seconds, 545)
        self.assertEqual(outcome.polls, 20)

    def test_zero_budget_is_exactly_one_round(self):
        outcome, clock = self._await(ScriptedProbe(False),
                                     ScriptedProbe({"state": "queued"}), budget=0)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(outcome.polls, 1)
        self.assertEqual(clock.sleeps, [])
        self.assertEqual(outcome.merge_status, {"state": "queued"})

    def test_unavailable_merge_status_degrades_to_pending(self):
        down = aml.ProbeUnavailable("merge_status: connection refused")
        outcome, _ = self._await(ScriptedProbe(False), ScriptedProbe(down), budget=60)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(dict(outcome.probe_errors),
                         {"merge_status": "merge_status: connection refused"})
        self.assertIsNone(outcome.merge_status)
        self.assertEqual(outcome.polls, 3)

    def test_both_probes_failing_in_one_round_keeps_both_errors(self):
        outcome, _ = self._await(
            ScriptedProbe(aml.ProbeUnavailable("git merge-base: exit 128: bad repo")),
            ScriptedProbe(aml.ProbeUnavailable("merge_status: connection refused")),
            budget=0)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(dict(outcome.probe_errors), {
            "git_ancestry": "git merge-base: exit 128: bad repo",
            "merge_status": "merge_status: connection refused",
        })

    def test_each_probe_keeps_its_own_last_error_across_rounds(self):
        outcome, _ = self._await(
            ScriptedProbe(aml.ProbeUnavailable("git: index.lock"), False),
            ScriptedProbe({"state": "queued"},
                          aml.ProbeUnavailable("merge_status: timed out")),
            budget=30)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(outcome.polls, 2)
        self.assertEqual(dict(outcome.probe_errors), {
            "git_ancestry": "git: index.lock",
            "merge_status": "merge_status: timed out",
        })
        self.assertEqual(outcome.merge_status, {"state": "queued"})

    def test_a_clean_wait_has_no_probe_errors(self):
        outcome, _ = self._await(ScriptedProbe(False),
                                 ScriptedProbe({"state": "queued"}), budget=0)
        self.assertEqual(dict(outcome.probe_errors), {})

    def test_transient_probe_error_does_not_end_the_wait(self):
        flaky = ScriptedProbe(aml.ProbeUnavailable("git: index.lock"), True)
        outcome, _ = self._await(flaky, ScriptedProbe({"state": "verifying"}))
        self.assertIs(outcome.verdict, Verdict.LANDED)
        self.assertEqual(outcome.source, "git_ancestry")
        self.assertEqual(outcome.polls, 2)

    def test_unknown_state_is_not_terminal(self):
        outcome, _ = self._await(ScriptedProbe(False),
                                 ScriptedProbe({"state": "unknown"}), budget=90)
        self.assertIs(outcome.verdict, Verdict.PENDING)
        self.assertEqual(outcome.merge_status, {"state": "unknown"})
        self.assertEqual(outcome.polls, 4)


class OptionsAndRearmTests(unittest.TestCase):
    EVERY_FLAG = [
        "--commit", "abc", "--fetch", "origin", "--ref", "origin/main",
        "--escalation-url", "http://x/mcp", "--repo", "/tmp/r",
        "--request-id", "mr-1", "--interval", "15", "--host-timeout-ms", "7200000",
    ]

    def _assert_usage_error(self, argv):
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit) as caught:
                aml.parse_options(argv)
        self.assertEqual(caught.exception.code, 2)

    def test_defaults(self):
        options = aml.parse_options(["--commit", "abc", "--task-id", "7960"])
        self.assertEqual(options.commit, "abc")
        self.assertEqual(options.host_timeout_ms, aml.MONITOR_TIMEOUT_CAP_MS)
        self.assertEqual(aml.MONITOR_TIMEOUT_CAP_MS, 600000)
        self.assertEqual(options.interval_seconds, 30)
        self.assertEqual(options.ref, "main")
        self.assertIsNone(options.fetch_remote)
        self.assertIsNone(options.escalation_url)
        self.assertEqual(options.repo, REPO_ROOT)
        self.assertEqual(options.selector,
                         aml.MergeSelector(aml.SelectorKind.TASK_ID, "7960"))
        self.assertEqual(options.selector.kind.value, "task_id")

    def test_monitor_cap_budget_leaves_the_probe_round_reserve(self):
        for fetching in (False, True):
            with self.subTest(fetching=fetching):
                reserve = aml.probe_round_reserve_seconds(fetching=fetching)
                budget = aml.invocation_budget_seconds(600000, fetching=fetching)
                self.assertGreater(budget, 0)
                self.assertEqual(budget + reserve, 600)
                self.assertEqual(
                    aml.invocation_budget_seconds(7200000, fetching=fetching),
                    7200 - reserve)

    def test_reserve_covers_every_probe_call_at_its_own_timeout(self):
        bare = aml.probe_round_reserve_seconds(fetching=False)
        self.assertGreaterEqual(
            bare, aml.GIT_TIMEOUT_SECONDS + aml.MERGE_STATUS_TIMEOUT_SECONDS)
        self.assertEqual(aml.probe_round_reserve_seconds(fetching=True),
                         bare + aml.FETCH_TIMEOUT_SECONDS)
        self.assertGreater(aml.FETCH_TIMEOUT_SECONDS, aml.GIT_TIMEOUT_SECONDS)

    def test_host_deadline_inside_the_reserve_clamps_to_one_round(self):
        for fetching in (False, True):
            with self.subTest(fetching=fetching):
                self.assertEqual(
                    aml.invocation_budget_seconds(1000, fetching=fetching), 0)

    def test_usage_errors_exit_2(self):
        cases = {
            "no selector": ["--commit", "abc"],
            "two selectors": ["--commit", "abc", "--task-id", "1",
                              "--request-id", "mr-1"],
            "no commit": ["--task-id", "1"],
            "zero interval": ["--commit", "abc", "--task-id", "1", "--interval", "0"],
            "negative interval": ["--commit", "abc", "--task-id", "1",
                                  "--interval", "-5"],
            "negative host timeout": ["--commit", "abc", "--task-id", "1",
                                      "--host-timeout-ms", "-1"],
        }
        for label, argv in cases.items():
            with self.subTest(label):
                self._assert_usage_error(argv)

    def test_rearm_argv_round_trips_every_flag(self):
        options = aml.parse_options(self.EVERY_FLAG)
        self.assertEqual(aml.parse_options(aml.rearm_argv(options)), options)

    def test_rearm_argv_round_trips_defaults_explicitly(self):
        options = aml.parse_options(["--commit", "abc", "--branch", "task/7960"])
        argv = aml.rearm_argv(options)
        self.assertEqual(aml.parse_options(argv), options)
        self.assertIn("--repo", argv)
        self.assertIn(str(REPO_ROOT), argv)

    def test_rearm_command_runs_this_script_under_python3(self):
        options = aml.parse_options(self.EVERY_FLAG)
        words = shlex.split(aml.rearm_command(options))
        self.assertEqual(words[0], "python3")
        self.assertEqual(words[1], str(TOOL_PATH.resolve()))
        self.assertEqual(aml.parse_options(words[2:]), options)


def _rpc_result(result):
    return {"jsonrpc": "2.0", "id": 1, "result": result}


def _text_items(*texts):
    return [{"type": "text", "text": text} for text in texts]


class McpSessionTests(unittest.TestCase):
    """B16: escalation_mcp.McpSession against the shared stub server."""

    PAYLOAD = {"state": "queued"}
    ARGUMENTS = {"task_id": "1"}
    INITIALIZE_PAIR = ["initialize", "notifications/initialized"]

    def _stub(self, **kwargs):
        stub = StubEscalationServer(**{"payloads": {"merge_status": self.PAYLOAD}, **kwargs})
        self.addCleanup(stub.close)
        return stub

    def _call(self, session):
        return session.call_tool("merge_status", self.ARGUMENTS)

    @staticmethod
    def _session(url, call_timeout_seconds=10):
        return escalation_mcp.McpSession(url, "t", call_timeout_seconds=call_timeout_seconds)

    def test_a_reply_trickling_past_the_deadline_times_out_and_drops_the_session(self):
        stub = self._stub(sse=True, stalled_tools={"merge_status"})
        session = self._session(stub.url)
        with self.assertRaises(TimeoutError):
            self._call(session)
        stub.stalled_tools = frozenset()
        self.assertEqual(self._call(session), self.PAYLOAD)
        self.assertEqual(stub.methods().count("initialize"), 2)

    def test_a_restarted_server_fails_one_call_and_the_next_reinitializes(self):
        stub = self._stub()
        session = self._session(stub.url)
        self.assertEqual(self._call(session), self.PAYLOAD)
        stub.forget_sessions()
        with self.assertRaises(OSError):
            self._call(session)
        self.assertEqual(self._call(session), self.PAYLOAD)
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call", "tools/call",
                                          *self.INITIALIZE_PAIR, "tools/call"])
        first, _forgotten, again = (call["session"] for call in stub.tool_calls())
        self.assertEqual([first, again], [STUB_SESSION, STUB_SESSION])

    def test_a_server_that_keeps_no_sessions_is_initialized_once_and_named_no_session(self):
        stub = self._stub(stateless=True)
        session = self._session(stub.url)
        self.assertEqual([self._call(session), self._call(session)], [self.PAYLOAD, self.PAYLOAD])
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call", "tools/call"])
        self.assertEqual([request["session"] for request in stub.requests], [None] * 4)

    def test_an_identity_is_sent_on_every_post_including_a_reinitialize(self):
        stub = self._stub()
        session = escalation_mcp.McpSession(stub.url, "t", call_timeout_seconds=10,
                                            identity="interactive")
        self.assertEqual(self._call(session), self.PAYLOAD)
        stub.forget_sessions()
        with self.assertRaises(OSError):
            self._call(session)
        self.assertEqual(self._call(session), self.PAYLOAD)
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call", "tools/call",
                                          *self.INITIALIZE_PAIR, "tools/call"])
        self.assertEqual([request["identity"] for request in stub.requests],
                         ["interactive"] * len(stub.requests))

    def test_no_identity_sends_no_identity_header(self):
        stub = self._stub()
        session = self._session(stub.url)
        self.assertEqual([self._call(session), self._call(session)], [self.PAYLOAD, self.PAYLOAD])
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call", "tools/call"])
        self.assertEqual([request["identity"] for request in stub.requests], [None] * 4)

    def test_a_blank_identity_is_a_construction_error(self):
        stub = self._stub()
        for value in ("", " ", "\t"):
            with self.subTest(identity=value):
                with self.assertRaises(ValueError) as caught:
                    escalation_mcp.McpSession(stub.url, "t", identity=value)
                self.assertIn("X-Escalation-Identity", str(caught.exception))
                self.assertIn(repr(value), str(caught.exception))
        self.assertEqual(stub.requests, [])

    def test_an_error_key_payload_is_a_refusal(self):
        refusal = {"error": "At least one of request_id, branch, or task_id is required"}
        stub = self._stub(payloads={"merge_status": refusal})
        with self.assertRaises(escalation_mcp.EscalationError) as caught:
            self._call(self._session(stub.url))
        self.assertEqual(caught.exception.tool, "merge_status")
        self.assertEqual(caught.exception.reason, "refused")

    def test_a_tool_error_names_its_text(self):
        stub = self._stub(error_tools={"merge_status"})
        with self.assertRaises(escalation_mcp.EscalationError) as caught:
            self._call(self._session(stub.url))
        self.assertEqual(caught.exception.reason, "tool_error")
        self.assertIn(STUB_TOOL_FAILURE, str(caught.exception))

    def test_call_tool_opens_the_session_lazily_and_once(self):
        stub = self._stub()
        session = self._session(stub.url)
        self._call(session)
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call"])
        self._call(session)
        self.assertEqual(stub.methods(), [*self.INITIALIZE_PAIR, "tools/call", "tools/call"])

    def test_every_reply_wire_shape_decodes_to_the_payload(self):
        shapes = {
            "JSON body, text content only": {},
            "structuredContent only": {"structured_only": True},
            "SSE stream held open after its reply": {"sse": True, "hold_open": True},
        }
        for label, shape in shapes.items():
            with self.subTest(label):
                stub = self._stub(**shape)
                self.assertEqual(self._call(self._session(stub.url)), self.PAYLOAD)

    def test_nothing_listening_is_an_oserror(self):
        stub = self._stub()
        url = stub.url
        stub.close()
        with self.assertRaises(OSError):
            self._call(self._session(url))

    def test_tool_payload_classifies_every_unusable_reply(self):
        rpc_error = {"jsonrpc": "2.0", "id": 1,
                     "error": {"code": -32602, "message": "invalid params"}}
        faults = {
            "empty body": (None, "empty"),
            "JSON-RPC error": (rpc_error, "rpc_error"),
            "content is a string": (_rpc_result({"content": "not-a-list"}), "unparseable"),
            "content item is not an object": (_rpc_result({"content": [1]}), "unparseable"),
            "content text is null": (_rpc_result({"content": _text_items(None)}),
                                     "unparseable"),
            "content text is not JSON": (_rpc_result({"content": _text_items("{")}),
                                         "unparseable"),
            "content text is a JSON list": (_rpc_result({"content": _text_items("[]")}),
                                            "unparseable"),
            "no content at all": (_rpc_result({}), "unparseable"),
        }
        for label, (reply, reason) in faults.items():
            with self.subTest(label):
                with self.assertRaises(escalation_mcp.EscalationError) as caught:
                    escalation_mcp.tool_payload(reply, "merge_status")
                self.assertEqual(caught.exception.tool, "merge_status")
                self.assertEqual(caught.exception.reason, reason)

    def test_tool_payload_joins_every_text_item(self):
        reply = _rpc_result({"content": _text_items('{"state": ', '"queued"}')})
        self.assertEqual(escalation_mcp.tool_payload(reply, "merge_status"), self.PAYLOAD)

    def test_tool_payload_prefers_structured_content_over_text(self):
        reply = _rpc_result({"content": _text_items('{"state": "from-text"}'),
                             "structuredContent": self.PAYLOAD})
        self.assertEqual(escalation_mcp.tool_payload(reply, "merge_status"), self.PAYLOAD)


class MergeStatusProbeTests(unittest.TestCase):
    """await's merge_status probe over escalation_mcp, against the shared stub.
    Every failure is ProbeUnavailable: never terminal, the next round asks
    again."""

    PAYLOAD = {"state": "verifying", "request_id": "mr-1"}

    def _stub(self, **kwargs):
        stub = StubEscalationServer(**{"payloads": {"merge_status": self.PAYLOAD}, **kwargs})
        self.addCleanup(stub.close)
        return stub

    @staticmethod
    def _probe(url, selector=None, call_timeout_seconds=10):
        session = escalation_mcp.McpSession(url, aml.CLIENT_NAME,
                                            call_timeout_seconds=call_timeout_seconds)
        return aml.MergeStatusProbe(
            session, selector or aml.MergeSelector(aml.SelectorKind.TASK_ID, "7960"))

    def test_returns_the_merge_status_payload(self):
        stub = self._stub()
        self.assertEqual(self._probe(stub.url)(), self.PAYLOAD)

    def test_each_selector_is_forwarded_under_its_own_argument_name(self):
        for kind in aml.SelectorKind:
            with self.subTest(kind=kind):
                stub = self._stub()
                self._probe(stub.url, aml.MergeSelector(kind, "value-1"))()
                self.assertEqual(stub.calls_to("merge_status"), [{kind.value: "value-1"}])

    def test_a_refusal_is_unavailable_and_keeps_its_reason(self):
        refusal = {"error": "At least one of request_id, branch, or task_id is required"}
        stub = self._stub(payloads={"merge_status": refusal})
        with self.assertRaises(aml.ProbeUnavailable) as caught:
            self._probe(stub.url)()
        self.assertIsInstance(caught.exception.__cause__, escalation_mcp.EscalationError)
        self.assertEqual(caught.exception.__cause__.reason, "refused")

    def test_a_tool_error_is_unavailable(self):
        stub = self._stub(error_tools={"merge_status"})
        with self.assertRaises(aml.ProbeUnavailable):
            self._probe(stub.url)()

    def test_an_unparseable_payload_is_unavailable(self):
        stub = self._stub(payloads={"merge_status": ["not", "an", "object"]})
        with self.assertRaises(aml.ProbeUnavailable):
            self._probe(stub.url)()

    def test_a_stalled_stream_is_cut_off_at_the_call_deadline(self):
        stub = self._stub(sse=True, stalled_tools={"merge_status"})
        with self.assertRaises(aml.ProbeUnavailable) as caught:
            self._probe(stub.url, call_timeout_seconds=0.5)()
        self.assertIsInstance(caught.exception.__cause__, TimeoutError)

    def test_a_lost_session_is_unavailable_once_then_the_same_probe_recovers(self):
        stub = self._stub()
        probe = self._probe(stub.url)
        self.assertEqual(probe(), self.PAYLOAD)
        stub.forget_sessions()
        with self.assertRaises(aml.ProbeUnavailable):
            probe()
        self.assertEqual(probe(), self.PAYLOAD)

    def test_nothing_listening_is_unavailable(self):
        stub = self._stub()
        url = stub.url
        stub.close()
        with self.assertRaises(aml.ProbeUnavailable):
            self._probe(url)()


class ResolveEscalationUrlTests(unittest.TestCase):
    """resolve_escalation_url never raises (#8178): a missing or unusable
    .mcp.json is None, which main reports as a usage error."""

    URL = "http://127.0.0.1:1/mcp"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="await-merge-landing-url-")
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)

    def _resolve(self, *extra_argv):
        return aml.resolve_escalation_url(aml.parse_options(
            ["--commit", "abc", "--task-id", "1", "--repo", str(self.repo), *extra_argv]))

    def _write_config(self, config):
        text = config if isinstance(config, str) else json.dumps(config)
        (self.repo / ".mcp.json").write_text(text)

    def test_no_config_resolves_to_none(self):
        self.assertIsNone(self._resolve())

    def test_an_unusable_config_resolves_to_none(self):
        configs = {
            "invalid JSON": "{",
            "a top-level JSON list": [],
            "no mcpServers.escalation": {"mcpServers": {"other": {"url": self.URL}}},
            "an empty url": {"mcpServers": {"escalation": {"url": ""}}},
        }
        for label, config in configs.items():
            with self.subTest(label):
                self._write_config(config)
                self.assertIsNone(self._resolve())

    def test_a_valid_config_resolves_to_its_url(self):
        self._write_config({"mcpServers": {"escalation": {"type": "http", "url": self.URL}}})
        self.assertEqual(self._resolve(), self.URL)

    def test_the_escalation_url_flag_wins_over_a_valid_config(self):
        self._write_config({"mcpServers": {"escalation": {"type": "http", "url": self.URL}}})
        override = "http://127.0.0.1:2/mcp"
        self.assertEqual(self._resolve("--escalation-url", override), override)


# Command-line config and identity travel to children in these; an inherited
# value outranks the fixture's own repo, as pre-merge-commit's relative
# GIT_INDEX_FILE outranks `git -C` (task #7106).
_GIT_CONFIG_INJECTION_PREFIXES = ("GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_")
_GIT_CONFIG_INJECTION_KEYS = frozenset({"GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"})
_GIT_IDENTITY_PREFIXES = ("GIT_AUTHOR_", "GIT_COMMITTER_")


@functools.cache
def repo_redirect_vars():
    """The one list of repo-redirect git variables, read from its bash home."""
    completed = subprocess.run(
        ["bash", "-c", 'source "$1"; printf %s "$REIFY_GIT_ENV_SCRUB_VARS"',
         "_", str(GIT_ENV_SCRUB_LIB)],
        capture_output=True, text=True, check=True,
    )
    names = frozenset(completed.stdout.split())
    if not names:
        raise RuntimeError(f"{GIT_ENV_SCRUB_LIB} yielded no REIFY_GIT_ENV_SCRUB_VARS")
    return names


def _is_ambient_git_state(key):
    return (
        key in repo_redirect_vars()
        or key in _GIT_CONFIG_INJECTION_KEYS
        or key.startswith(_GIT_CONFIG_INJECTION_PREFIXES)
        or key.startswith(_GIT_IDENTITY_PREFIXES)
    )


@functools.cache
def scrubbed_env():
    env = {k: v for k, v in os.environ.items() if not _is_ambient_git_state(k)}
    env["GIT_CONFIG_GLOBAL"] = os.devnull
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    return env


def git(repo, *args):
    completed = subprocess.run(
        ["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@example.test",
         *args],
        capture_output=True, text=True, env=scrubbed_env(),
    )
    if completed.returncode != 0:
        raise AssertionError(f"git {' '.join(args)} failed:{_diag(completed)}")
    return completed.stdout.strip()


def _diag(completed):
    return (f"\n--- exit {completed.returncode} ---\n--- stdout ---\n"
            f"{completed.stdout}\n--- stderr ---\n{completed.stderr}")


def _commit_file(repo, name, message):
    (repo / name).write_text(f"{name}\n")
    git(repo, "add", "--", name)
    git(repo, "commit", "-q", "-m", message)


class EndToEndTests(unittest.TestCase):
    """The real script as a subprocess, against a throwaway repo and the stub.
    Every run passes --host-timeout-ms 1000: budget 0, one round, no sleep."""

    SELECTOR = ("--task-id", "7960")

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="await-merge-landing-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.stub = StubEscalationServer(sse=True,
                                         payloads={"merge_status": {"state": "queued"}})
        self.addCleanup(self.stub.close)
        self.repo, self.sha_b = self._make_repo(self.tmp / "repo")

    def _make_repo(self, repo):
        """main has commit A; `feature` has commit B, not merged."""
        repo.mkdir()
        git(repo, "init", "-q", "-b", "main")
        _commit_file(repo, "a.txt", "A")
        git(repo, "switch", "-q", "-c", "feature")
        _commit_file(repo, "b.txt", "B")
        sha_b = git(repo, "rev-parse", "HEAD")
        git(repo, "switch", "-q", "main")
        (repo / ".mcp.json").write_text(json.dumps(
            {"mcpServers": {"escalation": {"type": "http", "url": self.stub.url}}}))
        return repo, sha_b

    def _spawn(self, argv):
        return subprocess.run(
            argv, capture_output=True, text=True, env=scrubbed_env(), cwd=self.tmp,
            timeout=120,
        )

    def run_tool(self, *args):
        return self._spawn(["python3", str(TOOL_PATH), "--repo", str(self.repo),
                            "--host-timeout-ms", "1000", *args])

    def event(self, completed, exit_code):
        self.assertEqual(completed.returncode, exit_code, _diag(completed))
        lines = [line for line in completed.stdout.splitlines() if line.strip()]
        self.assertEqual(len(lines), 1, _diag(completed))
        return json.loads(lines[0])

    def assert_usage_error(self, completed):
        self.assertEqual(completed.returncode, 2, _diag(completed))
        self.assertEqual(completed.stdout, "", _diag(completed))
        self.assertNotEqual(completed.stderr.strip(), "", _diag(completed))

    def test_unmerged_commit_is_pending_with_a_rearm_command(self):
        event = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 75)
        self.assertEqual(event["verdict"], "PENDING")
        self.assertEqual(event["commit"], self.sha_b)
        self.assertEqual(event["ref"], "main")
        self.assertEqual(event["merge_status"]["state"], "queued")
        self.assertEqual(event["probe_errors"], {})
        self.assertIn("rearm_command", event)
        self.assertEqual(self.stub.calls_to("merge_status"), [{"task_id": "7960"}])

    def test_initialize_identifies_as_await_merge_landing(self):
        self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 75)
        initializes = [r["body"] for r in self.stub.requests
                       if r["body"].get("method") == "initialize"]
        self.assertEqual([body["params"]["clientInfo"]["name"] for body in initializes],
                         ["await-merge-landing"])

    def test_rearm_command_reruns_the_identical_wait(self):
        first = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 75)
        again = self.event(self._spawn(shlex.split(first["rearm_command"])), 75)
        self.assertEqual(again["verdict"], "PENDING")
        self.assertEqual(again["commit"], self.sha_b)
        self.assertEqual(again["rearm_command"], first["rearm_command"])

    def test_merged_commit_is_landed_by_git_ancestry(self):
        git(self.repo, "merge", "-q", "--no-ff", "-m", "merge feature", "feature")
        event = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 0)
        self.assertEqual(event["verdict"], "LANDED")
        self.assertEqual(event["source"], "git_ancestry")
        self.assertNotIn("rearm_command", event)

    def test_branch_commit_is_resolved_once_so_rearm_survives_branch_deletion(self):
        first = self.event(self.run_tool("--commit", "feature", *self.SELECTOR), 75)
        self.assertEqual(first["commit"], self.sha_b)
        git(self.repo, "tag", "keep", "feature")
        git(self.repo, "branch", "-q", "-D", "feature")
        again = self.event(self._spawn(shlex.split(first["rearm_command"])), 75)
        self.assertEqual(again["commit"], self.sha_b)

    def test_request_id_terminal_merge_status_sets_the_exit_code(self):
        for state, verdict, exit_code in (("done", "LANDED", 0),
                                          ("blocked", "BLOCKED", 3),
                                          ("abandoned", "FAILED", 4)):
            with self.subTest(state=state):
                self.stub.payloads["merge_status"] = {"state": state}
                event = self.event(
                    self.run_tool("--commit", self.sha_b, "--request-id", "mr-1"),
                    exit_code)
                self.assertEqual(event["verdict"], verdict)
                self.assertEqual(event["source"], "merge_status")

    def test_task_id_done_for_an_unlanded_commit_is_unattributed(self):
        self.stub.payloads["merge_status"] = {"state": "done", "request_id": "mr-earlier"}
        event = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 5)
        self.assertEqual(event["verdict"], "UNATTRIBUTED")
        self.assertEqual(event["source"], "merge_status")
        self.assertEqual(event["merge_status"]["request_id"], "mr-earlier")
        self.assertNotIn("rearm_command", event)

    def test_malformed_merge_status_reply_is_pending_not_a_crash(self):
        self.stub.payloads["merge_status"] = ["not", "an", "object"]
        event = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR), 75)
        self.assertEqual(event["verdict"], "PENDING")
        self.assertEqual(list(event["probe_errors"]), ["merge_status"])

    def test_escalation_server_down_degrades_to_git_only(self):
        stopped = StubEscalationServer()
        closed_url = stopped.url
        stopped.close()
        event = self.event(self.run_tool("--commit", self.sha_b, *self.SELECTOR,
                                         "--escalation-url", closed_url), 75)
        self.assertEqual(event["verdict"], "PENDING")
        self.assertEqual(list(event["probe_errors"]), ["merge_status"])

    def test_fetch_sees_a_landing_the_local_remote_ref_has_not(self):
        origin, work = self.tmp / "origin.git", self.tmp / "work"
        git(self.tmp, "clone", "-q", "--bare", str(self.repo), str(origin))
        git(self.repo, "remote", "add", "origin", str(origin))
        git(self.repo, "fetch", "-q", "origin")
        git(self.tmp, "clone", "-q", str(origin), str(work))
        git(work, "merge", "-q", "--no-ff", "-m", "merge feature", "origin/feature")
        git(work, "push", "-q", "origin", "main")
        args = ("--commit", self.sha_b, *self.SELECTOR, "--ref", "origin/main")
        stale = self.event(self.run_tool(*args), 75)
        self.assertEqual(stale["verdict"], "PENDING")
        fetched = self.event(self.run_tool(*args, "--fetch", "origin"), 0)
        self.assertEqual(fetched["verdict"], "LANDED")
        self.assertEqual(fetched["source"], "git_ancestry")

    def test_unresolvable_commit_is_a_usage_error(self):
        self.assert_usage_error(self.run_tool("--commit", "deadbeef" * 5, *self.SELECTOR))

    def test_unresolvable_ref_is_a_usage_error(self):
        self.assert_usage_error(self.run_tool("--commit", self.sha_b, *self.SELECTOR,
                                              "--ref", "nosuchref"))

    def test_no_escalation_url_is_a_usage_error(self):
        (self.repo / ".mcp.json").unlink()
        self.assert_usage_error(self.run_tool("--commit", self.sha_b, *self.SELECTOR))

    def test_missing_selector_is_a_usage_error(self):
        self.assert_usage_error(self.run_tool("--commit", self.sha_b))


def _code_lines(path):
    """The lines that are code under the adoption-ratchet manifest's rule: a
    line whose first non-blank character is '#' never counts."""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    return [line for line in lines if not line.lstrip().startswith("#")]


class OneMcpClientRatchetTests(unittest.TestCase):
    """PRD D13 (INV-5): escalation_mcp.McpSession is the one MCP client under
    scripts/, so it is the one module that sends a JSON-RPC initialize."""

    INITIALIZE = re.compile(r"""["']initialize["']""")
    THE_CLIENT = "scripts/escalation_mcp.py"

    def test_escalation_mcp_is_the_only_scripts_module_that_sends_initialize(self):
        senders = [
            path.relative_to(REPO_ROOT).as_posix()
            for path in sorted((REPO_ROOT / "scripts").rglob("*.py"))
            if any(self.INITIALIZE.search(line) for line in _code_lines(path))
        ]
        extra = [sender for sender in senders if sender != self.THE_CLIENT]
        self.assertEqual(senders, [self.THE_CLIENT],
                         f"reach an MCP server through {self.THE_CLIENT}'s McpSession; "
                         f"these modules send their own initialize: {extra}")


if __name__ == "__main__":
    unittest.main()
