"""
vitest_confirm_events.py — builders of the gui vitest confirm reporter's event lines and of the record's
entries, shared by the tests of the gui confirm record (task 12227).

An event line is what gui/vitest-confirm-failed-reporter.ts appends per hook (its docblock is the line
schema's home); an entry is one `{module, test}` item of the record scripts/reify_verify/vitestrecord.py
writes (its docstring is the record schema's home). A change to either schema is made here once.

Imported by tests/infra/test_vitest_confirm_record.py and tests/infra/test_verify_offline_gui_confirm.py.
It imports nothing of reify_verify, since the second of those never does.
"""

import json

A = "src/__tests__/a.test.ts"
B = "src/__tests__/b.test.ts"
C = "src/__tests__/c.test.ts"


def ev(event: str, **fields) -> str:
    """One event line, as the gui vitest reporter writes it."""
    return json.dumps({"v": 1, "event": event, **fields}, separators=(",", ":"))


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
    """One record entry: a test of a module, or the module as a whole (test None)."""
    return {"module": module, "test": test}
