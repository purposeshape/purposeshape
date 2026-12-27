"""selection — the per-artifact infra tests a task-tier run selects from what changed (PRD D5, D14).

select_infra runs the selectors in a fixed order and returns the Selection
and the selection stage's stderr lines. Each selector appends a test glob at
most once: a glob equal, as a whole token, to one already selected is not
added again.

The whole-tree gates share one trigger, any staged change at all
(select_staged_whole_tree_gate; landing-contract §3 R3,
docs/legibility/landing-contract.md), so STAGED_WHOLE_TREE_LEAVES is the one
place a new gate is added.

A --narrow-merge-gate run (task 11729; docs/notes/narrow-merge-gate.md) selects
as a staged run does, keyed on its branch delta (_selects_as_staged, one
predicate for both), and a delta holding a .rs path also runs every
Rust-comment reader (reads_rust_comments): RUST_COMMENT_LEAVES, selected here,
and RUST_COMMENT_STATIC_CHECKS, which build.py plans. Those two tuples are the
one place a further Rust-comment reader is added.

The consolidatable-crate set is read from its one owner, harness-layout-lib.sh.
A test unit a branch grows in one of those crates, or a change to one's
Cargo.toml, selects the harness-layout member.
The ptodo, pdiag, pdoccover and pdrop predicates are copies of reify-audit's
(crates/reify-audit/src/ptodo.rs::is_swept_ext, pdiag.rs::is_swept_path and
SCOPE_EXCLUDE_PREFIXES, pdoccover.rs::is_chunk_path and in_oracle_scope,
pdoccover_baseline.rs::BASELINE_PATH, stdlib_census.rs::read_census and
STDLIB_PREFIX, declaration_scope.rs::in_scope and SELF_CRATE,
source_shape.rs::is_test_path, pdrop_baseline.rs::BASELINE_PATH). They are
probed against that Rust source with corpora derived from it: through the
gate by test_verify_scope.sh's PT-DRIFT and test_verify_scope_branch.sh's
PDIAG-DRIFT and PDOCCOVER-DRIFT, and
directly by tests/infra/test_verify_selector_copies.py through
tests/infra/reify_audit_inputs.py (PRD §2.3, §8); pdrop's copies have no bash
DRIFT twin, only that direct probe.

The lock-charter selector asks scripts/lock-charter-guard.sh itself, so its
allowlist keeps its one home (docs/notes/verify-pipeline-design.md, "The
lock-charter guard fires on a diff that adds a path its allowlist rejects").
"""

import re
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from fnmatch import fnmatchcase
from pathlib import Path
from types import MappingProxyType

from reify_verify import bashcall, gitcall
from reify_verify.bashcall import BashCall, DataFile, DataFileUnreadable, ScriptCall
from reify_verify.childproc import CallResult
from reify_verify.diagnostics import WARNING
from reify_verify.invocation import Scope
from reify_verify.scope import TASK_DIR, ScopeDecision

INFRA_MAP = DataFile("scripts/verify-pipeline-infra-tests.txt")
CONSOLIDATABLE_CRATES = BashCall("tests/infra/harness-layout-lib.sh", "harness_layout_consolidatable_crates")
LOCK_CHARTER_GUARD = ScriptCall("scripts/lock-charter-guard.sh")

