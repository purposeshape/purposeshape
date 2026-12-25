# Why `reify check` drives the engine the way it does

This note gives the rationale for how `cmd_check`
(`crates/reify-cli/src/cmd/check.rs`) picks an engine, which side effects it
runs on that engine before checking, and how it composes the diagnostics it
reports and gates on. The code carries one-line pointers to the sections
below. D1 and D2 refer to the resolved design decisions of
`docs/prds/v0_6/check-diagnostic-truthfulness.md`.

## §1 Sub-paths

`cmd_check` has three sub-paths:

| Sub-path | Selected when | Engine | Verdicts from |
|---|---|---|---|
| (a) lightweight | no `--purpose`, and the module has none of the routing kinds of §2 | kernel-less (`kernel_less_engine`) | `Engine::check` |
| (b) kernel-backed | no `--purpose`, and the module has at least one routing kind of §2 | kernel-backed (`kernel_backed_engine`) | `Engine::check`, after the side effects of §2 |
| (c) `--purpose` | one or more `--purpose` flags | whatever `geometry_routed_front_end` picks | `check_constraints_with_values` over the front end's value map |

Every engine comes from `configured_check_build_engine`: the solver and the
compute trampolines, with no persistent cache. Sub-path (a) runs no geometry
kernel and no tessellation, so a module that needs neither takes the cheap
route and stays byte-identical to the historical `check` output (C2).

## §2 The kernel-backed arm's routing kinds

Each routing kind needs live kernel state that only a specific engine side
effect populates. A single module may carry any combination of kinds.

| Kind | Detector | Side effect | Read at check time by |
|---|---|---|---|
| `RepresentationWithin` | `module_has_representation_within` | `set_capture_repr_tol(true)` + `tessellate_realizations` (populates `achieved_repr_tol`) | `dispatch_constraints`' RepresentationWithin interception |
| geometric GD&T `Conforms` | `module_has_geometric_conforms` | `realize_for_check` (populates `realization_handles`; a `MaxDeviation` query is BRepOnly, and tessellation does not populate that map) | `measure_gdt_conformance` |
| `DFMRule` | `module_has_dfm_rule` | `realize_for_check` (populates `realization_handles`) | `measure_dfm_rules`, which reads the map to set each rule's `subject_handle` and skips a rule whose handle is `None` |
| thickness DFM (a sub-case of `DFMRule`) | `module_has_thickness_dfm_rule` | `ensure_openvdb_kernel` (lazily registers OpenVDB; `default_kernel_name` stays OCCT) | the thickness arm of `measure_dfm_rules`, which needs the SDF |
| module has geometry (D1) | `module_has_geometry` | `realize_for_check`, which runs `run_post_processes`/`post_process_geometry_queries` | every constraint reading a geometry-query value cell (`centroid`, `moment_of_inertia`, `mass`, …) |
| module declares relations | `relate_solve::module_declares_relations` | `realize_for_check`, the only caller path of `relate_solve::solve_scopes` | the relation verdicts |

Thickness DFM does not by itself select sub-path (b): it is a sub-case of
`DFMRule`, which already does.

The geometry and relations rows compose into
`module_capabilities::module_needs_realization`, the rule
`geometry_routed_front_end` shares, so `check`, `check --purpose` and `eval`
agree on which modules are realized.

**One arm runs EACH present kind's side effect.** The side effects touch
disjoint engine maps and neither clears the other's: the realization clears
and repopulates `realization_handles` but never touches `achieved_repr_tol`,
and `tessellate_realizations` is the exact converse. So a module carrying
several kinds gets a correct verdict for each, and a single-kind module runs
the same sequence it would alone. Two mutually exclusive arms would instead
run only one kind's side effect on a combined module, and every
`RepresentationWithin` would silently degrade to Indeterminate.

**`realize_for_check` runs before `tessellate_realizations`.** The
realization clears and repopulates `realization_handles`; tessellation does
not touch that map. In this order the handles the realization produced
survive the tessellation pass.

