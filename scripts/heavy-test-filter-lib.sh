#!/usr/bin/env bash
# scripts/heavy-test-filter-lib.sh — single source of truth for the `heavy`
# nextest filterset (the offline/gate test partition, PRD
# docs/prds/offline-deep-test-lane.md §3/DA4).
#
# This library is the SINGLE definition of the `heavy` binary-level nextest
# filter expression. Its production reader is scripts/reify_verify, which reads
# the export (build.py, HEAVY_FILTER) and renders it as -E "(<heavy>)" or
# -E "not (<heavy>)" (render.py). Which view, if either, a role's nextest passes
# receive is policy.heavy_partition over ROLE_TABLE's `heavy` field; resolved
# per role by `scripts/verify.sh --print-role-policy`.
# The heavy-only view and the negated view can never drift apart from one
# another — both read this one positive expression; render.py derives the
# negation at the consumer rather than storing a second expression.
#
# The infra guards that read this file are deliberately not listed here; list
# them with: git grep -l heavy-test-filter-lib.sh -- tests/infra
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/heavy-test-filter-lib.sh"
#
# Provides:
#   REIFY_HEAVY_NEXTEST_FILTER   exported string constant — a fully-parenthesized,
#                                or-joined, binary-level nextest filterset
#                                expression (`package(X) & binary(Y)` atoms).
#                                Each atom MUST resolve to a real
#                                crates/<pkg>/tests/<bin>.rs file on disk (see
#                                tests/infra/test_heavy_filter_atoms.sh). That
#                                guard's resolve-to-disk check assumes the Cargo
#                                package name equals its crates/ directory
#                                name -- if a future atom's package lives in a
#                                differently-named directory, see its caveat
#                                note (Assertion E) before adding it here.
#
# Safe to source multiple times: this file only defines/exports one constant
# and has no other side effects.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_HEAVY_TEST_FILTER_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_HEAVY_TEST_FILTER_LIB_SOURCED=1

