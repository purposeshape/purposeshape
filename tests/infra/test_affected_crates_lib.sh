#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_affected_crates_lib.sh — drift test for scripts/affected-crates-lib.sh
#
# Validates that affected_crates() correctly maps changed files to the
# affected workspace-crate set per docs/prds/verify-scope-contract.md §3 C3/C4/C5.
#
# Assertions (B8 battery):
#   1. C4: Cargo.lock (global) forces ALL (a ROUTING row, item 20)
#   2. C1/§5: non-crate paths (docs/**, gui/src/**) contribute no crates (no
#      ALL) (ROUTING rows, item 20)
#   3. C5: unmappable path forces ALL (a ROUTING row, item 20)
#   4. crates/<leaf-crate>/** maps to itself (reify-cli has no dependents)
#   5. gui/src-tauri/** maps to reify-gui
#   6. reverse closure of reify-core is NOT the ALL sentinel
#   7. reverse closure of reify-core contains sampled dependents (reify-ir, reify-eval, reify-cli, reify-gui)
#   8. reverse closure of reify-ir is NOT the ALL sentinel
#   9. cargo metadata failure -> ALL (C5)
#  10. global anywhere in arg list -> ALL
#  11. (task 4938) dev-dep non-transitivity: an OCCT-seed closure excludes a
#      dev-dep-of-a-dev-dep (reify-eval-fea-tests) whose own test binary links
#      no OCCT, while still including the seed (reify-kernel-occt) and a
#      direct dev-dependent (reify-eval) that does compile OCCT
#  12. (task 4938) tests/infra/* non-crate allowlist composes with crate
#      accumulation in a mixed diff (narrows; does not force ALL)
#  13. (task 4938 amendment; unified by task 5124) drift guard:
#      affected_crates(occt-seed) equals occt_touching_set — the lib's
#      affected_crates_closure and occt_touching_set share one compile
#      closure, and this cross-check fails loudly if either's seed handling
#      regresses
#  14. (task 5124; repointed by task 9319) affected_crates_closure, the lib's
#      public closure entry, seeded by name (bypassing attribution): its
#      output equals occt_touching_set, which shares its closure helper
#  15. (task 6292) cold registry cache: with CARGO_HOME redirected to an
#      empty dir, affected_crates fails wide into the C5 ALL path and emits
#      the fallback diagnostic on stderr — i.e. affected_crates_closure's
#      `cargo metadata` performs no network I/O — and does so inside a 5s
#      wall-clock bound that separately guards the pre-commit-hook stall
#      hazard (the ALL/diagnostic pair is what discriminates; see the
#      "WHAT PROVES WHAT" note on that block)
#  16. (task 6292) argv coverage: affected_crates_closure invokes cargo metadata
#      with --offline alongside task 6277's --locked
#  17. (task 7427) INERT-SPOT: the inert class
#      (scripts/reify_path_attribution.py::_INERT_GLOBS)
#      is ONE list shared with verify.sh's decide_scope, so a mixed
#      crate + top-level *.md diff narrows to the crate-alone closure
#      instead of C5-widening to ALL — while an unmappable NON-inert path
#      still widens, and a crate-OWNED *.md/*.yaml still maps to its owning
#      crate, because attribution outranks the inert class on both sides
#  18. (task 7427) EXAMPLES-CORPUS: examples/**/*.ri (flat and nested) maps
#      to the declared reader crates instead of C5-widening to ALL, while
#      non-.ri, non-inert content under examples/ still widens; plus
#      CORPUS-READERS-DECLARED, a derived-⊆-declared guard that holds the
#      crates' corpus_reader declarations to the repo's real Rust sources
#  19. (task 7096) a per-crate manifest touch (crates/*/Cargo.toml,
#      gui/src-tauri/Cargo.toml) additionally contributes the crate that
#      hosts the workspace crate-DAG gate, a non-manifest source touch
#      does not, and the ALL sentinel is never unioned with it; the gate
#      crate is unioned into the closure's result, never seeded (a set
#      equality against the crate's source-touch closure, with the premise
#      that makes it discriminate pinned alongside); plus a drift
#      guard pinning the module's DAG_GATE_CRATE to a real workspace member that
#      hosts the gate; and a manifest whose crate resolves to no workspace
#      package is exactly ALL, composing with task 6268's unresolvable-seed
#      C5 arm
#  20. (task 9319) ROUTING: named boundary cases through affected_crates over
#      a synthetic workspace (a subshell-scoped cargo() stub), each with a
#      hand-written expected set — crate src and tests/ files, an inert
#      crates/README.md against a crate-owned README, a per-crate manifest,
#      tests/infra and its prefix boundary (tests/infrastructure/), docs, a doc
#      a compiled test reads (task 6077: its reader, though nothing seeds),
#      every C4 global glob, an empty crate name, a crates/ root manifest,
#      the dev-dep-of-a-dev-dep exclusion, gui/src-tauri, gui/src, a renamed
#      or deleted crate directory (with its stderr cause), an unmappable
#      path, and (task 9313) an examples/*.ri path, which seeds the crates
#      declaring corpus_reader: their closure, unioned with a crate source's,
#      or ALL with the cause on stderr when the class cannot be resolved.
#      (task 8662) ONCE pins one `attribute` (and at most one `closure` and
#      one `cargo metadata`) per affected_crates call
#  21. (task 8662) PATH-FACTS: reify_path_attribution.py's `attribute` CLI
#      prints one record of independent facts (is_global, inert, tree, seed
#      crates, seed classes and unioned crates) per input line, in order;
#      JSON agrees with TSV; bad argv exits non-zero
#  22. (task 8662) CLOSURE: reify_path_attribution.py's `closure` CLI over a
#      synthetic workspace — normal/build edges propagate, a dev edge only
#      from the tested member, non-members never reported; an unknown seed is
#      an empty exit-0 answer, malformed metadata exits non-zero; --class
#      seeds the crates declaring a scope class (task 9313); and
#      affected_crates_closure (task 9319) prints the same A B E F G, fails
#      wide to ALL naming the unresolvable seed for an unknown one, and prints
#      nothing for no seeds
#  23. (task 8662) GUARD: occt-scope-lib.sh and affected-crates-lib.sh each
#      refuse to source without reify_path_attribution.py next to them,
#      naming the module
#  24. (task 9993) cold-registry pin: an empty CARGO_HOME cannot narrow
#      reify-core's closure before the suite's own cargo fetch runs (negative
#      control), and once that fetch has filled it, affected_crates and
#      _workspace_member_dirs give exactly their warm answers
#  25. (task 9319, folding #7766) with real cargo, a source file under a crate
#      directory that names no workspace package is exactly ALL, its stderr
#      naming the unresolvable seed and not a cargo failure; reify-doc is the
#      positive control that still narrows
#  26. (task 6909) SPEC-COUPLED: with real cargo, the language spec
#      (docs/reify-language-spec.md) prints reify-spec-conformance's closure
#      plus tree-sitter-reify and reify-syntax (unioned, never seeded) and its
#      tombstones print that closure alone, while a prose doc elsewhere under
#      docs/ still prints nothing; plus SPEC-READERS-DRIFT, a derived-⊆-closure
#      guard over the Rust sources that read either file

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$REPO_ROOT/scripts/affected-crates-lib.sh" ] || { echo "ERROR: affected-crates-lib.sh not found at $REPO_ROOT/scripts/affected-crates-lib.sh"; exit 1; }
source "$REPO_ROOT/scripts/affected-crates-lib.sh"

# Also source occt-scope-lib.sh (read-only usage — sourcing, not editing) so
# this file can cross-check affected_crates_closure against occt_touching_set.
# Both delegate to the same compile-closure helper, so the cross-check pins
# each caller's seed handling, not the helper. See the drift-guard assertion
# below.
[ -f "$REPO_ROOT/scripts/occt-scope-lib.sh" ] || { echo "ERROR: occt-scope-lib.sh not found at $REPO_ROOT/scripts/occt-scope-lib.sh"; exit 1; }
source "$REPO_ROOT/scripts/occt-scope-lib.sh"

source "$SCRIPT_DIR/cargo_inputs_lib.sh"

# The attribution module's CLI: the suite reads the module's values through it
# rather than through any lib's internals.
_ATTRIBUTION_CLI="$REPO_ROOT/scripts/reify_path_attribution.py"

echo "=== affected-crates-lib drift tests ==="

# The workspace's locked registry inputs, for every target:
# affected_crates_closure's and _workspace_member_dirs' unfiltered
# `cargo metadata --offline` needs them all.
_acl_fetch_cargo_inputs() { cargo_inputs_fetch --manifest-path "$REPO_ROOT/Cargo.toml"; }

echo ""
echo "--- Cargo inputs ---"
assert_infra_input "cargo fetch --locked obtains the workspace's locked registry inputs (all targets)" \
    "$CARGO_INPUTS_UNAVAILABLE_RC" _acl_fetch_cargo_inputs

# ---------------------------------------------------------------------------
# Synthetic workspaces, shared by ROUTING and CLOSURE: a hand-built
# `cargo metadata` answer, served to a lib entry by a stubbed cargo.
# ---------------------------------------------------------------------------

# _synthetic_cargo_meta <package>... [-- <non-member package>...] — print
# `cargo metadata --format-version 1` JSON holding the keys the closure reads:
# workspace_members, packages and resolve.nodes. A <package> is
# <name>[@<class>]...[:<dep>:<kind>]...: the keys its reify-scope table sets to
# true, then one <dep>:<kind> pair per edge to a dependency, <kind> being
# normal, build or dev. A package after `--` is in packages and
# resolve.nodes but not in workspace_members. Exits non-zero on a malformed
# <package>.
_synthetic_cargo_meta() {
    python3 -S -c '
import json, sys
KINDS = {"normal": None, "build": "build", "dev": "dev"}
def pkg_id(name):
    return f"{name} 0.1.0 (path+file:///w/{name})"
specs = sys.argv[1:]
first_non_member = specs.index("--") if "--" in specs else len(specs)
members, packages, nodes = [], [], []
for i, spec in enumerate(specs):
    if i == first_non_member:
        continue
    declared, *edge_fields = spec.split(":")
    name, *classes = declared.split("@")
    deps, kinds = edge_fields[0::2], edge_fields[1::2]
    if not name or len(deps) != len(kinds) or not set(kinds) <= KINDS.keys():
        sys.exit(f"_synthetic_cargo_meta: bad package {spec!r}: want <name>[@<class>]...[:<dep>:<normal|build|dev>]...")
    if i < first_non_member:
        members.append(pkg_id(name))
    packages.append({"id": pkg_id(name), "name": name,
                     "metadata": {"reify-scope": dict.fromkeys(classes, True)} if classes else None})
    nodes.append({"id": pkg_id(name),
                  "deps": [{"pkg": pkg_id(d), "dep_kinds": [{"kind": KINDS[k]}]}
                           for d, k in zip(deps, kinds)]})
print(json.dumps({"workspace_members": members, "packages": packages,
                  "resolve": {"nodes": nodes}}))
' "$@"
}

# _with_stub_metadata <meta> <out-var> <err-var> <cmd>... — run <cmd> with
# cargo stubbed to answer `metadata` with <meta>; any other cargo call fails,
# so a wrong invocation reds instead of being served. Sets <out-var> to
# <cmd>'s stdout and <err-var> to its stderr, and returns <cmd>'s status (1 if
# stderr cannot be captured). The stub is defined in the command
# substitution's subshell, so it never leaks into a real-cargo block.
_with_stub_metadata() {
    local _wsm_meta="$1" _wsm_out_var="$2" _wsm_err_var="$3" _wsm_errf _wsm_out _wsm_rc
    shift 3
    _wsm_errf="$(mktemp "${TMPDIR:-/tmp}/reify-stub-metadata-err.XXXXXX")" || return 1
    _wsm_out="$(
        cargo() { [ "${1:-}" = metadata ] || return 1; printf '%s\n' "$_wsm_meta"; }
        "$@" 2>"$_wsm_errf"
    )" && _wsm_rc=0 || _wsm_rc=$?
    printf -v "$_wsm_out_var" '%s' "$_wsm_out"
    printf -v "$_wsm_err_var" '%s' "$(cat "$_wsm_errf")"
    rm -f "$_wsm_errf"
    return "$_wsm_rc"
}

# ---------------------------------------------------------------------------
# ROUTING (task 9319): named boundary cases through the public affected_crates.
#
# One row per class of path, each with a hand-written expected set, so
# breaking one class reds that class's own row. The workspace is SYNTHETIC,
# served by _with_stub_metadata. That keeps every expected set small, exact
# and immune to the real graph moving, while still driving the whole public
# path: the attribution facts, the routing precedence, the closure and its C5
# arms. A C4 row's ALL prints the same as a C5 row's; PATH-FACTS pins which
# fact a path carries.
#
# Members, each edge pointing at the dependency:
#   rt-leaf                          no edges
#   rt-lib                           no edges
#   rt-app         normal -> rt-lib
#   rt-tested         dev -> rt-lib
#   rt-tested-dev     dev -> rt-tested   a dev-dep of a dev-dep of rt-lib
#   reify-gui                        no edges (gui/src-tauri's crate)
#   reify-build-utils                no edges (the crate-DAG gate's host)
#   rt-corpus                        no edges; declares corpus_reader
#   rt-corpus-user normal -> rt-corpus
# ---------------------------------------------------------------------------
echo ""
echo "--- ROUTING: named boundary cases through affected_crates (synthetic workspace) ---"

