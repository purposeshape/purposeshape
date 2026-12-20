#!/usr/bin/env python3
"""
test_narrow_merge_gate_policy.py — the narrow merge gate's docs allowlist is
reader-censused (task 11729; docs/notes/narrow-merge-gate.md).

dark-factory's narrow merge gate lets a merge whose every changed path is an
allowlisted prose file (`narrow_merge_gate.docs_paths`) run reify's narrow
docs command instead of the full gate, and a Rust-comments-only merge run
the comments command set. A path the yaml's `git.merge_config_only_full_gate_globs`
or reify's `scripts/verify-pipeline-guard.sh requires-full-gate` claims is
forced back to the full gate. This member holds the policy to its census:

  A. shape: the block exists and is wired; every admitted path is prose;
  B. docs readers: a live, non-comment read of an admitted path is either
     forced to the full gate, or (for a tests/infra reader) covered by a
     scripts/verify-pipeline-infra-tests.txt row the narrow docs command
     runs, or listed in NOT_A_LIVE_READ with its reason;
  C. Rust self-readers: a .rs file that a test reads as text (include_str!,
     a trybuild input or a path its recorded .stderr quotes) is forced, since
     a comment-only change to it can red that test and the comments set does
     not run it;
  D. comment-gated Rust files: a cargo test the comments set does not run
     turns on comment text in these files (a pinned or zero-count
     `// G-allow:` marker, or an escape marker its gate honours), so each is
     forced.

The census is a mechanical floor. Whole-subtree and whole-tree readers it
cannot see are censused by hand in docs/notes/narrow-merge-gate.md.

It mirrors dark-factory's two path matchers in small functions, with no
cross-repo import (precedent: tests/infra/test_unlimited_holder_lock_pins.py),
and reaches reify's own forcing through the guard script's public seam.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_narrow_merge_gate_policy.sh.
"""

import ast
import os
import re
import subprocess
import unittest
from collections import defaultdict
from fnmatch import fnmatchcase
from functools import lru_cache
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[2]
ORCHESTRATOR_YAML = REPO_ROOT / "dark-factory-orchestrator.yaml"
GUARD = "scripts/verify-pipeline-guard.sh"
INFRA_MAP = "scripts/verify-pipeline-infra-tests.txt"
THIS_MEMBER = ("tests/infra/test_narrow_merge_gate_policy.py", "tests/infra/test_narrow_merge_gate_policy.sh")

READER_TREES = ("tests/", "scripts/", "hooks/", "crates/", "gui/")
INFRA_TREE = "tests/infra/"
EXCLUDED_ADMITTED_PREFIXES = (".claude/", ".agents/")
SYMLINK_MODE = "120000"

# Line-comment markers by reader extension; a line whose first non-blank text starts with one is not a read.
HASH_COMMENT = ("#",)
SLASH_COMMENT = ("//", "/*", "*")
COMMENT_MARKERS = {
    **dict.fromkeys((".sh", ".bash", ".py", ".toml", ".txt", ".manifest", ".yaml", ".yml", ""), HASH_COMMENT),
    **dict.fromkeys((".rs", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".ri", ".cpp", ".h", ".grammar"), SLASH_COMMENT),
}
# A literal is the admitted path only when it stands alone as a path: no path character joins it on the
# left, and none but a full stop (end of a sentence) on the right. A run of path characters is cut at
# each `.md` that a full stop or the run's end follows; a cut that is an admitted path is a mention.
PATH_RUN = re.compile(r"[A-Za-z0-9_./-]+")
MD_SUFFIX = ".md"
DOCS_SEGMENT = "docs/"
PY_DOCSTRING_OWNERS = (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)

# (site file glob, admitted path glob) -> why that site does not read the doc's content. Both keys
# match with fnmatchcase. Each entry needs its one-line reason: a pointer inside an error message,
# a fixture path inside a scratch repo, a reader every narrow docs run selects anyway. An entry for
# a site that names a few docs is keyed by each doc it names today, so a later real read of another
# admitted doc from that file is not exempt; a doc glob keys only a bulk data file (a corpus, a
# manifest, a survey, the crate Cargo.toml readme keys) or a reason that holds for the whole file.
POINTER = "names the doc in a message, help text or ignore reason; never opens it"
CITATION = "a citation carried as data (package description, provenance, rule, reference, basis, decision); nothing opens it"
FIXTURE = "a path or text inside a fixture file or a scratch tree the member builds; the real doc is never read"
INPUT = "a path handed to a planner, guard, classifier or footprint as a name; its content is never read"
SELECTED = "read by tests/infra/test_cited_test_paths_resolve.sh, which every narrow docs run selects (STAGED_WHOLE_TREE_LEAVES)"
MAP_ROW = "an infra-map row: the narrow docs command runs that row's test when the doc changes"
SKIP_METADATA = "run_all.sh skip-engine metadata (a closure row or a literal exemption); it lists paths, never reads them"
NOT_A_GATE = "an on-demand agent script no gate runs on the checkout; tests/infra/test_review_readme.py runs it in a scratch tree"
CORPUS_TEXT = (
    "corpus-entry provenance/rule/note/today text and runner messages; the corpus runner opens only files "
    "under its own tests/corpus tree"
)
SURVEY_TEXT = (
    "disposition and render text; the survey artifact's path is compared as a path and written only by an "
    "#[ignore]d generator"
)