**Both nested gates include `needs_realization`.** The outer gate picks the
kernel-backed engine; the inner gate calls `realize_for_check`. Extending only
the outer one would put a geometry-only module on the kernel-backed engine but
never realize it, so the geometry-query cells would stay `undef` and the
routing change would be observably inert. For a relations-only module the
inert part would be `solve_scopes` itself.
`check.rs`'s `routing_precondition_tests` keeps the datum-only relate fixtures
routing on the relations half of `needs_realization` alone, so the CLI tests
driving them discriminate that half.

**`realize_for_check`, not `build()`.** `build()` also runs the Phase-B
product-export walk, whose export-only diagnostics would be false errors on a
command that writes no artifact. The full reason is in
`geometry_routed_front_end`'s doc (`crates/reify-cli/src/geometry_routing.rs`).

**The `BuildResult` is captured.** Its `constraint_results` are the only
post-realization verdicts available on this sub-path. The authoritative
`engine.check(&evaluated)` opens with a fresh eval that discards the
post-processed values the realization produced, so `merge_post_build_verdicts`
adopts the realization's verdicts where `check()` had nothing better. Its
diagnostics feed the D2 merge of §4. On sub-path (a), and on a kernel-backed
module that takes only the tessellation side effect, there is no realization
and the captured result is `None`.

**Known cost: a double eval, owned by #5973.** A plain geometry module or a
datum-only relate module evaluates at least twice per `reify check`:
`realize_for_check` → `build_with_geometry_output` opens with
`self.check(module)` (which opens with `self.eval`), and the authoritative
`engine.check(&evaluated)` opens with another fresh `self.eval`. That second
eval is also the sole reason `merge_post_build_verdicts` exists. Sub-path (c)
shows the alternative: it hands the realization's own values to
`check_constraints_with_values` and needs no verdict merge (§5). Moving
sub-path (b) onto that shape would delete the redundant eval, the verdict
merge and the (b)/(c) composition asymmetry together. #5973 ("push the
post-realization constraint re-check down into `Engine::check()`") owns that
change.

## §3 C1 graceful degradation

With no OCCT kernel, `with_registered_kernel` returns a None-kernel engine.
The realization and the tessellation then realize nothing, and the four
geometry kinds of §2 yield Indeterminate or are skipped: never a false
Violated, never a false `W_DFM_OVERHANG`. `check` exits 0. The thickness-DFM
side effect degrades the same way: a registry without `openvdb` makes
`ensure_openvdb_kernel` a no-op, and the thickness rule reads Indeterminate.

Relations are the exception. A None-kernel realization skips `solve_scopes`
silently, leaving them unverified. `check` never routes one there, because
the kernel-backed engine always carries OCCT
(`reify_kernel_occt::OCCT_AVAILABLE` is const).

## §4 Diagnostic merge (D2) and the exit gate on sub-path (b)

`check()` alone never produces the realization-only diagnostics
(`compile_geometry_op` gating, kernel-dispatch failures). Without D2 a module
whose geometry cannot compile at all would still report "All constraints
satisfied." under `check`. So the realization's diagnostics are merged into
what `check` reports.

**The order is load-bearing:** `merge_post_build_verdicts`, then
`drop_falsified_constraint_diagnostics`, then `merge_build_diagnostics`. Both
D2 legs run after the verdict merge, so the filter reads the POST-upgrade
verdicts, and the merge cannot re-append a warning the upgrade just
falsified. `drop_falsified_constraint_diagnostics` withdraws the
realization's constraint claims that the authoritative verdicts contradict.
A `None` build result yields an empty slice, so sub-path (a) and the
tessellation-only case stay byte-identical (C2). Pinned by
`crates/reify-cli/src/check_verdict/d2_pass_ordering_tests.rs::upgraded_constraints_warning_survives_in_neither_list`.