_ROUTING_META=""
_routing_meta_once() {
    [ -n "$_ROUTING_META" ] && return 0
    _ROUTING_META="$(_synthetic_cargo_meta rt-leaf rt-lib rt-app:rt-lib:normal \
        rt-tested:rt-lib:dev rt-tested-dev:rt-tested:dev reify-gui reify-build-utils \
        rt-corpus@corpus_reader rt-corpus-user:rt-corpus:normal)"
}

# _routing_run <path>... — affected_crates over the synthetic workspace. Sets
# _ROUTING_OUT (LC_ALL=C sorted, space-joined), _ROUTING_ERR and _ROUTING_RC.
_ROUTING_OUT=""
_ROUTING_ERR=""
_ROUTING_RC=""
_routing_run() {
    local out=""
    _routing_meta_once || return 1
    _with_stub_metadata "$_ROUTING_META" out _ROUTING_ERR affected_crates "$@" \
        && _ROUTING_RC=0 || _ROUTING_RC=$?
    _ROUTING_OUT="$(printf '%s' "$out" | LC_ALL=C sort | tr '\n' ' ')"
    _ROUTING_OUT="${_ROUTING_OUT% }"
}

_check_routing_case() {
    # Usage: <path> <expected: LC_ALL=C sorted, space-joined; empty for none>
    _routing_run "$1" || return 1
    echo "$1: want=[$2] got=[$_ROUTING_OUT] rc=$_ROUTING_RC stderr=[$_ROUTING_ERR]"
    [ "$_ROUTING_RC" = 0 ] && [ "$_ROUTING_OUT" = "$2" ]
}

# _routing_case <name> <path> <expected> — one row of the table below.
_routing_case() {
    assert "ROUTING $1: $2 -> [$3]" _check_routing_case "$2" "$3"
}

# A doc that one reify-cli test reads, so its edit must reach that crate.
_ROUTING_READ_DOC="docs/prds/v0_6/units-length-gate-completion.md"

_routing_case "crate src file"                 crates/rt-leaf/src/lib.rs   "rt-leaf"
_routing_case "crate tests/ file"              crates/rt-leaf/tests/it.rs  "rt-leaf"
_routing_case "crates/ README owned by no crate (inert)" \
                                               crates/README.md            ""
_routing_case "crate-owned README (attribution outranks inert)" \
                                               crates/rt-leaf/README.md    "rt-leaf"
_routing_case "per-crate manifest (DAG-gate crate unioned)" \
                                               crates/rt-leaf/Cargo.toml   "reify-build-utils rt-leaf"
_routing_case "tests/infra path"               tests/infra/test_cpu_load_governance.sh ""
_routing_case "tests/infra prefix boundary (C5)" \
                                               tests/infrastructure/x      "ALL"
_routing_case "docs/ path"                     docs/architecture/x.md      ""
_routing_case "docs/ path a compiled test reads (its reader, unioned with no seed)" \
                                               "$_ROUTING_READ_DOC"        "reify-cli"
_routing_case "workspace-root Cargo.toml (C4)" Cargo.toml                  "ALL"
_routing_case "workspace-root Cargo.lock (C4)" Cargo.lock                  "ALL"
_routing_case ".cargo/ config (C4)"            .cargo/config.toml          "ALL"
_routing_case "tree-sitter-reify/ file (C4)"   tree-sitter-reify/grammar.js "ALL"
_routing_case "rust-toolchain file (C4)"       rust-toolchain.toml         "ALL"
_routing_case "empty crate name (C5)"          crates//x                   "ALL"
_routing_case "crates/ root manifest (C5)"     crates/Cargo.toml           "ALL"
_routing_case "dev-dep-only edge (a dev-dep of a dev-dep is excluded)" \
                                               crates/rt-lib/src/lib.rs    "rt-app rt-lib rt-tested"
_routing_case "gui/src-tauri path"             gui/src-tauri/src/main.rs   "reify-gui"
_routing_case "gui/src frontend path"          gui/src/App.tsx             ""
_routing_case "renamed or deleted crate directory (C5)" \
                                               crates/rt-gone/src/lib.rs   "ALL"
_routing_case "unmappable path (C5)"           some/unknown/place.zzz      "ALL"
_routing_case "corpus .ri (the corpus_reader crates)" \
                                               examples/a.ri               "rt-corpus rt-corpus-user"
_routing_case "nested corpus .ri"              examples/d/a.ri             "rt-corpus rt-corpus-user"

# The renamed/deleted row's ALL must come from the closure's unresolvable-seed
# C5 rule: affected_crates' own second empty-closure enforcement would print
# ALL even with that rule gone, so only the diagnostic tells them apart.
_check_routing_unresolved_seed_names_cause() {
    _routing_run crates/rt-gone/src/lib.rs || return 1
    echo "got=[$_ROUTING_OUT] stderr=[$_ROUTING_ERR]"
    [[ "$_ROUTING_ERR" == *"seed crate(s) resolved to no workspace package"* ]]
}
assert "ROUTING renamed or deleted crate directory: stderr names the unresolvable seed" \
    _check_routing_unresolved_seed_names_cause

_check_routing_corpus_with_crate_source() {
    _routing_run examples/a.ri crates/rt-leaf/src/lib.rs || return 1
    echo "got=[$_ROUTING_OUT] rc=$_ROUTING_RC stderr=[$_ROUTING_ERR]"
    [ "$_ROUTING_RC" = 0 ] && [ "$_ROUTING_OUT" = "rt-corpus rt-corpus-user rt-leaf" ]
}
assert "ROUTING corpus .ri with a crate source: the union of both closures" \
    _check_routing_corpus_with_crate_source

_check_routing_read_doc_with_crate_source() {
    _routing_run "$_ROUTING_READ_DOC" crates/rt-leaf/src/lib.rs || return 1
    echo "got=[$_ROUTING_OUT] rc=$_ROUTING_RC stderr=[$_ROUTING_ERR]"
    [ "$_ROUTING_RC" = 0 ] && [ "$_ROUTING_OUT" = "reify-cli rt-leaf" ]
}
assert "ROUTING a doc a compiled test reads with a crate source: the source's closure plus the doc's reader" \
    _check_routing_read_doc_with_crate_source

# _check_routing_unresolvable_class <word> <package>... — over this workspace,
# which cannot resolve corpus_reader, a corpus .ri is exactly ALL with <word>
# on stderr, while a crate source alone still narrows.
_check_routing_unresolvable_class() {
    local word="$1" _ROUTING_META
    shift
    _ROUTING_META="$(_synthetic_cargo_meta "$@")" || return 1
    _check_routing_case examples/a.ri ALL || return 1
    [[ "$_ROUTING_ERR" == *"$word"* ]] || return 1
    _check_routing_case crates/rt-leaf/src/lib.rs rt-leaf
}
assert "ROUTING corpus .ri, no crate declares corpus_reader: ALL, stderr naming the class; a crate source still narrows" \
    _check_routing_unresolvable_class corpus_reader rt-leaf rt-lib
assert "ROUTING corpus .ri, a misspelt scope key: ALL, stderr naming the key; a crate source still narrows" \
    _check_routing_unresolvable_class corpus_raeder rt-leaf rt-lib@corpus_raeder

# ---------------------------------------------------------------------------
# INERT-SPOT (task 7427): the inert class is ONE list, shared with decide_scope.
# These assertions pin the two classifications together — the mixed
# crate + top-level *.md diff is the shape the old two-copy version widened to
# ALL. Contract and cost: §3 of docs/prds/verify-scope-contract.md.
# ---------------------------------------------------------------------------
echo ""
echo "--- INERT-SPOT: the inert class matches decide_scope's (scripts/reify_path_attribution.py::_INERT_GLOBS) ---"

_check_mixed_md_not_ALL() {
    local out
    out="$(affected_crates crates/reify-doc/src/lib.rs README.md)"
    [ "$out" != "ALL" ]
}
assert "crate + top-level README.md is NOT the ALL sentinel" _check_mixed_md_not_ALL

_check_mixed_md_equals_crate_alone() {
    local with_md without_md
    with_md="$(affected_crates crates/reify-doc/src/lib.rs README.md)"
    without_md="$(affected_crates crates/reify-doc/src/lib.rs)"
    echo "with README.md: [$with_md]"
    echo "crate alone:    [$without_md]"
    [ "$with_md" = "$without_md" ]
}
assert "an inert *.md contributes nothing: closure equals the crate-alone closure" \
    _check_mixed_md_equals_crate_alone

assert "top-level *.yaml -> empty (not ALL)" \
    test -z "$(affected_crates dark-factory-orchestrator.yaml)"

assert "top-level *.md -> empty (not ALL)" \
    test -z "$(affected_crates CLAUDE.md)"

# Fail-wide is narrowed, not weakened: an unmappable NON-inert path still
# C5-widens. scripts/verify.sh is the sharpest case — a verify-pipeline
# artifact whose blast radius is the whole workspace.
assert "unmappable non-inert path still forces ALL (C5 preserved)" \
    test "$(affected_crates scripts/verify.sh)" = "ALL"

# Crate ATTRIBUTION outranks the inert class (contract §5). The two fixtures
# below are chosen because they are real compile/test inputs rather than
# incidental docs — crates/reify-mcp/src/tools/chunks/*.md are `include_str!`-ed
# by crates/reify-mcp/src/tools/language_chunks.rs, and
# crates/reify-doc/tests/snapshots/*.md are compared by
# crates/reify-doc/tests/fmt_markdown_tests.rs; 32 of the 33 tracked
# crates/**/*.{md,yaml,yml} are of that kind. Classifying one as "no crate"
# drops the very crate whose tests read the edited bytes.
_check_crate_owned_doc_maps_to_owner() {
    # Usage: <expected-crate> <crate-owned path>
    local expected="$1" path="$2" out
    out="$(affected_crates "$path")"
    echo "$path -> [$(printf '%s' "$out" | tr '\n' ' ')]"
    grep -qx "$expected" <<< "$out"
}
assert "an include_str!-ed crate-owned *.md maps to its owning crate" \
    _check_crate_owned_doc_maps_to_owner reify-mcp crates/reify-mcp/src/tools/chunks/syntax.md
assert "a crate-owned snapshot *.md maps to its owning crate" \
    _check_crate_owned_doc_maps_to_owner reify-doc crates/reify-doc/tests/snapshots/integration_full_v01.single.md

# A crate-owned doc narrows like its crate — it neither vanishes nor widens
# to ALL. Compared against the UNION of the two crates' own closures rather
# than a hand-written crate list, so the assertion cannot rot as the
# dependency graph moves.
_check_crate_owned_doc_unions() {
    local mixed expected
    mixed="$(affected_crates crates/reify-doc/src/lib.rs crates/reify-mcp/src/tools/chunks/syntax.md | sort -u)"
    expected="$( { affected_crates crates/reify-doc/src/lib.rs
                   affected_crates crates/reify-mcp/src/lib.rs; } | sort -u)"
    echo "lib + crate-owned .md: [$(printf '%s' "$mixed"    | tr '\n' ' ')]"
    echo "union of both crates:  [$(printf '%s' "$expected" | tr '\n' ' ')]"
    [ "$mixed" != "ALL" ] && [ "$mixed" = "$expected" ]
}
assert "crate + another crate's owned *.md equals the union of the two closures" \
    _check_crate_owned_doc_unions

# ---------------------------------------------------------------------------
# Step 7: direct-set printing — crate-mapped paths emit the crate name
# ---------------------------------------------------------------------------
echo ""
echo "--- Direct-set printing (no closure yet) ---"

assert "leaf crate cli -> itself" \
    test "$(affected_crates crates/reify-cli/src/main.rs)" = "reify-cli"

_check_gui_maps_reify_gui() {
    local out
    out="$(affected_crates gui/src-tauri/src/main.rs)" || return 1
    grep -qx reify-gui <<< "$out"
}
assert "gui/src-tauri maps to reify-gui" _check_gui_maps_reify_gui

# ---------------------------------------------------------------------------
# Step 9: C3 reverse-closure — low-level crate expands to dependents
# Ground-truth assertions encode independently-known dependency facts rather
# than comparing against a clone of the implementation (which would make any
# shared logic bug silently pass on both sides).
# ---------------------------------------------------------------------------
echo ""
echo "--- C3: reverse-dependency closure ---"

