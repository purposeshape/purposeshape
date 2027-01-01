"""execute — one gate invocation run: its plan's steps dispatched by kind, in order, stopping at the first failure,
except that a step deferring its failure lets the run go on (PRD D10).

run plans through build.plan_or_refused in execute mode. A refusal prints its
lines and returns its code. Otherwise the planning diagnostics go to fd 2 and
the retry marker to stdout, then each step runs under the plan's step
environment:

- CARGO, TOOL and BUILTIN: `verify.sh: + <render>` in one write to fd 2, the
  render run through stepproc, and on a non-zero status
  `verify.sh: FAILED (exit N): <render>`, which ends the run with N;
- SENTINEL, with no echo: an acquire starts a holder (holder.Holder) and
  waits until it holds the test-run slot, or ends the run with
  `verify.sh: FAILED (exit N): test-run semaphore acquire`; a release lets
  the slot go and never fails; a pass's begin and open are the calls of
  testunits, which verify's own process makes. A begin never fails. An open
  that has to build the pass again runs the plan's own build step for it,
  echoed and reported as any step, and that build's failure is its own; one
  that cannot put the pass's files back for it fails with a FAILED line;
- MAIN_SHELL, echoed: the node lane's start runs render.node_lane_command in
  the background, its stdin /dev/null, and goes on; its join waits for the
  lane and fails as a rendered step does, naming the join.

A step that defers its failure (Step.defers_failure: a test pass or a
node-lane step of a role that does not fail fast) does not end the run: its
status is held and every later step still runs, so a red gui vitest step
skips neither heavy pass and a red pass skips no later step. A step that does
not defer still ends the run when it fails. Either way the run's status is
its first failure's, held or not; a run that reaches its end returns its
first held failure, and the cleanup lets the slot go. Each failing step still
prints its own FAILED line, and a held failure prints no `all checks passed`.

Only step.kind and the step's record route a step; no text of its render
does.

run installs TERM, INT and HUP handlers before planning (SignalGate). The
first signal raises Signalled wherever the run is, and the run returns
128+N; a signal arriving while the plan is made, or while a step, the lane
or the holder is spawned, waits until the nextest config the plan generated
or that child is registered, so the cleanup knows each of them. Planning
takes seconds, so a signal is never deferred for long. The cleanup runs once on every way out, signals then doing
nothing: the node lane, if still unjoined, and a step still running are torn
down (teardown), lane first; then a held slot is released or a holder still
acquiring abandoned; then the run records are written, each carrying the
run's status: the background verdict (sweep), the detect record a recording
test run leaves for --confirm-failed (detectrecord, opened before planning,
so a refusal replaces it too) and the instrumentation journal's record
(journal), which also says what the test-unit cache did with each pass's
tests; then the test-count tally's scratch dir is removed; and a nextest
config the plan generated is removed, though a caller's never is. Any other
exception is raised again after the cleanup.

The test-unit cache's close (testunits) is made once on every way out, when
every test has ended. A run that executed every step makes it right after
the last, its lane joined and its status printed; that close may take
minutes, and a signal during it ends the run like any other, so the records
are written at once. On any other way out the cleanup makes it, after the
teardown: a run that ended by itself, by a failure or a refusal, closes
before its records, which then hold its counts, and a signalled one last,
since whoever sent the signal may send KILL seconds later; its record says
that they are missing. In either order, what the first raises does not
skip the second.

Each step runs under the journal's env for it, with the tally's additions
(testcounts) and, for a pass's run alone, the test-unit cache's session
(testunits), and the journal and the tally note each step's start and end,
the detect record each step's failure. Only a run that executed every step
attests its test counts, held failures included, and for an empty plan;
never on an early stop, a refusal or a signal. It attests after the close,
whose report holds the tests of the programs a pass went without. Importing
this module installs no handler and creates nothing.
"""

import signal
import subprocess
import sys
from collections.abc import Mapping
from functools import partial
from pathlib import Path