LAYOUT_LEAF = "tests/infra/test_harness_layout.sh"
PTODO_LEAF = "tests/infra/test_reify_audit_ptodo.sh"
PDIAG_LEAF = "tests/infra/test_reify_audit_pdiag.sh"
PDOCCOVER_LEAF = "tests/infra/test_reify_audit_pdoccover.sh"
PDROP_LEAF = "tests/infra/test_reify_audit_pdrop.sh"
CITED_TEST_PATH_LEAF = "tests/infra/test_cited_test_paths_resolve.sh"
CANONICAL_CONFIG_PATH_LEAF = "tests/infra/test_orchestrator_config_canonical_path.sh"
STAGED_WHOLE_TREE_LEAVES = (CITED_TEST_PATH_LEAF, CANONICAL_CONFIG_PATH_LEAF)
PLINECITE_LEAF = "tests/infra/test_reify_audit_plinecite.sh"
# The checks that read Rust comments, so a comment-only .rs change can red them; a narrow merge gate
# runs every one for a delta holding a .rs path (reads_rust_comments). Beyond PTODO and PLINECITE, the
# ratchet members here scan Rust text that keeps some comment content (a `/* */` body, an escape or
# allow comment, a `//` line inside an attribute run); the census is docs/notes/narrow-merge-gate.md.
# RUST_COMMENT_LEAVES are selective infra leaves, selected here. RUST_COMMENT_STATIC_CHECKS are static
# infra scripts build.py plans from its TEST_INFRA_CHECKS and LINT_INFRA_CHECKS; build.py refuses, at
# import, a member it does not plan.
RUST_COMMENT_LEAVES = (
    PTODO_LEAF,
    PLINECITE_LEAF,
    "tests/infra/test_analysis_stratum_ratchet.sh",
    "tests/infra/test_compiler_namespace_ratchet.sh",
    "tests/infra/test_debug_server_gating_boundary.sh",
    "tests/infra/test_heavy_filter_atoms.sh",
    "tests/infra/test_infra_adoption_ratchet.sh",
    "tests/infra/test_no_new_wallclock_rust_deadlines.sh",
    "tests/infra/test_no_prebuilt_reify_bin_spawn.sh",
    "tests/infra/test_type_walker_adoption_ratchet.sh",
)
RUST_COMMENT_STATIC_CHECKS = (
    "scripts/check-nan-safe-ordering.sh",
    "scripts/check-compute-trampoline-registration.sh",
    "scripts/check_event_inventory.sh",
    "tests/sync_comments_test.sh",
)
LOCK_CHARTER_LEAF = "tests/infra/test_lock_charter_guard.sh"
ADDED_PATH_DIFF_ARGS = ("--name-only", "--no-renames", "--diff-filter=A", "-z")

PTODO_SWEPT_EXTENSIONS = (".rs", ".ri", ".sh", ".py", ".ts", ".tsx", ".js")
PDIAG_BASELINE = "crates/reify-audit/pdiag-baseline.txt"
PDIAG_EXCLUDED_PREFIXES = ("crates/reify-audit/", "crates/reify-test-support/")
PDIAG_SOURCE = re.compile(r"crates/[^/]*/src/")
PDIAG_GUI_SOURCE_PREFIX = "gui/src-tauri/src/"
PDOCCOVER_INPUTS = (
    "crates/reify-mcp/src/tools/chunks/*.md",
    "crates/reify-compiler/src/*.rs",
    "crates/reify-compiler/stdlib/*.ri",
    "crates/reify-stdlib/src/*.rs",
    "crates/reify-builtins/src/*.rs",
    "crates/reify-audit/pdoccover-baseline.txt",
)
PDROP_BASELINE = "crates/reify-audit/pdrop-baseline.txt"
STDLIB_CENSUS_PREFIX = "crates/reify-compiler/stdlib/"
STDLIB_CENSUS_SUFFIX = ".ri"
DECLARATION_SCOPE_SELF_CRATE = "reify-audit"
PDROP_SCANNER_PREFIXES = ("crates/reify-audit/src/pdrop", "crates/reify-audit/src/bin/pdrop-")
TEST_UNIT_GLOB = "crates/*/tests/*.rs"

INFRA_LEAF_WALL = "10m"
LONG_LEAF_WALLS = MappingProxyType({
    "tests/infra/test_tree_sitter_build_rs.sh": "30m",
    "tests/infra/test_tree_sitter_generate_stamp.sh": "30m",
    "tests/infra/test_verify_scope.sh": "30m",
})

_MAP_SKIPPED = re.compile(r"\s*(#.*)?", re.ASCII)
_FIELD_SEPARATOR = re.compile(r"[ \t]+")


@dataclass(frozen=True)
class SelectedLeaf:
    """One selective-infra plan leaf: a test glob, and the env and the wall it runs with."""

    glob: str
    env: tuple[tuple[str, str], ...] = ()
    wall: str = INFRA_LEAF_WALL


