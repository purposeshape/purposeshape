"""knobs — every environment knob verify reads: the gate's own (PRD D1), plus
REIFY_VERIFY_DEBUG, which only the package reads (PRD D8).

Each Knob names its parser. TEXT takes the default for an unset or empty
value; TEXT_UNSET_ONLY keeps an explicit empty value; FLAG_ONE is on exactly
for "1"; FLAG_SET is on for any non-empty value; DURATION takes the default,
with a warning, for a value that is not a duration. A default computed where
the knob is used is a DerivedDefault, and an unset knob with one resolves to
None.

REIFY_PROC_REAPER_DISABLE and REIFY_REAPER_GRACE_SECS are the executor's own
teardown knobs (stepproc.spawn, teardown.tear_down). Not here, because something else
owns them: DF_VERIFY_ROLE (policy.parse_role reads it); DF_VERIFY_TEST_COUNTS
(attestation names it, testcounts.open_tally reads it); DF_VERIFY_UNITS,
DF_VERIFY_UNITS_SESSION and DF_VERIFY_UNITS_ON (dark-factory's session;
testunits.open_units reads them); the knobs only
the shell libs the gate calls read (REIFY_TEST_SEMAPHORE_*, REIFY_CLOCK_HEARTBEAT_SECS);
the host-wide reaper's REIFY_REAPER_* knobs, which only `lib_proc_reaper.sh
reap-orphans` reads, outside verify; and the values verify sets for its children rather than
reads (REIFY_AMBIENT_LD_LIBRARY_PATH, REIFY_RUN_ALL_TIMING_OUT,
REIFY_HEAVY_NEXTEST_FILTER, REIFY_VERIFY_EVENT_LOG, which it passes through or
removes, REIFY_VITEST_TEST_COUNTS, which testcounts sets on each vitest step,
REIFY_VITEST_CONFIRM_EVENTS, which a recording gui vitest step exports to
its reporter, and REIFY_TEST_UNITS_PASS, REIFY_TEST_UNITS_LIMIT_SECS and
REIFY_TEST_UNITS_POLICY, which testunits sets on a nextest run for
.cargo/run-with-occt.sh; the last also on a step that starts infra scripts,
for scripts/run-test-unit.sh).

It imports nothing from the package: scripts/verify.py's PRD D8 boundary
imports it before cli, outside the boundary's try.
"""

import re
from collections import Counter
from collections.abc import Mapping
from dataclasses import dataclass
from enum import Enum


class Parser(Enum):
    DURATION = "duration"
    TEXT = "text"
    TEXT_UNSET_ONLY = "text-unset-only"
    FLAG_ONE = "flag-one"
    FLAG_SET = "flag-set"


_DURATION = re.compile(r"[0-9]+[smhd]?", re.ASCII)


_DURATION_UNIT_SECS = {"": 1, "s": 1, "m": 60, "h": 3600, "d": 86400}


def is_duration(text: str) -> bool:
    return _DURATION.fullmatch(text) is not None


def duration_secs(text: str) -> int:
    """The seconds of a duration, for a wait verify makes itself and a limit it names; `timeout` reads the others."""
    digits = text.rstrip("smhd")
    return int(digits) * _DURATION_UNIT_SECS[text[len(digits):]]


@dataclass(frozen=True)
class DerivedDefault:
    description: str


@dataclass(frozen=True)
class Knob:
    name: str
    parser: Parser
    default: str | DerivedDefault
    meaning: str

    def __post_init__(self):
        if self.parser is Parser.DURATION and not (
            isinstance(self.default, str) and is_duration(self.default)
        ):
            raise ValueError(
                f"knob {self.name}: default {self.default!r} is not a duration"
            )


@dataclass(frozen=True)
class Resolution:
    value: str | bool | None
    warning: str | None = None


def resolve(knob: Knob, env: Mapping[str, str], default: str | None = None) -> Resolution:
    """The knob's value under `env`; `default` replaces the knob's own default."""
    fallback = knob.default if default is None else default
    if isinstance(fallback, DerivedDefault):
        fallback = None
    raw = env.get(knob.name)
    match knob.parser:
        case Parser.TEXT_UNSET_ONLY:
            return Resolution(fallback if raw is None else raw)
        case Parser.DURATION if raw and not is_duration(raw):
            return Resolution(
                fallback,
                f"verify.sh: WARNING: invalid {knob.name}={raw}; using default {fallback}",
            )
        case Parser.FLAG_ONE:
            return Resolution((raw or fallback) == "1")
        case Parser.FLAG_SET:
            return Resolution(bool(raw or fallback))
        case _:
            return Resolution(raw or fallback)


