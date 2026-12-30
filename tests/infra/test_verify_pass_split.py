#!/usr/bin/env python3
"""
test_verify_pass_split.py — a Rust test pass as its own steps: naming, describe begin, the begin call, build,
listing, describe open, the open call and run (task 12926, skip-unchanged-tests α1; the describe steps task
12928, β1; the two calls task 12929, β2; PRD docs/prds/v0_6/skip-unchanged-tests.md A8).

Inside the held test slot every pass (debug, release, debug+gui) is:

1. NAME, a TOOL step: scripts/name-test-programs.py writes the pass's programs
   and left-out files;
2. DESCRIBE BEGIN, a TOOL step: `scripts/describe-test-programs.py begin`
   writes the pass's A8.4 begin document from those programs;
3. BEGIN CALL, a SENTINEL step: verify itself asks the test-unit cache which
   of those programs to build;
4. BUILD, a CARGO step: scripts/build-test-programs.py builds exactly those
   programs and writes nextest's binaries metadata and cargo metadata;
5. for a role that checks harness dep-info, right after the debug build:
   `harness_layout.py check-dep-info --left-out <the debug left-out file>`;
6. LIST, a CARGO step: `cargo nextest list` over the build's two files, into
   the pass's tests.json;
7. DESCRIBE OPEN, a TOOL step: `scripts/describe-test-programs.py open` writes
   the pass's open document from the begin document, the build and the listing;
8. OPEN CALL, a SENTINEL step: verify itself tells the cache what was built;
9. RUN, a CARGO step: `cargo nextest run` over the same two files, a Packages
   pass's packages as package() terms of its one filter, plus the words of the
   pass's run-args file.

The subject is the pass's records, their renders, phases, walls and failure
handling, the region's order, the retry's narrowing and the dep-info check's
placement, read in process through testregion.resolve, testregion.steps,
nextest.emit_steps, build.build_steps and render.render_step. Which knob moves
which wall is read end to end from `verify.py test --scope all
--print-plan=json`, and the role report from `verify.py --print-role-policy`.

The debug build's own tests (task 12901) and SlotFdClosed's came here from
test_verify_plan_model.py: the split generalises them.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_pass_split.sh.
"""

import dataclasses
import json
import subprocess
import sys
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from scope_record_harness import HANG_GUARD_SECS, base_env  # noqa: E402
from verify_package_query import query_env, role_policy_records  # noqa: E402
from verify_plan_builders import (  # noqa: E402
    GUI_CRATE,
    OVERRIDE_CONFIG,
    debug_spec,
    flags,
    lint_inputs,
    nextest_build,
    nextest_run,
    recording_runner,
    region_inputs,
)

from reify_verify import build, gatepaths, nextest, plan, policy, render, testregion  # noqa: E402
from reify_verify.invocation import Action  # noqa: E402
from reify_verify.jsondata import TYPE_KEY, to_data  # noqa: E402
from reify_verify.nextest import PassKind, PassSpec  # noqa: E402
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import (  # noqa: E402
    CONFIRM_RECORDER,
    Cargo,
    Chain,
    ConfirmRecorded,
    CountedBy,
    Guarded,
    Packages,
    Script,
    SlotFdClosed,
    Step,
    StepKind,
    Workspace,
)
from reify_verify.policy import HeavyPartition, Profile, Role  # noqa: E402
from reify_verify.programs import PassFiles, PassName  # noqa: E402
from reify_verify.render import LD_SCRUB  # noqa: E402
from reify_verify.selection import Selection  # noqa: E402

NAME_SCRIPT = "scripts/name-test-programs.py"
BUILD_SCRIPT = "scripts/build-test-programs.py"
CHECK_SCRIPT = "scripts/harness_layout.py"
DESCRIBE_SCRIPT = "scripts/describe-test-programs.py"
GUI_GUARD = gatepaths.GUI_CRATE_GUARD
GUI_IF = f"if test -f {GUI_GUARD.manifest}; then "
GUI_SETUP = f"./{GUI_GUARD.setup.path} && "
CHECK_LINE = (
    f"{LD_SCRUB}python3 -I -B {CHECK_SCRIPT} check-dep-info --left-out target/reify-verify/debug/left-out.txt"
)
PRIO = "nice -n 5 "
EXCLUDE_HEAVY = {"REIFY_GATE_EXCLUDE_HEAVY": "1"}
# The ledger phase prefix of each pass; its build and listing phases add _build and _list.
PHASE_PREFIX = {"debug": "debug_nextest", "release": "release_nextest", "debug+gui": "gui_feature_nextest"}
# Words naming what to build: the build owns them, so a listing or run carrying one would build again.
BUILD_WORDS = frozenset({"-p", "--workspace", "--release", "--features", "--no-tests", "--no-run"})
CHECKING_ROLES = {Role.MERGE, Role.BACKGROUND, Role.TASK}
RELEASE_FIRST_ROLES = {Role.BACKGROUND}
HEAVY_EXCLUDED = ' -E "not (H)"'


def pass_phases(name: str) -> tuple[Phase, Phase, Phase]:
    """(build, list, run) of a pass, looked up by value so a missing phase fails the test that asks."""
    prefix = PHASE_PREFIX[name]
    return Phase(f"{prefix}_build"), Phase(f"{prefix}_list"), Phase(prefix)


def reuse(name: str) -> str:
    """The reuse flags of a pass's listing and run."""
    files = PassFiles(PassName(name))
    return f"--binaries-metadata {files.binaries} --cargo-metadata {files.cargo_metadata}"


def run_words(name: str) -> str:
    """What a pass's run line ends with: the words its run-args file holds."""
    return f"$(< {PassFiles(PassName(name)).run_args})"


def resolved(role: Role, **overrides) -> testregion.TestRegion:
    region = testregion.resolve(region_inputs(role, **overrides))
    if not isinstance(region, testregion.TestRegion):
        raise AssertionError(f"premise: the {role.value} region resolves: {region}")
    return region


def merge_region(**overrides) -> testregion.TestRegion:
    """The merge role's region: debug over the workspace, release over two packages, the gui pass."""
    fields = dict(raw_env=base_env(**EXCLUDE_HEAVY), release_declared=("reify-cli", "reify-doc"), prio=PRIO)
    fields.update(overrides)
    return resolved(Role.MERGE, **fields)