def _entries(reason: str, *pairs: tuple[str, str]) -> dict[tuple[str, str], str]:
    return dict.fromkeys(pairs, reason)


NOT_A_LIVE_READ: dict[tuple[str, str], str] = {
    **_entries(CORPUS_TEXT, ("crates/reify-eval-instances/tests/*", "docs/*")),
    **_entries(SURVEY_TEXT, ("crates/reify-compiler/tests/harness_ctor_conformance_survey/*", "docs/*")),
    **_entries(
        CITATION,
        ("crates/*/Cargo.toml", "docs/*"),
        ("tests/prd-gate/*", "docs/*"),
        ("crates/reify-compiler/stdlib/fdm*.ri", "docs/prds/v0_5/fdm-as-printed-fea.md"),
        ("crates/reify-builtins/src/macros.rs", "docs/prds/v0_6/builtin-signature-registry.md"),
        ("crates/reify-builtins/src/registry.rs", "docs/design/geometric-relations.md"),
        ("crates/reify-builtins/src/row.rs", "docs/prds/v0_6/builtin-signature-registry.md"),
        ("crates/reify-constraints/tests/adoption_ratchets.rs", "docs/prds/v0_6/solver-crates-layering.md"),
        ("crates/reify-solver-elastic/tests/adoption_ratchets.rs", "docs/prds/v0_6/solver-crates-layering.md"),
        ("crates/reify-syntax/tests/harness_syntax_grammar/tracked_ri_parse_guard.rs", "README.md"),
        ("crates/reify-syntax/tests/harness_syntax_grammar/tracked_ri_parse_guard.rs", "docs/prds/instances-on-the-core.md"),
        ("crates/reify-syntax/tests/harness_syntax_grammar/tracked_ri_parse_guard.rs", "docs/prds/v0_6/catalog-membership-constraint.md"),
        ("crates/reify-syntax/tests/harness_syntax_grammar/tracked_ri_parse_guard.rs", "docs/prds/v0_6/step-assembly-import.md"),
        ("gui/sidecar/package-lock.json", "README.md"),
    ),
    **_entries(
        FIXTURE,
        ("crates/reify-audit/src/pdiag.rs", "README.md"),
        ("crates/reify-audit/src/cite_grammar.rs", "docs/prds/v0_6/stdlib-namespace.md"),
        ("crates/reify-audit/src/plinecite_baseline.rs", "docs/prds/reify-audit-stale-line-cite-detector.md"),
        ("crates/reify-audit/src/pprdstatus.rs", "docs/prds/v0_3/auto-type-param-resolution-completion.md"),
        ("crates/reify-audit/src/pprdstatus.rs", "docs/prds/v0_3/kinematic-constraints-completion.md"),
        ("crates/reify-audit/tests/fixtures/plinecite/out-of-scope-paths.txt", "README.md"),
        ("crates/reify-audit/tests/pcite.rs", "README.md"),
        ("crates/reify-audit/tests/pdcheck.rs", "README.md"),
        ("crates/reify-audit/tests/pdiag_baseline.rs", "README.md"),
        ("crates/reify-audit/tests/pdoccover_baseline.rs", "README.md"),
        ("crates/reify-audit/tests/pdoccover_ledger.rs", "README.md"),
        ("crates/reify-audit/tests/plinecite.rs", "README.md"),
        ("crates/reify-audit/tests/runs_db_cli.rs", "README.md"),
        ("crates/reify-audit/tests/pprdstatus.rs", "docs/prds/*"),
        ("crates/reify-build-utils/tests/feature_activation_liveness/usage.rs", "README.md"),
        ("crates/reify-compiler/tests/harness_doc_chunks/chunk_cite_gate.rs", "docs/prds/v0_6/doc-chunk-truth-enforcement.md"),
        ("crates/reify-gcode/tests/fixtures/*.gcode", "docs/prds/v0_3/trajectory-input-shaping.md"),
        ("crates/reify-spec-conformance/tests/fixture_tree.rs", "README.md"),
        ("tests/infra/e3_analysis_fixtures.py", "docs/prds/v0_6/e3-decomposition-granularity-ab.md"),
        ("tests/infra/test_delivered_check_drift.py", "docs/prds/v0_6/solution-set-completeness.md"),
        ("tests/infra/test_delivered_check_drift.py", "docs/prds/v0_6/solver-legibility-telemetry.md"),
        ("tests/infra/test_review_readme.py", "docs/getting-started.md"),
        ("tests/infra/test_run_all_skip_closures.py", "CLAUDE.md"),
    ),
    **_entries(
        INPUT,
        ("crates/reify-audit/src/pdoccover.rs", "docs/prds/v0_6/doc-chunk-truth-enforcement.md"),
        ("scripts/test_reify_overlap_detector.py", "README.md"),
        ("tests/infra/scope_record_harness.py", "docs/getting-started.md"),
        ("tests/infra/test_affected_crates_lib.sh", "CLAUDE.md"),
        ("tests/infra/test_verify_pipeline_guard.sh", "docs/notes/spec-anchor-contract.md"),
        ("tests/infra/test_verify_scope.sh", "docs/gui-event-channels/solver-progress.md"),
        ("tests/infra/verify_scenarios.py", "docs/gui-event-channels/solver-progress.md"),
    ),
    **_entries(SELECTED, ("tests/infra/cited-test-path-baseline.manifest", "*")),
    **_entries(MAP_ROW, ("scripts/verify-pipeline-infra-tests.txt", "*")),
    **_entries(
        SKIP_METADATA,
        ("tests/infra/run-all-skip-closures.manifest", "*"),
        ("tests/infra/run-all-skip-literals.manifest", "*"),
    ),
    **_entries(NOT_A_GATE, ("scripts/review-readme.sh", "*")),
    **_entries(
        POINTER,
        ("crates/reify-audit/src/bin/*.rs", "docs/notes/diagnostic-severity-policy.md"),
        ("crates/reify-audit/src/pdiag.rs", "docs/notes/diagnostic-severity-policy.md"),
        ("crates/reify-audit/src/poldcore.rs", "docs/notes/old-evaluation-core-hold.md"),
        ("crates/reify-audit/src/test_support.rs", "README.md"),
        ("crates/reify-audit/tests/cli.rs", "docs/notes/diagnostic-severity-policy.md"),
        ("crates/reify-audit/tests/pdiag_baseline.rs", "docs/notes/diagnostic-severity-policy.md"),
        ("crates/reify-build-utils/tests/module_scc_ratchet.rs", "docs/invariants.md"),
        ("crates/reify-build-utils/tests/workspace_feature_union/main.rs", "docs/notes/workspace-feature-union.md"),
        ("crates/reify-cli/tests/harness_cli_surface/cli_test_report_explain_doc_multi_file.rs", "docs/prds/v0_6/resolution-unification.md"),
        ("crates/reify-compiler/tests/harness_doc_chunks/call_arity_gate.rs", "docs/reify-stdlib-reference.md"),
        ("crates/reify-compiler/tests/harness_doc_chunks/prose_idiom_gate.rs", "docs/reify-stdlib-reference.md"),
        ("crates/reify-compiler/tests/harness_doc_chunks/solving_chunk_smoke.rs", "docs/getting-started.md"),
        ("crates/reify-compiler/tests/harness_doc_chunks/solving_chunk_smoke.rs", "docs/prds/v0_6/solver-driver-parity.md"),
        ("crates/reify-compiler/tests/harness_modules_ports_stdlib/stdlib_lets_read_outside_tests.rs", "docs/prds/instances-on-the-core.md"),
        ("crates/reify-compiler/tests/harness_structure_declarations/shadowing_warning_tests.rs", "docs/prds/shadowing-warning.md"),
        ("crates/reify-eval/src/modal_ops.rs", "docs/prds/v0_6/dimension-checked-readers.md"),
        ("crates/reify-eval/tests/input_shape_eval_e2e.rs", "docs/prds/v0_6/dimensioned-construction-strictness.md"),
        ("crates/reify-eval/tests/morph_arm_e2e.rs", "docs/prds/v0_3/mesh-morphing.md"),
        ("crates/reify-eval/tests/ports_breadth_integration_eval.rs", "docs/prds/v0_6/resolution-unification.md"),
        ("crates/reify-eval/tests/version_id_discipline_gate.rs", "docs/invariants.md"),
        ("crates/reify-kernel-gmsh/tests/mesh_to_volume_tests.rs", "docs/notes/adaptive-e2e-seed-mesh-drift-measurement.md"),
        ("crates/reify-kernel-gmsh/tests/volume_fill_fraction.rs", "docs/prds/v0_6/meshing-service.md"),
        ("crates/reify-kernel-manifold/tests/kernel_attribute_hook_integration.rs", "docs/prds/v0_2/persistent-naming-v2.md"),
        ("crates/reify-kernel-occt/tests/harness_occt/step_document_integration.rs", "docs/prds/v0_6/step-assembly-import.md"),
        ("crates/reify-lsp/src/lib.rs", "docs/prds/v0_6/tooling-front-end.md"),
        ("crates/reify-spec-conformance/tests/fixture_tree.rs", "docs/prds/v0_6/spec-conformance-suite.md"),
        ("crates/reify-syntax/src/ts_parser.rs", "docs/prds/v0_6/stdlib-namespace.md"),
        ("gui/src-tauri/src/debug_protocol.rs", "docs/debug-mcp-recipe.md"),
        ("gui/src-tauri/src/debug_protocol.rs", "docs/prds/v0_3/mesh-morphing.md"),
        ("gui/src-tauri/src/engine.rs", "docs/prds/v0_3/kinematic-constraints-completion.md"),
        ("gui/src-tauri/src/tests/claude_bridge_tests.rs", "docs/prds/v0_6/ai-native-editing.md"),
        ("gui/src-tauri/src/tests/debug_server_tests/rebuild_cost.rs", "docs/debug-mcp-contract.md"),
        ("gui/src/__tests__/eventChannelConsumerCoverage.test.ts", "docs/prds/v0_5/buckling-eigensolver.md"),
        ("gui/test/visual/*.mjs", "docs/debug-mcp-contract.md"),
        ("gui/vitest-partition-guard.ts", "docs/notes/gui-vitest-shared-workers.md"),
        ("scripts/audit-orphan-producers.sh", "docs/architecture-audit/g-reviewer-tool-session-prompt.md"),
        ("scripts/check-compute-trampoline-registration.sh", "docs/prds/compute-fea-hardening.md"),
        ("scripts/check-infra-classification-manifest.sh", "docs/prds/run-all-host-infra-partition.md"),
        ("scripts/check-jcodemunch-fixtures.sh", "README.md"),
        ("scripts/check-manifold-deps.sh", "CLAUDE.md"),
        ("scripts/git-rerere-guard.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/harness_layout.py", "docs/contributor/harness-layout-contract.md"),
        ("scripts/jobserver-acceptance.py", "docs/prds/jobserver-merge-priority-balancer.md"),
        ("scripts/jobserver-tuning-harness.py", "docs/prds/jobserver-merge-priority-balancer.md"),
        ("scripts/refresh-warm-base.sh", "CLAUDE.md"),
        ("scripts/seed-warm-lane.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/seed-warm-lane.sh", "docs/prds/warm-lane-pool-cow-seeding.md"),
        ("scripts/setup-dev.sh", "docs/getting-started.md"),
        ("scripts/setup-dev.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/smoke-jcodemunch-serve.sh", "docs/architecture-audit/jcodemunch-serve-activation.md"),
        ("scripts/smoke-jcodemunch-serve.sh", "docs/prds/jcodemunch-substrate-restoration.capability-manifest.md"),
        ("scripts/spec-anchor-lint.sh", "docs/notes/spec-anchor-contract.md"),
        ("scripts/task-branch-contamination-sweep.sh", "docs/notes/task-branch-contamination-sweep.md"),
        ("scripts/thin-warm-lane.sh", "docs/prds/warm-lane-pool-cow-seeding.md"),
        ("scripts/thin-warm-lane.sh", "docs/prds/warm-lane-pool-sizing-lifecycle.md"),
        ("scripts/warm-lane-degenerate-ref-check.sh", "docs/design/warm-lane-degenerate-ref-seam.md"),
        ("scripts/warm-lane-gc.sh", "docs/prds/warm-lane-pool-cow-seeding.md"),
        ("scripts/warm-lane-lock-guard.sh", "docs/design/merge-verify-lane-dispatch-seam.md"),
        ("scripts/warm-lane-ref-check.sh", "docs/design/warm-lane-ref-visibility-seam.md"),
        ("scripts/workspace-feature-union.py", "docs/notes/workspace-feature-union.md"),
        ("tests/infra/migration_note.py", "docs/prds/alpha-spine.md"),
        ("tests/infra/test_nextest_slow_priority.sh", "docs/notes/elastic-body-e2e-solver-threading-measurement.md"),
        ("tests/infra/test_nextest_slow_priority.sh", "docs/prds/offline-deep-test-lane.md"),
        ("tests/infra/test_reify_audit_pdiag.sh", "docs/notes/diagnostic-severity-policy.md"),
        ("tests/infra/test_reify_audit_ptodo.sh", "docs/prds/reify-audit-ptodo-detector.md"),
    ),
}