TEST_TIMEOUT = Knob(
    "REIFY_VERIFY_TEST_TIMEOUT", Parser.DURATION, "60m",
    "outer wall of the debug (--workspace) cargo nextest pass's test run, its build and listing excluded; "
    "a role's test_wall_default replaces this default",
)
TEST_TIMEOUT_RELEASE = Knob(
    "REIFY_VERIFY_TEST_TIMEOUT_RELEASE", Parser.DURATION, "90m",
    "outer wall of the release cargo nextest pass's test run, its build and listing excluded; "
    "a role's test_wall_default replaces this default",
)
TEST_BUILD_TIMEOUT = Knob(
    "REIFY_VERIFY_TEST_BUILD_TIMEOUT", Parser.DURATION, "60m",
    "outer wall of the debug nextest pass's build (scripts/build-test-programs.py); "
    "a role's test_wall_default replaces this default",
)
TEST_BUILD_TIMEOUT_RELEASE = Knob(
    "REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE", Parser.DURATION, "60m",
    "outer wall of the release nextest pass's build (scripts/build-test-programs.py); "
    "a role's test_wall_default replaces this default",
)
GUI_FEATURE_TEST_BUILD_TIMEOUT = Knob(
    "REIFY_VERIFY_GUI_FEATURE_TEST_BUILD_TIMEOUT", Parser.DURATION, "45m",
    "outer wall of the gui-feature test pass's build (scripts/build-test-programs.py, "
    "-p reify-gui --features gui); no role replaces it",
)
TEST_LIST_TIMEOUT = Knob(
    "REIFY_VERIFY_TEST_LIST_TIMEOUT", Parser.DURATION, "10m",
    "outer wall of every nextest pass's listing (cargo nextest list --binaries-metadata), "
    "sized to the listing, not to a role's run budget; no role replaces it",
)
PREBUILD_TIMEOUT = Knob(
    "REIFY_VERIFY_PREBUILD_TIMEOUT", Parser.DURATION, "45m",
    "outer wall of each merge-path release pre-build (cargo build --release -p reify-audit / -p reify-cli)",
)
CLIPPY_TIMEOUT = Knob(
    "REIFY_VERIFY_CLIPPY_TIMEOUT", Parser.DURATION, "45m",
    "outer wall of both cargo clippy passes, the workspace pass and the gui-feature pass",
)
GUI_FEATURE_TEST_TIMEOUT = Knob(
    "REIFY_VERIFY_GUI_FEATURE_TEST_TIMEOUT", Parser.DURATION, "45m",
    "outer wall of the gui-feature test pass's test run (-p reify-gui --features gui), "
    "its build and listing excluded",
)
CHECK_TIMEOUT = Knob(
    "REIFY_VERIFY_CHECK_TIMEOUT", Parser.DURATION, "30m",
    "outer wall of cargo check --workspace --tests",
)

PSI_GATE_THRESHOLD = Knob(
    "REIFY_PSI_GATE_THRESHOLD", Parser.TEXT, "50",
    "psi-gate CPU avg10 % ceiling; dispatch waits until pressure is below it",
)
PSI_GATE_WINDOW = Knob(
    "REIFY_PSI_GATE_WINDOW", Parser.TEXT, "20",
    "psi-gate minimum seconds between dispatches",
)
PSI_GATE_MAX_WAIT = Knob(
    "REIFY_PSI_GATE_MAX_WAIT", Parser.TEXT, "unlimited",
    "psi-gate give-up seconds, or unlimited for a continuous clock-stopped hold; a finite value exits 75",
)
PSI_GATE_POLL = Knob(
    "REIFY_PSI_GATE_POLL", Parser.TEXT, "5",
    "psi-gate recheck interval in seconds",
)
PSI_GATE_PROC_PATH = Knob(
    "REIFY_PSI_GATE_PROC_PATH", Parser.TEXT, "@own-slice",
    "psi-gate CPU PSI source: a pressure file, or @own-slice for the project slice's cpu.pressure "
    "(the host /proc/pressure/cpu plus one WARNING when the process is under no df-*.slice)",
)
PSI_GATE_DISPATCH_FILE = Knob(
    "REIFY_PSI_GATE_DISPATCH_FILE", Parser.TEXT, "/tmp/reify-verify-last-dispatch",
    "psi-gate shared dispatch timestamp file",
)
PSI_GATE_DISABLE = Knob(
    "REIFY_PSI_GATE_DISABLE", Parser.TEXT, "",
    "psi-gate break-glass: 1 bypasses the gate entirely",
)
PSI_GATE_MEM_PROC_PATH = Knob(
    "REIFY_PSI_GATE_MEM_PROC_PATH", Parser.TEXT, "/proc/pressure/memory",
    "psi-gate memory PSI source (testability knob)",
)
PSI_GATE_MEM_FULL_THRESHOLD = Knob(
    "REIFY_PSI_GATE_MEM_FULL_THRESHOLD", Parser.TEXT_UNSET_ONLY, "10",
    "psi-gate memfull avg10 % ceiling; an explicit empty value turns the memory dimension off",
)
PSI_GATE_MEM_SOME_THRESHOLD = Knob(
    "REIFY_PSI_GATE_MEM_SOME_THRESHOLD", Parser.TEXT, "",
    "psi-gate memsome avg10 % ceiling; empty is off",
)