# The `heavy` set (PRD §3): reify-solver-elastic {determinism,
# analytical_validation, modal_benchmarks} + reify-eval {tensegrity_t0a} +
# reify-eval-fea-tests {buckling_smoke, fea_diagnostics_e2e} + reify-eval
# {harness_fea_solver_e2e::fea_in_the_loop_producer, test-scoped -- task 6368}
# + reify-eval {harness_fea_solver_e2e::fea_bracket_minimize_mass_e2e,
# test-scoped -- task 2930} + reify-eval-core {eval_core::store_validity_wider,
# test-scoped -- the wider store-validity walk} + reify-eval-core
# {eval_core::snapshot_function_wider, test-scoped -- the wider
# snapshot-function walk} + reify-eval-core {eval_core::trial_truth_wider,
# test-scoped -- the wider trial-truth walks} + reify-eval-instances
# {counts_pass::wider, test-scoped -- the wider walk of the counts pass} +
# reify-spec-conformance {heavy_tier, whole-binary -- task 6909, the
# conformance suite's kernel and geometry tiers} + reify-eval-instances
# {flat_problem::wider, test-scoped -- the wider walk of the flat-problem
# check} + reify-eval-instances {solve_answers::wider, test-scoped -- the
# wider walk of the check of the reference solver's answers} + reify-eval-core
# {eval_core::eventually_answered_wider, test-scoped -- the wider walks of the
# liveness check} + reify-eval
# {harness_fea_linear_solve::fea_threads_bit_identity, test-scoped -- the
# elastic-static thread bit-identity solve}.
# Positive expression only — scripts/reify_verify/render.py derives the
# negated view `not ($REIFY_HEAVY_NEXTEST_FILTER)`, so this is the one place
# membership can ever change.
#
# The 7th atom (task 6368, RESCOPED per esc-6368-2) is deliberately
# TEST-scoped rather than whole-binary: it moves ONLY the
# fea_in_the_loop_producer submodule (a real ~490s Nelder-Mead-over-FEA
# optimisation, task 4880) off the merge gate, leaving its 246 fast siblings
# in the same harness_fea_solver_e2e binary (mean 2.25s across 39 merge-gate
# runs) on the gate -- a whole-binary atom would evict all 247 tests to
# relieve one. The atom's binary()/test() targets a `#[path]`-declared
# submodule of the harness_fea_solver_e2e binary (crates/reify-eval/tests/
# harness_fea_solver_e2e/fea_in_the_loop_producer.rs). That submodule LANDED
# with task 4880; the atom was INERT until then and is now LIVE.
#
# STEM CONFIRMED AT LANDING (task 4880, 2026-08-24). The forcing-function
# TODO that stood here asked the lander to verify the submodule stem is EXACTLY
# `fea_in_the_loop_producer`, because the `test(/^<stem>::/)` clause fails OPEN,
# not closed: a near-miss stem (`..._producer_e2e`, or the tests landing nested
# under some other stem) makes the regex match nothing, and the ~490s test
# silently returns to the merge gate with every drift-guard still green -- the
# exact silent-coverage-hole class those guards exist to prevent. Task 4880
# landed the submodule at that exact stem, so the check is DISCHARGED, not
# dropped: tests/infra/test_heavy_filter_atoms.sh Assertion F has taken over as
# the standing guard. Its announce-or-assert branch has flipped from the INERT
# banner to the hard `mod fea_in_the_loop_producer;` assertion against
# crates/reify-eval/tests/harness_fea_solver_e2e/main.rs, so any FUTURE rename or
# re-homing of the submodule now fails that assertion instead of silently
# emptying this filterset. Do not re-home the submodule to another harness
# binary without editing the atom below in the same diff -- task 4880's own
# kLOC-cap split (harness_process_dfm) deliberately moved the process_dfm_*
# group out of harness_fea_solver_e2e rather than this submodule, for that
# reason.
#
# The 8th atom (task 2930) is the same shape and lands for the same reason: the
# fea_bracket_minimize_mass_e2e submodule drives the shipped
# examples/fea_bracket_minimize_mass.ri through a real Nelder-Mead-over-FEA
# design loop. It is TEST-scoped for the identical esc-6368-2 reason -- it
# shares the harness_fea_solver_e2e binary with the same ~246 fast siblings, and
# a whole-binary atom would evict all of them to relieve one.
#
# MEASURED COST, stated plainly because it is smaller than the 7th atom's and
# the difference matters: 77s / 90s / 106s across three runs on a contended
# 32-core host (1-min load average 47-93), measured for the explicit
# field-reduction predicate `max(von_mises(.stress)) < yield_limit` (task #7333)
# -- roughly 5x cheaper than the producer's ~490s, but still ~34-47x the
# harness's 2.25s per-test mean and consistently above nextest's 60s SLOW
# threshold. It is the slowest test in the binary after the producer. The
# cost is irreducible rather than incidental: the assertion that earns the
# runtime is that the auto thickness converges STRICTLY INTERIOR to its bounds,
# which is what distinguishes a binding FEA stress constraint from a silent
# no-op, and there is no cheaper way to observe it than running the loop.
#
# The 9th atom is the wider walk of the evaluation core's store-validity check
# (.claude/skills/eval-core-store-validity/SKILL.md): the same small design
# families the gate walks over sessions of two asks, walked over every session
# of up to three, the store walk at every setting of how many alternative
# records the store keeps. Its tests are #[ignore]d, so only this lane's
# `--run-ignored all` runs them, and they sit in a top-level module of the
# eval_core binary, crates/reify-eval-core/tests/eval_core/store_validity_wider.rs,
# so that the atom can name them by a one-step stem. eval_core is a directory
# binary (tests/eval_core/main.rs); the guards resolve both root shapes.
#
# The 10th atom is the wider walks of the evaluation core's snapshot-function
# check (.claude/skills/eval-core-snapshot-function/SKILL.md): each gate walk
# of snapshot_function/gate.rs with its sessions longer. Its tests are
# #[ignore]d, so only this lane's `--run-ignored all` release pass runs them.
# They sit in the top-level module
# crates/reify-eval-core/tests/eval_core/snapshot_function_wider.rs, so a
# one-step stem names them, as the 9th's does.
#
# The 11th atom is the wider walks of the evaluation core's trial-truth check
# (.claude/skills/eval-core-trial-truth/SKILL.md): each template family
# walked as a probe family and as a solve family at the wider extent. Its
# tests are #[ignore]d, so only this lane's `--run-ignored all` release pass
# runs them. They sit in the top-level module
# crates/reify-eval-core/tests/eval_core/trial_truth_wider.rs, so a one-step
# stem names them, as the 9th's and 10th's do.
#
# The 12th atom is the wider walk of the check of the compiler pass that says
# which constraints an unknown can affect
# (.claude/skills/counts-pass-against-trials/SKILL.md): every family of
# designs over more values for each unknown. Its tests are #[ignore]d, so only
# this lane's `--run-ignored all` release pass runs them. They sit in the
# top-level module crates/reify-eval-instances/tests/counts_pass/wider.rs of
# the directory binary counts_pass, so a one-step stem names them.
#
# The 13th atom (task 6909) is the spec-conformance suite's heavy tiers
# (docs/prds/v0_6/spec-conformance-suite.md): crates/reify-spec-conformance/
# tests/heavy_tier.rs runs every kernel- and geometry-tier fixture that
# manifest.json selects. It is a WHOLE-binary atom with no test() clause,
# because the binary holds the heavy tiers and nothing else; the suite's fast
# tier lives in the separate real_corpus binary, which no atom names, so the
# merge gate's negated pass still runs it. tests/infra/
# test_spec_conformance_suite.py probes both halves. While no heavy runner
# exists the binary is a cheap manifest query whose cases are UNPROVABLE with
# a reason; it is the template each later conformance wave copies for its own
# heavy atom.
#
# The 14th atom (introduced by task 12000) is the wider walk of the check of a
# part's flat problem against the engine
# (.claude/skills/flat-problem-against-trials/SKILL.md): every family of
# designs over more values for each unknown. Its tests are #[ignore]d, so only
# this lane's `--run-ignored all` release pass runs them. They sit in the
# top-level module crates/reify-eval-instances/tests/flat_problem/wider.rs of
# the directory binary flat_problem, so a one-step stem names them, as the
# 12th's does. It is appended after the 13th, so every earlier atom keeps its
# place.
#
# The 15th atom (introduced by task 11881) is the wider walk of the check of
# the reference solver's answers
# (.claude/skills/solve-answers-true/SKILL.md): every family's cases as
# written under more orders, and with every list of values widened. Its tests
# are #[ignore]d, so only this lane's `--run-ignored all` release pass runs
# them. They sit in the top-level module
# crates/reify-eval-instances/tests/solve_answers/wider.rs of the directory
# binary solve_answers, so a one-step stem names them, as the 12th's and 14th's
# do. It is appended after the 14th, so every earlier atom keeps its place.
#
# The 16th atom (introduced by task 10948) is the wider walks of the evaluation
# core's liveness check, that every demanded path is answered: each gate walk of
# eventually_answered that is cut short of every order, or asks for some of its
# family's paths, walked further. Its tests are #[ignore]d, so only this lane's
# `--run-ignored all` release pass runs them. They sit in the top-level module
# crates/reify-eval-core/tests/eval_core/eventually_answered_wider.rs, so a
# one-step stem names them, as the 9th's, 10th's and 11th's do. It is appended
# after the 15th, so every earlier atom keeps its place.
#
# The 17th atom (introduced by task 8374) is the elastic-static thread
# bit-identity test: one realized plate with a hole, meshed once by gmsh and
# solved directly at 1, 4 and 16 assembly threads. It is TEST-scoped so that
# the rest of harness_fea_linear_solve stays on the gate, and its module
# crates/reify-eval/tests/harness_fea_linear_solve/fea_threads_bit_identity.rs
# holds nothing else. It is appended after the 16th, so every earlier atom
# keeps its place.
export REIFY_HEAVY_NEXTEST_FILTER='(package(reify-solver-elastic) & binary(determinism)) | (package(reify-solver-elastic) & binary(analytical_validation)) | (package(reify-solver-elastic) & binary(modal_benchmarks)) | (package(reify-eval-fea-tests) & binary(buckling_smoke)) | (package(reify-eval) & binary(tensegrity_t0a)) | (package(reify-eval-fea-tests) & binary(fea_diagnostics_e2e)) | (package(reify-eval) & binary(harness_fea_solver_e2e) & test(/^fea_in_the_loop_producer::/)) | (package(reify-eval) & binary(harness_fea_solver_e2e) & test(/^fea_bracket_minimize_mass_e2e::/)) | (package(reify-eval-core) & binary(eval_core) & test(/^store_validity_wider::/)) | (package(reify-eval-core) & binary(eval_core) & test(/^snapshot_function_wider::/)) | (package(reify-eval-core) & binary(eval_core) & test(/^trial_truth_wider::/)) | (package(reify-eval-instances) & binary(counts_pass) & test(/^wider::/)) | (package(reify-spec-conformance) & binary(heavy_tier)) | (package(reify-eval-instances) & binary(flat_problem) & test(/^wider::/)) | (package(reify-eval-instances) & binary(solve_answers) & test(/^wider::/)) | (package(reify-eval-core) & binary(eval_core) & test(/^eventually_answered_wider::/)) | (package(reify-eval) & binary(harness_fea_linear_solve) & test(/^fea_threads_bit_identity::/))'
