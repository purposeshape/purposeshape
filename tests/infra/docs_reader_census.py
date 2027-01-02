"""
docs_reader_census.py — which files under crates/, gui/, tree-sitter-reify/,
tests/, scripts/ and hooks/ name a doc on a line that could read it, and which
of those mentions are known not to be reads.

Two members share it, each with its own rule for what a read demands:
tests/infra/test_narrow_merge_gate_policy.py holds the narrow merge gate's docs
allowlist to it, and tests/infra/test_verify_docs_readers.py the verify
planner's registry of the docs compiled tests read. NOT_A_LIVE_READ is the one
list of exempt mentions.

The census is textual, so it is a floor: it sees a path written out on one
line, whole or as separate segments ("docs", "x.md"), and not one built from a
variable or reached by walking a directory.

Not a test module (no `test_` prefix): run_all.sh never discovers it.
"""

import ast
import os
import re
import subprocess
from collections import defaultdict
from collections.abc import Mapping
from fnmatch import fnmatchcase
from functools import lru_cache
from pathlib import Path
from types import MappingProxyType

THIS_FILE = "tests/infra/docs_reader_census.py"
READER_TREES = ("tests/", "scripts/", "hooks/", "crates/", "gui/", "tree-sitter-reify/")
DOCS_TREE = "docs/"
MD_SUFFIX = ".md"
# Every line naming a covered doc holds one of these: a docs/ file the first, a root *.md the second.
GREPPED = ("docs", MD_SUFFIX)

# Line-comment markers by reader extension; a line whose first non-blank text starts with one is not a read.
HASH_COMMENT = ("#",)
SLASH_COMMENT = ("//", "/*", "*")
COMMENT_MARKERS = {
    **dict.fromkeys((".sh", ".bash", ".py", ".toml", ".txt", ".manifest", ".yaml", ".yml", ""), HASH_COMMENT),
    **dict.fromkeys((".rs", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".ri", ".c", ".cpp", ".h", ".grammar"), SLASH_COMMENT),
}
# A literal is a doc's path only when it stands alone as a path: no path character joins it on the
# left, and none but a full stop (end of a sentence) on the right. A run of path characters is cut at
# each full stop and at its end; a cut that is a covered path is a mention.
PATH_RUN = re.compile(r"[A-Za-z0-9_./-]+")
# What stands between two string literals that are segments of one path: `'docs', 'x.md'`,
# `"docs" / "x.md"`, `Path("docs") / "x.md"` and `.join("docs").join("x.md")`.
SEGMENT_JOINT = re.compile(r"""["']\s*(?:,|\)?\s*/|\)\s*\.join\()\s*["']""")
PY_DOCSTRING_OWNERS = (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)

# (site file glob, docs path glob) -> why that site does not read the doc's content. Both keys
# match with fnmatchcase. Each entry needs its one-line reason: a pointer inside an error message,
# a fixture path inside a scratch repo, a reader every narrow docs run selects anyway. An entry for
# a site that names a few docs is keyed by each doc it names today, so a later real read of another
# doc from that file is not exempt; a doc glob keys only a bulk data file (a corpus, a
# manifest, a survey, the crate Cargo.toml readme keys) or a reason that holds for the whole file.
POINTER = "names the doc in a message, help text or ignore reason; never opens it"
CITATION = "a citation carried as data (package description, provenance, rule, reference, basis, decision); nothing opens it"
FIXTURE = "a path or text inside a fixture file or a scratch tree the member builds; the real doc is never read"
INPUT = "a path handed to a planner, guard, classifier or footprint as a name; its content is never read"
SELECTED = "read by tests/infra/test_cited_test_paths_resolve.sh, which every narrow docs run selects (STAGED_WHOLE_TREE_LEAVES)"
MAP_ROW = "an infra-map row: the narrow docs command runs that row's test when the doc changes"
SKIP_METADATA = "run_all.sh skip-engine metadata (a closure row or a literal exemption); it lists paths, never reads them"
NOT_A_GATE = "an on-demand agent script no gate runs on the checkout; tests/infra/test_review_readme.py runs it in a scratch tree"
ON_DEMAND = "the site's only reader of the doc is an #[ignore]d on-demand test, which its crate's suite does not run"
CORPUS_TEXT = (
    "corpus-entry provenance/rule/note/today text and runner messages; the corpus runner opens only files "
    "under its own tests/corpus tree"
)
SURVEY_TEXT = "text of a disposition, of the rendered survey or of a failure message; the named doc is never opened"


def _entries(reason: str, *pairs: tuple[str, str]) -> dict[tuple[str, str], str]:
    return dict.fromkeys(pairs, reason)


