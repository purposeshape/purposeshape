#!/usr/bin/env python3
"""Tests for the adoption ratchet (tests/infra/adoption_ratchet.py).

The discovered member is the wrapper tests/infra/test_infra_adoption_ratchet.sh.
Contract: PRD docs/prds/v0_6/run-all-runner-infra-harness.md §3 D9; row grammar
in tests/infra/adoption-ratchet.manifest's header.
"""

import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = Path(__file__).resolve().parent
ENGINE = INFRA_DIR / "adoption_ratchet.py"

sys.path.insert(0, str(INFRA_DIR))

import adoption_ratchet as ar  # noqa: E402

DISCOVERY_ROW = "inline-discovery-loop"
# β #8681 rows over the run_all runner; δ #8689 re-globbed all three to
# RUN_ALL_FILES_GLOB so a construct moved into a lib the runner sources still
# counts.
MEMBER_SPAWN_ROW = "member-spawn-site"
RESULT_FAIL_ROW = "result-fail-recorder"
RUN_ALL_FILES_GLOB = "tests/infra/run_all*.sh"
# One code line of each run_all row's construct, as a moved lib would spell it.
RUN_ALL_ROW_CONSTRUCTS = {
    DISCOVERY_ROW: 'for x in "$INFRA_DIR"/test_*.sh; do :; done',
    MEMBER_SPAWN_ROW: '    env bash "$INFRA_DIR/$1"',
    RESULT_FAIL_ROW: '    echo "  RESULT: FAIL ($_name)"',
}
RAW_CAPTURE_ROW = "raw-print-plan-capture"
UNPIPED_CAPTURE_ROW = "unpiped-print-plan-capture"
KERNEL_DOUBLE_EVAL_ROW = "bespoke-kernel-double-eval"
KERNEL_DOUBLE_GEOMETRY_ROW = "bespoke-kernel-double-geometry"
KERNEL_DOUBLE_MESH_MORPH_ROW = "bespoke-kernel-double-mesh-morph"
EOF_TRASH_GUARD_ROW = "eof-trash-guard-call"
SEED_BASE_MKTEMP_ROW = "seed-base-mktemp"
Q_HOLDER_COPY_ROW = "q-holder-copy"
# λ #8712: the tasks-table test schema's one home is
# crates/reify-audit/tests/fixtures/tasks_db_schema.sql. One ERE, two rows: the
# shell members and the Python members, this file included. So every DDL
# fixture below spells the table name through TASKS_TABLE, never inline, or the
# Python row would count this file's own fixtures.
TASKS_SCHEMA_ROW = "inline-tasks-schema"
TASKS_SCHEMA_PY_ROW = "inline-tasks-schema-py"
TASKS_SCHEMA_ROW_GLOBS = {
    TASKS_SCHEMA_ROW: "tests/infra/*.sh",
    TASKS_SCHEMA_PY_ROW: "tests/infra/*.py",
}
TASKS_TABLE = "tasks"
# λ #8712: every PTODO hard-gate run reaches reify-audit through run_audit.
PTODO_RAW_AUDIT_CALL_ROW = "ptodo-raw-audit-call"
PTODO_TEST = "tests/infra/test_reify_audit_ptodo.sh"
# selector-resolution-factoring α (#8747): PRD
# docs/prds/v0_6/selector-resolution-factoring.md §5 rows 1-3.
SET_COMPOSITION_ROW = "selector-resolution-set-composition"
NORMAL_CONE_ROW = "selector-resolution-normal-cone"
ATTRIBUTE_TABLE_WALK_ROW = "selector-resolution-attribute-table-walk"
SELECTOR_RESOLUTION_ROWS = (SET_COMPOSITION_ROW, NORMAL_CONE_ROW, ATTRIBUTE_TABLE_WALK_ROW)
# warm-lane S20 L1 (#8624): PRD
# docs/prds/v0_6/warm-lane-scripts-one-lock-one-env-one-oracle.md L1, R7 M7.
# scripts/lib_lane_lock.sh is the one owner of the lane-lock path and FD open.
LANE_LOCK_PATH_ROW = "lane-lock-path-construction"
LANE_LOCK_EXEC_ROW = "lane-lock-exec-open"
LANE_LOCK_ROWS = (LANE_LOCK_PATH_ROW, LANE_LOCK_EXEC_ROW)
LANE_LOCK_SCRIPTS = (
    "scripts/seed-warm-lane.sh",
    "scripts/thin-warm-lane.sh",
    "scripts/warm-lane-gc.sh",
    "scripts/warm-lane-lock-guard.sh",
    "scripts/warm-lane-audit.sh",
)
# warm-lane S20 L3 (#8641): PRD
# docs/prds/v0_6/warm-lane-scripts-one-lock-one-env-one-oracle.md L3, R7 M7.
# scripts/lib_task_status.sh is the one home of the status-oracle invocation
# and of the done|cancelled terminal predicate.
STATUS_ORACLE_ROW = "status-oracle-invocation"
DONE_CANCELLED_ROW = "done-cancelled-arm"
STATUS_ORACLE_ROWS = (STATUS_ORACLE_ROW, DONE_CANCELLED_ROW)
STATUS_ORACLE_CONSUMERS = (
    "scripts/warm-lane-audit.sh",
    "scripts/warm-lane-preflight.sh",
    "scripts/warm-lane-degenerate-ref-check.sh",
)
S20_L3_OWNER = "S20 L3 #8641"
WARM_LANE_SCRIPTS_GLOB = "scripts/warm-lane-*.sh"
# scripts/lib_lane_entry.sh is the one home of the lane-entry helpers; the
# row's ceiling is warm-lane-gc.sh's ruled residual (two definitions) alone.
ENTRY_HELPER_ROW = "entry-helper-def"
ENTRY_HELPER_RESIDUAL_FILE = "scripts/warm-lane-gc.sh"
# κ #8707: the cpu-load-governance ROW verdict predicates moved into
# tests/infra/cpu_gov_instrument.py; bash keeps only the orchestration probes.
BASH_ROW_PREDICATE_ROW = "bash-row-predicate"
BASH_ROW_PREDICATE_MOVED_ROW = "bash-row-predicate-moved"
GOVERNANCE_FILES_GLOB = "tests/infra/test_cpu_load_governance*.sh"
# The crate each bespoke-kernel-double row scans.
KERNEL_DOUBLE_ROW_CRATES = {
    KERNEL_DOUBLE_EVAL_ROW: "reify-eval",
    KERNEL_DOUBLE_GEOMETRY_ROW: "reify-geometry",
    KERNEL_DOUBLE_MESH_MORPH_ROW: "reify-mesh-morph",
}


