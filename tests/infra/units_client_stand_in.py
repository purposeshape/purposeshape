"""
units_client_stand_in.py — a stand-in for dark-factory's test-unit cache client, `$DF_VERIFY_UNITS`, for the
members that drive reify's side of its contract (task 12929; dark-factory
plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4). The gate needs no dark-factory code to run them.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it, and the members import it via the
sys.path idiom. It knows the client's four calls and nothing of verify's plan.

StandIn(directory) writes an executable client and a session directory under `directory`; `env` is the three
variables a session hands its command. Each call the client gets is one Call in `calls()`, in the order made:
its argv, cwd, session id, monotonic start time and the environment it was started with. What a call does is
canned per call name, before or between calls:

- begin and open answer as dark-factory does in log mode, naming every program of the document they are given
  to build and none left out. After leaves_out({program: tests}), begin leaves out those of its document's
  programs, and the next open names in left_out each one that its own document does not hold as built;
- run drops every DF_VERIFY_UNITS* variable and execs the words after `--`, so its status is the test's. After
  replays() it exits 0 without starting the test, and after refuses_to_run(status) it exits `status` without
  starting it;
- close prints one line per `run` call.
- answers(call, ...) replaces any call's behaviour: its stdout, stderr and status, or a hang until killed, which
  can first write executor_harness's handshake to a FIFO. A "\\udcff" in either text (os.fsdecode's form of a
  byte that is no UTF-8) leaves the client as that raw byte.

Stdlib only; the client is a Python script run by this interpreter with -I -B.
"""

import json
import sys
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path

CLIENT_VARIABLE = "DF_VERIFY_UNITS"
SESSION_VARIABLE = "DF_VERIFY_UNITS_SESSION"
ON_VARIABLE = "DF_VERIFY_UNITS_ON"
SESSION_VARIABLES = (CLIENT_VARIABLE, SESSION_VARIABLE, ON_VARIABLE)
CALLS = ("begin", "open", "run", "close")
BUILD_SCHEMA = "df.verify-build/1"

_CLIENT = r'''
import json, os, sys, time

VARIABLE = "DF_VERIFY_UNITS"
CALLS_FILE, LEFT_FILE, LEAVES_FILE = "calls.jsonl", "left-by-begin.json", "leaves-out.json"

started = time.monotonic_ns()
with open("/proc/self/environ", "rb") as handle:
    raw = [entry.split(b"=", 1) for entry in handle.read().split(b"\0") if b"=" in entry]
env = {os.fsdecode(name): os.fsdecode(value) for name, value in raw}
session = env.get(VARIABLE + "_SESSION") or sys.exit("stand-in: no session")
argv = sys.argv[1:]
call = argv[0] if argv else ""


def path(name):
    return os.path.join(session, name)


def read(name, otherwise):
    try:
        with open(path(name), encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        return otherwise


def write(name, data):
    with open(path(name), "w", encoding="utf-8") as handle:
        json.dump(data, handle)


def document():
    with open(argv[argv.index("--programs") + 1], encoding="utf-8") as handle:
        return [entry["program"] for entry in json.load(handle)["programs"]]


def answer(build, left_out):
    print(json.dumps({
        "schema": "df.verify-build/1", "build": build,
        "left_out": [{"program": name, "tests": tests} for name, tests in left_out.items()],
        "would_leave_out": [],
    }))


line = json.dumps({"argv": argv, "cwd": os.getcwd(), "sid": os.getsid(0), "started": started, "env": env}) + "\n"
log = os.open(path(CALLS_FILE), os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
os.write(log, line.encode("utf-8"))
os.close(log)

def say(fd, text):
    os.write(fd, text.encode("utf-8", "surrogateescape"))


canned = read(f"{call}.json", {})
say(2, canned.get("stderr", ""))
if canned.get("hang"):
    if canned["fifo"]:
        with open(canned["fifo"], "w", encoding="utf-8") as handle:
            print(os.getpid(), os.getsid(0), os.getpgid(0), file=handle)
    time.sleep(3600)
if canned.get("stdout") is not None:
    say(1, canned["stdout"])
    sys.exit(canned["status"])
if canned.get("status") or canned.get("replay"):
    sys.exit(canned["status"])

if call == "begin":
    leaves, named = read(LEAVES_FILE, {}), document()
    left = {name: leaves[name] for name in named if name in leaves}
    write(LEFT_FILE, left)
    answer([name for name in named if name not in left], left)
elif call == "open":
    left, built = read(LEFT_FILE, {}), document()
    write(LEFT_FILE, {})
    answer(built, {name: tests for name, tests in left.items() if name not in built})
elif call == "run":
    words = argv[argv.index("--") + 1:]
    try:
        os.execvpe(words[0], words, {name: value for name, value in env.items() if not name.startswith(VARIABLE)})
    except OSError as error:
        sys.exit(f"stand-in: cannot start {words[0]}: {error}")
elif call == "close":
    with open(path(CALLS_FILE), encoding="utf-8") as handle:
        made = [json.loads(entry)["argv"] for entry in handle]
    for words in made:
        if words[0] == "run":
            print(f"{words[words.index('--unit') + 1]}: run no_recording")
else:
    sys.exit(f"stand-in: no call {call!r}")
'''