_check_reify_core_not_ALL() {
    local out
    out="$(affected_crates crates/reify-core/src/lib.rs)"
    [ "$out" != "ALL" ]
}
assert "reify-core closure is NOT the ALL sentinel" _check_reify_core_not_ALL

_check_contains() {
    # Usage: _check_contains <expected-crate> <input-file-path>
    local expected="$1" input_path="$2" out
    out="$(affected_crates "$input_path")" || return 1
    grep -qx "$expected" <<< "$out"
}
assert "reify-core closure contains reify-ir"    _check_contains reify-ir    crates/reify-core/src/lib.rs
assert "reify-core closure contains reify-eval"  _check_contains reify-eval  crates/reify-core/src/lib.rs
assert "reify-core closure contains reify-cli"   _check_contains reify-cli   crates/reify-core/src/lib.rs
assert "reify-core closure contains reify-gui"   _check_contains reify-gui   crates/reify-core/src/lib.rs

_check_reify_ir_not_ALL() {
    local out
    out="$(affected_crates crates/reify-ir/src/lib.rs)"
    [ "$out" != "ALL" ]
}
assert "reify-ir closure is NOT the ALL sentinel" _check_reify_ir_not_ALL

# ---------------------------------------------------------------------------
# Task 4938 Fix #1: dev-dep non-transitivity (cargo-accurate compile closure)
#
# cargo's compile semantics are NOT transitive over dev-deps: testing crate X
# compiles normal/build-closure(X) plus normal/build-closure(each DIRECT
# dev-dep of X); dev-deps of X's transitive deps never compile. A reverse
# closure that walks ALL dep kinds (null/build/dev) transitively
# over-approximates this.
#
# Ground-truth facts (independently known, not a clone of
# affected_crates_closure's algorithm — verified against
# scripts/occt-scope-lib.sh:occt_touching_set,
# which computes the OCCT-touching set from the FORWARD direction):
#   - reify-eval dev-deps reify-kernel-occt (crates/reify-eval/Cargo.toml) ->
#     reify-eval's own tests DO compile OCCT.
#   - reify-eval-fea-tests dev-deps reify-eval (its [dependencies] is empty) ->
#     a two-hop dev chain (occt <- reify-eval <- reify-eval-fea-tests) exists,
#     but reify-eval-fea-tests's test binary links no OCCT: normal-closure of
#     its direct dev-dep reify-eval does not carry reify-eval's OWN dev-dep on
#     OCCT. It must be EXCLUDED from an OCCT-seeded affected set.
#
# Placed BEFORE the cargo-metadata-failure stub below: that stub's `cargo()`
# shell function is defined in the current shell (assert invokes checkers
# directly, not in a subshell, per esc-4959-57) and is never unset, so it
# would otherwise leak into every assertion that follows it.
# ---------------------------------------------------------------------------
echo ""
echo "--- Task 4938 Fix #1: dev-dep non-transitivity ---"

_check_not_contains() {
    # Usage: _check_not_contains <unexpected-crate> <input-file-path>
    local unexpected="$1" input_path="$2" out
    out="$(affected_crates "$input_path")" || return 1
    ! grep -qx "$unexpected" <<< "$out"
}

_check_occt_seed_not_ALL() {
    local out
    out="$(affected_crates crates/reify-kernel-occt/src/lib.rs)"
    [ "$out" != "ALL" ]
}
assert "OCCT-seed closure is NOT the ALL sentinel" _check_occt_seed_not_ALL

assert "OCCT-seed closure does NOT contain reify-eval-fea-tests (dev-dep of a dev-dep; its test binary links no OCCT)" \
    _check_not_contains reify-eval-fea-tests crates/reify-kernel-occt/src/lib.rs

assert "OCCT-seed closure contains reify-kernel-occt (the seed itself)" \
    _check_contains reify-kernel-occt crates/reify-kernel-occt/src/lib.rs

assert "OCCT-seed closure contains reify-eval (direct dev-dependent whose own tests compile OCCT)" \
    _check_contains reify-eval crates/reify-kernel-occt/src/lib.rs

# ---------------------------------------------------------------------------
# Amendment (code-review follow-up, task 4938; unified by task 5124): drift
# guard between the two callers of the shared compile-closure model.
#
# affected_crates_closure (scripts/affected-crates-lib.sh) and occt_touching_set
# (scripts/occt-scope-lib.sh) both delegate to the single shared
# `_reify_compile_closure` helper (scripts/occt-scope-lib.sh) for the
# adj_normal/adj_dev + normal_closure algorithm (the PRD calls this "reused
# verbatim and parameterized" — docs/prds/verify-scope-contract.md §3),
# rather than each carrying its own copy. This equality check remains as a
# regression guard: it fails loudly if either wrapper's seed handling, or
# the shared helper itself, ever regresses.
# ---------------------------------------------------------------------------
echo ""
echo "--- Drift guard: affected_crates(occt-seed) == occt_touching_set ---"

_check_occt_seed_matches_touching_set() {
    local from_affected from_occt
    from_affected="$(affected_crates crates/reify-kernel-occt/src/lib.rs | sort -u)"
    from_occt="$(occt_touching_set | sort -u)"
    [ "$from_affected" = "$from_occt" ]
}
assert "affected_crates(occt-seed) equals occt_touching_set (both delegate to the shared helper)" \
    _check_occt_seed_matches_touching_set

# ---------------------------------------------------------------------------
# Task 5124 (repointed by task 9319): the lib's public closure entry, seeded
# by NAME.
#
# affected_crates_closure (scripts/affected-crates-lib.sh) takes seed crate
# names on argv. The drift guard above reaches it through affected_crates'
# path attribution; this seeds it with reify-kernel-occt by name, bypassing
# attribution, and compares it with real cargo against occt_touching_set,
# which shares the same `_reify_compile_closure` helper. So it pins the entry's
# argv seed handling, not the helper; a closure that lost its own seed would
# lose it on both sides, and the OCCT-seed membership check above is what
# catches that.
#
# Real cargo, so this stays ahead of every cargo() stub section below.
# ---------------------------------------------------------------------------
echo ""
echo "--- Task 5124: affected_crates_closure seeded by name ---"

_check_closure_entry_matches_occt() {
    local from_entry from_occt
    from_entry="$(affected_crates_closure reify-kernel-occt | sort -u)"
    from_occt="$(occt_touching_set | sort -u)"
    echo "affected_crates_closure reify-kernel-occt: [${from_entry//$'\n'/ }]"
    echo "occt_touching_set:                         [${from_occt//$'\n'/ }]"
    [ "$from_entry" = "$from_occt" ]
}
assert "affected_crates_closure reify-kernel-occt equals occt_touching_set" \
    _check_closure_entry_matches_occt

# ---------------------------------------------------------------------------
# Task 4938 Fix #2 composition guard: the tests/infra/* non-crate allowlist
# (already landed, ab021821fa) must compose with crate accumulation in a
# mixed diff — a tests/infra/* path contributes no crates but must not force
# ALL nor prevent a co-changed crate path from narrowing the set normally.
# ---------------------------------------------------------------------------
echo ""
echo "--- Task 4938 Fix #2 composition: tests/infra/* + crate path narrows together ---"

_check_mixed_not_ALL() {
    local out
    out="$(affected_crates tests/infra/test_cpu_load_governance.sh crates/reify-doc/src/lib.rs)"
    [ "$out" != "ALL" ]
}
assert "mixed tests/infra + crate diff is NOT the ALL sentinel" _check_mixed_not_ALL

_check_mixed_contains_reify_doc() {
    local out
    out="$(affected_crates tests/infra/test_cpu_load_governance.sh crates/reify-doc/src/lib.rs)" || return 1
    grep -qx reify-doc <<< "$out"
}
assert "mixed tests/infra + crate diff contains reify-doc" _check_mixed_contains_reify_doc

# ---------------------------------------------------------------------------
# EXAMPLES-CORPUS (task 7427): examples/**/*.ri maps to its reader crates.
#
# The examples/ tree is a test CORPUS: compiled Rust test targets walk it and
# open .ri leaves by path. With no seed rule for it, every one of the
# 264 tracked .ri files was an unmappable path — so the C5 arm fired and an
# .ri-only edit became the most expensive diff shape in the repo (a full
# workspace verify for a corpus edit). Mapping it to the declared reader set
# feeds those seeds through the normal reverse closure instead.
#
# Non-.ri, non-inert content under examples/ still takes C5: the mapping is a
# claim about .ri corpus leaves specifically, not about the directory.
# ---------------------------------------------------------------------------
echo ""
echo "--- EXAMPLES-CORPUS: examples/**/*.ri maps to the declared reader crates ---"

_check_examples_ri_not_ALL() {
    local out
    out="$(affected_crates examples/foo.ri)"
    echo "closure: [$out]"
    [ "$out" != "ALL" ] && [ -n "$out" ]
}
assert "examples/*.ri is NOT the ALL sentinel" _check_examples_ri_not_ALL

_check_examples_ri_contains() {
    # Usage: _check_examples_ri_contains <expected-crate>
    local out
    out="$(affected_crates examples/foo.ri)" || return 1
    grep -qx "$1" <<< "$out"
}
assert "examples/*.ri closure contains reify-eval"           _check_examples_ri_contains reify-eval
assert "examples/*.ri closure contains reify-compiler"       _check_examples_ri_contains reify-compiler
assert "examples/*.ri closure contains reify-cli"            _check_examples_ri_contains reify-cli
assert "examples/*.ri closure contains reify-eval-fea-tests" _check_examples_ri_contains reify-eval-fea-tests

# NESTED is the common real shape (examples/auto/, examples/ambient_default_
# material/, …), and a bash `case` glob's `*` matches `/`, so one arm covers
# both depths. Asserted as EQUALITY with the flat case so a future rule that
# accidentally keys on depth cannot pass.
_check_examples_nested_same_as_flat() {
    local nested flat
    nested="$(affected_crates examples/auto/bearing_unsat.ri)"
    flat="$(affected_crates examples/foo.ri)"
    echo "nested: [$nested]"
    echo "flat:   [$flat]"
    [ "$nested" = "$flat" ]
}
assert "nested examples/<dir>/*.ri closure equals the flat one" _check_examples_nested_same_as_flat

assert "examples/README.md -> empty (inert, not ALL)" \
    test -z "$(affected_crates examples/README.md)"

# Fail-wide PRESERVED for the two real non-.ri, non-inert tracked shapes.
assert "examples/**/*.gcode still forces ALL (C5 preserved)" \
    test "$(affected_crates examples/trajectory/test_data/printer_print_envelope.gcode)" = "ALL"

assert "examples/**/.gitkeep still forces ALL (C5 preserved)" \
    test "$(affected_crates examples/generics/.gitkeep)" = "ALL"

# ---------------------------------------------------------------------------
# CORPUS-READERS-DECLARED: every crate whose Rust sources read the corpus
# declares corpus_reader in its Cargo.toml (the same shape as
# test_release_scoped_scope.sh's Test 3).
#
# DERIVED ⊆ DECLARED, deliberately a subset and not an equality: an extra
# DECLARED crate only ever WIDENS the closure, which is the direction of error
# C5 already blesses. A new corpus reader that does not declare it is the real
# regression — that crate's tests would be narrowed AWAY by an edit to the
# very fixture they read.
# ---------------------------------------------------------------------------
echo ""
echo "--- CORPUS-READERS-DECLARED: every workspace member whose Rust sources read the examples/ corpus declares corpus_reader ---"

# _workspace_member_dirs — every workspace member's repo-relative directory and
# package name, TAB-separated, longest directory first so the prefix match below
# resolves a nested member to the nearest one.
#
# Read from `cargo metadata`, never hand-listed: a hand-kept pathspec stops
# meaning "every member" the moment one is added outside `crates/`, which is how
# this derivation first missed gui/src-tauri (reify-gui `include_str!`s a corpus
# leaf at compile time) and then tree-sitter-reify. Empty output means
# `cargo metadata` failed.
_workspace_member_dirs() {
    local meta
    meta="$( cd "$REPO_ROOT" && cargo metadata --format-version 1 --locked --offline 2>/dev/null )" || return 0
    printf '%s\n' "$meta" | python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
root = os.path.realpath(sys.argv[1])
members = set(meta["workspace_members"])
rows = [
    (os.path.relpath(os.path.dirname(os.path.realpath(p["manifest_path"])), root), p["name"])
    for p in meta["packages"] if p["id"] in members
]
for d, name in sorted(rows, key=lambda r: (-len(r[0]), r[0])):
    print(f"{d}\t{name}")
' "$REPO_ROOT"
}