def parse(text):
    return ar.parse_manifest(text, "fixture.manifest")


class TempRoot(unittest.TestCase):
    """A per-test temp dir standing in for the repo root."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def run_cli(self, manifest_text, *, files=()):
        manifest = self.write("ratchet.manifest", manifest_text)
        for rel, text in files:
            self.write(rel, text)
        return subprocess.run(
            [sys.executable, str(ENGINE), "--manifest", str(manifest),
             "--root", str(self.root)],
            capture_output=True, text=True, check=False)


class ParseManifest(unittest.TestCase):

    def test_well_formed_row(self):
        (row,) = parse("demo-row | foo[0-9]+ | tests/infra/a.sh | 3 | α #8678\n")
        self.assertEqual(row.pattern_id, "demo-row")
        self.assertTrue(row.pattern.search("foo42"))
        self.assertEqual(row.path_glob, "tests/infra/a.sh")
        self.assertEqual(row.ceiling, 3)
        self.assertEqual(row.owner, "α #8678")
        self.assertEqual(row.manifest_line, 1)

    def test_alternation_survives_the_column_separator(self):
        (row,) = parse("alt | reify_git_env_scrub (bash|env) | a.sh | 0 | o\n")
        self.assertEqual(row.pattern.pattern, "reify_git_env_scrub (bash|env)")
        (spaced,) = parse("spaced | left | right | a.sh | 0 | o\n")
        self.assertEqual(spaced.pattern.pattern, "left | right")

    def test_comments_and_blank_lines_are_ignored(self):
        rows = parse("# header | x | y | 0 | z\n\n   # indented\nreal | x | a.sh | 0 | o\n")
        self.assertEqual([r.pattern_id for r in rows], ["real"])
        self.assertEqual(rows[0].manifest_line, 4)

    def assert_rejected(self, row_line):
        text = "# header\ngood-row | x | a.sh | 0 | o\n" + row_line + "\n"
        with self.assertRaises(ar.ManifestError) as caught:
            parse(text)
        self.assertIn("fixture.manifest:3", str(caught.exception))

    def test_malformed_rows_name_their_line(self):
        cases = {
            "fewer than 5 fields": "short | x | a.sh | 0",
            "non-integer ceiling": "bad-ceiling | x | a.sh | many | o",
            "negative ceiling": "neg-ceiling | x | a.sh | -1 | o",
            "non-kebab id": "Bad_Id | x | a.sh | 0 | o",
            "uncompilable ERE": "bad-ere | ( | a.sh | 0 | o",
            "POSIX bracket class": "posix-class | foo[[:space:]]bar | a.sh | 0 | o",
            "backreference": r"backref | (a)\1 | a.sh | 0 | o",
            "class shorthand": r"shorthand | foo\d+ | a.sh | 0 | o",
            "word-boundary anchor": r"boundary | \bfoo | a.sh | 0 | o",
            "backslash inside brackets": r"bracket-escape | [\.]sh | a.sh | 0 | o",
            "extension group": "ext-group | (?:foo)bar | a.sh | 0 | o",
            "lazy quantifier": "lazy | fo*?o | a.sh | 0 | o",
            "duplicate id": "good-row | y | a.sh | 0 | o",
            "empty owner": "no-owner | x | a.sh | 0 |  ",
            "absolute path": "abs-path | x | /etc/passwd | 0 | o",
            "dot-dot path": "up-path | x | tests/../../a.sh | 0 | o",
        }
        for label, row_line in cases.items():
            with self.subTest(label):
                self.assert_rejected(row_line)

    def test_portable_constructs_are_accepted(self):
        for ere in (r"\$[{]?x[}]?", r"test_\*\.sh", "[.]sh", "[]a]", r"a\\d",
                    r"\(?x", "a{2,3}", "(foo|bar)+"):
            with self.subTest(ere):
                (row,) = parse(f"portable | {ere} | a.sh | 0 | o\n")
                self.assertEqual(row.pattern.pattern, ere)

    def test_zero_rows_is_rejected(self):
        with self.assertRaises(ar.ManifestError) as caught:
            parse("# only a header\n\n")
        self.assertIn("fixture.manifest", str(caught.exception))


class CodeLineHits(unittest.TestCase):

    def test_counts_code_lines_only(self):
        text = ("needle on code\n"
                "# needle in a comment\n"
                "    # needle in an indented comment\n"
                "echo needle  # with a trailing comment\n"
                "nothing here\n")
        pattern = re.compile("needle")
        self.assertEqual(ar.code_line_hits(text, pattern), (1, 4))


class Evaluate(TempRoot):

    def result(self, manifest_text):
        (result,) = ar.evaluate(parse(manifest_text), self.root)
        return result

    def test_count_at_ceiling_is_clean(self):
        self.write("a.sh", "needle\nneedle\n")
        result = self.result("r | needle | a.sh | 2 | owner-x\n")
        self.assertEqual(result.count, 2)
        self.assertIsNone(result.violation)

    def test_count_above_ceiling_names_row_owner_and_locations(self):
        self.write("a.sh", "needle SOURCE_TEXT_ONE\nquiet\nneedle SOURCE_TEXT_TWO\n")
        result = self.result("over-row | needle | a.sh | 1 | owner-x\n")
        self.assertEqual(result.count, 2)
        violation = result.violation
        self.assertIsNotNone(violation)
        for fragment in ("over-row", "owner-x", "2", "ceiling 1", "a.sh:1", "a.sh:3"):
            self.assertIn(fragment, violation)
        self.assertNotIn("SOURCE_TEXT", violation)

    def test_count_below_ceiling_is_clean(self):
        self.write("a.sh", "needle\n")
        self.assertIsNone(self.result("r | needle | a.sh | 5 | o\n").violation)

    def test_glob_path_sums_hits_across_files(self):
        self.write("tests/infra/one.sh", "needle\n")
        self.write("tests/infra/two.sh", "needle\nneedle\n")
        self.write("tests/infra/skip.txt", "needle\n")
        result = self.result("g | needle | tests/infra/*.sh | 3 | o\n")
        self.assertEqual(result.count, 3)
        self.assertEqual(result.files, ("tests/infra/one.sh", "tests/infra/two.sh"))
        self.assertIsNone(result.violation)

    def test_path_matching_no_file_is_a_violation(self):
        violation = self.result("stale-row | needle | gone/*.sh | 0 | o\n").violation
        self.assertIsNotNone(violation)
        self.assertIn("stale-row", violation)


class Cli(TempRoot):

    def test_clean_tree_exits_0(self):
        proc = self.run_cli("r | needle | a.sh | 1 | o\n", files=[("a.sh", "needle\n")])
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_violation_exits_1_and_names_the_row(self):
        proc = self.run_cli("loud-row | needle | a.sh | 0 | o\n",
                            files=[("a.sh", "needle\n")])
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertIn("loud-row", proc.stdout)

    def test_malformed_manifest_exits_2(self):
        proc = self.run_cli("broken | ( | a.sh | 0 | o\n", files=[("a.sh", "x\n")])
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)


class RealManifest(TempRoot):

    def real_row(self, pattern_id):
        rows = {row.pattern_id: row for row in ar.load_manifest(ar.DEFAULT_MANIFEST)}
        self.assertIn(pattern_id, sorted(rows))
        return rows[pattern_id]

    def discovery_row(self):
        return self.real_row(DISCOVERY_ROW)

    def raw_capture_row(self):
        return self.real_row(RAW_CAPTURE_ROW)

    def unpiped_capture_row(self):
        return self.real_row(UNPIPED_CAPTURE_ROW)

    def test_discovery_row_holds_every_run_all_file_at_zero(self):
        row = self.discovery_row()
        self.assertEqual(row.path_glob, RUN_ALL_FILES_GLOB)
        self.assertEqual(row.ceiling, 0)

    def test_spawn_and_fail_recorder_rows_hold_every_run_all_file_at_one(self):
        for pattern_id in (MEMBER_SPAWN_ROW, RESULT_FAIL_ROW):
            with self.subTest(pattern_id):
                row = self.real_row(pattern_id)
                self.assertEqual(row.path_glob, RUN_ALL_FILES_GLOB)
                self.assertEqual(row.ceiling, 1)

    def test_run_all_rows_count_a_construct_moved_into_a_lib(self):
        self.write("tests/infra/run_all.sh", "")
        for pattern_id, construct in RUN_ALL_ROW_CONSTRUCTS.items():
            with self.subTest(pattern_id):
                row = self.real_row(pattern_id)
                self.write("tests/infra/run_all_moved_lib.sh", construct + "\n")
                (result,) = ar.evaluate((row,), self.root)
                self.assertEqual(result.count, 1)

    def test_discovery_row_matches_every_historical_loop_shape(self):
        pattern = self.discovery_row().pattern
        for shape in ('for _ra_co_file in "$INFRA_DIR"/test_*.sh; do',
                      'for _ra_subset_file in "$INFRA_DIR"/test_*.sh; do',
                      '    for test_file in "$INFRA_DIR"/test_*.sh; do',
                      'for f in "${INFRA_DIR}"/test_*.sh; do'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_discovery_row_matches_every_other_glob_form(self):
        pattern = self.discovery_row().pattern
        for shape in ('for f in "$INFRA_DIR/test_"*.sh; do',
                      "for f in \"$INFRA_DIR\"/test_'*'.sh; do",
                      'compgen -G "$INFRA_DIR/test_*.sh"',
                      "find \"$INFRA_DIR\" -maxdepth 1 -name 'test_*.sh'",
                      'ls "$INFRA_DIR"/test_*.sh',
                      'done < <(find "$INFRA_DIR" -name "test_*.sh" | sort)',
                      '    test_*.sh) members+=("$name") ;;'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_discovery_row_ignores_the_lib_producer(self):
        pattern = self.discovery_row().pattern
        self.assertIsNone(pattern.search('done < <(classification_discovered_set "$INFRA_DIR")'))

    def test_re_adding_inline_discovery_reds_the_row(self):
        row = self.discovery_row()
        target = self.root / "tests/infra/run_all.sh"
        target.parent.mkdir(parents=True)
        for added in ('for x in "$INFRA_DIR"/test_*.sh; do :; done\n',
                      'mapfile -t members < <(compgen -G "$INFRA_DIR/test_*.sh")\n'):
            with self.subTest(added):
                shutil.copyfile(REPO_ROOT / "tests/infra/run_all.sh", target)
                with target.open("a") as fh:
                    fh.write(added)
                (result,) = ar.evaluate((row,), self.root)
                self.assertEqual(result.count, 1)
                self.assertIsNotNone(result.violation)

    def test_raw_capture_row_scans_every_infra_shell_member(self):
        self.assertEqual(self.raw_capture_row().path_glob, "tests/infra/test_*.sh")

    def test_raw_capture_row_holds_infra_members_at_zero(self):
        self.assertEqual(self.raw_capture_row().ceiling, 0)

    def test_raw_capture_row_matches_every_historical_raw_capture(self):
        pattern = self.raw_capture_row().pattern
        for shape in (
            r'''LINT_PLAN_SEGS="$(bash "$REPO_ROOT/scripts/verify.sh" lint --scope all --include-infra --print-plan | grep -v '^#')"''',
            r'''TEST_PLAN_SEGS="$(bash "$REPO_ROOT/scripts/verify.sh" test --profile both --scope all --include-infra --print-plan | grep -v '^#')"''',
            r'''PLAN_LINT="$(bash "$VERIFY" lint --scope all --print-plan 2>/dev/null | grep -v '^#')"''',
            r'''MERGE_PLAN="$(DF_VERIFY_ROLE=merge bash "$VERIFY" all --scope all --print-plan 2>/dev/null | grep -v '^#')" || true''',
            r'''bash -c "! bash '$REPO_ROOT/scripts/verify.sh' test --scope all --include-infra --print-plan | grep -v '^#' | grep -q 'tests/infra/run_all\.sh'"''',
        ):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_raw_capture_row_ignores_the_capture_lib_forms(self):
        pattern = self.raw_capture_row().pattern
        for shape in (
            'capture_print_plan LINT_PLAN_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \\',
            '    bash "$REPO_ROOT/scripts/verify.sh" lint --scope all --include-infra '
            "--print-plan || true",
            r'''LINT_PLAN_SEGS="$(plan_strip_comments "$LINT_PLAN_FULL")"''',
            r'''_plan_segs() { printf '%s\n' "$1" | grep -v '^#' || true; }''',
            '    env DF_VERIFY_ROLE=merge bash "$VERIFY" all --scope all '
            "--print-plan 2>/dev/null || true",
            '''assert "W3: verify.sh all --print-plan still emits 'verify.sh psi-gate'" \\''',
        ):
            with self.subTest(shape):
                self.assertIsNone(pattern.search(shape))

    def test_unpiped_capture_row_scans_every_infra_shell_member(self):
        self.assertEqual(self.unpiped_capture_row().path_glob, "tests/infra/test_*.sh")

    def test_unpiped_capture_row_holds_infra_members_at_zero(self):
        self.assertEqual(self.unpiped_capture_row().ceiling, 0)

    def test_unpiped_capture_row_matches_every_historical_unpiped_capture(self):
        pattern = self.unpiped_capture_row().pattern
        for shape in (
            r'''MERGE_PLAN_FULL="$(DF_VERIFY_ROLE=merge bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan)"''',
            r'''PLAN_OUT="$(cd "$FIX_B" && bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan 2>/dev/null)" || true''',
            'TASK_TEST_PLAN="$(DF_VERIFY_ROLE=task bash "$REPO_ROOT/scripts/verify.sh" test '
            '--scope all --print-plan \\',
            r'''TT_GUI_PASS="$(_gui_feature_pass_lines "$(bash "$REPO_ROOT/scripts/verify.sh" test --profile debug --scope all --include-infra --test-threads=3 --print-plan 2>/dev/null)")"''',
            r'''    bash "$VERIFY" test --print-plan 2>/dev/null || true)"''',
            r'''    bash "$VERIFY" test --scope all --print-plan 2>"$_ERR")" || true''',
            r'''    bash "$VERIFY" test --scope all --print-plan 2>&1 >/dev/null)" || true''',
            r'''        bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan)" || return 1''',
            r'''PLAN_E2E="$(bash "$RUN_OFFLINE_DEEP" --test-threads=2 --print-plan 2>/dev/null)" || E2E_RC=$?''',
            r'''NX0_FULL="$(nx_run bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan)"''',
        ):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_unpiped_capture_row_ignores_the_capture_lib_forms_and_non_captures(self):
        pattern = self.unpiped_capture_row().pattern
        for shape in (
            'capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \\',
            r'''    env -C "$FIX_B" bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan 2>/dev/null || true''',
            '        bash -c \'cd "$1" && exec env PATH="$2:$PATH" bash scripts/verify.sh all '
            '--profile debug --scope staged --include-infra --print-plan 2>"$3"\' \\',
            r'''assert "S1 knob-off/merge: PLAN_S1 non-empty (verify.sh --print-plan OK)" _nonempty "$PLAN_S1"''',
            '    bash -c \'DF_VERIFY_ROLE=task bash "$1/scripts/verify.sh" test --scope all '
            '--print-plan >/dev/null 2>&1\' \\',
            r'''_real_print_plan() { ( cd "$_REPO_ROOT" && bash scripts/verify.sh lint --print-plan 2>/dev/null ); }''',
            r'''MERGE_TEST_PLAN="$(plan_strip_comments "$MERGE_PLAN_FULL")"''',
            'assert "TEST_PLAN_SEGS: --print-plan capture complete (structural markers present, '
            'load-robust)" \\',
            r'''bash "$RUN_OFFLINE_DEEP" --print-plan >"$_t4_pass_stdout" 2>"$_t4_pass_stderr" || true''',
            r'''fixture_plan "plan_for_branch" PLAN_OUT "$FIX_B" bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan''',
        ):
            with self.subTest(shape):
                self.assertIsNone(pattern.search(shape))

    def test_re_adding_an_unpiped_capture_reds_the_row(self):
        row = self.unpiped_capture_row()
        self.write("tests/infra/test_x.sh",
                   'PLAN="$(bash "$VERIFY" test --scope all --print-plan 2>/dev/null)" || true\n'
                   'TWO_LINE="$(DF_VERIFY_ROLE=task \\\n'
                   '    bash "$VERIFY" test --print-plan 2>/dev/null || true)"\n')
        (result,) = ar.evaluate((row,), self.root)
        self.assertEqual(result.count, 2)
        self.assertEqual(result.violation is not None, row.ceiling < 2)

    def kernel_double_rows(self):
        return {pattern_id: self.real_row(pattern_id) for pattern_id in KERNEL_DOUBLE_ROW_CRATES}

    def test_eof_trash_guard_row_holds_every_infra_shell_file_at_zero(self):
        row = self.real_row(EOF_TRASH_GUARD_ROW)
        self.assertEqual(row.path_glob, "tests/infra/*.sh")
        self.assertEqual(row.ceiling, 0)

    def test_eof_trash_guard_row_matches_every_hand_placed_shape(self):
        pattern = self.real_row(EOF_TRASH_GUARD_ROW).pattern
        for shape in ("    assert_no_shared_trash_litter",
                      "    assert_shared_trash_litter_detector_live",
                      'assert "TRASH2: x" assert_no_shared_trash_litter'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_eof_trash_guard_row_ignores_definitions_registrations_and_captures(self):
        pattern = self.real_row(EOF_TRASH_GUARD_ROW).pattern
        for shape in ("assert_no_shared_trash_litter() {",
                      "    test_register_finalizer assert_no_shared_trash_litter",
                      '    _assert_no_shared_trash_litter "$_SHARED_TRASH_DIR" "$R8_SNAP" "$R8_STEM"',
                      '_out_clean="$(assert_no_shared_trash_litter 2>&1)"; _rc_clean=$?'):
            with self.subTest(shape):
                self.assertIsNone(pattern.search(shape))

    def test_seed_base_mktemp_row_holds_every_infra_shell_file_at_zero(self):
        row = self.real_row(SEED_BASE_MKTEMP_ROW)
        self.assertEqual(row.path_glob, "tests/infra/*.sh")
        self.assertEqual(row.ceiling, 0)

    def test_seed_base_mktemp_row_matches_every_historical_base_parent(self):
        pattern = self.real_row(SEED_BASE_MKTEMP_ROW).pattern
        for shape in ('B_BASE_PARENT="$(mktemp -d /tmp/test-seed-B-parent-XXXXXX)"',
                      'J5_PARENT="$(mktemp -d /tmp/test-seed-J5-parent-XXXXXX)"',
                      'SOAK_BASE_PARENT="$(mktemp -d /tmp/test-seed-lock-soak-base-XXXXXX)"'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_seed_base_mktemp_row_ignores_the_constructor_and_other_mktemps(self):
        pattern = self.real_row(SEED_BASE_MKTEMP_ROW).pattern
        for shape in ('R2_BASE_PARENT="$(_make_base R2)"',
                      'STUB_DIR="$(mktemp -d /tmp/test-seed-warm-lane-stub-XXXXXX)"'):
            with self.subTest(shape):
                self.assertIsNone(pattern.search(shape))

    def test_q_holder_copy_row_holds_every_infra_shell_file_at_zero(self):
        row = self.real_row(Q_HOLDER_COPY_ROW)
        self.assertEqual(row.path_glob, "tests/infra/*.sh")
        self.assertEqual(row.ceiling, 0)

    def test_q_holder_copy_row_matches_the_historical_hand_copy(self):
        pattern = self.real_row(Q_HOLDER_COPY_ROW).pattern
        self.assertIsNotNone(pattern.search(
            '( flock -x 9 && touch "$Q_READY1" && sleep 300 ) 9>"$Q_LOCK1" &'))

    def test_q_holder_copy_row_ignores_the_helpers_own_holder(self):
        pattern = self.real_row(Q_HOLDER_COPY_ROW).pattern
        self.assertIsNone(pattern.search(
            '    ( flock -x 9 && touch "$ready" && sleep 300 ) 9>"$lock" &'))

    def test_tasks_schema_rows_hold_every_infra_shell_and_python_file_at_zero(self):
        rows = {pattern_id: self.real_row(pattern_id) for pattern_id in TASKS_SCHEMA_ROW_GLOBS}
        for pattern_id, path_glob in TASKS_SCHEMA_ROW_GLOBS.items():
            with self.subTest(pattern_id):
                self.assertEqual(rows[pattern_id].path_glob, path_glob)
                self.assertEqual(rows[pattern_id].ceiling, 0)
        self.assertEqual(len({row.pattern.pattern for row in rows.values()}), 1)

    def test_tasks_schema_py_row_scans_this_file(self):
        (result,) = ar.evaluate((self.real_row(TASKS_SCHEMA_PY_ROW),), REPO_ROOT)
        self.assertIn("tests/infra/test_infra_adoption_ratchet.py", result.files)
        self.assertEqual(result.count, 0)

    def test_tasks_schema_row_matches_every_historical_copy(self):
        pattern = self.real_row(TASKS_SCHEMA_ROW).pattern
        for shape in (f'CREATE TABLE {TASKS_TABLE} (',
                      f'    "CREATE TABLE {TASKS_TABLE} (tag TEXT NOT NULL, id INTEGER NOT NULL, "'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_tasks_schema_row_matches_every_other_ddl_spelling(self):
        pattern = self.real_row(TASKS_SCHEMA_ROW).pattern
        for shape in (f'create table {TASKS_TABLE} (tag text);',
                      f'CREATE  TABLE   {TASKS_TABLE} (',
                      f'CREATE TABLE IF NOT EXISTS {TASKS_TABLE} (',
                      f'create table if not exists "{TASKS_TABLE}" (',
                      f"CREATE TABLE '{TASKS_TABLE}'(",
                      f'CREATE TABLE `{TASKS_TABLE}` (',
                      f'CREATE TABLE {TASKS_TABLE.upper()} (',
                      f'CREATE TABLE {TASKS_TABLE}',
                      f'    con.execute("CREATE TABLE {TASKS_TABLE} (id INTEGER)")'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_tasks_schema_row_ignores_seeding_and_other_tables(self):
        pattern = self.real_row(TASKS_SCHEMA_ROW).pattern
        for line in ('con.executescript(pathlib.Path(sys.argv[2]).read_text(encoding="utf-8"))',
                     f'CREATE TABLE {TASKS_TABLE}_archive (',
                     "        echo 'create table symbols(id text primary key, file text, name text);'"):
            with self.subTest(line):
                self.assertIsNone(pattern.search(line))

    def test_tasks_schema_row_leaves_the_escaped_production_schema_uncounted(self):
        # Known blind spot, pinned so it cannot change silently: the
        # backslash-escaped production-verbatim schema in
        # test_task_branch_contamination_sweep.sh. Task #8923 owns giving it a
        # home, widening the ERE and flipping this to assertIsNotNone.
        pattern = self.real_row(TASKS_SCHEMA_ROW).pattern
        self.assertIsNone(pattern.search(rf'CREATE TABLE IF NOT EXISTS \"{TASKS_TABLE}\" ('))

    def test_inline_copy_in_a_new_infra_shell_member_reds_the_tasks_schema_row(self):
        row = self.real_row(TASKS_SCHEMA_ROW)
        self.write("tests/infra/test_some_new_member.sh",
                   f'sqlite3 "$db" "create table if not exists {TASKS_TABLE} (id INTEGER);"\n')
        (result,) = ar.evaluate((row,), self.root)
        self.assertEqual(result.count, 1)
        self.assertIsNotNone(result.violation)

    def test_inline_copy_in_a_new_infra_python_member_reds_the_tasks_schema_py_row(self):
        row = self.real_row(TASKS_SCHEMA_PY_ROW)
        self.write("tests/infra/test_some_new_member.py",
                   'import sqlite3\n'
                   'con = sqlite3.connect(db)\n'
                   f'con.execute("CREATE TABLE {TASKS_TABLE} (id INTEGER, status TEXT)")\n')
        (result,) = ar.evaluate((row,), self.root)
        self.assertEqual(result.hits, ("tests/infra/test_some_new_member.py:3",))
        self.assertIsNotNone(result.violation)

    def test_ptodo_raw_audit_call_row_holds_the_ptodo_test_to_run_audits_one_call(self):
        row = self.real_row(PTODO_RAW_AUDIT_CALL_ROW)
        self.assertEqual(row.path_glob, PTODO_TEST)
        self.assertEqual(row.ceiling, 1)

    def test_ptodo_raw_audit_call_row_matches_every_raw_invocation_shape(self):
        pattern = self.real_row(PTODO_RAW_AUDIT_CALL_ROW).pattern
        for shape in ('    "$REIFY_AUDIT_BIN" \\',
                      'out="$("$REIFY_AUDIT_BIN" --pattern PTODO)"',
                      'env -u FOO "$REIFY_AUDIT_BIN" --pattern PTODO',
                      'set +e; "$REIFY_AUDIT_BIN" --pattern PTODO',
                      '        "$REIFY_AUDIT_BIN" "$@" >/dev/null 2>"$_err_tmp" || rc=$?',
                      # The braced and unquoted spellings of the variable.
                      '"${REIFY_AUDIT_BIN}" --pattern PTODO',
                      'out="$("${REIFY_AUDIT_BIN}" --pattern PTODO)"',
                      '$REIFY_AUDIT_BIN --pattern PTODO',
                      '${REIFY_AUDIT_BIN} --pattern PTODO',
                      '"${REIFY_AUDIT_BIN:-/opt/reify-audit}" --pattern PTODO',
                      # Behind a compound-command or negation keyword.
                      'if "$REIFY_AUDIT_BIN" --pattern PTODO; then',
                      '    if ! "$REIFY_AUDIT_BIN" --pattern PTODO; then',
                      'elif "$REIFY_AUDIT_BIN" --pattern PTODO; then',
                      '! "$REIFY_AUDIT_BIN" --pattern PTODO',
                      'while "$REIFY_AUDIT_BIN" --pattern PTODO; do :; done',
                      'until "${REIFY_AUDIT_BIN}" --pattern PTODO; do :; done',
                      # Behind a wrapper command.
                      'timeout 60 "$REIFY_AUDIT_BIN" --pattern PTODO',
                      'command "$REIFY_AUDIT_BIN" --pattern PTODO',
                      'exec "$REIFY_AUDIT_BIN" --pattern PTODO'):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_ptodo_raw_audit_call_row_ignores_non_invocations(self):
        pattern = self.real_row(PTODO_RAW_AUDIT_CALL_ROW).pattern
        for line in ('if [ -x "$REIFY_AUDIT_BIN" ]; then',
                     'if [ ! -x "${REIFY_AUDIT_BIN}" ]; then',
                     'if [ "$a" != "$REIFY_AUDIT_BIN" ]; then',
                     'REIFY_AUDIT_BIN="${REIFY_AUDIT_BIN:-$REPO_ROOT/target/release/reify-audit}"',
                     'reify_audit_guard "$REIFY_AUDIT_BIN" rebuild-budget-safe "$REPO_ROOT" 2>&1',
                     'if "$REIFY_AUDIT_BIN_OLD" --pattern PTODO; then',
                     'command -v "$REIFY_AUDIT_BIN" >/dev/null',
                     "    echo \"reify-audit binary absent at '$REIFY_AUDIT_BIN' — hard gate could not run\" >&2"):
            with self.subTest(line):
                self.assertIsNone(pattern.search(line))

    def test_re_adding_a_raw_audit_call_reds_the_ptodo_row(self):
        row = self.real_row(PTODO_RAW_AUDIT_CALL_ROW)
        target = self.root / PTODO_TEST
        target.parent.mkdir(parents=True)
        shutil.copyfile(REPO_ROOT / PTODO_TEST, target)
        (before,) = ar.evaluate((row,), self.root)
        with target.open("a") as fh:
            fh.write('"$REIFY_AUDIT_BIN" --pattern PTODO --project-root "$FIX_X" >/dev/null 2>/dev/null\n')
        (result,) = ar.evaluate((row,), self.root)
        self.assertEqual(result.count, before.count + 1)
        self.assertIsNotNone(result.violation)

    def test_kernel_double_rows_scan_one_crate_each_with_one_ere(self):
        rows = self.kernel_double_rows()
        for pattern_id, crate in KERNEL_DOUBLE_ROW_CRATES.items():
            with self.subTest(pattern_id):
                self.assertEqual(rows[pattern_id].path_glob, f"crates/{crate}/**/*.rs")
        self.assertEqual(len({row.pattern.pattern for row in rows.values()}), 1)

    def test_kernel_double_ere_matches_every_impl_shape(self):
        pattern = self.real_row(KERNEL_DOUBLE_EVAL_ROW).pattern
        for shape in ("impl GeometryKernel for Foo {",
                      "    impl reify_ir::GeometryKernel for ExportRecordingKernel {",
                      "impl<H: KernelAttributeHook> GeometryKernel for HookKernel<H> {",
                      "impl<K: GeometryKernel + ?Sized> GeometryKernel for ObservingKernel<K> {"):
            with self.subTest(shape):
                self.assertIsNotNone(pattern.search(shape))

    def test_kernel_double_ere_ignores_comments_other_traits_and_trait_objects(self):
        pattern = self.real_row(KERNEL_DOUBLE_EVAL_ROW).pattern
        for shape in ("// impl GeometryKernel for Foo {",
                      "impl KernelAttributeHook for Foo {",
                      "fn make() -> Box<dyn GeometryKernel> {",
                      "let k: &dyn GeometryKernel = &kernel;"):
            with self.subTest(shape):
                self.assertIsNone(pattern.search(shape))

    def test_adding_a_kernel_double_raises_its_crates_count(self):
        for pattern_id, row in self.kernel_double_rows().items():
            with self.subTest(pattern_id):
                rel = f"crates/{KERNEL_DOUBLE_ROW_CRATES[pattern_id]}/src/lib.rs"
                target = self.root / rel
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(REPO_ROOT / rel, target)
                (before,) = ar.evaluate((row,), self.root)
                with target.open("a") as fh:
                    fh.write("impl GeometryKernel for Extra {\n")
                (after,) = ar.evaluate((row,), self.root)
                self.assertEqual(after.count, before.count + 1)

    def test_selector_resolution_rows_hold_one_home_each(self):
        for pattern_id in SELECTOR_RESOLUTION_ROWS:
            with self.subTest(pattern_id):
                row = self.real_row(pattern_id)
                self.assertEqual(row.ceiling, 1)
                self.assertEqual(row.owner, "α #8747")

    def test_selector_resolution_eres_match_their_historical_duplicates(self):
        shapes = {
            SET_COMPOSITION_ROW: ("        SelectorNode::Difference(a, b) => {",),
            NORMAL_CONE_ROW: ("let cos = dot3(normal, target).clamp(-1.0, 1.0);",
                              "if dot3(n1, n2).clamp(-1.0, 1.0).acos() <= angular_tol_rad {"),
            ATTRIBUTE_TABLE_WALK_ROW: (
                ".map(|(kernel_handle, attr)| (attr.local_index, kernel_handle.id))",),
        }
        for pattern_id, lines in shapes.items():
            pattern = self.real_row(pattern_id).pattern
            for line in lines:
                with self.subTest(pattern_id=pattern_id, line=line):
                    self.assertEqual(ar.code_line_hits(line, pattern), (1,))

    def test_set_composition_ere_ignores_a_first_leaf_walk(self):
        pattern = self.real_row(SET_COMPOSITION_ROW).pattern
        self.assertEqual(
            ar.code_line_hits("SelectorNode::Difference(a, _) => first_leaf(a)", pattern), ())

    def test_selector_file_rows_cover_the_three_selector_modules(self):
        for pattern_id in (SET_COMPOSITION_ROW, NORMAL_CONE_ROW):
            with self.subTest(pattern_id):
                (result,) = ar.evaluate((self.real_row(pattern_id),), REPO_ROOT)
                for rel in ("crates/reify-eval/src/topology_selectors.rs",
                            "crates/reify-eval/src/selector_vocabulary_v2.rs",
                            "crates/reify-eval/src/selector_resolve.rs"):
                    self.assertIn(rel, result.files)

    def test_re_adding_a_composition_arm_reds_the_row(self):
        row = self.real_row(SET_COMPOSITION_ROW)
        rel = "crates/reify-eval/src/selector_resolve.rs"
        target = self.root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO_ROOT / rel, target)
        (before,) = ar.evaluate((row,), self.root)
        self.assertEqual(before.count, 1)
        self.assertIsNone(before.violation)
        with target.open("a") as fh:
            fh.write("        SelectorNode::Difference(a, b) => {\n")
        (after,) = ar.evaluate((row,), self.root)
        self.assertEqual(after.count, 2)
        self.assertIsNotNone(after.violation)

    def test_lane_lock_rows_hold_every_warm_lane_lock_script_at_zero(self):
        for pattern_id in LANE_LOCK_ROWS:
            with self.subTest(pattern_id):
                row = self.real_row(pattern_id)
                self.assertEqual(row.ceiling, 0)
                self.assertEqual(row.owner, "S20 L1 #8624")
                (result,) = ar.evaluate((row,), REPO_ROOT)
                for rel in LANE_LOCK_SCRIPTS:
                    self.assertIn(rel, result.files)

    def test_lane_lock_path_row_matches_every_historical_construction(self):
        pattern = self.real_row(LANE_LOCK_PATH_ROW).pattern
        for shape in ('LANE_LOCK="${LANE_DIR}.lock"',
                      '        local lane_lock="${WORKTREES_DIR}/${name}.lock"',
                      '        local orphan_lock="${WORKTREES_DIR}/${name}.lock"',
                      'LOCK="${LOCK_PATH:-$MOUNT/$LANE.lock}"',
                      '    live="$(_probe_live "$MOUNT/$name.lock")"',
                      '_p "$1.lock"',
                      '_p "${1}.lock"'):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), (1,))

    def test_lane_lock_path_row_ignores_gen_locks_other_sidecars_and_lib_calls(self):
        pattern = self.real_row(LANE_LOCK_PATH_ROW).pattern
        for shape in ('        if { exec 9<"${gen}.lock"; } 2>/dev/null && flock -s 9; then',
                      'touch "$base/target.gen.1.lock"',
                      'stamp="${LANE_DIR}.seed-stamp.json"',
                      'an EXCLUSIVE flock on the sibling ${LANE_DIR}.lock across the whole run',
                      'LANE_LOCK="$(lane_lock_path "$LANE_DIR")"'):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), ())

    def test_lane_lock_exec_row_matches_write_opens_and_ignores_closes_and_reads(self):
        pattern = self.real_row(LANE_LOCK_EXEC_ROW).pattern
        # Includes bash's dynamic-FD `{var}` form and `>>` / `<>` opens, the
        # likeliest ways to open a lane lock outside the lib without a number.
        for shape in ('exec 9>"$LANE_LOCK"', '        exec 8>"$lane_lock"',
                      'exec {fd}>"$l"', '  if ! exec {lock_fd}>>"$lock"; then',
                      'exec 8<>"$l"', 'exec {fd}<>"$l"'):
            with self.subTest(match=shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), (1,))
        for shape in ('exec 8>&-', '        exec 9>&- || true', 'exec 9<"${gen}.lock"',
                      'exec {fd}>&-', 'exec {fd}<"$l"', 'exec 2>&1'):
            with self.subTest(ignore=shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), ())

    def test_re_adding_a_lane_lock_construction_reds_both_rows(self):
        rel = "scripts/thin-warm-lane.sh"
        target = self.root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO_ROOT / rel, target)
        rows = tuple(self.real_row(pattern_id) for pattern_id in LANE_LOCK_ROWS)
        before = {r.row.pattern_id: r.count for r in ar.evaluate(rows, self.root)}
        with target.open("a") as fh:
            fh.write('exec 8>"$x"\nL="${D}.lock"\n')
        for result in ar.evaluate(rows, self.root):
            with self.subTest(result.row.pattern_id):
                self.assertEqual(result.count, before[result.row.pattern_id] + 1)
                self.assertIsNotNone(result.violation)

    def test_status_oracle_rows_hold_every_consumer_at_zero(self):
        for pattern_id in STATUS_ORACLE_ROWS:
            with self.subTest(pattern_id):
                row = self.real_row(pattern_id)
                self.assertEqual(row.ceiling, 0)
                self.assertEqual(row.owner, S20_L3_OWNER)
                self.assertEqual(row.path_glob, WARM_LANE_SCRIPTS_GLOB)
                (result,) = ar.evaluate((row,), REPO_ROOT)
                for rel in STATUS_ORACLE_CONSUMERS:
                    self.assertIn(rel, result.files)

    def test_status_oracle_row_matches_every_historical_copy(self):
        pattern = self.real_row(STATUS_ORACLE_ROW).pattern
        for shape in ("    \"$STATUS_CMD\" \"$id\" 2>/dev/null | tr -d '[:space:]' || true",
                      "        _st=\"$(\"$_leak_status_cmd\" \"$_tid\" 2>/dev/null | tr -d '[:space:]' || true)\"",
                      "    st=\"$(\"$STATUS_CMD\" \"$id\" 2>/dev/null | tr -d '[:space:]' || true)\"",
                      "\"${cmd}\" \"${id}\" 2>/dev/null | tr -d '[:space:]'"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), (1,))

    def test_status_oracle_row_ignores_the_lib_call_and_comments(self):
        pattern = self.real_row(STATUS_ORACLE_ROW).pattern
        for shape in ('        _st="$(task_status_raw "$_leak_status_cmd" "$_tid")"',
                      "    # \"$cmd\" \"$id\" 2>/dev/null | tr -d '[:space:]' || true"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), ())

    def test_done_cancelled_row_matches_the_arm_in_either_order(self):
        pattern = self.real_row(DONE_CANCELLED_ROW).pattern
        for shape in ("        done|cancelled) printf 'terminal' ;;",
                      "                    done|cancelled) ;;",
                      "            done|cancelled)",
                      "cancelled|done)"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), (1,))

    def test_done_cancelled_row_ignores_bucket_calls_and_prose(self):
        pattern = self.real_row(DONE_CANCELLED_ROW).pattern
        for shape in ('if [ "$(task_status_bucket "$_raw")" = terminal ]; then',
                      "the done|cancelled predicate keeps"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), ())

    def test_re_adding_a_status_oracle_construction_reds_both_rows(self):
        rel = "scripts/warm-lane-preflight.sh"
        target = self.root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO_ROOT / rel, target)
        rows = tuple(self.real_row(pattern_id) for pattern_id in STATUS_ORACLE_ROWS)
        before = {r.row.pattern_id: r.count for r in ar.evaluate(rows, self.root)}
        with target.open("a") as fh:
            fh.write("st=\"$(\"$cmd\" \"$id\" 2>/dev/null | tr -d '[:space:]' || true)\"\n"
                     "case \"$st\" in done|cancelled) : ;; esac\n")
        for result in ar.evaluate(rows, self.root):
            with self.subTest(result.row.pattern_id):
                self.assertEqual(result.count, before[result.row.pattern_id] + 1)
                self.assertIsNotNone(result.violation)

    def test_entry_helper_row_holds_only_gc_residual(self):
        row = self.real_row(ENTRY_HELPER_ROW)
        self.assertEqual(row.owner, S20_L3_OWNER)
        self.assertEqual(row.path_glob, WARM_LANE_SCRIPTS_GLOB)
        (result,) = ar.evaluate((row,), REPO_ROOT)
        self.assertEqual(result.count, row.ceiling, result.hits)
        for hit in result.hits:
            with self.subTest(hit):
                self.assertTrue(hit.startswith(ENTRY_HELPER_RESIDUAL_FILE + ":"), hit)

    def test_entry_helper_row_matches_every_definition_spelling(self):
        pattern = self.real_row(ENTRY_HELPER_ROW).pattern
        for shape in ("_matches_glob() {",
                      "_is_git_worktree() {",
                      "function _is_git_worktree {",
                      "  _matches_glob () {"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), (1,))

    def test_entry_helper_row_ignores_call_sites_and_the_lib_definitions(self):
        pattern = self.real_row(ENTRY_HELPER_ROW).pattern
        for shape in ('        _is_git_worktree "$entry" || continue',
                      '        if ! _matches_glob "$path" "$RESIDUE_GLOB"; then',
                      'elif ! _is_git_worktree "$_stash_repo"; then',
                      "lane_entry_matches_glob() {",
                      "lane_entry_is_git_worktree() {"):
            with self.subTest(shape):
                self.assertEqual(ar.code_line_hits(shape, pattern), ())

    def test_bash_row_predicate_row_sits_at_the_live_count(self):
        row = self.real_row(BASH_ROW_PREDICATE_ROW)
        self.assertEqual(row.path_glob, GOVERNANCE_FILES_GLOB)
        (result,) = ar.evaluate((row,), REPO_ROOT)
        self.assertEqual(row.ceiling, result.count, result.hits)
        self.assertIsNone(result.violation, result.violation)

    def test_bash_row_predicate_moved_row_holds_every_infra_script_at_zero(self):
        row = self.real_row(BASH_ROW_PREDICATE_MOVED_ROW)
        self.assertEqual(row.path_glob, "tests/infra/*.sh")
        self.assertEqual(row.ceiling, 0)

    def test_bash_row_predicate_moved_row_catches_a_deleted_predicate_re_added_in_a_sibling_lib(self):
        row = self.real_row(BASH_ROW_PREDICATE_MOVED_ROW)
        self.write("tests/infra/some_lib.sh", "_row3_within_bound() {\n    :\n}\n")
        self.write("tests/infra/other_lib.sh", "_row4_share_inconclusive() {\n    :\n}\n")
        (result,) = ar.evaluate((row,), self.root)
        self.assertEqual(result.count, 2, result.hits)
        self.assertIsNotNone(result.violation)
        self.assertIn(BASH_ROW_PREDICATE_MOVED_ROW, result.violation)


class LiveTree(unittest.TestCase):

    def test_no_row_exceeds_its_ceiling(self):
        for result in ar.evaluate(ar.load_manifest(ar.DEFAULT_MANIFEST), REPO_ROOT):
            with self.subTest(result.row.pattern_id):
                self.assertIsNone(result.violation, result.violation)


if __name__ == "__main__":
    unittest.main()