@dataclass(frozen=True)
class Call:
    """One call the client got: its words, its cwd, its session id, when it started and its environment."""

    argv: tuple[str, ...]
    cwd: str
    sid: int
    started: int
    env: Mapping[str, str]

    @property
    def name(self) -> str:
        return self.argv[0]

    def value(self, option: str) -> str:
        """The word after `option`, which precedes any `--`."""
        own = self.argv[: self.argv.index("--")] if "--" in self.argv else self.argv
        return own[own.index(option) + 1]


def build_answer(build: Iterable[str], left_out: Mapping[str, Iterable[str]] | None = None, would=()) -> dict:
    """A df.verify-build/1 document: begin's or open's answer."""
    return {
        "schema": BUILD_SCHEMA,
        "build": list(build),
        "left_out": [{"program": name, "tests": list(tests)} for name, tests in (left_out or {}).items()],
        "would_leave_out": [{"program": name, "tests": []} for name in would],
    }


class StandIn:
    """A client executable and the session it answers in, both under `directory`; `on` is the classes on."""

    def __init__(self, directory: Path, on: Iterable[str] = ()):
        self.client = directory / "units-client"
        self.session = directory / "session"
        self.session.mkdir(parents=True)
        self.client.write_text(f"#!{sys.executable} -IB\n{_CLIENT}", encoding="utf-8")
        self.client.chmod(0o755)
        self.env = {
            CLIENT_VARIABLE: str(self.client),
            SESSION_VARIABLE: str(self.session),
            ON_VARIABLE: ",".join(on),
        }

    def answers(
        self,
        call: str,
        stdout: str | dict | None = None,
        status: int = 0,
        stderr: str = "",
        hang: bool = False,
        fifo: Path | None = None,
    ) -> None:
        """Every later `call` prints `stdout` (a dict as JSON) and `stderr` and exits `status`, or hangs, once it
        has written `<pid> <sid> <pgid>` to `fifo` when that is given."""
        if call not in CALLS:
            raise ValueError(f"StandIn.answers: no call {call!r}")
        text = json.dumps(stdout) if isinstance(stdout, dict) else stdout
        behaviour = {"stdout": text, "status": status, "stderr": stderr, "hang": hang, "fifo": fifo and str(fifo)}
        self._can(call, behaviour)

    def leaves_out(self, tests_by_program: Mapping[str, Iterable[str]]) -> None:
        """Every later begin leaves these programs out of its document's, each with its tests."""
        named = {name: list(tests) for name, tests in tests_by_program.items()}
        (self.session / "leaves-out.json").write_text(json.dumps(named), encoding="utf-8")

    def replays(self) -> None:
        """Every later run exits 0 without starting the test."""
        self._can("run", {"status": 0, "replay": True})

    def refuses_to_run(self, status: int) -> None:
        """Every later run exits `status`, not 0, without starting the test."""
        self._can("run", {"status": status})

    def _can(self, call: str, behaviour: dict) -> None:
        (self.session / f"{call}.json").write_text(json.dumps(behaviour), encoding="utf-8")

    def calls(self, name: str | None = None) -> tuple[Call, ...]:
        """The calls made so far, in order; those of one name when `name` is given."""
        try:
            lines = (self.session / "calls.jsonl").read_text(encoding="utf-8").splitlines()
        except FileNotFoundError:
            return ()
        made = tuple(Call(**{**raw, "argv": tuple(raw["argv"])}) for raw in map(json.loads, lines))
        return tuple(call for call in made if name in (None, call.name))