NOT_A_LIVE_READ: dict[tuple[str, str], str] = {
    **_entries(CORPUS_TEXT, ("crates/reify-eval-instances/tests/*", "docs/*")),
    **_entries(
        SURVEY_TEXT,
        ("crates/reify-compiler/tests/harness_ctor_conformance_survey/disposition.rs", "docs/*"),
        ("crates/reify-compiler/tests/harness_ctor_conformance_survey/render.rs", "docs/*"),
        ("crates/reify-compiler/tests/harness_ctor_conformance_survey/generator.rs", "docs/prds/merge-gate-compile-cost.md"),
    ),
    **_entries(
        CITATION,
        ("crates/*/Cargo.toml", "docs/*"),
        ("tests/prd-gate/*", "docs/*"),
        ("crates/reify-compiler/stdlib/fdm*.ri", "docs/prds/v0_5/fdm-as-printed-fea.md"),
        ("crates/reify-audit/src/pdrop_baseline.rs", "docs/prds/v0_6/trampoline-param-drop-closure.md"),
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
        ("tree-sitter-reify/test/corpus/*", "docs/*"),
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
        ("tests/infra/scope_record_harness.py", "docs/getting-started.md"),
        ("tests/infra/test_affected_crates_lib.sh", "CLAUDE.md"),
        ("tests/infra/test_verify_pipeline_guard.sh", "docs/notes/spec-anchor-contract.md"),
        ("tests/infra/test_verify_scope.sh", "docs/gui-event-channels/solver-progress.md"),
        ("tests/infra/verify_scenarios.py", "docs/gui-event-channels/solver-progress.md"),
    ),
    **_entries(
        ON_DEMAND,
        ("crates/reify-audit/tests/baseline_report_freshness.rs", "docs/architecture-audit/g-tool-baseline-report.md"),
    ),
    **_entries(SELECTED, ("tests/infra/cited-test-path-baseline.manifest", "*")),
    **_entries(MAP_ROW, ("scripts/verify-pipeline-infra-tests.txt", "*")),
    **_entries(
        SKIP_METADATA,
        ("tests/infra/run-all-skip-literals.manifest", "*"),
    ),
    **_entries(NOT_A_GATE, ("scripts/review-readme.sh", "*")),
    **_entries(
        POINTER,
        ("crates/reify-audit/src/bin/*.rs", "docs/notes/diagnostic-severity-policy.md"),
        ("crates/reify-audit/src/cli/args.rs", "docs/notes/diagnostic-severity-policy.md"),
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
        ("crates/reify-kernel-occt/src/runtime_version.rs", "docs/notes/occt-dual-load.md"),
        ("crates/reify-kernel-occt/tests/harness_occt/step_document_integration.rs", "docs/prds/v0_6/step-assembly-import.md"),
        ("crates/reify-lsp/src/lib.rs", "docs/prds/v0_6/tooling-front-end.md"),
        ("crates/reify-spec-conformance/tests/fixture_tree.rs", "docs/prds/v0_6/spec-conformance-suite.md"),
        ("crates/reify-test-support/src/rung_ratchet.rs", "docs/notes/old-evaluation-core-hold.toml"),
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
        ("scripts/check-jcodemunch-fixtures.sh", "README.md"),
        ("scripts/check-manifold-deps.sh", "CLAUDE.md"),
        ("scripts/check-manifold-deps.sh", "docs/notes/occt-dual-load.md"),
        ("scripts/git-rerere-guard.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/harness_layout.py", "docs/contributor/harness-layout-contract.md"),
        ("scripts/jobserver-acceptance.py", "docs/prds/jobserver-merge-priority-balancer.md"),
        ("scripts/jobserver-tuning-harness.py", "docs/prds/jobserver-merge-priority-balancer.md"),
        ("scripts/refresh-warm-base.sh", "CLAUDE.md"),
        ("scripts/seed-warm-lane.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/seed-warm-lane.sh", "docs/prds/warm-lane-pool-cow-seeding.md"),
        ("scripts/setup-dev.sh", "docs/getting-started.md"),
        ("scripts/setup-dev.sh", "docs/notes/git-rerere-shared-worktree-hazard.md"),
        ("scripts/setup-dev.sh", "docs/notes/host-sccache-retirement.md"),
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
        ("tests/infra/test_host_global_unit_pinning.sh", "docs/notes/host-sccache-retirement.md"),
        ("tests/infra/test_nextest_slow_priority.sh", "docs/notes/elastic-body-e2e-solver-threading-measurement.md"),
        ("tests/infra/test_nextest_slow_priority.sh", "docs/prds/offline-deep-test-lane.md"),
        ("tests/infra/test_reify_audit_pdiag.sh", "docs/notes/diagnostic-severity-policy.md"),
        ("tests/infra/test_reify_audit_ptodo.sh", "docs/prds/reify-audit-ptodo-detector.md"),
    ),
}