@dataclass(frozen=True)
class Selection:
    leaves: tuple[SelectedLeaf, ...]

    def to_json(self) -> list:
        return [{"glob": leaf.glob, "env": dict(leaf.env), "wall": leaf.wall} for leaf in self.leaves]


def select_infra(
    decision: ScopeDecision, repo_root: Path, env: Mapping[str, str]
) -> tuple[Selection, tuple[str, ...]]:
    globs, map_warnings = mapped_globs(decision.changed_paths, repo_root)
    harness, harness_warnings = _harness_layout_triggers(decision, repo_root, env)
    lock_charter, lock_charter_warnings = _lock_charter(decision, repo_root, env)
    candidates = (
        *harness,
        *_ptodo(decision),
        *(RUST_COMMENT_LEAVES if reads_rust_comments(decision) else ()),
        *_branch_ratchet(decision, repo_root, env, PDIAG_LEAF, _pdiag_input_path, "--diff-filter=AM"),
        *_branch_ratchet(decision, repo_root, env, PDOCCOVER_LEAF, _pdoccover_input_path),
        *_branch_ratchet(decision, repo_root, env, PDROP_LEAF, _pdrop_input_path),
        *_staged_whole_tree_gates(decision),
        *lock_charter,
    )
    for glob in candidates:
        if glob not in globs:
            globs.append(glob)
    leaves = tuple(SelectedLeaf(glob, _leaf_env(glob, decision), _leaf_wall(glob)) for glob in globs)
    return Selection(leaves), (*map_warnings, *harness_warnings, *lock_charter_warnings)


def _leaf_env(glob: str, decision: ScopeDecision) -> tuple[tuple[str, str], ...]:
    """selected_infra_leaf_env: the staged (or narrow) ptodo leaf requires its ratchet."""
    if glob == PTODO_LEAF and _selects_as_staged(decision):
        return (("REIFY_PTODO_RATCHET_REQUIRED", "1"),)
    return ()


def _selects_as_staged(decision: ScopeDecision) -> bool:
    """A staged run, or a narrow merge gate, whose branch delta stands in for the index."""
    return decision.mode is Scope.STAGED or decision.narrow_merge_gate


def reads_rust_comments(decision: ScopeDecision) -> bool:
    """A narrow merge gate whose delta holds a .rs path runs every Rust-comment reader."""
    return decision.narrow_merge_gate and any(path.lower().endswith(".rs") for path in decision.changed_paths)


def _leaf_wall(glob: str) -> str:
    """selected_infra_leaf_wall: a leaf whose glob selects a LONG_LEAF_WALLS member runs under its wall."""
    return next((wall for member, wall in LONG_LEAF_WALLS.items() if fnmatchcase(member, glob)), INFRA_LEAF_WALL)


def mapped_globs(changed_paths: tuple[str, ...], repo_root: Path) -> tuple[list[str], tuple[str, ...]]:
    """select_infra_tests: each map row, in file order, whose artifact is a changed path.

    A map that is not a regular file selects nothing. One that cannot be read
    also selects nothing, with a warning.
    """
    if not changed_paths or not INFRA_MAP.is_file(repo_root):
        return [], ()
    try:
        text = INFRA_MAP.read_text(repo_root)
    except DataFileUnreadable as err:
        return [], (f"{WARNING}{err} — no infra test is selected from its rows",)
    changed = set(changed_paths)
    globs: list[str] = []
    for artifact, glob in _map_rows(text):
        if artifact in changed and glob not in globs:
            globs.append(glob)
    return globs, ()


def _map_rows(text: str) -> list[tuple[str, str]]:
    """Non-blank, non-comment lines as (first field, rest), split at the first run of spaces or tabs."""
    rows = []
    for line in text.split("\n"):
        if _MAP_SKIPPED.fullmatch(line):
            continue
        fields = _FIELD_SEPARATOR.split(line.strip(" \t"), maxsplit=1)
        if len(fields) == 2 and fields[0] and fields[1]:
            rows.append((fields[0], fields[1]))
    return rows