INCLUDE = re.compile(
    r"include_(?:str|bytes)!\s*\(\s*(?:\"(?P<literal>[^\"]*)\"|concat!\s*\((?P<concat>[^;]*?)\)\s*\))",
    re.DOTALL,
)
MANIFEST_DIR = re.compile(r'^\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,(?P<rest>.*)$', re.DOTALL)
STRING_LITERAL = re.compile(r'"([^"]*)"')
TRYBUILD_HARNESS = "trybuild::TestCases"
TRYBUILD_INPUT = re.compile(r'"(tests/[^"]+)"')
STDERR_QUOTE = re.compile(r"-->\s+(\S+?\.rs)\b")

# reify-audit's G-allow pin tests (`cargo test -p reify-audit --test '*g_allow*'`, run with
# REIFY_REQUIRE_ORPHAN_AUDIT=1 by the gate): each named file must keep its `// G-allow:` marker, and a
# `const SCOPE` audit is held at orphan_count 0, so dropping any marker in that scope reds it.
G_ALLOW_PIN_TESTS = "crates/reify-audit/tests/*g_allow*.rs"
RS_PATH_LITERAL = re.compile(r'"(crates/[A-Za-z0-9_./-]+\.rs)"')
ZERO_ORPHAN_SCOPE = re.compile(r'^const SCOPE: &str = "(crates/[^"*]+)";', re.MULTILINE)
# (escape marker, the cargo test that honours it, the source prefix it scans): a file there that
# carries the marker loses its exemption when a comment-only change drops the marker.
ESCAPE_MARKER_GATES = (
    ("version-id-gate: allow", "crates/reify-eval/tests/version_id_discipline_gate.rs", "crates/reify-eval/src/"),
    ("ds-sentinel:allow", "crates/reify-audit/tests/pdssentinel.rs", "crates/reify-compiler/src/"),
)