COMPILE_GATE_THRESHOLD = Knob(
    "REIFY_COMPILE_GATE_THRESHOLD", Parser.TEXT, "85",
    "compile-gate CPU avg10 % ceiling for compile admission",
)
COMPILE_GATE_MAX_WAIT = Knob(
    "REIFY_COMPILE_GATE_MAX_WAIT", Parser.TEXT, "300",
    "compile-gate fallback wait, inoperative for the hold (task 4920)",
)
COMPILE_GATE_POLL = Knob(
    "REIFY_COMPILE_GATE_POLL", Parser.TEXT, "5",
    "compile-gate recheck interval in seconds",
)
COMPILE_GATE_PROC_PATH = Knob(
    "REIFY_COMPILE_GATE_PROC_PATH", Parser.TEXT, "@own-slice",
    "compile-gate CPU PSI source: a pressure file, or @own-slice for the project slice's cpu.pressure "
    "(the host /proc/pressure/cpu plus one WARNING when the process is under no df-*.slice)",
)
COMPILE_GATE_DISABLE = Knob(
    "REIFY_COMPILE_GATE_DISABLE", Parser.TEXT, "",
    "compile-gate break-glass: 1 bypasses the gate entirely",
)
COMPILE_GATE_MEM_PROC_PATH = Knob(
    "REIFY_COMPILE_GATE_MEM_PROC_PATH", Parser.TEXT, "/proc/pressure/memory",
    "compile-gate memory PSI source (testability knob)",
)
COMPILE_GATE_MEM_FULL_THRESHOLD = Knob(
    "REIFY_COMPILE_GATE_MEM_FULL_THRESHOLD", Parser.TEXT_UNSET_ONLY, "10",
    "compile-gate memfull avg10 % ceiling; an explicit empty value turns the memory dimension off",
)
COMPILE_GATE_MEM_SOME_THRESHOLD = Knob(
    "REIFY_COMPILE_GATE_MEM_SOME_THRESHOLD", Parser.TEXT, "",
    "compile-gate memsome avg10 % ceiling; empty is off",
)

GATE_EXCLUDE_HEAVY = Knob(
    "REIFY_GATE_EXCLUDE_HEAVY", Parser.FLAG_ONE, "",
    "exactly 1: task and merge nextest passes exclude the heavy filterset",
)
RELEASE_DELTA_SKIP = Knob(
    "REIFY_RELEASE_DELTA_SKIP", Parser.FLAG_ONE, "0",
    "exactly 1: a merge may skip its release pass when the delta cannot change release behaviour",
)

JOBSERVER_TASK_FIFO = Knob(
    "REIFY_JOBSERVER_TASK_FIFO", Parser.TEXT, "/tmp/reify-jobserver-task",
    "jobserver FIFO for the task pool (task and background roles)",
)
JOBSERVER_MERGE_FIFO = Knob(
    "REIFY_JOBSERVER_MERGE_FIFO", Parser.TEXT, "/tmp/reify-jobserver-merge",
    "jobserver FIFO for the merge pool",
)
JOBSERVER_SKIP_LIVENESS_PROBE = Knob(
    "REIFY_JOBSERVER_SKIP_LIVENESS_PROBE", Parser.FLAG_ONE, "",
    "exactly 1: adopt an existing FIFO without probing its owner (break-glass)",
)