from reify_verify import build, detectrecord, render, stepproc, teardown
from reify_verify.detectrecord import NoRecorder, Recorder
from reify_verify.diagnostics import emit
from reify_verify.holder import Holder
from reify_verify.invocation import Invocation
from reify_verify.journal import Journal, NoJournal, RunFacts, open_journal
from reify_verify.journalplan import JournalStep
from reify_verify.nextest import NextestConfig
from reify_verify.plan import (
    Execution,
    NodeLaneJoin,
    NodeLaneStart,
    Plan,
    Refused,
    SemaphoreAcquire,
    SemaphoreRelease,
    Step,
    StepKind,
    TestUnitsBegin,
    TestUnitsOpen,
    pass_build,
)
from reify_verify.policy import ROLE_TABLE
from reify_verify.sweep import BackgroundVerdict, background_verdict
from reify_verify.testcounts import NoTally, TestTally, open_tally
from reify_verify.testunits import NoTestUnits, TestUnits, open_units

HANDLED_SIGNALS = (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)
ACQUIRE_FAILED = "verify.sh: FAILED (exit {status}): test-run semaphore acquire"
INTERNAL_ERROR = 1


def run(invocation: Invocation, env: dict[str, str], repo_root: Path, started_at: float) -> int:
    """The exit status of running the invocation's plan; started_at is when verify started.

    The cleanup's first statement closes the gate with a plain store, which
    runs no signal handler before it, so no signal can cut the cleanup short.
    """
    gate = SignalGate.install()
    state = RunState()
    status = INTERNAL_ERROR
    signal_name = ""
    try:
        status = _plan_and_run(invocation, env, repo_root, started_at, gate, state)
    except Signalled as signalled:
        status = signalled.status
        signal_name = signalled.signal_name
    finally:
        gate.closed = True
        state.clean_up(status, signal_name)
    return status


class Signalled(BaseException):
    """The TERM, INT or HUP that ends the run; a BaseException, so no `except Exception` swallows it."""

    def __init__(self, signum: int):
        super().__init__(signal.Signals(signum).name)
        self.status = stepproc.SIGNALLED + signum
        self.signal_name = signal.Signals(signum).name.removeprefix("SIG")


class SignalGate:
    """The run's TERM, INT and HUP handler: the first signal raises Signalled, and the gate closes.

    Inside `with gate:` a signal is only recorded, and leaving the block
    raises it, so a child spawned and registered there is never lost. Once
    closed, by a Signalled or by the run's cleanup, a signal does nothing; the
    handler stays a Python handler rather than SIG_IGN, which a child would
    inherit.
    """

    def __init__(self):
        self.closed = False
        self._deferring = False
        self._pending: int | None = None

    @classmethod
    def install(cls) -> "SignalGate":
        gate = cls()
        for signum in HANDLED_SIGNALS:
            signal.signal(signum, gate._handle)
        return gate

    def __enter__(self) -> "SignalGate":
        self._deferring = True
        return self

    def __exit__(self, *_exc) -> bool:
        self._deferring = False
        self._raise_pending()
        return False

    def _handle(self, signum: int, _frame) -> None:
        if self.closed:
            return
        if self._pending is None:
            self._pending = signum
        if not self._deferring:
            self._raise_pending()

    def _raise_pending(self) -> None:
        if self._pending is not None and not self.closed:
            self.closed = True
            raise Signalled(self._pending)


class RunState:
    """What a run's cleanup must finish: its live processes, its records and the nextest config its plan generated."""

    def __init__(self):
        self.config: NextestConfig | None = None
        self.live: Live | None = None
        self.verdict: BackgroundVerdict | None = None
        self.journal: Journal | NoJournal | None = None
        self.tally: TestTally | NoTally | None = None
        self.detect: Recorder | NoRecorder | None = None
        self.units: TestUnits | NoTestUnits = NoTestUnits()

    def clean_up(self, status: int, signal_name: str):
        """Tear down and release the live processes, then end the test-unit cache's session, unless the run has,
        and finish the run's records and temporary files: in that order, or the other way round after a signal,
        which leaves no time to wait for the session. `signal_name` is the INT, TERM or HUP that ended the run,
        else ""."""
        if self.live is not None:
            self.live.close()
        close, finish = self.units.close, partial(self._finish, status, signal_name)
        first, then = (finish, close) if signal_name else (close, finish)
        try:
            first()
        finally:
            then()

    def _finish(self, status: int, signal_name: str):
        """Write the run records with `status`, remove the test-count tally's scratch dir, then remove a generated
        nextest config."""
        if self.verdict is not None:
            self.verdict.record(status)
        if self.detect is not None:
            self.detect.record(status)
        if self.journal is not None:
            self.journal.units_counted(self.units.counts_by_step())
            self.journal.finalize(status, signal_name)
        if self.tally is not None:
            self.tally.close()
        if self.config is not None:
            self.config.discard()