def matches_path_glob(path: str, pattern: str) -> bool:
    """Mirror of dark-factory orchestrator/src/orchestrator/narrow_gate_class.py::matches_path_glob:
    a full match in which `*` and `?` stay within one path segment and a `**` segment spans any depth."""
    return _compiled_glob(pattern).fullmatch(path) is not None


@lru_cache(maxsize=256)
def _compiled_glob(pattern: str) -> re.Pattern:
    segments = pattern.split("/")
    last = len(segments) - 1
    return re.compile("".join(_segment_regex(segment, i == last) for i, segment in enumerate(segments)))


def _segment_regex(segment: str, is_last: bool) -> str:
    if segment == "**":
        return ".+" if is_last else "(?:[^/]+/)*"
    body = "".join("[^/]*" if c == "*" else "[^/]" if c == "?" else re.escape(c) for c in segment)
    return body if is_last else body + "/"


def config_only_glob_forces(path: str, globs) -> bool:
    """Mirror of dark-factory orchestrator/src/orchestrator/verify.py::_merge_config_only_diff_forces_full_gate
    for one path: fnmatchcase, so a shell-glob `*` crosses `/`."""
    return any(fnmatchcase(path, glob) for glob in globs)


def git(*args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(REPO_ROOT), *args], capture_output=True, text=True, check=True
    ).stdout