# _derived_ri_corpus_crates — every workspace member with a non-comment Rust
# source line naming the examples/ corpus, one package name per line.
#
# TWO reader shapes are matched, because the literal one alone left this guard
# green by coincidence rather than by construction: a named leaf
# (`include_str!(".../examples/foo.ri")`) AND a directory walk
# (`collect_files(&root.join("examples"), "ri", …)`, or a path assembled with
# `format!("examples/{}.ri", …)`, which no `\.ri` pattern can see). A crate that
# only walked the directory would otherwise be an undeclared reader.
# OVER-derivation is the safe direction: it can only force a DECLARATION, and an
# extra declared crate merely widens — the direction of error C5 already blesses.
#
# A member with no §5 mapping rule of its own (tree-sitter-reify, which the
# module's is_global fact widens to ALL on its own edits) is still swept and
# still has to be declared if it ever reads the corpus: an examples/*.ri edit
# must reach the tests of every crate that opens those bytes, whatever that
# crate's own edits do.
_RI_CORPUS_READ_RE='examples/|"examples"'

# The DECLARED reader set, read through the module's public CLI once.
_declared_corpus_readers() {
    python3 -S "$_ATTRIBUTION_CLI" scope-members corpus_reader | tr '\n' ' '
}
_DECLARED_CORPUS_READERS="$(_declared_corpus_readers)" || _DECLARED_CORPUS_READERS=""

_derived_ri_corpus_crates() { _derived_reader_crates "$_RI_CORPUS_READ_RE"; }