def task_region(**overrides) -> testregion.TestRegion:
    """The task role's region over one package's debug pass."""
    fields = dict(raw_env=base_env(**EXCLUDE_HEAVY), debug_selector=Packages(("reify-eval",)))
    fields.update(overrides)
    return resolved(Role.TASK, **fields)


def slot(steps) -> tuple[Step, ...]:
    """The steps between the semaphore's ACQUIRE and RELEASE."""
    phases = [step.phase for step in steps]
    return tuple(steps[phases.index(Phase.TEST_SLOT_ACQUIRE) + 1 : phases.index(Phase.TEST_SLOT_RELEASE)])


def naming_command(step: Step):
    """The naming record a step holds, bare or behind a guard; None for any other step."""
    command = step.command.body if isinstance(step.command, Guarded) else step.command
    name_type = getattr(plan, "NameTestPrograms", None)
    return command if name_type is not None and isinstance(command, name_type) else None


def describe_command(step: Step):
    """("begin" | "open", the record) a describe step holds, bare or behind a guard; None for any other."""
    command = step.command.body if isinstance(step.command, Guarded) else step.command
    for role, type_name in (("begin", "DescribeBegin"), ("open", "DescribeOpen")):
        record_type = getattr(plan, type_name, None)
        if record_type is not None and isinstance(command, record_type):
            return role, command
    return None


def unit_call(step: Step):
    """("begin call" | "open call", the record) a test-unit cache call's step holds; None for any other."""
    for role, type_name in (("begin call", "TestUnitsBegin"), ("open call", "TestUnitsOpen")):
        record_type = getattr(plan, type_name, None)
        if record_type is not None and isinstance(step.command, record_type):
            return role, step.command
    return None


def label(step: Step) -> tuple[str, ...]:
    """What a slot step is: (role, pass) for a pass's step, ("check",) for the dep-info check."""
    called = unit_call(step)
    if called is not None:
        role, command = called
        return (role, command.files.pass_name.value)
    named = naming_command(step)
    if named is not None:
        return ("name", named.files.pass_name.value)
    described = describe_command(step)
    if described is not None:
        role, command = described
        return (role, command.files.pass_name.value)
    if step.phase is Phase.POSTFLIGHT and "check-dep-info" in render.render_step(step):
        return ("check",)
    if step.phase is Phase.RELEASE_SKIP_MARKER:
        return ("skip", "release")
    for name, prefix in PHASE_PREFIX.items():
        for role, value in (("build", f"{prefix}_build"), ("list", f"{prefix}_list"), ("run", prefix)):
            if step.phase.value == value:
                return (role, name)
    return ("other", step.phase.value)


def pass_labels(name: str, check: bool = False) -> list[tuple[str, ...]]:
    check_label = [("check",)] if check else []
    return [
        ("name", name), ("begin", name), ("begin call", name), ("build", name), *check_label, ("list", name),
        ("open", name), ("open call", name), ("run", name),
    ]


def find(steps, wanted: tuple[str, ...]) -> Step:
    matches = [step for step in steps if label(step) == wanted]
    if len(matches) != 1:
        raise AssertionError(f"want one {wanted} step, found {len(matches)} in {[label(s) for s in steps]}")
    return matches[0]


def region_slot(region: testregion.TestRegion) -> tuple[Step, ...]:
    return slot(testregion.steps(region))


def script_paths(data) -> list[str]:
    """Every Script node's path in a tagged JSON command."""
    if isinstance(data, dict):
        own = [data["path"]] if data.get(TYPE_KEY) == "Script" else []
        return own + [path for value in data.values() for path in script_paths(value)]
    if isinstance(data, list):
        return [path for item in data for path in script_paths(item)]
    return []


def walled_records(data) -> list[dict]:
    """Every walled nextest record (build, listing, run) in a tagged JSON command."""
    if isinstance(data, dict):
        own = [data] if data.get(TYPE_KEY) in ("NextestBuild", "NextestList", "NextestRun") else []
        return own + [record for value in data.values() for record in walled_records(value)]
    if isinstance(data, list):
        return [record for item in data for record in walled_records(item)]
    return []


def gui_spec(**overrides) -> PassSpec:
    fields = dict(
        kind=PassKind.GUI_FEATURE, profile=Profile.DEBUG, selector=GUI_CRATE, wall="30m",
        build_wall="45m", list_wall="10m", features=("gui",), guard=GUI_GUARD,
    )
    fields.update(overrides)
    return PassSpec(**fields)


def nextest_list(**overrides):
    fields = dict(files=PassFiles(PassName.DEBUG), flags=flags(), wall="10m", prio="", config_file="c.toml")
    fields.update(overrides)
    return plan.NextestList(**fields)