def guard_forced(paths) -> set[str]:
    """The paths `requires-full-gate` claims, one guard call per claimed path plus one: each exit 0
    names the first claimed path, which is peeled off before asking again."""
    remaining = sorted(set(paths))
    forced = set()
    while remaining:
        verdict = subprocess.run(
            ["bash", GUARD, "requires-full-gate", *remaining],
            cwd=REPO_ROOT, capture_output=True, text=True,
        )
        if verdict.returncode == 1:
            break
        if verdict.returncode != 0:
            raise AssertionError(f"{GUARD} requires-full-gate exited {verdict.returncode}: {verdict.stderr}")
        claimed = verdict.stdout.splitlines()[0].strip() if verdict.stdout.strip() else ""
        if claimed not in remaining:
            raise AssertionError(f"{GUARD} exited 0 naming {claimed!r}, which was not asked about")
        forced.add(claimed)
        remaining.remove(claimed)
    return forced


def map_rows() -> list[tuple[str, str]]:
    """Active rows of the infra map: both fields non-empty, comments and blank lines skipped."""
    rows = []
    for line in (REPO_ROOT / INFRA_MAP).read_text(encoding="utf-8").splitlines():
        if re.fullmatch(r"\s*(#.*)?", line):
            continue
        fields = line.split(None, 1)
        if len(fields) == 2:
            rows.append((fields[0], fields[1].strip()))
    return rows