def _plan_and_run(
    invocation: Invocation,
    env: dict[str, str],
    repo_root: Path,
    started_at: float,
    gate: SignalGate,
    state: RunState,
) -> int:
    state.units = open_units(env, repo_root, gate)
    with gate:
        state.detect = _detect_recorder(invocation, env, repo_root)
        planned = build.plan_or_refused(invocation, env, repo_root)
        if not isinstance(planned, Refused):
            state.config = planned.nextest_config
    if isinstance(planned, Refused):
        emit(planned.lines)
        return planned.exit_code
    steps_env = planned.step_env.steps
    state.verdict = background_verdict(planned.plan.header, steps_env, repo_root)
    with gate:
        state.journal = open_journal(
            tuple(JournalStep(render.render_step(step), step.phase) for step in planned.plan.steps),
            _run_facts(planned, env, started_at),
            steps_env,
            repo_root,
        )
        state.tally = open_tally(env, repo_root, journaled=isinstance(state.journal, Journal))
    state.live = Live(gate, steps_env, repo_root, ROLE_TABLE[invocation.role].admission_exempt)
    return _run_plan(planned, state.live, state.journal, state.tally, state.detect, state.units)


def _detect_recorder(invocation: Invocation, env: Mapping[str, str], repo_root: Path) -> Recorder | NoRecorder:
    """The run's detect record: kept by a run of a role that records confirm manifests and runs the test
    family, so a lint run never replaces a test run's verdict."""
    if ROLE_TABLE[invocation.role].records_confirm_manifest and build.Families.of(invocation.action).test:
        return detectrecord.open_recorder(env, repo_root)
    return NoRecorder()


def _run_facts(planned: build.Planned, env: Mapping[str, str], started_at: float) -> RunFacts:
    """The run as the journal's run-begin records it; the raw role is DF_VERIFY_ROLE as verify received it."""
    header = planned.plan.header
    return RunFacts(
        role=header.role.value,
        role_raw=env.get("DF_VERIFY_ROLE", ""),
        action=header.action.value,
        profile=header.profile_selection.value,
        scope=header.scope.value,
        release_delta_skips=planned.release_delta_skips,
        started_at=started_at,
    )


class Live:
    """The run's live-process registry: the node lane and the step running now, which it has not yet waited
    for, and its test-run slot's holder. Each child is spawned inside the gate, so it is registered before
    any signal is raised, under the env of the step that spawns it; `env` is the run's, which teardown
    reads."""

    def __init__(self, gate: SignalGate, env: Mapping[str, str], repo_root: Path, exempt: bool):
        self._gate = gate
        self._env = env
        self._repo_root = repo_root
        self._exempt = exempt
        self._lane: subprocess.Popen | None = None
        self._step: subprocess.Popen | None = None
        self._holder: Holder | None = None

    def run_step(self, text: str, env: Mapping[str, str]) -> int:
        """The returncode of `text`, run as a step to its end."""
        with self._gate:
            self._step = stepproc.spawn(text, env, self._repo_root)
        returncode = self._step.wait()
        self._step = None
        return returncode

    def start_lane(self, text: str, env: Mapping[str, str]):
        with self._gate:
            self._lane = stepproc.spawn(text, env, self._repo_root, stdin=subprocess.DEVNULL)

    def join_lane(self) -> int:
        """The lane's returncode, once it ends."""
        if self._lane is None:
            raise RuntimeError("execute: a node lane join with no lane started")
        returncode = self._lane.wait()
        self._lane = None
        return returncode

    def acquire(self, env: Mapping[str, str]) -> int:
        """0 once a holder holds the slot; else the holder's status, reported as FAILED."""
        with self._gate:
            self._holder = Holder.spawn(self._exempt, env, self._repo_root)
        status = self._holder.acquired()
        if status != 0:
            emit((ACQUIRE_FAILED.format(status=status),))
        return status

    def release(self) -> int:
        self._finish_holder()
        return 0

    def close(self):
        """Tear down the unjoined lane's session and the running step's, lane first; then finish the holder."""
        running = [proc for proc in (self._lane, self._step) if proc is not None]
        teardown.tear_down([proc.pid for proc in running], self._env)
        for proc in running:
            proc.poll()
        self._lane = self._step = None
        self._finish_holder()

    def _finish_holder(self):
        if self._holder is not None:
            self._holder.finish()
            self._holder = None