class TestRegionOrder(unittest.TestCase):
    """(a) Inside the slot each pass is naming, describe begin, the begin call, build, [the dep-info check],
    listing, describe open, the open call, run; the gui pass last."""

    @classmethod
    def setUpClass(cls):
        cls.merge = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))

    def composed(self, role: Role, region: testregion.TestRegion) -> tuple[Step, ...]:
        """The slot of a test plan composed by build.build_steps under `role`'s policy."""
        role_policy = policy.ROLE_TABLE[role]
        fields = dict(families=build.Families.of(Action.TEST), role_policy=role_policy, test_region=region)
        if role_policy.infra_tier is policy.InfraTier.SELECTIVE:
            fields["selection"] = Selection(())
        return slot(build.build_steps(dataclasses.replace(self.merge, **fields)))

    def test_each_roles_slot_runs_each_pass_in_order(self):
        for role in Role:
            with self.subTest(role=role.value):
                role_policy = policy.ROLE_TABLE[role]
                debug, release = pass_labels("debug", role in CHECKING_ROLES), pass_labels("release")
                expected = [*release, *debug] if role in RELEASE_FIRST_ROLES else [*debug, *release]
                if role_policy.gui_feature_test_pass:
                    expected += pass_labels("debug+gui")
                labels = [label(step) for step in self.composed(role, resolved(role))]
                self.assertEqual(labels, expected)

    def test_a_task_slot_over_one_package_checks_its_left_out_programs(self):
        labels = [label(step) for step in self.composed(Role.TASK, task_region())]
        expected = pass_labels("debug", check=True)
        self.assertEqual(labels[: len(expected)], expected)
        check = find(self.composed(Role.TASK, task_region()), ("check",))
        self.assertEqual(render.render_step(check), CHECK_LINE)
        self.assertEqual((check.kind, check.phase, check.gate_path), (StepKind.TOOL, Phase.POSTFLIGHT, CHECK_SCRIPT))

    def test_the_check_names_the_debug_passs_left_out_file(self):
        check = find(self.composed(Role.MERGE, merge_region()), ("check",))
        self.assertEqual(render.render_step(check), CHECK_LINE)
        self.assertIsNone(check.counted_by)

    def test_a_check_without_its_left_out_file_is_refused_over_a_narrower_debug_pass(self):
        """(f) build.dep_info_check_step reads the check's own words: over a Packages debug pass a check
        naming no left-out file, or another pass's, is refused; one naming the debug pass's is the step."""
        debug_left_out = PassFiles(PassName.DEBUG).left_out
        release_left_out = PassFiles(PassName.RELEASE).left_out
        refused = (
            ("no --left-out", build.DEP_INFO_CHECK.args),
            ("the release pass's file", (*build.DEP_INFO_CHECK.args, "--left-out", release_left_out)),
            ("the file without its option", (*build.DEP_INFO_CHECK.args, debug_left_out)),
        )
        for label_, args in refused:
            with self.subTest(label_):
                with self.assertRaises(ValueError) as raised:
                    build.dep_info_check_step(debug_spec(), dataclasses.replace(build.DEP_INFO_CHECK, args=args))
                self.assertIn("covers_workspace=False, names_left_out=False", str(raised.exception))
        check = dataclasses.replace(
            build.DEP_INFO_CHECK, args=(*build.DEP_INFO_CHECK.args, "--left-out", debug_left_out)
        )
        self.assertEqual(render.render_step(build.dep_info_check_step(debug_spec(), check)), CHECK_LINE)

    def test_a_check_over_a_workspace_debug_pass_needs_no_left_out_file(self):
        step = build.dep_info_check_step(debug_spec(selector=Workspace()), build.DEP_INFO_CHECK)
        self.assertEqual((step.kind, step.phase, step.gate_path), (StepKind.TOOL, Phase.POSTFLIGHT, CHECK_SCRIPT))

    def test_a_region_without_a_debug_pass_names_builds_and_checks_none(self):
        cases = (
            ("release only", {"profiles": (Profile.RELEASE,)}, pass_labels("release")),
            ("release only, skipped", {"profiles": (Profile.RELEASE,), "release_delta_skips": True},
             [("skip", "release")]),
        )
        for label_, overrides, expected in cases:
            with self.subTest(label_):
                region = merge_region(reaches_gui=False, **overrides)
                self.assertEqual([label(step) for step in self.composed(Role.MERGE, region)], expected)

    def test_a_skipped_release_pass_is_its_marker_alone(self):
        region = merge_region(release_delta_skips=True, reaches_gui=False)
        labels = [label(step) for step in self.composed(Role.MERGE, region)]
        self.assertEqual(labels, [*pass_labels("debug", check=True), ("skip", "release")])

    def test_after_debug_build_follows_the_debug_build_and_nothing_else(self):
        after = (Step(StepKind.TOOL, Phase.POSTFLIGHT, Script("scripts/after.sh"), None, None),)
        for role in Role:
            with self.subTest(role=role.value):
                steps = slot(testregion.steps(resolved(role), after_debug_build=after))
                at = steps.index(after[0])
                self.assertEqual(label(steps[at - 1]), ("build", "debug"))
                self.assertEqual(label(steps[at + 1]), ("list", "debug"))
                self.assertEqual(steps.count(after[0]), 1)