def is_comment_line(site: str, text: str) -> bool:
    name = site.rsplit("/", 1)[-1]
    extension = os.path.splitext(name)[1]
    markers = COMMENT_MARKERS.get(extension, ())
    return text.lstrip().startswith(markers) if markers else False


def named_paths(text: str, admitted: frozenset[str]) -> set[str]:
    """The admitted paths `text` names standing alone (see PATH_RUN), plus a `docs/` path reached
    through a root prefix: `$REPO_ROOT/docs/x.md`, `../../docs/x.md`, `CARGO_MANIFEST_DIR/../../docs/x.md`."""
    named = set()
    for run in PATH_RUN.findall(text):
        cut = run.find(MD_SUFFIX)
        while cut >= 0:
            end = cut + len(MD_SUFFIX)
            if end == len(run) or run[end] == ".":
                named.update(_admitted_tails(run[:end], admitted))
            cut = run.find(MD_SUFFIX, end)
    return named


def _admitted_tails(candidate: str, admitted: frozenset[str]) -> set[str]:
    tails = {candidate} if candidate in admitted else set()
    start = candidate.find(DOCS_SEGMENT)
    while start > 0:
        if candidate[start - 1] == "/" and candidate[start:] in admitted:
            tails.add(candidate[start:])
        start = candidate.find(DOCS_SEGMENT, start + 1)
    return tails


@lru_cache(maxsize=None)
def docstring_lines(site: str) -> frozenset[int]:
    """The 1-based lines of a tracked .py file's module, class and function docstrings: prose, not reads."""
    if not site.endswith(".py"):
        return frozenset()
    try:
        tree = ast.parse((REPO_ROOT / site).read_text(encoding="utf-8"))
    except (SyntaxError, UnicodeDecodeError):
        return frozenset()
    lines = set()
    for node in ast.walk(tree):
        if isinstance(node, PY_DOCSTRING_OWNERS) and node.body:
            first = node.body[0]
            if isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str):
                lines.update(range(first.lineno, first.end_lineno + 1))
    return frozenset(lines)


def reader_files(site: str) -> tuple[str, ...]:
    """The files that stand for an infra site in a map row: itself, and a .py's same-stem .sh wrapper."""
    return (site, site[: -len(".py")] + ".sh") if site.endswith(".py") else (site,)


def crate_root(path: str, tracked: frozenset[str]) -> str:
    """The nearest ancestor directory of `path` holding a tracked Cargo.toml."""
    parts = path.split("/")[:-1]
    while parts:
        if "/".join((*parts, "Cargo.toml")) in tracked:
            return "/".join(parts)
        parts.pop()
    raise AssertionError(f"{path} is in no crate")