NEXTEST_PROBE_RETRY_SLEEP = Knob(
    "REIFY_NEXTEST_PROBE_RETRY_SLEEP", Parser.TEXT, "2",
    "seconds between cargo nextest --version availability probe retries",
)

RETRY_SCOPE = Knob(
    "REIFY_VERIFY_RETRY_SCOPE", Parser.TEXT, "",
    "failed_only narrows a merge retry to the did-not-pass tests; anything else runs everything",
)
RETRY_NEXTEST_FILTER_FILE = Knob(
    "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE", Parser.TEXT, "",
    "newline-delimited exact nextest test ids a failed_only retry runs",
)
RETRY_NEXTEST_FILTER_FILE_DEBUG = Knob(
    "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE_DEBUG", Parser.TEXT,
    DerivedDefault("REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE"),
    "the debug pass's own retry filter file",
)
RETRY_NEXTEST_FILTER_FILE_RELEASE = Knob(
    "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE_RELEASE", Parser.TEXT,
    DerivedDefault("REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE"),
    "the release pass's own retry filter file",
)
RETRY_TREE_OID = Knob(
    "REIFY_VERIFY_RETRY_TREE_OID", Parser.TEXT, "",
    "the tree a retry targets; must equal the attempt-0 sidecar's tree_oid",
)
RETRY_MAX_SUBSET = Knob(
    "REIFY_VERIFY_RETRY_MAX_SUBSET", Parser.TEXT, "5000",
    "largest retry subset accepted; a larger one is refused as a construction bug",
)
ATTEMPT_SIDECAR = Knob(
    "REIFY_VERIFY_ATTEMPT_SIDECAR", Parser.TEXT, "target/reify-verify-attempt.json",
    "attempt-0 sidecar recording the tree a merge built from",
)

CONFIRM_MANIFEST_DEBUG = Knob(
    "REIFY_VERIFY_CONFIRM_MANIFEST_DEBUG", Parser.TEXT, "target/reify-confirm-failed-debug.txt",
    "failing debug test ids a recording run wrote, for --confirm-failed",
)
CONFIRM_MANIFEST_RELEASE = Knob(
    "REIFY_VERIFY_CONFIRM_MANIFEST_RELEASE", Parser.TEXT, "target/reify-confirm-failed-release.txt",
    "failing release test ids a recording run wrote, for --confirm-failed",
)
CONFIRM_SIDECAR_DEBUG = Knob(
    "REIFY_VERIFY_CONFIRM_SIDECAR_DEBUG", Parser.TEXT, "target/reify-confirm-failed-debug.json",
    "tree OID the debug manifest was recorded against",
)
CONFIRM_SIDECAR_RELEASE = Knob(
    "REIFY_VERIFY_CONFIRM_SIDECAR_RELEASE", Parser.TEXT, "target/reify-confirm-failed-release.json",
    "tree OID the release manifest was recorded against",
)
CONFIRM_RECORD_GUI = Knob(
    "REIFY_VERIFY_CONFIRM_RECORD_GUI", Parser.TEXT, "target/reify-confirm-failed-gui.json",
    "failing gui vitest tests and the step's exit a recording run wrote, for --confirm-failed",
)
CONFIRM_EVENTS_GUI = Knob(
    "REIFY_VERIFY_CONFIRM_EVENTS_GUI", Parser.TEXT, "target/reify-confirm-gui-events.jsonl",
    "event stream the gui vitest reporter appends during a recording run",
)
CONFIRM_REPORT_TEST_SEAM = Knob(
    "REIFY_VERIFY_CONFIRM_JUNIT", Parser.TEXT,
    DerivedDefault("<repo root>/target/nextest/default/<nextest.CONFIRM_REPORT_NAME>, composed by nextest.confirm_report"),
    "test seam: the path verify's readers take nextest's JUnit report from; it never moves where nextest writes",
)
CONFIRM_LOG = Knob(
    "REIFY_VERIFY_CONFIRM_LOG", Parser.TEXT,
    DerivedDefault("<repo root>/target/reify-confirm-failed.log"),
    "private log that takes every --confirm-failed diagnostic",
)
CONFIRM_OUTCOME = Knob(
    "REIFY_VERIFY_CONFIRM_OUTCOME", Parser.TEXT, "target/reify-confirm-failed-outcome.json",
    "--confirm-failed's structured answer: the recorded ids it reproduced, cleared and left inconclusive",
)
CONFIRM_DETECT_RECORD = Knob(
    "REIFY_VERIFY_CONFIRM_DETECT_RECORD", Parser.TEXT, "target/reify-confirm-failed-detect.json",
    "a recording test run's verdict, its tree, exit status and failing steps, which --confirm-failed reads "
    "when no leg recorded an id",
)
NEXTEST_CONFIG = Knob(
    "REIFY_VERIFY_NEXTEST_CONFIG", Parser.TEXT, "",
    "nextest config file to use instead of generating one",
)