**The INV-SF-2 exit gate** runs over the MERGED diagnostic list, the set
`report_eval_output` just showed the user, not over `check()`'s own list. A
realization-only Error therefore moves the exit code too: for example the
post-geometry harvest's `E_DFM_BUILD_VOLUME`, which `check()`'s list never
carries. The gate runs after `finish_check`, so stdout is unchanged and only
the exit code escalates. Warnings (`GdtRemoved2018`, `W_DFM_*`) never gate.
Pinned end to end by
`crates/reify-cli/tests/harness_cli_check/cli_check.rs::check_exits_nonzero_on_a_realization_only_build_volume_error`.

## §5 The `--purpose` sub-path

**`check_constraints_with_values`, not `Engine::check`.** Activating a
purpose injects constraints into `snapshot.graph.constraints`, which only
`check_constraints_with_values` visits; `Engine::check` never does. The
sequence is eval → `activate_purpose` (or `activate_purpose_with_bindings`)
per flag → one `check_constraints_with_values` call that collects every
injected constraint.

**GD&T legality runs on both paths.** `engine.run_gdt_check_passes` runs
over the post-eval values, and its diagnostics are folded in before
`report_eval_output`, so the exit gate sees a `GdtIllegalModifier` Error
exactly as on sub-path (b).

**D1 item 2: geometry routing.** A module that needs realization (it has
geometry or declares relations) is realized here as under `reify eval`,
through `geometry_routed_front_end`. Without it this sub-path realizes
nothing, so `compile_geometry_op` diagnostics are never produced,
geometry-query cells stay `undef`, and a `relate` block is never solved.

**No verdict merge is needed.** `check_constraints_with_values` takes the
value map as an argument and never re-runs eval, so on the realized branch
the verdicts are computed directly against the realization's post-processed
values. The staleness that forces `merge_post_build_verdicts` on sub-path
(b) does not exist here.

**The realized arm composes in this order:**
`drop_falsified_constraint_diagnostics` → `strip_diagnostics_reproduced_by` →
`dedup_diagnostics` → `merge_build_diagnostics`.
- The realization re-runs the eval front end internally, so its list carries
  internal duplicates and overlaps what `check_constraints_with_values`
  reports. The realization's entries seed the list and the check entries
  merge in behind them, so an entry both passes produce is reported once.
- The falsified-claim filter runs first, against the authoritative
  `constraint_results`, as on sub-path (b), so the two sub-paths cannot
  drift. The known divergence is `engine_fixpoint`'s UnifiedDag `declined`
  set, whose constraints keep the realization's Indeterminate warning while
  the CLI-side check still reaches a definite verdict.
- The realization's list also carries a copy of the GD&T legality pass
  (`realize_for_check` → `build_with_geometry_output` seeds its diagnostics
  from `Engine::check`, which ends with `run_gdt_check_passes`).
  `strip_diagnostics_reproduced_by` withdraws that copy before the dedup.
  Letting the dedup collapse the two runs would be wrong: the pass can emit
  two byte-identical lines for two distinct callouts, which the dedup key
  cannot tell from a re-run.

**The non-realized arm is plain concatenation:** front-end diagnostics, then
check diagnostics, in chronological order. `eval()` does not re-run itself,
so there is no duplication to collapse, and a dedup could only remove a line
this arm prints.

**GD&T multiplicity.** Both arms then `extend` with the one authoritative
`run_gdt_check_passes` output, so multiplicity is whatever that run produced:
one line per callout, two distinct callouts of the same characteristic
included.

The exit gate is the same INV-SF-2 gate as §4, over this sub-path's merged
list, after `finish_check`.

Pins:
`crates/reify-cli/src/check_verdict/d2_pass_ordering_tests.rs::run_in_cmd_check_purpose_order`
(and the tests that call it), and
`crates/reify-cli/tests/harness_cli_check/cli_check.rs::check_purpose_gate_matches_the_no_purpose_gate`,
which asserts the two sub-paths' exit codes agree.