# _derived_reader_crates <ERE> — every workspace member with a non-comment Rust
# source line matching <ERE>, one package name per line. CORPUS-READERS-DECLARED's
# derivation, shared with SPEC-READERS-DRIFT (task 6909).
_derived_reader_crates() {
    local read_re="$1" members
    members="$(_workspace_member_dirs)"
    [ -n "$members" ] || return 0

    local -a pathspecs=()
    local -A member_pkg=()
    local dir pkg
    while IFS=$'\t' read -r dir pkg; do
        [ -n "$dir" ] || continue
        pathspecs+=("$dir/**.rs")
        member_pkg["$dir"]="$pkg"
    done <<< "$members"

    git -C "$REPO_ROOT" grep -nE "$read_re" -- "${pathspecs[@]}" \
        | while IFS= read -r line; do
            # `path:lineno:code` — split off the prefix to inspect the CODE.
            local path="${line%%:*}"
            local code="${line#*:}"; code="${code#*:}"
            # A pure-comment mention is not a read: skip lines whose
            # first non-space characters are `//`.
            local trimmed="${code#"${code%%[![:space:]]*}"}"
            case "$trimmed" in //*) continue ;; esac
            # Project the source path onto its owning member: walk up parents
            # until one is a member directory (longest match wins).
            local owner="$path"
            while [ -n "$owner" ] && [ -z "${member_pkg[$owner]:-}" ]; do
                case "$owner" in */*) owner="${owner%/*}" ;; *) owner="" ;; esac
            done
            [ -n "$owner" ] && printf '%s\n' "${member_pkg[$owner]}"
        done | sort -u
}

_check_derived_subset_of_declared() {
    local derived missing=""
    derived="$(_derived_ri_corpus_crates)"
    echo "derived:  [$(printf '%s' "$derived" | tr '\n' ' ')]"
    echo "declared: [$_DECLARED_CORPUS_READERS]"
    [ -n "$derived" ] || { echo "derivation produced NOTHING — cargo metadata, the grep or the projection broke"; return 1; }
    [ -n "$_DECLARED_CORPUS_READERS" ] || { echo "no declared corpus reader could be read"; return 1; }
    local c
    while IFS= read -r c; do
        [ -n "$c" ] || continue
        case " $_DECLARED_CORPUS_READERS " in
            *" $c "*) ;;
            *) missing+=" $c" ;;
        esac
    done <<< "$derived"
    [ -z "$missing" ] || {
        echo "UNDECLARED corpus readers:$missing"
        echo "Add 'corpus_reader = true' under [package.metadata.reify-scope] in each one's Cargo.toml."
        return 1
    }
    return 0
}
assert "derived examples/*.ri reader crates ⊆ the crates declaring corpus_reader" \
    _check_derived_subset_of_declared

# ---------------------------------------------------------------------------
# ONCE (task 8662; PRD D10): affected_crates runs the module ONCE per
# invocation over its whole path list — one `attribute`, plus one `closure`
# over one `cargo metadata` only when something seeds — never once per path
# (#7491 measured 73 s per path against 3.9 s fork-free over 4,725 paths). A
# python3 shim on PATH and a cargo function log every invocation.
# ---------------------------------------------------------------------------
echo ""
echo "--- ONCE: affected_crates runs attribute once per call, closure and cargo metadata at most once ---"

_ONCE_DONE=""
# Keyed by probe: docs, cli, mixed.
declare -A _ONCE_N=() _ONCE_OUT=() _ONCE_LOG=()

# _once_run <log> <path>... — affected_crates <path>... with its python3 and
# cargo invocations logged to <log>, one `<tool> <argv>` line each. Prints
# affected_crates' output.
_once_run() {
    local log="$1" shim real
    shift
    real="$(command -v python3)" || return 1
    shim="$(dirname "$log")/bin"
    mkdir -p "$shim"
    printf '#!/usr/bin/env bash\nprintf "python3 %%s\\n" "$*" >>%q\nexec %q "$@"\n' "$log" "$real" >"$shim/python3"
    chmod +x "$shim/python3"
    : >"$log"
    (
        PATH="$shim:$PATH"
        cargo() { printf 'cargo %s\n' "$*" >>"$log"; command cargo "$@"; }
        affected_crates "$@"
    )
}

# _once_probe <dir> <probe> <path>... — record the probe's run.
_once_probe() {
    local log="$1/$2.log" probe="$2"
    shift 2
    _ONCE_N[$probe]="$#"
    _ONCE_OUT[$probe]="$(cd "$REPO_ROOT" && _once_run "$log" "$@")"
    _ONCE_LOG[$probe]="$(cat "$log")"
}

_once_probe_once() {
    [ -n "$_ONCE_DONE" ] && return 0
    local dir
    local -a docs cli corpus
    dir="$(mktemp -d "${TMPDIR:-/tmp}/reify-once.XXXXXX")" || return 1
    # Every docs/*.md whose attribute record names no crate: the docs compiled
    # tests read name their readers (PATH-FACTS below).
    mapfile -t docs < <(git -C "$REPO_ROOT" ls-files -- 'docs/*.md' \
        | python3 -S "$_ATTRIBUTION_CLI" attribute --format tsv \
        | awk -F'\t' '$4 == "-" && $5 == "-" && $6 == "-" { print $7 }')
    mapfile -t cli < <(git -C "$REPO_ROOT" ls-files -- crates/reify-cli)
    mapfile -t corpus < <(git -C "$REPO_ROOT" ls-files -- 'examples/*.ri')
    _once_probe "$dir" docs "${docs[@]}"
    _once_probe "$dir" cli "${cli[@]}"
    _once_probe "$dir" mixed "${corpus[@]}" crates/reify-doc/src/lib.rs
    rm -rf "$dir"
    _ONCE_DONE=1
}

# _once_count <log text> <ERE> — logged invocations matching <ERE>.
_once_count() {
    grep -cE -- "$2" <<<"$1" || true
}

_check_once() {
    # Usage: <probe> <want attribute> <want closure and cargo metadata>
    local log out n
    _once_probe_once || return 1
    log="${_ONCE_LOG[$1]}" out="${_ONCE_OUT[$1]}" n="${_ONCE_N[$1]}"
    echo "$1: $n paths -> affected_crates [${out//$'\n'/ }]"
    echo "invocations (first 160 chars):"
    cut -c1-160 <<<"$log" | sed 's/^/  /'
    [ "$n" -ge 2 ] \
        && [ "$(_once_count "$log" '^python3 .* attribute')" -eq "$2" ] \
        && [ "$(_once_count "$log" '^python3 .* closure')" -eq "$3" ] \
        && [ "$(_once_count "$log" '^cargo metadata')" -eq "$3" ]
}
assert "ONCE: affected_crates over every tracked docs/**/*.md that names no crate runs attribute exactly once, closure and cargo metadata never" \
    _check_once docs 1 0
assert "ONCE: affected_crates over every tracked crates/reify-cli/** runs attribute, closure and cargo metadata exactly once each" \
    _check_once cli 1 1
assert "ONCE: affected_crates over every tracked examples/**/*.ri and a crate source runs attribute, closure and cargo metadata exactly once each" \
    _check_once mixed 1 1

# ---------------------------------------------------------------------------
# GV-PREMISE (task 7427): the two crates the vitest-gate fixtures are built on.
#
# tests/infra/test_verify_scope_gui_vitest.sh's GV-1/GV-2 drive AFFECTED_CLOSURE through
# REIFY_AFFECTED_CRATES_OVERRIDE, because their throwaway fixture repo has no
# cargo workspace. Those hand-written override values are only meaningful while
# they describe reality — so pin the two facts they encode against the REAL
# repo here, where a real `cargo metadata` runs.
#
# The negative holds because the reify-doc -> reify-eval edge is a DEV-dep and
# the compile-closure model is dev-dep non-transitive — the property the task
# 4938 section above already covers. If that model ever changes, GV-1 becomes
# fiction silently; this assertion is what makes it fail loudly instead.
# ---------------------------------------------------------------------------
echo ""
echo "--- GV-PREMISE: the reify-doc / reify-eval closures the vitest-gate fixtures assume ---"

assert "reify-doc closure EXCLUDES reify-gui (GV-1's skip premise)" \
    _check_not_contains reify-gui crates/reify-doc/src/lib.rs

assert "reify-eval closure INCLUDES reify-gui (GV-2's run premise)" \
    _check_contains reify-gui crates/reify-eval/src/lib.rs

# ---------------------------------------------------------------------------
# Task 7096: a per-crate manifest touch pulls in the crate-DAG gate.
#
# Rule and rationale — why a per-crate Cargo.toml edit can restructure the
# crate DAG with no Cargo.lock delta (so C4 never fires), and why the gate's
# host crate is unioned into the closure's result rather than seeded into it:
# docs/prds/verify-scope-contract.md §3, "Per-crate manifest touches also
# contribute the crate-DAG gate".
#
# The non-manifest assertion is the discrimination half: it refuses a
# degenerate "always append the gate crate" implementation, which would
# permanently widen every narrowed verify.
#
# Real-cargo assertions, so they share the placement constraint the Fix #1
# block above documents: they must sit BEFORE the stub sections at the end of
# this file, each of which redefines cargo() for the rest of this shell and
# never unsets it.
# ---------------------------------------------------------------------------
echo ""
echo "--- Task 7096: per-crate manifest touch pulls in the crate-DAG gate ---"

assert "crates/*/Cargo.toml touch pulls in reify-build-utils, so the workspace DAG gate runs at task-verify time" \
    _check_contains reify-build-utils crates/reify-expr/Cargo.toml

assert "gui/src-tauri/Cargo.toml touch pulls in reify-build-utils (the second per-crate manifest location in this workspace)" \
    _check_contains reify-build-utils gui/src-tauri/Cargo.toml

assert "a non-manifest source touch does NOT pull in reify-build-utils — the rule keys on the manifest, not on the crate" \
    _check_not_contains reify-build-utils crates/reify-expr/src/lib.rs

# The crate-DAG gate's host crate: the module's unioned crates for a per-crate
# manifest, read through its public CLI once.
_dag_gate_crate() {
    printf 'crates/x/Cargo.toml\n' | python3 -S "$_ATTRIBUTION_CLI" attribute | cut -f6
}
_DAG_GATE_CRATE="$(_dag_gate_crate)" || _DAG_GATE_CRATE=""

# Unioned into the RESULT, never seeded. Compared as SETS against the public
# seam's own answers rather than a hand-written crate list, so it cannot rot as
# the graph moves. The fixture is reify-cli because it is a leaf (#4): its own
# closure is just itself, so the gate crate's reverse dependents, which seeding
# would drag in, cannot hide inside it.
_reify_cli_closure_plus_gate() {
    { affected_crates crates/reify-cli/src/main.rs
      printf '%s\n' "$_DAG_GATE_CRATE"; } | sort -u
}

_check_manifest_unions_gate_into_result() {
    local manifest unioned
    manifest="$(affected_crates crates/reify-cli/Cargo.toml)"
    unioned="$(_reify_cli_closure_plus_gate)"
    echo "manifest touch:            [$(printf '%s' "$manifest" | tr '\n' ' ')]"
    echo "source touch + gate crate: [$(printf '%s' "$unioned"  | tr '\n' ' ')]"
    [ "$manifest" = "$unioned" ]
}
assert "a manifest touch = its crate's source-touch closure + the DAG-gate crate, as sets (unioned into the result, never seeded)" \
    _check_manifest_unions_gate_into_result

# Premise of the equality above: for this fixture, seeding and unioning differ.
# A source touch of reify-cli AND the gate crate is exactly what a seeding
# implementation would compute for the manifest; were it ever equal to the
# union, a regression to seeding would pass the equality unseen.
_check_seeding_differs_from_union() {
    local seeded unioned
    seeded="$(affected_crates crates/reify-cli/src/main.rs "crates/$_DAG_GATE_CRATE/src/lib.rs")"
    unioned="$(_reify_cli_closure_plus_gate)"
    echo "seeded (source touch of both): [$(printf '%s' "$seeded"  | tr '\n' ' ')]"
    echo "unioned:                       [$(printf '%s' "$unioned" | tr '\n' ' ')]"
    [ "$seeded" != "ALL" ] && [ "$seeded" != "$unioned" ]
}
assert "premise: seeding the DAG-gate crate would yield a different set than unioning it for the reify-cli fixture, so the equality above discriminates" \
    _check_seeding_differs_from_union

_check_manifest_mixed_not_ALL() {
    local out
    out="$(affected_crates docs/x.md crates/reify-expr/Cargo.toml)"
    [ "$out" != "ALL" ]
}
assert "mixed docs + manifest diff is NOT the ALL sentinel (manifest rule composes with the non-crate allowlist)" \
    _check_manifest_mixed_not_ALL

_check_manifest_mixed_contains_gate() {
    local out
    out="$(affected_crates docs/x.md crates/reify-expr/Cargo.toml)" || return 1
    grep -qx reify-build-utils <<< "$out"
}
assert "mixed docs + manifest diff still contains reify-build-utils (the allowlist does not short-circuit the manifest rule)" \
    _check_manifest_mixed_contains_gate

# SPOT drift guard: scripts/reify_path_attribution.py hardcodes the gate's host
# crate name in DAG_GATE_CRATE, and nothing downstream validates it —
# the name is appended OUTSIDE the reverse closure, so cargo never sees it
# until verify.sh expands it into `-p <crate>`. Both assertions below READ the
# constant rather than restating its value, so they pin it in the direction
# that has teeth: a stale constant (gate relocated, crate renamed) reds here
# instead of hard-failing every branch verify that touches a manifest with
# "package ID specification did not match any packages".
assert "the module's DAG_GATE_CRATE names the crate that hosts the DAG gate (crates/<crate>/tests/crate_dag_assertion.rs)" \
    test -f "$REPO_ROOT/crates/$_DAG_GATE_CRATE/tests/crate_dag_assertion.rs"

# Workspace membership is a fact distinct from directory layout: the root
# Cargo.toml lists members explicitly, and a package name need not equal its
# directory name. --no-deps restricts `packages` to the workspace members
# exactly — the set a `-p` selector resolves against. Matched on that package
# list rather than by grepping the raw JSON, because each member's nested
# `dependencies` array carries `name` keys too, so a name still referenced as
# a dependency would pass a plain grep after being dropped from `members`.
# python3 is already a hard dependency of this suite via _reify_compile_closure.
_check_gate_crate_is_workspace_member() {
    echo "DAG_GATE_CRATE=[$_DAG_GATE_CRATE]"
    local meta
    if ! meta="$(cd "$REPO_ROOT" && cargo metadata --format-version 1 --locked --offline --no-deps)" \
        || [ -z "$meta" ]; then
        echo "cargo metadata failed — workspace membership was never checked"
        return 1
    fi
    printf '%s\n' "$meta" \
        | python3 -c 'import json,sys; meta=json.load(sys.stdin); sys.exit(0 if sys.argv[1] in {p["name"] for p in meta["packages"]} else 1)' \
            "$_DAG_GATE_CRATE"
}
assert "the module's DAG_GATE_CRATE is a real workspace member, so the -p selector verify.sh emits for it resolves" \
    _check_gate_crate_is_workspace_member

# Composition with the unresolvable-seed C5 arm (task 6268). A manifest path
# attributes to its crate DIRECTORY's name, and nothing pins that name to a
# workspace package — a typo'd or not-yet-declared crate directory resolves to
# none. That is a failure to attribute, so it must fail wide to exactly ALL:
# never the empty print verify.sh reads as "provably zero crates", and never
# ALL unioned with the DAG-gate crate. Needs the REAL, succeeding cargo
# metadata so the seed reaches the closure and resolves to nothing; a stubbed
# cargo would exercise the cargo-failure C5 arm instead. Captured and dumped
# per the _sentinel_manifest_report convention below.
_UNRESOLVED_MANIFEST_OUT=""
_unresolved_manifest_report() {
    echo "unresolvable crate's manifest: affected_crates -> [$_UNRESOLVED_MANIFEST_OUT]"
}

_check_unresolvable_manifest_is_exactly_ALL() {
    _UNRESOLVED_MANIFEST_OUT="$(affected_crates crates/reify-no-such-crate/Cargo.toml)"
    _unresolved_manifest_report
    [ "$_UNRESOLVED_MANIFEST_OUT" = "ALL" ]
}
assert "C5 integrity: a manifest whose crate resolves to no workspace package -> exactly ALL (never empty, never unioned with the DAG-gate crate)" \
    _check_unresolvable_manifest_is_exactly_ALL

# ---------------------------------------------------------------------------
# SPEC-COUPLED (task 6909): the language spec and its tombstones are inputs of
# compiled tests, so they seed a crate although both are inert prose.
#
# Both seed reify-spec-conformance, whose anchor index, coverage and corpus
# tests read them. The spec also unions into the closure's result the two
# crates whose own tests read it: tree-sitter-reify's
# spec_purpose_example_grammar include_str!s it, and reify-syntax's
# keyword_words_match_spec_section_2_10 reads its §2.10. Unioned, not seeded:
# tree-sitter-reify is a C4 global and reify-syntax sits under most of the
# workspace, so seeding either drags in its whole reverse closure. Rule:
# docs/prds/verify-scope-contract.md §3, "Spec-coupled paths".
#
# Compared as sets against affected_crates_closure's own answer for the seed,
# so the expectation follows the graph. Real cargo, so the block sits before
# the stub sections at the end of this file, and after CORPUS-READERS-DECLARED, whose
# _derived_reader_crates SPEC-READERS-DRIFT reuses.
# ---------------------------------------------------------------------------
echo ""
echo "--- SPEC-COUPLED (task 6909): the spec and its tombstones seed the conformance crate ---"

_SPEC_SEED="reify-spec-conformance"
_SPEC_UNIONED=(tree-sitter-reify reify-syntax)

# _check_spec_path_is_seed_closure_plus <path> [unioned crate]... —
# affected_crates <path> is the seed's closure plus the named crates.
_check_spec_path_is_seed_closure_plus() {
    local path="$1" got want
    shift
    got="$(affected_crates "$path")"
    want="$({ affected_crates_closure "$_SPEC_SEED"; [ "$#" -eq 0 ] || printf '%s\n' "$@"; } | sort -u)"
    echo "$path: got=[${got//$'\n'/ }] want=[${want//$'\n'/ }]"
    [ -n "$got" ] && [ "$got" != ALL ] && [ "$got" = "$want" ]
}
assert "docs/reify-language-spec.md -> reify-spec-conformance's closure plus tree-sitter-reify and reify-syntax (seeds outrank inert)" \
    _check_spec_path_is_seed_closure_plus docs/reify-language-spec.md "${_SPEC_UNIONED[@]}"
assert "docs/reify-language-spec.tombstones -> reify-spec-conformance's closure alone" \
    _check_spec_path_is_seed_closure_plus docs/reify-language-spec.tombstones

# Premise of the two equalities: the seed's closure is real, holds reify-audit
# (PSPEC's host) and lacks both unioned crates, so the spec's union is visible.
_check_spec_seed_closure_premise() {
    local closure c
    closure="$(affected_crates_closure "$_SPEC_SEED")"
    echo "closure of $_SPEC_SEED: [${closure//$'\n'/ }]"
    [ -n "$closure" ] && [ "$closure" != ALL ] && grep -qx reify-audit <<<"$closure" || return 1
    for c in "${_SPEC_UNIONED[@]}"; do
        ! grep -qx "$c" <<<"$closure" || { echo "$c is already in the closure"; return 1; }
    done
}
assert "premise: reify-spec-conformance's closure holds reify-audit and neither unioned crate, so the union discriminates" \
    _check_spec_seed_closure_premise

# SPEC-READERS-DRIFT: every workspace member whose Rust sources name the spec
# (or its tombstones) on a non-comment line is in that path's affected set.
# Derived ⊆ affected, as CORPUS-READERS-DECLARED: over-derivation (an assertion message
# naming the spec) only forces a declaration, while an undeclared reader would
# have its tests narrowed away by an edit to the very file it reads.
_check_spec_readers_within_affected() {
    # Usage: <path> <reader ERE>
    local derived affected c missing=""
    derived="$(_derived_reader_crates "$2")"
    affected="$(affected_crates "$1")"
    echo "$1: derived readers=[${derived//$'\n'/ }] affected=[${affected//$'\n'/ }]"
    [ -n "$derived" ] || { echo "derivation produced NOTHING — cargo metadata, the grep or the projection broke"; return 1; }
    [ "$affected" != ALL ] || { echo "affected_crates failed wide"; return 1; }
    while IFS= read -r c; do
        [ -n "$c" ] || continue
        grep -qx "$c" <<<"$affected" || missing+=" $c"
    done <<<"$derived"
    [ -z "$missing" ] || { echo "UNDECLARED readers:$missing"; return 1; }
}
assert "SPEC-READERS-DRIFT: every member reading docs/reify-language-spec.md is in its affected set" \
    _check_spec_readers_within_affected docs/reify-language-spec.md 'reify-language-spec\.md'
assert "SPEC-READERS-DRIFT: every member reading docs/reify-language-spec.tombstones is in its affected set" \
    _check_spec_readers_within_affected docs/reify-language-spec.tombstones 'reify-language-spec\.tombstones'

_check_prose_doc_prints_nothing() {
    local out
    out="$(affected_crates "$1")"
    echo "$1: [${out//$'\n'/ }]"
    [ -z "$out" ]
}
assert "a prose doc elsewhere under docs/ (docs/notes/x.md) still prints nothing: the coupling is two paths, not docs/" \
    _check_prose_doc_prints_nothing docs/notes/x.md

# ---------------------------------------------------------------------------
# #7766 (folded into task 9319): a source file under a crate directory that
# names no workspace package is exactly ALL, through the closure's
# unresolvable-seed C5 arm (task 6268).
#
# Real-world shapes: a file added under a typo'd or not-yet-declared crate
# directory; a crate directory whose package name differs from its directory
# name; a branch deleting a crate directory whose `members` entry was removed
# on main earlier, so C4 never fires.
#
# Real cargo, so the seed reaches the closure and resolves to nothing. The
# stderr check rules out the cargo-failure arm, and the diagnostic is pinned
# because affected_crates' second empty-closure enforcement would print ALL
# even with the closure's own rule gone. reify-doc is the positive control:
# without it, the ALL assertion could go green by breaking attribution
# wholesale, since every path would then fail wide.
# ---------------------------------------------------------------------------
echo ""
echo "--- #7766: a source file under an unresolvable crate directory is exactly ALL ---"

_GHOST_DONE=""
_GHOST_OUT=""
_GHOST_ERR=""
_GHOST_CONTROL_OUT=""
_GHOST_CONTROL_ERR=""

_ghost_probe_once() {
    [ -n "$_GHOST_DONE" ] && return 0
    local errf
    errf="$(mktemp "${TMPDIR:-/tmp}/reify-ghost-err.XXXXXX")" || return 1
    _GHOST_OUT="$(affected_crates crates/reify-ghost/src/lib.rs 2>"$errf")"
    _GHOST_ERR="$(cat "$errf")"
    _GHOST_CONTROL_OUT="$(affected_crates crates/reify-doc/src/lib.rs 2>"$errf")"
    _GHOST_CONTROL_ERR="$(cat "$errf")"
    rm -f "$errf"
    _GHOST_DONE=1
}

# Emitted per checker, per the _cold_cache_report convention.
_ghost_report() {
    echo "crates/reify-ghost/src/lib.rs -> [${_GHOST_OUT//$'\n'/ }] stderr=[$_GHOST_ERR]"
    echo "crates/reify-doc/src/lib.rs   -> [${_GHOST_CONTROL_OUT//$'\n'/ }] stderr=[$_GHOST_CONTROL_ERR]"
}

_check_ghost_is_exactly_ALL() {
    _ghost_probe_once || return 1
    _ghost_report
    [ "$_GHOST_OUT" = "ALL" ]
}
assert "#7766: a source file under an unresolvable crate directory -> exactly ALL" \
    _check_ghost_is_exactly_ALL

_check_ghost_names_unresolvable_seed() {
    _ghost_probe_once || return 1
    _ghost_report
    [[ "$_GHOST_ERR" == *"affected-crates-lib.sh: seed crate(s) resolved to no workspace package — falling back to ALL"* ]] \
        && [[ "$_GHOST_ERR" != *"cargo metadata --locked --offline failed"* ]]
}
assert "#7766: its stderr names the unresolvable seed, not a cargo failure" \
    _check_ghost_names_unresolvable_seed

_check_ghost_control_narrows() {
    _ghost_probe_once || return 1
    _ghost_report
    [ -n "$_GHOST_CONTROL_OUT" ] && [ "$_GHOST_CONTROL_OUT" != "ALL" ] \
        && grep -qx reify-doc <<<"$_GHOST_CONTROL_OUT" \
        && [[ "$_GHOST_CONTROL_ERR" != *"seed crate(s) resolved to no workspace package"* ]]
}
assert "#7766 positive control: crates/reify-doc/src/lib.rs narrows to a closure containing reify-doc, with no unresolvable-seed diagnostic" \
    _check_ghost_control_narrows

# ---------------------------------------------------------------------------
# Amendment (code-review follow-up, task 6277): --locked non-mutation check.
#
# --locked's whole purpose is refusing to rewrite Cargo.lock rather than
# silently updating it (scripts/affected-crates-lib.sh affected_crates_closure).
# Must run against the REAL cargo, so it is placed here — before the
# cargo-failure stub section below redefines cargo() for the rest of this
# shell (see that section's own placement comment). This only holds while
# the repo's Cargo.lock is valid/in-sync, which every closure assertion
# above already depends on (each needs a real `cargo metadata` to succeed).
# ---------------------------------------------------------------------------
echo ""
echo "--- Amendment (task 6277): affected_crates does not mutate Cargo.lock ---"

_check_cargo_lock_unchanged() {
    local before after
    [ -f "$REPO_ROOT/Cargo.lock" ] || return 1
    before="$(cat "$REPO_ROOT/Cargo.lock")"
    affected_crates crates/reify-core/src/lib.rs >/dev/null
    after="$(cat "$REPO_ROOT/Cargo.lock")"
    [ "$before" = "$after" ]
}
assert "affected_crates leaves Cargo.lock byte-for-byte unchanged" _check_cargo_lock_unchanged

# ---------------------------------------------------------------------------
# Amendment (task 6292): cold-registry-cache containment.
#
# --offline, alongside task 6277's --locked, makes affected_crates_closure's
# `cargo metadata` hermetic: --locked only refuses to REWRITE Cargo.lock, it
# does not forbid network I/O. With --offline, a cold registry cache must
# fail FAST into the pre-existing C5 fail-wide ALL path
# (docs/prds/verify-scope-contract.md §3 C5) instead of stalling on an
# unbounded index/manifest fetch — which matters because this call now runs
# on the pre-commit-hook tier and under verify.sh --print-plan.
#
# Mechanism: redirect CARGO_HOME to an empty temp dir, which is a genuinely
# cold registry. Deliberately does NOT set CARGO_NET_OFFLINE (or any offline
# cargo config, or pass --offline from here): that would force the behaviour
# under test from OUTSIDE the code and pass identically with or without the
# flag in affected_crates_closure's argv — a tautological green. RUSTUP_HOME is
# left untouched (it is independent of CARGO_HOME), so toolchain resolution
# still works and cargo fails for the intended offline-resolution reason.
#
# WHAT PROVES WHAT (corrected in review). The ALL and stderr-diagnostic
# assertions below are the discriminators, and they are binary and
# timing-independent: with --offline a cold registry cannot resolve, so the
# closure fails wide to the ALL sentinel; without it, cargo fetches the index
# and returns the real narrowed closure instead.
#
# The elapsed bound is a SECONDARY guard on the stall hazard that motivated
# the flag — NOT the no-network proof it was originally documented as.
# Measured on this host, two runs each: 0.15-0.35s with --offline, versus
# 12.3-12.7s for the same cold probe with --offline stripped from
# affected_crates_closure's argv and the network reachable. The original 20s
# bound sat above BOTH and so passed identically either way, i.e. it asserted
# nothing. 5s sits between them — ~14x over the slowest measured offline run,
# ~2.4x under the fastest measured networked one — so it now fails on a
# revert as well, and still catches an offline path that regresses into
# something slow enough to stall a pre-commit hook. Re-measure both endpoints
# before retuning it.
#
# `timeout` wraps the WHOLE affected_crates call, not just cargo: wrapping
# only cargo would let affected_crates_closure's `|| { echo ALL; return 0; }`
# swallow the kill and FALSE-GREEN this assertion. Wrapping the whole call
# makes a timeout yield rc=124 with empty output, which fails it instead.
#
# Real-cargo assertion, so it shares _check_cargo_lock_unchanged's placement
# constraint above: it must sit BEFORE the stub sections below, each of
# which redefines cargo() for the rest of this shell.
# ---------------------------------------------------------------------------
echo ""
echo "--- Amendment (task 6292): cold registry cache fails fast into ALL ---"

# Probe result memoized in parent-shell globals: assert() invokes checkers
# directly in this shell (no subshell), so one probe feeds all four checks
# below rather than paying for four cold-cache runs.
_COLD_CACHE_RC=""
_COLD_CACHE_OUT=""
_COLD_CACHE_ERR=""
_COLD_CACHE_ELAPSED_MS=""

# Bound in milliseconds; see the "WHAT PROVES WHAT" note above for the two
# measured endpoints this sits between, and re-measure before changing it.
_COLD_CACHE_MAX_MS=5000

_cold_cache_probe_once() {
    [ -n "$_COLD_CACHE_RC" ] && return 0
    local cold errfile t0 t1
    cold="$(mktemp -d "${TMPDIR:-/tmp}/reify-cold-cargo-home.XXXXXX")" || return 1
    errfile="$(mktemp "${TMPDIR:-/tmp}/reify-cold-cargo-err.XXXXXX")" || { rm -rf "$cold"; return 1; }
    # Millisecond clock (date +%s%N, as tests/infra/test_cpu_admit.sh and
    # test_lane_x_flock.sh already use): integer `date +%s` cannot express a
    # bound anywhere near the sub-second offline path this is measuring.
    t0="$(date +%s%N)"
    _COLD_CACHE_OUT="$(CARGO_HOME="$cold" timeout 60 bash -c '
        cd "$1" || exit 1
        # shellcheck source=scripts/affected-crates-lib.sh
        source "$1/scripts/affected-crates-lib.sh" || exit 1
        affected_crates crates/reify-core/src/lib.rs
    ' _ "$REPO_ROOT" 2>"$errfile")" && _COLD_CACHE_RC=0 || _COLD_CACHE_RC=$?
    t1="$(date +%s%N)"
    _COLD_CACHE_ELAPSED_MS=$(( (t1 - t0) / 1000000 ))
    _COLD_CACHE_ERR="$(cat "$errfile" 2>/dev/null)"
    rm -rf "$cold" "$errfile"
    return 0
}

# Emitted by EVERY checker rather than once inside the memoized probe:
# assert() discards a passing checker's output, so evidence printed by the
# probe alone would be dropped whenever the first checker to trigger it
# happens to pass. Dumped only on FAIL; an all-green run stays silent.
_cold_cache_report() {
    echo "cold-cache probe: rc=$_COLD_CACHE_RC elapsed=${_COLD_CACHE_ELAPSED_MS}ms out=[$_COLD_CACHE_OUT]"
    echo "cold-cache probe stderr: $_COLD_CACHE_ERR"
}

_check_cold_cache_rc_zero() {
    _cold_cache_probe_once || return 1
    _cold_cache_report
    [ "$_COLD_CACHE_RC" = "0" ]
}
assert "cold CARGO_HOME: affected_crates still returns 0 (rc=124 would mean it hung)" \
    _check_cold_cache_rc_zero

_check_cold_cache_is_ALL() {
    _cold_cache_probe_once || return 1
    _cold_cache_report
    [ "$_COLD_CACHE_OUT" = "ALL" ]
}
assert "cold CARGO_HOME: closure fails wide to ALL (C5)" _check_cold_cache_is_ALL

_check_cold_cache_fast() {
    _cold_cache_probe_once || return 1
    _cold_cache_report
    [ -n "$_COLD_CACHE_ELAPSED_MS" ] && [ "$_COLD_CACHE_ELAPSED_MS" -lt "$_COLD_CACHE_MAX_MS" ]
}
assert "cold CARGO_HOME: fails fast (<${_COLD_CACHE_MAX_MS}ms) — bounds the hook-tier stall hazard" \
    _check_cold_cache_fast

# Pins only the stable `falling back to ALL` substring, NOT the parenthetical
# cause wording, which affected_crates_closure's diagnostic rewrites alongside
# the flag. This proves the C5 fallback path is what fired.
_check_cold_cache_diagnostic() {
    _cold_cache_probe_once || return 1
    _cold_cache_report
    case "$_COLD_CACHE_ERR" in
        *"falling back to ALL"*) return 0 ;;
        *) return 1 ;;
    esac
}
assert "cold CARGO_HOME: emits the C5 fallback diagnostic on stderr" \
    _check_cold_cache_diagnostic