def not_a_live_read(site: str, path: str) -> bool:
    """A NOT_A_LIVE_READ entry exempts `site`'s mention of `path`."""
    return any(fnmatchcase(site, s) and fnmatchcase(path, p) for s, p in NOT_A_LIVE_READ)


def census_paths(tracked: frozenset[str]) -> frozenset[str]:
    """The docs the census covers: every tracked file under docs/, and each root-level *.md."""
    return frozenset(
        path for path in tracked if path.startswith(DOCS_TREE) or ("/" not in path and path.endswith(MD_SUFFIX))
    )


@lru_cache(maxsize=None)
def read_sites(
    root: Path, tracked: frozenset[str], paths: frozenset[str]
) -> Mapping[str, tuple[tuple[str, int], ...]]:
    """{doc in `paths`: ((site file, line), ...)} over the reader trees' non-.md, non-comment lines,
    NOT_A_LIVE_READ's included, in the tree at `root` whose tracked files are `tracked`.

    One grep, then named_paths per line: a grep of every path as its own pattern takes minutes on a
    loaded host."""
    patterns = [arg for text in GREPPED for arg in ("-e", text)]
    found = subprocess.run(
        ["git", "-C", str(root), "grep", "-n", "-I", "-F", *patterns,
         "--", *READER_TREES, f":!*{MD_SUFFIX}", f":!{THIS_FILE}"],
        capture_output=True, text=True,
    )
    if found.returncode not in (0, 1):
        raise AssertionError(f"git grep exited {found.returncode}: {found.stderr}")
    sites = defaultdict(list)
    for line in found.stdout.splitlines():
        site, number, text = line.split(":", 2)
        named = sorted(path for path in named_paths(text, paths) if not _names_a_local_file(site, path, tracked))
        if not named or is_comment_line(site, text) or int(number) in docstring_lines(root, site):
            continue
        for path in named:
            sites[path].append((site, int(number)))
    return MappingProxyType({path: tuple(found) for path, found in sites.items()})


def _names_a_local_file(site: str, path: str, tracked: frozenset[str]) -> bool:
    """A bare root-level name (README.md) beside a tracked file of that name names the local file."""
    if "/" in path:
        return False
    local = f"{os.path.dirname(site)}/{path}"
    return local != path and local in tracked


def is_comment_line(site: str, text: str) -> bool:
    name = site.rsplit("/", 1)[-1]
    extension = os.path.splitext(name)[1]
    markers = COMMENT_MARKERS.get(extension, ())
    return text.lstrip().startswith(markers) if markers else False


def named_paths(text: str, paths: frozenset[str]) -> set[str]:
    """The covered paths `text` names standing alone (see PATH_RUN), whole or as segments, plus a `docs/`
    path reached through a root prefix: `$REPO_ROOT/docs/x.md`, `../../docs/x.md`,
    `CARGO_MANIFEST_DIR/../../docs/x.md`."""
    return {
        path
        for spelling in {text, SEGMENT_JOINT.sub("/", text)}
        for run in PATH_RUN.findall(spelling)
        for end in (*(i for i, character in enumerate(run) if character == "."), len(run))
        for path in _covered_tails(run[:end], paths)
    }


def _covered_tails(candidate: str, paths: frozenset[str]) -> set[str]:
    tails = {candidate} & paths
    start = candidate.find(DOCS_TREE)
    while start > 0:
        if candidate[start - 1] == "/" and candidate[start:] in paths:
            tails.add(candidate[start:])
        start = candidate.find(DOCS_TREE, start + 1)
    return tails


@lru_cache(maxsize=None)
def docstring_lines(root: Path, site: str) -> frozenset[int]:
    """The 1-based lines of a tracked .py file's module, class and function docstrings: prose, not reads."""
    if not site.endswith(".py"):
        return frozenset()
    try:
        tree = ast.parse((root / site).read_text(encoding="utf-8"))
    except (SyntaxError, UnicodeDecodeError):
        return frozenset()
    lines = set()
    for node in ast.walk(tree):
        if isinstance(node, PY_DOCSTRING_OWNERS) and node.body:
            first = node.body[0]
            if isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str):
                lines.update(range(first.lineno, first.end_lineno + 1))
    return frozenset(lines)


def crate_root(path: str, tracked: frozenset[str]) -> str:
    """The nearest ancestor directory of `path` holding a tracked Cargo.toml."""
    parts = path.split("/")[:-1]
    while parts:
        if "/".join((*parts, "Cargo.toml")) in tracked:
            return "/".join(parts)
        parts.pop()
    raise AssertionError(f"{path} is in no crate")