class NarrowMergeGatePolicy(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        config = yaml.safe_load(ORCHESTRATOR_YAML.read_text(encoding="utf-8"))
        cls.block = config.get("narrow_merge_gate") or {}
        cls.docs_paths = cls.block.get("docs_paths") or []
        cls.force_globs = (config.get("git") or {}).get("merge_config_only_full_gate_globs") or []
        cls.tracked = frozenset(filter(None, git("ls-files", "-z").split("\0")))
        cls.admitted = sorted(
            path for path in cls.tracked if any(matches_path_glob(path, glob) for glob in cls.docs_paths)
        )
        cls._guard_cache = {}
        cls._sites = None

    def forced(self, paths) -> set[str]:
        """Forced(p): the guard claims p, or a merge_config_only_full_gate_globs entry matches it."""
        paths = set(paths)
        unasked = sorted(p for p in paths if p not in self._guard_cache)
        claimed = guard_forced(unasked) if unasked else set()
        for path in unasked:
            self._guard_cache[path] = path in claimed
        return {p for p in paths if self._guard_cache[p] or config_only_glob_forces(p, self.force_globs)}

    # --- A. shape --------------------------------------------------------------------------------

    def test_a_block_is_wired(self):
        self.assertTrue(self.block, "dark-factory-orchestrator.yaml has no narrow_merge_gate block")
        self.assertFalse(
            self.block.get("reverify_docs_delta", False),
            "reverify_docs_delta stays off: no rebased tree is re-verified by the docs set alone",
        )
        commands = self.block.get("global_commands") or {}
        self.assertTrue((commands.get("docs") or {}).get("test_command"), "global_commands.docs.test_command")
        comments = commands.get("comments") or {}
        self.assertTrue(comments.get("lint_command"), "global_commands.comments.lint_command")
        self.assertTrue(comments.get("test_command"), "global_commands.comments.test_command")

    def test_a_admitted_paths_are_prose(self):
        self.assertTrue(self.admitted, f"docs_paths {self.docs_paths} admit no tracked path")
        for path in self.admitted:
            with self.subTest(path=path):
                self.assertTrue(path.endswith(".md"), f"{path} is admitted but is not a .md")
                self.assertFalse(
                    path.startswith(EXCLUDED_ADMITTED_PREFIXES), f"{path} is admitted from a machine-read tree"
                )

    def test_a_admitted_symlinks_point_at_admitted_paths(self):
        if not self.admitted:
            self.skipTest("nothing is admitted; test_a_admitted_paths_are_prose reds")
        admitted = set(self.admitted)
        for line in git("ls-files", "-s", "--", *self.admitted).splitlines():
            meta, path = line.split("\t", 1)
            mode, blob = meta.split()[:2]
            if mode != SYMLINK_MODE:
                continue
            target = os.path.normpath(os.path.join(os.path.dirname(path), git("cat-file", "-p", blob)))
            with self.subTest(path=path):
                self.assertIn(target, admitted, f"admitted symlink {path} -> {target}, which is not admitted")

    # --- B. docs readers -------------------------------------------------------------------------

    def read_sites(self) -> dict[str, list[tuple[str, int]]]:
        """{admitted path: [(site file, line)]} over the reader trees' non-.md, non-comment lines.

        One `.md` grep, then named_paths per line: a grep of every admitted path as its own pattern
        takes minutes on a loaded host. Computed once per class; both B members read it."""
        cls = type(self)
        if cls._sites is not None:
            return cls._sites
        sites = defaultdict(list)
        admitted = frozenset(self.admitted)
        found = subprocess.run(
            ["git", "-C", str(REPO_ROOT), "grep", "-n", "-I", "-F", "-e", MD_SUFFIX,
             "--", *READER_TREES, ":!*.md", *(f":!{member}" for member in THIS_MEMBER)],
            capture_output=True, text=True,
        ) if admitted else None
        if found is not None and found.returncode not in (0, 1):
            raise AssertionError(f"git grep exited {found.returncode}: {found.stderr}")
        for line in found.stdout.splitlines() if found is not None else ():
            site, number, text = line.split(":", 2)
            if is_comment_line(site, text) or int(number) in docstring_lines(site):
                continue
            for path in sorted(named_paths(text, admitted)):
                if not self.names_a_local_file(site, path):
                    sites[path].append((site, int(number)))
        cls._sites = dict(sites)
        return cls._sites

    def names_a_local_file(self, site: str, path: str) -> bool:
        """A bare root-level name (README.md) beside a tracked file of that name names the local file."""
        if "/" in path:
            return False
        local = f"{os.path.dirname(site)}/{path}"
        return local != path and local in self.tracked

    def test_b_every_docs_read_is_forced_or_covered(self):
        sites = self.read_sites()
        forced = self.forced(sites)
        rows = map_rows()
        failures = []
        for path in sorted(sites):
            if path in forced:
                continue
            for site, number in sites[path]:
                if site.startswith(INFRA_TREE) and any(
                    artifact == path and fnmatchcase(reader, glob)
                    for artifact, glob in rows for reader in reader_files(site)
                ):
                    continue
                if any(fnmatchcase(site, s) and fnmatchcase(path, p) for s, p in NOT_A_LIVE_READ):
                    continue
                remedy = (
                    f"or add a `{path}  <glob matching {site}>` row to {INFRA_MAP}"
                    if site.startswith(INFRA_TREE)
                    else "or add a NOT_A_LIVE_READ entry with its reason"
                )
                failures.append(
                    f"{path} is admitted by docs_paths and read at {site}:{number}: force it "
                    f"(git.merge_config_only_full_gate_globs or {GUARD}), {remedy}"
                )
        self.assertEqual(failures, [], "\n".join(failures))

    def test_b_not_a_live_read_entries_still_match(self):
        sites = self.read_sites()
        pairs = {(site, path) for path, found in sites.items() for site, _ in found}
        for site_glob, path_glob in NOT_A_LIVE_READ:
            with self.subTest(site=site_glob, path=path_glob):
                self.assertTrue(
                    any(fnmatchcase(s, site_glob) and fnmatchcase(p, path_glob) for s, p in pairs),
                    "a stale NOT_A_LIVE_READ entry: no read site matches it any more",
                )

    # --- C. Rust self-readers ------------------------------------------------------------------

    def rust_self_reads(self) -> dict[str, str]:
        """{read .rs path: why it is read as text}."""
        reads = {}
        for source in sorted(p for p in self.tracked if p.endswith(".rs")):
            text = (REPO_ROOT / source).read_text(encoding="utf-8", errors="replace")
            if "include_" in text:
                for target in self.include_targets(source, text):
                    reads[target] = f"include_str!/include_bytes! in {source}"
            if source.startswith("crates/") and "/tests/" in source and TRYBUILD_HARNESS in text:
                for target, why in self.trybuild_inputs(source, text).items():
                    reads[target] = why
        return reads

    def include_targets(self, source: str, text: str) -> list[str]:
        targets = []
        for match in INCLUDE.finditer(text):
            if match.group("literal") is not None:
                literal = match.group("literal")
                if literal.endswith(".rs"):
                    targets.append(os.path.normpath(os.path.join(os.path.dirname(source), literal)))
                continue
            concat = match.group("concat")
            parts = STRING_LITERAL.findall(concat)
            if not any(part.endswith(".rs") for part in parts):
                continue
            anchored = MANIFEST_DIR.match(concat)
            if anchored is None:
                raise AssertionError(f"{source}: an include of a .rs path this census cannot resolve: {concat!r}")
            relative = "".join(STRING_LITERAL.findall(anchored.group("rest"))).lstrip("/")
            targets.append(f"{crate_root(source, self.tracked)}/{relative}")
        for target in targets:
            self.assertIn(target, self.tracked, f"{source} includes {target}, which is not tracked")
        return targets

    def trybuild_inputs(self, source: str, text: str) -> dict[str, str]:
        crate = crate_root(source, self.tracked)
        inputs = {}
        for literal in TRYBUILD_INPUT.findall(text):
            glob = literal if any(c in literal for c in "*?[") else f"{literal.rstrip('/')}/*"
            members = sorted(p for p in self.tracked if fnmatchcase(p, f"{crate}/{glob}"))
            self.assertTrue(members, f"{source} names trybuild input {literal}, which holds no tracked file")
            for member in members:
                inputs[member] = f"trybuild input of {source}"
                if member.endswith(".stderr"):
                    quoted = (REPO_ROOT / member).read_text(encoding="utf-8", errors="replace")
                    for path in STDERR_QUOTE.findall(quoted):
                        inputs[f"{crate}/{path}"] = f"quoted by {member}"
        return inputs

    def test_c_rust_self_readers_are_forced(self):
        reads = self.rust_self_reads()
        self.assertTrue(reads, "premise: the census finds the include_str! self-readers")
        forced = self.forced(reads)
        unforced = [
            f"{path} is read as text ({why}) but is not forced to the full gate: add it to "
            "git.merge_config_only_full_gate_globs"
            for path, why in sorted(reads.items())
            if path not in forced
        ]
        self.assertEqual(unforced, [], "\n".join(unforced))

    # --- D. comment-gated Rust files -------------------------------------------------------------

    def comment_gated_files(self) -> dict[str, str]:
        """{tracked file: the comment a cargo test outside the comments set reads in it}."""
        gated = {}
        scopes = []
        for test in sorted(p for p in self.tracked if fnmatchcase(p, G_ALLOW_PIN_TESTS)):
            text = (REPO_ROOT / test).read_text(encoding="utf-8", errors="replace")
            for path in RS_PATH_LITERAL.findall(text):
                if path in self.tracked:
                    gated[path] = f"a `// G-allow:` marker {test} pins"
            scopes.extend((scope, test) for scope in ZERO_ORPHAN_SCOPE.findall(text))
        self.assertTrue(scopes, f"premise: a {G_ALLOW_PIN_TESTS} test declares an orphan_count-0 `const SCOPE`")
        for scope, test in scopes:
            members = sorted(p for p in self.tracked if p.startswith(f"{scope}/") and p.endswith(".rs"))
            self.assertTrue(members, f"premise: {test}'s audit scope {scope} holds tracked .rs files")
            for path in members:
                gated[path] = f"the orphan_count-0 audit scope {scope} of {test}"
        for marker, gate, prefix in ESCAPE_MARKER_GATES:
            self.assertIn(gate, self.tracked, f"premise: {gate} honours `{marker}`")
            carriers = git("grep", "-l", "-F", marker, "--", f"{prefix}*.rs").split()
            self.assertTrue(carriers, f"premise: some file under {prefix} carries `{marker}`")
            for path in carriers:
                gated[path] = f"a `{marker}` escape {gate} honours"
        return gated

    def test_d_comment_gated_rust_files_are_forced(self):
        gated = self.comment_gated_files()
        self.assertTrue(gated, "premise: the census finds the G-allow pins")
        forced = self.forced(gated)
        unforced = [
            f"{path} carries {why}, which a comment-only change can drop, but is not forced to the "
            "full gate: add it to git.merge_config_only_full_gate_globs"
            for path, why in sorted(gated.items())
            if path not in forced
        ]
        self.assertEqual(unforced, [], "\n".join(unforced))


if __name__ == "__main__":
    unittest.main()