# ---------------------------------------------------------------------------
# Cold-registry pin (task 9993): the suite's own cargo fetch makes its real-cargo
# reads independent of the registry cache. Real cargo, so like the block above
# it precedes every cargo()-stub section. The home holds ~1.3GB once fetched.
# ---------------------------------------------------------------------------
echo ""
echo "--- Cold-registry pin (task 9993): an empty CARGO_HOME, once the suite's fetch has run, gives the warm answers ---"

_ACL_PIN_HOME="$(mktemp -d "${TMPDIR:-/tmp}/reify-acl-pin-cargo-home.XXXXXX")"
trap 'rm -rf "$_ACL_PIN_HOME"' EXIT

_acl_pin_closure() { ( cd "$REPO_ROOT" && affected_crates crates/reify-core/src/lib.rs 2>/dev/null ); }

_ACL_WARM_CLOSURE="$(_acl_pin_closure)" || true
_ACL_WARM_MEMBERS="$(_workspace_member_dirs)" || true
_ACL_COLD_CLOSURE=""
_ACL_COLD_MEMBERS=""

_acl_pin_report() {
    echo "warm closure: [$_ACL_WARM_CLOSURE]"
    echo "cold closure: [$_ACL_COLD_CLOSURE]"
    echo "warm members: [$_ACL_WARM_MEMBERS]"
    echo "cold members: [$_ACL_COLD_MEMBERS]"
}

_check_acl_warm_closure_narrows() {
    _acl_pin_report
    [ -n "$_ACL_WARM_CLOSURE" ] && [ "$_ACL_WARM_CLOSURE" != "ALL" ]
}
assert "warm: reify-core's closure is a real narrowing, neither empty nor ALL" \
    _check_acl_warm_closure_narrows

_check_acl_warm_members_listed() {
    _acl_pin_report
    [ -n "$_ACL_WARM_MEMBERS" ]
}
assert "warm: _workspace_member_dirs lists the workspace members" \
    _check_acl_warm_members_listed

_ACL_COLD_CLOSURE="$(CARGO_HOME="$_ACL_PIN_HOME" _acl_pin_closure)" || true
_check_acl_unfetched_home_is_ALL() {
    _acl_pin_report
    [ "$_ACL_COLD_CLOSURE" = "ALL" ]
}
assert "before the fetch, the empty CARGO_HOME can only fail wide to ALL (negative control)" \
    _check_acl_unfetched_home_is_ALL

CARGO_HOME="$_ACL_PIN_HOME" assert_infra_input "the suite's cargo fetch fills an empty CARGO_HOME" \
    "$CARGO_INPUTS_UNAVAILABLE_RC" _acl_fetch_cargo_inputs

_ACL_COLD_CLOSURE="$(CARGO_HOME="$_ACL_PIN_HOME" _acl_pin_closure)" || true
_ACL_COLD_MEMBERS="$(CARGO_HOME="$_ACL_PIN_HOME" _workspace_member_dirs)" || true

_check_acl_fetched_closure_is_warm() {
    _acl_pin_report
    [ "$_ACL_COLD_CLOSURE" = "$_ACL_WARM_CLOSURE" ]
}
assert "the fetched empty CARGO_HOME gives reify-core's warm closure" \
    _check_acl_fetched_closure_is_warm

_check_acl_fetched_members_are_warm() {
    _acl_pin_report
    [ "$_ACL_COLD_MEMBERS" = "$_ACL_WARM_MEMBERS" ]
}
assert "the fetched empty CARGO_HOME gives _workspace_member_dirs' warm list" \
    _check_acl_fetched_members_are_warm

rm -rf "$_ACL_PIN_HOME"

# ---------------------------------------------------------------------------
# PATH-FACTS (task 8662): the attribution module's public CLI contract.
#
# `reify_path_attribution.py attribute` reads paths on stdin and writes one
# record per input line, in input order, an empty line included:
#   <is_global>\t<inert>\t<tree>\t<seed_crates>\t<seed_classes>\t<unioned_crates>\t<path>
# Booleans are 0/1; the sets are comma-joined and sorted, `-` when empty;
# the path is last. The facts are independent: precedence between them is each
# consumer's (affected_crates' lives in affected-crates-lib.sh), so a
# crate-owned *.md reports BOTH its seed and inert=1.
#
# Needs no cargo. Runs under `python3 -S`, the shape of the gate's
# interpreter. One CLI run per format feeds every checker below.
# ---------------------------------------------------------------------------
echo ""
echo "--- PATH-FACTS: reify_path_attribution.py attribute prints independent per-path facts ---"