def _harness_layout_triggers(
    decision: ScopeDecision, repo_root: Path, env: Mapping[str, str]
) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """A consolidatable crate's test unit, added or edited on the branch, or its Cargo.toml, changed at any
    scope, selects LAYOUT_LEAF."""
    records = _merge_base_diff(decision, repo_root, env, "--name-status", "--diff-filter=AM")
    unit_crates = {_test_unit_crate(*_status_and_path(record)) for record in records} - {None}
    manifest_crates = {_manifest_crate(path) for path in decision.changed_paths} - {None}
    if not unit_crates and not manifest_crates:
        return (), ()
    result = bashcall.run(CONSOLIDATABLE_CRATES, (), repo_root, env)
    if (unit_crates | manifest_crates) & frozenset(result.lines):
        return (LAYOUT_LEAF,), result.stderr_lines
    return (), result.stderr_lines


def _status_and_path(record: str) -> tuple[str, str]:
    status, _, path = record.partition("\t")
    return status, path.rstrip("\t")


def _manifest_crate(path: str) -> str | None:
    """The crate whose Cargo.toml `path` is, or None; its [[test]] entries are the test-target list."""
    crate = path.removeprefix("crates/").split("/", 1)[0]
    return crate if path == f"crates/{crate}/Cargo.toml" else None


def _test_unit_crate(status: str, path: str) -> str | None:
    """The crate of a test unit the harness-layout contract governs: a harness root or a file below a
    harness_*/ directory (A or M), or a top-level standalone (A only); None for anything else."""
    if not path or not fnmatchcase(path, TEST_UNIT_GLOB):
        return None
    crate = path.removeprefix("crates/").split("/", 1)[0]
    tail = path.removeprefix(f"crates/{crate}/tests/")
    if fnmatchcase(tail, "harness_*/*") or fnmatchcase(tail, "harness_*.rs"):
        return crate
    if "/" in tail:
        return None
    return crate if status == "A" else None


def _ptodo(decision: ScopeDecision) -> tuple[str, ...]:
    """select_cheap_ptodo_gate: a staged (or narrow) path with a swept extension, case-folded."""
    if _selects_as_staged(decision) and any(
        path.lower().endswith(PTODO_SWEPT_EXTENSIONS) for path in decision.changed_paths
    ):
        return (PTODO_LEAF,)
    return ()


def _branch_ratchet(
    decision: ScopeDecision,
    repo_root: Path,
    env: Mapping[str, str],
    leaf: str,
    is_input: Callable[[str], bool],
    *filters: str,
) -> tuple[str, ...]:
    """select_branch_ratchet_leaf: a branch diff path the ratchet reads."""
    paths = _merge_base_diff(decision, repo_root, env, "--name-only", "--no-renames", *filters)
    if any(is_input(path) for path in paths):
        return (leaf,)
    return ()


def _merge_base_diff(
    decision: ScopeDecision, repo_root: Path, env: Mapping[str, str], *args: str
) -> tuple[str, ...]:
    """`git diff <args> <merge base>` lines under --scope branch; none outside branch, or when
    git fails, its stderr dropped (the selectors' `2>/dev/null || return 0`)."""
    diff_args = _scope_diff_args(decision, *args) if decision.mode is Scope.BRANCH else None
    if diff_args is None:
        return ()
    found = gitcall.run(repo_root, env, *diff_args)
    return found.lines if found.returncode == 0 else ()


def _pdiag_input_path(path: str) -> bool:
    return path == PDIAG_BASELINE or _pdiag_swept_path(path)


def _pdiag_swept_path(path: str) -> bool:
    if not path.endswith(".rs") or path.startswith(PDIAG_EXCLUDED_PREFIXES):
        return False
    if not (PDIAG_SOURCE.match(path) or path.startswith(PDIAG_GUI_SOURCE_PREFIX)):
        return False
    return not _is_test_path(path)