AFFECTED_CRATES_OVERRIDE = Knob(
    "REIFY_AFFECTED_CRATES_OVERRIDE", Parser.TEXT, "",
    "crate list used verbatim as the staged/branch affected-crate closure",
)
GUI_RETRY_SPECS = Knob(
    "REIFY_GUI_RETRY_SPECS", Parser.TEXT, "",
    "vitest spec subset a retry re-runs; forces the gui vitest lane on",
)
INFRA_SUITE_ACTIVE = Knob(
    "REIFY_INFRA_SUITE_ACTIVE", Parser.FLAG_SET, "",
    "non-empty when verify runs nested in an infra suite; the plan then omits the infra pool steps",
)
RUN_ALL_MEMBER_SUBSET = Knob(
    "REIFY_RUN_ALL_MEMBER_SUBSET", Parser.TEXT, "",
    "run_all.sh members a retry re-runs",
)

BACKGROUND_SWEEP_LEDGER = Knob(
    "REIFY_BACKGROUND_SWEEP_LEDGER", Parser.TEXT,
    DerivedDefault("<main checkout>/data/orchestrator/verify-background-sweeps.jsonl"),
    "where a completed background run appends its verdict record",
)
LEDGER_DIR = Knob(
    "REIFY_VERIFY_LEDGER_DIR", Parser.TEXT,
    DerivedDefault("<main checkout>/data/verify-logs, refused beneath an infra suite"),
    "where a top-level executed run appends its instrumentation record",
)
LEDGER_LANE_DIR = Knob(
    "REIFY_VERIFY_LEDGER_LANE_DIR", Parser.TEXT, DerivedDefault("<repo root>"),
    "the lane whose seed stamp the instrumentation record reads",
)
RUN_ID = Knob(
    "REIFY_VERIFY_RUN_ID", Parser.TEXT, "",
    "a recording run's id; a run that inherits one is nested and records nothing",
)

TEST_UNITS_CALL_SECS = Knob(
    "REIFY_TEST_UNITS_CALL_SECS", Parser.DURATION, "120",
    "how long a begin or open call of the test-unit cache may take before it counts as late and everything "
    "is built and run (dark-factory's open_pass.CALL_DEADLINE_SECONDS)",
)
TEST_UNITS_CLOSE_SECS = Knob(
    "REIFY_TEST_UNITS_CLOSE_SECS", Parser.DURATION, "300",
    "how long the run's one close call of the test-unit cache may take to finish its report",
)

PROC_REAPER_DISABLE = Knob(
    "REIFY_PROC_REAPER_DISABLE", Parser.FLAG_ONE, "",
    "exactly 1 (break-glass): every step runs in verify's own process group and is never torn down",
)
REAPER_GRACE_SECS = Knob(
    "REIFY_REAPER_GRACE_SECS", Parser.TEXT, "10",
    "seconds teardown waits between TERM and KILL; a value that is not a number means no wait",
)

DEBUG = Knob(
    "REIFY_VERIFY_DEBUG", Parser.FLAG_ONE, "",
    "exactly 1: an internal Python error also prints its traceback to stderr",
)


def _defined_knobs(namespace: Mapping[str, object]) -> tuple[Knob, ...]:
    """Every Knob constant in `namespace`, in definition order."""
    return tuple(value for value in namespace.values() if isinstance(value, Knob))


KNOBS: tuple[Knob, ...] = _defined_knobs(globals())


def _check_unique_names(knobs: tuple[Knob, ...]) -> None:
    counts = Counter(knob.name for knob in knobs)
    duplicates = sorted(name for name, count in counts.items() if count > 1)
    if duplicates:
        raise ValueError(f"duplicate knob names in KNOBS: {', '.join(duplicates)}")


_check_unique_names(KNOBS)