# Expected TSV records, hand-derived from the contract. The empty path sits
# mid-list so the in-order check proves an empty line keeps its slot.
_PATH_FACTS_EXPECTED=(
    $'0\t1\tcrates\t-\t-\t-\tcrates/README.md'
    $'0\t1\tcrates\treify-mcp\t-\t-\tcrates/reify-mcp/src/tools/chunks/syntax.md'
    $'0\t0\tgui_tauri\treify-gui\t-\t-\tgui/src-tauri/src/main.rs'
    $'0\t0\tgui_src\t-\t-\t-\tgui/src/App.tsx'
    $'0\t1\tgui_other\t-\t-\t-\tgui/README.md'
    $'0\t0\tgui_other\t-\t-\t-\tgui/package.json'
    $'0\t0\ttests_infra\t-\t-\t-\ttests/infra/x.sh'
    $'0\t0\texamples\t-\t-\t-\texamples/foo.gcode'
    $'0\t0\texamples\t-\tcorpus_reader\t-\texamples/bracket.ri'
    $'0\t1\tother\t-\t-\t-\tdocs/x.md'
    $'0\t1\tother\treify-spec-conformance\t-\treify-syntax,tree-sitter-reify\tdocs/reify-language-spec.md'
    $'0\t1\tother\treify-spec-conformance\t-\t-\tdocs/reify-language-spec.tombstones'
    $'0\t1\tother\t-\t-\treify-cli\tdocs/prds/v0_6/units-length-gate-completion.md'
    $'0\t0\tother\t-\t-\t-\t'
    $'1\t0\tother\t-\t-\t-\tCargo.lock'
    $'0\t0\tcrates\treify-expr\t-\treify-build-utils\tcrates/reify-expr/Cargo.toml'
    $'0\t0\tother\t-\t-\t-\tscripts/verify.sh'
)
# The record the JSON check below requires to carry a seed class.
_PATH_FACTS_SEEDED_PROBE="examples/bracket.ri"

_PATH_FACTS_DONE=""
_PATH_FACTS_PROBES=()
_PATH_FACTS_TSV_RC=""
_PATH_FACTS_JSON_RC=""
_PATH_FACTS_ERR=""
_PATH_FACTS_ELAPSED_MS=""
_PATH_FACTS_TSV=()
_PATH_FACTS_JSON_TEXT=""

_path_facts_probe_once() {
    [ -n "$_PATH_FACTS_DONE" ] && return 0
    local dir rec t0 t1
    dir="$(mktemp -d "${TMPDIR:-/tmp}/reify-path-facts.XXXXXX")" || return 1
    for rec in "${_PATH_FACTS_EXPECTED[@]}"; do
        _PATH_FACTS_PROBES+=("${rec##*$'\t'}")
    done
    printf '%s\n' "${_PATH_FACTS_PROBES[@]}" >"$dir/in"

    # Elapsed is reported for legibility only; it is never asserted.
    t0="$(date +%s%N)"
    python3 -S "$_ATTRIBUTION_CLI" attribute --format tsv <"$dir/in" >"$dir/tsv" 2>"$dir/err" \
        && _PATH_FACTS_TSV_RC=0 || _PATH_FACTS_TSV_RC=$?
    t1="$(date +%s%N)"
    _PATH_FACTS_ELAPSED_MS=$(( (t1 - t0) / 1000000 ))
    python3 -S "$_ATTRIBUTION_CLI" attribute --format json <"$dir/in" >"$dir/json" 2>>"$dir/err" \
        && _PATH_FACTS_JSON_RC=0 || _PATH_FACTS_JSON_RC=$?
    mapfile -t _PATH_FACTS_TSV <"$dir/tsv"
    _PATH_FACTS_JSON_TEXT="$(cat "$dir/json")"
    _PATH_FACTS_ERR="$(tail -n 5 "$dir/err")"
    rm -rf "$dir"
    _PATH_FACTS_DONE=1
    return 0
}

_path_facts_report() {
    echo "attribute: probes=${#_PATH_FACTS_PROBES[@]} tsv records=${#_PATH_FACTS_TSV[@]} tsv rc=$_PATH_FACTS_TSV_RC json rc=$_PATH_FACTS_JSON_RC elapsed=${_PATH_FACTS_ELAPSED_MS}ms (one process, not asserted)"
    echo "stderr (tail): $_PATH_FACTS_ERR"
    echo "tsv records:"
    printf '  [%s]\n' "${_PATH_FACTS_TSV[@]+"${_PATH_FACTS_TSV[@]}"}"
}

# _path_facts_record <path> — the TSV record whose path column is <path>.
_path_facts_record() {
    local rec
    for rec in "${_PATH_FACTS_TSV[@]+"${_PATH_FACTS_TSV[@]}"}"; do
        if [ "${rec##*$'\t'}" = "$1" ]; then
            printf '%s\n' "$rec"
            return 0
        fi
    done
    return 1
}

_check_path_facts_one_record_per_line_in_order() {
    _path_facts_probe_once || return 1
    _path_facts_report
    [ "$_PATH_FACTS_TSV_RC" = "0" ] || return 1
    [ "${#_PATH_FACTS_TSV[@]}" -eq "${#_PATH_FACTS_PROBES[@]}" ] || return 1
    local i tabs
    for i in "${!_PATH_FACTS_PROBES[@]}"; do
        tabs="${_PATH_FACTS_TSV[$i]//[!$'\t']/}"
        [ "${#tabs}" -eq 6 ] || { echo "record $i has ${#tabs} tabs, want 6"; return 1; }
        [ "${_PATH_FACTS_TSV[$i]##*$'\t'}" = "${_PATH_FACTS_PROBES[$i]}" ] \
            || { echo "record $i is for [${_PATH_FACTS_TSV[$i]##*$'\t'}], input line $i is [${_PATH_FACTS_PROBES[$i]}]"; return 1; }
    done
}
assert "attribute: N input lines (one empty) -> exactly N seven-column records, in input order, from one process" \
    _check_path_facts_one_record_per_line_in_order