def _run_plan(
    planned: build.Planned,
    live: Live,
    journal: Journal | NoJournal,
    tally: TestTally | NoTally,
    detect: Recorder | NoRecorder,
    units: TestUnits | NoTestUnits,
) -> int:
    """The plan's status. Only where every step has run is the test-unit session closed here, and the tests the
    tally and that session counted attested: an early return skips both, and leaves the close to the cleanup."""
    plan = planned.plan
    emit(planned.diagnostics)
    _print(render.retry_marker_lines(plan.retry_marker))
    held = 0
    for index, step in enumerate(plan.steps):
        status = _run_recorded_step(index, plan.steps, live, journal, tally, detect, units)
        if status and not step.defers_failure:
            return held or status
        held = held or status
    if not plan.steps:
        emit((_nothing_to_verify(plan),))
    elif not held:
        emit((_all_checks_passed(plan),))
    units.close()
    tally.attest(units.left_out_tests())
    return held


def _run_recorded_step(
    index: int,
    steps: tuple[Step, ...],
    live: Live,
    journal: Journal | NoJournal,
    tally: TestTally | NoTally,
    detect: Recorder | NoRecorder,
    units: TestUnits | NoTestUnits,
) -> int:
    """Step `index`'s status, run under the journal's env with the tally's and the test-unit cache's additions,
    the first two noting its edges, and the detect record noting its failure."""
    step = steps[index]
    env = units.step_env(index, step, tally.step_env(index, step, journal.step_env(index)))
    journal.step_began(index)
    tally.step_began(index, step, env)
    status = _run_step(step, steps, live, units, env)
    journal.step_ended(index, status)
    tally.step_ended(index, step, env, status)
    detect.step_ended(index, step, status)
    return status


def _run_step(
    step: Step, steps: tuple[Step, ...], live: Live, units: TestUnits | NoTestUnits, env: Mapping[str, str]
) -> int:
    if step.kind is StepKind.SENTINEL:
        return _run_sentinel(step, steps, live, units, env)
    text = render.render_step(step)
    emit((f"verify.sh: + {text}",))
    if step.kind is StepKind.MAIN_SHELL:
        return _run_main_shell(step, text, live, env)
    if step.kind.execution is not Execution.RENDER:
        raise TypeError(f"execute: no dispatch for a {step.kind.value} step")
    returncode = live.run_step(text, env)
    emit(tuple(filter(None, (stepproc.signal_report(returncode),))))
    return _status(returncode, text)


def _run_main_shell(step: Step, text: str, live: Live, env: Mapping[str, str]) -> int:
    match step.command:
        case NodeLaneStart():
            live.start_lane(render.node_lane_command(step.command), env)
            return 0
        case NodeLaneJoin():
            return _status(live.join_lane(), text)
    raise TypeError(f"execute: a main_shell step carries {type(step.command).__name__}")


def _status(returncode: int, text: str) -> int:
    """The shell status of a step's returncode (stepproc.shell_status), reported as FAILED when it is not 0."""
    status = stepproc.shell_status(returncode)
    if status != 0:
        emit((f"verify.sh: FAILED (exit {status}): {text}",))
    return status


def _run_sentinel(
    step: Step, steps: tuple[Step, ...], live: Live, units: TestUnits | NoTestUnits, env: Mapping[str, str]
) -> int:
    """A sentinel's status; `steps` are the plan's, among them the build an open may have to run again."""
    match step.command:
        case SemaphoreAcquire():
            return live.acquire(env)
        case SemaphoreRelease():
            return live.release()
        case TestUnitsBegin():
            units.begin(step.command, env)
            return 0
        case TestUnitsOpen(files=files):
            return units.open(
                step.command, env, lambda: _run_step(pass_build(steps, files), steps, live, units, env)
            )
    raise TypeError(f"execute: a sentinel step carries {type(step.command).__name__}")


def _nothing_to_verify(plan: Plan) -> str:
    header = plan.header
    return (
        f"verify.sh: nothing to verify (action={header.action.value} scope={header.scope.value}) "
        "— no commands in plan."
    )


def _all_checks_passed(plan: Plan) -> str:
    header = plan.header
    return (
        f"verify.sh: all checks passed (action={header.action.value} "
        f"profile={header.profile_selection.value} scope={header.scope.value})."
    )


def _print(lines: tuple[str, ...]) -> None:
    sys.stdout.write("".join(f"{line}\n" for line in lines))