def _is_test_path(path: str) -> bool:
    """source_shape.rs::is_test_path, the one production/test line pdiag and pdrop both draw."""
    file = path.rsplit("/", 1)[-1]
    stem = file.removesuffix(".rs")
    return (
        path.startswith("tests/")
        or "/tests/" in path
        or path.endswith("_test.rs")
        or "__tests__/" in path
        or ".test." in path
        or ".spec." in path
        or stem == "tests"
        or stem.endswith("_tests")
    )


def _pdoccover_input_path(path: str) -> bool:
    return any(fnmatchcase(path, glob) for glob in PDOCCOVER_INPUTS)


def _pdrop_input_path(path: str) -> bool:
    """The ledger, the stdlib census, the declaration scope, or PDROP's own scanner sources."""
    return (
        path == PDROP_BASELINE
        or path.startswith(PDROP_SCANNER_PREFIXES)
        or _in_stdlib_census(path)
        or _in_declaration_scope(path)
    )


def _in_stdlib_census(path: str) -> bool:
    """stdlib_census.rs::read_census's filter: a tracked .ri under STDLIB_PREFIX, at any depth."""
    return path.startswith(STDLIB_CENSUS_PREFIX) and path.endswith(STDLIB_CENSUS_SUFFIX)


def _in_declaration_scope(path: str) -> bool:
    """declaration_scope.rs::in_scope: production Rust under a crates/<crate>/src/ outside SELF_CRATE."""
    parts = path.split("/")
    return (
        len(parts) > 3
        and parts[0] == "crates"
        and parts[2] == "src"
        and parts[1] != DECLARATION_SCOPE_SELF_CRATE
        and path.endswith(".rs")
        and not _is_test_path(path)
    )


def _staged_whole_tree_gates(decision: ScopeDecision) -> tuple[str, ...]:
    """select_staged_whole_tree_gate: any staged (or narrow) change selects every whole-tree gate."""
    if _selects_as_staged(decision) and decision.changed_paths:
        return STAGED_WHOLE_TREE_LEAVES
    return ()


def _lock_charter(
    decision: ScopeDecision, repo_root: Path, env: Mapping[str, str]
) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """A staged or branch diff adds a path, outside .task/, that the lock-charter guard rejects.

    A diff that cannot be read, or a guard that cannot answer, selects the
    leaf (fail wide, contract C5).
    """
    diff_args = _scope_diff_args(decision, *ADDED_PATH_DIFF_ARGS)
    if diff_args is None:
        return (), ()
    added = gitcall.run(repo_root, env, *diff_args)
    if added.returncode != 0:
        return _lock_charter_fail_wide(added, " ".join(("git", *diff_args)))
    paths = tuple(path for path in added.stdout.split("\0") if path and not path.startswith(TASK_DIR))
    if not paths:
        return (), ()
    verdict = bashcall.run_script(LOCK_CHARTER_GUARD, ("check", *paths), repo_root, env)
    match verdict.returncode:
        case 0:
            return (), ()
        case 1:
            return (LOCK_CHARTER_LEAF,), tuple(map(_lock_charter_rejection, verdict.lines))
        case _:
            return _lock_charter_fail_wide(verdict, f"{LOCK_CHARTER_GUARD.path} check")


def _lock_charter_rejection(line: str) -> str:
    return (
        f"{WARNING}{LOCK_CHARTER_GUARD.path} check: {line} — the diff adds a path outside the "
        f"lock-charter allowlist (_EXTS / _EXTLESS); selecting {LOCK_CHARTER_LEAF}"
    )


def _lock_charter_fail_wide(failed: CallResult, command: str) -> tuple[tuple[str, ...], tuple[str, ...]]:
    return (LOCK_CHARTER_LEAF,), (
        f"{WARNING}{failed.exit_summary(command)} — selecting {LOCK_CHARTER_LEAF} (fail wide, contract C5)",
    )


def _scope_diff_args(decision: ScopeDecision, *args: str) -> tuple[str, ...] | None:
    """`diff --cached <args>` under --scope staged, `diff <args> <merge base>` under
    --scope branch; None under any other scope."""
    if decision.mode is Scope.STAGED:
        return ("diff", "--cached", *args)
    if decision.mode is Scope.BRANCH and decision.merge_base:
        return ("diff", *args, decision.merge_base)
    return None