# _check_path_facts_record_is <expected record> — the record for the expected
# record's path equals it exactly.
_check_path_facts_record_is() {
    local want="$1" got
    _path_facts_probe_once || return 1
    _path_facts_report
    got="$(_path_facts_record "${want##*$'\t'}")" || { echo "no record for [${want##*$'\t'}]"; return 1; }
    echo "want: [$want]"
    echo "got:  [$got]"
    [ "$got" = "$want" ]
}
for _pf_rec in "${_PATH_FACTS_EXPECTED[@]}"; do
    assert "attribute facts: [${_pf_rec//$'\t'/ | }]" _check_path_facts_record_is "$_pf_rec"
done
unset _pf_rec

# --format json: one object per input line with the same facts as the TSV
# record on that line (JSON booleans, sorted lists, the tree's value).
_check_path_facts_json_agrees_with_tsv() {
    _path_facts_probe_once || return 1
    _path_facts_report
    [ "$_PATH_FACTS_JSON_RC" = "0" ] || return 1
    python3 -S -c '
import json, sys
json_text, probe, tsv_lines = sys.argv[1], sys.argv[2], sys.argv[3:]
json_lines = json_text.split("\n") if json_text else []
print(f"json lines={len(json_lines)} tsv lines={len(tsv_lines)}")
if len(json_lines) != len(tsv_lines):
    sys.exit(1)
sets = ("seed_crates", "seed_classes", "unioned_crates")
keys = {"path", "is_global", "inert", "tree", *sets}
seen_probe = False
for j, t in zip(json_lines, tsv_lines):
    o = json.loads(j)
    if set(o) != keys:
        sys.exit(f"keys {sorted(o)} != {sorted(keys)}")
    if not (isinstance(o["is_global"], bool) and isinstance(o["inert"], bool)):
        sys.exit(f"non-boolean flag in {j}")
    for k in sets:
        if o[k] != sorted(o[k]):
            sys.exit(f"{k} not a sorted list in {j}")
    as_tsv = "\t".join([
        str(int(o["is_global"])), str(int(o["inert"])), o["tree"],
        *(",".join(o[k]) or "-" for k in sets), o["path"],
    ])
    if as_tsv != t:
        sys.exit(f"json {j!r} disagrees with tsv {t!r}")
    seen_probe |= o["path"] == probe and len(o["seed_classes"]) > 0
if not seen_probe:
    sys.exit(f"no seeded json record for {probe}")
' "$_PATH_FACTS_JSON_TEXT" "$_PATH_FACTS_SEEDED_PROBE" "${_PATH_FACTS_TSV[@]+"${_PATH_FACTS_TSV[@]}"}"
}
assert "attribute --format json: one object per line, each agreeing with its TSV record (examples/bracket.ri included)" \
    _check_path_facts_json_agrees_with_tsv

_check_path_facts_cli_rejects() {
    local rc
    python3 -S "$_ATTRIBUTION_CLI" "$@" </dev/null && rc=0 || rc=$?
    echo "argv [$*] -> rc=$rc"
    [ "$rc" -ne 0 ]
}
assert "the CLI rejects an unknown verb (non-zero exit)" \
    _check_path_facts_cli_rejects no-such-verb
assert "attribute rejects --format xml (non-zero exit)" \
    _check_path_facts_cli_rejects attribute --format xml

# ---------------------------------------------------------------------------
# CLOSURE (task 8662): `reify_path_attribution.py closure SEED...` is the one
# compile closure; occt-scope-lib.sh's _reify_compile_closure is its entry
# point for occt_touching_set and affected_crates_closure.
#
# Hermetic: synthetic `cargo metadata` JSON, no cargo. Workspace members A-I
# and one NON-member X:
#   B dev->A   C dev->B   D normal->B   E build->A   F normal->A   G dev->F
#   H declares corpus_reader   I normal->H
#   X normal->A   (in packages and resolve.nodes, absent from workspace_members)
# A member is affected by seed A iff its own normal/build closure, or that of
# one of its DIRECT dev-deps, reaches A. So the closure of A is exactly
# A B E F G: C is out (a dev-dep of a dev-dep does not propagate), D is out
# (B's dev edge is not compiled when testing D), X is out (not a member).
# ---------------------------------------------------------------------------
echo ""
echo "--- CLOSURE: reify_path_attribution.py closure (normal/build vs dev edges) ---"

_CLOSURE_EXPECTED=$'A\nB\nE\nF\nG'
_CLOSURE_META=""
_closure_meta_once() {
    [ -n "$_CLOSURE_META" ] && return 0
    _CLOSURE_META="$(_synthetic_cargo_meta A B:A:dev C:B:dev D:B:normal E:A:build \
        F:A:normal G:F:dev H@corpus_reader I:H:normal -- X:A:normal)"
}

# _closure_cli_run <stdin text> <arg>... — sets _CLOSURE_RUN_{RC,OUT,ERR}.
_CLOSURE_RUN_RC=""
_CLOSURE_RUN_OUT=""
_CLOSURE_RUN_ERR=""
_closure_cli_run() {
    local input="$1" errf
    shift
    errf="$(mktemp "${TMPDIR:-/tmp}/reify-closure-err.XXXXXX")" || return 1
    _CLOSURE_RUN_OUT="$(python3 -S "$_ATTRIBUTION_CLI" closure "$@" <<<"$input" 2>"$errf")" \
        && _CLOSURE_RUN_RC=0 || _CLOSURE_RUN_RC=$?
    _CLOSURE_RUN_ERR="$(tail -n 3 "$errf")"
    rm -f "$errf"
    echo "closure $* -> rc=$_CLOSURE_RUN_RC out=[${_CLOSURE_RUN_OUT//$'\n'/ }] stderr(tail)=[$_CLOSURE_RUN_ERR]"
}

_check_closure_of_seed_is_exact() {
    _closure_meta_once || return 1
    _closure_cli_run "$_CLOSURE_META" A || return 1
    [ "$_CLOSURE_RUN_RC" = "0" ] && [ "$_CLOSURE_RUN_OUT" = "$_CLOSURE_EXPECTED" ]
}
assert "closure A over the synthetic workspace prints exactly A B E F G, sorted, one per line, exit 0" \
    _check_closure_of_seed_is_exact

# _check_closure_of_seed_excludes <member> — the seed's closure is non-empty
# and does not contain <member>.
_check_closure_of_seed_excludes() {
    _closure_meta_once || return 1
    _closure_cli_run "$_CLOSURE_META" A || return 1
    [ "$_CLOSURE_RUN_RC" = "0" ] && [ -n "$_CLOSURE_RUN_OUT" ] && ! grep -qx "$1" <<<"$_CLOSURE_RUN_OUT"
}
assert "closure A excludes C: a dev-dep of a dev-dep does not propagate" \
    _check_closure_of_seed_excludes C
assert "closure A excludes D: B's dev edge is not compiled when testing D" \
    _check_closure_of_seed_excludes D
assert "closure A excludes X: a non-member package is never reported" \
    _check_closure_of_seed_excludes X

_check_closure_of_unknown_seed_is_empty() {
    _closure_meta_once || return 1
    _closure_cli_run "$_CLOSURE_META" nope || return 1
    [ "$_CLOSURE_RUN_RC" = "0" ] && [ -z "$_CLOSURE_RUN_OUT" ]
}
assert "closure of a seed naming no package prints nothing and exits 0 (affected_crates_closure owns the C5 rule for that case)" \
    _check_closure_of_unknown_seed_is_empty

_check_closure_of_a_class_joins_its_members_to_the_seeds() {
    _closure_meta_once || return 1
    _closure_cli_run "$_CLOSURE_META" --class corpus_reader A || return 1
    [ "$_CLOSURE_RUN_RC" = "0" ] && [ "$_CLOSURE_RUN_OUT" = "$_CLOSURE_EXPECTED"$'\nH\nI' ]
}
assert "closure --class corpus_reader A prints the closure of A and of the declaring H: A B E F G H I" \
    _check_closure_of_a_class_joins_its_members_to_the_seeds

_check_closure_of_a_class_nobody_declares() {
    _closure_meta_once || return 1
    _closure_cli_run "$_CLOSURE_META" --class release_sensitive A || return 1
    [ "$_CLOSURE_RUN_RC" -ne 0 ] && [ -z "$_CLOSURE_RUN_OUT" ] \
        && [[ "$_CLOSURE_RUN_ERR" == *release_sensitive* ]] && [[ "$_CLOSURE_RUN_ERR" != *usage:* ]]
}
assert "closure --class with a class no crate declares prints nothing and exits non-zero naming it" \
    _check_closure_of_a_class_nobody_declares

assert "closure rejects an unknown --class (non-zero exit)" \
    _check_path_facts_cli_rejects closure --class no_such_class A

# Non-zero because the METADATA is bad, not because argv was refused: an
# argparse refusal prints `usage:`.
_check_closure_rejects_metadata() {
    _closure_cli_run "$1" A || return 1
    [ "$_CLOSURE_RUN_RC" -ne 0 ] && [[ "$_CLOSURE_RUN_ERR" != *usage:* ]]
}
assert "closure exits non-zero on unparseable metadata ({)" \
    _check_closure_rejects_metadata '{'
assert "closure exits non-zero on metadata missing its keys ({})" \
    _check_closure_rejects_metadata '{}'

# The lib's public closure entry over the same workspace, served by
# _with_stub_metadata. Sets _CLOSURE_ENTRY_{RC,OUT,ERR}.
_CLOSURE_ENTRY_RC=""
_CLOSURE_ENTRY_OUT=""
_CLOSURE_ENTRY_ERR=""
_closure_entry_run() {
    _closure_meta_once || return 1
    _with_stub_metadata "$_CLOSURE_META" _CLOSURE_ENTRY_OUT _CLOSURE_ENTRY_ERR \
        affected_crates_closure "$@" && _CLOSURE_ENTRY_RC=0 || _CLOSURE_ENTRY_RC=$?
    echo "affected_crates_closure $* -> rc=$_CLOSURE_ENTRY_RC out=[${_CLOSURE_ENTRY_OUT//$'\n'/ }] stderr=[$_CLOSURE_ENTRY_ERR]"
}

_check_closure_entry_of_seed_is_exact() {
    _closure_entry_run A || return 1
    [ "$_CLOSURE_ENTRY_RC" = "0" ] && [ "$_CLOSURE_ENTRY_OUT" = "$_CLOSURE_EXPECTED" ]
}
assert "affected_crates_closure A over the synthetic workspace prints exactly A B E F G, exit 0" \
    _check_closure_entry_of_seed_is_exact

_check_closure_entry_of_unknown_seed_is_ALL() {
    _closure_entry_run nope || return 1
    [ "$_CLOSURE_ENTRY_RC" = "0" ] && [ "$_CLOSURE_ENTRY_OUT" = "ALL" ]
}
assert "affected_crates_closure of a seed naming no package prints exactly ALL (C5), exit 0" \
    _check_closure_entry_of_unknown_seed_is_ALL

_check_closure_entry_of_unknown_seed_names_cause() {
    _closure_entry_run nope || return 1
    [[ "$_CLOSURE_ENTRY_ERR" == *"seed crate(s) resolved to no workspace package — falling back to ALL"* ]]
}
assert "affected_crates_closure of a seed naming no package names the unresolvable-seed cause on stderr" \
    _check_closure_entry_of_unknown_seed_names_cause

_check_closure_entry_of_no_seeds_is_empty() {
    _closure_entry_run || return 1
    [ "$_CLOSURE_ENTRY_RC" = "0" ] && [ -z "$_CLOSURE_ENTRY_OUT" ]
}
assert "affected_crates_closure with no seeds prints nothing and exits 0" \
    _check_closure_entry_of_no_seeds_is_empty

# ---------------------------------------------------------------------------
# GUARD (task 8662): a lib that runs the module refuses to load without it,
# naming it, instead of failing later inside a caller that silences stderr.
# ---------------------------------------------------------------------------
echo ""
echo "--- GUARD: the libs refuse to source without reify_path_attribution.py ---"

# _check_lib_refuses_without_module <lib> <file>... — copy the files, but not
# the module, into a scratch dir; sourcing <lib> there fails naming the module.
_check_lib_refuses_without_module() {
    local lib="$1" dir err rc f
    shift
    dir="$(mktemp -d "${TMPDIR:-/tmp}/reify-lib-guard.XXXXXX")" || return 1
    for f in "$@"; do
        cp "$REPO_ROOT/scripts/$f" "$dir/$f"
    done
    err="$(bash -c 'source "$1/$2"' _ "$dir" "$lib" 2>&1 >/dev/null)" && rc=0 || rc=$?
    rm -rf "$dir"
    echo "source $lib without the module: rc=$rc stderr=[$err]"
    [ "$rc" -ne 0 ] && [[ "$err" == *reify_path_attribution.py* ]]
}
assert "sourcing occt-scope-lib.sh without scripts/reify_path_attribution.py fails, naming the module" \
    _check_lib_refuses_without_module occt-scope-lib.sh occt-scope-lib.sh occt-touching-crates.txt
assert "sourcing affected-crates-lib.sh without scripts/reify_path_attribution.py fails, naming the module" \
    _check_lib_refuses_without_module affected-crates-lib.sh affected-crates-lib.sh occt-scope-lib.sh occt-touching-crates.txt

# ---------------------------------------------------------------------------
# Step 11: C5 metadata-failure fail-wide + C4 global precedes crates in list
# ---------------------------------------------------------------------------
echo ""
echo "--- C5: cargo metadata failure -> ALL; C4: global anywhere -> ALL ---"

# Stub cargo as a shell function that returns 1 (failure). The stub is defined
# in the current shell (assert invokes checkers directly, not in a subshell)
# and is never unset, so it shadows the real cargo for the rest of the file;
# that is why this section sits after every real-cargo block.
_check_cargo_fail_all() {
    cargo() { return 1; }
    local result
    result="$(affected_crates crates/reify-core/src/lib.rs)"
    [ "$result" = "ALL" ]
}
assert "cargo metadata failure -> ALL" _check_cargo_fail_all

assert "global anywhere in list -> ALL" \
    test "$(affected_crates crates/reify-cli/src/main.rs Cargo.lock)" = "ALL"

# Sentinel integrity (task 7096). The manifest rule must never union anything
# ONTO the ALL sentinel: ALL is a sentinel, not a crate name. verify.sh's
# NARROW_ACTIVE assignment reads any non-empty value other than exactly `ALL`
# as a narrowed -p list, so a two-line `ALL\nreify-build-utils` would expand to
# `-p ALL -p reify-build-utils` — converting a deliberate C5 fail-WIDE into a
# false NARROW carrying a bogus package selector, which is precisely the
# under-approximation docs/prds/verify-scope-contract.md §3 calls shipped
# breakage.
#
# Both checkers compare with `=` against the WHOLE captured value. A grep or
# substring check would pass on exactly the corrupt `ALL\nreify-build-utils`
# value and so would assert nothing.
#
# Each dumps the captured value from inside the checker, per the
# _cold_cache_report convention above: assert() discards a passing checker's
# output, so a corrupt sentinel stays legible from the FAIL line alone.

_SENTINEL_MANIFEST_OUT=""
_sentinel_manifest_report() {
    echo "cargo-failure on a manifest path: affected_crates -> [$_SENTINEL_MANIFEST_OUT]"
}

# Same local failing-cargo stub idiom as _check_cargo_fail_all above, so this
# does not depend on that checker's stub having leaked into this shell.
_check_manifest_cargo_failure_is_exactly_ALL() {
    cargo() { return 1; }
    _SENTINEL_MANIFEST_OUT="$(affected_crates crates/reify-expr/Cargo.toml)"
    _sentinel_manifest_report
    [ "$_SENTINEL_MANIFEST_OUT" = "ALL" ]
}
assert "C5 integrity: cargo failure on a MANIFEST path -> exactly ALL, never ALL unioned with the DAG-gate crate" \
    _check_manifest_cargo_failure_is_exactly_ALL

_SENTINEL_C4_OUT=""
_sentinel_c4_report() {
    echo "global alongside a manifest path: affected_crates -> [$_SENTINEL_C4_OUT]"
}

_check_manifest_plus_global_is_exactly_ALL() {
    _SENTINEL_C4_OUT="$(affected_crates crates/reify-expr/Cargo.toml Cargo.lock)"
    _sentinel_c4_report
    [ "$_SENTINEL_C4_OUT" = "ALL" ]
}
assert "C4 precedence: a global path alongside a MANIFEST path -> exactly ALL (global short-circuits ahead of the manifest rule)" \
    _check_manifest_plus_global_is_exactly_ALL

# ---------------------------------------------------------------------------
# Amendment (code-review follow-up, task 6277; extended by task 6292): argv
# coverage for --locked and --offline.
#
# The C5 cargo-failure->ALL assertion above proves the fallback fires on any
# cargo error, but it passes identically whether or not --locked/--offline
# are on the invocation — a future revert of either flag would be silently
# green here. This records the literal argv affected_crates_closure hands to
# cargo so a revert fails loudly and specifically.
#
# The --offline guard (task 6292) is the flag-level companion to the
# cold-registry-cache assertion further up: unlike that one it needs neither
# a real cargo nor a network, so it still catches a revert in an environment
# where the cold-cache probe cannot run.
#
# Placed LAST: like the stub above, cargo() gets redefined in the current
# shell (assert invokes checkers directly, not in a subshell) and is never
# unset, so nothing after this point may rely on the real cargo.
# ---------------------------------------------------------------------------
echo ""
echo "--- Amendment (tasks 6277/6292): cargo metadata invoked with --locked --offline ---"

# Recorded once and memoized: both flag checkers below assert against the
# same captured argv rather than re-stubbing and re-running per flag.
_RECORDED_CARGO_ARGV=""

_record_closure_cargo_argv() {
    [ -n "$_RECORDED_CARGO_ARGV" ] && return 0
    local argv_file
    argv_file="$(mktemp "${TMPDIR:-/tmp}/reify-cargo-argv.XXXXXX")" || return 1
    # shellcheck disable=SC2317  # invoked indirectly, via affected_crates_closure
    cargo() { printf '%s\n' "$*" >"$argv_file"; return 1; }
    affected_crates_closure reify-core >/dev/null
    _RECORDED_CARGO_ARGV="$(cat "$argv_file" 2>/dev/null)"
    rm -f "$argv_file"
    return 0
}

# Emitted per checker, not once inside the memoized recorder — see
# _cold_cache_report above for why. Dumped only on FAIL.
_recorded_cargo_argv_report() {
    echo "recorded cargo argv: [$_RECORDED_CARGO_ARGV]"
}

_check_cargo_invoked_with_locked() {
    _record_closure_cargo_argv || return 1
    _recorded_cargo_argv_report
    case "$_RECORDED_CARGO_ARGV" in
        metadata*--locked*) return 0 ;;
        *) return 1 ;;
    esac
}
assert "affected_crates_closure invokes cargo metadata with --locked" _check_cargo_invoked_with_locked

_check_cargo_invoked_with_offline() {
    _record_closure_cargo_argv || return 1
    _recorded_cargo_argv_report
    case "$_RECORDED_CARGO_ARGV" in
        metadata*--offline*) return 0 ;;
        *) return 1 ;;
    esac
}
assert "affected_crates_closure invokes cargo metadata with --offline" _check_cargo_invoked_with_offline

test_summary