class TestNaming(unittest.TestCase):
    """(b) Naming is a TOOL step in the bookkeeping phase, the gui pass's behind its manifest alone."""

    def test_each_pass_renders_its_naming(self):
        merge = region_slot(merge_region())
        task = region_slot(task_region())
        name = f"python3 -I -B {NAME_SCRIPT}"

        def files(pass_name):
            pass_files = PassFiles(PassName(pass_name))
            return (
                f"--programs {pass_files.programs} --left-out {pass_files.left_out} "
                f"--run-args {pass_files.run_args}"
            )

        cases = (
            (merge, "debug", f"{LD_SCRUB}{name} {files('debug')} -- --workspace", None),
            (merge, "release", f"{LD_SCRUB}{name} {files('release')} -- -p reify-cli -p reify-doc --release", None),
            (
                merge, "debug+gui",
                f"{LD_SCRUB}{GUI_IF}{name} {files('debug+gui')} -- -p reify-gui --features gui; fi",
                GUI_GUARD.manifest,
            ),
            (task, "debug", f"{LD_SCRUB}{name} {files('debug')} -- -p reify-eval", None),
        )
        for steps, pass_name, expected, guard_file in cases:
            with self.subTest(pass_name=pass_name, render=expected):
                step = find(steps, ("name", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assertEqual(
                    (step.kind, step.phase, step.gate_path, step.guard_file, step.counted_by, step.defers_failure),
                    (StepKind.TOOL, Phase.BOOKKEEPING, NAME_SCRIPT, guard_file, None, False),
                )

    def test_naming_never_defers_its_failure(self):
        for step in region_slot(resolved(Role.OFFLINE)):
            if naming_command(step) is not None:
                self.assertFalse(step.defers_failure, render.render_step(step))


class TestDescribe(unittest.TestCase):
    """(b2) Describe begin and open are TOOL steps in the bookkeeping phase running one script; the gui
    pass's behind its manifest alone. Begin carries the pass's selection words and its heavy term, never a
    package() term or a retry id; open names files only (task 12928)."""

    DESCRIBE = f"python3 -I -B {DESCRIBE_SCRIPT}"

    def begin(self, pass_name: str, config: str, heavy: str, run_ignored: bool, target: str) -> str:
        files = PassFiles(PassName(pass_name))
        heavy_words = f' --heavy "{heavy}"' if heavy else ""
        ignored = " --run-ignored" if run_ignored else ""
        return (
            f"{self.DESCRIBE} begin --pass {pass_name} --programs {files.programs} "
            f"--document {files.begin_document} --config-file {config}{heavy_words}{ignored} -- {target}"
        )

    def open(self, pass_name: str) -> str:
        files = PassFiles(PassName(pass_name))
        return (
            f"{self.DESCRIBE} open --begin {files.begin_document} --binaries-metadata {files.binaries} "
            f"--cargo-metadata {files.cargo_metadata} --tests {files.tests} --document {files.open_document}"
        )

    def assert_tool_step(self, step: Step, guard_file: str | None) -> None:
        self.assertEqual(
            (step.kind, step.phase, step.gate_path, step.guard_file, step.counted_by, step.defers_failure),
            (StepKind.TOOL, Phase.BOOKKEEPING, DESCRIBE_SCRIPT, guard_file, None, False),
        )

    def test_each_pass_renders_its_describe_begin(self):
        merge = merge_region()
        task = task_region()
        offline = resolved(Role.OFFLINE)
        merge_config, task_config = merge.runner.config.path, task.runner.config.path
        release_target = "-p reify-cli -p reify-doc --release"
        gui_begin = self.begin("debug+gui", merge_config, "", False, "-p reify-gui --features gui")
        cases = (
            (merge, "debug", LD_SCRUB + self.begin("debug", merge_config, "not (H)", False, "--workspace"), None),
            (merge, "release", LD_SCRUB + self.begin("release", merge_config, "not (H)", False, release_target), None),
            (merge, "debug+gui", f"{LD_SCRUB}{GUI_IF}{gui_begin}; fi", GUI_GUARD.manifest),
            (task, "debug", LD_SCRUB + self.begin("debug", task_config, "not (H)", False, "-p reify-eval"), None),
        )
        for region, pass_name, expected, guard_file in cases:
            with self.subTest(pass_name=pass_name, render=expected):
                step = find(region_slot(region), ("begin", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assert_tool_step(step, guard_file)
        offline_release = find(region_slot(offline), ("list", "release"))
        self.assertIn('-E "(H)" --run-ignored all', render.render_step(offline_release), "premise: offline ONLY")
        step = find(region_slot(offline), ("begin", "release"))
        self.assertIn(' --heavy "(H)" --run-ignored -- ', render.render_step(step))

    def test_a_pass_with_heavy_included_carries_no_heavy_term(self):
        region = task_region(raw_env=base_env())
        step = find(region_slot(region), ("begin", "debug"))
        self.assertEqual(
            render.render_step(step),
            f"{LD_SCRUB}{self.begin('debug', region.runner.config.path, '', False, '-p reify-eval')}",
        )

    def test_begin_never_carries_a_package_term_or_a_retry_id_which_its_listing_carries(self):
        runner = recording_runner(confirm=None, no_fail_fast=False)
        spec = debug_spec(
            selector=Packages(("a", "b")), heavy=HeavyPartition.EXCLUDED, retry_ids=("x::y",),
        )
        steps = nextest.emit_steps(spec, runner)
        begin = render.render_step(find(steps, ("begin", "debug")))
        listing = render.render_step(find(steps, ("list", "debug")))
        for word in ("package(a)", "test(=x::y)"):
            with self.subTest(word=word):
                self.assertIn(word, listing, "premise: the listing carries it")
                self.assertNotIn(word, begin)
        self.assertIn(' --heavy "not (H)" -- -p a -p b', begin)

    def test_the_begins_heavy_term_is_the_runs(self):
        """One helper supplies both, so the run's -E and begin's --heavy cannot diverge."""
        runner = recording_runner(confirm=None, no_fail_fast=False)
        for heavy, run_ignored, term in (
            (HeavyPartition.EXCLUDED, False, "not (H)"), (HeavyPartition.ONLY, True, "(H)"),
        ):
            with self.subTest(heavy=heavy.value):
                spec = debug_spec(selector=Workspace(), heavy=heavy, run_ignored=run_ignored)
                steps = nextest.emit_steps(spec, runner)
                self.assertIn(f'-E "{term}"', render.render_step(find(steps, ("run", "debug"))))
                self.assertIn(f' --heavy "{term}"', render.render_step(find(steps, ("begin", "debug"))))

    def test_each_pass_renders_its_describe_open(self):
        merge = region_slot(merge_region())
        cases = (
            ("debug", f"{LD_SCRUB}{self.open('debug')}", None),
            ("release", f"{LD_SCRUB}{self.open('release')}", None),
            ("debug+gui", f"{LD_SCRUB}{GUI_IF}{self.open('debug+gui')}; fi", GUI_GUARD.manifest),
        )
        for pass_name, expected, guard_file in cases:
            with self.subTest(pass_name=pass_name):
                step = find(merge, ("open", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assert_tool_step(step, guard_file)

    def test_the_gui_passs_describe_steps_sit_behind_its_manifest_alone(self):
        steps = region_slot(merge_region())
        for role in ("begin", "open"):
            with self.subTest(role=role):
                command = find(steps, (role, "debug+gui")).command
                self.assertIsInstance(command, Guarded)
                self.assertEqual((command.test_flag, command.path), ("-f", GUI_GUARD.manifest))
                self.assertNotIsInstance(command.body, Chain)

    def test_describe_never_defers_its_failure(self):
        for step in region_slot(resolved(Role.OFFLINE)):
            if describe_command(step) is not None:
                self.assertFalse(step.defers_failure, render.render_step(step))

    def test_the_print_plan_carries_two_describe_lines_per_pass(self):
        proc = subprocess.run(
            [sys.executable, "-I", "-B", str(REPO_ROOT / "scripts" / "verify.py"), "test", "--scope", "all",
             "--print-plan"],
            cwd=REPO_ROOT, env=base_env(DF_VERIFY_ROLE="merge"), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=HANG_GUARD_SECS,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        lines = proc.stdout.splitlines()
        for pass_name in ("debug", "release", "debug+gui"):
            files = PassFiles(PassName(pass_name))
            with self.subTest(pass_name=pass_name):
                begins = [line for line in lines if f"{DESCRIBE_SCRIPT} begin --pass {pass_name} " in line]
                opens = [line for line in lines if f"{DESCRIBE_SCRIPT} open --begin {files.begin_document} " in line]
                self.assertEqual((len(begins), len(opens)), (1, 1), proc.stdout)


class TestUnitCalls(unittest.TestCase):
    """(b3) The begin and open calls are SENTINEL steps in the bookkeeping phase that hold their pass's files
    and nothing else; the text plan prints their annotations (task 12929)."""

    CALLS = {
        "begin call": ("@@TEST_UNITS_BEGIN {}@@", ("begin_document", "programs", "left_out")),
        "open call": ("@@TEST_UNITS_OPEN {}@@", ("open_document", "run_args", "programs", "left_out")),
    }

    def test_each_pass_holds_both_calls(self):
        steps = region_slot(merge_region())
        for pass_name in PHASE_PREFIX:
            files = PassFiles(PassName(pass_name))
            guard_file = GUI_GUARD.manifest if pass_name == "debug+gui" else None
            for role, (token, named) in self.CALLS.items():
                with self.subTest(pass_name=pass_name, role=role):
                    step = find(steps, (role, pass_name))
                    self.assertEqual(render.render_step(step), token.format(pass_name))
                    self.assertEqual(to_data(step.command), {"files": {"pass_name": pass_name}})
                    self.assertEqual(
                        (step.kind, step.phase, step.gate_path, step.guard_file, step.counted_by),
                        (StepKind.SENTINEL, Phase.BOOKKEEPING, None, guard_file, None),
                    )
                    for field in named:
                        self.assertIn(getattr(files, field), " ".join(step.annotation))

    def test_an_annotation_is_comment_lines_that_spell_no_command(self):
        """The text plan prints a SENTINEL step as its annotation, and members grep that text for commands."""
        commands = ("cargo nextest", NAME_SCRIPT, BUILD_SCRIPT, DESCRIBE_SCRIPT)
        for step in region_slot(merge_region()):
            if unit_call(step) is not None:
                self.assertTrue(step.annotation)
                for line in step.annotation:
                    self.assertTrue(line.startswith("# "), line)
                    for command in commands:
                        self.assertNotIn(Path(command).name, line)

    def test_pass_build_finds_the_step_that_builds_a_passs_programs(self):
        steps = testregion.steps(merge_region())
        for pass_name in PHASE_PREFIX:
            with self.subTest(pass_name=pass_name):
                self.assertIs(
                    plan.pass_build(steps, PassFiles(PassName(pass_name))), find(steps, ("build", pass_name))
                )
        with self.assertRaisesRegex(ValueError, "debug[+]gui"):
            plan.pass_build(testregion.steps(task_region(reaches_gui=False)), PassFiles(PassName.DEBUG_GUI))

    def test_pass_body_is_the_build_listing_or_run_a_command_holds(self):
        run, built, listed_ = nextest_run(), nextest_build(), nextest_list()
        recorded = ConfirmRecorded(run, "j.xml", "m.txt", "s.json", Profile.DEBUG)
        for body, held in ((run, run), (built, built), (listed_, listed_), (recorded, run)):
            for command in (SlotFdClosed(body), body):
                with self.subTest(command=type(command).__name__, body=type(body).__name__):
                    self.assertIs(plan.pass_body(command), held)
        for held in (run, built, listed_):
            self.assertIs(plan.pass_body(SlotFdClosed(GUI_GUARD.around(held))), held)
        naming = find(region_slot(merge_region()), ("name", "debug+gui")).command
        for command in (Script("scripts/x.sh"), naming, Cargo("check", Workspace(), (), "30m", ""),
                        Guarded("-f", "a.sh", Script("a.sh")), plan.SemaphoreAcquire()):
            with self.subTest(command=type(command).__name__):
                self.assertIsNone(plan.pass_body(command))


class TestBuild(unittest.TestCase):
    """(c) The build is a CARGO step in its pass's build phase, under the pass's build wall."""

    def test_each_pass_renders_its_build(self):
        region = merge_region()
        config = region.runner.config.path
        steps = region_slot(region)

        def script(pass_name, target):
            pass_files = PassFiles(PassName(pass_name))
            return (
                f"python3 -I -B {BUILD_SCRIPT} --programs {pass_files.programs} "
                f"--binaries-metadata {pass_files.binaries} --cargo-metadata {pass_files.cargo_metadata} "
                f"-- {target} --config-file {config}"
            )

        cases = (
            ("debug", f"timeout --kill-after=60 41m {PRIO}{script('debug', '--workspace')} 9<&-", BUILD_SCRIPT, None),
            (
                "release",
                f"timeout --kill-after=60 42m {PRIO}{script('release', '-p reify-cli -p reify-doc --release')} 9<&-",
                BUILD_SCRIPT, None,
            ),
            (
                "debug+gui",
                f"{GUI_IF}{GUI_SETUP}timeout --kill-after=60 43m {PRIO}"
                f"{script('debug+gui', '-p reify-gui --features gui')}; fi 9<&-",
                GUI_GUARD.setup.path, GUI_GUARD.manifest,
            ),
        )
        for pass_name, expected, gate_path, guard_file in cases:
            with self.subTest(pass_name=pass_name):
                step = find(steps, ("build", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assertEqual(
                    (step.kind, step.phase, step.gate_path, step.guard_file, step.counted_by),
                    (StepKind.CARGO, pass_phases(pass_name)[0], gate_path, guard_file, None),
                )

    def test_the_build_phases_bear_cargo_and_run_no_test(self):
        for pass_name in PHASE_PREFIX:
            build_phase, list_phase, run_phase = pass_phases(pass_name)
            for phase in (build_phase, list_phase):
                with self.subTest(phase=phase.value):
                    self.assertTrue(phase.cargo_bearing)
                    self.assertFalse(phase.nextest)
            self.assertTrue(run_phase.nextest)

    def test_a_build_without_a_config_is_refused(self):
        runner = recording_runner(config=None, confirm=None, no_fail_fast=False)
        with self.assertRaises(ValueError) as raised:
            nextest.emit_steps(debug_spec(), runner)
        message = str(raised.exception)
        for part in ("emit_steps", "config", "profile=debug"):
            self.assertIn(part, message)

    def test_each_pass_kind_emits_its_eight_steps_in_its_phases(self):
        runner = recording_runner(confirm=None, no_fail_fast=False)
        cases = (
            ("debug", debug_spec()),
            ("release", debug_spec(profile=Profile.RELEASE, wall="90m")),
            ("debug+gui", gui_spec()),
        )
        self.assertEqual(
            set(nextest.PASS_PHASES),
            {(PassKind.PROFILE, Profile.DEBUG), (PassKind.PROFILE, Profile.RELEASE),
             (PassKind.GUI_FEATURE, Profile.DEBUG)},
        )
        for pass_name, spec in cases:
            with self.subTest(pass_name=pass_name):
                steps = nextest.emit_steps(spec, runner)
                build_phase, list_phase, run_phase = pass_phases(pass_name)
                self.assertEqual(
                    [step.phase for step in steps],
                    [*[Phase.BOOKKEEPING] * 3, build_phase, list_phase, *[Phase.BOOKKEEPING] * 2, run_phase],
                )
                self.assertEqual([label(step) for step in steps], pass_labels(pass_name))
                self.assertEqual(naming_command(steps[0]).files, PassFiles(PassName(pass_name)))


class TestListing(unittest.TestCase):
    """(d) The listing is a CARGO step in its pass's list phase, under the list wall, writing tests.json."""

    def test_each_pass_renders_its_listing(self):
        region = merge_region()
        config = region.runner.config.path
        steps = region_slot(region)

        def listing(pass_name, expression):
            tests = PassFiles(PassName(pass_name)).tests
            return (
                f"timeout --kill-after=60 11m {PRIO}cargo nextest list {reuse(pass_name)}{expression} "
                f"--message-format json --config-file {config} > {tests}"
            )

        cases = (
            ("debug", f"{listing('debug', HEAVY_EXCLUDED)} 9<&-", None),
            (
                "release",
                f"{listing('release', ' -E ' + repr('(package(reify-cli) | package(reify-doc)) & (not (H))'))} 9<&-",
                None,
            ),
            ("debug+gui", f"{GUI_IF}{GUI_SETUP}{listing('debug+gui', ' -E ' + repr('package(reify-gui)'))}; fi 9<&-",
             GUI_GUARD.manifest),
        )
        for pass_name, expected, guard_file in cases:
            with self.subTest(pass_name=pass_name):
                step = find(steps, ("list", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assertEqual(
                    (step.kind, step.phase, step.guard_file, step.counted_by),
                    (StepKind.CARGO, pass_phases(pass_name)[1], guard_file, None),
                )

    def test_a_listing_carries_the_runs_filter_and_ignored_tests_and_no_other_run_flag(self):
        region = resolved(Role.OFFLINE, test_threads=4)
        config = region.runner.config.path
        step = find(region_slot(region), ("list", "release"))
        tests = PassFiles(PassName.RELEASE).tests
        self.assertEqual(
            render.render_step(step),
            f"timeout --kill-after=60 11m cargo nextest list {reuse('release')} -E \"(H)\" --run-ignored all "
            f"--message-format json --config-file {config} > {tests} 9<&-",
        )


class TestRun(unittest.TestCase):
    """(e) The run reads the build's files, names nothing to build, and filters a Packages pass by package()."""

    def test_each_pass_renders_its_run(self):
        region = merge_region(test_threads=4)
        config = region.runner.config.path
        steps = region_slot(region)

        def run(wall, pass_name, rest):
            return (
                f"timeout --kill-after=60 {wall} {PRIO}cargo nextest run {reuse(pass_name)}{rest} "
                f"--config-file {config} {run_words(pass_name)}"
            )

        packages = "'(package(reify-cli) | package(reify-doc)) & (not (H))'"
        cases = (
            ("debug", f"{run('60m', 'debug', HEAVY_EXCLUDED + ' --test-threads=4')} 9<&-"),
            ("release", f"{run('90m', 'release', f' --test-threads=4 -E {packages}')} 9<&-"),
            (
                "debug+gui",
                f"{GUI_IF}{GUI_SETUP}{run('30m', 'debug+gui', ' --test-threads=4 -E ' + repr('package(reify-gui)'))}"
                "; fi 9<&-",
            ),
        )
        for pass_name, expected in cases:
            with self.subTest(pass_name=pass_name):
                step = find(steps, ("run", pass_name))
                self.assertEqual(render.render_step(step), expected)
                self.assertEqual((step.kind, step.phase), (StepKind.CARGO, pass_phases(pass_name)[2]))

    def test_a_listing_or_run_names_nothing_to_build(self):
        for label_, region in (
            ("merge", merge_region()), ("task", task_region()), ("offline", resolved(Role.OFFLINE)),
        ):
            for step in region_slot(region):
                if label(step)[0] in ("list", "run"):
                    with self.subTest(region=label_, step=label(step)):
                        text = render.render_step(step)
                        self.assertEqual(set(text.split()) & BUILD_WORDS, set())
                        self.assertNotIn("--no-tests", text, "only the run-args file ever says so")

    def test_only_the_run_reads_its_passs_run_args_file(self):
        """The recorded run reads it inside the recorder's subshell, so the recorder sees that run's status."""
        for region, pass_name in ((resolved(Role.OFFLINE), "debug"), (merge_region(), "debug"),
                                  (merge_region(), "debug+gui")):
            steps = region_slot(region)
            readers = [label(step) for step in steps if run_words(pass_name) in render.render_step(step)]
            with self.subTest(pass_name=pass_name):
                self.assertEqual(readers, [("run", pass_name)])
        recorded = render.render_step(find(region_slot(resolved(Role.OFFLINE)), ("run", "debug")))
        self.assertIn(f" {run_words('debug')}; _confirm_rc=$?; ", recorded)

    def test_a_packages_pass_with_heavy_included_filters_by_its_packages_alone(self):
        step = find(region_slot(task_region(raw_env=base_env())), ("run", "debug"))
        self.assertIn(f"{reuse('debug')} -E 'package(reify-eval)' --config-file", render.render_step(step))

    def test_package_terms_retry_ids_and_heavy_join_one_expression(self):
        cases = (
            (
                flags(packages=("a", "b"), heavy=HeavyPartition.EXCLUDED, retry_ids=("x::y",)),
                " -E '(package(a) | package(b)) & (not (H)) & (test(=x::y))'",
            ),
            (flags(packages=("a", "b"), retry_ids=("x::y", "z::w")),
             " -E '(package(a) | package(b)) & (test(=x::y) | test(=z::w))'"),
            (flags(packages=("a",)), " -E 'package(a)'"),
            (flags(heavy=HeavyPartition.EXCLUDED, retry_ids=("x::y",)), " -E '(not (H)) & (test(=x::y))'"),
            (flags(retry_ids=("x::y",)), " -E 'test(=x::y)'"),
        )
        for pass_flags, expected in cases:
            with self.subTest(expected=expected):
                text = render.render_command(nextest_run(flags=pass_flags))
                self.assertTrue(text.endswith(f"{expected} --config-file c.toml {run_words('debug')}"), text)
                self.assertEqual(text.count(" -E "), 1, text)

    def test_a_package_name_or_heavy_filter_holding_a_single_quote_beside_package_terms_is_refused(self):
        for overrides, field in (
            ({"packages": ("it's",)}, "packages"),
            ({"packages": ("a",), "heavy": HeavyPartition.EXCLUDED, "heavy_filter": "test('x')"}, "heavy_filter"),
        ):
            with self.subTest(field=field):
                with self.assertRaises(ValueError) as raised:
                    flags(**overrides)
                self.assertIn("NextestFlags", str(raised.exception))
                self.assertIn(field, str(raised.exception))


class TestStepFacts(unittest.TestCase):
    """(h) Only the run counts tests; build, listing and run defer together; the recorder wraps the run."""

    def test_only_the_run_is_counted_by_its_junit_report(self):
        for label_, region in (("merge", merge_region()), ("offline", resolved(Role.OFFLINE))):
            for step in region_slot(region):
                with self.subTest(region=label_, step=label(step)):
                    expected = CountedBy.NEXTEST_JUNIT if label(step)[0] == "run" else None
                    self.assertIs(step.counted_by, expected)

    def test_a_no_fail_fast_runner_defers_the_build_listing_open_call_and_run(self):
        """The open call builds again when a program was left out after all, so it defers as the build does."""
        for label_, region, defers in (("offline", resolved(Role.OFFLINE), True), ("merge", merge_region(), False)):
            self.assertIs(region.runner.no_fail_fast, defers, f"premise: {label_}")
            for step in region_slot(region):
                with self.subTest(region=label_, step=label(step)):
                    deferring = ("build", "list", "open call", "run")
                    self.assertIs(step.defers_failure, defers and label(step)[0] in deferring)

    def test_the_recorder_wraps_the_run_alone(self):
        steps = region_slot(resolved(Role.OFFLINE))
        recorded = [label(step) for step in steps if CONFIRM_RECORDER in render.render_step(step)]
        self.assertEqual(recorded, [("run", "debug"), ("run", "release")])
        for pass_name in ("debug", "release"):
            run = find(steps, ("run", pass_name)).command
            self.assertIsInstance(run, SlotFdClosed)
            self.assertIsInstance(run.body, ConfirmRecorded)
            self.assertEqual(run.body.run.files, PassFiles(PassName(pass_name)))

    def test_a_retry_names_and_builds_as_its_first_attempt_did_and_narrows_its_listing_and_run(self):
        runner = recording_runner()
        first = debug_spec(heavy=HeavyPartition.EXCLUDED)
        retry = dataclasses.replace(first, retry_ids=("a::b", "c::d"))
        first_steps, retry_steps = nextest.emit_steps(first, runner), nextest.emit_steps(retry, runner)
        self.assertEqual([label(step) for step in retry_steps], pass_labels("debug"))
        for first_step, retry_step in zip(first_steps, retry_steps, strict=True):
            with self.subTest(step=label(retry_step)):
                if label(retry_step)[0] not in ("list", "run"):
                    self.assertEqual(retry_step, first_step)
                    continue
                self.assertNotEqual(retry_step, first_step)
                self.assertIn("(test(=a::b) | test(=c::d))", render.render_step(retry_step))


class TestRecords(unittest.TestCase):
    """(i) The records' own invariants."""

    def test_a_listing_is_never_counted_by_a_junit_report(self):
        phase = pass_phases("debug")[1]
        listing = (StepKind.CARGO, phase, SlotFdClosed(nextest_list()), None, None)
        self.assertIsNone(Step(*listing).counted_by, "premise: an uncounted listing step stands")
        with self.assertRaises(ValueError) as raised:
            Step(*listing, counted_by=CountedBy.NEXTEST_JUNIT)
        message = str(raised.exception)
        for part in ("Step", CountedBy.NEXTEST_JUNIT.value, "NextestList"):
            self.assertIn(part, message)

    def test_the_slot_closed_wrapper_holds_a_bare_or_guarded_pass_build_or_listing(self):
        run = nextest_run()
        bodies = (
            run, ConfirmRecorded(run, "j.xml", "m.txt", "s.json", Profile.DEBUG), nextest_build(), nextest_list(),
            GUI_GUARD.around(run), GUI_GUARD.around(nextest_build()), GUI_GUARD.around(nextest_list()),
        )
        for body in bodies:
            with self.subTest(body=type(body).__name__):
                step = Step(StepKind.CARGO, Phase.DEBUG_NEXTEST, SlotFdClosed(body), None, None)
                self.assertTrue(render.render_step(step).endswith(" 9<&-"))

    def test_any_other_slot_closed_body_is_refused(self):
        name = plan.NameTestPrograms(PassFiles(PassName.DEBUG), Workspace(), False, ())
        bodies = (
            Script("scripts/x.sh"),
            Cargo("build", Workspace(), (), "60m", ""),
            name,
            Guarded("-f", "Cargo.toml", Script("scripts/x.sh")),
            Guarded("-f", "Cargo.toml", name),
            Guarded("-f", "Cargo.toml", Chain((nextest_run(), Script("scripts/x.sh")))),
            Guarded("-f", "Cargo.toml", Chain((Script("scripts/x.sh"), nextest_list(), nextest_run()))),
        )
        for body in bodies:
            with self.subTest(body=body):
                with self.assertRaises(ValueError) as raised:
                    SlotFdClosed(body)
                self.assertIn("SlotFdClosed", str(raised.exception))

    def test_every_spec_carries_a_build_wall_the_gui_pass_included(self):
        self.assertEqual(gui_spec().build_wall, "45m")
        fields = dict(kind=PassKind.PROFILE, profile=Profile.RELEASE, selector=Workspace(), wall="90m")
        with self.assertRaises(TypeError) as omitted:
            PassSpec(**fields, list_wall="10m")
        self.assertIn("build_wall", str(omitted.exception))
        with self.assertRaises(TypeError) as omitted:
            PassSpec(**fields, build_wall="60m")
        self.assertIn("list_wall", str(omitted.exception))
        for spec_fields in (fields, {**fields, "kind": PassKind.GUI_FEATURE, "selector": GUI_CRATE}):
            with self.subTest(kind=spec_fields["kind"].value):
                with self.assertRaises(ValueError) as raised:
                    PassSpec(**spec_fields, build_wall=None, list_wall="10m")
                self.assertIn("build_wall", str(raised.exception))


class TestPlanJson(unittest.TestCase):
    """(j) The naming and build records hold their script, which the test region's emitter declares."""

    def test_each_holds_a_script_node_for_its_script(self):
        steps = region_slot(merge_region())
        for wanted, script in ((("name", "debug"), NAME_SCRIPT), (("build", "debug"), BUILD_SCRIPT),
                               (("name", "debug+gui"), NAME_SCRIPT), (("build", "debug+gui"), BUILD_SCRIPT)):
            with self.subTest(step=wanted):
                data = to_data(find(steps, wanted).command, tagged=True)
                self.assertIn(script, script_paths(data))

    def test_each_describe_step_holds_a_script_node_for_its_script(self):
        steps = region_slot(merge_region())
        for wanted in (("begin", "debug"), ("open", "debug"), ("begin", "debug+gui"), ("open", "debug+gui")):
            with self.subTest(step=wanted):
                data = to_data(find(steps, wanted).command, tagged=True)
                self.assertIn(DESCRIBE_SCRIPT, script_paths(data))

    def test_the_test_region_emitter_declares_all_three_scripts(self):
        (emitter,) = [emitter for emitter in build.EMITTERS if emitter.name == "test region"]
        for script in (NAME_SCRIPT, DESCRIBE_SCRIPT, BUILD_SCRIPT):
            self.assertIn(script, emitter.gate_paths)


class TestWalls(unittest.TestCase):
    """(k) Each pass's build takes its own knob, every listing the list knob, each run its existing knob."""

    DEFAULTS = {
        "debug": ("60m", "10m", "60m"), "release": ("60m", "10m", "90m"), "debug+gui": ("45m", "10m", "45m"),
    }
    KNOBS = {
        "REIFY_VERIFY_TEST_BUILD_TIMEOUT": "7m",
        "REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE": "8m",
        "REIFY_VERIFY_GUI_FEATURE_TEST_BUILD_TIMEOUT": "9m",
        "REIFY_VERIFY_TEST_LIST_TIMEOUT": "3m",
    }

    @staticmethod
    def plan_walls(**knobs) -> dict[str, str]:
        """phase -> wall of every walled nextest step of the merge plan, read from --print-plan=json."""
        proc = subprocess.run(
            [sys.executable, "-I", "-B", str(REPO_ROOT / "scripts" / "verify.py"),
             "test", "--scope", "all", "--print-plan=json"],
            cwd=REPO_ROOT, env=base_env(DF_VERIFY_ROLE="merge", **knobs), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=HANG_GUARD_SECS,
        )
        if proc.returncode != 0:
            raise AssertionError(f"verify.py --print-plan=json exited {proc.returncode}:\n{proc.stderr}")
        walls = {}
        for record in map(json.loads, proc.stdout.splitlines()):
            if record["record"] == "step":
                for walled in walled_records(record["command"]):
                    walls[record["phase"]] = walled["wall"]
        return walls

    def expected(self, by_pass) -> dict[str, str]:
        return {
            phase.value: wall
            for name, pass_walls in by_pass.items()
            for phase, wall in zip(pass_phases(name), pass_walls)
        }

    def test_the_merge_plans_default_walls(self):
        self.assertEqual(self.plan_walls(), self.expected(self.DEFAULTS))

    def test_each_build_knob_moves_its_own_build_and_the_list_knob_every_listing(self):
        moved = {
            "debug": ("7m", "3m", "60m"), "release": ("8m", "3m", "90m"), "debug+gui": ("9m", "3m", "45m"),
        }
        self.assertEqual(self.plan_walls(**self.KNOBS), self.expected(moved))

    def test_the_planners_walls_cover_every_profile_and_the_gui_pass(self):
        for role in Role:
            walls, warnings = build.Walls.resolve(policy.ROLE_TABLE[role], base_env())
            with self.subTest(role=role.value):
                self.assertEqual(warnings, ())
                self.assertEqual(set(walls.build), set(Profile))
                for wall in (*walls.build.values(), walls.gui_feature_build, walls.list):
                    self.assertIsInstance(wall, str)

    def test_the_offline_release_build_takes_its_role_default_and_its_listing_the_list_knob(self):
        walls, _ = build.Walls.resolve(policy.ROLE_TABLE[Role.OFFLINE], base_env())
        self.assertEqual((walls.build[Profile.RELEASE], walls.list), ("13h", "10m"))
        self.assertEqual(policy.test_build_wall(policy.ROLE_TABLE[Role.OFFLINE], Profile.RELEASE, {}).value, "13h")
        self.assertEqual(policy.test_list_wall(base_env()).value, "10m")

    def test_the_role_report_carries_every_build_wall_and_the_list_wall(self):
        records = [record for record in role_policy_records(query_env()) if record["kind"] == "role"]
        self.assertEqual({record["role"] for record in records}, {role.value for role in Role})
        for record in records:
            resolved_walls = record["resolved"]
            with self.subTest(role=record["role"]):
                self.assertEqual(set(resolved_walls["build_walls"]), {profile.value for profile in Profile})
                for wall in resolved_walls["build_walls"].values():
                    self.assertIsInstance(wall, str)
                self.assertEqual(resolved_walls["list_wall"], "10m")
        (offline,) = [record for record in records if record["role"] == Role.OFFLINE.value]
        self.assertEqual(offline["resolved"]["build_walls"]["release"], "13h")


class TestDepInfoCheckRoles(unittest.TestCase):
    """(l) The task role checks harness dep-info; the role table no longer owns the refusal."""

    def test_the_task_role_checks_harness_dep_info(self):
        self.assertIs(policy.ROLE_TABLE[Role.TASK].harness_dep_info_check, True)
        self.assertFalse(policy.ROLE_TABLE[Role.TASK].force_scope_all, "premise: task narrows")

    def test_a_narrowing_role_policy_may_check_harness_dep_info(self):
        """The check names its pass's left-out file, so no role table pairing of the two is refused."""
        narrowed = dataclasses.replace(policy.ROLE_TABLE[Role.BACKGROUND], force_scope_all=False)
        self.assertEqual((narrowed.force_scope_all, narrowed.harness_dep_info_check), (False, True))
        self.assertFalse(policy.ROLE_TABLE[Role.OFFLINE].harness_dep_info_check, "premise: offline checks none")
        checking = dataclasses.replace(policy.ROLE_TABLE[Role.OFFLINE], harness_dep_info_check=True)
        self.assertEqual((checking.force_scope_all, checking.harness_dep_info_check), (False, True))


if __name__ == "__main__":
    unittest.main(verbosity=2)
