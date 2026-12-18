# Review review-reify-20261218

## Method

```yaml
run_id: review-reify-20261218
as_of_sha: d5304700ef6b3357683cb5671300491f3fda72b3
since: 0e60fa138d8852e1e26999d6dd22d05964848740
evidence:
  changed_files: 6193
  commits_since: 12012
  phase2_files: all in scope except files on docs/notes/old-evaluation-core-hold.toml (50 held files skipped; 6437 tracked code files in scope) — mode full
  carried_findings: 455
  new_findings: 145
  briefing: review/briefing.yaml (header-comment date 2026-09-29; no last_updated key)
  slices: 17
  read_coverage_by_slice:
  - slice: FI1
    area: factory-infra
    sub_area: verify-pipeline
    modules_read: 36
    findings: 7
    not_covered: 'I did not read: reify_verify modules plan.py, selection.py, narrowing.py, retry.py, holder.py, teardown.py, sweep.py, testcounts.py, attestation.py, vitestrecord.py, detectrecord.py and
      stepproc.py beyond greps; canon_run.py and canon_cache.py beyond headers, selected functions and a function-size census (no function over 80 lines); lib_lane_lock.sh, lib_live_refs.sh, lib_gui_launch.sh,
      lib_task_c'
  - slice: FI2
    area: factory-infra
    sub_area: infra-tests-warm-lanes
    modules_read: 18
    findings: 6
    not_covered: 'I skipped the files under FI1 (verify.sh, scripts/reify_verify/, verify-pipeline-guard, hooks/, land.sh, the prd-capability-check and prd-decompose-verify families, canon_run/canon_cache,
      harness_layout, workspace-feature-union, delivered_check_drift), assuming that is FI1''s slice. I did not read git-rerere-guard.sh: it is unchanged since the last review (0 commits). I did not deep-read
      warm-lane-'
  - slice: LP1
    area: language-pipeline
    sub_area: syntax-ast-grammar
    modules_read: 24
    findings: 11
    not_covered: 'I read these only by their headers or by targeted grep: ts_parser.rs lines 800-1060, 1420-2870 (member/declaration lowerers besides lower_sub) and 3420-4840; fault_diagnosis.rs bodies;
      member_continuation.rs bodies; ts_parser/scope.rs, member_list.rs and diag.rs bodies. I did not read these at all: crates/reify-spec-conformance fixture.rs, manifest.rs, verdict.rs, gate.rs, baseline.rs,
      seeding.rs,'
  - slice: LP2
    area: language-pipeline
    sub_area: compiler
    modules_read: 19
    findings: 8
    not_covered: 'Not read in depth: expr.rs, type_resolution.rs, geometry.rs, entity.rs bodies beyond compile_entity''s duplicate handling, builtin_signatures.rs, math_signatures.rs, relation_signatures.rs,
      conformance/* (checker, walker, arg_conformance, trait_leaf, realization_let_env), import_headers/* (name_uses, fixit, attribution, header_edit), ast_substitution.rs, geometry_operand.rs (only its
      TODO cites wer'
  - slice: LP3
    area: language-pipeline
    sub_area: ir-expr-core
    modules_read: 28
    findings: 11
    not_covered: 'Not deep-read: reify-core ty.rs, dimension.rs, units.rs, identity.rs, display_units.rs, field_calculus.rs. reify-ir expr.rs body, constraint.rs, arg_acceptance.rs, kernel_calls.rs, honored_set.rs,
      realized_query.rs, dense_sdf.rs, value_deep.rs, geometry/op.rs, geometry/kernel.rs, geometry/mesh.rs. reify-expr calculus.rs, dual_eval.rs, dual_builtin_rules.rs, field_reductions.rs, sampled*.rs,
      interp'
  - slice: LP4
    area: language-pipeline
    sub_area: old-eval-unheld
    modules_read: 18
    findings: 11
    not_covered: 'Not read beyond grep or size measurement: topology_attribute_propagation.rs, tolerance_combine.rs, tolerance_promise.rs, tolerance_scope.rs, sweep_classifier.rs, structural_classifier.rs,
      dynamics_ops.rs, trajectory_ops.rs, warm_pool.rs, compute_persist.rs, shell_extract_compute.rs, primitive_attribute_seed.rs, appearance.rs, realize_solid_sdf.rs, kernel_registry.rs, morph_producer.rs,
      morph_stage'
  - slice: NC1
    area: language-pipeline
    sub_area: eval-core
    modules_read: 12
    findings: 8
    not_covered: 'Read in full: executor.rs, host.rs, store.rs, lib.rs, openers.rs. Read in part: index.rs and confirming.rs. Not read: rested_on.rs, confirm.rs, rerun.rs, task.rs, requests.rs, finish.rs,
      recorder.rs, display.rs, mailbox.rs, resource.rs, record.rs, lookup.rs, key.rs, kept.rs, trim.rs, charge.rs, waits.rs, cycle.rs, in_progress.rs, serve/*, and the remaining small modules, so no correctness
      verdict '
  - slice: NC2
    area: language-pipeline
    sub_area: eval-instances-source
    modules_read: 26
    findings: 11
    not_covered: 'Not read in depth: most of reify-eval-instances (problem_node.rs, problem_relations/, trial_walk.rs, before_trial.rs, decision.rs, constrained.rs, collection.rs, forall_*, guards.rs, host/answer.rs,
      host/core_calls.rs, host/load.rs, the test_solver, the adapter''s rounds/round_reads/unbuilt/state_tests beyond targeted lines) and most of reify-eval-source (unit.rs, unit_content.rs, connection.rs,
      de'
  - slice: CG1
    area: constraints-and-geometry
    sub_area: constraints-stdlib
    modules_read: 27
    findings: 6
    not_covered: 'Skipped by ruling: files in docs/notes/old-evaluation-core-hold.toml (e.g. reify-eval engine_eval.rs, engine_constraints.rs), which appear only as consumers. Treated as other seats'' areas
      and not judged: reify-stdlib kinematics/analysis parts (joints/, trajectory/, dynamics/, loop_closure*, mechanism, snapshot, sweep, tensegrity*, flexures/, modal/, fea/, loads, supports, analysis).
      The fea/cases.'
  - slice: CG2
    area: constraints-and-geometry
    sub_area: kernels
    modules_read: 25
    findings: 10
    not_covered: 'Not read: the 34 kernel test files under crates/reify-kernel-occt/tests (harness_occt*, about 15k lines incl. inline_pattern_ratchet.rs and history_transport_golden), so the occt test-suite
      quality judgment rests on call counts and two files only. Also not read: crates/reify-kernel-occt/src/ffi.rs (1907 lines; carried h3 covers it), ffi_contract_tests.rs, topological_weld.rs, step_document.rs,
      sha'
  - slice: AN1
    area: analysis
    sub_area: solvers-fea
    modules_read: 20
    findings: 15
    not_covered: 'I skimmed or did not read the bodies of these reify-solver-elastic modules: assembly/global.rs, solver.rs (resolve_execution_modes, CG internals), boundary/neumann.rs and dirichlet.rs,
      adaptive.rs, error_estimator.rs, resample.rs, sweep.rs, mesher.rs, volume_refine.rs, prestress_stability.rs, tensegrity_load.rs, joint_stiffness.rs, linear_solve/*, split_cholesky.rs, geometric_stiffness/*,
      mass_mat'
  - slice: KM
    area: kinematics-and-motion
    sub_area: null
    modules_read: 27
    findings: 8
    not_covered: 'Not read, or only outlined: tots.rs, spline.rs, sampling.rs and the impulse_shaper.rs bodies (beyond zv); sweep.rs; the bodies of snapshot.rs, mechanism.rs, loop_closure_solver.rs and
      orientation.rs (beyond the Direction-parameter section); flexures/* (churned but outside the kinematics core); dynamics/* (only eval.rs around joint_force_value/compliance_specs); the joints/tests.rs
      and joint/tests.'
  - slice: TO
    area: tooling
    sub_area: null
    modules_read: 35
    findings: 11
    not_covered: 'Not read, or only skimmed: reify-cli cache.rs, dev.rs, fix.rs, gui.rs, constraint_report.rs, module_capabilities.rs, args.rs, and the CLI integration test harnesses. reify-lsp cursor/
      and bindings, references/* (beyond the import walks), hover.rs, symbols.rs, convert.rs, decl_oracle.rs, decl_name_uses.rs, completion.rs (outline only), diagnostics/* (beyond the posture lines), and
      the LSP test file'
  - slice: RA
    area: reify-audit
    sub_area: null
    modules_read: 24
    findings: 11
    not_covered: 'Not read: ptodo.rs and its children (liveness, inverse, g_allow, ignore_attribute, cite_ledger) beyond grep; pdiag.rs; pdoccover.rs with registry.rs and oracle.rs; pdcheck.rs; pcite.rs;
      plinecite.rs and plinecite_baseline.rs; ratchet_ledger; pdssentinel.rs; cite_grammar.rs; ptodo_promise.rs; comment_lex.rs and scan_util.rs bodies; jcodemunch_index.rs (freshness gate, repo id); model.rs
      beyond the '
  - slice: GUI1
    area: gui
    sub_area: tauri-backend-sidecar
    modules_read: 24
    findings: 9
    not_covered: 'Not deep-read: most of engine.rs (outline and test-hook block only; carried h14/h12/h3/h11 findings already cover it), types.rs, gui_state_schema.rs, diff.rs, mcp_context.rs, lsp_bridge.rs,
      watcher.rs, engine_activity.rs, write_confinement.rs, bundled_cli.rs, shipped_executables.rs, webkit_env.rs, dev_url.rs, screenshot_save.rs, engine_state_view.rs, and the claude_bridge.rs SidecarHandle
      internal'
  - slice: GUI2
    area: gui
    sub_area: frontend
    modules_read: 29
    findings: 11
    not_covered: 'Not read: debug/bridge.ts beyond the probe, pickViewport and init sections (buildHandlers is carried as fk-e0f49abf4b34). Of the stores, only launcher, viewportDisplay and persistentViewState
      were read; not claudeStore, engineStore (only its subscription list), viewStateStore, layoutStore, unitLadder or autoViewGenerator. Not read: bridge.ts, types.ts, panels other than StartView and StatusBar
      (Pr'
  - slice: XS
    area: language-pipeline/tooling
    sub_area: small new crates
    modules_read: 12
    findings: 7
    not_covered: reify-foreign-module internals; per-entry audit of existing two-places tables
  g_tool:
    orphan_candidates: 692
    allow_listed: 149
    baseline_2026_06_27: 540
    not_in_baseline: 312
    raw: not committed (/tmp, ephemeral)
  codebook: 127 open entries, 81 with >=3 sightings, none with code anchors (all agent/harness confusions) — no Step 4 candidates
verification:
  confirmed: 426
  weakened: 171
  refuted: 0
  unverified: 3
cost:
  agents: 81
  subagent_tokens: 9902071
  wall_clock_min: 110
  breakdown:
    phase2_workflow:
      agents: 73
      tokens: 8563558
      minutes: 62
    extra_slice_XS:
      agents: 2
      tokens: 283593
    dedup_key_index:
      agents: 1
      tokens: 150330
    dedup_step2:
      agents: 4
      tokens: 672035
    filing:
      agents: 1
      tokens: 232555
inputs_consumed:
- review-reify-20261015 (carry set)
- codebook@d5304700ef6b3357683cb5671300491f3fda72b3
- verify-runs.jsonl@d5304700ef6 (Phase 1 gate citation)
extra:
  project_id: reify
  mode: full
  full_reason: 'yardstick changed: docs/legibility/design-invariants.md changed since 0e60fa138d (+148/-39)'
  scope: 'full minus old-core-held files (Leo 2026-12-18 ruling: no new judgment on docs/notes/old-evaluation-core-hold.toml files)'
  phases_run:
  - 1
  - 2
  - 3
  findings_only: false
  launched_from: esc-9242-1
  rulings:
  - 'Leo 2026-12-18: Phase 2 ''Full, skip held files'' run as a Workflow'
  - 'Leo 2026-12-18: Phase 1 ''Cite the gate, smoke only'' — suites not re-run; four verify runs at d5304700ef6 cited'
  - 'Leo 2026-12-18: mechanical findings ''Bundle by crate'' (verify-throughput preference of 2026-12-06)'
  - 'Leo 2026-12-18: structural findings ''/spawn (fable, high) /team Investigate & discuss'' — 67 left open for that session (brief: ~/.claude/spawn-briefs/sitting-2026-12-18/review-reify-20261218-structural-brief.md;
    session record session-reify-252034)'
  - 'Leo 2026-12-18: POLDCORE ''Read each, add hold edges'' — #11212, #11398, #11716, #11724, #12057 now depend on #10510'
  worktree:
    path: /home/leo/src/warm-lanes/worktrees/_iact-review-reify-20261218
    claimed_via: claim_warm_worktree (start_ref main)
  quality_doc: reify carries no docs/code-quality.md; every judging seat read the guidance() render of dark-factory orchestrator/src/orchestrator/agents/code_quality.py in full
  dedup_method: §8 step 1 from a full paginated find_tasks_by_metadata(x_finding_key) index (711 tasks) plus the x_acceptance_reason id list; step 2 search_tasks>=0.6 + get_task in four sonnet seats (7
    same-cost hits stamped); step 3 the curator (1 combined)
  audit:
    ran: report-only (reify-audit release binary built 2026-12-17 17:41, one invocation per pattern, 30 min cap; the /audit skill's routing was not applied)
    P1: not run (jcodemunch serve unreachable)
    P2: 'UNEXAMINED: timed out at 30 min on 1634 ''bad revision main..task/NNNN'' errors over 626 deleted task branches'
    P5:
      high: 15
      medium: 42
      low: 1427
      high_tasks:
      - 3159
      - 3858
      - 3902
      - 3554
      - 3771
      - 3898
      - 3341
      - 3820
      - 3998
      - 3669
      - 4110
      - 3601
      - 4107
      - 5340
      - 4199
    PTODO: 0
    PCITE:
      medium: 7
    PPRDSTATUS:
      high: 86
      stale_status_header: 66
      cite_status_contradiction: 20
    POLDCORE:
      high: 5
      handled: hold edges added this run (Leo ruling)
    note: run /audit attended to route the 86 PPRDSTATUS and 15 P5 High rows; P2 needs a fix for deleted task branches before it can sweep
  briefing_defects:
  - '1: last_updated: no top-level last_updated key (only a header comment, 2026-09-29)'
  - '3: 28 known_gaps entries across all nine subprojects still use the legacy tracking: key; migrate them to accepted_by'
  - '3: subprojects.language-pipeline.known_gaps[1]: accepted_by ''docs/prds/v0_6/builtin-signature-registry.md legs β…ω'' names no task id'
  - '3: subprojects.language-pipeline.known_gaps[4]: no accepted_by pointer (reify-syntax''s transient `pub use reify_ast::*` re-export)'
  - '3: subprojects.constraints-and-geometry.known_gaps[2]: accepted_by #6583 is cancelled (Cross-sub clearance constraints are UNPOSED)'
  - '3: subprojects.kinematics-and-motion.known_gaps[0]: accepted_by ''trajectory-input-shaping PRD (docs/prds/v0_3/) Phase 1 β / π'' names no task id'
  - '3: subprojects.kinematics-and-motion.known_gaps[1]: accepted_by ''kinematic-constraints-completion.md KCC-θ/ι'' names no task id'
  - '3: subprojects.kinematics-and-motion.known_gaps[2]: accepted_by ''trajectory-input-shaping PRD §8/§12'' names no task id'
  - '3: subprojects.analysis.known_gaps[0]: accepted_by #7835 is cancelled (Mesh-morph follow-through after the Dirichlet fix: coverage gate + rec)'
  - '3: subprojects.analysis.known_gaps[1]: accepted_by ''docs/prds/v0_5/fdm-print-{mesostructure-r1,rve-homogenizatio'' names no task id'
  - '3: subprojects.analysis.known_gaps[2]: accepted_by #7087 is done (FDM as_printed_material from .ri is R-fast only; R0 pending #7087)'
  - '3: subprojects.analysis.known_gaps[4]: accepted_by ''gap-register GR-041 / GR-024'' names no task id'
  - '3: subprojects.reify-audit.known_gaps[1]: accepted_by #6346 is done (PPRDSTATUS (PRD terminal-status drift) detector)'
  - '3: subprojects.gui.known_gaps[1]: accepted_by #6517 is done (LSP-lane concurrency is serialized (one consumer per lane))'
  - '3: subprojects.gui.known_gaps[1]: accepted_by #7722 is cancelled (LSP-lane concurrency is serialized (one consumer per lane))'
  - '3: subprojects.gui.known_gaps[2]: accepted_by #6352 is done (The debug-MCP protocol half is ungated in gui/src-tauri/src/debug_prot)'
  - '2: subprojects: workspace members with no mention in the briefing: reify-eval-core, reify-eval-instances, reify-eval-source, reify-eval-solve, reify-eval-kind-checks (the new evaluation core, the area
    of most change since October), reify-step-import, reify-foreign-module, reify-test-support, reify-git-env, reify-exec-lookup, reify-version, workspace-feature-union'
  - '2: subprojects: keys are areas, not workspace members; the briefing never says which member each area covers (no paths), so area assignment is by the reviewer''s reading'
  - '6: deferred: FAIL #10424 expiry_overdue: After 2026-11-30: check dockerd writeback stalls since the data-root move (census also lists closable 6761, 6763, 6767; 4 need a human)'
  - 'tooling/audit: top-level audit.window_days key is inert since #8807; its removal is owned by pending #9767'
  - '[XS] The briefing has no subproject, key_decision or known_gap for the new evaluation-core stack (reify-eval-core/-instances/-source/-solve/-kind-checks), so the ''every public producer has a production
    consumer or a G-allow'' convention reads as violated across it (eval-instances G-allows 59 of 66 pub fns; eval-core 1 of ~480). It should say whether pre-production new-core crates must G-allow or are
    exempt until the switch.'
  - '[XS] The briefing does not mention step-assembly-import (reify-foreign-module, reify-step-import); reify-step-import has no consumer yet (G-allowed to pending #8059), and its crate doc says the CLI
    and GUI install it, which is not yet true.'
  - '[XS] No design-invariants census row covers reify-git-env''s every-git-invocation rule.'
  - '[FI1] subprojects.factory-infra never mentions the Python verify package. scripts/verify.sh has been a 3-line shim to scripts/verify.py + scripts/reify_verify/ (35 modules, ~8,800 lines) since the
    task 9112 cutover. purpose, what_working_means and key_scenarios all describe ''one verify.sh pipeline''. The role table (reify_verify/policy.py ROLE_TABLE), --print-plan=json, --print-gates and --confirm-failed
    are absent.'
  - '[FI1] Key scenario 1 says release-only tests ''actually execute'' at the merge gate. But dark-factory-orchestrator.yaml sets REIFY_RELEASE_DELTA_SKIP=1, and for the merge role (release_delta_skip_eligible)
    a delta-clean merge omits the release pass (RELEASE-PASS: skipped). Coverage is conditional on the background sweep, and the briefing does not say so.'
  - '[FI1] Key scenario 3 still carries the ''TEMPORARY (Leo 2026-09-26)'' docs-vehicle routing. The current rule (CLAUDE.md, Leo 2026-11-26) is: through the merge queue whenever it holds an entry, direct
    on main only when the queue is empty.'
  - '[FI1] The briefing is silent on the canonical build path (scripts/canon_run.py, canon_cache.py, canon-bin/cargo; dark-factory canonical-build-path PRD). The hooks now run verify through `canon_run.py
    exec`, and dark-factory prefixes the orchestrator''s verify leg. what_working_means (''the hooks invoke it identically'') no longer holds literally: hooks wrap the call in canon_run, while the yaml
    commands are bare and wrapped by dark-factory.'
  - '[FI1] Several carried findings are anchored at code that no longer exists or has been fixed, so they should be re-verified or closed: fk-507b17f8adc7, fk-8c68164d0151, fk-6365d50f0d65, fk-b072e820e926
    and fk-73c909381788 (verify.sh bash body, now Python); slug:verify-role-policy-scatter (now ROLE_TABLE); fk-3f08a4c422f2 (verify-ledger now reads typed phases via journalplan); fk-0497ab17e729 (await-merge-landing.py
    now imports escalation_mcp); fk-e9db0e38b420 (land.sh now delegates the pin to hooks-armed-guard.sh). fk-638f0a64b948 is partly addressed: the sentinel is now bound to the main tip.'
  - '[FI2] subprojects.factory-infra.known_gaps ''dark-factory 3072 (leaf α)'' says reify''s GC copies are ''the rollback copy'', but it is silent on the fact that reify tasks keep developing and testing
    that copy (9611, 8624, 8635, 8668, 8541 in Dec 2026). It does not say that fixes must be hand-ported to DF''s live copy, or that test_warm_lane_gc.sh gates only the dormant one.'
  - '[FI2] subprojects.factory-infra.key_scenarios[2] (docs-only change) still carries ''TEMPORARY (Leo 2026-09-26): while the train CAS-retry fix is unlanded, route docs through the merge queue on a planning_mode
    docs-vehicle task''. CLAUDE.md now states the standing rule (Leo 2026-11-26: through the queue unless it is empty) and that a coalesce train re-verifies its rebased tip (DF 5070). The temporary framing
    is stale.'
  - '[FI2] factory-infra never mentions the merge-gate content-skip engine (run_all.sh _ra_skip_*, REIFY_RUN_ALL_CONTENT_SKIP=1 set for the merge role in scripts/reify_verify/build.py, run-all-skip-closures.manifest).
    Merge-gate integrity is the area''s stated priority #1, and this engine lets merge verifies skip infra members.'
  - '[FI2] factory-infra never mentions scripts/lib_lane_lock.sh (task 8624), now the single owner of the lane mutex, or the verify-host units (reify-merge-verify-trim.*, gc-worktree-targets.sh) installed
    by dark_factory''s laptop installer.'
  - '[FI2] subprojects.factory-infra has no stability_concerns key.'
  - '[LP1] known_gaps row ''reify-syntax''s transient pub use reify_ast::*'' has tracking: null and says it awaits a sweep ''with no numeric task id''. The removal is now filed as #8552 (pending, from carried
    fk-39797230491b), but the code comment in crates/reify-syntax/src/lib.rs still cites ''task η follow-up'' in prose form, which is a malformed cite under the TODO convention. The briefing should name
    #8552.'
  - '[LP1] subprojects.language-pipeline.stability_concerns is null, although reify-syntax had the largest churn in the area since the last review (ts_parser.rs 8,947→5,564 plus six submodules, new fault_diagnosis/backstop
    machinery for INV-SF-7).'
  - '[LP1] The briefing says nothing about reify-syntax''s LSP/tooling-facing services: keywords.rs (KEYWORDS, the rename gate''s source), lexical_context.rs and grammar_contract.rs. It also omits reify-ast''s
    shared traversal API (MemberDecl::child_scopes, for_each_direct_expr, Declaration::member_scopes, walk_all_member_bodies), which compiler lints, reify-eval-source and reify-lsp now depend on.'
  - '[LP1] The briefing does not mention ParseErrorKind (reify-ast parse_error.rs: Syntax / MemberContinuationAmbiguity / UnattributedFault mapped to DiagnosticCode). Carried fk-ddfdce77efbc (#8742, done)
    is resolved by it in this tree.'
  - '[LP1] The briefing does not mention how tree-sitter-reify builds: the parser is generated into OUT_DIR by build.rs, which shares logic with its test target through include!(build_support.rs), and needs
    the tree-sitter CLI on PATH. The exclude entry ''tree-sitter-reify/src/ — generated C parser output'' looks stale: in this tree src/ holds scanner.c and lib.rs, and parser.c is generated into OUT_DIR.'
  - '[LP1] key_scenarios has no string-literal / escape scenario, although spec §2.4 defines escapes and the parser handles them inconsistently (see findings).'
  - '[LP2] subprojects.language-pipeline has no stability_concerns key at all, although the brief asks the judge to read it.'
  - '[LP2] The briefing never mentions the new evaluation core crates (reify-eval-source, reify-eval-core, reify-eval-instances, reify-eval-solve, reify-eval-kind-checks), the old-evaluation-core hold (#10510,
    docs/notes/old-evaluation-core-hold.toml), or that reify-compiler now serves the new core''s second output through the #[doc(hidden)] pub source-unit mode (compile_source_unit, CompilationScope, SourceUnitNames).'
  - '[LP2] The key scenario ''Multi-module compilation via ModuleDag with topological ordering and cycle detection'' is stale. The program-level entry is now program.rs::compile_program / CompiledProgram
    (import tiers, re-homed diagnostics, std namespace NS-V1/NS-V2 fix-its, duplicate program fields), and the briefing names none of it, nor name_env (the NS-P1 name-environment policy point) or import_headers.'
  - '[LP2] Several carried language-pipeline findings appear resolved or re-anchored at this tree, so the synthesis should re-verify them rather than carry them. lib.rs has no `pub(crate) use X::*` globs
    and no src file opens with `use super::*;` (fk-6460b80f5442, fk-28fab6d836c8, fk-120b6255ec1c, fk-78d6c776ba64). The builtin catalogue moved from units.rs to builtin_families.rs (fk-bde20c8c3ed4; fk-eeebffcc4a83''s
    anchor is now builtin_families.rs::is_surface_producing_arg). resolve_binop moved to operator_typing.rs (fk-e187a67f4b32''s anchor).'
  - '[LP3] subprojects.language-pipeline.purpose says reify-runtime is ''commitment / priority-promotion policy only'', but priority_promotion.rs was deleted (#9211) and the same subproject''s key_decisions
    already says so. What remains is commitment.rs, Priority/traits_to_priority and an unused SequentialScheduler/NodeEvaluator/Task.'
  - '[LP3] The briefing never mentions crates/reify-foreign-module, a new crate since the last review (step-assembly-import C2/C3: header codec, module emitter, ForeignModuleProvider seam implemented by
    reify-step-import, not yet consumed by the compiler). what_working_means'' ''All tests pass for …'' crate list omits it.'
  - '[LP3] key_scenarios ''Builtin dispatch: migrated families (Parse, Analysis)'' and the key_decision ''has migrated only the α seed'' are stale: reify-builtins now also registers a Relation family (RelationKind,
    bound by reify-constraints relate_solve::residual_dispatch, #8830) and an EnginePostProcess group (#10891, dispatcher owned by #6944).'
  - '[LP3] The briefing is silent on reify-expr''s second evaluation mode. Under the new core''s round reader (making.rs, opening.rs, reader.rs, call_sites.rs, argument_origin.rs, scope_chain.rs) the evaluator
    evaluates every operand, makes instances through the store and tracks argument origins. It is also silent on reify-core''s new typed InstancePath and its text codec. No key_scenario or key_decision
    covers the old-core hold (#10510) as it bears on these kept crates.'
  - '[LP3] known_gaps lists #5023 as ''(deferred — confirm its flip trigger)''; #5023 is now pending.'
  - '[LP4] subprojects.language-pipeline is silent on the old-evaluation-core hold (#10510, docs/notes/old-evaluation-core-hold.toml) and on the new evaluation crates beside it (reify-eval-core, reify-eval-instances,
    reify-eval-solve, reify-eval-source, reify-eval-kind-checks). A reviewer cannot tell from the briefing that most of reify-eval''s engine files are held, or that work on them is thrown away.'
  - '[LP4] language-pipeline has no stability_concerns key at all, and its scenarios never mention the compute-target trampolines (compute_targets/, modal_ops, stdlib_inputs decode layer, persistent FEA
    cache) or the relate-solve. Those make up most of reify-eval''s unheld code and most of its churn since the last review.'
  - '[LP4] purpose says reify-runtime keeps ''commitment / priority-promotion policy only'', but key_decisions (correctly) says priority_promotion.rs was deleted by #9211; crates/reify-runtime/src holds
    only commitment.rs and lib.rs.'
  - '[LP4] known_gaps entry ''#5023 (deferred — confirm its flip trigger)'' for gating.rs is stale. #5023 is now a pending [MILESTONE], and its own amended text rules gating.rs and propagate_freshness_only
    DELETED (via #8699, which is cancelled), so the gap is mis-described as awaiting that phase.'
  - '[LP4] key_decisions still describe reify-syntax''s `pub use reify_ast::*` awaiting ''task η''; not verified here (outside this slice) but flagged as possibly stale.'
  - '[NC1] review/briefing.yaml says nothing about the new evaluation stack: reify-eval-core, reify-eval-instances, reify-eval-source, reify-eval-solve and reify-eval-kind-checks. language-pipeline''s purpose,
    what_working_means crate list, key_scenarios, key_decisions and known_gaps all describe only the old core. It should record that the new core is being built beside the held old core (#10510 hold), and
    that it has no production consumer yet because the session layer (#10551, pending) is the first. It should also state the core''s promises and where they live: the five eval-core-* skills, docs/evaluation-core-contract.md,
    and coverage.toml plus test_eval_core_store_validity_record.sh.'
  - '[NC1] The briefing convention ''A module that defines a helper covers that helper''s core behaviour with its own in-module test'' conflicts with how reify-eval-core is built. It has zero #[cfg(test)]
    in src, and every test drives the public Core seam (tests/eval_core, 92k lines), which is what the Tests stance prefers. The briefing should say which rule governs the new core.'
  - '[NC1] The briefing header still reads ''Last updated: 2026-09-29T00:00:00Z'', but the file was last committed on 2026-12-16.'
  - '[NC2] subprojects.language-pipeline never mentions the new evaluation stack: reify-eval-core, reify-eval-instances, reify-eval-source, reify-eval-solve and reify-eval-kind-checks (more than 40k source
    lines in this slice alone, all landed since the previous review). Its purpose, key_scenarios, what_working_means test list and key_decisions describe only the old engine (HAMT snapshots, unified DAG,
    Engine::edit_param).'
  - '[NC2] The briefing does not mention the old-evaluation-core hold (docs/notes/old-evaluation-core-hold.toml, holder #10510), which decides which language-pipeline files a review judges and where new
    work goes.'
  - '[NC2] known_gaps omits that the new core has no production consumer: every public entry of reify-eval-source and reify-eval-instances is G-allow''d to the session layer #10551 (pending). It also omits
    that the core refuses unbuilt forms loudly through failure.rs::Unbuilt, and that the instances corpus (crates/reify-eval-instances/tests/corpus with waiting.toml/built.toml) is the acceptance mechanism.
    Without these, a reviewer could read refusals as regressions.'
  - '[NC2] The briefing header says ''Last updated 2026-09-29''. The new-core PRDs (docs/prds/evaluation-core.md, instances-on-the-core.md, solve-on-the-core.md, geometry-on-the-core.md, fea-on-the-core.md)
    are not in references.'
  - '[CG1] subprojects.constraints-and-geometry has no stability_concerns key at all (the review brief directs seats to it); the slice''s churn since 0e60fa138d (solver.rs split into src/solver/{residual,derive,cost,floor,core,tradeoff,uniqueness},
    new mixed_solve/discrete_fallback routing, domain/hc4/interval/trust_region/linalg/dual_jacobian) is not reflected anywhere.'
  - '[CG1] purpose/key_decisions name three solvers (Nelder-Mead, SolveSpace, backtracking CP-SAT) but are silent on the fourth production path: DiscreteFirstFallback''s mixed route (CP-SAT enumerates discrete
    autos, DimensionalSolver solves the residual per leaf, docs/prds/v0_6/discrete-cost-minimisation.md §4.1/§4.3), and on the trust-region Gauss-Newton relate solve (relate_solve + trust_region + linalg)
    that serves `relate`.'
  - '[CG1] key_scenarios has no scenario for the relate/trust-region solve or for mixed discrete+continuous components, so neither is traced by default.'
  - '[CG1] conventions forbid tests that read a production source file and match substrings, yet reify-constraints/tests/adoption_ratchets.rs (engine reify_test_support::adoption_ratchet, PRD solver-crates-layering
    D15/D20/C9) counts needles such as `BinOp::Gt =>` under src/ and admits that a reordered `BinOp::Gt | BinOp::Ge =>` escapes it. The briefing should either name adoption ratchets as the sanctioned exception
    or the convention should be applied to them.'
  - '[CG1] The briefing never says that reify-geometry is a test-double crate (SingleKernelHolder plus the INV-GEO-5 lint host) and not a geometry layer; what_working_means lists it among crates whose tests
    must pass without that context.'
  - '[CG1] known_gaps/key_decisions are silent on the PRD-vs-code divergence for relation-row derivatives: geometry-algebra-solver-unification.md says finite differences only at the KernelQuery boundary,
    while relate_solve uses central differences for all relation rows.'
  - '[CG2] constraints-and-geometry.what_working_means says ''scripts/check-manifold-deps.sh preflights green — otherwise the kernel crates'' entire #[cfg(has_<dep>)] test surface is silently absent''.
    This has been stale since β₁ #8935 / β₂ #8936: an absent dep panics in reify_build_utils::require, and the adoption ratchet holds has_* reads in every kernel crate at 0. The preflight is now only the
    fast first failure.'
  - '[CG2] The briefing never mentions that reify-build-utils hosts the workspace-wide architecture gates (crate DAG/strata, INV-ARCH-1 module-SCC ratchet, feature-activation liveness, workspace-feature-union).
    It also says nothing about why they live there.'
  - '[CG2] The briefing is silent on the OCCT version split (system OCCT 7.8 linked, the 7.9.3 copy in /opt/reify-deps loaded transitively by gmsh) and on the kernel version-pin feature (KernelRegistration::version
    / reify.toml [kernels]). That is the gap the OCCT_KERNEL_VERSION defect fell into.'
  - '[CG2] key_decisions does not record the kernel-interface typed-seam redesign (docs/prds/v0_6/kernel-interface-typed-seam.md). Capabilities moved off the flat GeometryKernel trait into sub-traits (TopologyExtraction,
    MeshIngest, Voxelization, VoxelSurfacing, VolumeMeshing, OpHistory, MultiBody, …), reached through per-kernel accessors and no_kernel_capabilities!. That is now the main structure of every kernel impl
    in this slice.'
  - '[CG2] The remaining has_<dep> cfg reads outside the kernel crates (152 attribute gates, now tautologies) and the always-true OCCT_AVAILABLE/GMSH_AVAILABLE consts (about 540 references) are owned by
    β₃ #8957 / #11523, both pending. The briefing lists neither as a known gap.'
  - '[AN1] subprojects.analysis never mentions that reify-shell-extract also ships the DFM wall-thickness and feature-size measurements (min_wall_thickness, min_feature_size_measure). Their production consumer
    is reify-eval engine_constraints (measure_thickness_pair), a second reachability path outside the shell-extraction scenario.'
  - '[AN1] what_working_means calls reify-eval-fea-tests ''the proof of user reachability''. The crate''s own doc now splits it into engine-driven e2e files and seam-level files that call trampolines directly,
    at least 10 of them by grep. The briefing does not make that distinction, so a green suite overstates .ri reachability.'
  - '[AN1] known_gaps does not record the FDM R0 lumped-cooling input mismatch: mean per-bead deposition time is passed as inter-layer time. The ''R0 … golden-locked'' line in what_working_means therefore
    locks physics that is wrong in this respect.'
  - '[AN1] subprojects.analysis is silent on the force-density form-finding kernels'' split non-convergence contract (anchored Ok(converged=false) vs free Err) and on #8244''s CG-cap classifier being adopted
    at only two of the solve_cg callers.'
  - '[AN1] Several carried findings for this slice appear resolved on the pinned tree and should be re-verified by synthesis rather than carried forward: reify-mesh-morph stats.rs deleted and `pub fn morph`
    gone (fk-acc10f2161f6, fk-d632489a4c98); MpcRow fields private (fk-20c32882531a); TetSpatialIndex owns mesh and tol (fk-66ffd82ed984); shell primitives moved to elements/shell_frame.rs (fk-edde1bcefb9f);
    qoi.rs tests moved to tests/qoi.rs (fk-473bb6240e81); SampledField::flat_index_3d is the Regular3D layout home (fk-4ac205f76343); result.rs adopted shared wire primitives (fk-a0d2e755b215); reify-fdm
    crate doc rewritten (fk-f590a349dc61); solver-elastic tests/common/fea_harness.rs replaces the per-file copies (fk-95dd3ef3a20a).'
  - '[KM] kinematics-and-motion key_scenarios: ''gcode_import(file, dialect: ...) returns List<MotionProfile>'' is stale. #7327 amended the PRD (§7.2) and the code to return List<GcodeMotionSegment> of
    GcodeWaypoint (SI Length/Velocity).'
  - '[KM] kinematics-and-motion known_gaps: ''input_shape / input_shape_apply return the input profile unchanged; amplitude_sum/trailing_time/convolve_at consumed only by tests'' is half stale. trampoline::input_shape_value
    (the ComputeNode path) now convolves the command (convolve_at, trailing_time in production) and re-times the TOTS arm. Only the value-eval path input_shape::eval_input_shape still echoes (carried fk-691b37115ddf).
    The ''confirm a live task id'' placeholder is still unresolved.'
  - '[KM] kinematics-and-motion purpose says ''slicer G-code ingestion'', but reify-gcode accepts only the PRD §7.1 subset. Any other leading token (G28, G90/G91, G21, M106/M107, M140/M190: standard slicer
    preamble) is ParseErrorKind::UnknownCommand, which aborts the whole parse, and eval_gcode_import returns Undef. So unmodified slicer output does not import. The briefing should state the subset limit
    as a known gap. #11139 mentions a G90/G91 follow-up.'
  - '[KM] kinematics-and-motion is silent on the typed Joint (#8836, crates/reify-stdlib/src/joints/joint.rs), now the parse home for joint Maps, and on the four pending migration leaves #8839/#8840/#8844/#8847
    whose dead typed methods coexist with live string twins. It is also silent on direction typing: joint axes are Direction values, and a vec3 is a check error.'
  - '[KM] kinematics-and-motion is silent on crates/reify-stdlib/src/trajectory/marshal.rs (the Value-to-core boundary for simulate/TOTS) and on its placeholder mechanism model: every link is identity-transform
    prismatic-X, and every location has unit participation.'
  - '[KM] assemblies what_working_means lists only A-α and A-ε as landed. A-η #6621 (rotation_about / c2_about, crates/reify-stdlib/src/axis_line_rotation.rs) is done. known_gaps calls #6617/#6618 ''deferred'';
    both are now pending.'
  - '[KM] assemblies known_gaps says of the modal connection graph ''nothing landed''. Leaf γ #7163 (constrained-DOF *_stiffness params on kinematic.ri) landed 2026-10-09 with no consumer.'
  - '[TO] subprojects.tooling.purpose still describes ''an MCP server exposing read/write/navigation tools'' as part of the CLI''s toolset and lists `run/eval` without `fix`. `reify mcp-server` was deleted
    by task 6665 (bbfbc7dd29d). reify-mcp''s server and transport have no production consumer. The MCP endpoint agents actually reach is the GUI''s debug_server::handle_mcp plus mcp_context''s use of ToolRegistry.
    The key scenario ''An LLM reads/modifies designs via MCP'' and what_working_means ''MCP tools/list returns the advertised set'' should name the GUI endpoint.'
  - '[TO] key_scenario ''`reify build --out-dir` exports one STEP per product body ... `-o` dumps every body into one file'' is stale. Without -o, build runs the declarative `: Output`-occurrence driver
    (build_outputs_with_result; Phase-B product serialization disabled). A design with no `: Output` occurrence writes no file, and --out-dir only rebases relative occurrence paths.'
  - '[TO] key_scenario ''`reify test` counts Pass/Fail/Indeterminate and fails only on Fail'' and the conventions line ''`reify test` and default `check` exit 0 on Indeterminate'' are stale. TestResult::fails_run
    fails the run on Indeterminate unless the test carries @allow_indeterminate (#6793 done), and cmd_test now prints each test''s diagnostics.'
  - '[TO] The tooling subproject never mentions crates/reify-test-support, although the slice includes it. At about 38.5k lines it is the largest crate in the area and carries gate machinery, not just fixtures:
    the adoption_ratchet engine (a second ratchet engine beside tests/infra/adoption-ratchet.manifest), ptodo_cite_marker, tracing_hygiene, workspace_sweep, ignore_hygiene and the orphan_audit wrapper.
    The briefing has no purpose, scenario or stability concern for it.'
  - '[TO] known_gaps lists only #5973. It does not record that the LSP evaluates SolverFree (autos unresolved, relate blocks never verified) while `reify check` solves, so editor diagnostics can disagree
    with the CLI verdict on any design with `auto` or `relate`. driver-contract-implementation.md routes this to solver-driver-parity η.'
  - '[RA] subprojects.reify-audit.known_gaps lists ''PPRDSTATUS (PRD terminal-status drift) detector'' as tracked by #6346, but #6346 is done (its scope was carried by #6932, merged bf906d1c1187), and pprdstatus.rs
    is a DETECTORS row with a wired escalation consumer (scripts/pprdstatus-escalate.py). docs/legibility/design-invariants.md''s census row ''PRD terminal-status markers | PPRDSTATUS (#6346) | chartered''
    is equally stale.'
  - '[RA] The briefing is silent on most of the crate''s surface. Its key_scenarios cover only P1, P5 and PTODO. It never mentions the --pre-done landing gate, a done-flip refusal running inside fused-memory''s
    write lock under a 30 s budget and the highest-stakes path in the crate. It also never mentions POLDCORE (the old-core hold detector), PLINECITE''s merge-gated ledger ratchet, PDIAG, PDOCCOVER, PDCHECK
    or PCITE with their committed baselines and the ratchet_ledger regenerators, or the get_statuses status source that replaced direct task-store reads.'
  - '[RA] purpose says the crate ''writes per-run JSON under data/audit-runs/''. The binary writes the findings array to stderr; nothing in crates/reify-audit/src references data/audit-runs, which the /audit
    skill writes.'
  - '[RA] what_working_means says findings ''never flip task status'' and match severity routing, but it states no expectation about vacuous runs. An empty task corpus, an unreachable git and an unavailable
    status source are now first-class outcomes with breadcrumbs, refusals and exit 255, and a durable expectation that ''no detector reads a degraded input as clean'' would belong there.'
  - '[GUI1] subprojects.gui.known_gaps[2] tracks ''#6352 (pending)'', but #6352 is done. The gap it still describes (debug/MCP engine closures bypass the eval queue) is owned by #8954, which is pending
    and held behind holder #10937 since Leo''s 2026-12-02 ruling. The briefing names neither.'
  - '[GUI1] subprojects.gui.key_scenarios says only that ''REIFY_DEBUG=1 opens the debug MCP listener''. It does not mention that since task 9730 the Start view''s Debug mode starts the same server at runtime
    (DebugServerSlot/set_mode), or that a sidecar spawned then gets the reify_* write tools under bypassPermissions. That ships a concurrent AI writer, which every ''serial-debug-ops'' justification in
    debug_server/debug_protocol rules out.'
  - '[GUI1] subprojects.gui never mentions the launcher/Start view modes (Design/Assistant/Debug, launch_mode.rs), the Recent list (recent_files.rs), the bundled CLI subcommand `reify-gui cli` (command_line.rs,
    bundled_cli.rs), AppImage launch-directory recovery (appimage_launch_dir.rs) or the sidecar''s Node interpreter preflight (sidecar_runtime.rs). All of them are new backend modules since the last review.'
  - '[GUI1] The key_decisions sandbox entry does not say that the sidecar runs claude with --permission-mode bypassPermissions, so the permission-prompt chain is inert. It also omits the unverified premise
    in claudeArgs.ts that --allowed-tools restricts the toolset.'
  - '[GUI2] subprojects.gui.key_decisions (launch scripts): says ''gui/test/visual/lib_e2e_smoke.sh still carries its own copy''. The file now sources scripts/lib_gui_launch.sh (#7273), calls gui_launch_env_pin,
    and leaves vite/reify-gui reaping to run-gui-dev.sh''s trap. The only function it defines is resolve_port. The claim is stale.'
  - '[GUI2] subprojects.gui is silent on the launcher / Start view (alpha-spine beta: app/launcherActions.ts, stores/launcherStore.ts, panels/StartView.tsx, set_mode, Recent, E_GUI_* launch codes, abandonable
    document attempts). what_working_means still says ''The app launches to app-layout''; with no file the app now launches to the Start view. No key_scenario covers open/new/abandon from the Start view
    or the debug-mode adoption at launch.'
  - '[GUI2] subprojects.gui is silent on gui/src/editor/reify.grammar, the 2219-line Lezer mirror of the tree-sitter grammar, and on its parity gate (reifyGrammarCorpus tests and the expected-clean ledger).
    It is a second grammar that must track the language and belongs in key_decisions.'
  - '[GUI2] subprojects.gui has no stability_concerns key at all (null), while the frontend LSP document lifecycle (lspDocumentSession, Editor file-switch/rename sinks) and the open funnel''s abandon path
    are measurably fragile areas.'
  - '[GUI2] subprojects.gui.known_gaps does not mention that the gui/test/visual e2e smokes (test:smoke:* in gui/package.json) are not run by the merge gate; only their .test.ts predicate modules run under
    vitest.'
  trigger_chain:
    form: final
    task_ids:
    - 12432
    - 12433
    superseded:
    - 9242
    reason: 'committed at once: this run filed all its mechanical tasks; the 67 structural findings went to a separate deliberation session whose tasks will carry the keys, not x_finding_run, so they are
      outside this gate''s measure'
  phase1_summary:
  - 'Tests and lint NOT re-run (Leo''s ruling); cited instead: merge-role test --scope all --profile both PASS (run 1797574487-984791-2914820764, 73 min), offline test PASS (1797576118-276125-1906814559),
    merge-role lint PASS x2 (1797573556-4079283-117110490, 1797597082-105639-2613732137), all at head d5304700ef6'
  - 'Type-check: configured no-op (clippy in lint is the superset)'
  - 'Smoke: 10/11 passed; warm-lane HEADROOM inconclusive (audit resolved no pool from the pinned lane), not a code failure'
  phase2_summary:
  - 'Scope: full minus 50 held files; 17 judge slices (16 workflow + 1 extra for 7 small new crates), each followed by an adversarial verifier (sonnet): 0 refuted'
  - 'Carry set 455: 217 present, 34 moved, 204 gone (4 of them re-observed by a judge and reopened); 14 new findings merged into carried keys'
  - 'New: 145 findings (incl. 2 same-anchor merges)'
  phase3_summary:
  - 'Correctness defects (contract §6, filed one each): 12 created #12404-#12415, 1 combined into #6870, 1 already owned by #7440 (step 2)'
  - 'Mechanical bundles by crate (Leo''s ruling): 12 tasks #12420-#12431 carrying 116 keys'
  - 'Step 2 same-cost hits stamped: #6676, #12367, #7867, #11163, #7440, #9460, #10312'
  - 'Already owned by live tasks (step 1a): 170 carried findings'
  - 'Structural: 67 open, handed to the Fable /team session (session-reify-252034); 27 findings on held files left open, not re-filed'
  - 'Old-core hold: 5 hold edges added on #10510 (POLDCORE)'
  - 'Trigger chain: final form #12432 (completion gate) -> #12433 (human gate); superseded #9242; esc-9242-1 resolved ''ran as review-reify-20261218'''
```

## Review complete: full (held old-core files skipped) — review-reify-20261218
as_of d5304700ef · since 0e60fa138d · mode full

### Phase 1

- Tests and lint NOT re-run (Leo's ruling); cited instead: merge-role test --scope all --profile both PASS (run 1797574487-984791-2914820764, 73 min), offline test PASS (1797576118-276125-1906814559), merge-role lint PASS x2 (1797573556-4079283-117110490, 1797597082-105639-2613732137), all at head d5304700ef6
- Type-check: configured no-op (clippy in lint is the superset)
- Smoke: 10/11 passed; warm-lane HEADROOM inconclusive (audit resolved no pool from the pinned lane), not a code failure

### Phase 2

- Scope: full minus 50 held files; 17 judge slices (16 workflow + 1 extra for 7 small new crates), each followed by an adversarial verifier (sonnet): 0 refuted
- Carry set 455: 217 present, 34 moved, 204 gone (4 of them re-observed by a judge and reopened); 14 new findings merged into carried keys
- New: 145 findings (incl. 2 same-anchor merges)
- Live findings: 36 high · 187 medium · 177 low — by lens: h11: 87, h10: 51, comments: 45, h12: 44, tests: 29, h3: 20, h14: 17, h1: 16, kind:defect: 15, h9: 14, h6: 12, h7: 11, h4: 7, h13: 7, inv-sf-3: 5, inv-nothing-vacuous-and-unowned: 4, inv-sf-1: 4, inv-sf-5: 3, inv-pd-2: 2, h5: 1, h8: 1, kind:dead-code: 1, inv-pd-1: 1, h2: 1, inv-sf-6: 1, inv-sf-2: 1
- Dispositions: filed: 306, fixed: 200, open: 94
- Fixed since the last run: 200 (keys in the table, disposition `fixed:d5304700ef…`)
- Briefing defects: 101 (method.extra.briefing_defects)

### Phase 3

- Correctness defects (contract §6, filed one each): 12 created #12404-#12415, 1 combined into #6870, 1 already owned by #7440 (step 2)
- Mechanical bundles by crate (Leo's ruling): 12 tasks #12420-#12431 carrying 116 keys
- Step 2 same-cost hits stamped: #6676, #12367, #7867, #11163, #7440, #9460, #10312
- Already owned by live tasks (step 1a): 170 carried findings
- Structural: 67 open, handed to the Fable /team session (session-reify-252034); 27 findings on held files left open, not re-filed
- Old-core hold: 5 hold edges added on #10510 (POLDCORE)
- Trigger chain: final form #12432 (completion gate) -> #12433 (human gate); superseded #9242; esc-9242-1 resolved 'ran as review-reify-20261218'

## Findings

| display_id | key | area | anchor | tags | severity | class | verdict | disposition |
|---|---|---|---|---|---|---|---|---|
| R1 | fk-cf610e43d544 | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline | h7, h3, h1 | high | structural | confirmed | filed:8988 |
| R2 | fk-3f6ee7ecd393 | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline | h3, h4, h2, h12, comments | high | structural | confirmed | filed:9118 |
| R3 | fk-34754bed8353 | analysis | crates/reify-eval/src/modal_ops.rs::read_scalar_si | h10, h11, h12 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R4 | fk-38811e6f7300 | analysis | crates/reify-stdlib/src/dynamics/eval.rs::closed_chain_inverse_dynamics | h11, h1, h4, comments | high | structural | confirmed | filed:8845 |
| R5 | fk-88643a4cc993 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::check | h7, h10, h5 | high | structural | confirmed | filed:9017 |
| R6 | fk-e9cceaaac89a | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::replace_superseded_constraint_diagnostics | h12, h11, h10 | high | mechanical | weakened | open |
| R7 | fk-59c46755d24c | constraints-and-geometry | crates/reify-eval/src/topology_selectors.rs::parse_flat_number_object | h12, h11, tests | high | mechanical | confirmed | filed:8976 |
| R8 | fk-ba1ea4167dbe | constraints-and-geometry | crates/reify-kernel-occt/src/lib.rs::OcctKernel.execute | h10, h3, h1, h2 | high | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R9 | fk-45720632d5bd | constraints-and-geometry | crates/reify-kernel-occt/src/register.rs::OCCT_KERNEL_VERSION | kind:defect, h11, h1, tests | high | mechanical | confirmed | filed:7440 |
| R10 | fk-ce79499430e2 | factory-infra | crates/reify-build-utils/src/lib.rs::NativeDep | h11, h12, comments, h10 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R11 | fk-d75787147427 | factory-infra | scripts/prd-capability-check.py::run_probe | h12, h10, h11 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R12 | fk-1922380bc3aa | factory-infra | scripts/prd-decompose-verify.py::bind_premises | h10, h3 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R13 | fk-507b17f8adc7 | factory-infra | scripts/verify.sh | h12, tests, h3, h9 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R14 | fk-53a9afc0d2b9 | factory-infra | tests/infra/test_harness_kloc_cap.sh | h6, h9, tests, comments, h13 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R15 | fk-902a5ad9889e | factory-infra | tests/infra/test_nextest_slow_priority.sh::_role_wall_secs | h12, tests, h11, h7 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R16 | fk-1417bf006761 | factory-infra | tests/infra/test_slot_timeout_marker.sh | h12, h6, h9, h14, comments | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R17 | fk-56ab10717af1 | gui | gui/sidecar/src/streamEvents.ts::mapStreamEvent | kind:defect, kind:critical-path, tests, h1 | high | mechanical | confirmed | filed:12413 |
| R18 | fk-05311be442e6 | gui | gui/src-tauri/src/engine.rs | h14, h9, h6, tests | high | structural | confirmed | filed:8941 |
| R19 | fk-2be83576bc8b | gui | gui/src/App.tsx::App | h11, h10, tests | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R20 | fk-252aa009dcdc | gui | gui/src/App.tsx::App | tests, h9, h7 | high | mechanical | confirmed | filed:9077 |
| R21 | fk-f8341b03985e | gui | gui/src/editor/Editor.tsx::Editor | kind:defect, kind:deep-read, h10, h11 | high | mechanical | confirmed | filed:12414 |
| R22 | fk-67feaf8cc7e2 | gui | gui/src/stores/claudeStore.ts::createClaudeStore | h11, h10, tests, kind:critical-path | high | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R23 | fk-14c3de3a675c | kinematics-and-motion | crates/reify-stdlib/src/loop_closure.rs::value_for_joint | h11, h12, h3, comments | high | mechanical | confirmed | filed:8840 |
| R24 | fk-6a6bbd16da97 | kinematics-and-motion | crates/reify-stdlib/src/mechanism.rs::make_loop_closure_record | h12, h10, h11, h7 | high | mechanical | confirmed | filed:8837 |
| R25 | fk-337e4f0bcfa9 | kinematics-and-motion | crates/reify-stdlib/src/snapshot.rs::eval_snapshot | h11, h10, comments | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R26 | fk-f584626a8627 | kinematics-and-motion | crates/reify-stdlib/src/snapshot.rs::value_for | h11, tests, comments | high | mechanical | confirmed | filed:8840 |
| R27 | fk-4531a4fb1769 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/marshal.rs::value_to_modal_model | kind:defect, h10, h1, tests, kind:critical-path | high | mechanical | confirmed | filed:12411 |
| R28 | fk-7bfe957c7f09 | language-pipeline | crates/reify-compiler/src/datum_projection.rs::datum_projection_result_type | h11, h10, kind:static-runtime-drift | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R29 | fk-0bdf9598b402 | language-pipeline | crates/reify-compiler/src/entity.rs::compile_entity | h11, h5, h10, comments | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R30 | fk-cc0c02b0896b | language-pipeline | crates/reify-compiler/src/entity.rs::compile_entity | kind:defect, inv-sf-3, h10, kind:deep-read | high | mechanical | confirmed | filed:12406 |
| R31 | fk-5a6c2aff4589 | language-pipeline | crates/reify-compiler/src/expr.rs::compile_expr_guarded_with_expected_inner | h1, h10, h11 | high | mechanical | confirmed | filed:8898 |
| R32 | fk-5614064dc90d | language-pipeline | crates/reify-compiler/src/geometry_query_hoist.rs::hoist_queries_in_expr | kind:defect, h1, h12, tests, kind:deep-read | high | mechanical | confirmed | filed:12407 |
| R33 | fk-28fab6d836c8 | language-pipeline | crates/reify-compiler/src/lib.rs | h13, h9, h7 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R34 | fk-f8cb4ed96ae8 | language-pipeline | crates/reify-core/src/units.rs::ri_compound_unit_expr | inv-SF-7, inv-SF-5, h10, kind:convention | high | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R35 | fk-d1ebb866f47b | language-pipeline | crates/reify-eval/src/cell_commit.rs::commit_cell_result | h10, inv-1, h11 | high | mechanical | weakened | open |
| R36 | fk-3ee0f9a51f25 | language-pipeline | crates/reify-eval/src/cell_eval_ctx.rs::cell_eval_ctx | h10, h11, comments, tests | high | mechanical | confirmed | open |
| R37 | fk-5a5387d1ab91 | language-pipeline | crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline | h4, h2, comments, kind:deep-read | high | mechanical | confirmed | filed:12422 |
| R38 | fk-23c462ee8918 | language-pipeline | crates/reify-eval/src/engine_admin.rs::propagate_freshness_only | h6 | high | mechanical | confirmed | open |
| R39 | fk-f7e4716af878 | language-pipeline | crates/reify-eval/src/engine_build.rs::build_with_geometry_output | h11, h3, h10 | high | mechanical | confirmed | filed:9159 |
| R40 | fk-53997e96ef7c | language-pipeline | crates/reify-eval/src/engine_build.rs::execute_realization_ops | h4, h2, h6, comments | high | structural | confirmed | open |
| R41 | fk-263246810f8f | language-pipeline | crates/reify-eval/src/engine_edit.rs::edit_param | h4, h5, h2, comments | high | mechanical | confirmed | open |
| R42 | fk-8dd6a16ea574 | language-pipeline | crates/reify-eval/src/engine_edit.rs::edit_source | h11, h6, h10, kind:dead-parity-twin | high | mechanical | confirmed | open |
| R43 | fk-3ca766d13afa | language-pipeline | crates/reify-eval/src/engine_eval.rs::Engine.eval_cached | h11, h3, h4 | high | mechanical | confirmed | filed:8867 |
| R44 | fk-5534150bb053 | language-pipeline | crates/reify-eval/src/engine_eval.rs::Engine.evaluate_let_bindings | h11, h4, h12 | high | mechanical | confirmed | filed:8864 |
| R45 | fk-800d61acd5d0 | language-pipeline | crates/reify-eval/src/lib.rs::Engine | h13, h9, h5, h11, kind:god-struct | high | mechanical | confirmed | open |
| R46 | fk-32d11c0fd0ab | language-pipeline | crates/reify-eval/src/lib.rs::eval_ctx_with_meta | h10, h11 | high | mechanical | confirmed | filed:8871 |
| R47 | fk-6f316376a4ba | language-pipeline | crates/reify-eval/src/unfold.rs | h11, h10, kind:parallel-path | high | mechanical | confirmed | filed:8864 |
| R48 | fk-be87290e126e | language-pipeline | crates/reify-expr/src/lib.rs::eval_expr | h11, h3, comments, tests | high | mechanical | confirmed | filed:8896 |
| R49 | fk-74a6ca7f783f | language-pipeline | crates/reify-expr/src/lib.rs::eval_expr | kind:defect, h10, kind:deep-read, kind:coverage, inv-sf-2 | high | mechanical | confirmed | filed:12408 |
| R50 | fk-047cb467bd07 | language-pipeline | crates/reify-ir/src/geometry.rs::GeometryKernel | h9, h10, tests | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R51 | fk-875f93adf694 | language-pipeline | crates/reify-syntax/src/ts_parser.rs::Lowering.lower_string_literal | kind:defect, inv-sf-7, h11, kind:convention | high | mechanical | confirmed | filed:12404 |
| R52 | fk-4266f4222b24 | reify-audit | crates/reify-audit/src/jcodemunch_client.rs::filter_refs_to_file | h1, tests, kind:critical-path | high | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R53 | fk-fcc62c3f3ba5 | reify-audit | crates/reify-audit/src/model.rs::AuditContext | h1, h5, kind:dead-interface | high | structural | confirmed | open |
| R54 | fk-366335a64457 | reify-audit | crates/reify-audit/src/model.rs::Finding | h12, h1, h11, tests | high | mechanical | confirmed | filed:12426 |
| R55 | fk-f5264d76e3ad | tooling | crates/reify-cli/src/mcp_context.rs::CliToolContext | h11, h10, h1 | high | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R56 | fk-8cd376f72fca | analysis | crates/reify-compute-contract/src/dispatch.rs::StructuredComputeDetail | h9, h1, h6 | medium | mechanical | weakened | filed:9004 |
| R57 | fk-7d4f2be7b634 | analysis | crates/reify-eval/src/compute_persist.rs::persistent_lookup | h12, h11, h3 | medium | mechanical | confirmed | filed:8994 |
| R58 | fk-b683dbb8c87b | analysis | crates/reify-eval/src/compute_targets/as_printed_material.rs::as_printed_material_r_fast_trampoline | inv-sf-3, inv-sf-1, h10, kind:deep-read | medium | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R59 | fk-a804f8218ad6 | analysis | crates/reify-eval/src/compute_targets/as_printed_material_r0.rs::as_printed_material_r0_trampoline | tests, h1, kind:critical-path | medium | structural | confirmed | open |
| R60 | fk-cee09de8be7a | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::SOLVER_MAX_ITER | h11, h10, h12 | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R61 | fk-9facd9401295 | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::solve_cantilever_fea | tests, h4, h9, comments | medium | mechanical | confirmed | filed:9094 |
| R62 | fk-b5dc0cd8ec92 | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::value_from_elastic_result | h11, h10, inv-2 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R63 | fk-6e78ea52b691 | analysis | crates/reify-eval/src/compute_targets/mod.rs::register_compute_fns | h9, h6, h11 | medium | mechanical | confirmed | filed:9008 |
| R64 | fk-e088a6e9caaa | analysis | crates/reify-eval/src/compute_targets/multi_case.rs::solve_multi_case_trampoline | kind:defect, h10, inv-sf-6 | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R65 | fk-34bddf1fcbce | analysis | crates/reify-eval/src/engine_compute.rs::run_compute_dispatch | h3, h12, h11 | medium | mechanical | confirmed | filed:8994 |
| R66 | fk-7687550ec80f | analysis | crates/reify-eval/src/modal_ops.rs | h14, h6, tests, h13 | medium | structural | confirmed | filed:9120 |
| R67 | fk-603bbbab0515 | analysis | crates/reify-eval/src/modal_ops.rs::build_beam_mesh | h11, h1 | medium | mechanical | confirmed | filed:9121 |
| R68 | fk-340a2cbd265b | analysis | crates/reify-eval/src/modal_ops.rs::degenerate_modal_result | h11, h1, inv-2 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R69 | fk-cecdff4f1373 | analysis | crates/reify-eval/src/modal_ops.rs::promote_beam_mesh_to_p2 | h1, tests, h9 | medium | mechanical | confirmed | filed:9089 |
| R70 | fk-6d119487b4f1 | analysis | crates/reify-eval/src/modal_ops.rs::resolve_location_value | inv-sf-3, h1, tests, kind:critical-path | medium | structural | weakened | filed:9296 |
| R71 | fk-9082d3765668 | analysis | crates/reify-eval/src/modal_ops.rs::run_mechanism_modal | h12, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R72 | fk-20b195b3fbd2 | analysis | crates/reify-fdm/src/r0.rs::aggregate | kind:defect, h1 | medium | mechanical | confirmed | filed:12410 |
| R73 | fk-93b2231fc068 | analysis | crates/reify-fdm/src/toolpath.rs::parse_prusaslicer_gcode | h12, h11, kind:convention | medium | mechanical | confirmed | filed:12420 |
| R74 | fk-d632489a4c98 | analysis | crates/reify-mesh-morph/src/lib.rs::morph | h1, tests | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R75 | fk-acc10f2161f6 | analysis | crates/reify-mesh-morph/src/stats.rs::snapshot | h1, h11, h7 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R76 | fk-4ac205f76343 | analysis | crates/reify-shell-extract/src/medial.rs::sample_at_index | h11, h13, h10, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R77 | fk-90433ba69658 | analysis | crates/reify-shell-extract/src/mid_surface.rs::extract_mid_surface | h10, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R78 | fk-756b94f946c0 | analysis | crates/reify-shell-extract/src/partition.rs::partition_body | h6, kind:critical-path, kind:convention | medium | structural | confirmed | filed:6371 |
| R79 | fk-19d1371b2584 | analysis | crates/reify-solver-elastic/src/diagnostics.rs::cg_cap_failure | h10, h11 | medium | mechanical | confirmed | filed:12420 |
| R80 | fk-c7af88797b19 | analysis | crates/reify-solver-elastic/src/elements/shell_frame.rs::build_shell_frame | h9, h13 | medium | mechanical | confirmed | filed:12420 |
| R81 | fk-1af0df9acc81 | analysis | crates/reify-solver-elastic/src/form_find.rs::FormFindSolve | h10, h1 | medium | structural | confirmed | open |
| R82 | fk-63218ffb51cd | analysis | crates/reify-solver-elastic/src/form_find.rs::form_find_anchored_surfaces | h11, h10, h3 | medium | mechanical | weakened | filed:12420 |
| R83 | fk-e653f30b14df | analysis | crates/reify-solver-elastic/src/geometric_stiffness/stubs.rs::geometric_element_stiffness_shell | inv-sf-5, h1, h6, kind:stub | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R84 | fk-8f79315fc7e8 | analysis | crates/reify-solver-elastic/src/membrane_load.rs::membrane_load_analysis | h11, h3 | medium | mechanical | confirmed | filed:8626 |
| R85 | fk-20c32882531a | analysis | crates/reify-solver-elastic/src/mpc.rs::MpcRow | h10, h1, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R86 | fk-bc1e40784fe0 | analysis | crates/reify-solver-elastic/src/shell_assembly.rs::degenerate_stiffness_core | h11, h3, h4 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R87 | fk-da538013331f | analysis | crates/reify-stdlib/src/analysis.rs::compute_stress_invariants_3x3 | h10, h11 | medium | mechanical | confirmed | filed:8705 |
| R88 | fk-dc44c395ee01 | analysis | crates/reify-stdlib/src/dynamics/eval.rs::make_mass_properties | h11, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R89 | fk-e981f6ab122c | analysis | crates/reify-stdlib/src/fea/combine.rs::diagnose | h10, h11, h7 | medium | mechanical | confirmed | filed:8893 |
| R90 | fk-25c46b3f4c72 | analysis | slug:dangling-plan-json-and-stale-line-pointers | comments, h13 | medium | mechanical | confirmed | filed:9128 |
| R91 | fk-98a6b0d91a7f | assemblies | crates/reify-compiler/src/connect.rs::compile_connection | h12, h11, kind:cross-module | medium | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R92 | fk-e30c10d74c04 | assemblies | crates/reify-compiler/src/forall_elaborate.rs::elaborate_forall_connect | h10, inv-SF-3, kind:critical-path | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R93 | fk-68442f3e3530 | assemblies | crates/reify-compiler/src/port_path.rs::parse_root | h10, kind:defect | medium | mechanical | confirmed | filed:9186 |
| R94 | fk-0c91be06d188 | constraints-and-geometry | crates/reify-constraints/src/dual_jacobian.rs::residual_jacobian | h1, h6, h11, kind:cross-module, kind:convention | medium | structural | confirmed | open |
| R95 | fk-7fbe91c20e82 | constraints-and-geometry | crates/reify-constraints/src/registry.rs::SolverRegistry | comments, h4, h2 | medium | mechanical | weakened | filed:9134 |
| R96 | fk-45c54d189935 | constraints-and-geometry | crates/reify-constraints/src/relate_solve.rs::residual_dispatch | h12, h11, h10 | medium | mechanical | confirmed | filed:12421 |
| R97 | fk-b4af214cc9fe | constraints-and-geometry | crates/reify-constraints/src/solvespace.rs::SystemBuilder | h11, h10 | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R98 | fk-80c2f82c17d6 | constraints-and-geometry | crates/reify-eval/src/dispatcher.rs::dispatch | h3, h11, h12 | medium | mechanical | confirmed | filed:8998 |
| R99 | fk-c944ff1a913b | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.check | h7, h5 | medium | mechanical | confirmed | filed:9017 |
| R100 | fk-083c497dc973 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.collect_active_constraints | h11, h10 | medium | mechanical | weakened | filed:9029 |
| R101 | fk-d98e178717e6 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.has_repr_capable_kernel | h12, h3, h10 | medium | mechanical | confirmed | filed:8992 |
| R102 | fk-07c78c4ca710 | constraints-and-geometry | crates/reify-eval/src/geometry_ops.rs::try_eval_topology_selector | h11, h12, h3 | medium | mechanical | confirmed | filed:6944 |
| R103 | fk-e984283444b1 | constraints-and-geometry | crates/reify-eval/src/geometry_ops/tests.rs | tests, h9, h14 | medium | structural | weakened | filed:8751 |
| R104 | fk-ca97659733e9 | constraints-and-geometry | crates/reify-eval/src/relate_solve.rs::is_motion_joint_cell_type | h12, h11, h3 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R105 | fk-0375628ba585 | constraints-and-geometry | crates/reify-eval/src/selector_vocabulary_v2.rs::extremal_by_bbox | h12, h11, h9 | medium | mechanical | confirmed | filed:8976 |
| R106 | fk-e5147ccf3fd9 | constraints-and-geometry | crates/reify-eval/src/sweep_classifier.rs::classify_swept_body | kind:defect, h1, h11 | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R107 | fk-e5a129d3cc24 | constraints-and-geometry | crates/reify-eval/src/tolerance_combine.rs::conforms_to_trait | h11, h1, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R108 | fk-925d0004d647 | constraints-and-geometry | crates/reify-eval/src/tolerance_combine.rs::realization_belongs_to | h12, h11, tests | medium | mechanical | weakened | filed:9020 |
| R109 | fk-03a95234280e | constraints-and-geometry | crates/reify-geometry/src/lib.rs | h9, h1, h6, kind:cross-module | medium | structural | confirmed | open |
| R110 | fk-ef5f5da8f729 | constraints-and-geometry | crates/reify-geometry/src/lib.rs::SingleKernelHolder | h10, h1, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R111 | fk-e6a266a72f41 | constraints-and-geometry | crates/reify-kernel-fidget/src/kernel.rs::FidgetKernel | h10, tests | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R112 | fk-92d313d2986f | constraints-and-geometry | crates/reify-kernel-gmsh/src/init.rs::lock | h10, h11, h7 | medium | mechanical | weakened | filed:12421 |
| R113 | fk-c23fa8fef28c | constraints-and-geometry | crates/reify-kernel-manifold/src/kernel.rs::ManifoldKernel.query | h1, h11, h10, kind:cross-module | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R114 | fk-be71e46c3dd5 | constraints-and-geometry | crates/reify-kernel-occt/cpp/occt_wrapper.cpp | h14, h13, comments | medium | structural | confirmed | open |
| R115 | fk-df9654204d4a | constraints-and-geometry | crates/reify-kernel-occt/src/execute.rs::execute_with_history | h11, tests | medium | structural | confirmed | open |
| R116 | fk-e6bdef1ef0ae | constraints-and-geometry | crates/reify-kernel-occt/src/handle.rs::OcctKernelHandle | h10, h11, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R117 | fk-9eb90a5a82ff | constraints-and-geometry | crates/reify-kernel-occt/src/handle.rs::OcctRequest | h3, h9, h14 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R118 | fk-d9cc4b340a69 | constraints-and-geometry | crates/reify-kernel-occt/src/lib.rs::OcctKernel | h11, h4 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R119 | fk-030602c2fd62 | constraints-and-geometry | crates/reify-kernel-occt/src/lib.rs::OcctKernel.query | h12, h11, h9 | medium | mechanical | weakened | filed:8976 |
| R120 | fk-10c48f52f01c | constraints-and-geometry | crates/reify-kernel-occt/src/lib.rs::tests | tests, h11, h14 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R121 | fk-107e28de9029 | constraints-and-geometry | crates/reify-kernel-occt/src/stubs.rs::OcctKernel | h10, tests, h6 | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R122 | fk-6a9547d3d171 | constraints-and-geometry | crates/reify-kernel-openvdb/src/ingest.rs::KNOWN_UNITS | h12, h10, kind:defect | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R123 | fk-6f62eda7648d | constraints-and-geometry | crates/reify-kernel-openvdb/src/kernel_real.rs::apply_rigid_transform_to_mesh | h10, kind:defect, comments | medium | structural | confirmed | open |
| R124 | fk-17a5194418da | constraints-and-geometry | crates/reify-kernel-openvdb/src/register.rs::openvdb_capability_descriptor | h1, inv-sf-5, h10, kind:critical-path | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R125 | fk-7e3c3d10ae46 | constraints-and-geometry | crates/reify-stdlib/src/geometry.rs::diagnose | h10, h3, h11, comments | medium | mechanical | confirmed | filed:8891 |
| R126 | fk-f9797f4c60b0 | constraints-and-geometry | crates/reify-stdlib/src/geometry.rs::eval_geometry | h14, h4, tests, h6, kind:deep-read | medium | structural | confirmed | open |
| R127 | fk-76e1dc7c434e | constraints-and-geometry | crates/reify-stdlib/src/lib.rs | h3, h10, h11 | medium | mechanical | confirmed | filed:8895 |
| R128 | fk-7bfc9a5014e2 | constraints-and-geometry | crates/reify-stdlib/src/sweep.rs::driving_joint_kind | h12, h11 | medium | mechanical | confirmed | filed:8843 |
| R129 | fk-e90cf61da43a | constraints-and-geometry | slug:constraint-geometry-comment-drift | comments, h1 | medium | mechanical | confirmed | filed:9133 |
| R130 | fk-e05e85e98f91 | factory-infra | .cargo/run-with-occt.sh | h11, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R131 | fk-765ff49d2de5 | factory-infra | crates/reify-build-utils/src/lib.rs::find | h11, h10, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R132 | fk-638f0a64b948 | factory-infra | hooks/main-gate-lib.sh::main_gate_mark | h10, h7 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R133 | fk-0497ab17e729 | factory-infra | scripts/await-merge-landing.py::MergeStatusClient | h11, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R134 | fk-f34f07d2dde4 | factory-infra | scripts/prd-capability-check.py::evaluate | tests, h7, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R135 | fk-6a006c36a78d | factory-infra | scripts/prd-decompose-verify.mjs::runWorkflow | h1, tests, h12 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R136 | fk-bf4e8bbb7dda | factory-infra | scripts/prd-decompose-verify.py::_BLOCKING_VERDICTS | h11, h1, h12 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R137 | fk-3cf4b09d4b1a | factory-infra | scripts/refresh-warm-base.sh | h10, h1 | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R138 | fk-c3ea456a9a23 | factory-infra | scripts/reify_verify/__init__.py | h13, kind:deep-read, comments | medium | mechanical | confirmed | filed:12423 |
| R139 | fk-f2755196d7f3 | factory-infra | scripts/reify_verify/scope.py::resolve_scope | h10, h11, kind:critical-path | medium | mechanical | confirmed | filed:9194 |
| R140 | fk-5f3dcd2ae885 | factory-infra | scripts/seed-warm-lane.sh | comments, h13 | medium | mechanical | weakened | filed:9124 |
| R141 | fk-60aa699ea8ce | factory-infra | scripts/seed-warm-lane.sh | h7, h11, h10 | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R142 | fk-3d9c0153c359 | factory-infra | scripts/seed-warm-lane.sh::_sidecar_path | h11, h10 | medium | structural | confirmed | filed:9317 |
| R143 | fk-fc5ee820d36e | factory-infra | scripts/verify-pipeline-guard.sh::derive_plan_paths | h12, h10, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R144 | fk-8c68164d0151 | factory-infra | scripts/verify.sh | comments, h13, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R145 | fk-b072e820e926 | factory-infra | scripts/verify.sh::add_test_passes | h11, h4 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R146 | fk-03d27a868cfd | factory-infra | scripts/verify.sh::emit_nextest_pass | h3, h12, h11 | medium | mechanical | confirmed | filed:12423 |
| R147 | fk-912fa2bf5921 | factory-infra | scripts/warm-lane-audit.sh | h10, comments | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R148 | fk-26e1e3d2eb67 | factory-infra | scripts/warm-lane-audit.sh::_plan_anchor | h12, h11 | medium | mechanical | confirmed | filed:8647 |
| R149 | fk-6fab601d98c2 | factory-infra | scripts/warm-lane-audit.sh::_task_status_raw | h11, comments | medium | mechanical | confirmed | filed:8641 |
| R150 | fk-88b919fdea3f | factory-infra | scripts/warm-lane-gc.sh | h11, tests, h10, kind:cross-module, kind:coverage | medium | structural | weakened | open |
| R151 | fk-05e33a09a266 | factory-infra | scripts/warm-lane-lock-guard.sh | h1, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R152 | fk-91bac0103c72 | factory-infra | scripts/warm-lane-source-integrity.sh | h10, comments | medium | mechanical | confirmed | filed:9182 |
| R153 | fk-675538e6c170 | factory-infra | tests/infra/run_all.sh::_ra_skip_engine | h14, comments, h6, kind:deep-read | medium | structural | confirmed | open |
| R154 | fk-83fa1aeda5f6 | factory-infra | tests/infra/run_all.sh::_ra_timing_pool_lines | h3, h11 | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R155 | fk-3988a6996b82 | factory-infra | tests/infra/test_compute_trampoline_registration_wired.sh | h1, h6, h14 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R156 | fk-a86e30ad9ecb | factory-infra | tests/infra/test_cpu_load_governance.sh | h11, tests, h10, h13 | medium | mechanical | confirmed | filed:8707 |
| R157 | fk-7b476f26ad45 | factory-infra | tests/infra/test_nan_safe_ordering_guard_wired.sh | h10, h11, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R158 | fk-37507523c365 | factory-infra | tests/infra/test_no_new_wallclock_rust_deadlines.sh | h14, h6, comments, h13 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R159 | fk-6ccbfc296ee8 | factory-infra | tests/infra/test_occt_flock_gate.sh | h6, h1, tests, comments | medium | mechanical | confirmed | filed:9110 |
| R160 | fk-35b618e9b24d | factory-infra | tests/infra/test_run_all.sh | tests, h7, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R161 | fk-2e56a7e3fcb7 | factory-infra | tests/infra/test_seed_warm_lane.sh | h10, h7, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R162 | fk-0486a15b1923 | factory-infra | tests/infra/test_seed_warm_lane.sh | h14, h6, tests, kind:coverage | medium | structural | confirmed | open |
| R163 | fk-34a184f51e6f | factory-infra | tests/infra/test_test_helpers.sh | tests, h6, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R164 | fk-3cb220f9cc94 | factory-infra | tests/infra/test_tree_sitter_pipeline.sh::run_tests | h10, h11, h4 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R165 | fk-763b633b2775 | factory-infra | tests/infra/test_verify_scope.sh::make_fixture | h11, h13 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R166 | fk-7bc1c1449010 | factory-infra | tests/infra/test_verify_semaphore_e2e.sh::_ts_ready_check | h11, h10 | medium | mechanical | confirmed | filed:9109 |
| R167 | fk-4b80fe8f7de1 | factory-infra | tests/infra/test_warm_lane_audit.sh::make_plan | h12, tests | medium | mechanical | confirmed | filed:8709 |
| R168 | fk-d9aae743d526 | gui | gui/sidecar/src/claudeArgs.ts::buildClaudeArgs | inv-nothing-vacuous-and-unowned, h6, kind:cross-module | medium | structural | confirmed | open |
| R169 | fk-39619f02ae9c | gui | gui/sidecar/src/session.ts::SidecarSession | h4, h10, h6 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R170 | fk-d645f8a1d95a | gui | gui/src-tauri/src/claude_bridge.rs::InboundMessage | h1, h6, h11, kind:dead-code | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R171 | fk-82abe64ee921 | gui | gui/src-tauri/src/debug_protocol.rs | h14, comments, h13 | medium | structural | confirmed | open |
| R172 | fk-a32b09abb199 | gui | gui/src-tauri/src/debug_protocol.rs::run_on_engine | h3, h7, h10 | medium | mechanical | confirmed | filed:8954 |
| R173 | fk-e2b409ec7580 | gui | gui/src-tauri/src/debug_server.rs::dispatch_tool | h11, h12 | medium | mechanical | confirmed | filed:8955 |
| R174 | fk-c4da71a0014e | gui | gui/src-tauri/src/debug_server.rs::handle_set_fea_case | h10, h7 | medium | mechanical | confirmed | filed:8954 |
| R175 | fk-e19d146abd5d | gui | gui/src-tauri/src/debug_server_slot.rs::DebugServerSlot | inv-nothing-vacuous-and-unowned, kind:invariant, h7, h10, kind:cross-module | medium | structural | weakened | open |
| R176 | fk-4ecb76174487 | gui | gui/src-tauri/src/engine.rs::EngineSession | h3, h11, h10 | medium | mechanical | confirmed | filed:8947 |
| R177 | fk-2dcacd59c79d | gui | gui/src-tauri/src/engine.rs::EngineSession | h11, h10, h4 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R178 | fk-7e1dc97db99f | gui | gui/src-tauri/src/engine.rs::EngineSession | tests, h9, h10 | medium | structural | confirmed | open |
| R179 | fk-b28eb5276628 | gui | gui/src-tauri/src/engine.rs::set_active_fea_case | h11, h10 | medium | mechanical | confirmed | filed:8943 |
| R180 | fk-995c30a8a446 | gui | gui/src-tauri/src/engine.rs::surface_geometry_derived_cells | h12, h8 | medium | mechanical | confirmed | filed:8944 |
| R181 | fk-bf57b4017285 | gui | gui/src-tauri/src/main.rs::claude_send_message | h7, h5, kind:critical-path | medium | structural | confirmed | filed:9279 |
| R182 | fk-58f6f0d58857 | gui | gui/src-tauri/src/tests/debug_write_tool_routing_tests.rs | h10, h12, tests | medium | mechanical | confirmed | filed:8951 |
| R183 | fk-559caca373a7 | gui | gui/src/App.tsx::App | h10, h5, h2 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R184 | fk-a959595ce562 | gui | gui/src/App.tsx::loadPathIntoStores | kind:defect, kind:critical-path, h7, h10 | medium | mechanical | confirmed | filed:12415 |
| R185 | fk-93b720040a52 | gui | gui/src/App.tsx::navigateToDiagnostic | h11, h10, kind:critical-path | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R186 | fk-e0f49abf4b34 | gui | gui/src/debug/bridge.ts::buildHandlers | h10, h11, h4, h9, comments | medium | structural | weakened | filed:9080 |
| R187 | fk-c4858bb86f2f | gui | gui/src/editor/Editor.tsx::Editor | h11, h10, kind:defect | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R188 | fk-7fd7ec12b9f8 | gui | gui/src/editor/lspDocumentSession.ts::LspDocumentSession | h10, kind:cross-module, h9, h11 | medium | mechanical | confirmed | filed:12424 |
| R189 | fk-966679221c7a | gui | gui/src/editor/reify.grammar | comments, h14, inv-doc-1, kind:deep-read | medium | mechanical | confirmed | filed:12424 |
| R190 | fk-a03c96e5733d | gui | gui/src/stores/autoViewGenerator.ts::isLetGeometryType | h12, h11, comments | medium | mechanical | confirmed | filed:9068 |
| R191 | fk-c8938e374057 | gui | gui/src/stores/layoutStore.ts::createLayoutStore | h11, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R192 | fk-3ac9bc99b963 | gui | gui/src/stores/unitLadder.ts | comments, h11, h12 | medium | mechanical | confirmed | filed:9147 |
| R193 | fk-b2129b18b706 | gui | gui/src/stores/viewStateStore.ts::createViewStateStore | h7, h5, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R194 | fk-7262d24da57d | gui | gui/src/types.ts | h12, h11, comments | medium | mechanical | weakened | filed:9072 |
| R195 | fk-b252ff943d44 | gui | gui/src/viewport/ProbeSystem.tsx::createProbeSystem | inv-nothing-vacuous-and-unowned, h9, kind:dead-code | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R196 | fk-7e66ee99962f | gui | gui/src/viewport/meshManager.ts::createMeshManager | h10, h5, h8, kind:deep-read | medium | mechanical | confirmed | filed:12424 |
| R197 | fk-baa063db2052 | kinematics-and-motion | crates/reify-eval/src/trajectory_ops.rs::worst_case_residual_fraction | h1, comments, h6 | medium | structural | confirmed | filed:9087 |
| R198 | fk-4543a3a88865 | kinematics-and-motion | crates/reify-stdlib/src/joints.rs::JOINT_KINDS | h12, h3, h11, h10 | medium | mechanical | weakened | filed:8852 |
| R199 | fk-22068b67e813 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure.rs | comments, h1, h14 | medium | mechanical | confirmed | filed:9131 |
| R200 | fk-02810f753a67 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure.rs::extract_loop_closure_chains | h10, h8, h1 | medium | mechanical | confirmed | filed:8841 |
| R201 | fk-90837877eee7 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure.rs::strip_world_sentinel | h11, h1 | medium | mechanical | weakened | filed:8837 |
| R202 | fk-67ca81ff9067 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure_solver.rs::SINGLE_LOOP_RESIDUAL_COUNT | comments, h1 | medium | mechanical | weakened | filed:9131 |
| R203 | fk-9b8484939308 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure_solver.rs::mechanism_loop_closure_chains | h11, h10, comments | medium | mechanical | confirmed | filed:8837 |
| R204 | fk-241b66aa0262 | kinematics-and-motion | crates/reify-stdlib/src/loop_closure_solver.rs::solve_loop_closure_with_diagnostics | h11, h12, h9, h7 | medium | mechanical | weakened | filed:8842 |
| R205 | fk-e348f06cce2e | kinematics-and-motion | crates/reify-stdlib/src/orientation.rs::eval_orientation | h12, h11, h3, h4 | medium | structural | weakened | filed:9286 |
| R206 | fk-98c303588da9 | kinematics-and-motion | crates/reify-stdlib/src/snapshot.rs | h14, tests, h13 | medium | structural | confirmed | open |
| R207 | fk-5d64b909dfdf | kinematics-and-motion | crates/reify-stdlib/src/trajectory/gcode_import.rs::eval_gcode_import | inv-sf-1, h10, kind:critical-path | medium | structural | confirmed | filed:9281 |
| R208 | fk-691b37115ddf | kinematics-and-motion | crates/reify-stdlib/src/trajectory/input_shape.rs::eval_input_shape | h11, h12, h6 | medium | mechanical | weakened | filed:8849 |
| R209 | fk-9285658a52a9 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/input_shape.rs::natural_frequency_rad_s | h10, kind:convention, inv-sf-1, kind:deep-read | medium | mechanical | confirmed | filed:12430 |
| R210 | fk-11c855d8d635 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/marshal.rs::track_data_to_value | inv-pd-2, h12 | medium | structural | confirmed | filed:9283 |
| R211 | fk-73c31b060f80 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/sampling.rs::to_trajectory_samples | h10, kind:defect | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R212 | fk-6166c9f2a331 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/simulate.rs::simulate_trajectory_core | h1, kind:critical-path | medium | structural | confirmed | filed:8881 |
| R213 | fk-fc8e4a5b2eee | language-pipeline | .claude/skills/eval-core-snapshot-function/SKILL.md | comments, h14, h11 | medium | mechanical | weakened | filed:12429 |
| R214 | fk-472a33e401bb | language-pipeline | crates/reify-ast/src/decl.rs::SubDecl | h10, h8, h3, comments | medium | structural | confirmed | open |
| R215 | fk-2a2dbd6d57aa | language-pipeline | crates/reify-ast/src/decl.rs::zip_override_guards | h11, h8, h10 | medium | mechanical | confirmed | filed:12428 |
| R216 | fk-06103e5f06eb | language-pipeline | crates/reify-cli/src/mcp_context.rs::ensure_engine | h10, h11, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R217 | fk-194bafc50401 | language-pipeline | crates/reify-compiler/src/annotations/schema.rs::SCHEMAS | tests, h6, kind:coverage | medium | structural | confirmed | filed:9187 |
| R218 | fk-ffa4ba4c2d0b | language-pipeline | crates/reify-compiler/src/builtin_signatures.rs::builtin_arg_slots | h11, h3, comments | medium | mechanical | weakened | filed:6944 |
| R219 | fk-cf6356374fa1 | language-pipeline | crates/reify-compiler/src/conformance/checker.rs::PreRegisterOutput | h3, h11, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R220 | fk-254bc351a8ab | language-pipeline | crates/reify-compiler/src/conformance/mod.rs::tests | tests, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R221 | fk-76834a848ccf | language-pipeline | crates/reify-compiler/src/conformance/walker.rs::walk_param_against_arg_type | h11, comments, h2 | medium | mechanical | confirmed | filed:12425 |
| R222 | fk-6460b80f5442 | language-pipeline | crates/reify-compiler/src/expr.rs | h13, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R223 | fk-935b6eca2b50 | language-pipeline | crates/reify-compiler/src/expr.rs::compile_expr_guarded_with_expected_inner | h3, h11 | medium | mechanical | confirmed | filed:6014 |
| R224 | fk-ea33d4b5d69d | language-pipeline | crates/reify-compiler/src/geometry.rs::compile_geometry_call_inner | h11, h12, h4 | medium | structural | confirmed | filed:8901 |
| R225 | fk-2e03b9202f6d | language-pipeline | crates/reify-compiler/src/geometry_boolean.rs::compile_boolean_op | h12, h11 | medium | mechanical | confirmed | filed:8899 |
| R226 | fk-a494d2285710 | language-pipeline | crates/reify-compiler/src/geometry_modify.rs::compile_modify_op | h12, h13 | medium | mechanical | weakened | filed:8902 |
| R227 | fk-cc676a29f5d9 | language-pipeline | crates/reify-compiler/src/joint_self_check.rs::check_joint_dof | h9, h10, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R228 | fk-c393ea11a0ba | language-pipeline | crates/reify-compiler/src/member_access.rs::member_access_on_structure_like | kind:defect, inv-sf-5, h10, kind:critical-path | medium | mechanical | weakened | filed:6870 |
| R229 | fk-6621fbaa0058 | language-pipeline | crates/reify-compiler/src/member_path.rs::resolve_member_path | h11, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R230 | fk-28e21a5d8232 | language-pipeline | crates/reify-compiler/src/program.rs::rehome_imported | h12, h11, kind:cross-module | medium | structural | confirmed | open |
| R231 | fk-4bd71b633033 | language-pipeline | crates/reify-compiler/src/recursion_guard.rs::MAX_COMPILE_RECURSION_DEPTH | h11, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R232 | fk-a9fb39978c17 | language-pipeline | crates/reify-compiler/src/scope.rs::CompilationScope | h5, h9, h8, comments | medium | mechanical | confirmed | filed:8650 |
| R233 | fk-60053402aba5 | language-pipeline | crates/reify-compiler/src/stdlib_loader.rs::stdlib_sources | h10, comments, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R234 | fk-120b6255ec1c | language-pipeline | crates/reify-compiler/src/termination.rs | h13, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R235 | fk-30505ec518b4 | language-pipeline | crates/reify-compiler/src/traits.rs::compile_purpose | h12, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R236 | fk-196deab564e7 | language-pipeline | crates/reify-compiler/src/traits.rs::unsupported_purpose_member_info | h3, h11, h10 | medium | mechanical | confirmed | filed:8732 |
| R237 | fk-78d6c776ba64 | language-pipeline | crates/reify-compiler/src/type_compat.rs | h13, h9 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R238 | fk-eeae7ace09ad | language-pipeline | crates/reify-compiler/src/type_resolution.rs::RESOLUTION_ENUM_NAMES | h7, h5, comments, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R239 | fk-bb1ba38a6a46 | language-pipeline | crates/reify-compiler/src/types.rs | h10, h1, h11, comments | medium | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R240 | fk-06c35ebc28c7 | language-pipeline | crates/reify-compiler/src/types.rs | h9, inv-arch-1, h13, kind:cross-module | medium | mechanical | confirmed | filed:12425 |
| R241 | fk-bde20c8c3ed4 | language-pipeline | crates/reify-compiler/src/units.rs | h1, h6, h13 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R242 | fk-15e94643506d | language-pipeline | crates/reify-core/src/diagnostics.rs::DiagnosticCode | comments, h11, h14, tests | medium | mechanical | confirmed | filed:9138 |
| R243 | fk-4718cc84e52a | language-pipeline | crates/reify-core/src/diagnostics.rs::DiagnosticInfo | h11, h12, inv-6 | medium | mechanical | weakened | filed:9028 |
| R244 | fk-fdd56b62fb62 | language-pipeline | crates/reify-core/tests/diagnostic_mnemonic_bridge.rs | tests, h11, kind:convention, comments | medium | structural | confirmed | open |
| R245 | fk-4d529d91226c | language-pipeline | crates/reify-eval-core/src/executor.rs::Executor | h14, kind:deep-read, h9, h5, h6 | medium | structural | confirmed | open |
| R246 | fk-d41558972b0f | language-pipeline | crates/reify-eval-core/src/executor.rs::Executor.nodes_on | h10, kind:deep-read, h3, h11 | medium | structural | weakened | open |
| R247 | fk-18d0260cea82 | language-pipeline | crates/reify-eval-instances/src/adapter/reader.rs::Reader | inv-sf-1, h10, h12, kind:cross-module | medium | structural | confirmed | open |
| R248 | fk-3404becfe24e | language-pipeline | crates/reify-eval-instances/src/failure.rs::Unbuilt | inv-sf-5, h1, h10, kind:stub | medium | mechanical | confirmed | filed:12431 |
| R249 | fk-ff877170aab8 | language-pipeline | crates/reify-eval-instances/tests/corpus_runner/needs.rs::Need | inv-nothing-vacuous-and-unowned, h10, kind:coverage | medium | mechanical | confirmed | filed:12431 |
| R250 | fk-af193ca62be3 | language-pipeline | crates/reify-eval-kind-checks/src/two_places.rs::Entry | h11, h10, kind:invariant | medium | mechanical | confirmed | filed:12431 |
| R251 | fk-a2924c7ce301 | language-pipeline | crates/reify-eval-source/src/member_table.rs::Lowering.member | h4, h3, h2, h5, h14, kind:deep-read | medium | structural | confirmed | open |
| R252 | fk-c7fd2eb7f2c7 | language-pipeline | crates/reify-eval-source/src/module_context.rs | h9, h7, kind:cross-module | medium | structural | confirmed | open |
| R253 | fk-e8a47806e557 | language-pipeline | crates/reify-eval/src/cache.rs | h10 | medium | mechanical | weakened | filed:8868 |
| R254 | fk-be356be3cbd5 | language-pipeline | crates/reify-eval/src/cell_commit.rs::commit_cell_result_at | h12, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R255 | fk-005740ddd63a | language-pipeline | crates/reify-eval/src/compute_targets/load_cases.rs::parse_load_case | h11, h10, inv-sf-6, h12, kind:cross-module | medium | mechanical | confirmed | filed:12422 |
| R256 | fk-250d45d9d1f4 | language-pipeline | crates/reify-eval/src/compute_targets/mod.rs::register_compute_fns | h11, h12 | medium | mechanical | weakened | filed:8997 |
| R257 | fk-919c3ad5cc92 | language-pipeline | crates/reify-eval/src/deps.rs::build_trace_map_and_fields | h11, h10 | medium | mechanical | confirmed | open |
| R258 | fk-a6cb97b97c14 | language-pipeline | crates/reify-eval/src/detectors.rs::DetectorRegistry | h3, h11, comments | medium | mechanical | confirmed | filed:8868 |
| R259 | fk-0ff49d22cff9 | language-pipeline | crates/reify-eval/src/detectors.rs::DetectorRegistry | h10, inv-3, comments | medium | mechanical | confirmed | filed:8868 |
| R260 | fk-ba15d44904cb | language-pipeline | crates/reify-eval/src/engine_admin.rs | h6, h13, h5, h9 | medium | structural | confirmed | open |
| R261 | fk-d8fd9ed9be89 | language-pipeline | crates/reify-eval/src/engine_admin.rs::Engine | tests, h9, h5 | medium | mechanical | confirmed | open |
| R262 | fk-cb6c853cb648 | language-pipeline | crates/reify-eval/src/engine_admin.rs::cache_store_mut | tests, h9 | medium | mechanical | confirmed | open |
| R263 | fk-750e0c9f3bd6 | language-pipeline | crates/reify-eval/src/engine_admin.rs::parse_shell_extraction_result | h11, h12, comments | medium | mechanical | confirmed | filed:8996 |
| R264 | fk-8250a05a9a10 | language-pipeline | crates/reify-eval/src/engine_admin.rs::trace_undef_causes | h7, h5, h11 | medium | mechanical | confirmed | filed:9044 |
| R265 | fk-4db43199eda2 | language-pipeline | crates/reify-eval/src/engine_admin.rs::with_registered_kernel | h9, h7, h11 | medium | mechanical | confirmed | filed:9038 |
| R266 | fk-4fa7bda0085b | language-pipeline | crates/reify-eval/src/engine_admin.rs::with_registered_kernels_and_manifest | h3, h11, h7 | medium | mechanical | confirmed | filed:9036 |
| R267 | fk-eb5a9e37eb9f | language-pipeline | crates/reify-eval/src/engine_build.rs::probe_realization_cache | comments, h1, h14 | medium | mechanical | confirmed | filed:9141 |
| R268 | fk-17e2aa81f6d6 | language-pipeline | crates/reify-eval/src/engine_build.rs::tessellate_from_values | h10, comments, h11 | medium | mechanical | confirmed | filed:9160 |
| R269 | fk-de6e6f9e6b14 | language-pipeline | crates/reify-eval/src/engine_edit.rs | h10, h11, comments | medium | mechanical | confirmed | filed:8867 |
| R270 | fk-a401e42a7b49 | language-pipeline | crates/reify-eval/src/engine_eval.rs | comments, h13, h1 | medium | mechanical | confirmed | filed:9142 |
| R271 | fk-d44472dae647 | language-pipeline | crates/reify-eval/src/engine_eval.rs::Engine.eval_cached | h10 | medium | mechanical | confirmed | filed:8866 |
| R272 | fk-76bdd62534fe | language-pipeline | crates/reify-eval/src/engine_eval.rs::is_strict_connector_instance_auto | h12, h11 | medium | mechanical | confirmed | filed:8735 |
| R273 | fk-9915c9230418 | language-pipeline | crates/reify-eval/src/engine_eval.rs::post_solver_re_eval_guard_cells | h11, h3, h1 | medium | mechanical | confirmed | filed:8865 |
| R274 | fk-813c018bf3cf | language-pipeline | crates/reify-eval/src/engine_eval.rs::scope_qualifies_for_robustness_floor | h11, h1, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R275 | fk-98754d80a67e | language-pipeline | crates/reify-eval/src/engine_fixpoint.rs::BuildScheduler | h3, h12, tests | medium | structural | confirmed | open |
| R276 | fk-fb8cf3e787b9 | language-pipeline | crates/reify-eval/src/engine_purposes.rs::Engine | h8, h7, h10, h5 | medium | mechanical | confirmed | filed:9045 |
| R277 | fk-3e50419070e8 | language-pipeline | crates/reify-eval/src/gating.rs | h6, inv-sf-5, comments, kind:stub | medium | mechanical | confirmed | filed:12422 |
| R278 | fk-15eacb7a74e9 | language-pipeline | crates/reify-eval/src/geometry_ops.rs | h14, h6, h9, kind:deep-read | medium | structural | confirmed | open |
| R279 | fk-e9536a3edbe7 | language-pipeline | crates/reify-eval/src/lib.rs::TessellateResult | h7, h5, h12 | medium | mechanical | confirmed | filed:9046 |
| R280 | fk-b8a0e7566919 | language-pipeline | crates/reify-eval/src/measure_min_wall.rs::Engine.measure_min_wall | h11, comments, h10 | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R281 | fk-e3a4feeeabf2 | language-pipeline | crates/reify-eval/src/modal_ops.rs | h9, inv-arch-1, h3, h14, kind:cross-module | medium | structural | confirmed | open |
| R282 | fk-bcf3b25306f3 | language-pipeline | crates/reify-eval/src/relate_solve.rs::solve_relate_scope_within | inv-sf-3, h10, kind:critical-path | medium | mechanical | confirmed | filed:6676 |
| R283 | fk-8188fcb77d66 | language-pipeline | crates/reify-eval/src/resolve_order.rs::normalize_cell_id | h12, h11, kind:string-identity | medium | mechanical | weakened | open |
| R284 | fk-7d3117ccf8a7 | language-pipeline | crates/reify-eval/src/selector_resolve.rs::region_query_capability | kind:defect, h10, inv-sf-3, kind:deep-read | medium | mechanical | confirmed | filed:12409 |
| R285 | fk-ecc0b4fb9d6b | language-pipeline | crates/reify-expr/src/analysis.rs::sample_safety_factor_at_point | h11, comments | medium | mechanical | confirmed | filed:8908 |
| R286 | fk-1cb61d57c964 | language-pipeline | crates/reify-expr/src/lib.rs | h14, h13, h4, kind:deep-read | medium | structural | confirmed | open |
| R287 | fk-50ebd24db52c | language-pipeline | crates/reify-expr/src/lib.rs::eval_div | h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R288 | fk-b5a7c7b12d88 | language-pipeline | crates/reify-expr/src/lib.rs::eval_index_access | inv-sf-1, h10, kind:deep-read, kind:convention | medium | mechanical | confirmed | filed:12428 |
| R289 | fk-a72f4510f36b | language-pipeline | crates/reify-expr/src/lib.rs::eval_solve_load_cases | h11, h6, h9, h10 | medium | mechanical | confirmed | filed:8909 |
| R290 | fk-42181a362efb | language-pipeline | crates/reify-expr/src/lib.rs::evalcontext | h10 | medium | mechanical | weakened | filed:12428 |
| R291 | fk-561a5a490532 | language-pipeline | crates/reify-expr/src/lib.rs::sample_field_at | h12, h1, h10 | medium | mechanical | confirmed | filed:8907 |
| R292 | fk-66c1d2fe9ff9 | language-pipeline | crates/reify-ir/src/geometry.rs | h9, h13, h14 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R293 | fk-0d08d7a5c152 | language-pipeline | crates/reify-ir/src/geometry/mesh.rs::ValidatedMesh | h10, h9 | medium | structural | weakened | filed:8971 |
| R294 | fk-ca18efb401d3 | language-pipeline | crates/reify-ir/src/geometry/op.rs::GEOMETRY_OP_DESCRIPTORS | comments, h1, h11 | medium | mechanical | confirmed | filed:9140 |
| R295 | fk-46b383c3f7e2 | language-pipeline | crates/reify-ir/src/geometry/op.rs::GeometryOp | h3, h12, h11 | medium | structural | confirmed | filed:8983 |
| R296 | fk-085a2b5984d3 | language-pipeline | crates/reify-ir/src/geometry/query.rs::GeometryQuery | h12, h11 | medium | mechanical | confirmed | filed:8979 |
| R297 | fk-08aa3fff3378 | language-pipeline | crates/reify-ir/src/kernel_validation.rs::check_length_field | h11, comments, h1 | medium | mechanical | confirmed | filed:8982 |
| R298 | fk-12dd3c1fdcc3 | language-pipeline | crates/reify-ir/src/value/value_type.rs::StructureInstanceData | h12, h10 | medium | mechanical | weakened | filed:8934 |
| R299 | fk-f8305a739f1a | language-pipeline | crates/reify-runtime/src/warm_startable_assert.rs::assert_warm_startable_coextensive | h10, h6, comments, kind:dead-code | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R300 | fk-e66864694c93 | language-pipeline | crates/reify-syntax/src/ts_parser.rs | h14, h4, h9 | medium | structural | confirmed | open |
| R301 | fk-27509addba1f | language-pipeline | crates/reify-syntax/src/ts_parser.rs::Lowering.lower_type_args_from_node | kind:defect, kind:convention, h1, inv-sf-7 | medium | mechanical | confirmed | filed:12405 |
| R302 | fk-7bfef234d79e | language-pipeline | crates/reify-test-support/src/mocks.rs | tests | medium | mechanical | weakened | filed:12427 |
| R303 | fk-5c361cda62de | language-pipeline | crates/reify-test-support/src/orphan_audit.rs::run_orphan_audit | tests, h10, kind:coverage | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R304 | fk-d149797f802f | language-pipeline | tree-sitter-reify/tests/build_logic_tests.rs | tests, h11, h14 | medium | structural | confirmed | open |
| R305 | fk-e2a1b29b16d6 | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::DETECTORS | inv-nothing-vacuous-and-unowned, kind:critical-path, h10 | medium | mechanical | confirmed | filed:12426 |
| R306 | fk-98af17d723cf | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::dispatch | h9, kind:deep-read, h14, tests | medium | structural | confirmed | open |
| R307 | fk-31eb23b6b93f | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::high_severity_exit_code | h1, h12, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R308 | fk-cb0ed9e79ca7 | reify-audit | crates/reify-audit/src/fused_memory_client.rs::FusedMemoryClient | h11, kind:cross-module, inv-nothing-vacuous-and-unowned | medium | mechanical | confirmed | filed:12426 |
| R309 | fk-a40a16248da8 | reify-audit | crates/reify-audit/src/fused_memory_client.rs::task_metadata_from_wire | h10, kind:stub, kind:convention | medium | mechanical | confirmed | filed:12426 |
| R310 | fk-a85c2a71c756 | reify-audit | crates/reify-audit/src/git_ops.rs::GitOps | h10, h3, h12 | medium | mechanical | confirmed | filed:12426 |
| R311 | fk-c9e54d3b8a29 | reify-audit | crates/reify-audit/src/jcodemunch_client.rs | h14, kind:deep-read, h6 | medium | structural | confirmed | open |
| R312 | fk-ad4d7f0f45fe | reify-audit | crates/reify-audit/src/jcodemunch_ops.rs::JCodemunchOps.find_references | h10, h3 | medium | structural | confirmed | open |
| R313 | fk-4b3fed726e4c | reify-audit | crates/reify-audit/src/p2_consumer_stub.rs::AddedLineSource::added_lines | h10, kind:deep-read, h3 | medium | mechanical | weakened | filed:12426 |
| R314 | fk-20ce222ff90c | reify-audit | crates/reify-audit/src/p5_phantom_done.rs::check_one | h2, h4, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R315 | fk-923f53493f57 | reify-audit | crates/reify-audit/src/p5_phantom_done.rs::has_task_completed_event | h10, h11, h3 | medium | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R316 | fk-e19e2d1ba1e8 | reify-audit | crates/reify-audit/src/plinecite.rs::line_number_end | comments, kind:convention | medium | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R317 | fk-bdc845122da0 | reify-audit | crates/reify-audit/src/ptodo.rs::open_tasks_db | h9, h7, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R318 | fk-422bbd7986a6 | reify-audit | crates/reify-audit/src/ptodo.rs::resolve_liveness | tests, h9, h13 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R319 | fk-843b5a64fd07 | reify-audit | crates/reify-audit/tests/new_orphans_2026_06_09_g_allow.rs | tests, kind:coverage, h6, h11, comments | medium | structural | confirmed | open |
| R320 | fk-2ec6ef96fa1c | repo | slug:extract-but-abandon-at-3-of-n-sites | h11 | medium | mechanical | confirmed | filed:12429 |
| R321 | fk-d668027f44f2 | repo | slug:invariant-registry-status-not-derived-from-enforcement | h11, h10, comments | medium | mechanical | weakened | filed:8821 |
| R322 | fk-014afc5b1296 | tooling | crates/reify-cli/src/cmd/build.rs::cmd_build | h11, h3, kind:cross-module, kind:defect | medium | structural | confirmed | open |
| R323 | fk-b88114a3e747 | tooling | crates/reify-cli/src/cmd/check.rs::cmd_check | h3, h4, h11 | medium | structural | weakened | filed:9022 |
| R324 | fk-73b12be17389 | tooling | crates/reify-cli/src/cmd/check.rs::cmd_check | comments, h4 | medium | mechanical | confirmed | filed:9460 |
| R325 | fk-b23e892f602b | tooling | crates/reify-cli/src/geometry_routing.rs::geometry_routed_front_end | inv-sf-3, kind:critical-path, h11, kind:coverage | medium | mechanical | weakened | filed:12427 |
| R326 | fk-7199821bfd6b | tooling | crates/reify-config/src/cache.rs::CacheResolverInputs | h11, h10, h1 | medium | structural | confirmed | filed:8464 |
| R327 | fk-7b9fad8a5d00 | tooling | crates/reify-lsp/src/bridge.rs::InProcessLsp | h12, h11, comments | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R328 | fk-41819ea934bd | tooling | crates/reify-lsp/src/diagnostics.rs::compute_diagnostics | h11, tests, h1 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R329 | fk-bf1370c79e89 | tooling | crates/reify-lsp/src/diagnostics.rs::compute_diagnostics_with_state | h12, h11, h4 | medium | structural | weakened | open |
| R330 | fk-b420a7695f68 | tooling | crates/reify-lsp/src/diagnostics.rs::compute_diagnostics_with_state | h11, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R331 | fk-ed76b1dc3c8c | tooling | crates/reify-lsp/src/goto_def.rs::compute_goto_definition_cross_file_with_parsed | h11, kind:cross-module, kind:defect | medium | mechanical | confirmed | filed:12427 |
| R332 | fk-d9b1ed83ed62 | tooling | crates/reify-lsp/src/hover.rs::compute_hover_in_context | h4, h2, h10, tests | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R333 | fk-3a3ae797f979 | tooling | crates/reify-lsp/src/references.rs::entity_members | h11, h3, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R334 | fk-81f949615552 | tooling | crates/reify-lsp/src/references.rs::is_reserved_keyword | h1, h11 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R335 | fk-1a772d160168 | tooling | crates/reify-lsp/src/server.rs::ReifyLanguageServer | h3, h10 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R336 | fk-2b981b2a7ddf | tooling | crates/reify-lsp/src/server.rs::ReifyLanguageServer::did_change | kind:defect, h5, comments | medium | mechanical | confirmed | filed:12412 |
| R337 | fk-2da836d68189 | tooling | crates/reify-mcp/src/tools/language_chunks.rs::get_chunk | h11, h12, h13 | medium | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R338 | fk-bb84d4272cfd | tooling | crates/reify-mcp/src/tools/write.rs::register | h11, h1, h9, kind:dual-surface | medium | mechanical | weakened | filed:8951 |
| R339 | fk-5d64d0c7257f | tooling | crates/reify-mcp/src/transport.rs::McpServer | h11, kind:cross-module, h6, kind:dead-code | medium | structural | confirmed | open |
| R340 | fk-ed8f62080cd3 | tooling | crates/reify-test-support/src/mocks.rs | h14, h6, h11 | medium | structural | confirmed | open |
| R341 | fk-5882b549863f | analysis | crates/reify-eval-fea-tests/src/lib.rs | tests, kind:coverage | low | structural | weakened | open |
| R342 | fk-aeba170a962b | analysis | crates/reify-eval/src/compute_targets/buckling_multi_case.rs::solve_buckling_multi_case_trampoline | h11, h3 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R343 | fk-b0a7b8818be4 | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs | comments, h1 | low | mechanical | confirmed | filed:9129 |
| R344 | fk-2ac688334abf | analysis | crates/reify-eval/src/compute_targets/elastic_static.rs::PressureSpec | h12, h1 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R345 | fk-41d6ac48ae56 | analysis | crates/reify-eval/src/compute_targets/fea_diagnostics.rs::fea_structured_detail | kind:dead-code, tests, h9 | low | mechanical | weakened | filed:12422 |
| R346 | fk-72c5899f1a45 | analysis | crates/reify-eval/src/compute_targets/mod.rs::register_compute_fns | comments, h1 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R347 | fk-735c24dd849f | analysis | crates/reify-eval/src/compute_targets/result_topology.rs | comments, tests | low | mechanical | weakened | filed:12422 |
| R348 | fk-43921c86c7d3 | analysis | crates/reify-eval/src/dynamics_ops.rs::InverseDynamicsRun | h6, tests, h13 | low | mechanical | confirmed | filed:9088 |
| R349 | fk-d870b2b3bfdf | analysis | crates/reify-eval/src/engine_compute.rs::OptimizedComputeDispatcher | h11, h10 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R350 | fk-21ccc7e905aa | analysis | crates/reify-eval/src/engine_compute.rs::run_compute_dispatch | kind:defect, h7 | low | mechanical | confirmed | open |
| R351 | fk-e6650962065a | analysis | crates/reify-eval/src/engine_compute.rs::tests | h13, tests | low | mechanical | weakened | filed:8991 |
| R352 | fk-98fc505b592f | analysis | crates/reify-eval/src/modal_ops.rs::solve_modal_core | h1, tests, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R353 | fk-c02d5d2d8515 | analysis | crates/reify-eval/src/shell_extract_compute.rs::shell_extract_compute_fn | h4, h2 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R354 | fk-952285bb817b | analysis | crates/reify-eval/src/shell_extract_compute.rs::value_to_shell_extraction_result | h11, h12, h10 | low | structural | weakened | filed:8996 |
| R355 | fk-12285c864993 | analysis | crates/reify-eval/src/trajectory_ops.rs::value_size_estimate | h11 | low | mechanical | confirmed | filed:9086 |
| R356 | fk-0a1125558289 | analysis | crates/reify-fdm/src/as_printed.rs::select_rungs | inv-pd-1, h1, kind:critical-path | low | structural | confirmed | open |
| R357 | fk-f590a349dc61 | analysis | crates/reify-fdm/src/lib.rs | comments, h1, kind:deep-read | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R358 | fk-65023f7e678c | analysis | crates/reify-fdm/src/r0.rs::build_region | inv-pd-2, kind:convention, h10 | low | structural | confirmed | open |
| R359 | fk-d1c5564ba718 | analysis | crates/reify-fdm/src/slice.rs::finish_run | h12, h7 | low | mechanical | confirmed | filed:12420 |
| R360 | fk-ebfb3161f8cd | analysis | crates/reify-fdm/src/toolpath.rs::compute_adjacency_with_stats | h11, h10, comments | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R361 | fk-e3acedd1c27a | analysis | crates/reify-mesh-morph/src/diagnostics.rs::reset | h7, tests | low | mechanical | weakened | filed:9092 |
| R362 | fk-f63e62124082 | analysis | crates/reify-mesh-morph/src/lib.rs::MeshMorphProducer | h12 | low | structural | weakened | open |
| R363 | fk-120723833550 | analysis | crates/reify-mesh-morph/tests/diagnostics_g_allow.rs | tests, comments | low | mechanical | confirmed | filed:12420 |
| R364 | fk-d53263ec360d | analysis | crates/reify-shell-extract/src/lib.rs | comments, h1 | low | structural | confirmed | open |
| R365 | fk-a0d2e755b215 | analysis | crates/reify-shell-extract/src/result.rs::read_f64_slab | h11, h9 | low | mechanical | weakened | filed:12420 |
| R366 | fk-3e6917a7a1ae | analysis | crates/reify-solver-elastic/src/adaptive.rs::probe_target_accuracy | h6, kind:dead-code, kind:convention | low | mechanical | confirmed | filed:12420 |
| R367 | fk-188e6a0adc9c | analysis | crates/reify-solver-elastic/src/assembly/global.rs::AssemblyElement | h10, h1 | low | mechanical | weakened | filed:8621 |
| R368 | fk-a47a33f364d4 | analysis | crates/reify-solver-elastic/src/eigensolve.rs | comments, h14 | low | structural | confirmed | open |
| R369 | fk-ee0f72937e55 | analysis | crates/reify-solver-elastic/src/eigensolve.rs::EuclideanOperator | h11, h1, kind:cross-module | low | mechanical | weakened | filed:12420 |
| R370 | fk-7e63df454724 | analysis | crates/reify-solver-elastic/src/form_find.rs::anchored_fixed_point | h10, kind:convention | low | mechanical | confirmed | filed:12420 |
| R371 | fk-7cf2eb3f883a | analysis | crates/reify-solver-elastic/src/form_find_free.rs::MAX_FREE_SURFACE_ITERS | h1, comments | low | mechanical | confirmed | filed:12420 |
| R372 | fk-66ffd82ed984 | analysis | crates/reify-solver-elastic/src/interpolation.rs::TetSpatialIndex | h7, h10 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R373 | fk-35f5e0982032 | analysis | crates/reify-solver-elastic/src/math.rs::MIN_JACOBIAN_DET | inv-sf-5, comments, h1, kind:stub | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R374 | fk-473bb6240e81 | analysis | crates/reify-solver-elastic/src/qoi.rs | h14, comments, tests | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R375 | fk-e21103469665 | analysis | crates/reify-solver-elastic/src/qoi.rs::solve_dual_cg | h6, kind:convention | low | mechanical | confirmed | filed:12420 |
| R376 | fk-f33ff551c66d | analysis | crates/reify-solver-elastic/src/shell_boundary.rs::SupportKind | h11, h3, h12 | low | mechanical | weakened | filed:12420 |
| R377 | fk-c940cb1edad4 | analysis | crates/reify-solver-elastic/src/solver.rs::resolve_execution_modes | h3, h11 | low | mechanical | weakened | filed:8375 |
| R378 | fk-c497935d4b8a | analysis | crates/reify-solver-elastic/src/volume_refine.rs::map_geometry_error | h12, h11 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R379 | fk-a28b1b57ed64 | analysis | crates/reify-stdlib/src/analysis.rs::REGISTRY_FREE_TYPE_ID | h11, h10 | low | mechanical | weakened | filed:7867 |
| R380 | fk-a9b0785fd293 | analysis | crates/reify-stdlib/src/dynamics/eval.rs::joint_force_value | h12, h3, h11 | low | mechanical | weakened | filed:8847 |
| R381 | fk-9bc22225093b | analysis | crates/reify-stdlib/src/fea.rs::grids_equal | h11, h10 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R382 | fk-54ada9ac9619 | analysis | crates/reify-stdlib/src/loads.rs::is_load_value | kind:dead-code, comments, h6 | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R383 | fk-e4b87a3c5f90 | analysis | slug:solver-analysis-drifted-pointers-and-stale-status-prose | comments, h1 | low | mechanical | weakened | filed:9128 |
| R384 | fk-95dd3ef3a20a | analysis | slug:solver-elastic-integration-test-harness-copies | tests, h11 | low | mechanical | weakened | filed:8630 |
| R385 | fk-632e4850d7d0 | analysis | slug:stale-line-citations-and-reviewer-prose-in-analysis-stdlib | comments, h13 | low | mechanical | confirmed | filed:9130 |
| R386 | fk-e6c1343608c1 | assemblies | crates/reify-compiler/src/conformance/sub_component_validation.rs::check_sub_structure_existence | h10, kind:critical-path | low | mechanical | confirmed | filed:12425 |
| R387 | fk-137717ade779 | assemblies | crates/reify-compiler/src/connect.rs::ConnectAccumulator | comments, kind:deep-read | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R388 | fk-b6485cd06f55 | assemblies | crates/reify-compiler/stdlib/kinematic.ri::Prismatic.radial_stiffness | inv-sf-3, inv-pd-1, h1, comments | low | mechanical | weakened | filed:12425 |
| R389 | fk-2e3a7b25d28c | constraints-and-geometry | crates/reify-build-utils/Cargo.toml | h6, h9 | low | structural | confirmed | open |
| R390 | fk-b2deb4ebef8b | constraints-and-geometry | crates/reify-constraints/src/classifier.rs::is_geometry_qualified_name | tests, h12, kind:coverage | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R391 | fk-5c839728f680 | constraints-and-geometry | crates/reify-constraints/src/decompose.rs::decompose_into_components | tests, h9, h11 | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R392 | fk-33bcae9b2dd4 | constraints-and-geometry | crates/reify-constraints/src/decompose.rs::domain_of_auto | comments, h13 | low | mechanical | weakened | filed:12421 |
| R393 | fk-91a9eafcbf9d | constraints-and-geometry | crates/reify-constraints/src/dependent_reads.rs::value_ref_ids_through_lambdas | h1, h11 | low | mechanical | weakened | filed:12421 |
| R394 | fk-6875d651562b | constraints-and-geometry | crates/reify-constraints/src/lib.rs | h9, h13, comments | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R395 | fk-93bcf760ebcd | constraints-and-geometry | crates/reify-constraints/src/solver/core.rs::solve_core | h14, h13, tests, h6 | low | structural | weakened | open |
| R396 | fk-7bb7b0b121a5 | constraints-and-geometry | crates/reify-eval/src/appearance.rs::coating_appearance | h11, h12, inv-SF-3 | low | mechanical | weakened | filed:12422 |
| R397 | fk-23f520f22f28 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.dispatch_constraints | h2, h4, comments | low | mechanical | weakened | open |
| R398 | fk-72f83d1ef8c0 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.measure_dfm_rules | h12, h3 | low | mechanical | confirmed | filed:9027 |
| R399 | fk-747e27932117 | constraints-and-geometry | crates/reify-eval/src/engine_constraints.rs::Engine.measure_gdt_conformance | h11, comments | low | mechanical | weakened | open |
| R400 | fk-9e6d548589d8 | constraints-and-geometry | crates/reify-eval/src/realization_content.rs::project_realization_read_handle | h11, comments, h1 | low | mechanical | confirmed | open |
| R401 | fk-240270804762 | constraints-and-geometry | crates/reify-eval/src/realization_read_test_support.rs::seed_kernel_realization | tests, comments, h7 | low | mechanical | confirmed | filed:12422 |
| R402 | fk-9063f57c1daf | constraints-and-geometry | crates/reify-eval/src/realization_staleness.rs::sub_consumers_the_reverse_index_drops | h11, h12 | low | mechanical | confirmed | open |
| R403 | fk-01d48351bb9a | constraints-and-geometry | crates/reify-eval/src/selector_resolve.rs::resolve_against_face_normals | h11, h9, h13 | low | mechanical | weakened | filed:12422 |
| R404 | fk-d0569c316d46 | constraints-and-geometry | crates/reify-eval/src/structural_classifier.rs::classify_cell | comments, h13 | low | mechanical | weakened | filed:9136 |
| R405 | fk-9f2a530a6921 | constraints-and-geometry | crates/reify-eval/src/tolerance_combine.rs | h6, h1 | low | structural | weakened | filed:9019 |
| R406 | fk-ee411fb016d2 | constraints-and-geometry | crates/reify-kernel-conformance/tests/occt_gmsh_attributed_conformance.rs | tests, h1, kind:coverage | low | mechanical | confirmed | filed:12421 |
| R407 | fk-ddb0fd4f4ca5 | constraints-and-geometry | crates/reify-kernel-gmsh/src/ffi.rs::mesh_set_size_at_entity | h1, comments, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R408 | fk-9bdc5186f6a1 | constraints-and-geometry | crates/reify-kernel-gmsh/src/kernel_real.rs::TRAIT_DISPATCH_MSG | h1 | low | mechanical | weakened | filed:12421 |
| R409 | fk-a0ce1853f2da | constraints-and-geometry | crates/reify-kernel-manifold/src/kernel.rs::manifold_from_reify_mesh | h7, h11 | low | structural | weakened | filed:8971 |
| R410 | fk-3a828bb1d2be | constraints-and-geometry | crates/reify-kernel-occt/src/execute.rs::execute | h10, h11, h2 | low | mechanical | confirmed | filed:12421 |
| R411 | fk-68d69d7d9ace | constraints-and-geometry | crates/reify-kernel-occt/src/ffi.rs::ffi | h3, h11 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R412 | fk-69bd53399b08 | constraints-and-geometry | crates/reify-kernel-occt/src/lib.rs::OcctKernel.warm_state | h6, comments, h5 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R413 | fk-8ca67633aec1 | constraints-and-geometry | crates/reify-kernel-occt/src/op_args.rs::extract_length_f64 | comments, h13 | low | mechanical | weakened | filed:8531 |
| R414 | fk-65bb1ffb5d60 | constraints-and-geometry | crates/reify-kernel-occt/src/projector_impl.rs | h9, h1 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R415 | fk-d22418138fa2 | constraints-and-geometry | crates/reify-kernel-occt/src/stubs.rs::OcctKernel | h1, h10 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R416 | fk-19b6bca89aca | constraints-and-geometry | crates/reify-kernel-openvdb/src/ingest.rs::map_interpolation | inv-sf-5, h1, comments | low | structural | weakened | open |
| R417 | fk-4334831c82cc | constraints-and-geometry | crates/reify-kernel-openvdb/src/kernel_real.rs::OpenVdbKernel | h6, kind:dead-code | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R418 | fk-67a04cc482f3 | constraints-and-geometry | crates/reify-kernel-openvdb/src/kernel_real.rs::VOXEL_BOOL_STUB_MSG | h1, comments, kind:deep-read | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R419 | fk-0f933e75bf7d | constraints-and-geometry | crates/reify-kernel-openvdb/src/lib.rs | h1, comments, h13 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R420 | fk-2a84de05271f | constraints-and-geometry | crates/reify-stdlib/src/geometry.rs::datum_fault_diagnostic | inv-sf-1, h10, kind:deep-read | low | mechanical | weakened | filed:12430 |
| R421 | fk-dd366a5fb84d | constraints-and-geometry | crates/reify-stdlib/src/geometry.rs::eval_frame_at | h11, h10, kind:defect, kind:cross-module | low | structural | weakened | open |
| R422 | fk-655f2584d563 | constraints-and-geometry | crates/reify-stdlib/src/registry_dispatch.rs | tests, h9, h13 | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R423 | fk-152e4fb58bd7 | constraints-and-geometry | crates/reify-stdlib/src/stackup.rs::parse_chain_checked | h10, h1, h12 | low | mechanical | confirmed | filed:9229 |
| R424 | fk-452afde2698e | constraints-and-geometry | crates/reify-stdlib/src/trig.rs::eval_trig | h10, inv-AD-1, h11, kind:defect | low | mechanical | confirmed | filed:6942 |
| R425 | fk-cf0495976195 | constraints-and-geometry | crates/reify-step-import/src/lib.rs::StepImportProvider::with_clock | h1, h10, kind:stub | low | mechanical | confirmed | filed:12421 |
| R426 | fk-8d92217a1d17 | constraints-and-geometry | scripts/check-manifold-deps.sh::occt_hint | h1, comments | low | mechanical | weakened | filed:12421 |
| R427 | fk-f5fb770394e4 | factory-infra | dark-factory-orchestrator.yaml | comments, h1, h11 | low | mechanical | confirmed | filed:12423 |
| R428 | fk-9fb15d8eaa0a | factory-infra | scripts/affected-crates-lib.sh::direct_crates_per_path | tests, h6, kind:coverage | low | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R429 | fk-84cc54a4208e | factory-infra | scripts/assert-module-scc.py | h9, h10 | low | mechanical | weakened | filed:12423 |
| R430 | fk-5d6c6f0f00a4 | factory-infra | scripts/assert-module-scc.py::lex_crate | h11, h10, kind:cross-module | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R431 | fk-09edb7dfde69 | factory-infra | scripts/cutover-reify-types.py | h6 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R432 | fk-7c32441975a6 | factory-infra | scripts/gc-worktree-targets.sh::remove_target_under_lane_lock | h10, h11, kind:invariant, kind:cross-module | low | structural | weakened | open |
| R433 | fk-b0abbccfe141 | factory-infra | scripts/jobserver-balancer.py::main | h4, comments, h12 | low | mechanical | confirmed | filed:9184 |
| R434 | fk-e9db0e38b420 | factory-infra | scripts/land.sh | h11, kind:cross-module | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R435 | fk-00f86e271fb2 | factory-infra | scripts/refresh-warm-base.sh | h5, h10 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R436 | fk-47015a73be38 | factory-infra | scripts/reify_verify/build.py::_compose | h10, kind:invariant, h3, tests | low | structural | weakened | open |
| R437 | fk-d892d96ab852 | factory-infra | scripts/reify_verify/confirm.py | comments, kind:convention | low | mechanical | weakened | filed:12423 |
| R438 | fk-b2717f17bfa4 | factory-infra | scripts/reify_verify/knobs.py::CONFIRM_JUNIT | h11, kind:deep-read, h1, kind:defect | low | structural | weakened | open |
| R439 | fk-e93a8c49f99f | factory-infra | scripts/reify_verify/policy.py::ROLE_TABLE | h3, h11, h10 | low | mechanical | weakened | filed:12423 |
| R440 | fk-f1d5b4963f7e | factory-infra | scripts/reify_verify/scope.py::_gui_pinned | h11, h10, kind:derived-copy | low | mechanical | weakened | filed:12423 |
| R441 | fk-4a78d1b3b214 | factory-infra | scripts/seed-warm-lane.sh | h11, h12, kind:cross-module | low | mechanical | confirmed | filed:12423 |
| R442 | fk-8c800edc9296 | factory-infra | scripts/seed-warm-lane.sh::CAPABILITIES | h11, h12, tests, comments, kind:cross-module | low | mechanical | confirmed | filed:12423 |
| R443 | fk-882bde3953cf | factory-infra | scripts/seed-warm-lane.sh::_close_inherited_fds | tests, h11 | low | structural | confirmed | filed:9320 |
| R444 | fk-3f08a4c422f2 | factory-infra | scripts/verify-ledger.py::PHASE_RULES | h12, h11, kind:cross-module | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R445 | fk-6365d50f0d65 | factory-infra | scripts/verify.sh::_verify_cleanup | h11, h10, kind:cross-module | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R446 | fk-cee9ca6b041a | factory-infra | scripts/warm-lane-gc.sh::_do_reclaim | h4, h2 | low | mechanical | weakened | filed:12423 |
| R447 | fk-7dba1d7f3f47 | factory-infra | scripts/warm-lane-gc.sh::_usage | h1 | low | mechanical | weakened | filed:12423 |
| R448 | fk-cb27e6ba131b | factory-infra | slug:infra-test-navigation-prose-rot | comments, h13 | low | mechanical | confirmed | filed:9126 |
| R449 | fk-4186fb4f7289 | factory-infra | slug:line-number-citations-in-infra-prose | comments, h11 | low | mechanical | confirmed | filed:9123 |
| R450 | fk-465b5eec51e2 | factory-infra | slug:line-number-citations-in-infra-test-prose | comments, h11 | low | mechanical | weakened | filed:9125 |
| R451 | fk-d30433df0ed6 | factory-infra | slug:seed-warm-lane-flag-capability-grep | h12, h1 | low | - | unverified | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R452 | fk-6e371c1b8c6f | factory-infra | slug:stale-red-until-tdd-labels | h1, comments | low | - | unverified | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R453 | fk-c796ce463c73 | factory-infra | tests/infra/test_jobserver_balancer.sh | h14, tests | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R454 | fk-9c99c0223cb3 | factory-infra | tests/infra/test_reify_audit_ptodo.sh | h11, h4, h10 | low | structural | weakened | filed:8712 |
| R455 | fk-1c2e90be3491 | factory-infra | tests/infra/test_seed_warm_lane.sh | h11, h4 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R456 | fk-d47473e4d8d8 | factory-infra | tests/infra/test_verify_scope.sh | h12, h3, tests | low | structural | weakened | open |
| R457 | fk-75e28dab2f08 | factory-infra | tests/infra/test_warm_lane_gc.sh::_seed_stub_body | h11, h4 | low | mechanical | weakened | filed:12423 |
| R458 | fk-092bdcd2e3df | gui | crates/reify-compiler/src/geometry.rs | comments, h11, kind:convention | low | mechanical | weakened | filed:12425 |
| R459 | fk-e9cfb12170f4 | gui | gui/src-tauri/src/debug_server.rs::DebugServerState | comments, kind:convention, h11 | low | mechanical | confirmed | filed:12424 |
| R460 | fk-19a30824e41b | gui | gui/src-tauri/src/debug_server.rs::confined_write_target | h10, kind:defect | low | mechanical | confirmed | filed:9174 |
| R461 | fk-3c4c1e4e6696 | gui | gui/src-tauri/src/debug_server_slot.rs::DebugServerSlot::ensure_live | h10, h1 | low | structural | confirmed | open |
| R462 | fk-65db0c1c9ef3 | gui | gui/src-tauri/src/diff.rs | h13, inv-arch-1, h9, kind:cross-module | low | structural | confirmed | filed:9278 |
| R463 | fk-55213deb2362 | gui | gui/src-tauri/src/engine.rs | h12, h11 | low | mechanical | confirmed | filed:8945 |
| R464 | fk-70d435aa0170 | gui | gui/src-tauri/src/engine.rs | comments, h1 | low | mechanical | confirmed | filed:8542 |
| R465 | fk-fa60000e66da | gui | gui/src-tauri/src/main.rs | comments, h1, kind:deep-read | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R466 | fk-05c7548661ba | gui | gui/src-tauri/src/mcp_context.rs::TauriToolContext.get_eval_status | inv-sf-5, h1, kind:stub | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R467 | fk-5c57b5f4d852 | gui | gui/src-tauri/src/tests/debug_write_tool_routing_tests.rs::every_anchor_this_module_cites_still_exists | tests, kind:convention, comments | low | mechanical | confirmed | filed:12424 |
| R468 | fk-e701ecedf198 | gui | gui/src-tauri/src/watcher.rs::FileWatcher | tests, comments, h9, kind:coverage | low | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R469 | fk-5067404e6b75 | gui | gui/src/__tests__/viewStateStore.test.ts | tests, comments | low | mechanical | confirmed | filed:12424 |
| R470 | fk-7cc1c482ece2 | gui | gui/src/bridge.ts::claudeClearSession | inv-nothing-vacuous-and-unowned, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R471 | fk-14171ae04e0e | gui | gui/src/debug/types.ts::ReifyDebugContext | tests, h11, h13 | low | mechanical | weakened | filed:12424 |
| R472 | fk-0819ab6ab79e | gui | gui/src/editor/Editor.tsx::Editor | h6, h9, h5, h4, comments, kind:deep-read | low | structural | weakened | open |
| R473 | fk-9097c8a9fab7 | gui | gui/src/editor/references.ts::previewForLocation | kind:defect, h1, comments | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R474 | fk-b131e38ebad7 | gui | gui/src/panels/DiagnosticsPanel.tsx::DiagnosticEntry | h9, h13 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R475 | fk-068d91243153 | gui | gui/src/stores/viewPersistence.ts::isPersistentViewState | h11 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R476 | fk-f24777406f66 | gui | gui/src/types.ts::MultiCaseResult | inv-sf-5, h1, comments, kind:stub | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R477 | fk-0b62433f5807 | gui | gui/src/types.ts::PersistentViewState | h9, h13 | low | mechanical | confirmed | filed:9072 |
| R478 | fk-7bac6b0c5de3 | gui | gui/test/visual/railLengtheningGate.mjs::scanDeclarations | h12, comments, h14 | low | mechanical | confirmed | filed:12424 |
| R479 | fk-f9623eaac8de | kinematics-and-motion | crates/reify-gcode/src/klipper.rs::parse_kv_params | h12, h10 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R480 | fk-f6c709836998 | kinematics-and-motion | crates/reify-gcode/src/marlin.rs::parse_value | kind:defect, h10 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R481 | fk-5e611b84370d | kinematics-and-motion | crates/reify-stdlib/src/flexures/common.rs::classify_geometry_invalid | h10, inv-sf-1, h11 | low | structural | weakened | filed:8889 |
| R482 | fk-a8df59509cdb | kinematics-and-motion | crates/reify-stdlib/src/flexures/prismatic.rs::SMALL_DEFLECTION_FRACTION | h11, comments | low | mechanical | weakened | filed:12430 |
| R483 | fk-6467cfff64bc | kinematics-and-motion | crates/reify-stdlib/src/loop_closure.rs::per_joint_jacobian_local | h6, h12 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R484 | fk-2460331cb0ff | kinematics-and-motion | crates/reify-stdlib/src/loop_closure_solver.rs::solve_loop_closure | h12, h13, h7 | low | mechanical | weakened | filed:8852 |
| R485 | fk-f148c0f9103c | kinematics-and-motion | crates/reify-stdlib/src/loop_closure_value.rs | h13, h11 | low | mechanical | confirmed | filed:12430 |
| R486 | fk-49105d89fd7b | kinematics-and-motion | crates/reify-stdlib/src/snapshot.rs::make_binding | h13, h9 | low | mechanical | weakened | filed:8839 |
| R487 | fk-2f1e2de126f0 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/gcode_import.rs::lower_commands | kind:defect, h12 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R488 | fk-6f4c08903a8a | kinematics-and-motion | crates/reify-stdlib/src/trajectory/mod.rs::eval_trajectory | inv-sf-5, kind:stub, h1, comments | low | structural | weakened | open |
| R489 | fk-2fbadf54af70 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/sampling.rs::MotionTrajectory.resample_cubic | h6, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R490 | fk-abc8e797fab9 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/simulate.rs | comments, h5, h6 | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R491 | fk-d49d3ac15f14 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/tots.rs | h5, comments, h9 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R492 | fk-98f62f3f0562 | kinematics-and-motion | crates/reify-stdlib/src/trajectory/tots.rs::TotsOutcome | h12, h10 | low | mechanical | weakened | filed:8850 |
| R493 | fk-679840f73698 | kinematics-and-motion | slug:gcode-untracked-plan-design-decision-pointers | comments, h13 | low | - | unverified | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R494 | fk-bb91baa3ac34 | language-pipeline | .claude/skills/eval-core-store-validity/coverage.toml | h10, kind:coverage, h11, tests | low | structural | weakened | open |
| R495 | fk-7701a3f302e3 | language-pipeline | crates/reify-ast/src/decl.rs::KeyedSubMemberEntry | comments, h1 | low | mechanical | confirmed | filed:12428 |
| R496 | fk-43728fddd322 | language-pipeline | crates/reify-ast/src/decl.rs::walk_members | h10, kind:convention, inv-sf-3 | low | mechanical | confirmed | filed:12428 |
| R497 | fk-75d9313c6ee6 | language-pipeline | crates/reify-compiler/src/ambient_defaults.rs::AmbientDefaults | h1, comments | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R498 | fk-d2541e0026dd | language-pipeline | crates/reify-compiler/src/annotations/schema.rs::AnnotationSchema | h1, h11, comments, kind:deep-read | low | mechanical | confirmed | filed:9187 |
| R499 | fk-33801a7c7a36 | language-pipeline | crates/reify-compiler/src/builtin_registry.rs::registry_result_type | h3, h11, comments | low | mechanical | weakened | filed:6014 |
| R500 | fk-ab6b5e3359ac | language-pipeline | crates/reify-compiler/src/compile_builder/units_phase.rs::phase_units | h11, h12, inv-sf-6, tests, kind:cross-module | low | mechanical | weakened | filed:12425 |
| R501 | fk-726aff24a191 | language-pipeline | crates/reify-compiler/src/conformance/mod.rs::resolve_joint_nominal_type | h11, h12 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R502 | fk-400e69bbca2c | language-pipeline | crates/reify-compiler/src/lib.rs | tests, h9, kind:coverage | low | structural | weakened | open |
| R503 | fk-8871687e2407 | language-pipeline | crates/reify-compiler/src/member_access.rs | comments, inv-doc-1, kind:deep-read | low | mechanical | weakened | filed:12425 |
| R504 | fk-57ffd6bd2af2 | language-pipeline | crates/reify-compiler/src/module_pragmas.rs::KNOWN_V02_KERNELS | h11, h12 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R505 | fk-8a59bdef8cbd | language-pipeline | crates/reify-compiler/src/operator_typing.rs::resolve_binop | h12, h11 | low | mechanical | confirmed | filed:8904 |
| R506 | fk-cb941b3d058e | language-pipeline | crates/reify-compiler/src/relation_signatures.rs::relation_delta_dof | h11, h3, h12, h1 | low | mechanical | weakened | filed:12425 |
| R507 | fk-d402f7243603 | language-pipeline | crates/reify-compiler/src/type_resolution.rs::resolve_parameterized_builtin_type_with_subst | h3, h11 | low | mechanical | weakened | filed:12425 |
| R508 | fk-dec861b7a4c0 | language-pipeline | crates/reify-compiler/src/type_unification.rs::type_mentions_conflicted_param | h11, h3 | low | mechanical | weakened | filed:12425 |
| R509 | fk-eeebffcc4a83 | language-pipeline | crates/reify-compiler/src/units.rs::is_surface_producing_arg | h11, h1, h12 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R510 | fk-2e1e82c1d1c6 | language-pipeline | crates/reify-core/src/diagnostics.rs::hex_wedge_mesh_diagnostic | comments, h6 | low | mechanical | weakened | filed:9139 |
| R511 | fk-863955f49c19 | language-pipeline | crates/reify-core/src/ty.rs | comments, h13, h9 | low | mechanical | confirmed | filed:9143 |
| R512 | fk-fa8ae17d5930 | language-pipeline | crates/reify-eval-core/src/executor.rs::Executor.advance | h4, kind:deep-read, h2 | low | structural | confirmed | open |
| R513 | fk-8aa22a06861f | language-pipeline | crates/reify-eval-core/src/executor.rs::Executor.keep_store_within_budgets | comments | low | mechanical | confirmed | filed:12431 |
| R514 | fk-42b03d538e63 | language-pipeline | crates/reify-eval-core/src/host.rs::Core | h9, h11, comments | low | mechanical | confirmed | filed:12431 |
| R515 | fk-62ef74dcb3da | language-pipeline | crates/reify-eval-core/tests/eval_core/snapshot_function_wider.rs | tests, h14, h13, kind:convention | low | mechanical | confirmed | filed:12431 |
| R516 | fk-47d5d27fac43 | language-pipeline | crates/reify-eval-instances/src/declarations.rs | comments, h11, kind:deep-read | low | mechanical | weakened | filed:12431 |
| R517 | fk-c69c239c4f1e | language-pipeline | crates/reify-eval-instances/src/step_map.rs::site_text | h12, h9, kind:deep-read | low | structural | weakened | open |
| R518 | fk-f37f1db3a920 | language-pipeline | crates/reify-eval-instances/src/structure_value.rs::DECIDED_VALUES_FIELD | h12, h10, kind:cross-module | low | structural | weakened | open |
| R519 | fk-8918cd907cf6 | language-pipeline | crates/reify-eval-kind-checks/src/two_places.rs::check | h10, kind:deep-read | low | mechanical | confirmed | filed:12431 |
| R520 | fk-96f77eb37ae0 | language-pipeline | crates/reify-eval-source/src/affect_closures.rs::AffectClosures | h11, kind:cross-module | low | mechanical | weakened | filed:12431 |
| R521 | fk-17ef84b428b3 | language-pipeline | crates/reify-eval-source/src/objective_terms.rs | h9, kind:convention | low | mechanical | weakened | filed:12431 |
| R522 | fk-7bac006f31f8 | language-pipeline | crates/reify-eval-source/src/table_reads.rs::TableReads | h1, h7, h8, kind:deep-read | low | mechanical | confirmed | filed:12431 |
| R523 | fk-b76f4d901c6f | language-pipeline | crates/reify-eval/src/compute_targets/load_cases.rs::run_load_cases | comments, kind:convention, inv-sf-5 | low | mechanical | confirmed | filed:12422 |
| R524 | fk-73145187f8a6 | language-pipeline | crates/reify-eval/src/dirty.rs::compute_dirty_cone_with_realizations | h11, h10, h1 | low | mechanical | confirmed | open |
| R525 | fk-262e1b441cdd | language-pipeline | crates/reify-eval/src/dispatcher.rs | comments, h1 | low | mechanical | confirmed | filed:12422 |
| R526 | fk-ba1aa6d8a3b3 | language-pipeline | crates/reify-eval/src/engine_admin.rs::Engine.on_refine_trigger | h10, comments | low | mechanical | confirmed | open |
| R527 | fk-c88bf8dc4754 | language-pipeline | crates/reify-eval/src/engine_admin.rs::realization_kernel_provenance | h12, h11 | low | mechanical | confirmed | open |
| R528 | fk-c473cc3d0efa | language-pipeline | crates/reify-eval/src/engine_build.rs::current_eval_version | h11 | low | mechanical | weakened | open |
| R529 | fk-7378f0be931f | language-pipeline | crates/reify-eval/src/engine_demand.rs::Engine.add_demand | h7, h9, tests | low | mechanical | weakened | open |
| R530 | fk-82271f54167a | language-pipeline | crates/reify-eval/src/engine_eval.rs::emit_param_override_rejection_warning | tests, h12 | low | mechanical | confirmed | open |
| R531 | fk-ee1be91862ca | language-pipeline | crates/reify-eval/src/engine_purposes.rs::expand_purpose_reflective_placeholders | h12, h11 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R532 | fk-c4c9f6271686 | language-pipeline | crates/reify-eval/src/geometry_ops/query.rs::is_geometry_consumer_call | h9, h13, h6 | low | mechanical | weakened | filed:12422 |
| R533 | fk-9cafb17e9741 | language-pipeline | crates/reify-eval/src/geometry_ops/tests.rs::compile_geometry_op_has_no_nested_per_kind_match | tests, kind:convention, kind:coverage | low | mechanical | confirmed | filed:12422 |
| R534 | fk-41a4c305d9db | language-pipeline | crates/reify-eval/src/graph.rs::insert_contributed_cell | h11, h4, h10, kind:identity-hash | low | structural | weakened | open |
| R535 | fk-420be0954017 | language-pipeline | crates/reify-eval/src/lib.rs | comments, h13, h14 | low | mechanical | weakened | filed:9142 |
| R536 | fk-6432e37b9f24 | language-pipeline | crates/reify-eval/src/persistent_cache.rs::PersistentlyCacheable | h13, kind:reexport-shim | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R537 | fk-4c92d87f92ce | language-pipeline | crates/reify-eval/src/persistent_cache.rs::tests | tests, h13, h6 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R538 | fk-d2c64e9d3868 | language-pipeline | crates/reify-eval/src/snapshot.rs::Snapshot | h1, h8, comments | low | mechanical | weakened | filed:9044 |
| R539 | fk-3aeb721eaaa6 | language-pipeline | crates/reify-eval/src/snapshot.rs::Snapshot | h7, h10 | low | mechanical | confirmed | open |
| R540 | fk-e51ded73acb1 | language-pipeline | crates/reify-expr/src/calculus.rs::validate_differentiable_field | h10, inv-SF-1, kind:deep-read | low | mechanical | weakened | filed:12428 |
| R541 | fk-6e93db65e2eb | language-pipeline | crates/reify-expr/src/dual_builtin_rules.rs::builtin_partials | h11, h12, kind:cross-module | low | structural | confirmed | filed:9289 |
| R542 | fk-2845dd9262b4 | language-pipeline | crates/reify-expr/src/kleene.rs::KBool | h11 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R543 | fk-5b6284e261af | language-pipeline | crates/reify-expr/src/lib.rs | comments, h14 | low | mechanical | confirmed | filed:9144 |
| R544 | fk-168176511f09 | language-pipeline | crates/reify-expr/src/lib.rs::EvalContext._test_at_depth | tests, h9, kind:coverage | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R545 | fk-b6215ab3b105 | language-pipeline | crates/reify-expr/src/lib.rs::find_matching_compiled_function | h11, comments, h1, kind:cross-module | low | mechanical | weakened | filed:12428 |
| R546 | fk-2b1ec759ae30 | language-pipeline | crates/reify-expr/src/making.rs::in_function_body | h7, h3 | low | mechanical | weakened | filed:12428 |
| R547 | fk-9ff461e9c93f | language-pipeline | crates/reify-expr/src/option_recovery.rs | h12, h11, kind:deep-read | low | mechanical | confirmed | filed:12428 |
| R548 | fk-d965364c4676 | language-pipeline | crates/reify-foreign-module/src/provider.rs::ForeignError | inv-sf-6, h12, h11, kind:cross-module | low | mechanical | weakened | filed:12429 |
| R549 | fk-2b679f63a55a | language-pipeline | crates/reify-ir/src/arg_acceptance.rs | h1, comments, kind:deep-read | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R550 | fk-ec1f6ad4538f | language-pipeline | crates/reify-ir/src/arg_acceptance.rs::mass_spec | inv-SF-5, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R551 | fk-3d9aa29e205a | language-pipeline | crates/reify-ir/src/expr.rs::TAG_STRUCTURE_INSTANCE_CTOR | h10, comments | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R552 | fk-4d3d14dde0b7 | language-pipeline | crates/reify-ir/src/value/::Value::as_f64 | h11 | low | mechanical | weakened | filed:8698 |
| R553 | fk-74a0200b709b | language-pipeline | crates/reify-ir/src/value/value_type.rs::infer_type | tests, h6, kind:convention | low | mechanical | confirmed | filed:12429 |
| R554 | fk-b5ee02912c37 | language-pipeline | crates/reify-runtime/src/lib.rs::SequentialScheduler | h6, kind:stub, kind:convention, comments | low | mechanical | confirmed | filed:11163 |
| R555 | fk-60ca11154f6b | language-pipeline | crates/reify-runtime/src/priority_promotion.rs::PriorityPromoter | h6, kind:dead-code | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R556 | fk-2de5cb3c7c83 | language-pipeline | crates/reify-spec-conformance/src/anchors.rs::AnchorIndex | h11, h1 | low | mechanical | confirmed | filed:12429 |
| R557 | fk-2de49689e8a4 | language-pipeline | crates/reify-syntax/src/keywords.rs::KEYWORDS | h11, tests, kind:convention | low | mechanical | weakened | filed:12428 |
| R558 | fk-39797230491b | language-pipeline | crates/reify-syntax/src/lib.rs | h13, kind:reexport-shim | low | mechanical | confirmed | filed:8552 |
| R559 | fk-ddfdce77efbc | language-pipeline | crates/reify-syntax/src/member_continuation.rs::is_member_continuation_message | h12 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R560 | fk-6bbc8f783dac | language-pipeline | crates/reify-syntax/src/ts_parser.rs::Lowering.lower_declaration | h11, h7, h1 | low | mechanical | confirmed | filed:12428 |
| R561 | fk-e56835df6288 | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::load_tasks_from_fused_memory | h11, h1, h10 | low | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R562 | fk-d8cb7c46751e | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::pattern_selects | h12 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R563 | fk-c74fdb2af785 | reify-audit | crates/reify-audit/src/bin/reify-audit.rs::pre_done_posture_from_env | h3, h7, h1 | low | mechanical | weakened | filed:12426 |
| R564 | fk-6940c2824252 | reify-audit | crates/reify-audit/src/jcodemunch_ops.rs::MockJCodemunchOps | tests, kind:coverage | low | mechanical | weakened | filed:12426 |
| R565 | fk-b5c48c6b0b8c | reify-audit | crates/reify-audit/src/kind.rs::Pattern | comments, h1 | low | mechanical | weakened | filed:12426 |
| R566 | fk-9f57c80add27 | reify-audit | crates/reify-audit/src/kind.rs::Pattern | h3, kind:deep-read, h11 | low | structural | weakened | open |
| R567 | fk-07b89917c48f | reify-audit | crates/reify-audit/src/model.rs::TaskMetadata | h12, kind:cross-module, h11, h1 | low | mechanical | weakened | filed:12426 |
| R568 | fk-7287bfb94f45 | reify-audit | crates/reify-audit/src/p5_phantom_done.rs | comments, h1 | low | mechanical | confirmed | filed:12367 |
| R569 | fk-f8d63189bc4e | reify-audit | crates/reify-audit/src/plinecite.rs::stale_baseline_entry | h11, h1 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R570 | fk-3dc9e2858c24 | reify-audit | crates/reify-audit/src/ptodo.rs::tasks_db_path | h11, h7, kind:convention | low | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R571 | fk-954243388ee9 | reify-audit | crates/reify-audit/src/ratchet_ledger/regenerator.rs::Regenerator | h11, h1 | low | structural | weakened | open |
| R572 | fk-1c5be797fac8 | reify-audit | crates/reify-audit/src/source_shape.rs::CfgGate | h11, h10, h13 | low | mechanical | weakened | filed:12426 |
| R573 | fk-3ba4f97f2e90 | repo | crates/reify-step-import/src/clock.rs::civil_from_days | h11, kind:cross-module | low | structural | weakened | open |
| R574 | fk-3ac9e9e68879 | repo | docs/legibility/design-invariants.md | inv-sf-3, comments | low | mechanical | confirmed | filed:12429 |
| R575 | fk-0c586d27d803 | tooling | crates/reify-cli/src/check_verdict.rs::check_gating_error | inv-sf-2, h10, h11 | low | mechanical | weakened | filed:12427 |
| R576 | fk-972b7d28a290 | tooling | crates/reify-cli/src/dev.rs::parse_node_id | h11, h12 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R577 | fk-a8038b74107f | tooling | crates/reify-cli/src/main.rs::cmd_gui | tests, h6 | low | mechanical | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R578 | fk-450af715ff4c | tooling | crates/reify-cli/src/main.rs::cmd_report | h1, comments | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R579 | fk-4cf4e3e2c407 | tooling | crates/reify-cli/src/main.rs::cmd_test | inv-sf-2, h10, tests | low | structural | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R580 | fk-677d67cb2ac8 | tooling | crates/reify-config/src/lib.rs::Manifest | h1, comments, h6 | low | structural | weakened | open |
| R581 | fk-10941c98934e | tooling | crates/reify-doc-build/src/build.rs::build_doc_model | h3, h12, h1 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R582 | fk-92dcfef08257 | tooling | crates/reify-doc/src/fmt_html.rs::CrossRefIndex | h3, h11, h1 | low | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R583 | fk-adb958128dd9 | tooling | crates/reify-doc/src/fmt_markdown.rs::render_params_table | h1, h11, comments | low | structural | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R584 | fk-be76de0128e5 | tooling | crates/reify-exec-lookup/src/lib.rs::find_executable_on_path | h11, h12, kind:cross-module | low | mechanical | weakened | filed:10312 |
| R585 | fk-50e419a90846 | tooling | crates/reify-git-env/src/lib.rs | comments, kind:convention | low | mechanical | confirmed | filed:12427 |
| R586 | fk-fa7547c38086 | tooling | crates/reify-git-env/src/lib.rs::command | h10, kind:convention | low | mechanical | weakened | filed:12427 |
| R587 | fk-578105988fe2 | tooling | crates/reify-lsp/src/analysis.rs | h13, h9 | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R588 | fk-13bbf2c15011 | tooling | crates/reify-lsp/src/blocking_work.rs::test_support::IDLE_POOL_WOULD_HAVE_RUN_IT_BY | tests | low | mechanical | weakened | filed:12427 |
| R589 | fk-d5dfe97a5613 | tooling | crates/reify-lsp/src/completion.rs | h14, h13 | low | structural | confirmed | open |
| R590 | fk-419ebb996480 | tooling | crates/reify-lsp/src/completion.rs::BUILTIN_FUNCTIONS | h11 | low | mechanical | confirmed | filed:6012 |
| R591 | fk-dc9c467ba3d2 | tooling | crates/reify-lsp/src/completion.rs::LENGTH_GATED_EXAMPLES | h10, comments | low | mechanical | weakened | filed:12427 |
| R592 | fk-3e8bf5666555 | tooling | crates/reify-lsp/src/convert.rs::convert_diagnostic | h11, comments, h1 | low | mechanical | confirmed | filed:8762 |
| R593 | fk-c833e442d9e3 | tooling | crates/reify-lsp/src/decl_oracle.rs::test_fixtures | h13, tests | low | mechanical | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R594 | fk-5854202d4aed | tooling | crates/reify-lsp/src/diagnostics.rs::EvalState | tests, h9 | low | mechanical | weakened | filed:12427 |
| R595 | fk-14195f0a11d2 | tooling | crates/reify-lsp/src/diagnostics/eval_guard.rs | comments, h13 | low | mechanical | weakened | filed:9146 |
| R596 | fk-bbaf4d3260fd | tooling | crates/reify-lsp/src/server.rs | h14, tests | low | structural | confirmed | open |
| R597 | fk-74ce7cce677f | tooling | crates/reify-lsp/src/server.rs::build_cross_file_rig | h11 | low | - | weakened | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R598 | fk-bed8cadb429f | tooling | crates/reify-mcp/src/jsonrpc.rs::JsonRpcRequest | h10, h11 | low | - | confirmed | fixed:d5304700ef6b3357683cb5671300491f3fda72b3 |
| R599 | fk-cc4329a75e3e | tooling | crates/reify-mcp/src/types.rs::ParameterInfo | h12, h11 | low | mechanical | weakened | filed:8952 |
| R600 | fk-c7112257aa9f | tooling | crates/reify-test-support/src/ptodo_cite_marker.rs::has_liveness_marker | h11, h12, kind:cross-module | low | structural | weakened | open |

## Statements (live findings)

### R1 · fk-cf610e43d544 · high · filed:8988
`crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline` — h7, h3, h1

Cooperative cancellation reaches trampolines through two unrelated channels, and the trampolines in this slice disagree on which one they read. solve_elastic_static_trampoline takes `_cancellation: &CancellationHandle` and ignores it. It reads the thread-local `solver_progress::current_solve_dispatch_context()` instead, which `engine_compute.rs` fills from `Engine::active_solve_cancel`; that is the handle the GUI sets via `set_active_solve_cancel` (gui/src-tauri/src/engine.rs). modal_ops (run_modal_analysis, run_mechanism_modal, run_transient_response) polls only the `cancellation` parameter. In production that parameter is a fresh `CancellationHandle::new()` created per dispatch in engine_eval.rs and stored on `ComputeNodeData.running`. The only code that calls `.cancel()` on it is a branch the source itself labels dead ('Until then the branch is dead', engine_eval.rs). So the modal checkpoints poll a handle that production never cancels, and the elastic-static trampoline's signature advertises a parameter it does not honour.

**Proposal:** Pick one channel. Either have the engine pass the active solve cancel handle (or a handle linked to it) as the ComputeFn `cancellation` argument and delete the ambient read in elastic_static, or remove the parameter. Then add one e2e test that cancels through Engine::set_active_solve_cancel and asserts Cancelled from every registered long-running target.

### R2 · fk-3f6ee7ecd393 · high · filed:9118
`crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline` — h3, h4, h2, h12, comments

solve_elastic_static_trampoline is one function spanning lines 409-1578 that branches inline on five independent axes. (a) Calling overload (dims / body / field): it is inferred by sniffing positional Value variants ('[1] is GeometryHandle OR Undef AND [2] is a List'), and the body call is then normalised to placeholder 1 m dims, so every dims reader needs its own `!body_path` guard. (b) Shell vs tet route. (c) Material model (iso / aniso / heterogeneous). (d) Adaptive lane (none / uniform / gmsh-localized, with runtime fallback). (e) Realized mesh present or absent. It returns at 11 points and builds the ElasticResult field list twice, once for the shell arm and once for the tet arm. More than half of its lines are comments, including several PERF NOTE blocks addressed to reviewers.

**Proposal:** Make the overload explicit: register the body overload with its own entry point, or pass an overload tag, instead of sniffing Values. Split the trampoline into a decode stage that produces a typed request, a route selection that returns an enum over (shell / tet × adaptive lane), and per-route solvers, each returning a typed result that one ElasticResult builder turns into a Value.

### R4 · fk-38811e6f7300 · high · filed:8845
`crates/reify-stdlib/src/dynamics/eval.rs::closed_chain_inverse_dynamics` — h11, h1, h4, comments

closed_chain_inverse_dynamics repeats snapshot_inverse_dynamics's mechanism/snapshot marshalling instead of sharing it. The repeated steps are: the per-body at/id extraction, parent_idx from joint_parents, topo_order plus its inverse permutation, the motion subspaces, slicing q̇/q̈, the snapshot world_transform index, and the RneaLink build loop. The copies have already diverged. The open chain computes `compliance` through joint_compliance (spring and damping), while the closed chain hard-codes `compliance: None`. The closed chain's comment justifies this as 'mirrors the open-chain snapshot literal above (`snapshot_inverse_dynamics`), which also passes `None`', which is false. As a result, a flexure joint inside a loop-closed mechanism silently loses its spring and damping torque, and no diagnostic reports it. Both functions are around 225 lines with deep Option-early-return chains.

**Proposal:** Extract one `MechanismTree` parse: from (mechanism, snapshot, n_tree, q̇, q̈, positions) to a typed struct holding links, ordering, dof_counts, at_joints and ids. Both paths build from it. The closed chain then gets compliance either through that parse or through an explicit, named refusal. Delete the false parity comment.

### R5 · fk-88643a4cc993 · high · filed:9017
`crates/reify-eval/src/engine_constraints.rs::check` — h7, h10, h5

Engine::check's verdicts for three constraint families depend on which other public Engine calls ran before it, not on its arguments.

Three check-time passes read Engine side tables that only other public surfaces populate:
- dispatch_constraints reads achieved_repr_tol. That table is written only by tessellate_realizations or tessellate_snapshot, and only after set_capture_repr_tol(true). An empty table turns every RepresentationWithin into Indeterminate.
- measure_dfm_rules and measure_gdt_conformance inject kernel handles from realization_handles. That table is written only by the Build/BuildSnapshot surfaces and cleared only at the next Build entry.

check's rustdoc states the required sequence: callers 'must call set_capture_repr_tol(true) followed by tessellate_realizations(&compiled) before calling check()', and DFM needs a subject 'realized by a prior build() call'. The sequence is spelled at exactly 1 of the 6 non-test check() call sites: reify-cli cmd_check's no-purpose arm (main.rs 907-918). The other five silently get Indeterminate or no DFM/GD&T measurement: the CLI --purpose arm, reify-lsp analysis.rs and diagnostics.rs, GUI EngineSession::check_with_solve_slot, and GUI preview.

In the GUI, check runs before that reload's tessellate_snapshot. It also runs right after reset_geometry_for_reload, which resets the kernels and the realization cache but not realization_handles. So check-time DFM/GD&T can only see handles left by an earlier export build, which now dangle (InvalidReference → Indeterminate, thanks to OCCT's monotonic ids). reset_geometry_for_reload's own contract ('exactly once per whole-file reload … never on a slider edit') is kept only by its single GUI call placement (engine.rs 1556).

**Proposal:** Make the measurement an input. Either have check take (or build itself, behind a flag) a MeasurementContext holding achieved_repr_tol and the realization→handle map produced by an explicit realize/tessellate step, or expose a single check_with_geometry(module, CheckGeometry) entry that runs realize → tessellate → check in one call. Then the CLI, LSP and GUI choose a posture instead of a call order. Clear realization_handles in reset_geometry_for_reload, or make it part of the same per-build reset.

### R6 · fk-e9cceaaac89a · high · open
`crates/reify-eval/src/engine_constraints.rs::replace_superseded_constraint_diagnostics` — h12, h11, h10

A Diagnostic carries no structured link to its constraint. Retracting a stale `constraint {subject} indeterminate` claim after a verdict upgrade therefore parses message text, and three consumers do it with three different matchers. replace_superseded_constraint_diagnostics uses `d.message.starts_with(claim)`. Engine::build's 4229 merge loop (engine_build.rs, the two `d.message.contains(&needle)` sites) uses a bare substring match. reify-cli main.rs uses an exact-subject parse (indeterminacy_subject_in / is_falsified_indeterminacy). The CLI leg was moved to the exact parse by task 5748 precisely because a substring match let a verdict for `Foo#constraint[1]` delete the still-true warning for `Foo#constraint[10]`. The engine_build leg still has that defect today. The grammar is produced at two independent format! sites: reify-constraints/src/lib.rs (SimpleConstraintChecker) and engine_constraints.rs::Engine::dispatch_constraints. It is then rewritten by Engine::labeled_diagnostics through `message.replace(id_str, label)`. Task #7991 tracks the convergence and is pending at low priority.

**Proposal:** Do what #7991 describes, at higher priority. Attach the ConstraintNodeId to verdict diagnostics structurally at push_constraint_result / the checker boundary, then replace all three matchers with one structural comparison so the engine_build over-match disappears.

### R7 · fk-59c46755d24c · high · filed:8976
`crates/reify-eval/src/topology_selectors.rs::parse_flat_number_object` — h12, h11, tests

Geometry kernel query replies for points, directions and bounding boxes (GeometryQuery::Centroid, BoundingBox, FaceNormal, EdgeTangent and others) cross the GeometryKernel seam as Value::String JSON text, and reify-eval decodes that text with four independent hand-rolled tokenizers: topology_selectors::parse_flat_number_object (wrapped by six pub(crate) parse_* functions and reached from geometry_ops, selector_vocabulary_v2 and engine_constraints), engine_build::parse_bbox_all_extents, primitive_attribute_seed::parse_normal_z and primitive_attribute_seed::parse_bbox_xyz_min. engine_build's own doc says parse_bbox_xyz_min 'parses the same format' and was left out of scope. Structured carriers already exist: Value::Point and Value::BoundingBox{min,max}. geometry_ops::dispatch_bounding_box turns the JSON string back into Value::BoundingBox. The parsers disagree on edge cases (parse_flat_number_object rejects unknown keys; the bbox_z variant tolerates the other four extents by an inline whitelist), and test mocks already carry a different shape ({"min":{..},"max":{..}} in harness_stress_scenarios/stress_query_consistency.rs) that the production parsers would reject.

**Proposal:** Make the GeometryKernel reply typed for these queries: kernels return Value::Point/Value::Vector/Value::BoundingBox (or a GeometryQueryReply enum), and the four tokenizers and six wrappers are deleted. dispatch_bounding_box becomes a pass-through.

### R9 · fk-45720632d5bd · high · filed:7440
`crates/reify-kernel-occt/src/register.rs::OCCT_KERNEL_VERSION` — kind:defect, h11, h1, tests

OCCT registers the wrong library version. OCCT_KERNEL_VERSION is the hand-typed literal "7.9.3", and its doc says it is "stamped against the prebuilt OCCT 7.9.3 in /opt/reify-deps". But reify links system OCCT: on this host libTKernel.so -> libTKernel.so.7.8 -> libTKernel.so.7.8.1, Standard_Version.hxx has OCC_VERSION_COMPLETE "7.8.1", and build.rs bakes REIFY_OCCT_SONAME, which occt_soname() returns as "7.8". check-manifold-deps.sh pins OCCT_ACCEPTED_SONAMES=(7.8), and CLAUDE.md and step_io.cpp's 'WHICH OCCT' block say the writer is 7.8. step_io.cpp contradicts itself, saying 'The linked OCCT 7.9.3 DOES support AP242DIS' about 150 lines earlier. The value feeds KernelRegistration::version, which kernel_pin_diagnostics arm 3 compares byte-for-byte against a reify.toml [kernels] pin. So a user who pins the version actually loaded (occt = "7.8.1" or "7.8") gets a KernelVersionMismatch ERROR, and a pin of "7.9.3" passes while the binary runs 7.8.1. The pin gate certifies a version that is not running. Nothing tests the constant against the linked library: kernel_version_enforcement.rs's match case pins occt = OCCT_KERNEL_VERSION, which is true by construction. The other four kernels' constants (GMSH 4.15.2, OPENVDB 13.0.0, MANIFOLD 3.5.0, FIDGET 0.4.3) match their installs today, but they are also hand-typed copies of facts that build.rs, the deps VERSION stamp or Cargo.lock already hold.

**Proposal:** Derive OCCT_KERNEL_VERSION at build time from what build.rs resolved. Read OCC_VERSION_COMPLETE from the resolved include_dir's Standard_Version.hxx, or reuse REIFY_OCCT_SONAME, and emit it with cargo:rustc-env. Do the same for gmsh and openvdb from their resolved SONAMEs. Add a test asserting the registered OCCT version agrees with occt_soname() at major.minor. Fix the step_io.cpp AP242 comment. Choosing the full maintenance version over SONAME major.minor is a small design choice about pin granularity.

### R17 · fk-56ab10717af1 · high · filed:12413
`gui/sidecar/src/streamEvents.ts::mapStreamEvent` — kind:defect, kind:critical-path, tests, h1

The chat panel never receives a tool result from the real claude CLI. mapStreamEvent handles only 'assistant' and 'result' events, and mapToolResultBlock runs only on blocks inside an assistant message. The claude CLI's stream-json output carries tool_result blocks in 'user' events (the tool's reply turn), and mapStreamEvent maps those to nothing. The suite pins this: streamEvents.test.ts 'maps a user event to nothing', and every tool_result fixture (streamEvents.test.ts toolResultBlock inside assistant(...), and session.test.ts 'tool_result emits correct tool_name…' and 'clear_session during an in-flight invocation…') puts tool_result inside an assistant event, a shape the CLI does not emit. No recorded real CLI stream exists in the repo to check the fixtures against. The defect predates this window: the pre-refactor session.ts also read tool_result only under event.type === 'assistant', and the #9284 refactor carried it into the reducer. Downstream, claudeStore's 'tool_result' arm never fires, so every ToolCallCard stays 'pending'. Separately, MCP tools reach the frontend under their CLI names (mcp__reify-debug__reify_update_source), so ToolCallCard's toolName === 'reify_update_source' / 'reify_get_parameters' branches (resultSummary, isSourceUpdateDiff) cannot match even after results flow.

**Proposal:** Map tool_result blocks from 'user' events in mapStreamEvent, keeping the toolNameById naming. Replace the assistant-embedded fixtures with a recorded claude -p --output-format stream-json transcript that includes one tool round-trip, and drive both the reducer tests and one session test from it. Carry the tool's server and bare name as separate fields in the tool_call/tool_result outbound messages, so the frontend can match 'reify_update_source' without string-stripping 'mcp__reify-debug__'.

### R18 · fk-05311be442e6 · high · filed:8941
`gui/src-tauri/src/engine.rs` — h14, h9, h6, tests

engine.rs is one file holding EngineSession plus about ten independent pure-function groups, none of which reads EngineSession state. The groups: Value-to-DTO projection, display routing/appearance, tensegrity extraction, mechanism descriptors and AST bind resolution, entity tree, value-string/unit parsing (about 700 lines incl. COMPOSED_UNIT_INDEX), write_file_atomically, line/col mapping, FEA sampling/channels (about 600 lines), startup cache sweep. Because these groups have no module boundary, tests pin them through crate-private reaches: 28 `#[cfg(test)] pub(crate) fn *_for_test` helpers on EngineSession, used about 230 times. These include cache injectors (override_parsed_cache_for_test, override_line_offsets_cache_for_test, override_consumed_idents_cache_for_test) and CoreState invariant-breakers (break_module_name, inject_compiled). About 20 pub(crate) free functions are also imported by tests by path (apply_fea_channels 12 times, parse_value_string_for_cell 11, extract_joints_from_mechanism 6, …). Those free functions are in effect the public interfaces of submodules that don't exist yet. The 22,615-line engine_tests.rs mirrors the same groups.

**Proposal:** Split along the measured partition (h14_measurements). Each candidate is a downward-only module (engine/units.rs, engine/fea_channels.rs, engine/mechanism.rs, engine/tensegrity.rs, engine/display_routing.rs, engine/entity_tree.rs, engine/projection.rs) that takes explicit compiled/check/values arguments. EngineSession and its cfg(test) impl stay in engine.rs. Each module's pub(crate) functions become its stated interface, and its tests move beside it.

### R20 · fk-252aa009dcdc · high · filed:9077
`gui/src/App.tsx::App` — tests, h9, h7

App (and engineStore.subscribeToEvents) reach the IPC layer by importing ./bridge directly rather than taking it as a dependency, so every App-level or store-level test must replace the whole module with vi.mock('../bridge', factory). Dropped keys in those hand-written factories caused three recorded defects (tasks 6035, 6039, 6045, replayed in bridgeMockContract.test.ts), and the response was a source-text parser over test files (bridgeMockContract.ts) plus a coverage test, rather than an injection seam. App.tsx also imports viewPersistence twice, once as a namespace, with a comment saying the namespace exists 'so vi.spyOn in tests intercepts the call'. The codebase already has the injected pattern for some collaborators (createMechanismStore({getMechanismDescriptors}), createDefPreviewActivation, createEditorSelectionSync) but not for the bridge.

**Proposal:** Give App a bridge port (an object typed as the subset of ./bridge it uses) via a prop or context with the real module as default, and have engineStore.subscribeToEvents accept its subscription functions; tests then build one typed fake from a shared factory, tsc enforces completeness, and the source-parsing guard and the namespace-import-for-spyOn can go.

### R21 · fk-f8341b03985e · high · filed:12414
`gui/src/editor/Editor.tsx::Editor` — kind:defect, kind:deep-read, h10, h11

An F2 rename that edits a file open in an inactive tab silently throws away that tab's unsaved edits. Editor's applyOpenInactive sink builds the new text as applyTextEditsToString(file.content, edits). file.content is the store snapshot, which the anti-loop rule keeps at the on-disk text while the user types. The sink then saves that text to disk, sends it to the LSP with changeNow, and calls fileStates.delete(key). The deleted cache entry is the only place a dirty inactive tab's unsaved buffer lives. On switch-back the file-switch effect finds no saved state and rebuilds the view from the store, so the edits are gone, with no prompt. The only test of this sink (Editor.test.tsx, 'a rename into an open-but-inactive buffer bumps only that buffer version') uses a clean buffer. ALSO, at the same anchor: The LSP server's copy of a document can differ from what the editor shows while both sides agree on its version, so position requests are answered against the wrong text. (a) Switch back to a dirty tab: the file-switch effect restores the cached dirty EditorState but calls lspSession.open(newUri, newContent), where newContent is the store content, i.e. the disk text. (b) After an external reload of a clean active file, the sync effect dispatches the new text with userEvent 'sync.external'. The updateListener returns on that annotation before session.change, so no didChange is sent. In both cases rename.ts's skew guard (versionsDisagree) compares only version numbers. A rename pressed right after either event therefore gets edits computed against text the view no longer holds, and applyActive applies them to the live buffer. Hover, goto-definition, references and highlights are answered against the stale text too. The session's own contract says the server holds what is on screen (onceServerIsCurrent). ALSO, at the same anchor: Key scenario 'editing re-evaluates and updates the mesh': the last edits made in a file within EDITOR_DEBOUNCE_MS (300 ms) of switching tabs never reach the engine. The file-switch effect runs clearTimeout(debounceTimer). That timer's closure would have sent updateSource(path, update.state.doc) for the outgoing file, and its path and text were already correct. Nothing on the switch-back path resends: the file-switch effect sends only LSP notifications, and handleReEvaluate covers only an explicit re-evaluate. So the viewport and constraints show an evaluation of older text than the dirty buffer holds, with no indication, until the next keystroke in that file. Commit 43b3cff5b9e (RC-04, 2026-03-22) added the cancel to stop 'stale' calls. The LSP half has since been redesigned so a pending change outlives a switch (lspDocumentSession.change sends a different document's pending change first); the backend half was not.

**Proposal:** When the inactive tab is dirty, apply the edits to the cached EditorState's doc (fileStates.get(key)) rather than to file.content. Keep the result as that tab's cached state and leave it unsaved. Alternatively, refuse the rename for that file and say why. Add an Editor test: make a tab dirty, switch away, rename into it, switch back, and assert the unsaved edit and the rename are both present. The choice between applying in place and refusing is a design decision. ALSO: Make the session's document text come from the view in both places. On switch, open with view.state.doc.toString() after setState, not with the store content. Route sync.external transactions to session.change (or changeNow) while still skipping markDirty and updateSource. Pin both with Editor tests that assert the didOpen/didChange payload equals the view's doc. ALSO: On switch, flush the pending updateSource for the outgoing path instead of cancelling it: keep the pending path and text and send it, the same rule lspDocumentSession applies to didChange. Add an Editor test: type, switch tabs within the debounce window, and assert updateSource was called with the outgoing file's final text.

### R23 · fk-14c3de3a675c · high · filed:8840
`crates/reify-stdlib/src/loop_closure.rs::value_for_joint` — h11, h12, h3, comments

The per-joint-kind codec between JointValue and the dimensioned Value that transform_at consumes has no single home. loop_closure::value_for_joint (pub(crate)) and snapshot::wrap_jointvalue_for_joint (private) have identical bodies; the snapshot copy's doc even says it 'mirrors loop_closure::value_for_joint'. The inverse direction (loop_closure::jointvalue_from_bound_value) and a partial third encoder (snapshot::wrap_midpoint_for_joint) also match on raw kind strings. Only joint_range_midpoint and is_zero_dof_joint dispatch through the typed JointKind via joint_kind(), whose own doc concedes it is not the SPOT for the value encodings. The binding-resolution ladder (direct binding, then coupling-tracks-parent, then fixed sentinel, then range midpoint) is likewise implemented twice: loop_closure::resolve_joint_value and snapshot::value_for. The copies have drifted. resolve_joint_value returns Planar/Sphere/Cyl midpoints for unbound multi-DOF joints. snapshot::value_for keeps only JointValue::Scalar midpoints (`_ => None`), so by code read the open-chain FK path yields None (and so Undef) for an unbound planar, spherical or cylindrical joint. Its comment still claims 'joint_range_midpoint returns None for planar' pending #2670, and #2670 is done. Adding a joint kind is a compile error only in joint_range_midpoint; the other four string matches fall to `_ => None` silently.

**Proposal:** Give JointKind (in loop_closure_value.rs, where JointValue already lives) the codec as exhaustive methods: encode(&JointValue, parent kind) -> Option<Value> and decode(&Value) -> Option<JointValue>. Make one pub(crate) resolver for the binding ladder. Have snapshot's open-chain and closed-chain post-process paths call that resolver and encoder, then delete wrap_jointvalue_for_joint, wrap_midpoint_for_joint and the duplicated ladder in value_for.

### R24 · fk-6a6bbd16da97 · high · filed:8837
`crates/reify-stdlib/src/mechanism.rs::make_loop_closure_record` — h12, h10, h11, h7

append_body knows which closing-edge class it recorded: parent-conflict, or cycle/self-loop. It knows which body is the closing one, and which error it raised. make_loop_closure_record and make_body_record then erase that into string-keyed Value::Maps. Every consumer re-derives the class from structure. loop_closure_solver::mechanism_loop_closure_chains and snapshot::parent_conflict_closing_body_ids classify Cycle vs WellFormed by whether chain_b contains the closing joint anywhere (closing_side_contains_closing_joint). The doc comments on that predicate run about 40 lines explaining why a tail test is wrong. dynamics::eval::closed_chain_inverse_dynamics assumes 'Mechanism builder appends closing-edge bodies at the end, so the first n_tree entries are the spanning-tree bodies', taking tree_bodies = bodies[..n_total - n_lc]. append_body enforces no such order: it pushes every body in call order. So by code read, an open body() after a closing one is dropped from the tree and the closing body is counted as a tree body. reify-eval engine_eval::detect_mechanism_errors hardcodes the 'duplicate_solid' discriminator, so 'world_parented_closure' has no diagnostic (#7354, pending, covers only that error half). The record is parsed independently in two places: loop_closure::extract_loop_closure_chains and loop_closure_solver::mechanism_loop_closure_chains, each with its own strip_world_sentinel.

**Proposal:** Make the edge class, the closing-body id and the error kind typed at construction. The cheap step is to stamp a 'class' discriminator and keep the existing body_id on each loop_closure record, have dynamics select tree bodies by excluding those body_ids rather than by position, and route detect_mechanism_errors through a discriminator-to-DiagnosticCode table (the shape #7354 proposes). The deeper step is a typed MechanismRecord / LoopClosure struct carried in OpaqueState or a StructureInstance, parsed once at the stdlib boundary, with extract_loop_closure_chains and mechanism_loop_closure_chains merged into its one reader.

### R26 · fk-f584626a8627 · high · filed:8840
`crates/reify-stdlib/src/snapshot.rs::value_for` — h11, tests, comments

The policy that resolves a joint's motion value (direct binding → coupling follows its parent → fixed sentinel → range midpoint) and wraps it as a transform_at argument is implemented twice. snapshot.rs has value_for + wrap_midpoint_for_joint + wrap_jointvalue_for_joint for the FK walk. loop_closure.rs has resolve_joint_value + direct_binding_value + value_for_joint for the solver inputs. wrap_jointvalue_for_joint is a line-for-line copy of loop_closure::value_for_joint, which is already pub(crate). The copies have diverged on multi-DOF. snapshot's midpoint fallback unwraps only JointValue::Scalar, so an unbound planar/spherical/cylindrical joint in an OPEN chain makes the whole snapshot Undef. The loop_closure copy resolves the same joint's midpoint for closed chains. The test snapshot_with_unbound_planar_returns_undef pins the Undef. Its doc justifies it with 'joint_range_midpoint returns None for planar … deferred to #2670', but loop_closure.rs's joint_range_midpoint_planar_returns_planar_midpoint asserts Some(Planar([0.5,0.5,π/2])), and task #2670 is status done.

**Proposal:** Make loop_closure's typed resolve_joint_value + value_for_joint the one resolver. snapshot's joint_local_transform should call `value_for_joint(joint, &resolve_joint_value(joint, bindings)?)` and delete value_for and both wrap_* functions. Rewrite the pinned test to assert the midpoint pose.

### R27 · fk-4531a4fb1769 · high · filed:12411
`crates/reify-stdlib/src/trajectory/marshal.rs::value_to_modal_model` — kind:defect, h10, h1, tests, kind:critical-path

Key scenario 'simulate_trajectory runs FK + inverse dynamics + modal superposition end to end': the modal forcing is built from incompatible spaces. modal_analysis.ri declares Mode.shape : List<Vector3<Dimensionless>>, one vector per FE node. marshal::value_to_modal_model flattens it into ModeDesc.force_projection, of length 3·n_nodes. simulate::simulate_trajectory_core takes the dot product of that vector with the per-joint generalized force tau from RNEA, of length n_links. forces_to_forcing_history truncates both to their common length (`common_len = f_at_t.len().min(shape.len())`). So a mode's forcing is tau_0·(node 0 x) + tau_1·(node 0 y) + …: it depends on the mesh's node numbering and means nothing physically. Every effector location's per-mode participation is fixed at 1.0 (value_to_mechanism_model), whatever the shape is at the effector. Nothing checks the lengths or warns. The only physically meaningful output left after the identity-FK placeholder (carried fk-6166c9f2a331) is the scalar vibration magnitude, and it is wrong for any real ModalResult. Coverage cannot catch this. The simulate unit tests use force_projection: vec![1.0], and so does the TOTS canonical model. The reify-eval-fea-tests simulate_trajectory_compute_node fixture hand-builds a 1-node shape and documents the truncation as intended: its doc says a Z-only shape 'would project to zero and excite NO vibration', so the shape is aligned with X to make the test fire. No test feeds a modal_analysis result into simulate_trajectory. #11759 (TOTS bounds only joint 0) is adjacent but covers a different defect. A search of the task store found no task for the projection.

**Proposal:** Decide the mapping from joint-space forces to modal coordinates: a per-mode participation vector in joint-DOF space, derived from the mechanism and the mode shapes at the joints' attachment nodes. A design is needed (it depends on the assembly-modal connection-graph work). Until one lands, refuse instead of truncating: when a shape's length is not the mechanism's DOF count, return Undef with a coded diagnostic from simulate_trajectory_value and the TOTS arm. Rename force_projection to say what it holds. Add one test that drives simulate_trajectory from a real modal_analysis output.

### R30 · fk-cc0c02b0896b · high · filed:12406
`crates/reify-compiler/src/entity.rs::compile_entity` — kind:defect, inv-sf-3, h10, kind:deep-read

A structure body that declares one member name twice compiles with no diagnostic. The first declaration is kept and the second is dropped. I probed this with the release binary (/home/leo/src/reify/target/release/reify, built 2026-12-16 from an ancestor of the pinned main). (a) `let a = 1mm; let b = a * 2; let a = 5mm` gives `reify check` exit 0, and `reify eval` prints S.a = 0.001 m and S.b = 0.002 m. The 5mm declaration vanishes. (b) `param p : Length = 1mm; param p : Length = 9mm; constraint p > 5mm` gives S.p = 0.001 m with no duplicate diagnostic. The user sees a constraint VIOLATED by a value they overrode. (c) `param p : Length = 1mm; let p = 7mm` gives the misleading `error: parameter 'p' declared `Real` but its initializer evaluates to `Scalar[Length]`` and no word about the name collision. The member-level code has no duplicate check. The duplicate machinery in entity.rs, entities_phase.rs and pre_pass.rs covers match-arm clusters, sub overrides, connect autos and top-level entities (record_or_report_duplicate), never let/param members. reify-core has no DiagnosticCode for it either: the codes are DuplicateProgramField, DuplicateMemberKey, DuplicateAmbientDefault and DuplicateDefinition. search_tasks found no task for this.

**Proposal:** Add a per-body member-name uniqueness check in compile_entity's pass 1, where names are registered. It covers top-level let/param/sub/port and, per arm, guarded members, matching the same-name-across-where/else rule let_kind already honours. It emits a coded Error naming both spans, through one helper like ctx.record_or_report_duplicate. Pin it with behavioural tests for let/let, param/param and param/let. No design choice beyond picking the code.

### R31 · fk-5a6c2aff4589 · high · filed:8898
`crates/reify-compiler/src/expr.rs::compile_expr_guarded_with_expected_inner` — h1, h10, h11

compile_expr types every geometry-constructor call (is_geometry_function: box, cylinder, union, sweep, ...) as Type::dimensionless_scalar(), a placeholder that misstates the value's kind. Every consumer that needs the truth has to undo it, either by re-checking the callee name or by overriding the type. conformance/mod.rs (3 sites), geometry.rs (2) and geometry_traits_inference.rs (2, is_geometry_operand) call is_geometry_function on the FunctionCall name. entity.rs sets cell_type explicitly to Type::Geometry and List<Geometry> in two Let-arm branches because 'the general expression compiler types geometry-function calls as dimensionless scalars'. A list literal of geometry calls is typed List<Real>, which a geometry_traits_inference test pins as 'the shape real compilation produces'. The conformance doc points at `expr.rs:782` for the placeholder; the arm is actually at line 3627.

**Proposal:** Type geometry-constructor calls as Type::Geometry in the ladder arm, and remove the name-sniffing fallbacks and entity.rs overrides that compensate for the placeholder. If some consumer depends on the scalar placeholder for content-hash or diagnostic reasons, give it its own explicit marker instead of borrowing a value type.

### R32 · fk-5614064dc90d · high · filed:12407
`crates/reify-compiler/src/geometry_query_hoist.rs::hoist_queries_in_expr` — kind:defect, h1, h12, tests, kind:deep-read

The inline geometry-query hoist mints `__geoq_<N>` from a counter that starts at 0 and never checks the names the body already declares. The language does not reserve the `__` prefix: reserved_names.rs has no such rule, and a user `let __geoq_0` parses and compiles. Probe with the release binary: `let __geoq_0 = box(10mm,10mm,10mm); let v = volume(sphere(5mm)); let w = volume(__geoq_0)` checks clean and evaluates S.w = 5.236e-7 m^3. That is the sphere's volume, not the box's 1e-6 m^3, with no diagnostic: a silent wrong value. The DesugaredMembers::query_only_names and make_synthetic_geometry_let docs both state that a user-authored `let __geoq_0 = box(...)` 'is unaffected' / 'keeps ordinary product-geometry semantics', which is untrue once any inline query is in the same body (heuristic 1). The only test, geometry_query_inline_arg_tests.rs::user_authored_geoq_prefixed_let_is_not_query_only, has no co-resident inline query, so it cannot see the collision. The same unreserved prefix means something different elsewhere: source_unit_paths.rs::template_member_of_kind treats every `__`-prefixed cell as absent (`!member.starts_with("__")`), ctor_members filters `__count_` by prefix, and entity.rs has AUTO_TYPE_PARAM_PLACEHOLDER_PREFIX `__auto_` (heuristic 12).

**Proposal:** Two designs. (A) Reserve the `__` prefix for user identifiers at parse time or in the compile pre-pass, with a coded Error, so synthetic names cannot collide and the prefix filters become sound. (B) Keep user `__` names legal: mint hoist names that avoid every declared member name, and replace the prefix tests in source_unit_paths/ctor_members with a typed synthetic-origin flag on the value cell. Either way, add the co-resident-query regression test and fix the two docs.

### R35 · fk-d1ebb866f47b · high · open
`crates/reify-eval/src/cell_commit.rs::commit_cell_result` — h10, inv-1, h11

docs/invariants.md registers INV-EVAL-1 (atomic four-leg cell commit) with mechanism 'type (commit_cell_result primitive, CacheLeg::Skip)'. The module doc claims 'no call path can write a subset of the legs by omission'. That holds only for callers that choose the primitive. CacheStore::record_evaluation, record_evaluation_with_freshness and record_evaluation_propagating_freshness are all `pub`. engine_eval.rs still hand-rolls value-cell commits that write values/snapshot/cache/journal inline in at least 7 places the module doc does not list as exemptions: write_solved_pinned_connector_autos, the auto-solve result write in eval at ~6408, reeval_cone_cell (the very site DeterminacyRule::DeriveFromValue was minted for), two eval_cached arms, and evaluate_params_and_lets_unified's Auto pre-seed. These are in addition to the 4 documented failure-path writes and the documented reserve_preserving_determinacy_direct.

**Proposal:** Make the CacheStore value-write methods pub(super) or route them through a sealed handle that only cell_commit (and the named failure-shape entry point) can construct. Migrate the 7 sites or list each one in the module doc. Update the invariants.md mechanism column to match what actually enforces it.

### R36 · fk-3ee0f9a51f25 · high · open
`crates/reify-eval/src/cell_eval_ctx.rs::cell_eval_ctx` — h10, h11, comments, tests

docs/invariants.md registers INV-EVAL-2 ('Engine cell-eval contexts always carry determinacy, runtime-diagnostics sink, and containment') with mechanism 'type (required-args constructor)'. In practice the type is opt-in. The free function has 11 call sites, while 21 live production sites still hand-build contexts through the optional eval_ctx_with_meta(...).with_determinacy(...) builder. 20 of those 21 omit .with_containment, and 11 also omit .with_runtime_diagnostics. One example is the edit_source Let re-eval at engine_edit.rs:3721. The module doc says the old Engine::cell_eval_ctx method coexists 'until δ/ε (#5056/#5057) migrate their remaining call sites'. Both tasks are done. The method is now dead (cfg_attr(not(test), expect(dead_code))) and is kept only so a parity test can call it.

**Proposal:** Make the optional-capability builder unreachable for cell evaluation (narrow eval_ctx_with_meta's visibility to cell_eval_ctx.rs or rename it to a non-cell use). Migrate the 21 sites, or record a per-site exemption. Add a ratchet that counts .with_determinacy( outside cell_eval_ctx.rs. Delete the dead Engine::cell_eval_ctx and its parity test, and fix the stale coexistence paragraph.

### R37 · fk-5a5387d1ab91 · high · filed:12422
`crates/reify-eval/src/compute_targets/elastic_static.rs::solve_elastic_static_trampoline` — h4, h2, comments, kind:deep-read

solve_elastic_static_trampoline is one 1,232-line function. About 590 of those lines are comments, and indentation reaches about 9 levels. It grew from 1,160 lines at the previous review (0e60fa138d) even though the stdlib_inputs decode extraction landed in between, and the file has taken 122 commits since 2026-10-15. Its body runs sequential phases, each with its own early-return outcomes:
- body-overload normalization;
- the AsPrintedZones degraded guard;
- material, geometry, load and support decode;
- shell-route classification;
- the pre-solve advisories;
- too-thick refusal;
- the shell solve;
- warm-state recovery;
- progress and cancel plumbing;
- the tet solve;
- a-posteriori adaptive refinement (about 330 lines inline);
- resampling and result build.
About 15 `return ComputeOutcome::…` sites are scattered through it. Every elastic-static change edits this function. The file's production part is 5,067 lines, 46% comment lines.

**Proposal:** Factor the phases into named functions that return typed intermediates: decode into one DecodedElasticInputs struct, plan the route (shell vs tet plus its refusals) into one RoutePlan, and move adaptive refinement and result assembly into their own functions. The trampoline then composes them, and early outcomes flow from a single Result. Coordinate with λ #9118 and μ #9119, which already own the single RouteFailure→ComputeOutcome site, so the factoring and their sites land together.

### R38 · fk-23c462ee8918 · high · open
`crates/reify-eval/src/engine_admin.rs::propagate_freshness_only` — h6

Two structurally disjoint invalidation walks existed: the freshness-unaware dirty cone and propagate_freshness_only, built for async compute completions and never called in production, so an async completion never invalidated dependents; Freshness::default() = Final made an absent cache entry read as authoritative. The briefing lists gating.rs Phase-A hooks as retained dead code awaiting #5023 — verify whether the dead walk was wired, deleted, or is still a retained parity obligation.

**Proposal:** -

### R39 · fk-f7e4716af878 · high · filed:9159
`crates/reify-eval/src/engine_build.rs::build_with_geometry_output` — h11, h3, h10

Four entry points each hand-copy the per-template realization walk around execute_realization_ops: build_snapshot, build_with_geometry_output, tessellate_from_values and distance_between_placed. Each repeats module_named_steps seeding, step construction, demand lookups, assembling a RealizationOpsInput with up to 11 chained with_* calls, and the post-call write-back. Each makes its own inline choice per axis. Cross-let seeding: build only. Schedule-ordered BuildStep walk: build and tessellate only, built from a 30-line block duplicated verbatim in both. demanded_repr: compute_demanded_reprs in build, build_snapshot and distance; voxel_pipeline_demand_overrides in tessellate. demanded_boundary: false on tessellate. prefer_kernel: None on distance. morph_io: disabled on tessellate and distance. module_binds_selector: build paths only. realized_reprs: build only. produced_repr/produced_kernel/input_cone_hash write-back: build and build_snapshot only. mark_realization_failed: build and build_snapshot only. reset_per_build_state: absent from distance, so its dispatches pile onto the previous build's tallies (documented in engine_admin.rs). distance_between_placed carries the contract only as a comment: 'any changes to the realization execution or terminal_handles bookkeeping in build() must be mirrored here'.

**Proposal:** Model each surface as a value, e.g. a SurfacePolicy built from BuildSurface (seeding set, schedule source, demand source, morph enablement, write-back sink). Have one per-template walk take the policy and a write-back sink trait, so each axis is a single decision in one table, not inline at four call sites. Engine-scoped postures (mesh_contract_mode, long_chain_threshold) would then be read once by the walk instead of being threaded per call.

### R40 · fk-53997e96ef7c · high · open
`crates/reify-eval/src/engine_build.rs::execute_realization_ops` — h4, h2, h6, comments

Engine::execute_realization_ops is one 2,317-line associated fn (1,095 code lines, 1,212 comment lines) nested up to 16 levels deep. It contains the whole per-realization pipeline inline. Inside the op loop, the Ok(geom_op) match arm runs about 1,200 lines (7734-8936) and holds: selector pre-hydration, dispatch plus BRep fallback, pragma warning, the multi-stage conversion recipe (the Some(plan) arm with conversions, about 630 lines, 7959-8589, containing a labelled 'convert loop, intermediate-cache inserts and attribute forwarding closures), and execute_with_history with attribute population (about 200 lines). After the loop, the success branch is about 750 lines and adds swept-kind recording, a selector tie-scan, the morph decision, an inline VolumeMesh terminal conversion (about 250 lines) and an inline Voxel terminal conversion, then the cache insert. Each terminal repr is an inline `if demanded_repr == ReprKind::X` block rather than a stage. It has grown about 29% since the 2026-07-05 survey measured ~1,794 lines.

**Proposal:** Split along the stages already present: (a) a per-op dispatch function returning a typed OpOutcome {handle, repr, attribute_history, intermediate_inserts} that the loop folds; (b) one function per terminal conversion keyed by demanded_repr (VolumeMesh, Voxel), each returning the new terminal handle and repr; (c) a commit/rollback function that owns intermediate_cache_inserts. Put these in a free-function executor module. That needs only Engine::DEFAULT_KERNEL_NAME and DEFAULT_TESSELLATION_TOLERANCE moved below Engine (see h14 partition).

### R41 · fk-263246810f8f · high · open
`crates/reify-eval/src/engine_edit.rs::edit_param` — h4, h5, h2, comments

Engine::edit_param is the production warm-edit path (reify-cli mcp_context.rs, GUI param edits). It is one 1938-line function: 883 comment lines and 977 code lines, brace depth 9, approximate decision count 115. It runs eight banner-delimited phases in sequence: main walk, composed fields, guard re-elaboration, resolution, resolution reseed, post-wave2 reseed, collection resize with forall re-elaboration, and realization eviction. They communicate through 28 function-scope locals, 12 of them `let mut` (values, new_snapshot, skipped, has_changed_parent, diagnostics, structural_mutation, phase1_reelaborated, …), each alive from its declaration to the return. The prose is mostly task provenance and review defence (142 comment lines cite task numbers; 31 are review-round or amend narratives, e.g. 'Verified (reviewer amend, round 2): a repo-wide grep…'), not a contract the next agent needs.

**Proposal:** Turn the eight phases into named methods over an explicit edit-transaction value. The value would own new_snapshot, values and the sinks, and each phase would return what the next one reads (phase1_reelaborated, structural_mutation, resolved ids). Move the provenance and review prose into commit messages or the PRD.

### R42 · fk-8dd6a16ea574 · high · open
`crates/reify-eval/src/engine_edit.rs::edit_source` — h11, h6, h10, kind:dead-parity-twin

Engine::edit_source has no production caller, yet it keeps a hand copy of each edit_param phase: guard re-elaboration, solver resolution, wave-2, post-wave2 reseed and collection resize. 301 non-comment lines sit in matching runs of 6 or more lines between the two (31% of edit_param's code, 37% of edit_source's). The longest run is the 96-line solver-resolution block. The copies are linked only by 'Paired with … change them together' / 'mirrors' comments, and they have already diverged in at least four places. (a) Post-wave2 reseed: task #4707 (d248baef96) relaxed edit_param's reseed to the full demanded downstream cone and added the same cone pass to cold eval (engine_eval.rs 'Task #4707: cold driver-ordered guarded-member downstream cone'). edit_source's copy is still 'BOUNDED to members ∩ demand — no downstream cone (matches cold semantics)', so its comment is now false. (b) Wave-2: edit_param's is guard-aware and deactivates inactive members. edit_source's still evaluates the default_expr of every wave-2 cell, which is the shape edit_param's comment gives as the reason the legacy wave was retired. (c) Eval contexts: edit_source's Phase 1 members, post-wave2 active members and collection-resize cells use eval_ctx_with_meta without determinacy or containment (4 sites). edit_param uses cell_eval_ctx there (INV-EVAL-2). This is forced by structure: PendingWarmSeedsGuard holds &mut self.warm_pool from line 3328 to line 4583, so `self` cannot serve as the ContainmentQuery. (d) Journaling: edit_source's post-wave2 active member and its collection-resize cells use bare values and snapshot inserts with no journal. edit_param routes both through commit_cell_result with CacheLeg::Skip (INV-EVAL-1).

**Proposal:** Decide what edit_source is for. If no consumer is planned, delete it with its 15 test files' calls and its instrumentation fields (last_role_flip_probes, last_diff_value_cells). If it stays, move the post-eval phases into shared methods that take an explicit structural context (reverse index, trace map, demand), and scope PendingWarmSeedsGuard so it no longer spans those phases. Then both entries run one copy with cell_eval_ctx.

### R43 · fk-3ca766d13afa · high · filed:8867
`crates/reify-eval/src/engine_eval.rs::Engine.eval_cached` — h11, h3, h4

Handling of a per-scope solve outcome has six hand-maintained arms, and they implement different step sets. The arms are: Engine::eval single-scope, Engine::dispatch_merged_cluster_solve, Engine::eval_cached single-scope, Engine::dispatch_merged_cluster_solve_cached, and engine_edit.rs's edit_param and edit_source solver blocks. Only the two cold arms do these steps: call solve_ranked_with_dispatch and emit W_SOLVER_OPTIMALITY_UNPROVEN, record objective_provenance, run materialize_dependent_cells (the joint-drive write-back its doc calls the PRD section 6.3 PRIMARY INVARIANT), emit E_OBJECTIVE_UNCONSUMED, record undef-cause solve failures, and stamp SnapshotProvenance::Resolution. All four warm/edit arms omit every one of these. The auto(free) non-uniqueness warning has a shared helper (push_merged_cluster_nonunique_warnings) used by 2 arms, while the other 4 inline the identical format string. Solver-value write-back is Started/Completed-journaled on the cold arms and a bare cache record with no journal on eval_cached. governing_objective's doc nevertheless asserts eval and eval_cached build a 'byte-identical solver invariant'. The arms are not copies of one another (code similarity 0.23 to 0.36), so the divergence is in what each arm does, not in its spelling.

**Proposal:** Give 'apply a SolveResult to a scope set' one owner. It takes the problem, solve result, optimality, pinned autos, a WritebackPolicy for cold or warm let re-propagation, and whether to record provenance. It returns the resolved ids and diagnostics. Each arm then varies only by the explicit policy values, so an intentionally absent step is visible as a policy choice rather than a missing line.

### R44 · fk-5534150bb053 · high · filed:8864
`crates/reify-eval/src/engine_eval.rs::Engine.evaluate_let_bindings` — h11, h4, h12

The cold path has two Let-cell evaluators that are near-copies: the Let arm of Engine::evaluate_params_and_lets_unified and Engine::evaluate_let_bindings. Each carries the same pre-eval Pending gate, the same @optimized compute-dispatch branch (with Final-gate reuse, Ok/Cancelled/Failed outcomes and six record_subpath_started insertions), and the same arch section 9.1 catch_unwind boundary. Each also carries the same symbolic-mint fallback and commit_cell_result call. Both copies special-case `target == "solver::elastic_static"` to call insert_shell_extract_upstream. That function indexes the FEA builtin's positional signature (arg_values[1..=3], arg_values[6]) and does a fn-local `use crate::compute_targets::{elastic_static, shell_solve}::...` (a deferred import) inside the generic evaluator. Task #5238 had to migrate the main let commit onto commit_cell_result twice, once per copy (bfd1ae1a54, 9fd6cabe30).

**Proposal:** Extract one `eval_let_cell(cell, ctx, pass: LetPass)` that both passes call, where LetPass carries the real differences. Move the shell-extract upstream insertion behind a per-target hook in the compute registry, keyed by target with a typed arg-binding view, so the generic evaluator names no target string and no positional index.

### R45 · fk-800d61acd5d0 · high · open
`crates/reify-eval/src/lib.rs::Engine` — h13, h9, h5, h11, kind:god-struct

`Engine` is defined at reify-eval's crate root with 67 fields (2 of them cfg-gated). Because it sits at the root, every child module can read its private fields. 15 files do so directly via `self.<field>` in production code: engine_admin 50 fields, engine_eval 35, engine_build 24, engine_edit 23, engine_constraints 15, engine_purposes 10, engine_compute 9, and 8 more. There are 23 `impl Engine` blocks across 18 files.

The struct mixes about 6 independent lifetime classes:
- configuration (build_scheduler, mesh_contract_mode, max_unfold_*)
- per-build side tables (topology_attribute_table, swept_kind_table, realization_handles, achieved_repr_tol, relate_static_facts)
- per-eval artifacts (functions, meta_map, objectives, compiled_fields)
- purpose state (5 maps)
- cross-edit caches (cache, warm_pool, realization_cache)
- test instrumentation (9 `last_*`/counter fields)

Each field's class is recorded twice. It appears in its lib.rs doc comment (8 doc mentions of `reset_per_build_state`). It also appears in `engine_build.rs::reset_per_build_state`'s exhaustive destructure, which groups fields under reset-every / reset-on-build / reset-on-tessellate / MUST-SURVIVE headings. The destructure turns a forgotten classification into a compile error, but not a wrong one. That function's own comment records such a misclassification: relate_static_facts was cleared on every surface, a 'silent WIPE' (#5415).

**Proposal:** Group the fields into owned sub-structs by lifetime class, for example `EngineConfig`, `PerBuildState` (with a `reset(surface)` method), `EvalArtifacts`, `PurposeState`, `Caches` and `Instrumentation`. Satellite files then borrow the sub-struct they need, and the reset becomes the sub-struct's own method. A new field's class is chosen by where it is declared, not by a comment plus a separate destructure.

### R46 · fk-32d11c0fd0ab · high · filed:8871
`crates/reify-eval/src/lib.rs::eval_ctx_with_meta` — h10, h11

docs/invariants.md registers INV-EVAL-2 ('Engine cell-eval contexts always carry determinacy, runtime-diagnostics sink, and containment') as type-enforced by the required-args cell_eval_ctx. The optional-capability builder eval_ctx_with_meta is still pub(crate) and unrestricted, though. It is used at 22 sites in engine_eval.rs against 3 cell_eval_ctx calls. Only 1 of those 22 carries all three capabilities: the dead Engine::cell_eval_ctx method, `#[cfg_attr(not(test), expect(dead_code))]`. 21 lack containment and 14 lack the runtime sink. This produces cold/warm divergence on the same cell kind. Cold Let evaluation (evaluate_params_and_lets_unified and evaluate_let_bindings, around 10812 and 11947) has no containment, while eval_cached's Let branch (around 8795) uses cell_eval_ctx with containment. Per the method's own doc, `sample(restrict(field, region), point)` in a let therefore yields Undef on cold eval but a value on eval_cached. Cold Param default evaluation (around 10343) has no runtime sink, while eval_cached's Param default (around 8564) has one. cell_eval_ctx.rs's doc still says the method coexists 'until delta/epsilon (#5056/#5057) migrate', and both tasks are done.

**Proposal:** Make eval_ctx_with_meta private to the module that defines cell_eval_ctx, or rename it to say it is the capability-less base. Route every engine cell-eval site through cell_eval_ctx, with the documented exceptions (record_op_contract_failures, objective_term_contributions) given their own named constructor. Delete the dead Engine::cell_eval_ctx method.

### R47 · fk-6f316376a4ba · high · filed:8864
`crates/reify-eval/src/unfold.rs` — h11, h10, kind:parallel-path

Sub-component instance cells are elaborated by unfold.rs, a second implementation of cell elaboration parallel to engine_eval.rs's template-scope path. Since 2026-07-06 the two have been reconciled one rule at a time: #5360 cee8ad1415 (nested subs resolved module-only while the top-level path used the prelude fallback), #7418 eaae8530e8/09455b16c1 (child params not visited in dependency order), #5057 49abf75ff6 (determinacy-predicate divergence) and #6662 (@optimized reuse at instance scope). Two divergences remain built in. First, elaborate_child_params_only and elaborate_child_lets_only meet cell_eval_ctx's required `containment` and `runtime_sink` arguments with a `NoContainment` null object (always None, so restricted-field samples become Undef) and a fresh RefCell that is then dropped. The template-scope let walk passes `self` (Engine's ContainmentQuery) and calls store_cell_replay_diagnostics. Second, unfold_recursive_sub evaluates guard and arg expressions with eval_ctx_with_meta, which has no determinacy or diagnostics sink. A further known wrong behaviour is recorded only in the NoContainment doc comment, with no task cite: a recursion-local name resolves its value from child_values but its determinacy from the global snapshot.

**Proposal:** Give instance and template scope one per-cell elaboration primitive, parameterised by the scope projection (value map plus determinacy view), so that containment, diagnostics capture and ordering are supplied once. In the interim, drain the child runtime_sink into `diagnostics`, store it with store_cell_replay_diagnostics, and add a differential test that elaborates one fixture at both scopes.

### R48 · fk-be87290e126e · high · filed:8896
`crates/reify-expr/src/lib.rs::eval_expr` — h11, h3, comments, tests

Which calls eval_expr intercepts before reify_stdlib::eval_builtin or eval_user_function_call is defined only as inline string-guarded match arms: 23 named FunctionCall arms plus 4 UserFunctionCall families (solve_load_cases/5|6, option_recovery::is_combinator, map_or/3, map_err/2). dual_eval.rs must give 'the same answer in the same place, on the same operand shapes' (its own module doc), so it restates that table by hand: is_intercepted_user_fn repeats the 4 UserFunctionCall gates byte-for-byte, field_reduction_kind/reduction_kind_of/is_kink_builtin repeat the 8 field-reduction arms, and eval_binop's strict-Undef precheck is re-added at two sites. The module doc says a missed mirror fails silently with a WRONG PRIMAL. The guarding test (the_dual_intercept_gate_covers_exactly_the_families_eval_expr_intercepts) lists the families by hand, so it cannot see a fifth family added to eval_expr. The prose that holds the mirror together cites lib.rs by line number, and every cited line is stale. The table is also invisible to the compiler: a user `pub fn map_or(a,b,c)` compiles to UserFunctionCall and is silently replaced at eval, and reserved_name_lint covers type names only.

**Proposal:** Make the interception decision a typed classifier exported once from reify-expr, e.g. `fn classify_call(name, qualified, args) -> Option<Intercept>` for FunctionCall and `fn classify_user_call(name, arity) -> Option<UserIntercept>`, with eval_expr matching on the enum. dual_eval then calls the same classifier, and the compiler's reserved-name lint can query it. A new variant becomes a compile error in every exhaustive consumer, and the line-number prose can be deleted.

### R49 · fk-74a6ca7f783f · high · filed:12408
`crates/reify-expr/src/lib.rs::eval_expr` — kind:defect, h10, kind:deep-read, kind:coverage, inv-sf-2

`reify check` crashes (panic, exit 101) on any constraint that reads a meta entry. Repro: `structure def W { meta { grade = "steel" } param t : Length = 3mm constraint meta.grade == "steel" }`, then `reify check m.ri` gives `panicked at crates/reify-expr/src/lib.rs:1078: MetaAccess evaluation requires meta context in EvalContext`. The backtrace runs through reify_constraints::check_one, SimpleConstraintChecker::check_with_dispatch and Engine::check_language_level. The same `meta.grade` in a `let` evaluates fine. Cause: eval_expr's MetaAccess arm has three `panic!`s (meta context missing, entity missing, key missing). EvalContext::meta is an optional capability. reify-constraints' eval_context (and trial.rs, registry.rs, cpsat.rs) build `EvalContext::new(values, functions)` and never call with_meta. Only reify-eval's eval_ctx_with_meta attaches it. The compiler (reify-compiler expr.rs, the `meta.key` arm) already checks the entity and key and lowers to `CompiledExpr::meta_access`, so the value is a compile-time string constant. Even so, evaluating it depends on a runtime capability that some eval paths lack. No test drives meta in a constraint. Measured with target/release/reify built 2026-12-17 17:50. reify-expr/src/lib.rs and reify-constraints/src/lib.rs last changed on 2026-12-14.

**Proposal:** Lower `meta.<key>` to a String literal in the compiler: scope.meta_entries already holds the value, and CompiledExpr::literal takes it. Then delete CompiledExprKind::MetaAccess, EvalContext::meta and with_meta, which removes the panic class. The alternative is to thread meta into ConstraintInput and every solver context and turn the panics into Undef with a cause, but that keeps a capability every new eval path must remember. Add a CLI-level regression: check with a meta-reading constraint exits 0 and reports the constraint satisfied.

### R51 · fk-875f93adf694 · high · filed:12404
`crates/reify-syntax/src/ts_parser.rs::Lowering.lower_string_literal` — kind:defect, inv-sf-7, h11, kind:convention

Backslash escapes in a string are decoded only when the string also contains an interpolation hole. The grammar's `string_literal` token admits `seq('\\', /./)`. `lower_string_literal` only strips the quotes ('plain string_literal nodes are left raw … no decoding', per the doc on decode_string_escapes). reify-compiler expr.rs lowers `ExprKind::StringLiteral(s)` straight to `Value::String(s.clone())`, and nothing in reify-compiler, reify-ir or reify-expr unescapes it. So spec §2.4's own example `"line one\nline two"` evaluates to a string holding a literal backslash and 'n'. Adding an unrelated `{x}` hole to the same string switches the `\n` to a newline: interpolated_string_tests::escape_decoding_newline pins that decoding for the interpolated form only. Other differences from the spec: `\uXXXX`, which §2.4 lists, is decoded in neither form (decode_string_escapes turns it into `uXXXX`). `\{`, which §2.4 calls 'not a valid escape', is accepted by the string_literal token and passes through raw. Three more quote-stripping sites never decode: keyed-member keys in lower_sub, whose comment says to route through a shared unescape helper 'if/when' one is introduced although decode_string_escapes is in the same file, a second site at the lower_pragma_value area, and the one at the string-arg site near line 3966. A string's value therefore depends on neighbouring characters that do not touch it, which is the shape INV-SF-7 parse-is-value-faithful forbids. No task in the store covers this (search_tasks on the symptom found none).

**Proposal:** Make one unescape function the only path from string-literal source text to a value. It should implement exactly the spec §2.4 escape set (\n \t \\ \" \uXXXX) and report any other escape as a ParseError instead of silently dropping the backslash. Call it from lower_string_literal, the interpolated-string chunks, keyed-member keys and pragma string values. Add a lowering test that asserts plain and interpolated literals decode the same text identically. Decide whether `\{` stays invalid (spec) or becomes valid (grammar comment), and make the grammar and the spec agree.

### R53 · fk-fcc62c3f3ba5 · high · open
`crates/reify-audit/src/model.rs::AuditContext` — h1, h5, kind:dead-interface

`--since` is advertised in `print_usage` as 'Window sweep from ISO date (all detectors)'. The /audit skill (modes.md §3) records `{"window": "<iso-date>..now"}` as the run's scope. In fact the flag scopes nothing:
- the bin turns it into `AuditContext::window`, which no detector filters on;
- the fused-memory loader takes no date and always pulls the whole corpus;
- the only reader of `ctx.window` is P2's unbounded-backlog guard, which tests `window.is_none()`. Passing `--since` therefore disables that guard while leaving the backlog unbounded, as p2_consumer_stub.rs's own KNOWN LIMITATION comment admits.
`AuditContext::producer_branch` has no reader at all; its doc says it is kept because ~50 construction sites set it. AuditContext has all-pub fields and no constructor, so every field change edits every struct literal.

**Proposal:** Either implement the window in one place (narrow `task_metadata` at load time, which is what P2's comment says protection requires) or delete `--since`, `TimeWindow` and `producer_branch` together with the skill's §3 mode. Give AuditContext a builder or constructor so test sites stop spelling every field.

### R54 · fk-366335a64457 · high · filed:12426
`crates/reify-audit/src/model.rs::Finding` — h12, h1, h11, tests

`Finding` has no structured kind or location. Every multi-kind detector puts its kind into `summary` as a `<kind>: ` prefix (the 'PTODO kind-as-prefix convention' that lib.rs, pdoccover, pdcheck and pcite each cite), and most also embed `line N:` in that text. That string is parsed back by:
- `ptodo::fingerprint`, the key of the merge-gate ptodo-baseline.txt ratchet: `split_once(':')` plus a hand parser that strips `line <digits>: `.
- `ptodo::is_g_allow_finding`: `starts_with("g-allow-")`.
- `ptodo::g_allow_finding_line`: `split_once(": line ")`. It sits behind a `debug_assert`, so a release build silently sorts at line 0.
- the /audit skill's routing templates, which tell the agent to take `<kind>` and `<n>` from `finding.summary`.
- test helpers.
`EvidenceRef::FileLine` was added so consumers would 'read it rather than parsing it out of the summary', but only PCITE emits it. `Finding.task_id` is a name that lies: structural detectors store a file path in it. Inside PTODO it holds a path for the structural and liveness kinds and a numeric task id for the inverse kinds, while `fingerprint`'s doc says it is a path 'for all PTODO kinds'.

**Proposal:** Give Finding a typed `kind` (a per-pattern enum serialised as today's token) and require `EvidenceRef::FileLine` for located findings. Derive `fingerprint` and the sort keys from those fields, and render `summary` from them for humans only. Replace `task_id` with a `subject` enum (Task(id) | Path(path)) so the field says which it holds.

### R56 · fk-8cd376f72fca · medium · filed:9004
`crates/reify-compute-contract/src/dispatch.rs::StructuredComputeDetail` — h9, h1, h6

The compute ABI crate sits above the solver it is meant to abstract. Its lib doc calls it an 'OCCT-free foundation crate' for reify-eval 'AND future non-OCCT evaluation engines'. Yet it normal-depends on reify-solver-elastic, and through it on reify-kernel-gmsh, which links libgmsh and so OCCT 7.9 per the repo's native-deps notes. The edge exists for two reasons. First, the generic StructuredComputeDetail enum has one variant, Fea(reify_solver_elastic::FeaDiagnosticDetail). Second, 2,563 of the crate's 2,883 lines are elastic_result.rs: the ElasticResult schema, the slab codec and From<PartialElasticResult>. Its only consumer is reify-eval, which re-exports every type at the old paths (the canonical engine_compute and persistent_cache shims). So the crate adds a layer without narrowing anything, and any non-FEA engine built on it would pull the FEA solver. The meshing-service PRD's ζ (#8289) removes gmsh from the solver but keeps contract -> solver.

**Proposal:** -

### R57 · fk-7d4f2be7b634 · medium · filed:8994
`crates/reify-eval/src/compute_persist.rs::persistent_lookup` — h12, h11, h3

The persistable-target set is a string allowlist (PERSISTABLE_TARGETS). Each target's typed cache container and Value bridge are chosen by `match target { "solver::elastic_static" => .., "solver::buckling" => .., "shell-extract::extract" => .., _ => None }` in both persistent_lookup and persistent_write; all six arms share one ~35-line read_entry/write_entry + tracing::warn shape and differ only in the cache type, the bridge fn and the message text. The same strings sit in engine_hash_tests.rs (PERSISTED_TARGET_SOURCES) and in the test-only persistable_target_fixtures, and significance_filter::is_opted_in holds an overlapping matches! list. Drift between the lists is caught today, but only by test cross-checks (persisted_target_sources_cover_exactly_the_persistable_targets; the assert_eq in persistable_target_fixtures plus per-target round trips). In release builds the `_ => None` / `_ => {}` arms mean an allowlisted target with no arm is silently never cached. Cross-cutting envelope changes (diagnostics replay 2026-09-09, structured_detail 2026-10-05) each had to be threaded through and pinned per arm.

**Proposal:** A trait per persistable target (cache type, to_cache(&Value) -> Option<Cache>, from_cache(&Cache) -> Value) with one registry keyed by a typed target id, so lookup and write are each one generic body and the allowlist, the fixtures and the engine-hash table derive from the registry.

### R59 · fk-a804f8218ad6 · medium · open
`crates/reify-eval/src/compute_targets/as_printed_material_r0.rs::as_printed_material_r0_trampoline` — tests, h1, kind:critical-path

The briefing scenario 'as_printed_material(body, proc) returns a Field immediately from R-fast, and refines to R0 when PrusaSlicer is on PATH' has no production path. Only fdm_as_printed.ri declares the R-fast target (`@optimized("fdm::as_printed_material_r_fast")`); no .ri routes to `fdm::as_printed_material_r0`. The R0 trampoline takes a raw G-code String at value_inputs[0], and no production code passes fdm::slice output into it. reify_fdm::select_rungs has zero production callers. as_printed_material::rung_compute_key, the documented 'eval-side bridge from the abstract rung to the concrete registered producer', is called only by tests. The 'integration gate ι' that #3791 (done) shipped, fdm_progressive_refinement_e2e.rs, calls as_printed_material_r_fast_trampoline and as_printed_material_r0_trampoline directly. Its own helper doc says the dispatch 'mirrors what Engine would do', so the test masks the missing wiring (Tests stance). target_fidelity is the knob that would select R0, and it is inert (fdm_slice.rs FdmSliceCacheKey doc; PDROP A10).

**Proposal:** Either wire the progressive ladder (fdm::slice → R0 via the as_printed_material node, gated by target_fidelity under #7087's ruling) and replace the direct-trampoline gate with a .ri-driven e2e, or record R0 refinement as a known_gap in the briefing and mark #3791's signal as test-harness-only.

### R61 · fk-9facd9401295 · medium · filed:9094
`crates/reify-eval/src/compute_targets/elastic_static.rs::solve_cantilever_fea` — tests, h4, h9, comments

solve_cantilever_fea is pub(crate) and takes 14 positional parameters, five of them Option or bool knobs (provided_mesh, prior_cg, deterministic, threads, progress, bc_override, grid_override). Its `#[allow(clippy::too_many_arguments)]` justification still says '10 args'. Three production sites call it, and the in-file test module calls it directly 20 more times, spelling out runs of positional `None`. The output struct CantileverFeaSolve has `#[allow(dead_code)]` because its fields 'are read in #[cfg(test)] code'. Across the two files, 7 dead_code allowances (modal 4, elastic_static 3) plus one #[cfg(test)] function in the production section (extract_pressure_loads) exist only so tests can reach in. multi_case.rs's tests re-copy make_box_tet_volume_mesh because 'those live in that file's private #[cfg(test)] module'.

**Proposal:** A `CantileverSolveRequest` struct with named fields and defaults for the execution and override knobs. Tests drive the trampoline, or a narrow typed solve API, instead of the 14-argument internal.

### R63 · fk-6e78ea52b691 · medium · filed:9008
`crates/reify-eval/src/compute_targets/mod.rs::register_compute_fns` — h9, h6, h11

Compute targets have no stratum of their own. Each target is split between reify-stdlib and reify-eval according to which crate may hold the solver dependency, not by purpose.

reify-stdlib holds the 'pure' halves:
- modal/trampoline.rs (324 lines, ModalCacheKey/TransientCacheKey), whose doc says the faer/solver-holding half lives in reify-eval 'because reify-stdlib does not depend on faer / reify-solver-elastic';
- modal/free_vibration.rs and modal/transient.rs;
- dynamics/trampoline.rs (298 lines);
- trajectory/trampoline.rs (3,053 lines).

reify-eval holds the solver halves: modal_ops, dynamics_ops, trajectory_ops, dynamics_psd, shell_extract_compute and the 16 compute_targets files, 18,226 production lines in total, plus all 18 register_compute_fn calls.

Those eval halves reach the engine through only four seams:
- persistent_cache, mostly re-exported contract types;
- the solver_progress thread-local;
- topology_selectors, for selector resolution and kernel-reply parsing;
- &mut Engine, for registration.

The split still makes reify-eval carry reify-fdm (used only by 4 compute_targets files) and reify-solver-elastic (8 of its 13 using files are analysis). The generic selector service topology_selectors imports compute_targets::result_topology::CarriedTopology, which closes the cycle compute_targets <-> topology_selectors <-> selector_vocabulary_v2. reify-compute-contract was extracted (#4934) for a 'future reify-eval-fea' crate that does not exist.

**Proposal:** -

### R65 · fk-34bddf1fcbce · medium · filed:8994
`crates/reify-eval/src/engine_compute.rs::run_compute_dispatch` — h3, h12, h11

A compute target is identified by a bare &'static str, and every per-target capability is a separate string-keyed table in a different module. Persistence: PERSISTABLE_TARGETS plus two `match target` codec blocks in compute_persist.rs. Significance: is_opted_in plus a `target == "solver::buckling"` branch in significance_filter.rs. Post-dispatch fold: `target == "shell-extract::extract"` written twice in run_compute_dispatch, once in the persistent-HIT arm and once in the Completed arm. Upstream insertion: `target == "solver::elastic_static"` twice in engine_eval.rs. engine_admin.rs adds a `match node.target.as_str()` classifier. The HIT arm must mirror the Completed arm's per-target hooks by convention only, and a prose NOTE in run_compute_dispatch says so. Commit a148207c93 was exactly that mirror missing: the HIT arm did not replay solver diagnostics.

**Proposal:** Register a per-target descriptor (codec, significance comparator, completion hook, demands) alongside the ComputeFn in ComputeDispatchRegistry. Then run_compute_dispatch and compute_persist consult one typed record, and both completion arms call the same hook.

### R66 · fk-7687550ec80f · medium · filed:9120
`crates/reify-eval/src/modal_ops.rs` — h14, h6, tests, h13

modal_ops.rs is 12,835 lines: four compute targets (modal::free_vibration, modal::mechanism_modal, modal::transient_response, modal::displacement_at), a face-name Dirichlet realization subsystem (build_dirichlet_bcs, FaceCompany, FaceRealization, DeclaredSupport, face_bound, 'x_min'…'z_max' strings), damping classification, and options readers. Its module doc says 'Compute trampoline for modal::free_vibration'. The in-file test module imports 47 names via `use super::{…}`, 30 of them fully private: policy units such as face_company, face_realization, classify_damping, plan_modal_damping and solve_generalized_eigen are tested by private path, not through a seam. A clean partition exists (see h14_measurements); its one cycle hazard is where the ModalResult builders go.

**Proposal:** Split along the partition in h14_measurements. Give the BC realization a narrow seam (`realize_supports(options, nodes, dims) -> DirichletRealization`) and the damping planner a seam (`plan_modal_damping`), and move their tests onto those seams.

### R67 · fk-603bbbab0515 · medium · filed:9121
`crates/reify-eval/src/modal_ops.rs::build_beam_mesh` — h11, h1

The synthetic Freudenthal cantilever mesher exists twice in production: modal_ops::build_beam_mesh and the `None =>` arm of elastic_static::solve_cantilever_fea. Both have the same node_idx/node_coord closures and the same six-tet table, and the two copies have already drifted. elastic_static clamps nx to NX_MAX = 120 (task #4877, so thin bodies stay below PARALLEL_DOF_THRESHOLD and terminate on the serial path). build_beam_mesh uses `.max(1)` with no upper bound, yet its doc says it 'mirrors solve_cantilever_fea's meshing so the modal mesh matches the validated elastic-static pattern'. The same table is copied again in 5 test or solver-test sites.

**Proposal:** One `synthetic_beam_mesh(length, width, height, grid_override)` in a shared module (or in reify-solver-elastic next to its mesher), called by both. NX_MAX policy then lives in one place.

### R69 · fk-cecdff4f1373 · medium · filed:9089
`crates/reify-eval/src/modal_ops.rs::promote_beam_mesh_to_p2` — h1, tests, h9

Production P2 promotion depends on a module named and documented as test-only. modal_ops::promote_beam_mesh_to_p2 and buckling.rs's solve path call `reify_solver_elastic::assembly::test_support::promote_tets_to_p2`. That module is `#[doc(hidden)] pub mod test_support`, its doc says 'all of these items are only reachable from #[cfg(test)] contexts', and it carries a module-wide `#![allow(dead_code)]`. The name lies about the module's role, and the blanket allowance would hide the item if its production callers changed.

**Proposal:** Move promote_tets_to_p2 to a production module of reify-solver-elastic (e.g. p2_tet or mesher), re-export it, and leave test_support with only fixtures.

### R70 · fk-6d119487b4f1 · medium · filed:9296
`crates/reify-eval/src/modal_ops.rs::resolve_location_value` — inv-sf-3, h1, tests, kind:critical-path

The Selector branch of the modal location resolver cannot fire in production, and the drop is silent (INV-SF-3, declared-intent-consumed-or-diagnosed). The branch serves displacement_at and StepForce.at. It reads ModalResult.topology through carried_topology_from_result. Every production writer of that field gets it from build_modal_topology_value (modal_ops.rs:1289), which returns Value::Undef unconditionally, or writes a literal Undef (degenerate_modal_result). So in production a `Value::Selector` location always takes the 'honest fallback' and resolves to the global fundamental antinode. That path deliberately emits no diagnostic and no warning ('stays quiet'), so an author who asks for the response at a face gets the response at a different node with nothing reported. Heuristic 1 (informative names): the function's doc says it reads 'the CarriedTopology the BUILD path baked into the echoed modal_result', but no build path bakes one. The 'capability flip' test, r3b_modal_selector_displacement.rs, never runs the producer. It hand-builds a ModalResult with a populated topology through from_realized_mesh and calls displacement_at_trampoline directly, so it masks the gap (Tests stance). from_realized_mesh has no production caller. build_modal_topology_value's own deferral cites done #4654 ('Real population deferred to R3b follow-up per task 4654 design decision'). #7097 owns populating .topology on the body overload only. Its ratified scope says the dims overload's honest form 'stays the C2′ degraded/Undef one', so a Selector on the dims modal path will keep falling back silently even after #7097 lands. S13's PRD lists resolve_location_value as a 'consumer on main today' of the carried-topology resolver, but only tests reach that consumer.

**Proposal:** When the location is a Selector and the result carries no topology, emit a coded Warning naming the selector and saying it resolved to the fundamental antinode, instead of falling back silently. Have #7097's body-path population feed this resolver. Add one e2e that drives displacement_at with a Selector from a .ri modal solve, not a hand-built ModalResult. Correct the 'BUILD path baked' doc.

### R72 · fk-20b195b3fbd2 · medium · filed:12410
`crates/reify-fdm/src/r0.rs::aggregate` — kind:defect, h1

The R0 build-Z knockdown is computed from the wrong time. lumped_cooling_z_ratio's `layer_time` parameter is documented as the inter-layer time: how long the just-deposited interface cools before the next layer lands (T_interface = T_amb + (T_nom - T_amb)*exp(-t/tau)). aggregate fills BeadStats.mean_layer_time_s with the mean PER-BEAD deposition time, centerline length / feedrate * 60, averaged over the zone's beads, and build_region passes that value as `layer_time`. One bead takes a fraction of a layer's time, and Bead already carries layer_index, so the real inter-layer time is computable. A worked example with the defaults (tau 8 s, T_nom 210, T_amb 25, temp_scale 60): an 80 mm perimeter at 2700 mm/min (1.8 s) gives z_ratio ~0.91, while a 30 s layer gives ~0.07. So R0 overstates interlayer bond strength by about an order of magnitude on ordinary prints. The name mean_layer_time_s misstates what the value holds (heuristic 1). The impact is contained for now: fdm::as_printed_material_r0 is registered but no stdlib .ri binds it, so only direct trampoline callers (fdm_progressive_refinement_e2e) reach it until #7087 wires or deletes the rung.

**Proposal:** Derive the inter-layer time per zone from the toolpath's layers: the summed deposition time of the layer above each bead, or the mean per-layer total over the beads' layer_index set. Rename the field to match. Add a test pinning z_ratio against a hand-computed multi-bead layer. Whether to fix now or fold it into #7087's wire-or-delete ruling is a scheduling choice, not a design one.

### R73 · fk-93b2231fc068 · medium · filed:12420
`crates/reify-fdm/src/toolpath.rs::parse_prusaslicer_gcode` — h12, h11, kind:convention

reify-fdm runs a second G-code dispatcher beside reify-gcode. parse_prusaslicer_gcode sends only lines whose first token is G0/G1/G2/G3/G92 to reify_gcode::parse_marlin. It handles G90/G91/M82/M83/M104/M109 itself by matching raw string tokens. It reads the temperature with a local ad-hoc parser, parse_s_param (scans whitespace tokens for an 'S'/'s' prefix, `body.parse::<f64>().ok()`). It has to: reify-gcode classifies M104/M109 as IgnoredMCode{code, params_raw: String} and never parses S. A malformed `M104 Sabc` is therefore dropped silently, and every following bead keeps the previous nominal_temp, which feeds R0's cooling law. That breaks the noisy-errors convention, and it leaves two homes for G-code command semantics (heuristic 11) with an internal string re-parsed downstream (heuristic 12).

**Proposal:** Have reify-gcode parse M104/M109 into a typed temperature command (and G90/G91 into a positioning-mode command), so toolpath.rs consumes GcodeCommand values only and a malformed S is a ParseError at the boundary.

### R78 · fk-756b94f946c0 · medium · filed:6371
`crates/reify-shell-extract/src/partition.rs::partition_body` — h6, kind:critical-path, kind:convention

Critical path: the briefing's shell-extraction scenario ends in 'shell mesh with a shell/tet interface partition', but that last step has no production caller. Heuristic 6 (well-defined purpose) and the orphan-producer convention both apply. partition_body is `pub fn` at partition.rs:182 with no `// G-allow:` above it. Outside partition.rs, git grep finds it only in two comments in reify-eval engine_build.rs. The production pipeline, reify-eval shell_extract_compute_fn, runs medial mask → mid-surface → pruning → segmentation → mesher and never partitions. The only ShellTetInterface consumer, engine_build.rs build_mixed_region_mesh, is #[allow(dead_code)] pending #6371. #6371's description names only build_mixed_region_mesh and its stride-drop fix, not partition_body. The T12 task (#3023 'mixed-region body partitioning') is done. The scenario therefore claims a stage that today runs only in unit tests.

**Proposal:** Either widen #6371 (or file a sibling) so the mixed solve consumes partition_body's interfaces, or add a G-allow that cites a live owner. Correct the briefing scenario until then.

### R79 · fk-19d1371b2584 · medium · filed:12420
`crates/reify-solver-elastic/src/diagnostics.rs::cg_cap_failure` — h10, h11

cg_cap_failure is documented as 'The one statement of whether a conjugate-gradient run exhausted its cap' (#8244). Of the production solve_cg callers, only reify-eval's elastic_static and this crate's shell_solve use it. The others each apply their own policy. buckling_kernel's two pre-stress solves `assert!(cg_result.converged, ...)`, so a capped CG is a panic, with the trampoline's hard-coded cg_max_iter 10_000. membrane_load::solve_active_pass returns the bool, and the caller maps a capped CG to MembraneLoadError::SingularSystem, which misnames the cause. mesh-morph elasticity_morph_with_cg_opts maps it to ElasticityFailure::SolverNotConverged{iterations} with no residual. qoi::solve_dual_cg returns the raw CgResult. So one condition, an exhausted CG cap, gets four different user-visible outcomes depending on which analysis hit it, and only two produce E_FEA_CG_CAP_EXHAUSTED with the residual.

**Proposal:** Route every production solve_cg caller through cg_cap_failure. Buckling and membrane_load return a CgCapExhausted-carrying error instead of panicking or reporting SingularSystem. Mesh-morph's SolverNotConverged wraps the FeaFailure. solve_dual_cg returns Result. Choosing how each kernel's error enum carries FeaFailure is a local design choice.

### R80 · fk-c7af88797b19 · medium · filed:12420
`crates/reify-solver-elastic/src/elements/shell_frame.rs::build_shell_frame` — h9, h13

Element-level shell primitives (ShellFrame, build_shell_frame, plane_stress_d, KAPPA, membrane_node_pair_block, rotate_blockdiag) live in the assembly-level module shell_assembly.rs. Lower and sibling layers import upward into it, and shell_assembly imports them back, which closes module cycles. elements/degenerate_shell.rs:81 does `use crate::shell_assembly::build_shell_frame` while shell_assembly::degenerate_stiffness_core does a fn-local `use crate::elements::degenerate_shell::{..}`. shell_kinematics.rs:11 does `use crate::shell_assembly::ShellFrame` while shell_assembly calls `crate::shell_kinematics::shell_kinematics`. elements/membrane_cst.rs:22 and geometric_stiffness/membrane.rs:27 also reach into shell_assembly for frame and rotation helpers. The #[cfg(test)] fixture tilted_q_for_shell_tests is likewise hosted in shell_assembly and reached from 6 other modules' tests.

**Proposal:** Move ShellFrame, build_shell_frame, plane_stress_d, KAPPA, mat3_mul, membrane_node_pair_block and rotate_blockdiag into a lower module (e.g. elements/shell_frame.rs) that shell_assembly, elements/* and shell_kinematics all import downward. Move tilted_q_for_shell_tests into a test_support module.

### R81 · fk-1af0df9acc81 · medium · open
`crates/reify-solver-elastic/src/form_find.rs::FormFindSolve` — h10, h1

The two force-density kernels handle non-convergence in opposite ways, and their `converged` fields mean different things. form_find_free_surfaces (certify_combined_stop) is never Ok when unconverged, and its doc says why: Ok with converged=false is something 'a consumer reading only the value would take for an equilibrium'. As a result FreeFormResult.converged is assigned only `true` (form_find_free.rs, CombinedIterate::into_result and form_find_explicit), so the field is vestigial. form_find_anchored_surfaces does exactly what the free kernel warns against: anchored_fixed_point returns Ok(AnchoredEquilibrium{converged:false}) once MAX_SURFACE_ITERS (5000) is spent, and reify-eval's form_find target forwards that bool into the .ri result. FormFindSolve.converged's doc says 'Whether the solve succeeded (non-singular D_ff)'. That is false: a singular D_ff is Err(SingularReducedStiffness), and the bool actually means 'the surface fixed point met its stop test within budget' (heuristic 1). MembraneLoadSolve.converged is likewise `true` on every Ok.

**Proposal:** Pick one non-convergence policy for the form-find and load kernels and apply it uniformly. Either make anchored budget exhaustion an Err (as the free kernel does) and delete the always-true converged fields, or keep Ok(converged=false) everywhere and have every consumer diagnose it. Fix the FormFindSolve.converged doc either way.

### R82 · fk-63218ffb51cd · medium · filed:12420
`crates/reify-solver-elastic/src/form_find.rs::form_find_anchored_surfaces` — h11, h10, h3

The force-density form-finding input contract has no single home. Each entry point re-implements it inline: form_find_anchored, form_find_anchored_surfaces and form_find_anchored_surfaces_aniso in form_find.rs, plus form_find_free/form_find_free_surfaces in form_find_free.rs. The cable q>0 / strut q<0 sign rule is spelled out as a `match kind { MemberKind::Cable => qi > 0.0, .. }` loop in 6 production places, and MemberKind has no impl. The anchor partition is copied 3 times, the member-force loop 3 times, the cotangent fixed-point loop 2 times (isotropic and aniso, line-identical except the assembler), the surface-stencil scatter 3 times and the line rank-1 scatter 2 times (scatter_line_members vs form_find_free::assemble_force_density_matrix). Three error enums (FormFindError, AnisoFormFindError, FreeFormError) share 5 variant names, and map_ff_error translates between them. Enforcement is not uniform. The anchored kernels range-check surface corners but not member endpoints or anchors, so `is_anchor[a] = true` and `d[(j, j)]` panic on a bad index. Only the reify-eval trampoline's crack_anchors/check_index protects them, while form_find_free::validate_explicit does check member indices. form_find_anchored and the aniso entry have no production caller.

**Proposal:** Validate once into a typed problem value (members, kinds, q, anchors, surfaces, each range-checked at construction) with `MemberKind::admits(q)` as the sign rule's only home. Use one shared input-error enum nested in the per-solver errors. Drive the isotropic and anisotropic loops from one fixed-point driver parameterised by a per-triangle stencil. form_find_anchored becomes the empty-surfaces case.

### R84 · fk-8f79315fc7e8 · medium · filed:8626
`crates/reify-solver-elastic/src/membrane_load.rs::membrane_load_analysis` — h11, h3

membrane_load.rs re-implements tensegrity_load.rs instead of extending it. GROUNDING_DIAGONAL, member_force_delta and bar_axial_force_delta are copied (its doc says "Ported verbatim from T3b"). The validation preamble, the tension-only active-set loop, the post-loop member-force report and solve_active_pass's assemble -> Dirichlet -> solve_cg -> scatter tail are line-for-line copies, and MembraneLoadError/MembraneLoadOptions mirror TensegrityLoadError/TensegrityLoadOptions. With an empty patch slice, membrane_load_analysis computes exactly what tensegrity_load_analysis computes. The copies have already diverged: tensegrity_load's orphan-grounding loop guards `node < n_nodes &&`, membrane_load's does not.

**Proposal:** Make tensegrity_load_analysis a thin call of membrane_load_analysis with no patches (mapping result and error types), or extract the shared bar / active-set / solve core into one module both kernels call.

### R87 · fk-da538013331f · medium · filed:8705
`crates/reify-stdlib/src/analysis.rs::compute_stress_invariants_3x3` — h10, h11

The stress builtins (von_mises, principal_stresses, max_shear, safety_factor, stress_invariants, dispatched from registry_dispatch) accept any 3x3 matrix Value from user .ri code. The kernels read only the upper triangle and check symmetry with debug_assert!, so an asymmetric user matrix panics the evaluator in debug builds (the profile the test suite and agents run) and returns the upper-triangle answer in release. compute_stress_invariants_3x3's own doc states this: "A user passing a genuinely asymmetric 3x3 .ri matrix will panic in debug builds". The symmetry predicate is a closure copied verbatim into compute_von_mises_3x3, compute_eigenvalues_3x3 and compute_stress_invariants_3x3. Nothing checks symmetry at the Value seam, and no test uses an asymmetric input.

**Proposal:** Validate (or symmetrize) once at the Value boundary, in one helper every builtin uses, returning Undef or a diagnostic for an asymmetric 3x3. The f64 kernels keep the documented precondition and share one is_symmetric_3x3 for their debug asserts.

### R89 · fk-e981f6ab122c · medium · filed:8893
`crates/reify-stdlib/src/fea/combine.rs::diagnose` — h10, h11, h7

stdlib builtins return a bare Value::Undef with no reason attached. Diagnostics are produced afterwards by classifier hooks that re-run the builtin's validation to infer why it failed. fea::diagnose says its 'Check ordering faithfully mirrors linear_combine's own per-entry Undef order'. It re-implements the arity, cases-map, weights-map, empty, String-key, numeric/finite-weight, known-case, container, displacement/stress resolution and metadata_matches checks in the same order, citing linear_combine by stale line numbers (fea.rs:140-173, 180-196, 209-250). dynamics::eval::diagnose openly documents 'Best-effort attribution… the diagnostic will attribute the failure to mass' even when Undef came from something else. reify-expr's emit_undef_builtin_diagnostics runs six such hooks in a row. This is the doc's 're-derives state in order to check it' smell: the invariant that says why a builtin returns Undef has two homes per builtin.

**Proposal:** Have each builtin's validator return a typed failure (for example Result<Value, BuiltinFailure> with an optional DiagnosticCode). eval_builtin then maps a failure to Undef plus a diagnostic at a single point, and the six re-deriving classifiers go away. This is a cross-area contract change in reify-expr's builtin dispatch.

### R90 · fk-25c46b3f4c72 · medium · filed:9128
`slug:dangling-plan-json-and-stale-line-pointers` — comments, h13

Rationale pointers in this slice point at places a reader cannot reach. 14 comments in 9 reify-solver-elastic src files send the reader to `plan.json` design_decisions, but the repo tracks no plan.json at all. Examples: eigensolve's 'See plan.json design_decisions entries', shell_assembly's KAPPA 'See design decision in plan.json', form_find's 'ε plan.json D1'. 34 comments in reify-solver-elastic carry file:line pointers, and the ones checked are stale. form_find.rs AnisoFormFindError cites compute_targets/form_find.rs:308 (the match is now at 328). shell_benchmarks.rs cites shell_assembly.rs:1104 (the fn is now at 1254). engine_compute.rs says 'per the NOTE at line 407' (the NOTE is now ~537). Production prose is the majority of the code in engine_compute.rs (65%), assembly/global.rs (64%), eigensolve.rs (60%) and degenerate_shell.rs (54%). Some of it is reviewer-answering history that the Comments stance homes in commit or task records: 'a claim this comment made until task 5311, and which was false', 'An earlier draft of this list also named concurrent.rs', eigensolve's measured tables, debug-perf before/after (task 4055) and '478 tests pass'.

**Proposal:** Rehome the plan.json rationale that must persist into the cited PRD sections or docs/ with path-only pointers, and move measurement or history prose to commit and task records. Replace file:line pointers with symbol pointers (path::fn).

### R93 · fk-68442f3e3530 · medium · filed:9186
`crates/reify-compiler/src/port_path.rs::parse_root` — h10, kind:defect

Heuristic 10, informative enforcement, and the convention that errors must be noisy. parse_root accepts any NumberLiteral index as `ElementIndex::Position(*value as i64)`. A fractional index is silently truncated, and nothing checks the index against the collection's count, so a connect to a non-existent element compiles as a satisfied phantom connection. Measured on a fixture with `sub vents : List<Vent>` and `constraint vents.count == 2`. `connect vents[1.7].inlet -> air_channel` printed 'OK connect_compat_vents[1].inlet_air_channel' (1.7 became 1). `connect vents[9].inlet -> air_channel` printed 'OK connect_compat_vents[9].inlet_air_channel' over an element that does not exist. `reify check` exited 0 with 'All constraints satisfied.' The `is_real` flag the AST carries is ignored. This is the same phantom-connection class as #7659 (un-indexed collection name), reached through the literal index. The truncation predates PortPath, carried over from the old resolve_port_name.

**Proposal:** Reject a non-integer literal (`is_real` or a fractional value) at parse with a coded diagnostic. When the collection count is known at compile time, check the Position against it, in the same place #7659's un-indexed check lands.

### R94 · fk-0c91be06d188 · medium · open
`crates/reify-constraints/src/dual_jacobian.rs::residual_jacobian` — h1, h6, h11, kind:cross-module, kind:convention

reify-constraints has two derivative sources, and the one exported for the solver is unused. dual_jacobian.rs (task #6672, done) exports Jacobian, JacobianError, JacobianModel and residual_jacobian at the crate root, and TrialModel with them. Its module doc says 'Three consumers are waiting for it: η (#6675) ... μ (#6680) ... λ (#6679)'. #6675 is done but does not consume it. The only LeastSquaresProblem implementation, relate_solve::FrameProblem::jacobian, builds its Jacobian with relate_solve::scaled_residual_jacobian, which uses central differences of step FD_STEP. Outside dual_jacobian.rs itself, residual_jacobian and JacobianModel are used only by tests/dual_jacobian_tests.rs, and neither carries a G-allow marker. The briefing convention requires a production consumer or a G-allow citing a tracked task. The governing PRD (docs/prds/v0_6/geometry-algebra-solver-unification.md, 'Derivatives, three sources') says relation rows get analytic blocks, constraint rows forward-mode duals, and 'finite differences only at the KernelQuery boundary'. The shipped relate solve uses finite differences for every relation row. So the module doc's claim about η is false (h1), the AD seam is a producer with no consumer (h6), and the Jacobian policy has two unreconciled homes (h11).

**Proposal:** Decide which Jacobian source the relate and trust-region path uses. Then either (a) wire residual_jacobian into the continuous core under μ #6680 / λ #6679, add a G-allow above each pub item citing them until then, and correct the η line, or (b) record central differences as the relation-row Jacobian in the PRD, mark dual_jacobian as μ/λ-only with G-allow, and drop the claim that η waits on it.

### R95 · fk-7fbe91c20e82 · medium · filed:9134
`crates/reify-constraints/src/registry.rs::SolverRegistry` — comments, h4, h2

SolverRegistry::solve_inner, the single dispatch core for solve and solve_ranked, is mostly prose. Lines 349-794 are 58% comment lines (261 of 446). One 150-line comment block (lines 492-641) sits over a 7-line ResolutionProblem struct literal and narrates task history ('When task #5720 landed the filter…', 'LAYER 2 … CLOSES that gap'), a cost measurement ('roughly FOUR ORDERS OF MAGNITUDE'), and a rejected alternative ('Restructuring … would therefore trade a real drift guard'). Commit 86f79d3fa6 'docs(5721): record the measured spread-cost tradeoff at all three sites' put that measurement into code. The function also takes a `want_optimality: bool` flag and returns an unnamed 4-tuple (SolveResult, Option<OptimalityStatus>, Option<f64>, Option<Vec<RankedCandidate>>) whose slot meanings live only in its doc comment. It re-tests `auto_params.is_empty()` / `components.is_empty()` even though the prelude's ObjectiveConsumption verdict already encodes both.

**Proposal:** Move the history and measurements to the task records and commit messages, keeping a one-line pointer per invariant. Replace the 4-tuple with a named struct and the bool with an enum or two entry points, and branch the early exits on ObjectiveConsumption.

### R96 · fk-45c54d189935 · medium · filed:12421
`crates/reify-constraints/src/relate_solve.rs::residual_dispatch` — h12, h11, h10

The geometric-relation vocabulary is a bare string (RelationInstance.name: String) matched independently in at least five places, with no shared enum: reify-compiler relation_signatures.rs (RELATION_FN_NAMES, relation_delta_dof, relation_delta_dof_kinds, relation_operand_datum), reify-constraints relate_solve.rs::residual_dispatch, and reify-eval relate_solve.rs's phrase match. residual_dispatch ends in `_ => Vec::new()`, so an unmatched name yields zero rows and the partition then files it as redundant. The single-metric operand is also derived differently on the two sides: constraints takes `scalars.last()` over non-datum operands, while the eval phrase builder takes `scalars.first()` over `sub.is_none()` operands. nominal_delta_dof travels as data only because relation_delta_dof is pub(crate). Pending #6669 (LoweringTable keyed by RelationKind) owns the residual side, but its files_to_modify list omits reify-eval/src/relate_solve.rs, the phrase-match site.

**Proposal:** Mint a RelationKind enum in reify-ir, parsed once by the compiler, carried on RelationInstance, and matched exhaustively in residual_dispatch and the eval phrase builder. Fold this into #6669's scope including reify-eval/src/relate_solve.rs.

### R98 · fk-80c2f82c17d6 · medium · filed:8998
`crates/reify-eval/src/dispatcher.rs::dispatch` — h3, h11, h12

Four separate mechanisms decide which geometry kernel serves a request, and only one of them reads CapabilityDescriptor.

1. **GeometryOps**: dispatcher::dispatch over CapabilityDescriptor.supports(op, repr). It is called at 3 sites in engine_build.rs (6417, 7823, 7838) and is the only production reader of the descriptor.
2. **Default kernel**: queries, export, tessellate, post-process, DFM and constraint passes index geometry_kernels by Engine.default_kernel_name. That name is 74 references in 7 reify-eval files (engine_build 48, engine_admin 11, geometry_ops 8, engine_constraints 4, engine_eval, realization_content, realize_solid_sdf).
3. **Handle provenance**: lookups go through the kernel recorded on a handle and silently fall back to the default kernel when that name is absent (engine_build 9262; realization_content 355).
4. **Hard-coded KernelIds**: Mesh to VolumeMesh and morph storage use KernelId::Gmsh (engine_build 9301, 9453). Voxel/SDF uses KernelId::OpenVdb (engine_build 9635, realization_content 242, realize_solid_sdf 149).

The map key itself varies by construction path. Engine::new and with_prelude store the single kernel under the synthetic DEFAULT_KERNEL_NAME, while with_registered_kernels uses KernelId::as_registry_name. So realization_content needs a registry-name-then-default fallback chain. A request for a handle produced by a non-default kernel can therefore reach a different kernel without any diagnostic.

The descriptor declares Operations only, so query/export capability (cg-ck seam 1) and the Gmsh/OpenVdb conversions are not expressible in it. Each new conversion or kernel adds another hard-coded arm. Related canonical findings cover the trait surface (reify-ir geometry.rs::GeometryKernel h9) and the hard-coded openvdb arm (realization_content h11); this finding is the selection axis that spans them.

**Proposal:** Make kernel selection one function in dispatcher.rs taking (request kind: Op | Query | Export | Conversion, handle provenance, demanded repr) and returning a KernelId. Key geometry_kernels by KernelId, removing the synthetic DEFAULT_KERNEL_NAME. Extend CapabilityDescriptor to declare queries, exports and conversions, so the Gmsh/OpenVdb arms become descriptor rows.

### R99 · fk-c944ff1a913b · medium · filed:9017
`crates/reify-eval/src/engine_constraints.rs::Engine.check` — h7, h5

Engine::check runs eval() and then three check-time passes: dispatch_constraints' RepresentationWithin interception, measure_gdt_conformance and measure_dfm_rules. Their verdicts are read from Engine fields that eval() never writes or clears. achieved_repr_tol is written only by tessellate_realizations and cleared only on the Tessellate* surfaces. realization_handles is written by build and cleared only on the Build/BuildSnapshot surfaces (engine_build.rs reset match: the 'build<->tessellate asymmetry'). capture_repr_tol is set by a separate setter. check()'s own doc states the ordering contract: callers must call set_capture_repr_tol(true) then tessellate_realizations before check(). measure_dfm_rules is a no-op unless a prior build() stamped realization_handles. A check() after an edit without a fresh build injects handles from the previous build, keyed by RealizationNodeId, into the GD&T and DFM measurements.

**Proposal:** Pass the realized geometry view (handles + achieved deviations) into the check passes as an explicit argument produced by build/tessellate, instead of reading retained Engine fields.

### R100 · fk-083c497dc973 · medium · filed:9029
`crates/reify-eval/src/engine_constraints.rs::Engine.collect_active_constraints` — h11, h10

The guard-activation policy (Bool(true) activates the then-branch, Bool(false) the else-branch, anything else neither) is implemented three times over two different data shapes. Engine::collect_active_constraints walks TopologyTemplate.guarded_groups via guard_value_cell and serves check(), check_snapshot, check_constraints_post_geometry and measure_gdt_conformance. EvaluationGraph::active_constraint_ids (graph.rs) walks graph.guarded_groups via guard_cell and serves recheck_active_constraints, i.e. check_constraints_with_values (edit_check) and upgrade_indeterminate_verdicts. invariants.rs::guard_inactive_members restates it over members/else_members with a doc comment saying it 'Mirrors'. No shared predicate exists, so the check() path and the edit/upgrade path pick active constraints by independent code.

**Proposal:** Give the guard decision one home (a function from guard Value to an active-branch enum), and have all three walks call it. Better still, derive the edit/upgrade path's active set from the same template walk check() uses.

### R101 · fk-d98e178717e6 · medium · filed:8992
`crates/reify-eval/src/engine_constraints.rs::Engine.has_repr_capable_kernel` — h12, h3, h10

Engine names its kernels by String, and the production constructor files its picked adapter under the sentinel string Engine::DEFAULT_KERNEL_NAME ("__reify_eval_default_kernel"). Engine::with_registered_kernel is that constructor, used by reify-cli cmd_check/cmd_build and the GUI. The sentinel encodes a construction mode, not a kernel. Production code branches on it in engine_build.rs (`default_kernel_name == Engine::DEFAULT_KERNEL_NAME` selects backward-compat fallback vs NoKernelChain) and in realization_content.rs::resolve_realization_kernel, where a canonical-name miss falls back to the sentinel. Because the sentinel resolves to nothing in the static registry, the engine cannot ask its own kernel's CapabilityDescriptor. Task 6169 therefore added Engine::repr_capable_kernel: Option<bool>, recorded by two constructors, plus a registry fallback with a benefit-of-the-doubt rule. Explaining why the lookup cannot work takes 64 doc lines on has_repr_capable_kernel and unmeasured_reason.

**Proposal:** Key geometry_kernels by KernelId (or keep the KernelRegistration alongside each adapter), and make the backward-compat mode an explicit enum on Engine rather than a reserved string, so capability is read from the held kernel's descriptor.

### R102 · fk-07c78c4ca710 · medium · filed:6944
`crates/reify-eval/src/geometry_ops.rs::try_eval_topology_selector` — h11, h12, h3

New evidence on the prior name-dispatch finding: the remaining string dispatch is now concentrated in selectors, inside one file. TopologySelectorHelper has no from_name. try_eval_topology_selector carries a 43-name string->variant match, and symbolic_eval_helper_for_name carries an independent 25-name match. All 25 also appear in the 43, so adding or renaming a selector needs two edits in the same file plus the compiler-side registrations. Arity is a third copy: TopologySelectorHelper::expected_arity on the eval side vs compiler builtin_signatures. Both name-miss and arity-miss return None, which becomes silent Undef. The constructor half of the prior finding is fixed (enum-keyed tables with a uniqueness test).

**Proposal:** One `impl TopologySelectorHelper { fn from_name(&str) -> Option<Self>; fn is_kernel_free(self) -> bool }` replacing both matches, with arity read from the compiler's builtin signature rather than restated.

### R103 · fk-e984283444b1 · medium · filed:8751
`crates/reify-eval/src/geometry_ops/tests.rs` — tests, h9, h14

geometry_ops.rs's child test module (34,226 lines, 542 tests, `use super::*`) drives geometry_ops through its internals rather than its entry points. It calls 41 private and 25 pub(crate) functions directly, at 609 call sites. This pins the current factoring of a 13,242-line file that is already an h14 alarm and is the area's top fix-churn file (fix-history lead: geometry_ops/tests.rs 69 commits, geometry_ops.rs 60). Any move of a helper into a submodule or change of its signature breaks tests that do not test behaviour at the seam the engine uses (compile_geometry_op, try_eval_*).

**Proposal:** Re-home helper-level tests next to the helper's new module during the split. Convert the rest to drive compile_geometry_op / try_eval_* (or an Engine fixture), and treat a new direct call into a private helper as review-blocking.

### R105 · fk-0375628ba585 · medium · filed:8976
`crates/reify-eval/src/selector_vocabulary_v2.rs::extremal_by_bbox` — h12, h11, h9

Vector-, box- and kind-valued GeometryQuery results (Centroid, FaceNormal, EdgeTangent, BoundingBox, FaceSurfaceKind, EdgeCurveKind) cross the GeometryKernel seam as Value::String text. Each kernel hand-formats JSON with format!("{{\"x\":{}...}}"), and reify-eval re-parses it with an ad-hoc parser: topology_selectors::parse_flat_number_object does a naive split(',')/splitn(':') and rejects unknown keys. selector_vocabulary_v2 then picks a bbox axis by passing a b'x'/b'y'/b'z' byte tag (Axis::as_byte) into parse_bbox_axis_extents_json, which maps it to key strings. The typed shapes already exist on both sides of the seam: the cxx bridge declares `struct Point3 {x,y,z}` and `struct BBox {xmin..zmax}`, and reify-ir already has FaceSurfaceKind/EdgeCurveKind enums, which selector_vocabulary_v2 recovers through try_from_str. So the structure is serialized to text and re-parsed inside one process.

**Proposal:** Give these GeometryQuery variants typed result values (Value::Point/Vector, a BoundingBox value, Value::Enum for surface/curve kind) produced directly from the FFI Point3/BBox structs. Delete parse_flat_number_object and its siblings, and pass Axis, not a byte tag.

### R108 · fk-925d0004d647 · medium · filed:9020
`crates/reify-eval/src/tolerance_combine.rs::realization_belongs_to` — h12, h11, tests

The achieved representation-deviation table is a BTreeMap<String, f64> keyed by an entity_path string (written in geometry_ops.rs at line 13219). eval_representation_within resolves a subject to a key two ways: realization_ref.to_string() on the value path, or a prefix scan through realization_belongs_to on the type path. realization_belongs_to's own doc says its grammar (first '#realization[' marker after a struct-name prefix) deliberately differs from reify_core::RealizationNodeId::FromStr, which splits on the last marker. It accepts that a sub-scoped 'Asm.part#realization[0]' is not matched (C-BOUND-2). So one identifier has two parsers with different answers, and the refine loop (#6171/#6168) must use the string predicate to stay in step.

**Proposal:** Key the table by RealizationNodeId (or a typed (struct, index) pair) and answer 'belongs to' with a typed comparison of entity components. Delete the string predicate.

### R109 · fk-03a95234280e · medium · open
`crates/reify-geometry/src/lib.rs` — h9, h1, h6, kind:cross-module

reify-geometry is a production crate in name and dependency graph only. Its one source file holds SingleKernelHolder, and its own Cargo description says it exists 'for tests; production uses Engine::with_registered_kernel'. Its tests/ hold the repo-wide INV-GEO-5 delegation lint, a syn walk over every `impl GeometryKernel for` under crates/*/src and crates/*/tests. reify-cli/Cargo.toml and gui/src-tauri/Cargo.toml list reify-geometry under [dependencies], yet neither crate's source mentions reify_geometry or SingleKernelHolder. The last uses went with fdfc720a3d8 (cli) and 8f73bb947a2 / 57ee5b0c3f8 (gui), all 2026-05-01, when kernel boot moved to inventory registration. Its real consumers are about 58 reify-eval integration-test files plus the INV-GEO-5 guard. Meanwhile reify-test-support already hosts the other delegating test double (kernel_doubles::ObservingKernel) that the same guard checks. An agent looking for 'the geometry layer' lands on a test double (h1). The binaries carry a dead dependency edge (h9). The crate's purpose cannot be stated without 'and' (test double and repo-wide lint host, h6).

**Proposal:** Remove reify-geometry from reify-cli's and reify-gui's [dependencies]. Then either move SingleKernelHolder into reify-test-support beside ObservingKernel and re-home the INV-GEO-5 lint tests (for example under reify-ir or reify-test-support), updating docs/invariants.md INV-GEO-5 and design-invariants.md's enforcement paths; or keep the crate and rename it to say what it is.

### R112 · fk-92d313d2986f · medium · filed:12421
`crates/reify-kernel-gmsh/src/init.rs::lock` — h10, h11, h7

Every gmsh mesher must follow a library-session protocol, and each entry point restates it by hand. The order is: init::lock, init::ensure_initialized, MeshSizeScope::entered, ffi::clear, General.Terminal=0, LogCapture::armed (which must come right after the Terminal write), then mesh_generate_with_recovery (which no caller LogCapture seam may also cover), then read_tet_connectivity and a trailing best-effort clear. mesh_to_volume, refine_volume_with_size_field, mesh_surface_to_volume_with_attribution and mesh_plane_2d each repeat it. The invariant is enforced by prose that enumerates the callers by name (mesh_generate_with_recovery's doc: 'None of this function's four callers ... Each ... arms one LogCapture right after its own General.Terminal write'). The copies have already diverged: mesh_plane_2d has no trailing clear, and refine_volume sets ElementOrder before Algorithm3D where the others do the reverse. The P1->1.0/P2->2.0 ElementOrder mapping is copied 3 times. The P1->4/P2->10 tet stride is copied 3 times in-crate (init, fill_metrics, through_thickness) beside reify_ir::VolumeMesh::nodes_per_element, and init.rs's own doc acknowledges that with no task cited.

**Proposal:** Introduce one session constructor in init.rs that performs lock + init + size scope + clear + terminal + capture, returns a session type the meshers take, and owns the trailing clear on drop. Move the element-order tables to the reify_ir type that owns the fact.

### R114 · fk-be71e46c3dd5 · medium · open
`crates/reify-kernel-occt/cpp/occt_wrapper.cpp` — h14, h13, comments

occt_wrapper.cpp is 6707 lines, 3.3 times the 2,000-line alarm, and 1755 of them are comment lines. The Rust side was partitioned since the last review (execute.rs, history.rs, query.rs, op_args.rs, shape_store.rs; lib.rs went from about 16k to 1683 lines), and step_io.cpp, occt_fixtures.cpp and boolean_safe_frame.cpp were carved out over occt_common.h. The main TU still holds every other concern behind '// ---' banners. Measured partition: boolean normalization, n-ary fuse, booleans and their history (from 'Shared boolean-result normalization' to 'Transforms', about 2100 lines incl. sweep/loft/local-feature history); transforms, mirror/pattern, thicken/shell/offset and draft (about 'Transforms' to 'Wire helpers', about 890 lines); wire and curve construction (about 'Wire helpers' to 'Loft', about 600 lines); queries, analytic-datum projection and conformance queries (about 'Wire queries' to 'OcctShape lazy accessor', about 1380 lines). Heuristic-13 symptoms the split must resolve: build_trsf is forward-declared before arbitrary_pattern and defined in the query section, and normalize_boolean_result/fuse_shape_list (anonymous namespace) are used by the pattern realizers. Both would have to move into an internal header below the new TUs, as occt_common.h already does for step_io.cpp. That gives a downward include, not a reach-back.

**Proposal:** Split along the four sections above into separate TUs. Move the shared helpers (build_trsf, normalize_boolean_result, fuse_shape_list, require_boolean_safe_frame) into an internal header or helper TU that the new TUs include downward. Record the measurement in the task record. build.rs's .file() and rerun-if-changed lists grow accordingly.

### R115 · fk-df9654204d4a · medium · open
`crates/reify-kernel-occt/src/execute.rs::execute_with_history` — h11, tests

Seven ops (Union, Difference, Intersection, Extrude, Revolve, Sweep, Loft) are built by two separate C++ constructions, one per entry point. execute() calls boolean_fuse/cut/common, make_prism, make_revolve, make_pipe and loft_profiles. execute_with_history() calls history::*, which calls boolean_*_with_history, make_prism_with_history, make_revolve_with_history, make_pipe_with_history and make_loft_with_history. In occt_wrapper.cpp each history twin re-states its sibling's validation and maker setup by hand: make_revolve_with_history repeats make_revolve's finiteness, axis and angle checks and its Shell->Solid/OrientClosedSolid fix-up, and make_loft_with_history's comment says 'Mirror loft_profiles'. Only the booleans share a core (run_binary_boolean vs run_binary_boolean_with_history over build_boolean_pass and normalize_boolean_result). Production realization (engine_build.rs) goes only through execute_with_history. The crate's tests mostly drive the other path: 667 `.execute(&` calls versus 18 `.execute_with_history(&` calls under crates/reify-kernel-occt/tests. execute_with_history_lowering.rs checks record kinds and length decoding but not that the two builders produce the same shape. A fix to one builder therefore passes most of the suite without reaching the production builder.

**Proposal:** Make one construction per op: each non-history entry point calls its *_with_history twin and drops the records, or both call a shared C++ builder returning the maker and the history is read only when asked. Then execute's arms for these seven ops reduce to execute_with_history(...).0. If the duplication is kept, add a parity test over the seven ops comparing volume, face count and BRepKind across both paths.

### R119 · fk-030602c2fd62 · medium · filed:8976
`crates/reify-kernel-occt/src/lib.rs::OcctKernel.query` — h12, h11, h9

Point-, vector- and bbox-valued GeometryQuery answers cross the kernel/eval boundary as JSON-shaped strings and are parsed back by hand-rolled parsers. This includes Centroid, CenterOfMass, BoundingBox, EdgeTangent, FaceNormal, ClosestPointOnShape and FaceNormalAt, all encoded as `Value::String("{\"x\":..}")`. Typed variants already exist: Value::Point, Value::Direction, Value::BoundingBox and Value::Matrix. The same query() already uses Value::Point/Direction/Plane/Axis for FaceAnalyticDatum/EdgeAnalyticDatum. centroid_json's doc says other arms keep inline format! because "no cross-arm equality contract applies". Yet the four inline arms emit the identical shape precisely because one eval parser (topology_selectors::parse_xyz_value) consumes them all, so the contract exists and is held by convention. FaceSurfaceKind/EdgeCurveKind also return enum names as strings, decoded downstream by try_from_str.

**Proposal:** Return Value::Point / Value::Vector / Value::BoundingBox / Value::Matrix from query(), with one typed accessor in reify-ir per shape. Delete the 11 parsers, and return the surface/curve kind as Value::Enum or a typed enum.

### R123 · fk-6f62eda7648d · medium · open
`crates/reify-kernel-openvdb/src/kernel_real.rs::apply_rigid_transform_to_mesh` — h10, kind:defect, comments

The unit-quaternion invariant on GeometryOp::ApplyTransform is enforced in one place only: OCCT's C++ build_trsf, which throws when |q|^2 is off 1 by more than 1e-6, with the comment 'Non-unit inputs produce silently wrong transforms — better to fail loudly'. OpenVdbKernel's ApplyTransform arm (execute_apply_transform) checks only finiteness, then apply_rigid_transform_to_mesh builds the rotation matrix from q as given. A non-unit q therefore scales and shears the placed isosurface mesh and returns Ok. The function's doc claims 'both kernels interpret GeometryOp::ApplyTransform identically', but OCCT refuses the same input that OpenVDB silently distorts. build_trsf's own doc says callers such as kinematic-chain accumulators drift and must normalise, so non-unit input can reach this arm. The comment in the OpenVDB arm also cites 'crates/reify-kernel-occt/src/lib.rs:2783-2795' for OCCT's guard. lib.rs is now 1683 lines, and the guard lives in execute.rs's ApplyTransform arm.

**Proposal:** Give the invariant one home that both kernels call: a reify-ir validator used by OCCT's ApplyTransform arm and OpenVDB's execute_apply_transform, or a construction-time check on the op, with build_trsf kept as the defence-in-depth floor. Add an OpenVDB test that a non-unit quaternion is refused. Replace the line cite with the symbol.

### R125 · fk-7e3c3d10ae46 · medium · filed:8891
`crates/reify-stdlib/src/geometry.rs::diagnose` — h10, h3, h11, comments

stdlib geometry builtins report failure in two separate string dispatches over the same names. eval_geometry(name, args) returns a bare Value::Undef with no reason, from 84 return sites over 47 names. diagnose(name, args) re-dispatches on the name and re-classifies the args to reconstruct why, for only 19 of those names. The other 28 names (e.g. frame3, transform3 with a wrong-kind arg) are silently Undef. Where both arms share a classify_* Result (affine_map) the reasons agree by construction; elsewhere the eval arm's early `return Some(Value::Undef)` guards and the diagnose arm's checks are independent code. diagnose itself is 229 lines, 112 of them prose (49%), largely rulings, escalation ids and task histories (A7, esc-5791-3, RULING #6126) answering reviewers. The same eval_X/diagnose twin pattern recurs in at least 7 stdlib modules with three different signatures.

**Proposal:** Have each builtin arm return Result<Value, Rejection>, and derive both the Undef and the Diagnostic from the Rejection at the single call site in reify-expr. Move the rulings prose to the PRD/docs, with a pointer.

### R126 · fk-f9797f4c60b0 · medium · open
`crates/reify-stdlib/src/geometry.rs::eval_geometry` — h14, h4, tests, h6, kind:deep-read

geometry.rs is 10,097 lines, up from 9,905 at the previous review over 21 commits. Production is lines 1-2641, of which 1,191 are comment lines (45%). The rest is one inline `mod tests` of 7,455 lines and 324 #[test], which imports private items through super (eval_geometry, compose_transforms, construct_point_or_vector) and drives them directly. eval_geometry is one function of about 735 lines (605-1339): a single match over 43 name arms covering determinacy predicates, frame, transform, affine, datum, bbox, point/vector constructors, field ops and projection. Eight of those arms (determined, undetermined, constrained, partially_determined, sample, gradient, divergence, curl) are Value::Undef stubs that compiled code never reaches: the compiler lowers determinacy to DeterminacyPredicate, and reify-expr intercepts the field ops. Measured partition: an affine family (affine_* arms, mat3_mul/mat3_apply/affine_mat3_inv, AffineMapFault, classify_affine_map_args); a rigid-transform family (transform_*, twist decoding, normalize_quat_input, decompose_transform); a datum family (midplane..frame_at, DatumFault, classify_datum_*); bbox; and point/vector constructors. Each needs only the low decode helpers (decompose_point3/decompose_vec3/make_point3), which measure.rs and axis_line_rotation.rs already import downward. No candidate imports back up. The heuristic-13 symptom count is zero, so the split is legitimate. The recently landed direction.rs, measure.rs and axis_line_rotation.rs (each with its own DISPATCH_NAMES, classifier and diagnose) are the template.

**Proposal:** Split geometry.rs into per-family modules on the direction.rs pattern. Each module owns its DISPATCH_NAMES slice, its classifiers, its eval arms and its diagnose arm, over a shared decode module. Move each family's tests with it, driving try_eval_builtin/eval_builtin and diagnose rather than private functions. Drop the unreachable stub arms or register those names as intercept-owned, so try_eval_builtin does not claim them.

### R127 · fk-76e1dc7c434e · medium · filed:8895
`crates/reify-stdlib/src/lib.rs` — h3, h10, h11

Builtin diagnostics form a second name-keyed axis that the builtin registry does not cover. reify-stdlib re-exports 10 per-family `diagnose` classifiers (stackup, dfm, tolerancing, fea, geometry, orientation, flexure, dynamics, snapshot …). Each is hand-wired into one of four reify-expr functions: emit_undef_builtin_diagnostics (post-Undef only), emit_flexure_diagnostics, emit_dfm_diagnostics, emit_snapshot_diagnostics (both-path). Which bucket a family belongs to, and the claim that 'the six name families … are disjoint', are stated only in comments. docs/prds/v0_6/builtin-signature-registry.md has no diagnostic column, so the family-by-family migration leaves this axis string-keyed. A family without a hook fails silently: eval_sweep has 29 `Value::Undef` exits with no diagnose classifier, so every malformed sweep/dim/sweep_grid call yields a bare undef.

**Proposal:** Add a diagnostic column (kind + hook) to the builtin registry row, or a single stdlib-side `diagnose(name, args, result) -> Vec<Diagnostic>` that dispatches internally, so reify-expr calls one function.

### R128 · fk-7bfc9a5014e2 · medium · filed:8843
`crates/reify-stdlib/src/sweep.rs::driving_joint_kind` — h12, h11

Joint kind is a string field on a Value::Map ('kind' => "prismatic"/"revolute"/…). The kind-to-motion-dimension mapping is re-matched in sweep.rs twice (driving_joint_kind and wrap_value_for_driving_joint, each with a dead "planar" arm), in snapshot.rs (wrap_midpoint_for_joint, wrap_jointvalue_for_joint), in loop_closure.rs::value_for_joint (93.8% line-similar to snapshot's wrap_jointvalue_for_joint), and in dynamics/eval.rs. All this while a typed JointKind enum exists in loop_closure_value.rs, whose from_str doc says 'if a new kind is added there, a variant must be added here too'. sweep.rs also reaches its siblings by string name through the 24-family fall-through chain (eval_builtin("bind"), eval_builtin("snapshot")). The in-flight #7188 branch (SingleDofKind) touches joints.rs and snapshot.rs only, and pending #7974 names loop_closure.rs only. Neither names sweep.rs.

**Proposal:** Have #7188's SingleDofKind (or JointKind) be the only kind parser, and route sweep.rs's two helpers through it in the same consolidation as #7974. Call snapshot/bind kernels directly rather than via eval_builtin strings.

### R129 · fk-e90cf61da43a · medium · filed:9133
`slug:constraint-geometry-comment-drift` — comments, h1

Production prose in this slice is 42-72% of non-blank lines, and much of it is reviewer-answering text: measurements, rejected alternatives, 're-measured (task #5711 step-7)', 'History (task #4700 -> #4710)'. That kind of prose drifts. 24 of the 105 commits on solver.rs since 2026-07-06 exist only to correct, retire or re-measure its own comments ('Fix stale line-number cites', 'drop two stale claims from the comments just added', 'correct the three claims this branch falsified'). Drift is present elsewhere at this tree: all 7 cross-file line cites in manifold kernel.rs to reify-kernel-occt/src/lib.rs land on unrelated code (456-466 is the history-buffer struct; get_shape is at 870, extracted_faces at 644); engine_constraints.rs cites itself at ':42-62' and measure_dfm_rules at ':842-854', and both are wrong; dispatcher.rs's module doc says ReprKind has 4 variants and bounds the BFS at 4 expansions, but ReprKind has 5; kernel_real.rs cites 'line ~120' for a clear() now at 469. reify-audit's PCITE lane covers capability-manifest cites only, so nothing gates source-comment line cites.

**Proposal:** Move reviewer-answering prose (measurements, rejected alternatives, task histories) into commit messages and task records. Keep rationale that must persist in docs/ or the PRD behind one symbol-anchored pointer. Replace path:line cites with symbol anchors, as docs(6990) did for solver.rs.

### R138 · fk-c3ea456a9a23 · medium · filed:12423
`scripts/reify_verify/__init__.py` — h13, kind:deep-read, comments

The Python gate defines its behaviour by reference to a file that no longer exists. scripts/reify_verify/__init__.py says that where a docstring says 'bash' or names a verify.sh function, it means the replaced body, 'readable in the cutover commit's parent'. The package has 138 occurrences of 'bash' across its modules: bashcall 43, build 32, environment 14, releasescope 11, cli/selection 10, stepproc 9, narrowing 8, confirm 8. Most state a contract as parity with that body rather than as the module's own behaviour. Examples: build's module docstring ('the stages, in the order the pre-cutover bash verify.sh ran them'), cli ('Every message is byte-identical to bash's'), render.render_text ('byte-identical to scripts/verify.sh's print loop'), journal ('verify.sh's _vl_* layer, ported exactly'), environment ('build ports scripts/verify.sh's apply_env and _jobserver_owner_live'), and releasescope.release_declared, which explains its refusal by bash's `set -e` semantics. The cutover is done (task 9112). An agent changing these modules cannot Read the reference with its tools, only through git archaeology, so the files do not make sense in isolation. Their parity prose also invites keeping accidental bash behaviour that is no longer anyone's requirement.

**Proposal:** Restate each module's contract in present tense as its own behaviour: order, messages, exit codes. Move the parity ledger (the D8 'listed divergences', the 'as bash does' notes) into the PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md, where it is history. Drop the __init__ pointer to the cutover commit's parent.

### R139 · fk-f2755196d7f3 · medium · filed:9194
`scripts/reify_verify/scope.py::resolve_scope` — h10, h11, kind:critical-path

Heuristic 10, clear invariants uniformly enforced: the invariant 'a merge into main runs the merge gate (--profile both, role=merge)' has two enforcement points that disagree, and the weaker one marks the move as sanctioned. When a hand `git merge <branch>` on main hits conflicts, the user resolves them and runs `git commit`. Git then runs pre-commit, not pre-merge-commit, which per githooks only fires for an automatically created merge commit. pre-commit calls hooks/project-checks, which runs `verify.sh all --profile debug --scope staged --include-infra` with DF_VERIFY_ROLE unset, so the role is `task`. verify.sh's MERGE_HEAD defence (the top-level block before `cd "$REPO_ROOT"`) forces only SCOPE=all. PROFILE stays `debug`: --profile was explicit (PROFILE_EXPLICIT=1), and the role-based `both` default fires only for merge/background. As a result the release-only tests that hooks/pre-merge-commit's header says run 'exactly once, at merge' (reify-solver-elastic's #[cfg_attr(debug_assertions, ignore)] buckling/eigensolve tests) never execute. pre-commit then calls main_gate_mark, and hooks/reference-transaction logs 'sanctioned main move'. scripts/land.sh aborts on conflict, and DF's merge worker verifies with role=merge, so neither sanctioned path produces this. But a conflicted hand merge is exactly the class of move the tripwire exists to classify, and it records it as sanctioned after a debug-only gate.

**Proposal:** In verify.sh's MERGE_HEAD block, also force PROFILE=both and the merge role (or refuse a debug profile while MERGE_HEAD is present). Alternatively, have hooks/pre-commit detect MERGE_HEAD and run the pre-merge-commit gate instead of project-checks. In S18 this is one row of the role/scope record (D3/D5).

### R140 · fk-5f3dcd2ae885 · medium · filed:9124
`scripts/seed-warm-lane.sh` — comments, h13

The most-patched shell primitives carry their review history inline, and that prose drifts. seed-warm-lane.sh is 60.6% comment lines. Many of them answer a reviewer rather than explain code: measurements ('measured at 0.249s ... on the live 254-worktree store'), amendment narratives ('amendment 2, correcting this doc-comment's earlier claim'), placement defences, and repeated 'do not restate it here' cross-references. The 7-line _close_inherited_fds carries a 46-line comment. The file:line pointers in this prose have moved: seed-warm-lane.sh cites warm-lane-gc.sh:648-649 for the `2>&1 | while read` shape, now at line 690; it cites git-rerere-guard.sh:735-758 for cmd_arm, which starts at line 751; flake-density-report.py cites run_all.sh:711-715 for a record now built at 706-713. Comment-only commits make up 16 of 58 seed-warm-lane.sh commits and 5 of 16 verify-pipeline-guard.sh commits since 2026-07-06.

**Proposal:** Move measurements, amendment histories and placement defences to the commit messages or task records they answer. Keep the normative rationale in PRD §9.5, pointed to by section rather than by line, and replace file:line pointers with symbol names. The file then holds only what the next editor needs to read.

### R142 · fk-3d9c0153c359 · medium · filed:9317
`scripts/seed-warm-lane.sh::_sidecar_path` — h11, h10

Heuristic 11 (SPOT). The warm base's build configuration (RUSTFLAGS and the invocation fingerprint) is recorded in two homes, and the two fail-closed guards each read a different one. refresh-warm-base.sh, the production promoter, writes `<base>/target.rustflags` and `<base>/target.invocation` (575-576), and warm-lane-preflight.sh Checks 4/5 read those (135, 154). seed-warm-lane.sh's B5/D4 RUSTFLAGS guard and S1 invocation guard (871-890) read RUSTFLAGS= and INVOCATION= from `$(dirname base)/.warm-base-meta` (_sidecar_path, 490-494). Only `seed-warm-lane.sh --record-base` writes that file, and it has no production caller: the git grep hits are tests only (test_warm_lane_pool.sh, test_target_per_lane_independence.sh). The live pool confirms it. /home/leo/src/warm-lanes/base holds target.rustflags and target.invocation (both empty, written 2026-10-13 22:22) and no .warm-base-meta. _sidecar_read returns '' for an absent file, so the seed guard in production asserts 'env RUSTFLAGS is empty', not 'env matches the base'. A base promoted with --rustflags X would pass preflight under X and be refused by seed under X, and the reverse also holds. The stamps differ in a second way. refresh writes them to the symlink path after the atomic swap, last-writer-wins. Its own .basecommit and .buildroot, by contrast, are written per generation, before the swap, so that they stay 'TOCTOU-free under concurrent refreshes (inv.8)'.

**Proposal:** Keep one per-generation build-config stamp, written by refresh before the swap beside .basecommit. Both seed and preflight should read it, and the seed guard should fail closed when the stamp is absent rather than default to ''. #5614's --build-fingerprint generalisation is the natural vehicle.

### R146 · fk-03d27a868cfd · medium · filed:12423
`scripts/verify.sh::emit_nextest_pass` — h3, h12, h11

The debug/release profile axis in verify.sh has no profile record. Every per-profile fact is a pair of global variables suffixed _DEBUG/_RELEASE, and an inline `[ "$x" = "release" ]` selects between them. There are 5 such selections in 3 functions: confirm_failed_run 1468, emit_nextest_pass 3312/3357/3433, and add_test_passes 3642. The pairs are _CONFIRM_MANIFEST, _CONFIRM_SIDECAR, REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE, _RETRY_NEXTEST_*_APPLIED and _VERIFY_TEST_TIMEOUT, together with their REIFY_VERIFY_*_{DEBUG,RELEASE} env overrides.

emit_nextest_pass does not receive the profile at all. It receives the cargo flag string `rel` (" --release" or "") and recovers the profile twice by pattern match: `case "$rel" in *release*)` at 3301 and 3431.

The profile is also not independent of the role axis. When --profile is not given, DF_VERIFY_ROLE picks the profile (887-893), and per-role walls are applied inside the release branch. The canonical add_test_passes h11 counts one duplicated confirm-path selection; this finding is the whole profile axis.

**Proposal:** Pass the profile name explicitly to emit_nextest_pass, and derive the cargo flag, manifest, sidecar, retry filter and wall from one profile table (an associative array keyed by profile) that every consumer reads.

### R148 · fk-26e1e3d2eb67 · medium · filed:8647
`scripts/warm-lane-audit.sh::_plan_anchor` — h12, h11

warm-lane-audit.sh parses two dark-factory-owned JSON records with hand-rolled extractors. _record_scalar is a sed regex for flat string scalars in <state-dir>/<lane>.json. _plan_anchor is a 69-line awk tokenizer over .task/plan.json that pairs each 'status' with the 'commit' that follows it in document order, with backslash and quoting guards. Raw LaneState strings are mapped through a table that mirrors orchestrator/lane_lifecycle.py. The stated reason is that the script must not depend on jq or python3. The extractor's correctness rests on how the producer lays the file out: prerequisites before steps, commit after status within an entry, a flat top-level task_id. If an entry carries commit before status, no anchor is found and the lane reports '-' (nothing recorded) rather than UNKNOWN, so a stranded lane drops out of plan_stranded. Output is also hand-built JSON: 18 HEADROOM fields in two parallel positional printf format/argument lists (table and JSON).

**Proposal:** Read the records with `python3 -I` and stdlib json (the gate's own interpreter) behind one read_json_field helper that has an explicit 'unparseable' outcome, or have dark-factory expose anchor and state through a CLI. Build table and JSON output from one ordered field list.

### R149 · fk-6fab601d98c2 · medium · filed:8641
`scripts/warm-lane-audit.sh::_task_status_raw` — h11, comments

The backing-task status-oracle contract is implemented three times, each copy claiming to mirror the others 'byte-for-byte'. The contract: `"$cmd" "$id" 2>/dev/null | tr -d '[:space:]' || true`, empty output means unknown, done|cancelled means terminal. The copies are preflight Check 6, audit's _task_status_raw/_status_bucket, and degenerate-ref-check's _ref_status. Audit's comments still cite warm-lane-gc.sh's _backing_task_terminal and --status-cmd as fellow consumers; task 5326 removed both, and gc.sh now has zero STATUS_CMD references. The same copy-instead-of-share applies elsewhere. _matches_glob is 'lifted verbatim from warm-lane-gc.sh' into audit, and _is_git_worktree exists in both. task/NNNN branch-to-id parsing appears in 3 scripts. Log helpers are redefined in 8 of 11 files, with three different hint() formats. The family already shares three seams correctly (lib_live_refs.sh, lib_lane_lock.sh, lib_task_citation.sh).

**Proposal:** Add scripts/lib_task_status.sh with task_status_raw <cmd> <id> and task_status_bucket <raw>, plus a task-branch-to-id helper. Source it the way lib_lane_lock.sh is sourced, and add a lib_warm_lane_log.sh for the log helpers.

### R150 · fk-88b919fdea3f · medium · open
`scripts/warm-lane-gc.sh` — h11, tests, h10, kind:cross-module, kind:coverage

Production does not run reify's GC copy, but reify keeps fixing and testing that copy. dark-factory-orchestrator.yaml sets git.warm_lane_df_preferred_scripts: [warm-lane-gc.sh], and reify-warm-lane-gc.service's ExecStart runs dark-factory's warm-lane-gc-sweep.sh, which calls DF's own warm-lane-gc.sh. Even so, five reify tasks changed scripts/warm-lane-gc.sh or warm-lane-gc-sweep.sh between 2026-12-15 and 12-17 (9611, 8624, 8635, 8668, 8541). test_warm_lane_gc.sh (3,108 lines, SCRIPT=$REPO_ROOT/scripts/warm-lane-gc.sh) gates only that copy. The two copies now differ by 1,619 diff lines (reify 1,068 lines, DF 1,543). Fixes cross over only by hand: DF 14277 ported 8635's env contract, but 8624 was never ported. Task 8624 (bdc752b987d) put reify's GC lane lock behind lib_lane_lock.sh. That fixed two things: a lock that cannot be opened no longer aborts the whole reclaim under set -e, and release is now `flock -u`, not `exec 8>&-`. lib_lane_lock.sh's own LANE-LOCK RELEASE CONTRACT measures that `exec 8>&-` leaves the lock held 14-16 times in 200 trials while a forked seed child holds a dup, and the result is a spurious acquire refusal. DF's live copy, at its main ce28423593, still does `exec 8>"$lane_lock"` … `exec 8>&-` around a call to reify's seed with --assume-lane-lock-held. The live copy therefore still carries the race the reify tests report as fixed. lib_lane_seed.sh (9611) is sourced only by the dormant reify copy; its probe program is byte-identical to DF's lib_lane_seed.sh. thin-warm-lane.sh's T3 comment, 'The same lane lock seed-warm-lane.sh and warm-lane-gc.sh take, through the same lib', is false for the GC that actually runs. This adds to the fixed carried finding fk-60aa699ea8ce: the lib it proposed exists, but production GC does not use it.

**Proposal:** Pick one owner for GC and stop maintaining two copies. Either (a) freeze reify's copy as the rollback: delete it and its tests and libs from active development (rollback = git revert of the deletion plus the two documented arm reverts), and port 8624's lib_lane_lock adoption to DF's copy now; or (b) undo the cut-over. Until one is chosen, have any reify task that edits warm-lane-gc*.sh name the DF port task in its done criteria, and correct thin-warm-lane.sh's T3 comment.

### R152 · fk-91bac0103c72 · medium · filed:9182
`scripts/warm-lane-source-integrity.sh` — h10, comments

Umbrella principle nothing-vacuous-and-unowned, and heuristic 10. The vanished-tracked-file detector shipped by task 7227 on 2026-09-10 has no production invoker and no live owner for one. Its header says 'Reify ships this primitive; dark-factory owns the agent-session-start invocation'. At this tree no reify hook, script or timer calls it: the git grep hits are its own test, CLAUDE.md, the seed test and the direct-sets TSV. git grep over dark-factory orchestrator/src and shared finds 0 references. Task 7227's deliverable 4 assigned the invocation to dark-factory, but no dark-factory or reify task to wire it was found (search_tasks on both stores, threshold 0.45-0.5). CLAUDE.md's Warm lanes section cites it as the 'vanished-file detector' for the esc-7106-5 class. The incident that motivated it is still unattributed and waiting for a second sighting, and an unrun detector cannot produce one.

**Proposal:** Pick one of the three exits. File the dark-factory wiring task, run at acquire tail or session start, fail-open, exit 3 to an info escalation. Or have seed-warm-lane.sh --fresh-checkout's tail run it as it does hooks-armed-guard. Or delete the detector and the CLAUDE.md pointer.

### R153 · fk-675538e6c170 · medium · open
`tests/infra/run_all.sh::_ra_skip_engine` — h14, comments, h6, kind:deep-read

run_all.sh is 2,696 lines, up from 2,299 at the last review (26 commits), and 1,404 of them are comment lines. That is past heuristic 14's 2,000-line alarm. Measured partition: the merge-gate content-skip engine is one cohesive unit at about lines 1580-1860, 204 non-comment lines. Its functions are _ra_skip_read_closures, _ra_skip_read_state, _ra_skip_closure_specs, _ra_skip_engine and _ra_skip_state_write. It has its own manifest (run-all-skip-closures.manifest), its own state-ledger line grammar and its own drift guard. Apart from its own _RA_SKIP_*/_RA_STATE_* globals, it reads only SCRIPT_DIR, _H2_CLASSIFICATION_LIB and _RA_FLAKY_LEDGER (the last only inside a warning string), and it calls only already-sourced lib functions (reify_git_env_scrub, run_all_ledgers_main_checkout_unresolved). It has two call sites: _ra_skip_engine on the pool path and _ra_skip_state_write at the tail. Extracting it as tests/infra/run-all-skip-lib.sh, taking infra dir, state path and manifest path as arguments, shows no heuristic-13 symptom: no upward import, no reach-back into run_all-private state beyond the warning text. It would follow the pattern run_all.sh already uses for run-all-classification-lib.sh and run-all-spawn-order-lib.sh. The ~120-line usage header carries task-history narrative (H2/H3/H9, task numbers, esc ids) that belongs in commit or PRD prose.

**Proposal:** Move the content-skip engine into a sourced run-all-skip-lib.sh with its own hermetic test driving the public functions. Pass the flaky-ledger path into the warning as an argument. Trim the header to the current CLI and exit-code contract, with pointers to the PRDs.

### R156 · fk-a86e30ad9ecb · medium · filed:8707
`tests/infra/test_cpu_load_governance.sh` — h11, tests, h10, h13

The ROW decision policy is split across Python and bash, and the copies have drifted. cpu_gov_instrument.slowdown_within_bound (floor <= s <= k*floor and s < 10) is called only by its own _selftest, which Cycle SELF asserts on. The live ROW3-1 verdict instead uses the bash _row3_within_bound (s <= k*floor and s < 10, with no floor check), even though its comment calls it 'the SINGLE source of truth'. psi_below_band, which per its docstring mirrors cpu-admit.sh, also has no caller outside the selftest. The ROW1-1-VACUITY-1/2 assertions re-implement the saturation comparison in inline awk instead of calling the comparison the live ROW1-1 assert uses, so changing the production comparison would not fail them. That contrasts with the ROW3 bound, which was extracted to prevent exactly that. The instrument also re-exports jobserver-tuning-harness's private _read_proc_stat, and SELF-3 pins it as a 're-export contract', yet no consumer imports it through the instrument. The header documents the knob REIFY_CPU_GOV_TEST_MIXFACTOR as 'UNUSED', and nothing reads it.

**Proposal:** Give each ROW verdict one predicate with one home, preferably the Python instrument, where it can be unit-tested. Delete slowdown_within_bound and psi_below_band or route the bash calls through them. Point the vacuity asserts at the production predicate. Drop the _read_proc_stat re-export, its SELF-3 pin and the dead knob doc.

### R159 · fk-6ccbfc296ee8 · medium · filed:9110
`tests/infra/test_occt_flock_gate.sh` — h6, h1, tests, comments

The file is named and headed for scripts/cargo-test-occt-gated.sh, yet 867 of its 1,368 lines (129-995) are verify.sh --print-plan contracts for timeout knobs and role walls (Tests 10-13, 17, 17b and T1-T18-BG). Those are unrelated to the wrapper, which .config/nextest.toml says is 'NO LONGER invoked by verify.sh'. The file runs two overlapping numbering series (Test 14-17 for the wrapper, T14-T17 for verify.sh), and a prose NOTE is needed to tell them apart. Two of its wrapper checks pin comments rather than code: Test 5 (`grep -q 'flock -x'`) and Test 7 (`grep -q 'exec'`) match only comment lines in the wrapper, so they turn red on a reworded comment and stay green on a code regression. scripts/occt-touching-crates.txt and scripts/release-sensitive-crates.txt still describe the wrapper as 'the flock wrapper used for gated passes' and 'used for the OCCT-touching release crate (reify-eval) which stays flock-gated in release'.

**Proposal:** Move the T-series and Tests 10-13/17/17b into a verify-timeout-knobs test, and carry occt_plan_grep_or_dump into plan_capture_lib.sh under a neutral name. Delete the comment-matching source greps, since Tests 8/9/18 already drive the behaviour. Correct the two crate-list headers.

### R162 · fk-0486a15b1923 · medium · open
`tests/infra/test_seed_warm_lane.sh` — h14, h6, tests, kind:coverage

test_seed_warm_lane.sh is 6,145 lines (6,007 at the last review) and tests several subjects. Heuristic 14 permits splitting a test file for exactly that reason. (1) Seed's CLI behaviour: Blocks A-Q, S, U and W, the file's real subject. (2) The suite's own isolation harness: R0-R9, about lines 5453-5927. These test make_isolated_lane's contract, a duplicate-definition guard, the hits recorder and the litter guard, which are properties of the test fixtures, not of seed. A shared tests/infra/seed_warm_lane_harness.py already exists as a natural home. (3) Source-text lints of seed's layout: V8/V13/V17 (the _v8_detach_offenders awk), already carried as fk-882bde3953cf. CAP-B9 (task 8670, 2026-12-16) adds another of the same shape: _cap_parser_flags is an awk extractor of the parser's case arms, with three mutation copies of the script. A change to seed's behaviour costs a reader a 6,145-line file, and those three populations change for different reasons.

**Proposal:** Partition by subject. Move the R-block harness tests next to the harness module they exercise, as their own member. Move the structural source lints (V8/V13/V17, CAP-B9's extractor) into one lint member, or retire CAP-B9's extractor as the next finding proposes. Keep test_seed_warm_lane.sh for seed's CLI behaviour.

### R166 · fk-7bc1c1449010 · medium · filed:9109
`tests/infra/test_verify_semaphore_e2e.sh::_ts_ready_check` — h11, h10

The e2e suite's tree-sitter readiness gate re-implements tree-sitter-generate.sh's 'up to date' predicate. It is meant to guarantee that every nested verify.sh hits generate.sh's fast path, which was its fix for flake mode-1, per-section regeneration under load. The copy has gone stale. generate.sh's _stamp_is_current now also requires src/.generated_outputs.stamp to exist, name exactly the three outputs, and hash-match each on disk (#6992, 904a069a44, 2026-09-06). _ts_ready_check checks only that the outputs are non-empty and that the grammar hash matches. The suite's own 'healthy' fixture (_make_fake_ts_dir healthy) writes no outputs manifest, so its unit tests pin the stale predicate. The file was edited again on 2026-10-07 (a612418e0a) without the drift being noticed. Its comments cite tree-sitter-generate.sh:50-63 and :167-172, and both now land on unrelated code (the OUTPUTS_STAMP_FILE declaration and _write_stamps).

**Proposal:** Give tree-sitter-generate.sh a read-only --check mode (exit 0 iff _stamp_is_current) and have ensure_tree_sitter_ready call it rather than restate it. Build the e2e fake fixtures by running the real generate script or through ts_outputs_manifest_lib.

### R167 · fk-4b80fe8f7de1 · medium · filed:8709
`tests/infra/test_warm_lane_audit.sh::make_plan` — h12, tests

warm-lane-audit.sh reads two dark-factory-produced records with hand-written parsers: _record_scalar (sed) for .lane-state/<lane>.json, and _plan_anchor, an awk tokenizer that walks plan.json in document order. The test fixtures reproduce the producer's byte layout by hand and say which details are load-bearing. make_plan copies plan_tools.py's json.dumps(indent=2) shape, notes that `prerequisites` must precede `steps` because 'plain document order is what gives the anchor scan its … traversal', and writes pending commits as unquoted null. make_lane_state copies LaneRecord.to_json's field order, and L_CASES hard-codes LaneState's six values. No reify test reads a record the real producer wrote. The lane-state reader has a compact-form case; the plan.json reader has none. Its make_plan_raw cases cover only truncated, not-json and escaped-prose input.

**Proposal:** Check in a golden plan.json and lane-state record produced by dark-factory's real serialisers and refreshed by a DF-side test, then drive the audit over it. Alternatively, let the audit parse JSON with python3 -I when it is present and fall back to the hand parsers. Either way, add a compact and a key-reordered plan.json case.

### R168 · fk-d9aae743d526 · medium · open
`gui/sidecar/src/claudeArgs.ts::buildClaudeArgs` — inv-nothing-vacuous-and-unowned, h6, kind:cross-module

The tool-permission prompt chain cannot fire in production. buildClaudeArgs passes --permission-prompt-tool mcp__reify-permission__approve_tool together with --permission-mode bypassPermissions, and its own comment says bypassPermissions 'approves what is on [the allowed list] without consulting the prompt tool above, which only a non-bypass mode would use'. Its state has been the same since task 3210 (2026-05-09). It nonetheless keeps live code in every layer: permission-server.ts (298 lines, started on every sidecar launch in index.ts), SidecarSession's onRequest registration, pendingPermissionRequests and handlePermissionDecision, claude_bridge PermissionDecisionArgs and claude_permission_decision_impl, the main.rs claude_permission_decision command, bridge.ts 'claude-permission-request', claudeStore 'permission_request', and App.tsx's decision handler. That is a declared-but-inert surface across two languages with no owner. The same comment also states that --allowed-tools 'rejects anything off the list (strictly tighter than --dangerously-skip-permissions)'. No test checks that claim against the CLI, and landlock bounds writes only.

**Proposal:** Pick one exit. Delete the permission chain end to end (sidecar server, protocol arms, Tauri command, frontend handlers), or drop bypassPermissions so the prompt tool is consulted and the chain is wired, or allowlist it under a live owner task. Separately, verify the --allowed-tools restriction claim against the pinned CLI version with a probe, and record the result where the briefing's sandbox decision points.

### R171 · fk-82abe64ee921 · medium · open
`gui/src-tauri/src/debug_protocol.rs` — h14, comments, h13

debug_protocol.rs was born at 2,435 lines in the #6964 split, past the 2,000-line alarm. The measured partition: tool_defs plus its two macros and SAVE_PATH_DESCRIPTION (lines 16-1295) are a static registry that imports only serde_json and reify_ir::ExportFormat and is read by debug_server.rs (tools/list) and the routing scanner. Moving it to its own module closes no cycle and adds no reach-back, so it fails heuristic 13 on no symptom. The remainder (1296-2435) is 654 comment lines of 1,140 (57%). Much of that is reviewer-answering prose under the Comments stance: the 'WHERE THE CLUSTER'S TWINS LIVE' block, which defends where three functions sit relative to the file split (debug_server.rs::open_file_path_param carries a pointer back to it); 'the divergence the review caught'; 'precisely the vacuous-filter defect step-18/19 fixed'; per-function lists of which test names pin them; and repeated INV-GUI-2 and serial-assumption rationale. debug_server.rs is 36% comments in the same style.

**Proposal:** Move the registry to debug_tool_registry.rs (ungated, downward import from debug_protocol and debug_server). Move review history and placement defences into the commit messages, and keep one rationale home for INV-GUI-2/D7 in docs/debug-mcp-contract.md with one-line pointers. If #8954 is released, it deletes most of the seam half anyway.

### R172 · fk-a32b09abb199 · medium · filed:8954
`gui/src-tauri/src/debug_protocol.rs::run_on_engine` — h3, h7, h10

The same engine writes (open/load file, set parameter, update source, save, export, set FEA case) are scheduled and published by two independent mechanisms, chosen by which front door the request came through.

- **Tauri command path**: commands.rs builds EvalRequest values (8 sites, plus main.rs 1 and mcp_context.rs 1), which the EvalQueue orders, coalesces by EditIdentity and publishes as generation-stamped deltas. eval_queue.rs's module doc calls the queue "the ENGINE lane's single front door: every engine-touching request is submitted here".
- **Debug server path**: debug_server.rs runs 13 engine closures through its own run_on_engine, a spawn_on_large_stack plus with_engine_lock. These are 6 writes (open_source_into_engine_and_refresh_baseline, set_fea_case_on_engine, and write_on_engine_and_refresh_baseline for set_parameter, update_source, save_file, export) and 7 reads. None of them is submitted to the queue. The debug server holds `evals: Arc<EvalQueue>` but reads it only for health and wait_for_idle. It advances its own diff baseline via compute_delta and pushes state with query_frontend.

Interleaving with queued command-path edits is therefore excluded only by the 'serial-debug-ops assumption', which debug_server.rs restates 14 times, and not by the queue's ordering. The CLI MCP surface inside the GUI (mcp_tool_call_evaluation) does go through the queue, so the GUI has three front doors with two scheduling rules. The per-handler symptoms are already filed (handle_set_fea_case h10 for baseline ordering, debug_write_tool_routing_tests h10 for INV-GUI-2). This finding is the axis behind them.

**Proposal:** Route debug-server writes through EvalRequest::edit / evaluation, as mcp_tool_call_evaluation already does, so the queue is the single scheduling and publication mechanism. The debug server then awaits the ticket's published state instead of keeping its own baseline.

### R173 · fk-e2b409ec7580 · medium · filed:8955
`gui/src-tauri/src/debug_server.rs::dispatch_tool` — h11, h12

A debug tool's identity is a bare string repeated across lists in two languages:
- the ToolDef registry (69 names);
- either a Rust dispatch_tool match arm (21) or, through the string fall-through `_ => query_frontend(name, …)`, a bridge.ts handler (48);
- test/visual/assertions.ts KNOWN_DEBUG_TOOL_NAMES;
- debugParity.test.ts PURE_ENGINE_SIDE;
- gui/sidecar/src/system-prompt.ts (17 names; no parity check at all, though all match today).

fixture_relpath also has a TS twin ('Add new fixtures to BOTH sides'). Agreement between the lists is enforced by regex-parsing debug_server.rs as text: debugParity.test.ts:72 matches `"name" =>` arms, and debug_write_tool_routing_tests.rs (1,194 lines plus a 567-line fixture corpus) is a hand-written Rust lexer. The registry comment lists four places to edit per new tool. Its in-code pointer to the registry '(:1019-1024)' is stale; the reify_* defs now sit at 1210-1300.

**Proposal:** Make the tool set a typed table (enum or static slice) carrying name, schema and route (Engine(handler) | Frontend). Generate tools/list and dispatch from it, and export it as JSON for the TS harness, debugParity and the sidecar prompt to import. That removes the textual scanners.

### R174 · fk-c4da71a0014e · medium · filed:8954
`gui/src-tauri/src/debug_server.rs::handle_set_fea_case` — h10, h7

The debug publication path advances the shared baseline (compute_delta called for its side effect, its StateDelta discarded) before a synchronous query_frontend full push. Because of that ordering, a refused push leaves the baseline ahead of the frontend (bug #7). push_gui_state/frontend_ok was extracted so that 'every write tool inspects its push reply' holds structurally, but only the four reify_* tools use it. handle_set_fea_case advances the baseline through set_fea_case_on_engine_and_refresh_baseline, then calls `query_frontend("apply_gui_state", fp).await?`, discards the reply, and returns `{"ok": true}`. So an in-band `{error}` refusal is reported as success while last_state is already at S1. frontend_ok's doc lists set_fea_case as 'deliberately NOT routed', but the only reason it gives (the reply is returned verbatim) covers only open_file and load_fixture. The whole channel's correctness is restated 14 times as a serial-debug-ops assumption; #7854 (pending, low) would remove it.

**Proposal:** Immediate: route handle_set_fea_case's push through push_gui_state. Structural: land #7854 so debug writes are EvalQueue jobs published by SnapshotPublisher, which retires compute_delta-for-side-effect and the serial assumption.

### R175 · fk-e19d146abd5d · medium · open
`gui/src-tauri/src/debug_server_slot.rs::DebugServerSlot` — inv-nothing-vacuous-and-unowned, kind:invariant, h7, h10, kind:cross-module

Task 9730 (2026-11-05, after the last review) made the debug server something an end user can start at runtime: the Start view's Debug mode calls set_mode -> DebugServerSlot::ensure_live. A sidecar spawned after that gets REIFY_DEBUG_MCP_URL, an mcp__reify-debug__* grant under --permission-mode bypassPermissions, and a system prompt that tells the model to use reify_set_parameter, reify_update_source and reify_save_file. So a shipped mode now has a human editor (through the EvalQueue) and an AI writer (through debug_protocol::run_on_engine) mutating the engine together. The debug writer then calls diff::compute_delta on the same last_state Arc that SnapshotPublisher::publish advances. That write carries no generation, so it bypasses publish's 'deltas never go backwards' fence: a queued evaluation's state S2 can be published and then overwritten in the baseline (and on the frontend, via apply_gui_state) by the earlier debug state S1, leaving the GUI showing S1 while the engine holds S2. Every safety statement on this path rests on the 'serial-debug-ops assumption', and open_path_into_engine's justification names 'the current sole caller (the serial e2e visual-regression harness…)'. Both premises are now false in production. The fix owner, #8954, is pending but held behind holder #10937 (Leo's 2026-12-02 ruling on the GUI structure programs), so nothing scheduled closes the window that Debug mode opened.

**Proposal:** Until #8954 is released, either keep the reify_* write tools out of the sidecar's grant in a user-selected Debug mode (they still serve the serial e2e harness under REIFY_DEBUG=1), or serialize debug writes behind EvalQueue::submit(EvalRequest::engine_call) without the full ρ redesign. Record on #10937/#8954 that Debug mode falsified the serial premise, so the hold decision is made with that fact.

### R176 · fk-4ecb76174487 · medium · filed:8947
`gui/src-tauri/src/engine.rs::EngineSession` — h3, h11, h10

Engine-to-GUI side channels are eight separate mechanisms: AutoResolve, WarmPool, FeaCase, FeaDiagnostics, FeaConvergence, ModeShapeFrame, SolveCancellation, SolverProgress. Each is a separate trait, an `Option<Arc<dyn …>>` field, a setter and an emit helper in engine.rs, a Tauri impl in main.rs (138-236), an install line (main.rs 982-989), and a Recording* test double. Two of them duplicate a GuiState field. fea_diagnostics and fea_convergence are declared `full_reload_only("fea-…-changed emitter")`, yet both are rebuilt into every GuiState and also pushed by emitter. The same shape (a Vec snapshot) is `diffed whole` for display_panes. Routing every engine-mutating entry point through post_engine_call_telemetry is enforced only by each entry point's own behavioural test. The doc says a new entry point that skips the call 'is silently lost — nothing fails CI'.

**Proposal:** Collapse the event axis to one `SessionEvents` sink with a method or enum variant per event, installed once. Move fea_diagnostics and fea_convergence to `diffed whole` and delete their emitters. Make engine mutation return a value that can only be produced via post_engine_call_telemetry, so a skipped call becomes a type error.

### R178 · fk-7e1dc97db99f · medium · open
`gui/src-tauri/src/engine.rs::EngineSession` — tests, h9, h10

Under the Tests stance, EngineSession exposes 29 pub(crate) *_for_test hooks (engine.rs). Some read private caches: core_state_for_test, parsed_cache_for_test, line_offsets_cache_for_test, consumed_idents_cache_for_test, geometry_derived_cache_for_test, compile_failure_for_test. Some overwrite them: override_parsed_cache_for_test, override_line_offsets_cache_for_test, override_consumed_idents_cache_for_test. Some break invariants: break_module_name_for_test, break_source_map_for_test, mark_value_cell_failed_for_test, set_panic_on_eval_for_test. Others inject results (inject_check_for_test, inject_compiled_for_test, inject_diagnostic_for_test) or re-run private steps (check_and_emit_for_test, emit_fea_*_for_test, drain_and_emit_warm_pool_events_for_test). Eight test files call them about 230 times; the most used are compile_failure_for_test (38), core_state_for_test (30) and resolve_source_for_test (21). The tests therefore pin EngineSession's private cache layout and emission order rather than its public seam (load_file/update_source/build_gui_state/emitters), and any restructuring of that state, such as the carried h14 split of engine.rs, must rewrite them first.

**Proposal:** Drive emitter behaviour through injected emitter fakes and public reload entry points. Move the cache and invariant-breaking probes behind one narrow, documented test-support seam (e.g. a SessionProbe trait implemented in the test module) or delete them where a public observation exists. Do this in the same diffs that partition engine.rs.

### R179 · fk-b28eb5276628 · medium · filed:8943
`gui/src-tauri/src/engine.rs::set_active_fea_case` — h11, h10

GuiState is built by four hand-written struct literals: set_active_fea_case, build_gui_state's cold-start return, build_gui_state's main return, and build_preview_gui_state. They are kept consistent only by comments ('via shared helpers so both paths cannot diverge'). They have diverged. build_gui_state fills display_panes and display_appearance from collect_display_routing, and gives each mesh a resolved material appearance. set_active_fea_case returns `display_panes: Vec::new(), display_appearance: Vec::new()`, and rebuilds meshes from tess_mesh_cache, which build_gui_state fills with `appearance: None`. display_panes and display_appearance are `diffed whole` and meshes are `diffed keyed` (types.rs gui_state! schema). So in a design with both DisplayOutput panes and FEA cases, a case switch publishes a delta that empties the frontend's displayPanes (engineStore.ts setState('displayPanes')) and strips material appearance from the meshes. No test pins panes or appearance across a case switch. This rebuild path has been amended at least twice already: the #5338 mass-prop re-surface ('pre-existing since task 5194') and f01ed3c474.

**Proposal:** Make build_gui_state's post-tessellation tail a single builder that takes the bare mesh set and the delta, so set_active_fea_case reuses it rather than re-listing fields. Keep display routing and appearance in the cache next to the bare meshes. Add a case-switch test asserting the pane and appearance join survives.

### R180 · fk-995c30a8a446 · medium · filed:8944
`gui/src-tauri/src/engine.rs::surface_geometry_derived_cells` — h12, h8

After building the wire DTOs, engine logic reads them back as input through their string fields:
- surface_geometry_derived_cells skips cells where `cell.determinacy == "determined"`, rebuilds `ValueCellId::new(&cell.entity_path, &cell.name)` from DTO strings, and overwrites value, unit, determinacy, freshness ('final') and si_value in place;
- recheck_indeterminate_constraints formats every constraint id with write!() to match `c.node_id` strings and compares `c.status` against satisfaction_token;
- build_values gates last_substantive_value on `freshness == "pending"`.

The code's own comment admits the hazard: 'a bare literal out of step with it would disable this entire re-check with no compile error'. The typed DeterminacyState, Freshness and Satisfaction values exist one step earlier and are discarded at format_determinacy / format_freshness / satisfaction_token.

**Proposal:** Run the geometry-derived overlay and the re-check over a typed intermediate (cell id, Value, DeterminacyState, Freshness, Satisfaction) and project to ValueData/ConstraintData strings once, at the end of build_gui_state.

### R181 · fk-bf57b4017285 · medium · filed:9279
`gui/src-tauri/src/main.rs::claude_send_message` — h7, h5, kind:critical-path

Key scenario 'The Claude chat panel drives the sidecar … under landlock' breaks on heuristic 7 (temporal coupling): which directory the sidecar may write is decided by whichever design was open when the FIRST chat message was sent. Path: claude_send_message recomputes the landlock workspace on every message with claude_bridge::resolve_workspace_dir. Its inputs are context.current_file, then AppState.initial_file, then cwd. The result is captured only in the spawn closure passed to ensure_sidecar_ready. ensure_sidecar_ready's Phase-1 fast path returns Ok(()) as soon as the slot holds a Ready handle, without comparing workspaces, so the closure never runs again. REIFY_WORKSPACE (sidecar index.ts: 'parent dir of the active editor file at sidecar-spawn time') therefore stays fixed for the sidecar's lifetime. After the user opens a design in another directory, through open_file_engine (which never updates AppState.initial_file; only the argv load sets it), the claude CLI keeps --writable on the OLD directory, and its edits to the newly open design are refused by landlock. The per-message resolve_workspace_dir result is a transient value whose effect is pinned to the first call (heuristic 5). No test covers a workspace change after spawn: claude_bridge_tests' workspace_resolution tests the pure resolver only.

**Proposal:** Key the sidecar on its workspace: respawn the sidecar, or send it a workspace-change message, when the resolved workspace differs from the one it was spawned with. Or state in the briefing and the sidecar contract that the workspace is pinned per session, and give the UI a signal for it.

### R182 · fk-58f6f0d58857 · medium · filed:8951
`gui/src-tauri/src/tests/debug_write_tool_routing_tests.rs` — h10, h12, tests

INV-GUI-2 requires every reify_* write tool to reach the baseline through one of the two *_and_refresh_baseline seams and never emit beside it. Nothing in the types enforces this. Any handler has DebugServerState in hand, and with it the engine Arc and last_state, so it can bypass the seam. The invariant is held by a test that lexes debug_server.rs as text: it enumerates `"reify_*" =>` arms, follows calls one hop, and greps for PRIVATE_EMIT_IDENTIFIERS. Its module doc lists its own residuals: emits more than one hop away are invisible, emission shapes not named by the token list are invisible, and an arm both enumerations miss is silent. It needs a spliced positive control because the emit half 'went vacuous once already'.

**Proposal:** Give write-tool handlers a narrower capability, e.g. a `WriteSeam` value constructed only by write_on_engine_and_refresh_baseline that is the only route to &mut EngineSession and the bridge push. Bypassing then becomes unrepresentable and the scanner can be retired.

### R184 · fk-a959595ce562 · medium · filed:12415
`gui/src/App.tsx::loadPathIntoStores` — kind:defect, kind:critical-path, h7, h10

Abandoning a Start-view open restores only the frontend. If Cancel (StartView start-document-cancel -> launcherActions.abandonDocumentAttempt) lands while bridgeOpenFileEngine is in flight, main.rs::open_file_engine still completes on the EvalQueue: it moves the backend engine session to the abandoned file and calls watch_file on it. loadPathIntoStores then hits signal.throwIfAborted() and writes no store, so the GUI shows the Start view with no document while the backend holds, evaluates and watches the abandoned one. engineStore.subscribeToEvents applies mesh, value and eval-status events with no document check, and the debug-MCP reify_* tools read the backend session, so both observe a document the user cancelled. reportUnrestoredViews already notes that open_file_engine moves the backend session and 'the frontend must follow it'. The abandon path neither follows it nor reverts it. App.startView.test.tsx's abandon tests assert only frontend state (openPaths, activeFile).

**Proposal:** Either make the backend open cancellable (a cancel or close command that the abandon sends, which drops the session and its watcher) or, once open_file_engine has resolved, treat the attempt as past its point of no return: hide Cancel and adopt the document. Add a test asserting backend and frontend agree after an abandon during the engine stage. This is a choice between two designs.

### R186 · fk-e0f49abf4b34 · medium · filed:9080
`gui/src/debug/bridge.ts::buildHandlers` — h10, h11, h4, h9, comments

buildHandlers is a single 1532-line closure returning 58 debug-MCP command handlers, each validating its own params by hand. The file documents 'THE BOUNDARY RULE' in a ~60-line comment that censuses twelve independent copies of the same typeof-string guard (one spelled differently, kept 'as it stood'), backed by TYPE_GUARDED_RESOLVER_TOOLS and a per-copy test row, because 'the guards are INDEPENDENT COPIES, not one shared helper'. Handlers outside that family still read params through `as string` casts the comment itself says a JSON payload can falsify (type_in_editor content, keyboard key, select_entity, toggle_select, open_file path and content). Meanwhile every tool's parameter schema (types, required) is already declared once in Rust as ToolDef.input_schema in gui/src-tauri/src/debug_server.rs, and the Rust registry and the TS handler table are kept in step only by debugParity.test.ts regex-parsing debug_server.rs's source.

**Proposal:** Validate params once at dispatch against a single declared schema per tool: either have the Rust side forward each tool's input_schema and run one validator in initDebugBridge before calling the handler, or declare the schema beside each TS handler and generate/compare the Rust ToolDef from it. Then split buildHandlers into family modules (dom/inspection, pointer, camera, layout/window, lsp probes, fixtures/injection, wait) each exporting `(ctx) => Record<string, CommandHandler>` over a shared resolve module, and retire the copy census comment.

### R188 · fk-7fd7ec12b9f8 · medium · filed:12424
`gui/src/editor/lspDocumentSession.ts::LspDocumentSession` — h10, kind:cross-module, h9, h11

The rule that a position request runs only after the server has the on-screen text (syncForRequest) is enforced only for Editor keymap commands, through Editor's onceServerIsCurrent. Two other producers call the stateless LspClient directly. (1) debug/bridge.ts::buildHandlers' hover_at, completion_at and definition_at share one createLspClient() and never sync, although the same debug surface offers type_in_editor, whose edits reach the server only after the 300 ms debounce. An agent that types and then probes reads stale answers. (2) App.tsx::fetchPaletteSymbols calls createLspClient().documentSymbol() with no sync, so the symbol palette opened right after typing lists the previous text's symbols. The rule has one home, but some request paths do not go through it.

**Proposal:** Expose position requests through the session, e.g. a session.request(fn) that awaits syncForRequest(), or hand App and the debug context the Editor's session instead of a bare LspClient. Then make the debug probes and the palette use it. A debug-bridge test (type_in_editor then hover_at within the debounce window) would pin it.

### R189 · fk-966679221c7a · medium · filed:12424
`gui/src/editor/reify.grammar` — comments, h14, inv-doc-1, kind:deep-read

reify.grammar, the Lezer mirror of the tree-sitter grammar, is 2219 lines, past the 2,000-line alarm, and 1406 of them (63%) are // comment lines. Much of that prose answers a reviewer: 'MEASURED with `reify eval`' blocks, defences of over-permissiveness, audit cross-references. It also carries hard line cites that have already drifted. The comment above the match-pattern rule cites 'ts_parser.rs:3482, `lower_match_arm`' and 'ts_parser.rs:3618, `lower_match_arm_decl_arm`', but crates/reify-syntax/src/ts_parser.rs defines them at lines 4314 and 4456. Other cites (entity.rs:2506-2521, grammar.js:1626, scanner.c:101, bare ':537', ':1006', ':1147') are unchecked. The PLINECITE ratchet cannot see any of them: its grammar covers nine extensions (.rs .ri .sh .py .ts .tsx .toml .yaml .yml) and .grammar is not one, so crates/reify-audit/plinecite-baseline.txt has zero rows for the file.

**Proposal:** Move the parity rationale (why each rule mirrors or departs from grammar.js) into a tracked doc beside the corpus ledger, or into the reifyGrammarCorpus expectations, and leave one-line pointers. Replace line cites with symbol cites (ts_parser.rs::lower_match_arm). Either add .grammar to PLINECITE's target extensions or record the file as convention-only in the INV-DOC-1 census row.

### R190 · fk-a03c96e5733d · medium · filed:9068
`gui/src/stores/autoViewGenerator.ts::isLetGeometryType` — h12, h11, comments

Default visibility decides whether a let-binding is geometry by matching the regex \b(Solid|Surface|Curve|Geometry)\b against EntityTreeNode.type_name, the Display output of a Rust Type, and the manufacturing view does the same with \bMaterial\b. The function's own docblock records that the rule was dead against every real tree until #5195 added the 'Geometry' token, because the backend Displays both spellings as 'Geometry'. The same node already carries structured backend facts (trait_geometry, default_visible) for the other rules. The purpose-view path (generatePurposeViews, manufacturingReadyVisibilityFor, MATERIAL_TYPE_NAME_RE) is unreachable in production: its only production caller passes an empty purpose list.

**Proposal:** Emit a structured field on EntityTreeNode (e.g. is_geometry_value / a value-kind enum) from the backend and branch on it; delete the purpose-view path or wire activePurposes from the design.

### R192 · fk-3ac9bc99b963 · medium · filed:9147
`gui/src/stores/unitLadder.ts` — comments, h11, h12

unitLadder.ts re-implements the .ri quantity-literal grammar on the frontend (QUANTITY_NUMBER and buildQuantityRe, described as mirroring tree-sitter's token.immediate) alongside a hand-written floor of unit labels and dimensions that, per its own doc, 'must be re-derived by hand' when the floor changes; the backend's parse_value_string is a third grammar (it accepts '5 mm', the frontend refuses it). The file is 84% comments, much of it reviewer-answering history and rejected alternatives, and acceptsBareNumber's docblock states the same 'asymmetry that remains' argument twice under two headings.

**Proposal:** Ask the backend instead of mirroring it: a validate_parameter_literal(cell_id, text) IPC, or ship the accepted alphabet and dimension coverage inside get_unit_ladders, so the frontend holds no grammar or floor of its own; move the surviving rationale into a docs/ note with a one-line pointer.

### R194 · fk-7262d24da57d · medium · filed:9072
`gui/src/types.ts` — h12, h11, comments

types.ts hand-mirrors the Rust wire types in gui/src-tauri/src/types.rs with no code generation (no ts-rs/specta/typeshare in gui/src-tauri/Cargo.toml), tying the two together with prose ('Mirrors ... in types.rs') and per-field regex-over-Rust-source tests (constraintVerdictTokens.ts over engine.rs, toolDefNames.ts over debug_server.rs). Enum-valued fields cross the boundary as strings: ValueData.determinacy/kind/freshness, ConstraintData.status, DiagnosticInfo.severity, TensegrityWire/SurfaceData.kind, and EvaluationStatus.phase, which Rust stores as String after stringifying an EvalActivity enum of exactly {Evaluating, Idle}. The TS union adds 'resolving', which no producer emits, and the phase's consumers disagree on what 'active' means: engineStore.setEvalStatus treats evaluating|resolving as active, debug wait_for_idle treats only 'evaluating' as active and returns an engine_phase error for any other non-idle phase (its comment names an 'error' phase that does not exist), and StatusBar styles data-phase=resolving.

**Proposal:** Generate the wire interfaces from types.rs (ts-rs or specta), with the closed-set fields as Rust enums serialized to string-literal unions; give phase one exported isActivePhase helper used by engineStore and wait_for_idle; retire the regex-over-Rust parity helpers as fields move under generation.

### R196 · fk-7e66ee99962f · medium · filed:12424
`gui/src/viewport/meshManager.ts::createMeshManager` — h10, h5, h8, kind:deep-read

createMeshManager keeps one entity's render state spread across 11 parallel Map<string, …> keyed by entity path (meshAppearance, displayAppearanceOverrides, meshScalarChannels, meshVectorChannels, meshOriginalVertices, meshDisplacedPositions, meshGeometrySources, meshMap, visibilityMap, ghostMeshMap, undeformedMeshMap), plus the edges overlay's own line map. Teardown is a hand-kept list: removeMesh deletes from eight maps and calls removeUndeformedOverlay, edgesOverlay.remove and removeGhostClone. Each new per-entity facet must be added to that list by hand. The edges-in-black work since the last review (#9731) did exactly that twice, adding the meshGeometrySources side table and the edgesOverlay.remove call. Nothing checks the maps agree on which entities exist.

**Proposal:** Hold one per-entity record (mesh, appearance, channels, original/displaced positions, geometry source, visibility, ghost, undeformed overlay, edges line) in a single Map<string, EntityRender>, with one dispose(record) that frees each facet. New facets then get teardown by construction. Behaviour-preserving; the existing meshManager tests are the guard.

### R197 · fk-baa063db2052 · medium · filed:9087
`crates/reify-eval/src/trajectory_ops.rs::worst_case_residual_fraction` — h1, comments, h6

worst_case_residual_fraction is pub and #[allow(dead_code)], and has zero production callers. Its G-allow comment and doc claim it is a 'permanent internal helper of the wired trajectory evaluation pipeline (simulate_trajectory_value / solve_tots, both wired via trampoline.rs → trajectory_ops.rs:371/429)'. Neither trampoline in this file calls it, reify-eval has no trampoline.rs, and nothing under crates/reify-stdlib/src/trajectory/ outside impulse_shaper.rs calls residual_vibration, so TOTS does not score shapers through it. The module docstring repeats the claim ('Both reuse [`worst_case_residual_fraction`]'). reify-audit's new_orphans_2026_06_02_g_allow.rs then pins the orphan as allowed, 'owned by' #3869 and #3870, both done. The file layout also puts the #[cfg(test)] module between this helper and a second `use` block that opens the real trampoline code, so the file reads as two files spliced together.

**Proposal:** Either wire it, so TOTS or simulate_trajectory actually reports worst-case band residual, or delete it with its tests and the audit pin. Either way, rewrite the module docstring to describe the two trampolines this file actually holds, and move the test module to the end of the file.

### R198 · fk-4543a3a88865 · medium · filed:8852
`crates/reify-stdlib/src/joints.rs::JOINT_KINDS` — h12, h3, h11, h10

A joint's kind is a string inside a Value::Map, and every consumer re-parses it with its own match. Per-kind behaviour (constructor, transform, analytic Jacobian, motion subspace, DOF count, storage width, value wrapping, bound-value parsing, midpoint, driving-ness, force naming, compiler result type) is spread across string-match tables in 8 files and 2 crates. Two typed forms exist, loop_closure_value::JointKind and JointValue, but they are built from the string at each use site (JointKind::from_str has 6 production call sites) instead of once at construction. Agreement between the tables is enforced by test loops over the string constant JOINT_KINDS, not by exhaustiveness. Some sites have no guard at all: snapshot::wrap_jointvalue_for_joint and sweep::driving_joint_kind end in a `_ => None` catch-all, and joint_jacobian_value ends in `_ => Value::Undef`. JOINT_KINDS' own doc says the per-kind arms in transform_at and joint_jacobian_value 'must be kept in sync with this constant' by hand.

**Proposal:** Parse once: a typed `Joint` enum (one variant per kind, carrying unit axes and ranges) built by the constructors and recovered from the Map by one `Joint::from_value`. Per-kind behaviour goes in exhaustive methods in one module (transform, jacobian_columns, motion_subspace, dof, flat_len, wrap/unwrap JointValue, midpoint, is_driving). The Map stays the serialised Value form, and every site above calls the typed methods.

### R199 · fk-22068b67e813 · medium · filed:9131
`crates/reify-stdlib/src/loop_closure.rs` — comments, h1, h14

Production prose in loop_closure.rs and mechanism.rs is about half the lines, and much of it narrates history or answers reviewers rather than stating contracts, which is the drift class this repo keeps paying for. In loop_closure.rs the module docstring contradicts the function docs. It says FD chain Jacobians are correct only for 'prismatic, revolute, coupling, fixed', with planar/spherical/cylindrical 'deferred to ... #2670', while chain_jacobian_fd's doc says it covers 'all seven JOINT_KINDS post KCC-γ widening', and #2670 is done. It calls the snapshot evaluator 'future task 2585' and points five times at a nonexistent reify_constraints::loop_closure. Function docs narrate signature changes ('widened from (joint, f64) ...', 'Task 7186 changed where ... Before 7186 it was appended ...'). LoopClosureSolverInputs carries a defence of tuple-over-struct. In mechanism.rs, append_body's comments include a rejected-alternatives argument with a measurement ('measured at 1.3 m on the 5-arg form') and four pointers into an untracked plan.json. The fix history shows the cost: the task 7186 burst on these two files needed repeated comment-correction commits.

**Proposal:** Rewrite both module docstrings as current contracts: supported kinds, twist convention, and a pointer to docs/prds/v0_2/kinematic-constraints.md for rationale. Move the residual-conjugation and rigid-tie arguments into that PRD or docs/, with a one-line pointer from append_body. Drop KCC-γ and 7186 narration and the tuple-vs-struct defence, since they belong in commit messages.

### R200 · fk-02810f753a67 · medium · filed:8841
`crates/reify-stdlib/src/loop_closure.rs::extract_loop_closure_chains` — h10, h8, h1

extract_loop_closure_chains returns LoopClosureSolverInputs, a positional 5-tuple (chain_a, vals_a, chain_b, vals_b_initial, free_b). Two field pairs are parallel vectors whose equal-length invariant is not carried by the type. It is re-checked ad hoc in chain_transform, chain_jacobian_fd and loop_residual_jacobian_by_joint, and each collapses a violation to a bare None. The whole public surface of the module is Option-returning, with no reason carried. The production code has 34 `return None`, 36 `?` propagations and 7 `_ => None` arms across 8 pub/pub(crate) functions, so snapshot maps any of them to Value::Undef with no named cause. Its own comment calls this a way to 'surface the structural bug'. Meanwhile loop_closure_solver re-validates the same inputs and does produce reason strings.

**Proposal:** Replace the tuple with a named struct whose chains are Vec<(Value, JointValue)>, or an owning type built once with its invariant checked at construction. Return Result with a small error enum naming the failed field or joint. Have snapshot surface that error as a diagnostic rather than a bare Undef.

### R201 · fk-90837877eee7 · medium · filed:8837
`crates/reify-stdlib/src/loop_closure.rs::strip_world_sentinel` — h11, h1

loop_closure.rs carries a private strip_world_sentinel identical in behaviour to loop_closure_solver::strip_world_sentinel, which is pub(crate) in the same crate. Both are len < 2 rejection plus an inline kind == "world" test. Its doc justifies the copy with a false claim: 'Mirrors reify_constraints::loop_closure::strip_world_sentinel (which is private to that module); duplicated here so the stdlib helper is self-contained without crossing the constraints crate boundary'. reify-constraints has no loop_closure module; it only re-exports reify_stdlib::loop_closure_solver. Both copies inline the world predicate instead of calling the existing pub(crate) mechanism::is_world, as snapshot.rs and dynamics/eval.rs do. mechanism_loop_closure_chains, snapshot's closing-body classification and extract_loop_closure_chains all depend on the two copies agreeing; the solver's doc says sharing this precondition 'is what keeps the two agreeing'.

**Proposal:** Delete loop_closure.rs's copy and call crate::loop_closure_solver::strip_world_sentinel, or move one copy next to mechanism::is_world and have both call it. Make the predicate itself mechanism::is_world. Correct the docstring's crate path.

### R202 · fk-67ca81ff9067 · medium · filed:9131
`crates/reify-stdlib/src/loop_closure_solver.rs::SINGLE_LOOP_RESIDUAL_COUNT` — comments, h1

Prose about multi-DOF support was written before KCC-γ, repeated across four files, and now contradicts the code in at least 11 places. Most of it cites deferral task #2670, which is status done. False today: JOINT_KINDS doc ('explicit None arms in loop_closure::value_for_joint and joint_range_midpoint … cannot represent multi-DOF'); eval_joints joint_jacobian comment ('planar → zero column placeholder … value_for_joint returns None for planar'); joint_jacobian_value cylindrical arm ('contrasts with the planar/spherical zero-twist Map placeholder'); SINGLE_LOOP_RESIDUAL_COUNT doc ('chain_jacobian_fd already rejects chains containing multi-DOF joints'); solve_loop_closure_with_diagnostics '1-DOF chain assumption'; LoopClosureReport ('Future task 10 will be the first consumer'); snapshot wrap_midpoint_for_joint ('joint_range_midpoint returns None for planar'); snapshot value_for inline ('Multi-DOF wrapping is deferred to step-10's wrap_jointvalue_for_joint', which is never called there); the snapshot_with_unbound_planar_returns_undef doc; snapshot's warm-start comment (finding 1); loop_closure.rs strip_world_sentinel's pointer to reify_constraints. In the same files, production prose is 41.6% (joints), 51.5% (loop_closure_solver) and 48.7% (snapshot) of lines.

**Proposal:** Move the per-kind capability matrix to one place (the PRD or the typed Joint module from finding 2) and point to it from the code. Delete the step-numbered narration and the #2670 deferrals.

### R203 · fk-9b8484939308 · medium · filed:8837
`crates/reify-stdlib/src/loop_closure_solver.rs::mechanism_loop_closure_chains` — h11, h10, comments

Loop-closure records are parsed in three places that do not share the precondition the docs say they share. mechanism_loop_closure_chains (used only by reify-constraints, via a re-export) classifies WellFormed vs Cycle. Its doc says Cycle chains must NOT be fed to solve_loop_closure. snapshot's solve path uses loop_closure::extract_loop_closure_chains instead, which does not classify, and feeds every record to the solver (snapshot's own doc calls the split 'advisory here'). strip_world_sentinel exists twice: loop_closure_solver.rs (pub(crate), used by mechanism_loop_closure_chains and snapshot::parent_conflict_closing_body_ids) and loop_closure.rs (private, used by extract_loop_closure_chains). The loop_closure.rs copy's doc says it 'mirrors reify_constraints::loop_closure::strip_world_sentinel', a module that no longer exists (reify-constraints/src has no loop_closure file). parent_conflict_closing_body_ids says 'sharing the PRECONDITION … is what makes the two call sites agree', but the solver path it must agree with uses the other copy.

**Proposal:** Keep one record parser, returning a typed record (chains, closing_joint, body_id, classification). Both extract_loop_closure_chains and parent_conflict_closing_body_ids derive from it. Delete the loop_closure.rs strip_world_sentinel copy, and have snapshot skip or diagnose Cycle records explicitly.

### R204 · fk-241b66aa0262 · medium · filed:8842
`crates/reify-stdlib/src/loop_closure_solver.rs::solve_loop_closure_with_diagnostics` — h11, h12, h9, h7

The diagnostics wrapper's policy is overridden by its only production caller, and its typed output is thrown away and rebuilt from strings. snapshot calls solve_loop_closure_with_diagnostics, scans report.diagnostics for DiagnosticCode::KinematicOverconstrained, and when found re-runs plain solve_loop_closure. Its comment calls the wrapper's '<6 free DOF' short-circuit 'a false positive for sub-6 effective-DOF loops'. KinematicUnderconstrained is discarded. Singularity is turned into an `is_singular: Bool(true)` key on the Snapshot Map. reify-eval's engine_eval::value_contains_singular_snapshot finds that key with a recursive string-key tree walk and mints a second KinematicSingularity diagnostic with its own message text. The solver also returns a flat Vec<f64>. To unflatten it, snapshot re-derives each free joint's JointKind from chain_b's kind strings, a third copy of the solver's private free_joint_shapes, and the third site that checks expected_width.

**Proposal:** Move the residual-subspace DOF policy into the solver, where snapshot needs no override. Have the solve return typed per-free-joint JointValues plus diagnostics. Carry diagnostics out of snapshot through the existing per-builtin `diagnose` hook (snapshot::diagnose already exists for center_of_mass) instead of a magic key and an engine-side scan.

### R205 · fk-e348f06cce2e · medium · filed:9286
`crates/reify-stdlib/src/orientation.rs::eval_orientation` — h12, h11, h3, h4

The Euler-convention axis of variation has no typed home in Rust (heuristic 12, structured data; heuristic 11, SPOT; heuristic 3). The .ri declares enum EulerConvention with 12 variants (geometry_traits.ri:162). eval_orientation reads the variant back as a string in two independent 12-arm tables. orient_euler maps the string to an axis triple (orientation.rs:82-95). orient_to_euler re-implements all 12 conventions as hand-written matrix-element formulas, each with its own gimbal-lock branch (:327-460). Both end in `_ => Undef`. A third copy is the test list ALL_CONVENTIONS (:848). Nothing derives the decomposer from the constructor's axis triple, so the two can disagree silently. The history shows that drift: 11fb37b8eb fixed four proper-Euler decomposer arms at their singularities, and #6082 found the enum under-declaring eval by six variants. eval_orientation is one 627-line match over 13 builtins (heuristic 4), with the 180-line decomposer inline.

**Proposal:** Parse the variant once into a Rust EulerConvention enum with an exhaustive axes() method. Have both the constructor and the decomposer dispatch on it, and derive the decomposition generically from the axis triple (Tait-Bryan vs proper). Lift each builtin arm into its own function.

### R206 · fk-98c303588da9 · medium · open
`crates/reify-stdlib/src/snapshot.rs` — h14, tests, h13

Measured raw lines, as production before the first #[cfg(test)] plus the inline test module: snapshot.rs 5697 (1667 + ~4030), orientation.rs 3627 (924 + ~2700), loop_closure_solver.rs 3278 (1412 + ~1866), loop_closure.rs 2795 (1020 + ~1775), mechanism.rs 2428 (733 + ~1695). dynamics/eval.rs, in the adjacent analysis area, has the same shape: 5083 (1685 + ~3400). Each file passes the 2000-line alarm only because of its inline test module, so an agent editing any of these core kinematics modules loads two to four times the production code. The repo already has the sanctioned shape in this slice: b4ecfed8a77 moved joints.rs to joints/{mod,tests}.rs, and #8848 moved the marshalling tests to trajectory/marshal/tests.rs. A `#[cfg(test)] mod tests;` child file keeps `super::` access downward, so the move closes no cycle and adds no reach-back (no h13 symptom). Separately, snapshot.rs's 1667 production lines exceed the ~1500 soft ceiling by themselves and need their own partition measurement.

**Proposal:** Move each inline test module into <module>/tests.rs as #8836 pre-1 did, mechanically. Then measure snapshot.rs's production half for a named partition, for example the FK walk vs the binding/value resolution that carried fk-f584626a8627 already wants merged with loop_closure's.

### R207 · fk-5d64b909dfdf · medium · filed:9281
`crates/reify-stdlib/src/trajectory/gcode_import.rs::eval_gcode_import` — inv-sf-1, h10, kind:critical-path

Key scenario 'gcode_import(file, dialect) ... a Klipper INPUT_SHAPER directive is a warning, not a parse error' breaks at the eval boundary (INV-SF-1 undef-has-provenance; heuristic 10, informatively enforced). lower_gcode collects typed outcomes: a ParseError carrying its line, plus GcodeImportWarning::{ShaperConflict, ArcFlattened, DialectUnsupported}. eval_gcode_import, the only production caller, discards all of them. A parse error becomes a bare Value::Undef with no diagnostic or UndefCause (gcode_import.rs:404-406). An unrecognised dialect becomes an empty List, which looks the same as an empty program. Every warning is dropped (the doc at :377 says 'undeliverable here'). The trajectory family has no diagnose hook; snapshot, orientation, flexure, fea, geometry, stackup, dfm and tolerancing each register one (reify-stdlib lib.rs). So none of the PRD's three codes, E_GcodeParseError, W_GcodeDialectUnsupported and W_GcodeDialectShaperConflict, exists in reify-core or reaches a user: git grep finds no reference outside gcode_import.rs and reify-gcode. The module-wide #![allow(dead_code)] at :39 suppresses the never-read-warning lint that would otherwise flag this. S8's typed-outcome PRD keeps the trajectory family `legacy` (builtin-registry-migration-and-interception-classifier.md D4), and S6 χ covers only TOTS outcomes, so no stream owns this.

**Proposal:** Make lower_gcode's ParseError and warnings coded DiagnosticCodes and emit them from the gcode_import arm, either through a trajectory diagnose hook today or through S8's Evaluated{value, advisories} once the trajectory family converts. A parse error should become a coded rejection. An unsupported dialect should become a coded error, not an empty list.

### R208 · fk-691b37115ddf · medium · filed:8849
`crates/reify-stdlib/src/trajectory/input_shape.rs::eval_input_shape` — h11, h12, h6

The `input_shape` builtin has two TOTS-family implementations with different meanings. input_shape::eval_input_shape (the value-eval path, wired for `input_shape` and `input_shape_apply`) builds a canonical single-DOF stand-in model (canonical_tots_model, start 0 / end 1 / T 3 s, max_force hard-coded 1000.0), runs the full SQP (solve_tots, RNEA and modal simulation every iteration), and keeps only the outcome: Undef if infeasible, otherwise the INPUT profile echoed back. trampoline::input_shape_value (the engine ComputeNode path via reify-eval trajectory_ops) solves on a model built from the profile and returns a re-timed profile. Shaper-field defaults are duplicated, and a comment says they 'mirror input_shape::run_tots'. The `force_limit` field is read in one path and ignored in the other. read_scalar_si and field_f64 are each defined in both files. Family membership is decided by matching the StructureInstance type_name string. The two sites are kept in step by a 280-line #[cfg(test)] module (shaper_family_guard) that line-scans trajectory.ri with a hand-written partial grammar (prefix stripping, angle-bracket depth, `+` bound lists) and admits it misses multi-line headers.

**Proposal:** Keep one implementation. Have eval_input_shape delegate to trampoline::input_shape_value, or return Undef and leave the result to the ComputeNode. Parse the shaper once into a typed enum (Impulse(ZV|ZVD|EI|Cascaded) | Tots{params}) whose constructor is the only name match. A compiler-side registry of Shaper refiners can then replace the text scanner.

### R209 · fk-9285658a52a9 · medium · filed:12430
`crates/reify-stdlib/src/trajectory/input_shape.rs::natural_frequency_rad_s` — h10, kind:convention, inv-sf-1, kind:deep-read

When a required shaper or mode field is unresolved, these readers substitute 0, which the 'errors must be noisy' convention forbids. natural_frequency_rad_s reads target_frequency with `.unwrap_or(0.0)`; its doc says '0 when absent or unresolved'. Yet trajectory.ri declares ZVShaper.target_frequency with no default, plus `constraint target_frequency > 0Hz`. shaper_damping_ratio returns Ok(0.0) for a non-instance argument, and EIShaper's vibration_tolerance also defaults to 0. marshal::value_to_modal_model reads Mode.frequency and Mode.damping_ratio with `.unwrap_or(0.0)` and a missing shape with `unwrap_or_default()`. Consequences, by code read: an Undef target_frequency gives omega_n = 0. ImpulseTrain::zv then places its second impulse at PI/omega_d = inf, so trailing_time() is inf. In trampoline::input_shape_value that makes span = inf and step = inf, so the first shaped waypoint's t = t_start + 0·inf = NaN and every later t is inf. These waypoints are minted with no diagnostic. An unresolved Mode.frequency becomes a 0 Hz mode, an undamped zero-stiffness oscillator whose response drifts, in simulate_trajectory_core.

**Proposal:** Return Ok(None) / Undef (or a FieldRejection-style refusal) when a field the .ri declares required is absent or unresolved, instead of reading 0. Keep the 0 default only for damping_ratio, which has a declared `= 0.0`. Do the same in value_to_modal_model: drop a mode whose frequency is missing, or refuse the whole marshal. Do not invent a 0 Hz mode.

### R210 · fk-11c855d8d635 · medium · filed:9283
`crates/reify-stdlib/src/trajectory/marshal.rs::track_data_to_value` — inv-pd-2, h12

The runtime EndEffectorTrack does not match its .ri declaration field for field (INV-PD-2 result-fields-populated-or-owned; heuristic 12). trajectory.ri:359-366 declares modal_result: ModalResult, nominal_pose and combined_pose: List<List<Pose3>>, and vibration_offset: List<List<Vec3<Length>>>. track_data_to_value writes modal_result and mechanism as the sentinel Value::Real(0.0) (trampoline.rs:583-584). It writes the three pose and offset matrices as List<List<Real>>: the Z component only, dimensionless. The accessors follow suit. end_effector_track is declared -> List<Pose3> but returns List<Real>. deviation_from_nominal is declared -> List<Length> but returns List<Real>. peak_deviation is declared -> Length but returns Real (trajectory.ri:448/460/473; trampoline.rs:1167-1209). peak_deviation_at returns 0.0 ('perfect') for a malformed track or an out-of-range location (fold seed at :1207). That is a plausible well-formed fake, not an honest Undef, and the 'errors must be noisy' convention prohibits it. Any FaceSelector location collapses to index 0 (read_location_index). #8119 covers only the static typing of the *_at intrinsics. No task owns the runtime shape, and reify-audit has no PVAC pattern to catch it.

**Proposal:** Either populate the declared types: Pose3 lists, Vec3<Length> offsets, Length deviations, modal_result passed through. Or narrow the declarations to what the runtime produces, and make the malformed and out-of-range accessor cases return Undef with a cause.

### R212 · fk-6166c9f2a331 · medium · filed:8881
`crates/reify-stdlib/src/trajectory/simulate.rs::simulate_trajectory_core` — h1, kind:critical-path

Key scenario 'simulate_trajectory runs FK + inverse dynamics + modal superposition end to end': the FK step does not depend on the trajectory, so the 'nominal pose' the result reports is a misnomer (heuristic 1, informative names). simulate_trajectory_core builds the FK chain once from each link's fixed parent_to_child (simulate.rs:493). It calls nominal_fk_chain once and replicates that single pose across every time sample (:550-553). The joint positions q(t) from the sampled profile never enter forward kinematics, so EndEffectorTrack.nominal_pose is constant for any profile. Vibration is a scalar mapped onto Z (:528-532). Upstream, value_to_mechanism_model gives every link an identity transform (#8881), so the reported nominal pose is the identity for every mechanism. The only physically meaningful output is the scalar vibration magnitude. The module doc (simulate.rs:14-18) still lists 'FK-snapshot integration' as deferred to the π Value-wiring task, which is done, so no live task owns it.

**Proposal:** Either compute nominal FK per sample from q(t) through the joint transforms (snapshot / transform_at), or rename and document the output as a vibration-only track and drop the nominal and combined pose claims until FK is wired. Fold this into #8881's re-scope.

### R213 · fk-fc8e4a5b2eee · medium · filed:12429
`.claude/skills/eval-core-snapshot-function/SKILL.md` — comments, h14, h11

The crate's promises live in five skills totalling about 411 KB: snapshot-function 123 KB, no-extra-work 86 KB, trial-truth 81 KB, store-validity 73 KB, released-once 48 KB. snapshot-function's SKILL.md is larger than one default Read, so it cannot be loaded whole, and individual lines run up to 5,454 characters. All five name executor.rs as covered, and each says to 'follow each skill whose record names what you changed'. store-validity's coverage.toml blob-pins 23 src files, the largest ones included, so `tests/infra/test_eval_core_store_validity_record.sh` reds on any change to those files until the record is re-confirmed. A change to the core's central files therefore has to read the skills, and there is no route around them. About 65 KB of that text is dated history: 11–12 'Last confirmed on … / Before that, last confirmed on …' paragraphs each in snapshot-function (21 KB), no-extra-work (21 KB) and trial-truth (23 KB). It is provenance that answers a reviewer (which commit, which load average, which mutation was re-applied when), and the Comments stance puts that in commit messages or the task record. Each re-confirmation appends another paragraph, so the cost grows with every change.

**Proposal:** Move each skill's dated 'last confirmed' history into the commit message of the re-confirmation, and keep only the current record, meaning what is covered and the commit it was confirmed at, ideally as a machine-checked field (see the coverage-record finding). Cap each SKILL.md at what one Read loads. Content that is truly reference (family tables, 'Shown to fail' catalogues) can move into files beside the skill that it points to, loaded only when a check fails. This does not choose between designs; it rehomes prose.

### R214 · fk-472a33e401bb · medium · open
`crates/reify-ast/src/decl.rs::SubDecl` — h10, h8, h3, comments

SubDecl encodes six source forms as one product of 19 public fields: bare instantiation, indexed instantiation, collection, specialization body, keyed block and derived (mirror/image). Three invariants between those fields exist only in doc prose and are 'enforced at the single producer' (ts_parser::lower_sub / lower_derived_sub), not by the type: (1) `body` and `keyed_members` are mutually exclusive; (2) `index_binder`/`index_domain` are both Some or both None; (3) 'Discriminator invariant': when `derivation.is_some()`, eight other fields must be empty, because 'existing compiler consumers read structure_name / args / is_collection as SPECIALIZATION-SCOPE signals, so a derived sub that left any of them populated would be silently mistaken for one of their own'. The struct doc admits `body.is_none()` misleads ('is exactly how a keyed sub stayed invisible to the compiler's §8.7 check until task 6958'). Each new arm (derived landed with #6615; indexed with #5481) has had to restate these rules in prose on several fields. lower_derived_sub hand-writes eight empty values. A test (`derived_sub_leaves_every_specialization_scope_field_empty`) pins the producer, but nothing can stop a consumer reading a field that is meaningless for the arm. The SubDecl doc block is 159 lines.

**Proposal:** Make the form a sum type: keep the fields every sub shares (name, is_aux, is_priv, pose_expr, relate_relations, where_clause, span, content_hash) and add `form: SubForm`, with SubForm = Instantiation { structure_name, type_args, args, index: Option<IndexClause { binder, domain }> } | Collection { structure_name } | Specialization { structure_name, type_args, members, overrides: Vec<SubParamOverride> } | Keyed { structure_name, entries } | Derived(SubDerivation). The three invariants then become unrepresentable, the prose goes, and walk_specialization_scope_members / kinded_child_scopes match on the form. Land this after #5482 and #6616, the two open consumers of the indexed and derived arms, or with them.

### R215 · fk-2a2dbd6d57aa · medium · filed:12428
`crates/reify-ast/src/decl.rs::zip_override_guards` — h11, h8, h10

A sub's braces assignment `name = value where guard` is stored in two shapes in the same file. The derived arm uses `SubParamOverride { name, value, guard }`. SubDecl uses two parallel vectors, `spec_param_overrides: Vec<(AssignmentPath, Expr)>` plus `spec_param_override_guards: Vec<Option<WhereClause>>`, and so does KeyedSubMemberEntry (`param_overrides` + `param_override_guards`). These were added by 9cd11f4dca4 / 1a3e8500101 (γ₂, 2026-11-27). Alignment is enforced at read time by `zip_override_guards`, which `assert!`s equal lengths and panics otherwise. Every constructor outside the parser must keep the two vectors in step by hand: reify-test-support specialization_fixtures, reify-compiler diagnostics.rs, and five compiler test files build `spec_param_override_guards: vec![]` literals. kept_guards_tests mutates the guard vector separately from the overrides.

**Proposal:** Replace each pair with `Vec<SubParamOverride>` (the type already exists for the derived arm). guarded_spec_param_overrides / guarded_param_overrides then become plain iterators and zip_override_guards and its panic are deleted. This is a mechanical change if done independently of the SubDecl sum-type proposal, or a part of it.

### R217 · fk-194bafc50401 · medium · filed:9187
`crates/reify-compiler/src/annotations/schema.rs::SCHEMAS` — tests, h6, kind:coverage

Tests stance and heuristic 6, a well-defined purpose for each entity. The production annotation registry SCHEMAS registers `@test_eval`, which its own comment calls a 'test-only annotation for annotation-args ε (#3556)'. It is valid on structure and occurrence in every shipped binary. It is the ONLY schema entry with an `EvalTime::AtMaterialization` arg, so the whole materialization pipeline exists in production only to serve it: compile_materialization_annotation_args in annotations/materialize.rs, which reify-compiler lib.rs re-exports, and its reify-eval consumer engine_eval.rs MaterializationArgType matching. The PRD leaf asked for it to be 'declared in the test harness registry' (task #3556 description), not the production table. A user who writes `@test_eval(value = ...)` gets real evaluation and AnnotationEvalFailed diagnostics. The tests reach the materialization path through a production entry that exists for them, so no production annotation pins that path.

**Proposal:** Move @test_eval behind a test-support-gated schema injection, or replace it with the first real AtMaterialization consumer (the @shell(thickness = <expr>) form the annotation-args PRD names). That gives the materialization path a production caller and keeps test-only surface out of the user language.

### R218 · fk-ffa4ba4c2d0b · medium · filed:6944
`crates/reify-compiler/src/builtin_signatures.rs::builtin_arg_slots` — h11, h3, comments

Each builtin's facts are restated in parallel string-keyed tables, and overlaps between them are resolved by the order of an if-ladder. units.rs's 16 tables hold 177 entries but only 166 distinct names, so 11 names appear in two tables. `union` and `difference` are in both GEOMETRY_FUNCTION_NAMES and SELECTOR_COMPOSITION_NAMES. `affine_apply` is in both GEOMETRY_FUNCTION_NAMES and AFFINE_ALGEBRA_NAMES. Which family claims a name depends on where its arm sits in expr.rs's result-type ladder of about 30 arms, an ordering described in prose and pinned by tests (affine_algebra_names_never_reach_the_terminal_fallback). Per-position facts are restated too: builtin_arg_slots states index, name and dimension; its own comment says the arg names are 'COPIED from geometry.rs's lowering sites'; reify-ir arg_acceptance.rs restates the dimension at eval time; unresolved_function.rs holds a union oracle plus hand-copied signature strings. builtin_arg_slots itself is a 762-line match with 28 arms, of which 537 lines (70.5%) are comments. Much of that prose is task history and reviewer-answering text ('the FOURTH builtin…', 'MEASURED PREFIX DIVERGENCE'), and the module header declares those arms authoritative. reify-builtins (#6001) is the intended single home but has seeded only the parse and analysis families, and is_known_builtin consults both regimes.

**Proposal:** Continue the builtin-signature-registry migration so each builtin is one row carrying arity, arg slots and result. Move per-arm rationale into the row's `basis` field or the PRD, and leave a pointer in the code.

### R221 · fk-76834a848ccf · medium · filed:12425
`crates/reify-compiler/src/conformance/walker.rs::walk_param_against_arg_type` — h11, comments, h2

walk_param_against_arg_type is a second home for the argument-to-parameter compatibility rules that type_compat.rs::type_compatible owns. Of its 12 match arms, 4 defer to type_compatible (via reject_if_incompatible), while the Vector, Point, Matrix/Tensor, Field and TraitObject arms implement their own family and arity rules. Some of those deliberately differ from type_compatible: the Vector arm accepts any Tensor{rank:1} regardless of n, while type_compatible's Rule 1a/1b requires n equality. The arms explain the divergence in comments that cite type_compat.rs by line number ('type_compat.rs:83-108'). The function spans 444 lines, of which 316 are comments (71%), around 128 lines of code. conformance/mod.rs's production region is 60% comments, and 23 of its 67 non-merge commits since 2026-07-06 maintain that prose: 'retire the point3-erasure premise', 'correct two false prose claims', 'stop narrating the comments' own edit history'.

**Proposal:** Move the shape-based acceptance rules next to type_compatible as one named relation (e.g. `conformance_accepts(param, arg) -> Acceptance`) with the deliberate differences written as code, not comments. The walker then only recurses through wrappers and emits diagnostics, and the rationale moves to the PRD or language spec with a one-line pointer.

### R223 · fk-935b6eca2b50 · medium · filed:6014
`crates/reify-compiler/src/expr.rs::compile_expr_guarded_with_expected_inner` — h3, h11

New evidence that the registry migration has stalled. The NoUserFunctions result-type ladder still has 23 sequential name-predicate arms before the first-arg fallback. Only one of them is the reify-builtins registry, which holds 7 rows. The other 22 arms consult 30 hand-maintained `*_NAMES` slices whose mutual exclusion rests on a hand-written pairwise-disjointness test. Arm-ordering rationale is restated at the arms (the precedence list at 3420-3440 and 'pinned disjoint ... so this arm's position is unobservable' at 7 arms). Separately, the FunctionCall arm intercepts some/filter/cost/generate by bare name ahead of overload resolution, and each intercept carries its own `!functions.iter().any(|f| f.name == ..)` shadowing check. expr.rs has the highest fix count in the slice, 38 commits since 2026-07-06 by the seat's fix-grep.

**Proposal:** Continue registry τ/ω: move each remaining family into reify-builtins rows, delete the arm it replaces, and replace the disjointness test with registry-key uniqueness.

### R224 · fk-ea33d4b5d69d · medium · filed:8901
`crates/reify-compiler/src/geometry.rs::compile_geometry_call_inner` — h11, h12, h4

Geometry builtins are identified by string names that are restated across files. compile_geometry_call_inner is one 1581-line function dispatching on 60 name arms (approximate CCN ~117). The same names appear again in units.rs GEOMETRY_FUNCTION_NAMES (65 names), in geometry.rs geometry_arg_indices (35 names, with a silent `_ => &[]` default and a prose 'IMPORTANT … MUST be registered here' warning), in check_profile_preconditions arms, in geometry_traits_inference.rs, in reify-ir GEOMETRY_OP_DESCRIPTORS, and in reify-eval geometry_ops.rs. The reify-ir descriptor table already records which builtins take a geometry argument (parent_role), so geometry_arg_indices restates a fact that has a home. The duplicates are kept consistent by cross-check tests (geometry_arg_indices_consistent_with_descriptor_table, all_dispatch_functions_accounted_for, the traits-inference coverage test). That reconciliation-by-census is the smell, not the cure.

**Proposal:** Key dispatch, arg indices and trait inference off the reify-ir descriptor (or a typed builtin enum parsed once at the call boundary), and split the match into per-family lowering functions selected by descriptor role.

### R225 · fk-2e03b9202f6d · medium · filed:8899
`crates/reify-compiler/src/geometry_boolean.rs::compile_boolean_op` — h12, h11

The compiler routes geometry ops on raw name strings that are respelled at every hop. geometry.rs's router matches a literal name group and calls a satellite. The satellite (compile_boolean_op / compile_curve_op / compile_transform_op / compile_modify_op) re-matches the same names and ends in `_ => unreachable!()`. compile_boolean_op then matches the names a third time to pick a BooleanOp. Meanwhile reify-ir already has an OpDescriptor table that maps names (e.g. ["union","union_all"]) to GeometryOpDiscriminants, and compile dispatch never consults it.

**Proposal:** Parse the name to GeometryOpDiscriminants once through the OpDescriptor table at the router and dispatch on the enum with an exhaustive match, so a missing arm is a compile error rather than a runtime unreachable! (the τ9 #6011 bridge covers the name-set half).

### R226 · fk-a494d2285710 · medium · filed:8902
`crates/reify-compiler/src/geometry_modify.rs::compile_modify_op` — h12, h13

compile_modify_op routes on the builtin's name string ("shell", "thicken", "offset_curve", "draft", ...). It lowers positional arguments into CompiledGeometryOp::Modify { args: Vec<(String, CompiledExpr)> }, minting string keys ("target", "thickness", "face_{i}", "third", "faces", "angle", "plane", "open_faces"). reify-eval/src/geometry_ops.rs then re-finds each argument by string comparison (`args.iter().find(|(n, _)| n == "open_faces")`, lookup_named_arg_value). The key vocabulary has no shared definition across the two crates, so a misspelled key on either side compiles and degrades to None. The file also opens with `use super::*`, a glob reach-back into its parent module; 83 reify-compiler source files do the same.

**Proposal:** Make each Modify kind carry a typed argument struct (or an enum of per-kind arg records) built once at the compile boundary, so geometry_ops destructures fields instead of searching strings. Replace `use super::*` with explicit imports.

### R228 · fk-c393ea11a0ba · medium · filed:6870
`crates/reify-compiler/src/member_access.rs::member_access_on_structure_like` — kind:defect, inv-sf-5, h10, kind:critical-path

A member read through a trait-typed receiver is typed `Type::dimensionless_scalar()` by `let member_type = resolved.unwrap_or(Type::dimensionless_scalar())`, because `resolved` searches only template_registry value_cells, which trait objects never enter. The trait declares the member's type, so valid designs are rejected. Probe (release binary): `trait Dense { param density : Density }`, `structure def Blob : Dense {...}`, `structure def Holder { param part : Dense = Blob(); let ok = self.part.density + 1kg/m^3 }` gives `error: dimension mismatch in addition: Real vs Scalar[kg·m^-3]`, exit 1. A wrong `self.part.density + 1mm` reports 'Real vs Scalar[m]', blaming the wrong operand. The briefing forbids this unwrap_or(<default Type>) shape. The defect is tracked: #6870 is pending since 2026-08-27 (entity scopes), with #7485 and #7855 as follow-ups. But the fallback site carries no cite of its owner. Its comment calls it a 'permissive non-poison type' that preserves behaviour, while the purpose-subject branch of the same function says dimensionless_scalar 'caused false-positive DimensionMismatch errors' and uses TypeParam("StructureMember") instead. One file has two mechanisms for 'statically unknown member type', and the unowned one is not loud (INV-SF-5).

**Proposal:** Land #6870, resolving the member through trait_requirements::trait_member_type. Until then, cite #6870 at the fallback in the PTODO form so the placeholder is owned. Decide in #6870 whether an undeclared trait member poisons with a code (as member_access_on_type_param does) or uses the TypeParam deferral. One mechanism for both receiver kinds.

### R230 · fk-28e21a5d8232 · medium · open
`crates/reify-compiler/src/program.rs::rehome_imported` — h12, h11, kind:cross-module

The file an imported module's diagnostic belongs to travels only as message text, and three sites format it three ways. program.rs::rehome_imported prefixes `in imported module '<key>' (<path>:<line>:<col>): ` and moves every label span to SourceSpan::prelude(), so the in-file location survives only inside the string. module_dag.rs::bare_std_import_diag uses `in imported module '<key>' (<path>): `. ModuleDag's parse-error path uses `parse error in imported module '<key>' at <path>:<line>:<col>`. The DiagnosticCode docs in reify-core restate the formats. CompiledProgram::rehomed_from gives back the module key, but not the location. The G-allowed consumer (#5529, pending: 'ensure each compile diagnostic is mapped to its true originating file') therefore cannot underline the offending range in the imported file without parsing the message (heuristic 12). reify-lsp's module_header_tests already match on the `in imported module 'parts'` prefix. RehomedBlock also ties the copies to a positional index range inside entry.diagnostics. That makes every later push to the entry's diagnostics an ordering obligation, enforced by an assert at read time.

**Proposal:** Give a re-homed diagnostic a structured origin: either a `(module_key, path, SourceSpan)` field on Diagnostic (a reify-core change), or a CompiledProgram side table keyed by diagnostic identity that keeps the original spans. Render the 'in imported module' text in one place, from that structure, at the CLI/LSP boundary. Choosing between a Diagnostic field and a program-side table is a design decision.

### R232 · fk-a9fb39978c17 · medium · filed:8650
`crates/reify-compiler/src/scope.rs::CompilationScope` — h5, h9, h8, comments

CompilationScope is a clone-per-lambda/quantifier/match-arm struct with 30 `pub(crate)` fields and thin methods. Other files populate and read it directly: 188 field accesses from 11 files outside scope.rs (expr.rs 105, entity.rs 50, member_path.rs 14, connect.rs 6, ...). Its cross-field invariants are stated in field docs and kept true by callers in other files, not by the type. Examples: 'geometry_list_rejected is disjoint from geometry_list_elements by construction'; 'match_arm_groups.keys() == match_arm_group_arm_member_types.keys() is enforced by an unconditional assert! in compile_entity'; 'populated in the entity.rs Sub pre-pass'; the five sibling sub_* maps 'populated at both Sub pre-pass sites'. That doc prose is 56% of the file.

**Proposal:** Group the sub_* maps into one per-sub record populated by a single constructor from the resolved child template, and make the geometry-list pair a single enum-valued map. Then make fields private behind query methods, so invariants live in the type and the field docs shrink to contracts.

### R236 · fk-196deab564e7 · medium · filed:8732
`crates/reify-compiler/src/traits.rs::unsupported_purpose_member_info` — h3, h11, h10

Whether a member kind (18 MemberDecl variants) is supported, rejected loudly, or dropped silently is decided separately in each context by a hand-written match: entity body (entity.rs), guarded block (guards.rs::compile_guarded_members and register_guarded_names), trait (compile_trait), purpose top level (compile_purpose), and purpose guarded block (unsupported_purpose_member_info). The contexts disagree with no single policy behind them. compile_guarded_members silently drops Port/Connect/Chain/MetaBlock/ConstraintInst/AssociatedType/Fn, which is the 'port inside where{} dropped without a diagnostic' that scope.rs's field doc concedes. compile_purpose's top level silently ignores Relate/Sketch/Fn while its guarded block rejects them, even though sketch_unsupported.rs declares 'every position that admits a sketch block must reject it'. compile_purpose also carries 11 rejection arms whose message strings duplicate unsupported_purpose_member_info verbatim, and the purpose_member grammar rule makes all 11 unreachable from source.

**Proposal:** Introduce one `member_support(kind, context) -> Supported | Reject(&'static str) | Ignore` table, with an enum for context, and have every loop consult it for its unsupported arms. That deletes the duplicate strings and the unreachable purpose arms.

### R240 · fk-06c35ebc28c7 · medium · filed:12425
`crates/reify-compiler/src/types.rs` — h9, inv-arch-1, h13, kind:cross-module

reify-compiler joined the INV-ARCH-1 ratchet (#8657, commit bc0ef7a7130) at a measured residual of a 34-module SCC, plus {compile_builder, entity, forall_elaborate, prelude_context} and {program, program_scope}. types.rs, the data-definition stratum every phase imports, closes the large SCC with upward imports into phase modules: `use crate::conformance::ObligationProvenance` and `crate::annotations::annotation_version` (in CompiledAnnotation-bearing types), plus a mention of crate::name_env. conformance and annotations import types, so every importer of types that types reaches is pulled in. The modules added since the last review entered that SCC at birth: name_env, source_unit, source_unit_paths, member_access, let_kind, geometry_operand, geometry_query_hoist and member_cell_decls all appear in the baselined row. {program, program_scope} is a 2-cycle between two new modules: program_scope reads CompiledProgram, and program calls program_scope::collision_warnings. The ratchet stops growth only after admission, so new modules land inside the cycle rather than below it.

**Proposal:** Move ObligationProvenance (and the annotation-version computation) down into types.rs or a leaf module that types owns, so types imports no phase module, then lower the baseline row. Break {program, program_scope} by having collision_warnings take the entry plus import units rather than a CompiledProgram. No design choice beyond where the moved items live.

### R242 · fk-15e94643506d · medium · filed:9138
`crates/reify-core/src/diagnostics.rs::DiagnosticCode` — comments, h11, h14, tests

DiagnosticCode has 214 variants carried by 4,449 doc-comment lines (median 18 per variant, max 77). That makes diagnostics.rs 8,021 lines at 73.5% prose, and 90.6% of its 5,160 production lines are prose. Much of the doc restates facts that live elsewhere and drift. There are 206 'Origin:' emitter pointers; 26 of them are file:line coordinates, and both line coordinates I sampled are stale: expr.rs:670-681 now holds the CmpOperandKind constructor, not unbound-identifier, and guards.rs:155 is a parameter list while the UnresolvedType emitter is at :176. One pointer names the retired crate crates/reify-types/src/value.rs::SampledField. There are 166 'PRD-prose mnemonic' lines, and 9 'Minting rationale' paragraphs that repeat why adding a variant is non-breaking. Of the inline tests, 136 of 151 are per-variant exists/attach/serde-PascalCase checks of derived behaviour, with no table-driven all-variants test.

**Proposal:** Make the doc one line per variant: meaning and severity. Emitter location is derivable by `git grep DiagnosticCode::<X>`, so drop Origin/line pointers. Move PRD mnemonics to the PRDs, or to a strum-derived table if tooling needs them. Replace the per-variant serde tests with one EnumIter/strum-driven round-trip test (ty.rs already derives EnumIter for TypeDiscriminants). Moving DiagnosticCode to its own file is symptom-free; see h14.

### R243 · fk-4718cc84e52a · medium · filed:9028
`crates/reify-core/src/diagnostics.rs::DiagnosticInfo` — h11, h12, inv-6

reify-core defines the wire type DiagnosticInfo with `code: Option<String>` but no constructor from Diagnostic. Each surface writes its own projection, and they disagree on the one field that INV-SF-6 (diagnostics-carry-codes) exists to protect:
- gui/src-tauri engine.rs::diagnostics_to_info writes `code: None`. It is called from 3 sites and feeds the GUI problems panel.
- reify-cli mcp_context.rs:292 writes `code: None`. It feeds AI/MCP clients.
- reify-lsp convert.rs::convert_diagnostic serialises the DiagnosticCode through serde.

The only values that ever reach DiagnosticInfo.code are ad-hoc GUI strings that are not DiagnosticCode names: "hot-reload-error" (2 sites) and "unresolved-source" (1 site). gui/src/types.ts documents `code === "unresolved-source"` as a contract. As a result, a GUI or MCP consumer that needs to tell diagnostic kinds apart has to match message text, which is the pattern behind per-area findings cg-ck.1 and tooling.2.

**Proposal:** Add `DiagnosticInfo::from_diagnostic(&Diagnostic, file_path, &LineIndex)` in reify-core that serialises DiagnosticCode the way convert.rs does, and route the GUI and CLI projections through it. Model the GUI-only states (hot-reload error, unresolved source) as DiagnosticCode variants instead of free strings.

### R244 · fk-fdd56b62fb62 · medium · open
`crates/reify-core/tests/diagnostic_mnemonic_bridge.rs` — tests, h11, kind:convention, comments

The mnemonic bridge added by #6907 (2026-12-15, commit f3a5f88c12c) keeps each code's E_/W_ mnemonic in two places: the DiagnosticCode::MNEMONICS table and the prose of each variant's `///` doc comment. A test binds the two by `const DIAGNOSTICS_RS: &str = include_str!("../src/diagnostics.rs")`, then parses the enum's doc blocks for `[EW]_[A-Z0-9_]+` tokens (rules R1-R4), with a hand ledger (DOC_MENTIONS_NOT_CODES) for doc tokens that are not codes. The briefing convention says no test may `include_str!` a production source file and match substrings. Comment content belongs in reify-audit detectors. Matching on token sets rather than wording does not change the class: the test pins comment content. It also makes the 5,737 doc-comment lines of the enum load-bearing (see the carried comments finding on DiagnosticCode).

**Proposal:** Give the mnemonic one home. Either declare it per variant in a declarative macro that generates both the enum and MNEMONICS (doc text then needs no mnemonic), or keep the table as the only home and drop mnemonics from the doc comments. Then delete the reconciler and its ledger. The behavioural tests on the table (uniqueness, shape, round-trip) stay.

### R245 · fk-4d529d91226c · medium · open
`crates/reify-eval-core/src/executor.rs::Executor` — h14, kind:deep-read, h9, h5, h6

executor.rs is 2,393 lines, past the 2,000 alarm and too long for one Read. It holds one struct with 27 fields and about 110 methods, and 139 of the crate's 734 commits since the last review touched it. A heuristic-14 measurement in the history found the file at 2,036 lines and concluded it 'stays whole (design decision 5)'. That measurement weighed only `impl Executor` blocks over the parent's private fields, such as a candidate `executor/dropping.rs`, and rightly rejected them as stitching. It never weighed a split that moves state out. The file has grown by 357 lines since. The code shows the cost of keeping that state together: the executor builds borrow-split views of its own fields at more than ten call sites so that collaborators can each take a slice. The views are `finish::Waiting` (twice), `rerun::Sections`/`Told` (twice each), `progress::Telling`, `display::Publication`, and `Openers::of(&mut self.tasks, &mut self.lookups)` (about 12 times). Most fields live for the executor's whole lifetime even though they serve one phase of one node, such as `readings`, `deferring`, `resolving` and `restarted` (h5).

**Proposal:** Partition the file by the state it owns rather than by method family. Extract the nodes-in-progress state (`lookups`, `tasks`, `resolving`, `deferring`, `readings`, `restarted`) into its own type. Its query and lifecycle methods go with it: `nodes_in_progress`, `in_progress`, `is_reader`, `nodes_on`, `dependence_so_far`, `recipe_so_far`, `run_declarers_of`, the bookkeeping half of `withdraw`/`remove_reader`, and `queue`'s dispatch. It would be a type of its own, like `executor/openers.rs`, so it passes heuristic 13. `Openers` then becomes a method on it. Record the new heuristic-14 measurement in the commit message. This chooses a design: an owned-state partition instead of keeping the file whole.

### R246 · fk-d41558972b0f · medium · open
`crates/reify-eval-core/src/executor.rs::Executor.nodes_on` — h10, kind:deep-read, h3, h11

What phase a node is in (lookup, body, re-check, waiting on its parent, or deferring) is not one value. It is inferred from which of five containers hold the key (`lookups`, `tasks`, `confirming.confirmers`, `resolving`, `deferring`), and each call site checks a different subset. `nodes_in_progress` chains all five. `nodes_on(view)`, which `close` uses to withdraw everything on a view, chains only four and leaves out the re-checks. That is correct only because a view's index is built with `settled: None` and so never holds an unconfirmed entry (`Indexes::open_view`), and nothing states or asserts that. `take_up_declared` defines 'running' as `lookups || tasks`. `break_rings` and `resume_reader` use `lookups || confirming.is_rechecking`. `queue` falls through to `Confirming::queue` for any key that is neither a lookup nor a task. `dependence_so_far`, `recipe_so_far` and `run_declarers_of` each match on `(lookups.get, tasks.get)` with the lookup taking precedence, which quietly tolerates a key held in both. No check anywhere enforces that a key is in at most one container. Heuristic 10 names exactly this as the smell: a census re-derived from several containers. The next agent who adds a phase or a container must find and update every subset by hand.

**Proposal:** Make the phase one enum per key, for example `InProgress::{Lookup(Lookup), Body(Task), Recheck, Resolving, Deferring(Dependence)}` in one `BTreeMap<NodeKey, _>`, or keep the containers behind one owner whose insert asserts the key is held nowhere else. Then derive `in_progress`, `is_reader`, `nodes_on` and the `dependence_so_far` family from that one place. If the re-checks are meant to stay out of view states, assert that where a re-check starts (`Confirming::recheck`) and name the invariant. This chooses a design: one phase value instead of membership in several containers.

### R247 · fk-18d0260cea82 · medium · open
`crates/reify-eval-instances/src/adapter/reader.rs::Reader` — inv-sf-1, h10, h12, kind:cross-module

In the PendingReader impl, Reader::read answers `CellRead::Here(Value::Undef)` for any ValueCellId missing from the unit's ReferenceTable, and records no undefined class or cause. (Every other undefined read carries a Class, e.g. rounds.rs::value_read.) The module doc defends this as 'reify-expr's reader contract'. That contract (reify-expr reader.rs::PendingReader) exists only because eval_expr's fallback call arm reads the meaningful-string cell `__field.<name>` (FIELD_ENTITY_PREFIX) at every builtin call it does not intercept, to check whether a composed-field lambda shadows the builtin. So the new core cannot tell that probe apart from a real read that the second output's reference table failed to list, which is a lowering bug. Such a bug yields a silent, causeless Undef, the outcome the briefing's noisy-errors convention and INV-SF-1 forbid. Contrast adapter/make.rs::Make::of_request, which panics on an earlier stage's fault.

**Proposal:** Give reify-expr a typed way to ask the shadowing question: a separate PendingReader method, or a probe read kind, answered None when absent. Then Reader::read can treat an unlisted id as a defect: panic naming the id, or a coded failure. Keep the Undef answer only for the probe.

### R248 · fk-3404becfe24e · medium · filed:12431
`crates/reify-eval-instances/src/failure.rs::Unbuilt` — inv-sf-5, h1, h10, kind:stub

Unbuilt holds the new core's loud placeholders: each variant makes a cell answer no-kind-supplied. Its doc says each variant comes 'with the leaf that builds it'. Six variants break that claim. SelectorOrGeometry cites #10611, which is done. #10611 was the geometry design milestone; on 2026-12-17 it was decomposed into #12293 to #12309, and the variant cites none of them. IndistinguishableFunctions says 'no leaf of the PRD builds it', but pending #11581 is filed to build exactly that. SeveralGuardedArguments ('no rule yet says') has pending owner #10885, and SeveralDeclarations has pending owner #11758. Neither variant cites its owner. WrittenWithNoUnit, InstanceAsValue and Unknown cite no task. as_value.rs's module doc also cites the done #10611 as a future owner ('how a structure value carries it is the geometry design's (#10611). Until then ...'), which is the PTODO δ-C 'until #N' form with a terminal cite.

**Proposal:** Cite a live owner in each variant's doc: #12293..#12309 (whichever leaf builds geometry kinds) for SelectorOrGeometry and in as_value.rs, #11581, #10885, #11758. File owners for WrittenWithNoUnit, InstanceAsValue and Unknown, or say in the doc why each is a permanent refusal and not a placeholder. Then the doc's 'each with the leaf that builds it' becomes true.

### R249 · fk-ff877170aab8 · medium · filed:12431
`crates/reify-eval-instances/tests/corpus_runner/needs.rs::Need` — inv-nothing-vacuous-and-unowned, h10, kind:coverage

needs.rs is 'the one task that builds each word'. Its vocabulary row `Geometry = "geometry", task 10611` names a done task. #10611 was a design milestone, completed on 2026-12-17 when it was decomposed into leaves #12293 to #12309, and it builds no kind. corpus/waiting.toml counts 7 waiting entries under 10611 (the waiting-on-geometry theme, among others). Two `[[expect]]` rows carry `open = { owner = 10611 }`, for example waiting-on-geometry/purpose-evaluates-geometry-queries.toml: an open semantic question ('is a geometry let inside a purpose body a compile error or a cell?') parked on a closed task. The design-invariants census row marks this surface 'shipped' with the gate validity.rs. That gate checks word spelling and count equality, not owner liveness. So 7 entries are attributed to no live builder, and the geometry leaves will not find them when they land. Readiness is the hand-kept built.toml, so the entries never run until someone notices.

**Proposal:** Re-point the Geometry word, and the two open-question owners, to the geometry-on-the-core leaf that builds the kinds and to the leaf or decision task that settles the purpose-body question. Also record whether owner liveness belongs in the validity gate (it would need task-store access) or is convention-only. The census row in docs/legibility/design-invariants.md should state whichever is chosen.

### R250 · fk-af193ca62be3 · medium · filed:12431
`crates/reify-eval-kind-checks/src/two_places.rs::Entry` — h11, h10, kind:invariant

An Entry states its kind three times with nothing tying them together: `kind: KindId`, the kind inside `subject: Declaration`, and the `T` in `same: same_as::<T>`. `check` counts `body_runs(entry.kind)`, but the core evaluates `entry.subject`, so a mismatched `kind` makes SecondPlaceRan unable to fire, and `every_kind_has_one_entry` credits coverage to a kind that was never exercised. `same_as::<T>` with the wrong T compares two identical `Failure::WrongType` values (Failure derives PartialEq), so Differs can never fire. Consumers write all three per entry by hand. The two-places O3 gate cannot express its own failure for a mis-authored entry.

**Proposal:** Derive the counted kind from `entry.subject.kind()` and delete the `kind` field. Make `same_as` panic, naming expected and found, when the value does not downcast to T. Unit-test both mis-authorings in kind-checks.

### R251 · fk-a2924c7ce301 · medium · open
`crates/reify-eval-source/src/member_table.rs::Lowering.member` — h4, h3, h2, h5, h14, kind:deep-read

Lowering::member is one 168-line function that lowers every MemberDecl form. It dispatches on the declaration's form in 7 separate `match decl` / `if let MemberDecl::Sub` sites (expected_type, connected, collection/unit, at, port, arguments, sub_edges). It checks the `rejected` flag at about 10 points. Around a port body it saves the struct's next_guard and next_connect counters, resets them, recurses into self.table and restores them, so correct numbering depends on that call order. The file is 1918 lines, with no tests in it and 359 comment lines. The Lowering impl alone runs about 900 lines, near the 2000-line alarm. Adding a member form means editing several of those arms consistently.

**Proposal:** Split member() into one lowering per declaration form, dispatched once on MemberDecl, with rejection handled before the dispatch. Pass the guard and connect numbering into the port-body lowering as a value it returns, instead of saving and restoring it on self. Measure the heuristic-14 partition (for example, per-form lowerings in their own module taking an explicit context) before splitting the file.

### R252 · fk-c7fd2eb7f2c7 · medium · open
`crates/reify-eval-source/src/module_context.rs` — h9, h7, kind:cross-module

reify-eval-source uses the existing compile 'as the resolver'. To do so it imports about 48 distinct reify-compiler items across 23 of its source files. They include internal compile state: CompilationScope (whose 30 pub(crate) fields are carried finding fk-a9fb39978c17), UnitRegistry, TopologyTemplate, GuardedDeclGroup, name_env (Origin, Tier), stdlib_loader, cfg::CfgSet, PreludeContext, seed_prelude_units and compile_source_unit. reify-compiler widened its public surface for this consumer alone: G-allow markers in lib.rs, source_unit.rs, trait_contracts.rs, template_substitution.rs and written_types.rs name reify-eval-source as the caller. That interface is wide and shallow. The carried reify-compiler findings this review holds (the CompilationScope shape, the name_env thread-locals, the builtin tables) are refactors that will now ripple into the new core's lowering. The new core is the one meant to outlive the old compile.

**Proposal:** Put one narrow resolver façade module in reify-compiler, exposing what the second output needs (names, declared types, compiled source units) as owned values. Route reify-eval-source through it alone, so that compiler-internal refactors stop at the façade.

### R253 · fk-e8a47806e557 · medium · filed:8868
`crates/reify-eval/src/cache.rs` — h10

Cache-write and diagnostic emission were decoupled by API shape (record_evaluation took no diagnostics; NodeCache held none), so the 2259/2267 fix was convention+tests and a new per-cell-branch diagnostic would silently regress on a cache hit. INV-EVAL-3 proposed diagnostics stored in the cache entry and a shared post-pass detector registry.

**Proposal:** -

### R255 · fk-005740ddd63a · medium · filed:12422
`crates/reify-eval/src/compute_targets/load_cases.rs::parse_load_case` — h11, h10, inv-sf-6, h12, kind:cross-module

The multi-case driver added by #9219 decodes LoadCase outside stdlib_inputs. stdlib_inputs/mod.rs states the contract it bypasses: 'Every reader fails with the ONE error type InputDecodeError, and to_diagnostic is the one point where that error becomes a diagnostic.' parse_load_case and non_empty_cases instead build Diagnostic::error directly. Consequences:
- None of the five errors carries a DiagnosticCode (INV-SF-6).
- An Undef case or Undef cases list is reported as a mistake, not as DecodeFailure::Unresolved, contradicting C1 inv 2 ('Undef is ctor-reachable … never an error').
- The user-facing text interpolates std::mem::discriminant(..) with {:?}, which renders as 'Discriminant(N)', not a type name.
in_case then marks location by appending ' (in LoadCase "<name>")' to each diagnostic's message string rather than carrying structured context.

**Proposal:** Give LoadCase a DecodeStdlibInput decoder in stdlib_inputs: name required, loads and supports required, and options as the PRD-ruled Option override. Have run_load_cases map failures through InputDecodeError::into_failed, so codes and the Undef policy come from the shared layer. Carry the case name as a diagnostic label or field instead of string concatenation.

### R256 · fk-250d45d9d1f4 · medium · filed:8997
`crates/reify-eval/src/compute_targets/mod.rs::register_compute_fns` — h11, h12

A compute target's identity and its result schema are spelled independently on each side of the .ri/Rust boundary.

Identity: the stdlib .ri carries 16 distinct `@optimized("…")` target strings, and register_compute_fns registers 18 string literals. No check relates the two sets. Two Rust targets have no .ri entry:
- solver::tensegrity_load. Its trampoline doc says it receives inputs 'matching the future tensegrity_load signature', a signature that was never declared, so the target is registered but unreachable from .ri.
- fdm::as_printed_material_r0, which is reached only through a Rust rung-to-string map in as_printed_material.rs:500.

reify-lsp keeps a third hand copy, ALL_PRODUCTION_COMPUTE_TARGETS, in diagnostics.rs tests. Its doc admits that an addition upstream 'is NOT caught' because reify-eval exposes no enumerator over compute_registry.fns.

Result schema: 7 StructureInstance type_names minted by trampolines have no stdlib `structure def` at all: ShellExtractionResult, MidSurfaceMesh, SegmentationResult, MidSurfaceAttributes and RegionInfo (shell-extract), TensegrityLoadResult, and CarriedTopology. Their field sets exist only in the Rust minters and in the per-decoder string literals, so INV-PD-2's field census, which is keyed on the .ri declaration, cannot see them.

**Proposal:** Expose a public `Engine::registered_compute_targets()` (or a static target table). Add a compile-side or test-side check that every stdlib `@optimized` string is registered and every registered target has a .ri caller or an explicit engine-inserted allowlist. Declare the shell-extract, tensegrity_load and carried-topology result structures in stdlib .ri so that INV-PD-2 covers them.

### R257 · fk-919c3ad5cc92 · medium · open
`crates/reify-eval/src/deps.rs::build_trace_map_and_fields` — h11, h10

deps.rs derives the question 'what does node X read' with three independent graph walks. ReverseDependencyIndex::build_from_graph_and_fields and build_trace_map_and_fields each loop over value cells, constraints, realizations, resolutions, fields and geometry links. They must agree but are built separately at every call site. They already differ: Compute nodes are registered as reverse dependents but get no trace-map entry. The third walk, DependencyMap::from_graph (used by Engine::trace_undef_causes and the dead cache::dirty_set), has different semantics again. It includes Auto cells' default_expr, which the other two skip; it ignores constraints, realizations and fields; and it dedups and sorts reads, while extract_dependency_trace keeps duplicates. #5385 factored geometry_cell_realization_links out so both main walks share it, but agreement is still pinned per edge class by tests named *_both_directions.

**Proposal:** Build the reverse index by inverting the forward trace map, so there is one walk, and point the undef tracer at the trace map instead of DependencyMap.

### R258 · fk-a6cb97b97c14 · medium · filed:8868
`crates/reify-eval/src/detectors.rs::DetectorRegistry` — h3, h11, comments

INV-EVAL-3 ('post-pass detectors run identically on all eval paths ... shared detector registry') has its mechanism in place: DetectorRegistry/PostPassDetector, wired into eval, eval_cached and edit_check. Only one detector is registered, though: MassPropertiesPsdDetector. The other value-scan detectors are free fns in engine_eval.rs. Five of them (detect_mechanism_errors, detect_nondriving_joint_errors, detect_kinematic_singularity, detect_unresolved_ad_hoc_selectors, detect_unresolved_geometry_consumers) are hand-listed at both Engine::eval and Engine::eval_cached, each with a 'mirrors eval() call site' comment. Four more (detect_underdetermined, detect_ambiguous_inherited_objectives, detect_robustness_floor_applied, the coupling/approximated-cluster diagnostics) run only in eval. Their eval-only status is recorded in prose that cites a function, `detect_scope_coupling`, which no longer exists anywhere in the tree, along with stale line numbers.

**Proposal:** Register the five value-scan detectors as PostPassDetector impls; they need only values plus templates and a kernel-less flag, so PostPassState gains read-only module context. Give the eval-only ones an explicit per-path applicability on the detector itself, so the asymmetry is data the registry enforces rather than prose.

### R259 · fk-0ff49d22cff9 · medium · filed:8868
`crates/reify-eval/src/detectors.rs::DetectorRegistry` — h10, inv-3, comments

detectors.rs presents DetectorRegistry as 'the single owner of post-pass ordering (INV-EVAL-3) ... one owner, all paths'. The registry holds one detector (MassPropertiesPsdDetector). The second post-pass, run_materialization_annotation_post_pass, sits outside it. Its order relative to PSD is held by call position at two sites (eval, eval_cached), and a comment says ordering is now 'owned by the registry + this call ordering'. edit_check runs the registry but never calls the annotation post-pass, so the three serve paths run different post-pass sets. Whether edit_check needs it is unverified (PLAUSIBLE defect, CONFIRMED asymmetry). The module doc still describes wiring as 'task μ (#5062) explicitly OUT of scope', though #5062 is done and the doc later says μ wired it. Its pointers engine_eval.rs:6312 and :4400-4557 no longer point at the passes, which are now around 6848/7211.

**Proposal:** Make the annotation post-pass a registry detector by widening PostPassState with the read-only module/prelude context it needs, so with_builtins really is the single ordered list on all three paths. Replace the doc's line pointers with symbol names.

### R260 · fk-ba15d44904cb · medium · open
`crates/reify-eval/src/engine_admin.rs` — h6, h13, h5, h9

engine_admin.rs (header comment: 'Split from lib.rs (task 2032) — admin methods') is one of 19 files holding `impl Engine` blocks over the private 67-field Engine struct declared in lib.rs. It reads and writes those fields directly rather than through an interface. Its purpose cannot be stated without 'and'. It holds the 67-field struct-literal constructor and five other constructors; the kernel, solver, optimized, compute and morph registries; about 25 state accessors; 28 cfg(test-instrumentation) seams; the shell-GUI mesh decoder (5 fns, about 400 lines); kernel-pin diagnostics; the persistent-cache startup sweep; and undef-cause tracing. Twelve Engine fields named last_* keep per-call results at instance lifetime, and most are read only by cfg-gated accessors (heuristic 5). store_morph_source and morph_source carry `#[allow(dead_code)] // consumed by #4744 step-20`, yet engine_build.rs calls store_morph_source at 2 production sites and reads `self.morph_source` directly at 2 more, so the getter is test-only and the allow comment is stale.

**Proposal:** Split Engine state into owned sub-structs (registries, per-build ledgers, test instrumentation, caches), each with its own module and reset/accessor methods, so that satellites take the sub-struct they need rather than reaching into `self`.

### R261 · fk-d8fd9ed9be89 · medium · open
`crates/reify-eval/src/engine_admin.rs::Engine` — tests, h9, h5

Engine exposes 28 `#[cfg(any(test, feature = "test-instrumentation"))]` public methods. They include raw mutable access to internals: `cache_store_mut`, `snapshot_mut`, `warm_pool_mut`, `realization_cache`, `set_build_scheduler`, `set_achieved_repr_tol_for_test` and `with_test_kernels_and_registry`. reify-eval enables the feature on itself through a self-dev-dependency, as do reify-lsp and reify-eval-fea-tests.

The production struct also carries 9 always-present counters whose only purpose is letting tests observe internal control flow: `last_guard_phase_group_evals`, `last_role_flip_probes`, `last_param_override_*` ×2, `last_sub_component_unknown_structure_errors`, `last_dispatch_count`, `geometry_revalidation_slow_path`, `last_diff_value_cells` (marked `#[allow(dead_code)]`), and `morph_source` (also marked `#[allow(dead_code)]`). It carries 2 more cfg-gated test-only fields: `test_registry_override` and `panic_on_eval_cells`. Tests reach in heavily: `cache_store_mut()` is called 121 times across 24 files.

**Proposal:** Replace the mutators with behaviour-level seams: fixture constructors that build an Engine in a given cache state through public eval calls, and a single read-only `EngineProbe` snapshot of counters returned by value. Retire the always-present counters that only tests read, or fold them into the journal (EventJournal already records evaluation events).

### R262 · fk-cb6c853cb648 · medium · open
`crates/reify-eval/src/engine_admin.rs::cache_store_mut` — tests, h9

reify-eval's integration tests drive the engine through cfg(test-instrumentation) seams that expose its private state. Engine::cache_store_mut hands tests `&mut CacheStore`, and they `put` NodeCache entries directly. cache_store, warm_pool_mut and about a dozen last_* counters are read the same way. Engine::cell_eval_ctx is kept alive only for a parity test, via `#[cfg_attr(not(test), expect(dead_code))]` with a comment saying its last production caller was removed. The morph_source getter is used only by morph_producer.rs tests, while production reads the field directly. Each of these seams fixes the shape of NodeCache, CacheStore and the Engine counters in place, so the redesign the prior cache.rs finding proposes (diagnostics as a required NodeCache argument) would also require editing every test that seeds the cache.

**Proposal:** Give tests behavioural seams (edit/eval drivers, fixtures that produce a given cache state through eval) and narrow or remove cache_store_mut. Delete Engine::cell_eval_ctx and the test-only morph_source getter.

### R263 · fk-750e0c9f3bd6 · medium · filed:8996
`crates/reify-eval/src/engine_admin.rs::parse_shell_extraction_result` — h11, h12, comments

The `ShellExtractionResult` Value produced by shell_extract_compute.rs::shell_extraction_result_to_value is decoded by two independent hand-written parsers. One is engine_admin.rs::parse_shell_extraction_result, the highest-CCN function in that file. The other is shell_extract_compute.rs::value_to_shell_extraction_result. They disagree in detail: the engine_admin parser requires the nested type_name strings "MidSurfaceMesh" and "SegmentationResult", which the other parser does not check, and it decodes triangles to usize where the other uses u32. Engine::shell_gui_mesh_data selects compute nodes by the string targets "shell-extract::extract" and "solver::elastic_static", and returns an empty Vec on any decode miss with no diagnostic. Its `// G-allow: library API; production consumer is the pending shell-extract GUI bridge` is false: gui/src-tauri/src/engine.rs calls it at 2 sites.

**Proposal:** Have shell_gui_mesh_data consume the typed value_to_shell_extraction_result, move it next to that function as a free function over (&Snapshot, &CacheStore), and drop the stale G-allow.

### R264 · fk-8250a05a9a10 · medium · filed:9044
`crates/reify-eval/src/engine_admin.rs::trace_undef_causes` — h7, h5, h11

Engine::trace_undef_causes joins two inputs that different calls keep current: self.undef_causes(), the origin map, and the current snapshot. The origin map is written only inside a cold eval() (engine_eval.rs:6894, gated on the capture_undef_causes toggle set by the caller beforehand), and engine_edit.rs contains 0 references to last_undef_causes or capture_undef_causes. The snapshot is advanced by eval and by every edit path. After any edit_param, edit_source or edit_check, the walk therefore runs the new snapshot's undef cells against origins classified for the previous cold eval. The GUI hits exactly this path. EngineSession sets set_capture_undef_causes(true) at construction (engine.rs:1192). Each slider tick then runs preview_parameter → edit_check → build_gui_state → build_values, which calls trace_undef_causes for every Undef cell (engine.rs:5247) and renders 'undef because …'. A cell that became Undef because of the edit gets the cause recorded for the pre-edit state, or none.

**Proposal:** Return the undef-origin map on EvalResult (and from edit_param/edit_source, re-classified over the edited cone), or store it inside EvaluationState next to the snapshot it was classified from, so it is replaced atomically with that snapshot. trace_undef_causes then reads one coherent state. The capture toggle becomes a parameter of the eval call instead of a prior setter.

### R265 · fk-4db43199eda2 · medium · filed:9038
`crates/reify-eval/src/engine_admin.rs::with_registered_kernel` — h9, h7, h11

Which geometry kernels an Engine has is decided by link-time side effects, not by the constructor's arguments. Kernel crates `inventory::submit!` a KernelRegistration, and each binary must anchor them with `extern crate X as _;`. Today reify-cli main.rs anchors occt, manifold and openvdb(cfg). gui lib.rs anchors only openvdb(cfg); occt reaches the GUI through an OCCT_AVAILABLE const read, the mechanism the CLI comment calls unreliable. reify-lsp anchors nothing.

with_registered_kernel then instantiates the lexicographically least BRep-capable registration, or failing that the least of any (kernel_registry::pick_lexmin_brep_kernel_in). Build routing also reads the process-global registry directly, through collect_registry() at 5 engine_build entry points and registry() at engine_constraints.rs:1018. That registry can list kernels this Engine never instantiated: the CLI links manifold but instantiates only the pick plus openvdb.

The result is that the production binaries carry different kernel sets: reify {occt, manifold, openvdb}, reify-gui {occt, openvdb} (no manifold dependency), reify-lsp {}. Tests are shaped by it too:
- 17 extern-crate anchors across 10 reify-eval test files;
- a test_registry_override engine field behind test-instrumentation;
- reify-eval/Cargo.toml prose forbidding dev-deps that 'would pull inventory::submit! in and break registry-size or default-kernel assertions'.

Engine assembly is repeated at 19 production sites in 5 crates, and ensure_openvdb_kernel is called separately at 3 of them.

**Proposal:** -

### R266 · fk-4fa7bda0085b · medium · filed:9036
`crates/reify-eval/src/engine_admin.rs::with_registered_kernels_and_manifest` — h3, h11, h7

There is no single engine-configuration value. Each knob has its own source, and each front end assembles its own posture.

Inside reify-eval, knobs are read from the process environment at different moments:
- REIFY_BUILD_SCHEDULER, once in the with_prelude constructor (engine_admin 279).
- REIFY_WARM_STATE_BUDGET_BYTES, in the constructor (340), or merged with a manifest [warm_state] value by set_warm_pool_budget_from_manifest (2651).
- REIFY_LONG_CHAIN_THRESHOLD_MS, re-read at each of 4 build entry points (engine_build 3583, 4450, 5788, 6748).
- PATH, re-read per fdm_slice dispatch.

The manifest route (kernel pins, warm_state) is never taken in production (canonical tooling reify-config Manifest h1).

The persistent cache, compute trampolines, repr-tol capture and the openvdb kernel are instead opted into by setter calls at each of 17 front-end construction sites, and the mix differs:
- **CLI main** (9 constructions): sets the persistent cache dir 3 times and repr/openvdb capture at 6 call sites.
- **CLI MCP**: sets the persistent cache but registers no compute fns.
- **LSP** (4 constructions): none of these.
- **GUI** (3 constructions): registers compute fns and ensures openvdb, but never calls set_persistent_cache_dir.

The GUI does run a startup sweep of a cache dir it resolves itself, and its resolver inputs differ from the CLI's. gui engine.rs::bootstrap_persistent_cache_sweep passes user_config: None and project_config: None, while reify-cli cache.rs::resolve_cache_root_layered loads ~/.config/reify/config.toml and the project config. The GUI therefore sweeps a different directory than the CLI writes whenever a config file sets the cache dir. The canonical findings mcp_context ensure_engine h10 and cmd_check h3 are two cells of this matrix.

**Proposal:** Introduce an EngineConfig resolved once (env + manifest + front-end overrides), passed to one constructor, and a small set of named postures (batch-CLI, interactive-GUI, LSP-analysis) that front ends select. That way the persistent cache, compute registration and kernel set become fields rather than setter calls.

### R267 · fk-eb5a9e37eb9f · medium · filed:9141
`crates/reify-eval/src/engine_build.rs::probe_realization_cache` — comments, h1, h14

engine_build.rs production code is 49.1% comment lines, much of it reviewer-answering or history prose, and some of it has drifted. probe_realization_cache is 46 code lines under 135 comment lines. Both its rustdoc and its inline comment say INV-BUILD-1 is 'still `proposed`' and that 'type-level enforcement via a `reset_per_build_state` exhaustive destructure is future work, not yet test-enforced', so the release-mode share of INV-BUILD-3 is unguarded. Yet reset_per_build_state in the same file does that exhaustive destructure, and docs/invariants.md lists INV-BUILD-1 as enforced(type) and says INV-BUILD-3's release-mode standing is strengthened by it. The file has 51 comment lines framed as reviewer/amendment answers. reset_dispatch_tallies is kept as #[allow(dead_code)] solely to anchor a doc link.

**Proposal:** Leave invariant status only in docs/invariants.md, with a one-line `INV-BUILD-3 (docs/invariants.md)` pointer at the assert. Move measurement and rejected-alternative prose into commit history. Delete reset_dispatch_tallies; the lockstep contract already lives in reset_per_build_state and bump_dispatch.

### R268 · fk-17e2aa81f6d6 · medium · filed:9160
`crates/reify-eval/src/engine_build.rs::tessellate_from_values` — h10, comments, h11

tessellate_from_values collects produced_repr_out and then throws it away, so tessellate_realizations and tessellate_snapshot never update eval_state.snapshot.graph.realizations[id].produced_repr. The inline comment says this was benign only while every tessellate demand was BRep. It says the symmetric write 'MUST close before ζ ships', tracked by #3437. #3437 is done, yet the discard is still in place. Meanwhile the tessellate path now demands non-BRep reprs: voxel_pipeline_demand_overrides (task 5033 Gap D) sets Voxel/Mesh demands for isosurface-pipeline realizations. realization_content.rs projects readable content by matching on node_data.produced_repr, and BRep is identity-only with no content. A tessellate-only session (GUI tessellate_snapshot) for a voxel-terminal realization therefore leaves the node at its construction-time BRep default. The same path also drops kernel_error, so no Freshness::Failed is recorded. Not reproduced at runtime, so this is PLAUSIBLE rather than CONFIRMED.

**Proposal:** Return Vec<(RealizationNodeId, ReprKind, Option<ErrorRef>)> from tessellate_from_values and apply it in tessellate_realizations/tessellate_snapshot through the same write-back helper the build surfaces use. This falls out of finding 2's single write-back sink. Add a test that pins produced_repr after tessellate_snapshot on a voxel-terminal fixture.

### R269 · fk-de6e6f9e6b14 · medium · filed:8867
`crates/reify-eval/src/engine_edit.rs` — h10, h11, comments

The 'Warm-Resolution back-prop' contract is held in a 109-line module-doc roster at the top of engine_edit.rs (lines 26-134). It lists six arms across engine_eval.rs and engine_edit.rs and, for each, which of eight legs it writes, and it ends with the instruction 'Check all eight legs when modifying'. No primitive enforces this. Each arm hand-rolls the solve loop and its SolveResult handling: the literal 'Constraint solver made no progress' appears at 6 code sites (engine_edit.rs ×2, engine_eval.rs ×4), and 'resolved via auto(free)' at 5. The leg differences between arms (journal vs no journal, resolved_params written or not, objective_provenance only on eval) live only in prose, so the doc has needed its own correction commits (56badf0b7c, 561d645fd6).

**Proposal:** Introduce one resolution write-back primitive (solve outcome to commits plus diagnostics plus resolved-id set), with the per-arm leg differences passed as explicit policy values, the same way CacheLeg does it for cell commits. Then shrink the roster to a pointer.

### R270 · fk-a401e42a7b49 · medium · filed:9142
`crates/reify-eval/src/engine_eval.rs` — comments, h13, h1

Prose is 45.3% of engine_eval.rs's production lines. Much of it is reviewer-answering prose, which belongs in commit messages or the task record: review-round and amendment narratives, 'MEASURED' results, rejected alternatives, and confessions such as 'the falsehood this comment carried until amendment round 2'. Positional coordinates have already drifted, e.g. 'engine_eval.rs:609-614', 'L3119', '~line 5270', '(`:472`)'. The prose has also produced a mis-stitched rustdoc: nondriving_joint_compile_spans' doc opens with detect_error_map_diagnostics' description and algorithm steps 1-3, and detect_error_map_diagnostics' doc begins at step 4. cell_eval_ctx.rs and Engine::cell_eval_ctx's docs describe a migration state that #5056/#5057 completed. A reader cannot tell from the file which prose is a current contract and which is history.

**Proposal:** Re-home review narratives and measurements to commit messages or task records. Keep at most a one-line contract per function, with a pointer to the PRD section for design rationale. Fix the mis-stitched detect_error_map_diagnostics/nondriving_joint_compile_spans docs mechanically. Ban positional line references in favour of symbol paths.

### R271 · fk-d44472dae647 · medium · filed:8866
`crates/reify-eval/src/engine_eval.rs::Engine.eval_cached` — h10

The arch section 9.1 panic boundary (catch_unwind around reify_expr::eval_expr, with the panic mapped to Freshness::Failed plus EventKind::Failed) is applied at exactly 2 of the cell-eval sites: the cold Let arms in evaluate_params_and_lets_unified and evaluate_let_bindings. eval_cached's Let branch evaluates the same expression with no boundary, and so do its Param default, the cold Param arm, the guarded-group, structural-query and self-datum post-passes, and all 14 eval_expr sites in engine_edit.rs (which has 0 non-test catch_unwind). eval_cached is the path reify-lsp calls on unchanged content (reify-lsp/src/diagnostics.rs). So an expression panic that the cold eval downgrades to a Failed cell escapes on the warm/LSP path.

**Proposal:** Move the boundary into the shared cell-eval step (the cell_eval_ctx plus commit seam), so every cell-eval site gets Failed-on-panic uniformly. Alternatively, make eval_expr's panic recovery a property of the context that cell_eval_ctx always sets.

### R272 · fk-76bdd62534fe · medium · filed:8735
`crates/reify-eval/src/engine_eval.rs::is_strict_connector_instance_auto` — h12, h11

The only marker of connector-synthesized sub-component instances is a name prefix. It is minted once as `format!("__connector_{}", ...)` in reify-compiler/src/connect.rs. It is recognised by three independent `starts_with("__connector_")` checks: connector_pin_if_determined and is_strict_connector_instance_auto in engine_eval.rs, and resolve_order.rs. Each repeats the literal, and none shares a const or a typed flag. SubComponentDecl's fields carry no origin marker. The instance itself is found by string-stripping "<template.name>." off ValueCellId.entity, which callers precompute and pass in as a `prefix: &str`.

**Proposal:** Add a typed `origin: SubOrigin::{Declared, Connector(index)}` to SubComponentDecl at the connect.rs mint, and have the three recognisers match on it.

### R273 · fk-9915c9230418 · medium · filed:8865
`crates/reify-eval/src/engine_eval.rs::post_solver_re_eval_guard_cells` — h11, h3, h1

Guarded-group member activation is spelled four times with different rules: Engine::eval's third-pass members loop, its near-identical else_members loop, post_solver_re_eval_guard_cells, and eval_guarded_group_param_cell. The third pass routes Param members through eval_guarded_group_param_cell, which honours and validates param_overrides. The post-solver pass, which re-runs whenever a solver is attached, re-evaluates every active Param member from default_expr and never consults param_overrides. Yet the comment at its call site says the pass is 'idempotent with the earlier pass for guards that don't depend on auto params'. Inactive Auto members are written (Undef, Auto) by the third pass but skipped by the post-solver pass. The third pass's Let and Auto arms bypass commit_cell_result entirely, with no cache or journal legs, while its Param arm commits all four legs. eval_cached sidesteps the whole question by falling back to a full eval() for any module with guarded groups (task 5240).

**Proposal:** One `activate_guarded_group(group, guard_value, phase)` that owns the per-kind active/inactive rule (Param via the override-aware path, Let, Auto) and commits through commit_cell_result. The cold third pass, the post-solver pass and a future warm path then all call it.

### R275 · fk-98754d80a67e · medium · open
`crates/reify-eval/src/engine_fixpoint.rs::BuildScheduler` — h3, h12, tests

The build-scheduler axis has a single source, BuildScheduler::from_env, read once at Engine construction (engine_admin.rs:279). Its effect is not given one mechanism. demand_scoped_unified_pass encodes LegacyMultiPass as `None` in an Option<UnifiedPassResult>, and that same `None` also means 'no eval_state'. Each build surface then tests the Option inline:

- build_with_geometry_output: 4 sites (4363 realization_read_cells, 4518 BuildStep walk, 4805 post-process gate, 754 cycle detection).
- tessellate_realizations: 2 sites.
- tessellate_snapshot: 2 sites.
- The constraint re-check compares the enum directly (5178).
- build_snapshot: 0 sites. It never consults the schedule.
- distance_between_placed: 0 sites.

The legacy arm was introduced as a 'one-release kill-switch' when the default flipped on 2026-06-23 (2a7c699849, task #4362). It is still live 110 days later with no retirement cite, and its survival is pinned by 26 files outside engine_fixpoint.rs, including the differential harnesses under reify-eval/tests/harness_cache. The canonical build_with_geometry_output h11 counts the per-surface knob axes in general; this finding is the scheduler axis's encoding and lifetime.

**Proposal:** Either retire LegacyMultiPass, as its one-release promise intended, and make the schedule non-optional, or give the scheduler one strategy value that each surface asks for its BuildStep sequence, separate from the 'no eval state' case.

### R276 · fk-fb8cf3e787b9 · medium · filed:9045
`crates/reify-eval/src/engine_purposes.rs::Engine` — h8, h7, h10, h5

Active-purpose state is spread across 5 parallel `HashMap`s on Engine, all keyed by the purpose-name string:
- active_purposes
- active_purpose_bindings
- active_objective_map
- active_purpose_let_cells
- active_tolerance_scope (derived)

compiled_purposes holds the definitions, looked up by linear name scan. The field docs say these are 'populated/cleared in lockstep', but the lockstep is kept by hand. The insert half is in `activate_purpose_constraints_with_bindings_inner` (a 272-line method), the remove half in `deactivate_purpose`, and two re-injection blocks in engine_eval.rs (around L5226 and L9570) clear active_purposes, active_objective_map and active_tolerance_scope. Neither of those blocks clears active_purpose_let_cells.

Activation is temporally coupled. The `_inner` call returns `bool`, and every caller must then call `rebuild_purpose_infrastructure()`; 4 caller pairs do this by hand. `deactivate_purpose` re-inlines the same rebuild (reverse_index, trace_map, rebuild_cone, then recompute_tolerance_scope) instead of calling it.

The docs on `activate_purpose` still describe task γ as pending ('Until task γ lands…'), but `activate_purpose_with_bindings` is the γ API and exists in the same file.

**Proposal:** Replace the maps with one `HashMap<PurposeName, ActivePurpose { constraints, bindings, objective, let_cells }>` owned by a `PurposeState` type. Its `activate`, `deactivate` and `reinject_all(&mut EvalState)` methods include the infrastructure rebuild, and active_tolerance_scope is derived from it on demand.

### R277 · fk-3e50419070e8 · medium · filed:12422
`crates/reify-eval/src/gating.rs` — h6, inv-sf-5, comments, kind:stub

gating.rs (has_non_final_inputs, unblocked_gated_nodes) has no production caller and is kept by two G-allow markers. Both cite async-recalc Phase A #5023, one 'whose completion transaction runs a propagate_freshness_only walk'. #5023's own text, amended under the 2026-10-12 S3 ruling (PRD dependency-invalidation-stratum §5.4), says the opposite: gating.rs and propagate_freshness_only are DELETED, and 'No freshness-only walk is part of Phase A's design'. The task that was to delete them, #8699, is cancelled. So the cited owner rules the module out, which makes the ownership vacuous. gating.rs is not on the hold list, but it imports the held crate::cache. Its only reader is tests/only_run_on_final_inputs_gating.rs, which reaches it through Engine::cache_store.

**Proposal:** Delete gating.rs and tests/only_run_on_final_inputs_gating.rs, as the #5023 amendment rules. If Leo wants to keep them, re-point the G-allows at a task whose design consumes them. Under the old-core hold principle, old-core-only scaffold is cancelled rather than kept.

### R278 · fk-15eacb7a74e9 · medium · open
`crates/reify-eval/src/geometry_ops.rs` — h14, h6, h9, kind:deep-read

After the split into args/, pose, query and kinematic, geometry_ops.rs still has 7,194 production lines (2,159 of them comment lines). They hold three subjects that share no private name, measured by cross-referencing every top-level fn/struct/const between line ranges:
- Op compile (compile_geometry_op through the lookup_* fn tables, about 3,000 lines).
- Topology-selector eval (about 3,180 lines, try_eval_topology_selector through cap_kind_translation; try_eval_topology_selector alone is 778 lines).
- The placement/surfacing walk (realization_is_aux through surface_subtree, about 630 lines).
No region references a symbol defined in another; the only hit is a doc-comment mention of surface_subtree. A split along these lines therefore has no heuristic-13 symptom: no reach-back, no cycle. The 28,358-line tests.rs mirrors the mix: 181 calls to compile_geometry_op, 91 to try_eval_topology_selector, and 39 to functions that now live in query.rs and kinematic.rs (try_eval_conformance_query 17, is_geometry_consumer_call 16, try_eval_kinematic_query 6). By heuristic 14's rule, moving code should have moved those tests into query/tests.rs and a kinematic test file.

**Proposal:** Move the selector-eval region into geometry_ops/selector.rs and the placement walk into geometry_ops/placement.rs, as siblings of query/pose/args. Each imports only args/ and the kept compile region, which is never imported back. Move the matching tests from geometry_ops/tests.rs into each new module's test file, together with the conformance/consumer/kinematic tests that belong to query and kinematic. Record the measurement in the commit.

### R279 · fk-e9536a3edbe7 · medium · filed:9046
`crates/reify-eval/src/lib.rs::TessellateResult` — h7, h5, h12

Several per-call outputs of Engine operations are not returned. They are left in long-lived Engine fields, read afterwards through last_* getters, or reconstructed by the consumer.

EvalResult, BuildResult and TessellateResult carry none of the dispatch attribution, the eval set, the demand-prune measurement or the set of realizations dispatched this pass.

The GUI reads them after the call at 6 sites:
- last_dispatch_count_by_realization at commands.rs 400 and 579. The 400 site is named `_post_refresh` with a comment that the suffix is 'load-bearing', because build_gui_state has already re-run tessellate and overwritten the tally.
- last_eval_set at commands.rs 587.
- last_demand_prune_measurement at engine.rs 1382 and 4276.
- last_substantive_value at engine.rs 5225.

last_demand_prune_measurement is written only by edit_param (engine_edit.rs:2989) and cleared nowhere. eval() resets last_eval_set (engine_eval.rs:6929) but not this field. So after a slider edit followed by a whole-file reload, which goes through check → eval on the same long-lived engine, build_gui_state surfaces the previous edit's prune record as current.

Where no getter exists, the GUI rebuilds the fact. surface_geometry_derived_cells derives 'which realizations ran this pass' by string-parsing mesh entity_path keys (parse_realization_key) as a proxy. Its own comment records the case where the proxy replays a stale value as Final, and says closing it 'needs reify-eval to report the dispatched-realization set on TessellateResult directly'.

**Proposal:** Return these as fields on the operation's result: dispatch_by_realization and dispatched_realizations on TessellateResult/BuildResult, and eval_set and demand_prune on the edit and eval results. Retire the last_* getters, or keep them only behind test-instrumentation. The GUI then builds its DTOs from the value its own call returned, and the mesh-key proxy is deleted.

### R281 · fk-e3a4feeeabf2 · medium · open
`crates/reify-eval/src/modal_ops.rs` — h9, inv-arch-1, h3, h14, kind:cross-module

Compute-target trampolines have two homes. elastic_static, buckling, form_find, fdm_slice and others live under compute_targets/, while modal_ops.rs, dynamics_ops.rs and trajectory_ops.rs sit at the crate's top level. compute_targets/mod.rs's registry reaches up to crate::modal_ops for 4 trampolines, and production modal_ops imports down into compute_targets::{modal_result, node_patch, point_support, result_topology, shift_diagnostics, stdlib_inputs}. That pair is the 2-module SCC {compute_targets, modal_ops} in scripts/module-scc-baseline.json; dynamics_ops and trajectory_ops import compute_targets only from tests. modal_ops.rs itself is 13,729 lines, with 4,080 production lines.

**Proposal:** Move modal_ops.rs under compute_targets/ (e.g. compute_targets/modal.rs, beside buckling.rs and modal_result.rs). That dissolves the SCC, and the same diff lowers the baseline row. Decide whether dynamics_ops and trajectory_ops join it, so that a trampoline has one home.

### R282 · fk-bcf3b25306f3 · medium · filed:6676
`crates/reify-eval/src/relate_solve.rs::solve_relate_scope_within` — inv-sf-3, h10, kind:critical-path

A relate scope with two or more `at auto` subs solves only the first one, and the others are placed at identity with no diagnostic. solve_relate_scope_within does `let Some(auto) = scope.auto_unknowns.first()` and builds one FrameUnknown, and solve_scopes sends every scope with a non-empty auto set to it. No production code reads auto_unknowns.len(), and no compiler check rejects a second auto sub in a grounded scope; the only multi-auto handling is trace_to_ground's float check. A second, grounded auto sub therefore gets no auto_pose_cell write. geometry_ops/pose.rs::eval_auto_sub_pose then takes its `_ => identity_pose_transform()` arm, whose comment lists only 'no relations, or a failed solve that already errored'. Relations on that sub enter the partition with its datum at its local identity frame. Multi-body solving is owned by #6676 (in-progress), but the `.first()` site cites no owner and emits no interim warning. Compare #9299, the interim coded warning for unconsumed seed params.

**Proposal:** Until #6676 lands, emit a coded Error (or Warning) at solve_relate_scope_within when auto_unknowns.len() > 1, naming the unsolved subs and citing #6676. Have eval_auto_sub_pose's fallback distinguish 'absent because no solve ran' from 'absent for a solved scope'. Delete the interim diagnostic in #6676's diff.

### R283 · fk-8188fcb77d66 · medium · open
`crates/reify-eval/src/resolve_order.rs::normalize_cell_id` — h12, h11, kind:string-identity

Instance paths are meaningful strings. `ValueCellId.entity` is a `String`. It is built by `format!("{}.{}[{}]", …)` at 13 sites in the compiler and eval, and by `MemberKey::path_segment` for keyed members, which writes `sub[<Debug-quoted key>]`.

It is then parsed ad hoc in at least 9 places in reify-eval production code:
- `strip_prefix` (engine_eval ×2, unfold)
- `starts_with` (unfold, tolerance_scope)
- `rsplit_once('.')` / `rsplit('.')` taking 'the last segment is the sub name' (geometry_ops, relate_solve)
- resolve_order's `strip_collection_indices`, which removes `[…]` with a character-level depth scanner

Two incompatible scopings coexist: structure-name-scoped template cells and instance-path-scoped cells. `normalize_cell_id` bridges them at every hop of the transitive walk. `build_instance_path_structure_map` re-walks the sub-component tree, 'mirroring structural_query.rs' (cited by line numbers), so that the bridge has a lookup table.

The `rsplit('.')` parsers cannot represent the grammar `path_segment` produces: a key containing '.' (for example `vents["a.b"]`) splits inside the quotes.

**Proposal:** Introduce a typed `InstancePath(Vec<PathSegment { sub: Name, index: Option<Index | Key> }>)` built at elaboration time. Have `ValueCellId` carry it, or a cheap interned handle to it, with Display used only at boundaries. Provide `structure_scope()` and `owning_sub()` as methods, replacing normalize_cell_id, strip_collection_indices and the rsplit parsers.

### R284 · fk-7d3117ccf8a7 · medium · filed:12409
`crates/reify-eval/src/selector_resolve.rs::region_query_capability` — kind:defect, h10, inv-sf-3, kind:deep-read

The fail-closed capability gate for selectors only gates selectors with one leaf. region_query_capability classifies a selector by its FIRST leaf only: nested helper first_leaf_query, which walks Union/Intersect to children.first() and Difference to `a`. realized_world.rs::resolve_selector_value_to_list then calls route_capability only for that class. So `union(faces_by_normal(b,…), mid_surface(b))` on a Mesh-realized body is classed BRepAndMesh and passes the gate, although its second leaf (ByRole) is BRepOnly. That ByRole leaf then resolves as an empty Ok: resolve_leaf's ByRole arm is a kernel-free filter of the attribute table. The empty-role guard does not fire either, because selector_is_attribute_role_leaf returns None for composites, so the union silently returns only the first leaf's faces. The same holds for created_by_feature / split_by_feature leaves, so the realized_world comment claiming the provenance branch and the gate are 'mutually exclusive — exactly one diagnostic fires' is true only for single-leaf selectors. The P0β scope note in resolve_selector_value_to_list covers only operands with different reprs, not leaves with different capabilities on one repr. It names #4812 (done), and a task-store search found no open owner for per-leaf gating. One test pins the first-leaf behaviour: selector_resolve/tests.rs::region_query_capability_composite_union_uses_first_leaf.

**Proposal:** Make region_query_capability fold over every leaf and return the most restrictive capability (BRepOnly over BRepAndMesh; None only if every leaf is Named). Gate against each leaf target's repr rather than first_leaf_target's alone. Then replace the first-leaf test with a mixed-capability union that must refuse on a Mesh repr. If per-leaf gating is deferred, file an owning task and cite it at the scope note.

### R285 · fk-ecc0b4fb9d6b · medium · filed:8908
`crates/reify-expr/src/analysis.rs::sample_safety_factor_at_point` — h11, comments

Each tensor-analysis wrapper kind's per-window kernel is written twice: once as a closure in analysis.rs's sample_*_at_point (pointwise sample()) and once in field_reductions.rs's project_*_sampled (min/max/argmin/argmax). A 60-line module doc in analysis.rs and two integration tests hold the copies together. The non-positive-yield policy for safety_factor already diverges across three paths: the stdlib builtin and sample() return a finite yield/vM for yield <= 0, while the reductions return Undef. So sample(sf, p) and max(sf) disagree on the same field.

**Proposal:** Hold a per-FieldSourceKind kernel table (window -> [f64; K], plus that kind's yield or validity policy) that both sample_tensor_grid_at_point and project_sampled_tensor_windows consume, so agreement holds by construction and the cross-file contract prose can be deleted.

### R286 · fk-1cb61d57c964 · medium · open
`crates/reify-expr/src/lib.rs` — h14, h13, h4, kind:deep-read

Heuristic 14 (no file too large), heuristic 13 (files make internal sense) and heuristic 4 (small function scopes). reify-expr lib.rs is 10,763 lines. Its production region (lines 1-5430) grew from about 4,865 lines at the previous review to 5,430, 38.3% of them comment lines. eval_expr alone is 912 lines. Measurement of one candidate partition: the value-arithmetic block from componentwise_binop through eval_cmp (lines ~4254-5412, about 1,160 lines) calls no function defined elsewhere in lib.rs (checked by script). Its helpers come from reify_core (checked_div, is_dimensionless), reify_ir (from_real_scalar, quaternion_is_finite), sanitize and kleene. The rest of lib.rs enters it through exactly 8 names: eval_add, eval_sub, eval_mul, eval_div, eval_mod, eval_pow, eval_comparison and negate_value. dual_eval.rs currently reaches back into the crate root for them (`crate::eval_add` … `crate::eval_mod` in its BinOp arm), which is the heuristic-13 reach-back symptom.

**Proposal:** Move the arithmetic block into a leaf module (for example `value_arith.rs`) that imports only reify_core, reify_ir, sanitize and kleene. lib.rs and dual_eval.rs then import it downward. This split passes heuristic 13 by the measurement above. Separately, give eval_expr's large arms the out-of-line treatment the file already uses for eval_index_access, because the 912-line function is what an agent must load to change any expression kind. Not held: reify-expr is kept code.

### R288 · fk-b5a7c7b12d88 · medium · filed:12428
`crates/reify-expr/src/lib.rs::eval_index_access` — inv-sf-1, h10, kind:deep-read, kind:convention

An out-of-range list index, a negative index, and a missing map key all evaluate to Value::Undef with no recorded cause. The arms are `items.get(i).cloned().unwrap_or(Value::Undef)`, `if *i < 0 { return Value::Undef }` and `entries.get(key).cloned().unwrap_or(Value::Undef)`, and none calls push_op_contract_failure. Probe: with `param n : Int = 5`, `let xs = [1,2,3]`, `let y = xs[n]` and `let z = 1 / 0`, `reify eval` prints `W.y = undef` with no note and `W.z = undef` with `note: W.z is undef (because: op contract failed (OpContractViolation))`, and exits 0. These are root undefs with every input determined, the case INV-SF-1 (undef-has-provenance) requires to carry a cause. The briefing's 'errors must be noisy' convention forbids unwrap_or(Value::Undef). The sibling out-of-range paths are treated inconsistently: a sampled-field out-of-bounds sample warns (W_FIELD_OUT_OF_BOUNDS), while eval_method_call's `.x/.y/.z` on a short Tensor is silent the same way. tests/collection_eval_tests.rs::eval_index_access_list_out_of_bounds pins only the Undef value.

**Proposal:** Record an op-contract cause at each arm, preferably under a dedicated DiagnosticCode (for example IndexOutOfRange naming the index and the length or the key) so the CLI note says why. Do the same in eval_method_call's component accessors. Extend the existing out-of-bounds test to assert the recorded cause through with_undef_cause_sink.

### R289 · fk-a72f4510f36b · medium · filed:8909
`crates/reify-expr/src/lib.rs::eval_solve_load_cases` — h11, h6, h9, h10

The stdlib function solve_load_cases has four implementations spread across four crates: a placeholder .ri body (fea_multi_case.ri, two overloads), the @optimized trampoline reify-eval/compute_targets/multi_case.rs, a name-intercept fallback in reify-expr (eval_solve_load_cases, resolve_load_case_options, invoke_solve_elastic_static) and a permanent Undef stub in reify-stdlib fea.rs. reify-expr is described as a 'pure recursive evaluator', yet it reads LoadCase fields by string ('name', 'loads', 'supports', 'options', 'cases'). It repeats the empty-cases and duplicate-name diagnostics that multi_case.rs also emits, and multi_case.rs says it 'mirrors resolve_load_case_options in crates/reify-expr/src/lib.rs'. invoke_solve_elastic_static finds 'solve_elastic_static' by name and arity only. It evaluates the contract body, bypassing @optimized dispatch, and on ANY Undef it returns a field-less stub ElasticResult. Its own comment labels this a KNOWN LIMITATION that masks genuine solve failures. The intercept gates on arity 5|6 only, so the 3|4-arity body:Solid overload is never intercepted.

**Proposal:** Give the per-case semantics one home, in reify-eval next to the trampoline, and have reify-expr route nested calls through the existing compute_dispatch hook instead of re-implementing the driver. Then delete the stub-on-any-Undef fallback.

### R290 · fk-42181a362efb · medium · filed:12428
`crates/reify-expr/src/lib.rs::evalcontext` — h10

EvalContext is an optional-capability builder where every missing capability degrades silently: missing determinacy -> silent Undef, missing diagnostics sink -> warnings dropped; the 'MUST keep .with_determinacy and .with_runtime_diagnostics' invariant was enforced by a doc comment. INV-EVAL-2 proposed a required-args constructor (CellEvalCtx).

**Proposal:** -

### R291 · fk-561a5a490532 · medium · filed:8907
`crates/reify-expr/src/lib.rs::sample_field_at` — h12, h1, h10

Value::Field stores its payload in a slot named `lambda: Arc<Value>`, and what the slot holds depends on `source`. For Restricted and Composed it is a positional 2-element List. For SafetyFactor it is List[field, yield]. For AsPrintedZones it is a 7-element List whose third item is itself a positional 7-number List [walls, top_bottom_layers, layer_height, line_width, bx, by, bz]. The only contract is a doc table on reify_ir::Value::Field. sample_field_at and sample_as_printed_zones decode the payload by index (`items.len() == 7`, p[0]..p[6]) and return Undef on any shape mismatch. Two producers, as_printed_material.rs and as_printed_material_r0.rs, each hand-pack the same 7+7 layout. The doc table has already drifted from the code: it says Imported stores Value::Undef, but sample_field_at samples Imported fields as Value::SampledField.

**Proposal:** Replace the positional payloads with typed variants, e.g. `enum FieldPayload { Lambda(..), Sampled(SampledField), Composed{outer, inner}, Restricted{inner, region}, AsPrintedZones(ZonePayload) }`, built and decoded through one constructor, so the layout lives in the type.

### R293 · fk-0d08d7a5c152 · medium · filed:8971
`crates/reify-ir/src/geometry/mesh.rs::ValidatedMesh` — h10, h9

The mesh contract (INV-GEO-1) has one checking body behind four public entry points (validate, into_validated, check_mesh_contract, check_mesh_contract_welded) and two proof newtypes (ValidatedMesh, WeldRemap), but no consumer requires the proof. All 6 Mesh-consuming GeometryKernel methods take a raw &Mesh, and ValidatedMesh appears in zero signatures outside geometry.rs. Enforcement therefore depends on each wiring site remembering to call a validator. Today three sites do: the engine_build conversion handoff (tessellate source only), the Manifold ingest, and the gmsh preflight. OpenVDB's ingest_mesh_at_resolution re-implements a partial IndexValid length check by hand. Both production callers of `validate` discard the minted witness. Because validate clones the whole mesh to mint the witness, both pay a full Mesh clone for nothing. One of them sits on the BRep->Mesh conversion hot path, which validate's own doc says to avoid. into_validated and check_mesh_contract have zero production callers. The checking body itself is one 343-line function (check_contract) that runs five obligation passes in sequence.

**Proposal:** Make the witness load-bearing. Have the Mesh-consuming trait methods (or a validating front door at the dispatcher) take &ValidatedMesh, so a kernel cannot be handed an unchecked mesh. Collapse the four entry points to the borrowing check plus the by-value mint. Split check_contract into one function per obligation so a new obligation is a new function, not an edit inside a 343-line body.

### R294 · fk-ca18efb401d3 · medium · filed:9140
`crates/reify-ir/src/geometry/op.rs::GEOMETRY_OP_DESCRIPTORS` — comments, h1, h11

Comments in geometry.rs's production region (59% comment lines) record task-progress facts that later commits have made false, and the worst of them invert the point of truth. (1) GEOMETRY_OP_DESCRIPTORS' doc says it covers 'all 49 GeometryOp variants' (there are 55 rows and 55 variants). It also says its operation/parent_role columns are an 'unverified copy until L2 rewires geometry_op_to_operation and parent_handles_for_op … cross-check against the source functions when modifying either'. L2 has landed (7e0f2e0e5b, 4cdda71204): both functions now read this table. (2) ParentRole's doc still says 'see parent_handles_for_op for the authoritative source'. (3) FeatureId::content_hash_bytes is `#[allow(dead_code)]` with a comment that its only caller is the golden test; value.rs:2074 calls it in production. (4) TopologyAttributeTable::lookup_result_face says its production caller (#4263) 'has not landed yet'; reify-kernel-manifold kernel.rs:1211 calls it. (5) A `G-allow` marker on capability_kind cites task #3623 as done. Fix history on the file confirms the cost: 19 of 87 non-merge commits since 2026-07-06 are prose maintenance.

**Proposal:** Delete the drift and progress narration: the table is authoritative, ParentRole is defined by the table, remove the stale dead_code allow and the not-landed notes. Keep task-progress facts (what has or hasn't landed, counts) out of code comments; they belong in the commit or task record.

### R295 · fk-46b383c3f7e2 · medium · filed:8983
`crates/reify-ir/src/geometry/op.rs::GeometryOp` — h3, h12, h11

GeometryOp handles 'where a numeric quantity is decoded and unit-checked' two ways. 27 variants carry their numbers as untyped `Value` (47 Value fields): Box, Cylinder, Fillet, Extrude, Shell, the profiles and others. The kernel extracts f64 from these and runs a warn-only LENGTH tripwire. 10 variants carry pre-extracted `f64` / `[f64; 3]`: Translate, Rotate, Scale, RotateAround, ScaleNonUniform, Revolve, LineSegment, Arc, Helix, Surface. For those, only the eval-layer gate applies and the kernel tripwire cannot see them. The tripwire is duplicated per kernel. reify-ir's kernel_validation.rs defines `define_kernel_length_extract!` and documents that 'before this existed the two bodies were copy-pasted', yet the macro has zero invocations. reify-kernel-occt/src/lib.rs::extract_length_f64 and reify-kernel-fidget/src/kernel.rs::extract_length_f64 are still hand-copied bodies that differ only in the tracing target. The macro arrived in a 'chore: save WIP before requeue rebase' commit (702c4605e6).

**Proposal:** Pick one decode point for quantity fields. Either carry a typed length/angle newtype in GeometryOp, built only through the eval-layer gate, so kernels receive SI f64 they cannot misread, or keep Value everywhere and route all kernels through the one macro. In the short term, invoke define_kernel_length_extract! in both kernels and delete the copies.

### R296 · fk-085a2b5984d3 · medium · filed:8979
`crates/reify-ir/src/geometry/query.rs::GeometryQuery` — h12, h11

GeometryKernel::query returns an untyped `Value` for all 35 GeometryQuery variants. Each reply's shape (Value::Real / Bool / List of Int / String) is specified only in variant doc prose, 34 such statements, and each consumer re-decodes it. FaceSurfaceKind and EdgeCurveKind show the cost most clearly. reify-ir already defines both typed enums, yet the OCCT kernel returns them as `Value::String` straight from the C++ FFI (occt lib.rs:4160). reify-eval then re-parses the string through try_from_str at three production sites: selector_vocabulary_v2.rs (errors on unknown names), feature_datum.rs:410 (silently ignores parse failures), and geometry_ops.rs (user-argument parsing). Each nine-name vocabulary is written out in four places: the occt_wrapper.cpp switch, try_from_str, the hard-coded 'expected one of Plane/Cylinder/…' literal in geometry_ops.rs, and the test-support mock.

**Proposal:** Parse at the boundary. Add typed reply variants (e.g. Value::SurfaceKind(FaceSurfaceKind), or a typed `QueryReply` enum keyed by query) and decode the FFI string once inside the OCCT kernel. Derive the diagnostic name list from the enum (strum EnumIter) instead of a literal.

### R297 · fk-08aa3fff3378 · medium · filed:8982
`crates/reify-ir/src/kernel_validation.rs::check_length_field` — h11, comments, h1

reify-ir has two sibling modules that each classify a Value against an expected LENGTH dimension and render an 'X expects Length, got Y' message, with separate predicates and separate label tables. kernel_validation::check_length_field uses got_label/value_variant_name ('Scalar<Length>', 'Point', ...). arg_acceptance::accept_arg(&v, &length_spec()) uses value_short_label ('Length Scalar', 'unknown'). kernel_validation's docs justify the fork by saying 'arg_acceptance lives in reify-eval and the adapter -> eval dependency direction is deliberately inverted ... so the code cannot be shared'. That has been false since task 5791 (done): arg_acceptance's own module doc records its move into reify-ir, the same crate. The same doc block cites `geometry_ops.rs:482/:523`, but the functions now sit at 615/839.

**Proposal:** Express the tripwire as `accept_arg(v, &spec)` plus a kernel-flavoured formatter that takes the ArgSpec, and unify the label table into one function used by both modules. Delete the false rationale paragraph.

### R298 · fk-12dd3c1fdcc3 · medium · filed:8934
`crates/reify-ir/src/value/value_type.rs::StructureInstanceData` — h12, h10

StructureInstanceData keeps engine metadata inside its public user-field map under reserved string keys: MATERIALIZED_ANNOTATIONS_KEY = "@@materialized_annotations" (a nested Value::Map keyed by Value::String) and SOURCE_SPAN_KEY = "@@source_span" (a SourceSpan encoded as Value::List[Int, Int] and decoded back with `as u32` casts). The rule that these entries are not fields is enforced by a private filter, user_fields(), which compares keys against both constants. It is called at 9 sites in value.rs (content hash, PartialEq, Ord, Display). But `fields` is `pub`, and production code outside value.rs iterates it directly with no filter, e.g. reify-eval tolerance_combine.rs:533 and engine_build.rs:13170. The exclusion invariant therefore holds only for code that knows about the filter.

**Proposal:** Move the overlays out of `fields` into typed fields on StructureInstanceData (e.g. `annotations: BTreeMap<String, BTreeMap<String, Value>>`, `source_span: Option<SourceSpan>`), left out of Eq/Ord/hash by construction. Then `fields` holds only user members and user_fields() disappears.

### R300 · fk-e66864694c93 · medium · open
`crates/reify-syntax/src/ts_parser.rs` — h14, h4, h9

ts_parser.rs is 5,564 lines (production 5,562; tests moved to ts_parser/tests.rs), down from 8,947 at the last review. Six submodules were split out cleanly: diag, scope, member_list, fault_diagnosis, detached_unit, unit_exponent. Each imports only reify_ast/reify_core/siblings, not the parent, so they pass h13. Measurement of what remains: three `impl Lowering` blocks. The expression block (EXPR_LOWERERS through decode_string_escapes, about 1,500 lines, 38 methods) has 0 `&mut self` methods and reads only self.errors (DiagSink, interior-mutable), self.scope and self.source. The type-expression lowerers (lower_type_expr_node, lower_qualified_type, lower_type_args_from_node, …) are `&self` too. The ~21 `&mut self` methods are the declaration/member lowerers, and they need `&mut` mainly to go through lower_guarded. A split of the leaf layer is therefore a downward layer, not an h13 satellite: a `LeafLowering<'a> { errors: &DiagSink, scope: &FileScope, source }` type in its own module would define the expression and type lowerers, and Lowering would hold one and call down without the leaf module ever importing ts_parser. The largest functions in the remaining file are lower_sub (356 lines, mostly prose about four arms; see the SubDecl finding), lower_sub_derivation (130) and diagnose_error_node (124, about half comment).

**Proposal:** Move the &self-only expression and type lowering into ts_parser/expr.rs and ts_parser/type_expr.rs over an explicit context struct (errors, scope, source), with Lowering calling down. Record the partition and the 'no upward import' check in the commit message. Combined with the SubDecl sum type, lower_sub would shrink to one dispatch over the arms.

### R301 · fk-27509addba1f · medium · filed:12405
`crates/reify-syntax/src/ts_parser.rs::Lowering.lower_type_args_from_node` — kind:defect, kind:convention, h1, inv-sf-7

A numeric type argument is lowered with `let value: u32 = text.parse().unwrap_or(0);`. Grammar `type_arg_list` admits any `number_literal`, whose token accepts `2.5`, `1e2` and `1_000`. Every one of those, and any value over u32::MAX, becomes `TypeExprKind::IntegerLiteral(0)` with no diagnostic. The comment beside it says 'type-resolution surfaces a diagnostic for non-integer / out-of-range type arguments', but reify-compiler type_resolution::expect_integer_literal_type_arg only checks the variant (`IntegerLiteral(n) => Some(*n as usize)`) and passes 0 into the Tensor/Matrix slot. I found no zero or range check in type_resolution.rs. So `Matrix<2.5, 3, Real>` reaches resolution as `Matrix<0, 3, Real>`. This is the default-on-error pattern the briefing forbids, and the comment is wrong. Not confirmed at runtime: no build was run under the read-only brief.

**Proposal:** In the lowering, refuse a type-argument number_literal that is not a plain decimal u32 with a ParseError naming the literal, and remove the unwrap_or(0) and the incorrect comment. Alternatively, carry the raw text in the AST and let expect_integer_literal_type_arg diagnose it. Either way, add a lowering test for `Matrix<2.5, 3, Real>`.

### R302 · fk-7bfef234d79e · medium · filed:12427
`crates/reify-test-support/src/mocks.rs` — tests

59 impl GeometryKernel existed (5 real, ~45 bespoke test mocks) while real-output cross-kernel tests numbered exactly two files; real-vs-mock divergence was architecturally induced. reify-kernel-conformance now exists (916 lines) — verify it instantiates one shared contract suite for real AND stub kernels and how many bespoke mocks remain.

**Proposal:** -

### R304 · fk-d149797f802f · medium · open
`tree-sitter-reify/tests/build_logic_tests.rs` — tests, h11, h14

The file's module doc records that #6992 shipped because the tests exercised a hand-copied replica of build.rs. Four replicas remain: content_hash, stamp_write, verify_outputs, run_with_timeout. Two already differ from build.rs. The replica verify_outputs returns Result<(), String> with a different message, while build.rs's verify_outputs panics with an extra 'Check tree-sitter CLI version.' sentence. The replica run_with_timeout omits build.rs's stdout(Stdio::null())/stderr(Stdio::inherit()) configuration. Tests such as test_all_three_outputs_verified and test_subprocess_timeout_kills_hung_process therefore pin a copy, not the code cargo runs. build_support.rs already exists as the shared include!, so the mechanism to share is in place. The file is also 2,444 lines, and half of it (lines 771-1985) is tests whose subject is this file's own source text.

**Proposal:** Move content_hash, stamp_write, verify_outputs and run_with_timeout into build_support.rs, the include! shared by build.rs and the test target, and delete the replicas. The h14 partition for the rest is recorded in h14_measurements.

### R305 · fk-e2a1b29b16d6 · medium · filed:12426
`crates/reify-audit/src/bin/reify-audit.rs::DETECTORS` — inv-nothing-vacuous-and-unowned, kind:critical-path, h10

An empty task corpus is refused or breadcrumbed only for PPRDSTATUS and POLDCORE (`refuses_empty_task_corpus: true`). P1, P2 and P5 are the default sweep's corpus detectors and carry key scenarios 1 and 2, and their rows set it to false. A default sweep (or `--pattern P1,P5`) whose live get_tasks returns an empty corpus therefore runs all three over nothing and emits no breadcrumb. p5_phantom_done::live_path_run_unexamined returns None for an empty sweep. The run exits 0 with an empty array. That is the same vacuous clean that run_detector's 'NOT a clean bill of health' breadcrumb and task_corpus_only_run_set exist to prevent (umbrella invariant nothing-vacuous-and-unowned; heuristic 10, applied uniformly). project_key keys the corpus on the canonicalised --project-root, and cli-invocation.md's own empty-corpus row tells the operator to 'confirm fused-memory actually holds tasks for this --project-root'. So the trigger is a realistic mis-rooted run, not a hypothetical.

**Proposal:** Set refuses_empty_task_corpus for the P1, P2 and P5 rows, or derive it from Check::Corpus, so every corpus detector reports an empty corpus the same way: a breadcrumb in a mixed run, and a 125 refusal when every selected detector needs the corpus. Add a CLI test that runs the default sweep over an empty --tasks-file.

### R306 · fk-98af17d723cf · medium · open
`crates/reify-audit/src/bin/reify-audit.rs::dispatch` — h9, kind:deep-read, h14, tests

The binary target is 3,136 lines: 1,490 production plus 1,645 in-file tests. It holds the run's policy, not just argv handling: DETECTORS, Detector/Check/JcodemunchUse, RunSet, DetectorOutput, dispatch/run_detector, the degradation reporters, bind_jcodemunch and the index-freshness gate, the task loaders and the exit-code rules. Because a bin target cannot be imported, that policy can be tested only in-file (84 #[test]s) or by spawning the binary (tests/cli.rs 3,288 lines plus cli_freshness_gate.rs, cli_http_loader.rs, cli_wire_identity.rs and others) (heuristic 9, deep modules with appropriate layering; heuristic 14). The baseline generators re-derive pieces of it. ptodo-baseline-gen builds its own StatusSource and calls task_rows::tasks_db_degraded to decide `tasks_db=absent|present`, and it has its own argv loop, whose `--help` exits 2 where reify-audit's exits 0.

**Proposal:** Move run orchestration (DETECTORS through dispatch, the degradation reporting, seam binding and the exit-code mapping) into a library module with a pure entry, e.g. run(Args, seams) -> (findings, exit class). The bin keeps argv parsing and I/O, and the CLI tests that only assert dispatch logic move onto the library seam. The generators reuse the same entry for their status-source and degradation decisions.

### R308 · fk-cb0ed9e79ca7 · medium · filed:12426
`crates/reify-audit/src/fused_memory_client.rs::FusedMemoryClient` — h11, kind:cross-module, inv-nothing-vacuous-and-unowned

The crate holds two hand-written sync MCP streamable-HTTP clients that share only mcp_wire::decode_body and mcp_handshake::check_initialize_response (heuristic 11, SPOT). FusedMemoryClient and JcodemunchClient each define their own initialize, next_id, post (or post_raw), call_tool, PROTOCOL_VERSION = "2024-11-05", HTTP timeout constant and a separate `LoadError` enum of the same name. They differ in session semantics. FusedMemoryClient mints its own session id (random_hex_32 read from /dev/urandom with an LCG fallback). JcodemunchClient relies on the server-assigned Mcp-Session-Id, and its header records that a client-minted id gets '404 Invalid or expired session ID' from a live serve. It then says the fused-memory divergence 'belongs to its own task', with no task cited. That is an owner-promise with no owner, the vacuous-and-unowned state the umbrella invariant bans. A fix to the transport (timeouts, redirect handling, session handling) has to be made twice.

**Proposal:** Extract one McpHttpSession (handshake, server-assigned session id, POST, tool call, one error type) that both clients wrap, keeping only tool-specific decoding in each. Until then, cite a live task for the session-id divergence or delete the promise.

### R309 · fk-a40a16248da8 · medium · filed:12426
`crates/reify-audit/src/fused_memory_client.rs::task_metadata_from_wire` — h10, kind:stub, kind:convention

The production fused-memory to TaskMetadata adapter applies silent default-on-error, which the briefing's 'Errors must be noisy' convention forbids (heuristic 10). A malformed `metadata.done_provenance` (e.g. a non-string `commit`) becomes None via `serde_json::from_value(...).ok()`. P1 then skips the task, P5's sweep takes its provenance-less guard A1 and returns None, and P2 takes the live-branch route, all with no record. A non-string `metadata.files` entry is dropped by filter_map, so P5 corroborates a shorter claim. A missing `status` becomes "". collect_tasks_recursive drops a row with no usable `id` without a breadcrumb. The doc comment calls these 'sensible defaults' that keep 'detector inputs well-typed'. They also make a corrupt task record indistinguishable from a clean, legacy one on key scenario 2 (P5 phantom-done).

**Proposal:** Make the adapter return a per-row decode outcome and surface every coerced or dropped field. Either emit one run-level Low finding listing the task ids and fields that did not decode, or emit a breadcrumb per row, mirroring jcodemunch_client::dropped_rows_diagnostic. Keep the row-level tolerance so one bad row does not fail the corpus.

### R310 · fk-a85c2a71c756 · medium · filed:12426
`crates/reify-audit/src/git_ops.rs::GitOps` — h10, h3, h12

Of GitOps's 12 questions, 9 collapse 'git failed' into an answer (empty Vec, `false`, or `None`) with no fallible variant. Only log_grep, is_gitignored and path_tracked_on have `try_` twins, and the trait doc leaves it to each caller to know when the collapse is unsafe. `ls_files()` is among the collapsed nine, so its 7 consumers each re-decide 'enumeration failed' from emptiness, in four different ways:
- PDOCCOVER: DegenerateInputs, a High `census-empty:` finding.
- PDIAG: `pdiag-census-empty` High, but only when the baseline has rows.
- PTODO: exposes ScanStats.files_scanned for the infra test's floor and otherwise reports clean.
- PDSSENTINEL, PCITE and PPRDSTATUS: silently report clean.
- PDCHECK: reads an empty tracked set as 'every path absent' and stays quiet only because the following `last_commit_for_path` call also fails.
The P5 sweep's High verdict in check_one is likewise built on the infallible `path_tracked_on` and `task_referencing_commits`, whereas the pre-done gate routes the same failures into a Low advisory.

**Proposal:** Add `try_ls_files() -> Result<Vec<String>, String>`, or return a `TrackedFiles` value that cannot be constructed from a failure, and give the remaining collapsed questions try_ forms. Then implement 'degenerate enumeration' once, for example as a crate-level finding emitted by the dispatcher, instead of once per detector.

### R311 · fk-c9e54d3b8a29 · medium · open
`crates/reify-audit/src/jcodemunch_client.rs` — h14, kind:deep-read, h6

jcodemunch_client.rs is 4,282 lines, the largest file in the crate and twice the 2,000-line alarm (heuristic 14). It is 1,569 production lines (40% comment lines) plus a 2,712-line in-file test module. The production region holds four separable purposes (heuristic 6). First, the MUNCH/1 columnar codec (munch_decode, parse_tables_decl, split_munch_row, expand_ref, coerce_value). Second, the per-tool wire adapters (dead_symbols_from_wire, changed_symbols_from_wire, find_references_from_wire). Third, a working-tree reader that decides declaration suppression (read_source_lines_for_enrichment, enrich_suppression_flags, extract_suppression, the stale-decl-line diagnostics), which uses source_shape's G-allow and cfg grammar. Fourth, the MCP transport (JcodemunchClient) and RealJCodemunchOps. Measured partition: the codec imports nothing from the rest of the file; the enrichment block imports only source_shape and the ChangedSymbol/DeclSuppression types from jcodemunch_ops; the transport imports mcp_handshake and mcp_wire. No candidate needs a reach-back into the others, so each split file would pass heuristic 13. The header is also stale: it says MockJCodemunchOps 'lives in lib.rs', but it lives in jcodemunch_ops.rs.

**Proposal:** Split into jcodemunch_client/munch.rs (codec plus its tests), jcodemunch_client/wire.rs (adapters), a suppression-enrichment module beside source_shape (it answers a source-shape question, not a client one), and keep the transport plus RealJCodemunchOps in the parent. Move each block's tests with it.

### R312 · fk-ad4d7f0f45fe · medium · open
`crates/reify-audit/src/jcodemunch_ops.rs::JCodemunchOps.find_references` — h10, h3

The JCodemunchOps failure semantics are split (heuristic 10, uniformly enforced invariants; heuristic 3, one mechanism per axis).
- get_changed_symbols returns Result<_, JCodemunchCallFailed>, and P1/H2 turn an Err into a Low *Unexamined finding.
- The other four methods return bare Vecs. In RealJCodemunchOps each failed call_tool is logged to stderr and answered with `Vec::new()`.
- For find_references that empty answer means 'no callers'. On the P1 key-scenario path, a transient jcodemunch failure (timeout, reset, error envelope) after a successful get_changed_symbols becomes a P1ProducerOrphan false positive: Medium past grace, so the skill auto-files a task.
- A `None` decode (no table carried references) also returns empty.
- get_dead_code, get_untested_symbols and get_layer_violations fail soft to 'clean' in the same way (PDEAD, PUNTESTED and PLAYER are Low-only).
- S24 δ makes only GitOps fallible; the jcodemunch trait is outside it.

**Proposal:** -

### R313 · fk-4b3fed726e4c · medium · filed:12426
`crates/reify-audit/src/p2_consumer_stub.rs::AddedLineSource::added_lines` — h10, kind:deep-read, h3

The GitOps trait is now fallible on every method (the carried finding's premise is fixed at the trait), but several callers collapse Err straight back into a clean answer. So a git failure turns into zero findings and exit 0, with only RealGitOps::run_warned's stderr line (heuristic 10, uniformly enforced; heuristic 3). In P2, AddedLineSource::added_lines maps Err to `unwrap_or_default()` ('Lines git did not return carry no stub'), AddedLineSource::resolve maps an is_ancestor Err to MainlineScan, and MainlineCopy::read maps a file_lines_on Err to empty. In task_rows, PathHistory::resolve maps last_commit_for_path and rename_target_for_path Err to `unwrap_or(None)`, which reads as 'never existed, to-be-created', so it is not a finding. That rule serves both PTODO's inverse lane and PDCHECK, which still report DbUse::Read. Meanwhile P1 (P1TaskUnexamined), P5 H2 (P5LivePathUnexamined), P5 corroboration (Low 'uncorroborated') and the Tree dispatcher (High Kind::Unexamined) all record an unanswered question as a finding. So whether a git failure shows up in the findings JSON depends on which detector hit it.

**Proposal:** Give the GitOps-reading lanes the same 'unexamined' outcome the jcodemunch lanes have. P2 emits one per-task Unexamined finding naming the paths git did not answer. PathHistory::resolve returns Result, and the inverse lane and PDCHECK report the unanswered cites as unexamined (or DbUse-style degraded) rather than as clean.

### R319 · fk-843b5a64fd07 · medium · open
`crates/reify-audit/tests/new_orphans_2026_06_09_g_allow.rs` — tests, kind:coverage, h6, h11, comments

reify-audit's test suite hosts dated, per-batch pin files: new_orphans_2026_05_16/05_30/06_02/06_09_g_allow.rs, engine_seam_orphans_g_allow.rs, engine_seam_g_allow_cites_live.rs, unmasked_orphans_g_allow.rs and reify_git_env_g_allow.rs, about 2,000 lines in all. They assert that named `pub fn`s in other crates (36 distinct crates/... paths) are classified 'allowed' by scripts/audit-orphan-producers.sh, a bash scanner, not by reify-audit code (heuristic 6: the crate's suite tests other crates and a script). The fact 'this symbol is an intentional orphan' then lives twice: in the `// G-allow:` marker and in the pin row (heuristic 11). The cost is measured. Since 2026-10-01, at least 10 commits from tasks working in other crates (8748, 8931, 8933, 9221, 9290, 8876) had to edit these files, among them reify-eval geometry_ops extractions and reify-ir module moves. Pinned rows include files on the old-core hold list (crates/reify-eval/src/engine_admin.rs), so held work drags reify-audit edits with it. The 06_09 file also carries a multi-paragraph 'Materialized collision: reset' measurement-and-defence essay, which is reviewer-answering prose under the Comments stance.

**Proposal:** Retire the dated pin files. The G-allow marker is the single truth, and PTODO's G-allow lane already gates its owner cite, so a per-symbol pin is redundant. If a pin must stay, move it to the subject crate's own tests beside the symbol, and move the essay into the commit or task record.

### R320 · fk-2ec6ef96fa1c · medium · filed:12429
`slug:extract-but-abandon-at-3-of-n-sites` — h11

Every subsystem showed the same shape: a correct helper is extracted and adopted at 3 of N sites, leaving N-3 inline copies that drift (cell_eval_ctx 4/72, journal helper 5/56, emit quintet 5/6, signatures_common half-finished dedup). The systemic cost is that an extraction without an adoption sweep plus a guard against new inline copies does not remove the next-change cost; it adds a second convention.

**Proposal:** -

### R321 · fk-d668027f44f2 · medium · filed:8821
`slug:invariant-registry-status-not-derived-from-enforcement` — h11, h10, comments

Each invariant's status is a hand-kept cell in two registries, docs/invariants.md and docs/legibility/design-invariants.md. Nothing links a row to the code that enforces it, and both registries have drifted in both directions. Eight of the 13 rows in docs/invariants.md marked `proposed` already have their named mechanism in the tree:
- INV-EVAL-1: cell_commit.rs commit_cell_result and CacheLeg.
- INV-EVAL-2: cell_eval_ctx.rs.
- INV-EVAL-3: detectors.rs DetectorRegistry and NodeCache.diagnostics.
- INV-EVAL-4: cache_divergence.rs and harness_cache/snapshot_cache_divergence_gate.rs.
- INV-EVAL-5: invariants.rs check_no_stale_undef.
- INV-FEA-2: the catch_unwind at engine_compute.rs:276.
- INV-FEA-3: tests/infra/test_nan_safe_ordering_guard_wired.sh.
- INV-GUI-1: the gui_state! macro, which by its own doc makes an unclassified field fail to compile, i.e. type-enforced.

Rows marked enforced misdescribe their mechanism:
- INV-GEO-4 says the stub arm is instantiated and the has_occt real arm is 'not yet wired'. The reverse is true: the real arm has been instantiated at reify-kernel-occt lib.rs:14385 since ca22b761d8 (2026-07-10). The stub arm only compiles where OCCT is absent, which the gate makes fatal.
- INV-COMP-2 reads 'registered in exactly one place … enforced(test)', but the test it relies on (reify-eval registry_drift_tests.rs) opens by stating that a name is registered in '>= 7 places'. It checks cross-crate agreement, and only for the geometry and selector families.

The design-invariants census table has the same problem:
- PPRDSTATUS is listed as 'chartered', yet reify-audit's bin dispatches it.
- PCITE and PDCHECK ship in the bin with no census row, although the doc requires 'a census row in the same change'.
- INV-PD-1 and INV-PD-2 name `reify-audit --pattern PDROP` / `PVAC` as their enforcement in the present tense; neither pattern exists.

INV-META-1 ('flip status in the same change') is itself `proposed` and has no checker. The last registry edit, 32f1c3e160 'put INV-GUI-2's registry status back in agreement with reality', was a manual repair of exactly this drift.

**Proposal:** Give each row a machine-checkable enforcement pointer (a symbol path or test path) and add one reify-audit pattern or infra test, the INV-META-1 checker, that fails when an `enforced` row's pointer does not resolve, or when a `proposed` row's pointer already does. The census table and the bin's pattern list should derive from one detector registry.

### R322 · fk-014afc5b1296 · medium · open
`crates/reify-cli/src/cmd/build.rs::cmd_build` — h11, h3, kind:cross-module, kind:defect

Each subcommand's flag set is written three times with no link between the copies: the *_USAGE literal in help.rs, the SubcommandHelp FlagHelp table in help.rs (build's lists only --verbose and --cfg, not -o or --out-dir), and a hand-rolled parse loop in cmd/<name>.rs. The loops disagree on the CLI's own stated rule that 'a typo fails loud' (cmd_check's comment). cmd_build has no loop at all. It detects --verbose with `args.iter().any(..)`, takes the first non-dash token as the file, and silently ignores any other `-`/`--` token and any extra positional. So `reify build f.ri --verbos` and `reify build f.ri --strict` both run a normal build and exit 0. cmd_check rejects unknown `--` flags but silently drops a second positional (`if file.is_none() { file = Some(a) }`), so `reify check a.ri b.ri` checks only a.ri. cmd_eval, cmd_report and cmd_doc reject both. The harness has unknown-flag tests for doc, explain, report and gui, none for build.

**Proposal:** Declare each subcommand's flags once, as a table of {name, takes_value, help} on its SubcommandHelp entry, and derive the parser, the usage line and the --help rendering from it, with one shared rule for unknown flags and extra positionals. The alternative is clap, which the crate avoids today. Add build and check cases to the unknown-flag and extra-positional tests.

### R323 · fk-b88114a3e747 · medium · filed:9022
`crates/reify-cli/src/cmd/check.rs::cmd_check` — h3, h4, h11

cmd_check (544 lines) chooses its engine setup twice, inline, and the two branches disagree. Without --purpose it computes five capability flags (module_has_geometric_conforms, _representation_within, _dfm_rule, _thickness_dfm_rule, _geometry) and from them picks with_registered_kernel versus Engine::new, set_capture_repr_tol, realize_for_check, tessellate_realizations and ensure_openvdb_kernel. With --purpose it routes on module_has_geometry alone and calls none of set_capture_repr_tol, tessellate_realizations or ensure_openvdb_kernel. A RepresentationWithin or thickness-DFM module checked under --purpose therefore misses the side effects that the no-purpose branch's own comment calls necessary to avoid a silent Indeterminate. cmd_build, cmd_report, cmd_eval and cmd_explain each make their own engine-configuration choice. Each subcommand also hand-rolls its argument loop.

**Proposal:** Derive one `CheckEnginePlan` value from the compiled module (which kernel, capture flags, realize, tessellate, openvdb), with a single function that builds the configured engine from it, and use it in both cmd_check branches and the other subcommands. Then split cmd_check into argument parsing, plan, evaluation and verdict reporting.

### R324 · fk-73b12be17389 · medium · filed:9460
`crates/reify-cli/src/cmd/check.rs::cmd_check` — comments, h4

Under the Comments stance, CLI command bodies are mostly reviewer-answering prose. cmd/check.rs is 319 comment lines of 647, and inside cmd_check 297 of its 555 lines are comments. They include review provenance ('amend (reviewer suggestion: robustness_routing) — these were previously two mutually-exclusive else-if arms...'), scope disclaimers ('a behaviour change this leaf is not scoped to make', 'precisely BECAUSE (C) fell outside 5748's file scope'), escalation ids (esc-5748-1, -4, -6, -7) and measurements ('re-measured at task 5746'). cmd/build.rs::cmd_build has 188 comment lines of 496, including a 46-line block defending a 'KNOWN REPORTING ASYMMETRY WITH MODE B — deliberate, not an oversight'. analysis.rs::AnalysisContext::from_parsed justifies a struct literal by task file-scope ('would widen this leaf's file set'). This prose belongs in commit messages or task records. Here it doubles the reading cost of the two functions most next changes in this area touch, and it already cites escalation records that no dispatched role can read. Related carried key fk-14195f0a11d2 makes the same point for reify-lsp diagnostics/eval_guard.rs; this one covers the CLI command bodies.

**Proposal:** Move the provenance, scope-defence and measurement prose out of cmd_check, cmd_build and from_parsed into the task records or commit history. Keep one-line pointers to the PRD sections (check-diagnostic-truthfulness D1/D2, precision-nominal η) and to the pinning tests. Do it alongside #5973, which retires the double-eval rationale these blocks mostly defend.

### R325 · fk-b23e892f602b · medium · filed:12427
`crates/reify-cli/src/geometry_routing.rs::geometry_routed_front_end` — inv-sf-3, kind:critical-path, h11, kind:coverage

geometry_routed_front_end decides between realize_for_check and plain Engine::eval on module_has_geometry alone. relate_solve::module_declares_relations states the routing contract: 'a module it accepts must take a path that calls solve_scopes, or its relations are never solved or verified'. engine_build.rs (inside realize_for_check/build) is the only caller of solve_scopes. cmd_check's no-purpose arm honours the contract (has_relations, task 6698), but this shared front end does not, and it serves both `reify eval` and the `reify check --purpose` arm. So for a datum-only relate module (the case the routing_precondition_tests fixtures pin: module_has_geometry false, module_declares_relations true), `reify check --purpose ...` and `reify eval` evaluate with Engine::eval, never solve or verify the relate block, and exit 0. Plain `reify check` on the same file fails (cli_check_driver_parity::check_fails_a_datum_only_static_relate_violation). This breaks INV-SF-3 (declared intent consumed or diagnosed), and on the --purpose arm the check is a gate that does not gate. The routing rule 'which modules need realization' therefore has two copies (cmd_check's five-predicate OR and this function's one predicate) that disagree. Only cmd_check's copy is tested with the datum-only fixtures; no eval or --purpose test drives them.

**Proposal:** Make one predicate, 'needs realization', the single home of the routing rule (module_has_geometry || module_declares_relations, plus the GD&T/DFM/RepresentationWithin kinds where they apply). Have both geometry_routed_front_end and cmd_check's no-purpose arm call it. Add `reify eval` and `reify check --purpose` cases over relate_static_violated_datum_only.ri that assert a non-zero exit. Choosing where the shared predicate lives is a small design choice: module_capabilities.rs, or beside module_declares_relations in reify-eval so the GUI's drivers can share it.

### R326 · fk-7199821bfd6b · medium · filed:8464
`crates/reify-config/src/cache.rs::CacheResolverInputs` — h11, h10, h1

Under heuristic 11 (SPOT), reify-config's persistent-cache resolver is pure: the precedence lives in resolve_cache. Turning the process environment and config files into CacheResolverInputs, though, is written by each caller, and the two production callers disagree. reify-cli cache.rs::resolve_cache_root_layered and resolve_cache_root_with_cli read REIFY_CACHE_DIR, REIFY_CACHE_MAX_BYTES, XDG_CACHE_HOME and HOME, and load `$XDG_CONFIG_HOME|~/.config/reify/config.toml` plus `<cwd>/.reify/config.toml`. gui/src-tauri engine.rs::bootstrap_persistent_cache_sweep reads the same four env vars but passes user_config: None and project_config: None. Its doc nonetheless claims it 'mirrors reify-cli's resolve_cache_root pipeline'. With `[cache] dir` set in the user config, the CLI caches in that directory while the GUI sweeps `$XDG_CACHE_HOME/reify/fea`. The next change, pending #6799 (DC-rho: the GUI installs the FEA persistent cache it sweeps), is premised on 'it already calls the shared config-crate resolver, which is the same pipeline'. Implemented as written, it would point GUI engines at a different cache from the CLI's. The CLI side carries two more heuristic-1/10 costs. First, resolve_cache_root's doc says 'Config-file layers are deliberately not plumbed in', yet it delegates to resolve_cache_root_with_cli(None), which loads both files. Second, a malformed config file is something parse_cache_config treats as a loud hard error (CacheError::EmptyDir: 'a TOML file entry is always intentional'). In configured_eval_engine and mcp_context ensure_engine, that error silently disables the persistent cache with only a tracing::debug line.

**Proposal:** Give reify-config one `CacheResolverInputs::from_process` (or `resolve_cache_from_env(cli_dir)`) that owns the env reads and config-file discovery. Have the CLI and GUI call it, and correct #6799's premise before it lands.

### R329 · fk-bf1370c79e89 · medium · open
`crates/reify-lsp/src/diagnostics.rs::compute_diagnostics_with_state` — h12, h11, h4

Which constraint a diagnostic is about crosses the engine/front-end boundary only inside message prose, so each consumer parses it or rebuilds it. To drop the checker's own violation lines, compute_diagnostics_with_state rebuilds the strings `constraint {id} violated` and `constraint {label} violated` and filters check_result.diagnostics by exact message equality. The checker already tags those lines with DiagnosticCode::ConstraintViolated (reify-constraints lib.rs). Two blocks later the same function filters EvalCachedGuardedGroupsFallback by code, with a comment that a copy edit to engine wording 'must never silently re-open the leak' by message matching. The CLI parses the same grammar in reverse: main.rs::indeterminacy_subject_in strips INDETERMINACY_PREFIX and INFIX to recover the subject of a ConstraintIndeterminate line. The engine rewrites ids to labels inside message text and matches claims with `starts_with` (engine_constraints.rs). The host function is one 486-line body with about eight sequential stages: parse, compile, guard, warm or cold eval, check, string-filtered merge, span-aware violations, FEA hint and freshness.

**Proposal:** Carry the constraint subject (ConstraintNodeId plus optional label) as a structured field on reify_core::Diagnostic, or key the LSP filter on (code == ConstraintViolated, subject). Have the CLI read the field instead of parsing text. Then split compute_diagnostics_with_state into per-stage functions that each return diagnostics.

### R331 · fk-ed76b1dc3c8c · medium · filed:12427
`crates/reify-lsp/src/goto_def.rs::compute_goto_definition_cross_file_with_parsed` — h11, kind:cross-module, kind:defect

The LSP's cross-file features ignore `#cfg(...)` import gating, while the LSP's compile-based features honour it. initialize stores session_cfg, and hover, completion and diagnostics compile under it (AnalysisContext::from_parsed -> compile_program(.., cfg, ..)). Goto-definition (phases 0 and 2), prepare_rename, rename and references (references/cross_file.rs's import walks) iterate every Declaration::Import in source order and never read ImportDecl.cfg_predicates. WorkspaceSnapshot::import_resolver takes no cfg either. With two cfg-gated imports binding the same name (the platform-module pattern examples/conditional_compilation demonstrates), goto-definition and rename resolve through whichever import comes first, even when it is gated off under the session cfg the editor's diagnostics were computed with. Rename can then edit the gated-off module. The canonical predicate, reify_compiler::cfg::import_cfg_satisfied, is pub(crate), so the LSP has no way to call it. Only three .ri files in the tree use #cfg imports, so the exposure is small today.

**Proposal:** Expose the import-gating predicate from reify-compiler (or a cfg-filtered import iterator over a ParsedModule). Pass the session cfg into the cross-file producers through WorkspaceSnapshot, and skip gated-off imports in the goto-def, prepare-rename, rename and references walks. Add a two-import cfg fixture to goto_def/tests.rs and cross_file/tests.rs.

### R336 · fk-2b981b2a7ddf · medium · filed:12412
`crates/reify-lsp/src/server.rs::ReifyLanguageServer::did_change` — kind:defect, h5, comments

When didChange names a URI that was never opened, DocumentStore::update returns false and stores nothing. The handler logs a warning and then carries on: it runs the full compile and evaluation over the text, publishes diagnostics for a document the client never opened, and inserts that URI into ServerState.last_published_diagnostics. Only did_close removes entries from that map, and a client that never opened the URI will never close it. So each distinct unknown URI leaves one entry for the life of the server, keyed by the client-controlled Url, and the cli_lsp_protocol tests send ~160 KiB URIs in bursts. The handler's 25-line comment argues that no per-URI rate limiter was added because that would cost 'per-URI mutable state', and that a client's unbounded input is the hazard. The code it annotates adds unbounded per-URI state on exactly that path, which the comment does not mention.

**Proposal:** Return after the warning when `known` is false: skip the evaluation, the publish and the map insert, matching LSP semantics for an unopened document. Pin it in in_process_bridge.rs by asserting that last_diagnostics_for(unknown) is None and nothing is published.

### R338 · fk-bb84d4272cfd · medium · filed:8951
`crates/reify-mcp/src/tools/write.rs::register` — h11, h1, h9, kind:dual-surface

Each MCP write tool's contract is fused inside an anonymous closure passed to ToolRegistry::register. That contract is the JSON schema, the hand-parsed params (`params["x"].as_str().ok_or_else(..)`) and the json! result envelope. No typed request or response value exists to reuse: types.rs's UpdateResult/SetParamResult do not describe the wire envelope, and write.rs discards UpdateResult. The GUI's live MCP surface is the reify-debug HTTP server, because the sidecar allowlists mcp__reify-debug__*. That server therefore re-implements the five same-named tools (reify_update_source, reify_set_parameter, reify_open_file, reify_save_file, reify_export) with its own ToolDefs, param parsers and envelope fns. The contracts have since diverged on substance. reify-mcp's reify_set_parameter says the value is a bare number installed as the SI magnitude and that no unit suffix is parsed (task 6184, 2026-08-24). The debug server's tool of the same name says the unit suffix is REQUIRED and a bare number is refused (task 5757, the same day). The GUI's own reify-mcp path, TauriToolContext::set_parameter, goes through commit_parameter to apply_param_to_source_str, which refuses bare numbers on dimensioned cells. So reify-mcp's own description is false on the GUI host. That path is the `mcp_tool_call` Tauri command, and no frontend code calls it. Parity between the surfaces is pinned only by a GUI test that hand-transcribes key sets (`reify_write_tool_envelopes_match_the_reify_mcp_shapes`), so a reify-mcp envelope or semantics change cannot red it.

**Proposal:** Give each MCP tool a typed request/response pair plus one schema owned by reify-mcp, for example `struct SetParameterRequest`/`SetParameterResponse` with serde and a schema derived from it. Expose them for both hosts to dispatch through. Settle reify_set_parameter's value grammar once in that type. Delete or wire the dead mcp_tool_call path so only live surfaces carry the names.

### R339 · fk-5d64d0c7257f · medium · open
`crates/reify-mcp/src/transport.rs::McpServer` — h11, kind:cross-module, h6, kind:dead-code

Since bbfbc7dd29d (task 6665, 2026-10-14) deleted `reify mcp-server` and CliToolContext, nothing in production constructs reify_mcp::McpServer, and nothing calls McpDispatcher, run_stdio or run_on_streams. Their only callers are crates/reify-mcp/tests/transport_tests.rs. The GUI uses reify-mcp only for its types and ToolRegistry (mcp_context::mcp_tool_call_impl). Its MCP endpoint, gui/src-tauri/src/debug_server.rs::handle_mcp, has its own private JsonRpcRequest/JsonRpcResponse/JsonRpcError, which duplicate jsonrpc.rs. Two days after the deletion, #8765 (tooling-front-end PRD leaf ο, commits c9114462058/adfc7ee706a/51b49d77365) fixed notification handling in the orphaned jsonrpc.rs. The live dispatcher still answers notifications: handle_mcp has a 'notifications/initialized' arm that replies `ok(id, {})` with id Null when no id was sent. The fix landed in the copy no one runs. The briefing's what_working_means item 'MCP tools/list returns the advertised set' is likewise checked only against the dead dispatcher.

**Proposal:** Choose one JSON-RPC MCP dispatcher. Either have debug_server::handle_mcp delegate to reify_mcp::jsonrpc::McpDispatcher, so the notification fix and the error codes apply where an agent connects, or delete McpServer, transport.rs and jsonrpc.rs from reify-mcp and keep the types plus ToolRegistry. Then repoint the briefing scenario at the live endpoint.

### R340 · fk-ed8f62080cd3 · medium · open
`crates/reify-test-support/src/mocks.rs` — h14, h6, h11

mocks.rs is 5841 raw lines: about 2858 production lines, then about 2983 lines of in-file tests. It holds several unrelated subjects. These are constraint-checker and optimized-impl doubles (MockConstraintChecker, MockOptimizedImpl, BrokenCountOptimizedImpl), solver doubles (MockConstraintSolver, SequencedMockConstraintSolver, SpyConstraintSolver, MultiCallSpyConstraintSolver), geometry-kernel doubles (MockGeometryKernel alone spans roughly lines 1009-2500, plus FailingMockGeometryKernel and CountingMockKernel), MockContainmentQuery, and run_with_deadlock_timeout. That last one is a 10-second wall-clock guard, which the Tests stance keeps out of the merge gate. The kernel doubles also have a second home. kernel_doubles.rs (task 8963) calls itself 'the building blocks a hand-written, per-test kernel double migrates onto' and provides AllErrorKernel (refuses every operation, used in 6 files) and ObservingKernel (observer decorator). mocks.rs still provides FailingMockGeometryKernel (same role, used in 19 files) and CountingMockKernel (counting by hand-written wrapper). So a test author picking an all-failing or observing kernel has two answers.

**Proposal:** Partition by subject. Move the kernel doubles into kernel_doubles (or a kernel_doubles/ directory with MockGeometryKernel as its own file), and migrate FailingMockGeometryKernel onto AllErrorKernel and CountingMockKernel onto ObservingKernel. Put the checker and solver doubles in solver_doubles.rs. Give run_with_deadlock_timeout its own module, or retire it. Each candidate imports only reify-ir/reify-core types, so no satellite needs to import back into mocks.rs. Verify that per heuristic 13 before splitting. Move each subject's tests with it.

### R341 · fk-5882b549863f · low · open
`crates/reify-eval-fea-tests/src/lib.rs` — tests, kind:coverage

Tests stance: the crate's doc presents it as the 'engine-driven synthetic-mesh FEA e2e suite', and the briefing names it as proof of user reachability. Yet 5 of its 33 test files construct no Engine and call trampolines directly with hand-built Values. These tests stay green if the stdlib .ri declaration, the compiler's ctor lowering or compute dispatch stops delivering what they hand-build. buckling_element_order_dispatch.rs is an example. Its Run A depends on an absent `element_order` field silently defaulting to P1. The compiler never produces that shape, because ctor-built instances carry every declared field (trampoline-decode-and-result-build.md §2), and that PRD's D1 turns field absence into an Error.

**Proposal:** For each trampoline-direct file, either add an engine-driven sibling from a .ri fixture or build its inputs through S15's stdlib_default_instance. Reword the crate doc to say which files are seam-level.

### R343 · fk-b0a7b8818be4 · low · filed:9129
`crates/reify-eval/src/compute_targets/elastic_static.rs` — comments, h1

About 46-47% of the production lines in both files are comments. Much of it answers reviewers (tagged 'review #N', 'suggestion N', 'amendment', 'esc-NNNN', 'reviewer_comprehensive', PERF NOTE blocks), and some of it has already drifted from the code. elastic_static's module doc says the solve 'Builds a P1-tet FEA mesh (1×1×6 hex blocks, 6 tets per hex = 36 tets, 28 nodes)', but synthetic_grid_counts gives nx = 60 for the documented L = 1 m, h = 0.1 m smoke case, i.e. 2,160 tets. element_stress_anisotropic is documented as 'Mirrors element_von_mises_anisotropic', a function deleted in 8de74b4c3b that is still named 9 times. solve_cantilever_fea's allow says '10 args' over 14. The module doc also carries a TODO escaped with '// ptodo:allow — permanent design note, no live owner', which bypasses the TODO-citation convention rather than citing a task.

**Proposal:** Move the rationale blocks (determinism and cache contract, PERF NOTEs, field-population contract) into the PRDs they cite, leave one-line pointers, and drop the review-answering prose (it belongs in commit messages). Fix the four measured drifts.

### R345 · fk-41d6ac48ae56 · low · filed:12422
`crates/reify-eval/src/compute_targets/fea_diagnostics.rs::fea_structured_detail` — kind:dead-code, tests, h9

Possibly dead; verify before removing. Several `pub` functions in this slice's compute targets have no production caller and are exported only so tests can reach them (Tests stance; heuristic 9, an interface wider than its function). fea_structured_detail is a one-line wrapper over FeaFailure::structured_detail. It was built for GUI consumer task 2966, but production calls failure.structured_detail() directly and only the wrapper's own test calls the wrapper. bc_resolve::resolve_selector_faces is a one-line wrapper over topology_selectors::resolve, called only by bc_resolve's tests. as_printed_material::rung_compute_key is test-only (see the R0 critical-path finding). modal::transient::duhamel_solve is test-only; production uses duhamel_coefficients and duhamel_solve_with_coeffs. result_topology::from_realized_mesh is test-only (see the modal Selector finding). reify-eval's lib.rs also has `#[doc(hidden)] pub use compute_targets::elastic_static::PROGRESS_STRIDE` for a single integration test, and the constant's doc says 'Exposed pub(crate)' while it is declared `pub const`.

**Proposal:** Make the test-only wrappers private test helpers or delete them. For PROGRESS_STRIDE, have the progress test assert cadence through the public sink instead of importing the constant.

### R347 · fk-735c24dd849f · low · filed:12422
`crates/reify-eval/src/compute_targets/result_topology.rs` — comments, tests

Comments stance: TDD-phase prose survives in this slice's tests after GREEN, and some of it is now false. result_topology.rs's tests carry five 'RED: … does not exist yet' / '(not implemented yet)' doc lines. They cover all_finite, is_empty, from_realized_mesh, and from_value's non-finite rejection, all of which exist and are tested in the same file. 'RED' or 'not yet defined' text appears in 64 lines of elastic_static.rs, 21 of modal_ops.rs, 13 of dynamics_ops.rs, 7 of compute_targets/mod.rs and 6 of compute_persist.rs. Sweeps of the same class have been filed one file at a time (#8538, #7062, #9034, #3715, #3299) with no detector, so it re-accretes.

**Proposal:** Delete the TDD-history prose from these test docs. A reify-audit comment detector (not a per-crate test) would stop re-accretion.

### R348 · fk-43921c86c7d3 · low · filed:9088
`crates/reify-eval/src/dynamics_ops.rs::InverseDynamicsRun` — h6, tests, h13

dynamics_ops.rs holds two unrelated units. The first is body_mass_props evaluation (lines 44-717). The second is the inverse_dynamics ComputeNode trampoline (InverseDynamicsCache, InverseDynamicsRun, run_inverse_dynamics, solve_inverse_dynamics_trampoline, lines 1940-2232), placed after a 1200-line test module. The module doc describes only body_mass_props. The trampoline half references none of the mass-props helpers. Its core also returns a production struct carrying a test-only field: InverseDynamicsRun.reused is `#[allow(dead_code)]` and 'observable only in-crate (the cache-HIT tests)'. modal_ops::ModalTrampolineRun repeats the pattern.

**Proposal:** Move the inverse-dynamics half and its tests to inverse_dynamics_ops.rs (no shared private symbols, measured). Assert the cache-hit through the public ComputeOutcome (the donated warm state, or a cancellation-before-first-sample probe) and drop `reused`.

### R350 · fk-21ccc7e905aa · low · open
`crates/reify-eval/src/engine_compute.rs::run_compute_dispatch` — kind:defect, h7

run_compute_dispatch takes the prior warm state out of the pool before the persistent-cache lookup. On a persistent HIT it then drops that state and the prior cost. It sources prior_warm_state as `self.cache.get_warm_state(..).or_else(|| self.warm_pool.checkout(..))`, and checkout REMOVES the pool entry (as the in-file tests document). It then runs the persistent lookup. The HIT arm completes with `new_warm_state: None` and cost 0.0 and returns, never restoring the prior. The Cancelled, Failed and unregistered arms do restore it, under PRD §5's 'the prior must survive' rule. So after an edit parks a warm state in the pool, a persistent HIT throws that warm-start seed away and the next real solve runs cold. The HIT arm diverges from the other arms by convention only, the same class as fk-34bddf1fcbce's mirror-by-convention cost (heuristic 7: temporal coupling on the order of checkout vs. lookup).

**Proposal:** Do the persistent lookup before taking the prior out of the pool, or donate the prior back on the HIT arm. S5 ε's single completion hook can carry this.

### R351 · fk-e6650962065a · low · filed:8991
`crates/reify-eval/src/engine_compute.rs::tests` — h13, tests

engine_compute.rs still carries pieces of the contract crate that task #4934 split out. The first is a re-export shim (`pub use reify_compute_contract::{ComputeFn, ComputeOutcome, DispatchError, RealizationReadHandle, RealizedContent, StructuredComputeDetail}`), kept, per its comment, so `crate::engine_compute::X` paths resolve. That makes three import paths for each contract type (contract crate, reify_eval root via lib.rs, engine_compute). The second is the RealizationReadHandle accessor tests (handle_new_*, typed_accessor_*, boundary_accessor_*, clone_shares_arc_*), which live in this module's 3878-line test block. crates/reify-compute-contract/src/realization.rs, which defines those accessors, has 0 tests.

**Proposal:** Move the accessor tests to reify-compute-contract. Rewrite the 31 shim-path imports to reify_compute_contract:: (or crate root) and delete the shim.

### R354 · fk-952285bb817b · low · filed:8996
`crates/reify-eval/src/shell_extract_compute.rs::value_to_shell_extraction_result` — h11, h12, h10

The ShellExtractionResult <-> Value::StructureInstance projection has one hand-written string-keyed encoder (shell_extraction_result_to_value) and three independent decoders with different strictness: value_to_shell_extraction_result (persistent-cache rehydration; returns None on any mismatch, does not check inner type_name), fold_mid_surface_attributes_into_table in the same file (re-decodes naming.face_records/edges with a warn-and-skip policy), and reify_eval::engine_admin::parse_shell_extraction_result (GUI populator; checks inner type_name "MidSurfaceMesh"/"SegmentationResult" and accepts vertex rows of any length, where decode_real3_list demands exactly 3). The encoder is lossy (regions -> voxel_count only, diagnostics -> Debug strings, region_pair dropped) and the decoder defaults regions/diagnostics to vec![], so a persistent-cache warm serve returns a Value whose segmentation.regions is [] where the cold dispatch had N>0 entries. The only guard that no consumer reads those fields is a prose census in value_to_shell_extraction_result's doc ("Verified: the only two consumers..."), and tests/harness_topology_selector/shell_extract_persistent_cache_round_trip.rs pins the divergence (cold regions > 0, warm regions == []) rather than preventing it.

**Proposal:** One typed codec for the projection (named field constants, encode(&ShellExtractionResult) -> Value and decode(&Value) -> Result<view, DecodeError>) used by the persistence bridge, the fold hook and the GUI populator; make the round trip lossless by construction, either by projecting only what decode rebuilds (so cold == warm) or by persisting the projected Value itself.

### R355 · fk-12285c864993 · low · filed:9086
`crates/reify-eval/src/trajectory_ops.rs::value_size_estimate` — h11

value_size_estimate, the warm-state cache cost estimator feeding cost_per_byte, exists as three private copies in reify-eval: trajectory_ops.rs, dynamics_ops.rs and compute_targets/fdm_slice.rs. Each points at another as the one it 'mirrors', and they have drifted. The fdm_slice copy recurses into Value::Point and Value::Vector, while the trajectory_ops and dynamics_ops copies count those as a flat size_of::<Value>(). The trajectory_ops copy defers hoisting to 'a follow-up' with no task cite.

**Proposal:** Hoist one pub(crate) value_size_estimate into the warm_pool / OpaqueState module that owns the cost_per_byte contract, and delete the copies.

### R356 · fk-0a1125558289 · low · open
`crates/reify-fdm/src/as_printed.rs::select_rungs` — inv-pd-1, h1, kind:critical-path

Critical path: the briefing's FDM scenario says as_printed_material returns R-fast and refines to R0 when PrusaSlicer is on PATH. The R0 rung cannot be reached from a .ri file (INV-PD-1, declared-param-reaches-kernel; heuristic 1). The stdlib routes `@optimized("fdm::as_printed_material_r_fast")` only (fdm_as_printed.ri:61). No .ri declares fdm::as_printed_material_r0, although reify-eval registers it (compute_targets/mod.rs:615). The rung ladder has zero production callers: reify-fdm select_rungs and reify-eval rung_compute_key are called only by tests. AsPrintedOptions.target_fidelity is documented as a 'placeholder' and reaches nothing. The only test of the ladder, fdm_progressive_refinement_e2e.rs, calls both trampolines directly, so it would stay green if the DSL never reached R0. One step along the same path: as_printed_material_r0_trampoline degrades malformed G-code or a malformed FDMProcess to an Undef-lambda field with `diagnostics: Vec::new()` (silent fail-soft). That part is reify-eval's, outside this slice. The ruling is already a filed decision gate.

**Proposal:** No new task. Correct the briefing scenario to 'R-fast; R0 pending #7087'. When #7087 is ruled, the silent R0 degrade gets a coded diagnostic.

### R358 · fk-65023f7e678c · low · open
`crates/reify-fdm/src/r0.rs::build_region` — inv-pd-2, kind:convention, h10

R0 substitutes plausible material inputs without saying so. aggregate uses FALLBACK_NOMINAL_TEMP_C = 210 when no bead in the set observed an M104/M109 temperature, FALLBACK_LAYER_TIME_S = 10 when no bead has a positive feedrate and length, and FALLBACK_DIR = [1,0,0] (`dominant_direction(beads).unwrap_or(FALLBACK_DIR)`) when no segment has length. An empty role zone silently takes the whole-toolpath aggregate. BeadStats and R0Region carry no flag, and nothing downstream records that a value was invented. The result is a well-formed orthotropic material whose cooling ratio and frame axis came from constants. INV-PD-2 forbids a 'plausible well-formed fake', and the briefing convention forbids unwrap_or(<default>) on missing data. The beadless whole-toolpath fallback_stats is documented as unreachable through the trampoline. The per-zone fallbacks are not.

**Proposal:** Make the per-zone stats carry which inputs were defaulted (e.g. an enum per field, or an Option the trampoline must resolve) and have as_printed_material_r0 emit a warning diagnostic naming the zone and the defaulted quantity. Alternatively, treat a toolpath with no observed temperature as an R0 refusal.

### R359 · fk-d1c5564ba718 · low · filed:12420
`crates/reify-fdm/src/slice.rs::finish_run` — h12, h7

run_slicer is given the args vector that compose_slicer_args built from a typed out_path. On success, finish_run recovers the output path by re-parsing that vector (output_path_from_args scans for the token after the first '-o'). That is an ad-hoc parser of a value the caller already held in typed form. If the arg composition changes (e.g. '--output'), run_slicer reports 'slicer exited 0 but produced no readable -o output' on a successful slice.

**Proposal:** Pass the output path to run_slicer as its own &Path parameter (slice_body already has it) and delete output_path_from_args.

### R361 · fk-e3acedd1c27a · low · filed:9092
`crates/reify-mesh-morph/src/diagnostics.rs::reset` — h7, tests

compose_morph returns its outcome (Result<VolumeMesh, MorphFailure>) and also records the outcome kind into process-global AtomicU64 COUNTERS: 4 record_* calls (lib.rs 264, 298, 318, 331). Every consumer of morph outcomes reads the globals rather than any per-build value:
- reify-cli prints diagnostics::format_summary(&snapshot()) after builds (main.rs 1622, 1746).
- The GUI debug RPC handle_mesh_morph_stats resets and snapshots them. Its doc concedes that a concurrent recorder can make a post-reset snapshot non-zero.
- reify-eval/tests/morph_arm_e2e.rs asserts on them.

Because the counters are shared across every engine and thread in the process, the tests serialize through 3 independent locks: the mesh-morph crate's TEST_LOCK, morph_arm_e2e's MORPH_DIAG_LOCK, and debug_server's TEST_LOCK. reset_for_test is exported cross-crate behind a 'testing' feature with G-allow justifications.

**Proposal:** Have the Engine's morph producer aggregate the outcome compose_morph already returns into a per-build tally on the build or tessellate result. Keep the process counters only as a telemetry sink, not as the consumer interface. Cross-crate tests then assert on returned values and need no lock.

### R362 · fk-f63e62124082 · low · open
`crates/reify-mesh-morph/src/lib.rs::MeshMorphProducer` — h12

At the engine seam, MeshMorphProducer::try_morph renders the structured MorphFailure into strings: MorphResult::Ineligible(format!("{reason:?}")), QualityReject(format!("quality hard fail: {details:?}")), SolverError(payload.message().to_string()). reify-eval's morph_producer::decide only matches the variant and logs the text, so the reject reason that drives the remesh decision reaches eval as Debug output. Tests on the eval side compare these strings ('mock-dispatched'). The stated reason is the dependency cycle, but MorphResult is eval-owned and could carry an eval-defined structured reason.

**Proposal:** Give MorphResult's variants a small eval-owned reason enum (e.g. ineligible category, quality tier, solver-error kind) that mesh-morph maps into, keeping the free-text detail as a separate field.

### R363 · fk-120723833550 · low · filed:12420
`crates/reify-mesh-morph/tests/diagnostics_g_allow.rs` — tests, comments

This test's module doc says 'The `// G-allow:` markers in diagnostics.rs are now vestigial … but are left in place'. The recorders (record_morphed, record_quality_remesh, record_ineligible, record_solver_error, record_panicked) now carry no G-allow markers, and since #9085 they are pub(crate). Rustc's dead_code lint already reds if compose_morph stops calling them. The test asserts only absence from orphans[], so it also passes vacuously if a recorder is renamed or deleted.

**Proposal:** Delete the test, since rustc dead_code covers pub(crate) wiring. If it stays, assert each target was scanned and fix the prose.

### R364 · fk-d53263ec360d · low · open
`crates/reify-shell-extract/src/lib.rs` — comments, h1

The crate doc still describes the T1 skeleton stage. It says the OpenVDB lowering is 'the eventual producer once the OpenVDB FFI lands; until then, callers … construct SampledField instances directly', and that the crate 'mirrors the reify-solver-elastic skeleton-crate template'. reify-kernel-openvdb now has src/ffi.rs, and OpenVDB is a required native dependency. The doc never mentions that the crate exports min_wall_thickness and min_feature_size_measure (medial.rs). Those have a production consumer outside the shell-extraction pipeline: Engine::measure_thickness_pair in reify-eval engine_constraints, for DFM thickness constraints.

**Proposal:** Rewrite the crate doc to state the shipped pipeline (T1–T4 plus remesh plus partition) and the DFM measurement entry points, and drop the 'until the FFI lands' prose.

### R365 · fk-a0d2e755b215 · low · filed:12420
`crates/reify-shell-extract/src/result.rs::read_f64_slab` — h11, h9

result.rs keeps private copies of the persistent-cache wire primitives: bincode_options, check_len, MAX_*_ELEMENTS, write/read slab codecs for f64, u32, [u32;3], [f64;3] and [i32;3], and severity and diagnostic codecs. Each slab reader carries its own unsafe spare-capacity block with SAFETY reasoning. The same primitives exist as `pub` in reify-compute-contract/src/elastic_result.rs, and the severity codec exists again in reify-eval/src/persistent_cache/diagnostics_wire.rs. The module doc claims 'every cacheable type in the engine shares one wire-format contract', but the sharing is done by copying. The copies have already diverged: read_f64_slab's big-endian path and its SAFETY text differ between the two crates.

**Proposal:** Move the slab and length-cap primitives next to the PersistentlyCacheable trait (reify-core::persistent_cache, or a small wire crate that both reify-compute-contract and reify-shell-extract can depend on). Delete the copies so that result.rs holds only its DTOs and tag tables.

### R366 · fk-3e6917a7a1ae · low · filed:12420
`crates/reify-solver-elastic/src/adaptive.rs::probe_target_accuracy` — h6, kind:dead-code, kind:convention

Possibly dead, so verify before removing. probe_target_accuracy is a public producer with no production consumer and no G-allow marker, which breaks the orphan-producer convention (heuristic 6, purpose without a consumer). Its references are adaptive.rs, the lib.rs re-export and tests/adaptive_refinement_tests.rs. Its own doc says 'a live call site … is deferred future work. Today the auto-resolve loop … has no FEA-per-probe call site to wire this into', with no task cited. The G-tool flags it new_vs_baseline. It and NEAR/FAR_FROM_BOUNDARY_TARGET_ACCURACY were added by task #3000 (6e1334b7fc, 2026-07-01).

**Proposal:** Delete it with its constants, or add a G-allow citing a live owner for per-probe FEA accuracy in auto-resolve.

### R367 · fk-188e6a0adc9c · low · filed:8621
`crates/reify-solver-elastic/src/assembly/global.rs::AssemblyElement` — h10, h1

The per-element DOF-layout invariant has no single home and is not enforced uniformly. ElementStiffness exposes `pub n_dofs` and `pub data`, so `data.len() == n_dofs^2` is never checked. Its doc still says 'the DOF index is 3 * node_idx + axis', while shells emit 6 DOFs/node and the global assembly derives the stride per element. AssemblyElement's stride `d_e = k_e.n_dofs / connectivity.len()` is recomputed inline at 3 code sites in global.rs. Only assemble_global_stiffness asserts non-empty connectivity, divisibility and node range. detect_orphan_dofs checks only empty connectivity and node range, behind debug_assert, and has no divisibility check, so a non-divisible element silently truncates d_e there. The validated path panics on the same element.

**Proposal:** Give AssemblyElement a validating constructor and a `dofs_per_node()` accessor that both entry points call. Make ElementStiffness's fields private behind zeros/get/add/from_row_major, and fix its doc to state the stride as n_dofs / n_nodes.

### R368 · fk-a47a33f364d4 · low · open
`crates/reify-solver-elastic/src/eigensolve.rs` — comments, h14

eigensolve.rs's production part (lines 1-1943, before its first #[cfg(test)]) is 1,944 lines, 1,114 of them `//` or `///` comments (57%). The file total is 2,215, past the 2,000-line alarm. Much of that prose is reviewer-facing defence rather than contract. shift_provenance_from_factorization's doc ends 'It is not a defect and must not be "fixed" by weakening either side'. conservative_shift_provenance's doc spends three paragraphs on why it is pub and why it differs from the sparse path. solve_eigen_dense's `# Panics` section documents an overflow-checks dependency on the root Cargo.toml. Under the Comments stance that rationale belongs in the PRD or commit, with a pointer from the code.

**Proposal:** Move the C1–C5 shift-contract rationale into the eigensolve PRD section and keep one-line pointers. Then measure the h14 partition: the dense path, the Lanczos core and the PencilOperator dispatch are candidate units.

### R369 · fk-ee0f72937e55 · low · filed:12420
`crates/reify-solver-elastic/src/eigensolve.rs::EuclideanOperator` — h11, h1, kind:cross-module

Heuristic 11 (SPOT) and heuristic 1 (informative docs): the crate has two sparse-Cholesky drivers, while the new seam's docs say it has one. linear_solve/direct.rs opens with 'The one sparse-Cholesky driver of reify-solver-elastic … every faer call passes Par::Seq', and the solver-performance PRD's C1 says the seam is the only Cholesky caller besides SplitCholesky. However, eigensolve.rs EuclideanOperator factors through faer's high-level `sp_cholesky(Side::Lower)` (eigensolve.rs:1560, :1566) and `sp_lu()` (:1780). In faer 0.24 those methods read get_global_parallelism() internally (sparse/solvers.rs imports it and calls it at many sites). The PRD's BT6 grep passes only because the read is inside faer. As a result, modal shift-invert stays bit-stable only by feature unification (faer has no rayon feature today), which is the condition C2 was written to end. The PRD puts the eigensolves out of scope (§8), but nothing tells the next agent so: direct.rs's header contradicts the code.

**Proposal:** Route EuclideanOperator's two SPD factorisations through linear_solve::direct::analyse/factorize (as SplitCholesky already does). Otherwise, narrow direct.rs's header and C1 to say the eigensolve's own factorisation still reads the faer global.

### R370 · fk-7e63df454724 · low · filed:12420
`crates/reify-solver-elastic/src/form_find.rs::anchored_fixed_point` — h10, kind:convention

A real TODO is hidden behind the PTODO escape. anchored_fixed_point carries '// TODO(perf, scalability ceiling): … // ptodo:allow permanent perf note, no live owner task', added by 143208d7cf3 ('perf + uncited markers → ptodo:allow'). The briefing scopes `ptodo:allow` to legitimate pattern strings. Here it exempts a deferred optimisation with no owner from the TODO-tracking invariant, so neither the PTODO ratchet nor /audit will surface it. This is the only ptodo:allow in the slice.

**Proposal:** Either cite a live task for the dense-per-iteration D / LU re-allocation, or reword it as a plain design note with no TODO marker and drop the escape.

### R371 · fk-7cf2eb3f883a · low · filed:12420
`crates/reify-solver-elastic/src/form_find_free.rs::MAX_FREE_SURFACE_ITERS` — h1, comments

Two doc claims on the free-standing combined loop's constants are false. MAX_FREE_SURFACE_ITERS = 200 says it 'Mirrors γ's MAX_SURFACE_ITERS'. γ's cap is 5000, was 1000 before calibration (git -G history), and was never 200, and γ's own doc says a fine membrane needs ~1–2k solves. FREE_SURFACE_EQUILIBRIUM_REL_TOL says convergence is 'gauge-free as well as coordinate-scale-free'. The criterion it applies, fd_criteria::StiffnessScale::relative_residual_against, divides by (1 + length_scale), so for models smaller than one unit it is an absolute bound and not scale-free. form_find.rs's anchored doc describes the same criterion correctly as 'divided … by the coordinate scale (1+scale)'.

**Proposal:** Correct both docs. Either state why 200 is the right cap for the combined loop, or measure and align it. Describe the (1+L) normalisation as form_find.rs does.

### R375 · fk-e21103469665 · low · filed:12420
`crates/reify-solver-elastic/src/qoi.rs::solve_dual_cg` — h6, kind:convention

The goal-oriented error-estimation surface from task 7452 is public API with no production consumer and no G-allow marker. Nothing outside reify-solver-elastic's own qoi.rs, error_estimator.rs, adaptive.rs and lib.rs references solve_dual_cg, compute_dual_weighted_indicator, LocalDisplacementQoi, LocalNormalStressQoi or QoiEstimate, except tests (dwr_boundary_tests.rs). reify-eval's elastic_static builds AdaptiveEstimate with `qoi: None`. The PRD (docs/prds/v0_6/goal-oriented-error-estimation.md) assigns the wiring to leaf γ #7453. The briefing convention requires either a real consumer or a `// G-allow:` marker citing the tracked task directly above each `pub fn`.

**Proposal:** Add G-allow markers citing #7453 on the unconsumed pub fns, or confirm #7453 is live and wire it. Verify #7453's status in the task store before marking; this seat did not read it.

### R376 · fk-f33ff551c66d · low · filed:12420
`crates/reify-solver-elastic/src/shell_boundary.rs::SupportKind` — h11, h3, h12

What a support kind clamps is decided in five places, with no shared decode:
- stdlib .ri structure defs FixedSupport and PinnedSupport (fea_multi_case.ri:359/384).
- reify-stdlib supports.rs, whose module doc is the stated contract: 'PinnedSupport on a shell entity … constrains translational DOFs only, leaving rotational DOFs free'.
- reify-solver-elastic shell_boundary::SupportKind {Fixed, Pinned} with build_support_bcs, which implements that contract.
- reify-eval modal_ops' own enum DeclaredSupport {Fixed, Pinned}, decoded by `support.type_name == "PinnedSupport"` with every other type falling through to Fixed, plus its face_realization beam-pin policy.
- elastic_static::loads_supports_to_bc_node_sets, which returns a bare node set and clamps every DOF whatever the kind.

The typed solver-side home is not reached for the case it exists for. The only production call of build_support_bcs, in solver shell_solve.rs, passes SupportKind::Fixed on auto-chosen root nodes. reify-eval compute_targets/shell_solve.rs has no reference to supports at all. A user PinnedSupport on a shell-routed body therefore never reaches the Pinned arm.

**Proposal:** Decode a Support StructureInstance once, in reify-eval, into reify_solver_elastic::SupportKind (extended as kinds are added). Make modal_ops' face_realization and elastic_static's BC build consume that value, and thread user supports into the shell route instead of the coordinate root clamp.

### R377 · fk-c940cb1edad4 · low · filed:8375
`crates/reify-solver-elastic/src/solver.rs::resolve_execution_modes` — h3, h11

The solver execution-mode axis has a declared single policy seam, resolve_execution_modes. Per its doc, it is "the single policy seam for PRD task #16 / #18" and covers determinism, thread count and the PARALLEL_DOF_THRESHOLD tiny-problem rule. It returns a pair of byte-for-byte mirror enums, AssemblyMode and SolverMode.

It has exactly one production caller, compute_targets/elastic_static.rs:3144. Every other assemble/solve path hard-codes AssemblyMode::Deterministic / SolverMode::Deterministic inline: buckling_kernel (6), assembly/global (5), boundary/dirichlet (2), membrane_load (2), tensegrity_load (2), shell_solve (2), reify-mesh-morph elasticity (2) and reify-eval modal_ops (1). So the determinism/parallelism axis is a choice for one compute target and a constant for the others. Two enums carry one fact and are kept in lockstep only by returning them as a pair.

**Proposal:** Fold the two enums into one ExecutionMode and make every assemble/solve entry take it, so callers obtain it from resolve_execution_modes, or from a Deterministic constant named as such at the trampoline layer.

### R379 · fk-a28b1b57ed64 · low · filed:7867
`crates/reify-stdlib/src/analysis.rs::REGISTRY_FREE_TYPE_ID` — h11, h10

"Registry-free StructureInstance" has two incompatible type_id conventions. analysis.rs defines REGISTRY_FREE_TYPE_ID = StructureTypeId(u32::MAX) as a private const; its doc admits it is one of several copies and that the dedup is "deferred beyond task 2884's scope". There are now five production const copies. Meanwhile shell_extract_compute.rs (8 sites) and reify-stdlib tensegrity.rs (10 sites) mint registry-free instances with StructureTypeId(0), and 0 is not a sentinel: StructureRegistry::intern assigns ids from by_id.len(), so 0 is the first real interned structure. reify_eval::value_type_kind_matches resolves a TraitObject cell type through registry.meta(data.type_id). A 0-tagged instance is therefore checked against the trait bounds of whichever structure was interned first, while a u32::MAX instance resolves to None.

**Proposal:** One pub constructor in reify-ir (e.g. StructureInstanceData::registry_free(type_name, fields), or a single pub const) used at every minting site, with the StructureTypeId(0) placeholders migrated to it.

### R380 · fk-a9b0785fd293 · low · filed:8847
`crates/reify-stdlib/src/dynamics/eval.rs::joint_force_value` — h12, h3, h11

Joint kind is carried as a string ("revolute", "prismatic", …) in the joint Value::Map, and every consumer re-dispatches on the literal. joint_force_value matches six kind strings with a `_ => None` wildcard. joints::motion_subspace_columns, snapshot.rs and loop_closure.rs each do the same. A typed `JointKind` enum already exists in loop_closure_value.rs, documented as 'mirroring `joints::JOINT_KINDS` 1:1', next to `JOINT_KINDS: &[&str]` in joints.rs. So the kind set has two definitions, and the per-kind behaviour axis has one string match per consumer. Because of the wildcard arms, adding a kind compiles cleanly and silently turns every unhandled consumer into Undef.

**Proposal:** Parse the kind once at the joint boundary into the existing JointKind enum (made the single definition, with JOINT_KINDS derived from it), and give each consumer an exhaustive match on the enum.

### R383 · fk-e4b87a3c5f90 · low · filed:9128
`slug:solver-analysis-drifted-pointers-and-stale-status-prose` — comments, h1

Comments in this slice point by file:line and describe plan-step status, and most of them have drifted. 6 of the 7 path:line pointers in the read production regions no longer land on what they name: analysis.rs -> dynamics_ops.rs:41 (the const is at :44); volume_refine.rs -> mesher.rs:535-544 (map_geometry_error is at :652) and "~line 199" (refine_with_size_field_validated is at :696); constitutive.rs x2 -> materials_fea.ri:94-103 (load-order prose, not the Poisson bound); shell_result.rs -> solver_elastic.ri:366 (structure def ShellStress is at :686); interpolation.rs -> assembly/tet.rs:182. Status prose has gone false the same way: mpc.rs says T10 is "pending"; shell_result.rs's header says it "ships the data-only contract; T18-T20 are responsible for actually populating these fields", yet shell_element_stress populates them; and error_estimator.rs's two_tet_fan_mesh doc says "Both tets have volume 1/6" (tet1 has volume 1/3), which qoi.rs's copy of the fixture documents instead of fixing.

**Proposal:** Replace file:line pointers with symbol paths (mesher::map_geometry_error), delete plan-status prose from module docs (it belongs in task records), and correct the error_estimator fixture doc.

### R384 · fk-95dd3ef3a20a · low · filed:8630
`slug:solver-elastic-integration-test-harness-copies` — tests, h11

The reify-solver-elastic integration tests carry the FEA harness as private copies in each file instead of a shared module. kuhn_split_hex_to_six_tets, box_p1_mesh, dirichlet_fix_face, end_face_nodes, distributed_tip_load and dedup_bcs each have 5 copies (analytical_validation, aposteriori_validation, determinism, dwr_boundary_tests, solver_gate_smoke), and gather_u_p1 has 4. aposteriori_validation.rs labels its block 'ported FEA harness helpers (tests/analytical_validation.rs, task 2928)'. The copies have drifted in behaviour: dedup_bcs asserts on conflicting duplicate-DOF values in 3 copies and silently keeps the first in 2 (determinism.rs, solver_gate_smoke.rs). Shared homes already exist and are underused. tests/common/mod.rs (92 lines, tensegrity only) and src/assembly/test_support.rs, whose own header states its purpose as preventing drift between inlined integration-test copies, do not host these helpers. canonical_prism and triplex_topology are redefined, with drift, in 3 tensegrity test files despite living in common/mod.rs.

**Proposal:** Move the FEA harness into tests/common/fea_harness.rs (or into assembly::test_support where the src-side tests also need it), with one dedup_bcs that always checks conflicts. Delete the per-file copies.

### R385 · fk-632e4850d7d0 · low · filed:9130
`slug:stale-line-citations-and-reviewer-prose-in-analysis-stdlib` — comments, h13

Production prose in the slice's large files is 40-57% of non-blank lines. Much of it is prose aimed at a reviewer, defending choices in place. Examples: min_max_stress's 50-line 'deliberate two-call trade-off', envelope_tensor_projection's two-pass defence, compliance_cell_f64's roughly 65-line dimension-erasure declaration, and MedialOptions field docs that restate derivations owned by the PRD. The pointers inside that prose are file:line citations, and every one I checked is stale. In dynamics/eval.rs, 'eval.rs:862' and 'eval.rs:403-416' point at unrelated code, and value_for is cited at snapshot.rs:961 but sits at 1403. In fea.rs, the 'fea.rs:517-524', '140-173', '1604' and '1647' citations miss, and a crate path that no longer exists is cited. In medial.rs, precompute_gradient_grid cites 'line 470 … line 475' and MedialOptions cites '~:617' for code now around 700. Recent amend commits (7992f56f3e 'correct four stale comments', c2fa9972fa 'replace task-process archaeology') show this drift is recurring maintenance work.

**Proposal:** Replace file:line citations with symbol paths, and add a cheap lint (ptodo-style ratchet) that rejects `\.rs:[0-9]+` in comments. Move the decision defences (the two-call/two-pass trade-offs, the window derivation) to the PRD or commit messages, leaving a one-line pointer.

### R386 · fk-e6c1343608c1 · low · filed:12425
`crates/reify-compiler/src/conformance/sub_component_validation.rs::check_sub_structure_existence` — h10, kind:critical-path

Heuristic 10, informatively. The assemblies key scenario says a derived sub `sub b = mirror of a across P { }` has 'ZERO runtime effect'. Measured, it is a hard compile error that names an empty structure. ts_parser::lower_sub leaves structure_name as String::new() on the derived arm by design (the discriminator invariant), and nothing in reify-compiler reads SubDecl.derivation. So check_sub_structure_existence reports `error: sub-component "b" references unknown structure ""` and `reify check` exits 1. The message names neither the derivation nor the fact that derived subs are not yet lowered. The compile-scope rejection E_DERIVED_SUB_UNSUPPORTED is designed under #6616 (A-β, pending) but has not landed, and no compiler test pins today's behaviour (derived-sub tests exist only in reify-syntax).

**Proposal:** Until #6616 lands, have check_sub_structure_existence (or the Sub pre-pass) recognise `derivation.is_some()` and emit a coded 'derived subs are not yet compiled' error rather than an unknown empty structure. Correct the briefing's assemblies key_scenario wording.

### R388 · fk-b6485cd06f55 · low · filed:12425
`crates/reify-compiler/stdlib/kinematic.ri::Prismatic.radial_stiffness` — inv-sf-3, inv-pd-1, h1, comments

Assembly-modal leaf gamma (#7163, done 2026-10-09) added the constrained-DOF compliance params radial/axial/normal/translational/tilt/torsional/rotational *_stiffness to the kinematic.ri joint structures. Nothing reads them. Outside kinematic.ri, the only references are compile tests, flexure e2e tests and the prb_* producers in flexures/compound.rs. Their consumer, leaf delta #7165 (6-DOF assembly), is still pending, and so are #7162 (alpha) and #8349 (the none-means-rigid reader helper). #7163's own task text said 'these fields must not ship declared-but-inert. Their consumer is leaf δ's assembly in the SAME batch'. As landed, `Prismatic(axis: dir(1,0,0), radial_stiffness: some(200N/um))` reify-checks green and the value has no effect, and no diagnostic is emitted. That violates INV-SF-3 (declared intent consumed or diagnosed) and the INV-PD-1 'declared-ignored => E_PARAM_NOT_HONORED with its owner' pattern. The user-facing docs/reify-stdlib-reference.md says 'Only assembly modal analysis reads these fields', which reads as if a reader exists; none does. The kinematic.ri comment names #7165 as the reader, but the briefing's assemblies known_gaps still says nothing of the modal graph has landed.

**Proposal:** Until #7165 lands, report a non-none *_stiffness as not honored: a coded warning or error naming #7165, the INV-PD-1 declared-ignored bucket. Correct the stdlib-reference sentence to say no consumer exists yet. Have #7165 remove the diagnostic in the same diff that adds the reader.

### R389 · fk-2e3a7b25d28c · low · open
`crates/reify-build-utils/Cargo.toml` — h6, h9

reify-build-utils is described as 'Shared build-script helpers: native-dep discovery and RPATH emission', and its src/lib.rs is exactly that (945 lines, about half of them tests). Its tests/ directory holds about 7,200 lines of workspace-wide architecture gates whose subject is not this crate: crate_dag_assertion.rs (scripts/assert-crate-dag.sh and assert-crate-strata.py), module_scc_ratchet.rs (INV-ARCH-1), feature_activation_liveness/ and workspace_feature_union/. Those gates pull syn and proc-macro2 into its dev-deps. feature_activation_liveness says it lives here 'so a per-crate manifest touch runs it at task scope' (verify-scope-contract §3), so the crate is a carrier chosen for verify scoping. An agent looking for the crate-DAG or SCC gate will not look in the native-dep helper crate. Each workspace-gate edit also re-tests this crate's build-script helpers, and the reverse. The two script-driving files also each carry their own copy of workspace_root().

**Proposal:** Move the workspace gates into a dedicated test-only crate (e.g. reify-workspace-gates) that verify-scope treats as touched by any manifest change, leaving reify-build-utils with its own subject. Alternatively, if the carrier is kept deliberately, state it in the crate description and in review/briefing.yaml. This is a choice between two placements.

### R392 · fk-33bcae9b2dd4 · low · filed:12421
`crates/reify-constraints/src/decompose.rs::domain_of_auto` — comments, h13

Comments stance: decompose.rs's production half (lines 1-640) is 56% comment lines (358 of 641), and much of it answers reviewers. Examples: 'review round 3, suggestion 2' (line 240), 'This ONE pass replaces the two that stood here (review round 3, suggestion 4)' (line 595), the multi-paragraph 'Why the match is EXHAUSTIVE' defence on widen_domain, and the arm-order defence inside domain_of_auto. S23 δ₁'s paths cover reify-constraints solver/**, trial.rs and cpsat.rs, and δ₂ covers registry.rs. decompose.rs is in neither leaf, though it is the routing core of the auto-param key scenario.

**Proposal:** Add decompose.rs to S23's residual sweep (θ) or δ₁. Move the review-round history and alternatives to commit messages, keeping each function's routing contract plus a pointer to discrete-cost-minimisation.md.

### R393 · fk-91a9eafcbf9d · low · filed:12421
`crates/reify-constraints/src/dependent_reads.rs::value_ref_ids_through_lambdas` — h1, h11

Within reify-constraints, `collect_value_refs` names two traversals with different rules. dependent_reads::collect_value_refs (via CompiledExpr::walk) collects ValueRef only and descends into Lambda bodies. The IR method CompiledExpr::collect_value_refs() also collects CrossSubGeometryRef and, for Lambda, emits captures without descending. Decomposition connectivity, objective expansion and the dependent-cell analysis use the first. lib.rs's undef classification and solver.rs's bound-derivation MENTIONS test (collect_underivable_in_leaf) use the second. The free fn's doc mentions only the CrossSubGeometryRef difference.

**Proposal:** Rename the free fn to say what it collects (e.g. plain_value_refs), and decide and document whether lambda-body refs count, in one place.

### R395 · fk-93bcf760ebcd · low · open
`crates/reify-constraints/src/solver/core.rs::solve_core` — h14, h13, tests, h6

solver.rs is 11788 lines: 4686 production lines and 7103 embedded test lines, with a field-set pin test module sitting in the middle of production code. The production code holds nine separable concerns: trial-value folding, residuals, the alpha robustness floor, gamma interval derivation, centrality/cost function, the Nelder-Mead core, the tradeoff blend, uniqueness verification and the ConstraintSolver API. They are not layered. The floor concern calls back into the core (constraints_witness -> solve_core_with_sd_tolerance under FeasibilityWitness), while the core calls the floor (synthesise_floor_constraints, floor_infeasible_diagnostic, objective_is_money), so the two form a call cycle. derive_param_intervals needs effective_bounds from the cost/bounds region while that region needs derived_seed_box from derive. The 143 embedded tests reach 34 of the file's 70 private items directly (e.g. solve_core, verify_uniqueness, classify_uniqueness, resolve_bounds, derive_from_expr, ConstraintCostFunction), so they pin internals rather than ConstraintSolver behaviour. The file carries 105 commits since 2026-07-06; the core function alone is ~450 lines. Its name, solve_core_with_sd_tolerance, describes a parameter every caller now passes as NM_SD_TOLERANCE, and it returns `unique: true` as a documented placeholder for callers to overwrite.

**Proposal:** Partition into a solver/ module tree layered trial < residual < derive(+extract_initial_point) < bounds/cost(+effective_bounds, default_bounds_for) < floor < core(+constraints_witness, which closes the cycle by living with the core or taking the re-solve as a closure) < tradeoff < uniqueness < api. Move tests to the ConstraintSolver seam or the layer's own interface, and rename the core once the tolerance parameter is gone.

### R396 · fk-7bb7b0b121a5 · low · filed:12422
`crates/reify-eval/src/appearance.rs::coating_appearance` — h11, h12, inv-SF-3

Heuristics 11 and 12: appearance.rs restates the stdlib's CoatingProcess and FinishProcess enums (surface_finish.ri:44, :78) as bare variant-name strings. coating_appearance matches "Anodize"/"Electroplate"/"PowderCoat"/"Paint"/"Passivate" with a `_ =>` arm that returns a generic Satin appearance. finish_modulation matches "Polished"/"Lapped"/"Ground"/"Brushed"/"BeadBlasted"/"AsCast" with `_ => return base_appearance.clone()`. Neither arm emits a diagnostic. A variant added to either .ri enum therefore renders as the default look with no compile error and no warning, so a declared intent is silently dropped (INV-SF-3). The two lists match today; nothing enforces that they keep matching.

**Proposal:** Make the variant tables exhaustive against the stdlib enum (e.g. a test that loads surface_finish.ri and asserts every CoatingProcess/FinishProcess variant has an arm), or emit a coded warning from the default arms.

### R397 · fk-23f520f22f28 · low · open
`crates/reify-eval/src/engine_constraints.rs::Engine.dispatch_constraints` — h2, h4, comments

dispatch_constraints implements one algorithm: peel RepresentationWithin, bucket the rest by registered target, run each bucket, and weave results back by index. Around that sit three performance short-circuits (no-registry/no-RW fast path, all-RW, no-RW-after-peel) plus the no-registry pass-through. Each short-circuit rebuilds a ConstraintInput and calls self.constraint_checker.check itself. The function has 6 exits, 5 checker invocations and 5 ConstraintInput constructions in 205 code lines, plus 220 comment lines, most of them defending the fast-path guards' allocation cost.

**Proposal:** Keep the single peel-bucket-weave path, with the fallback bucket as one checker call, and drop the special-case exits or reduce them to one guard. Move the cost argument to the commit history.

### R398 · fk-72f83d1ef8c0 · low · filed:9027
`crates/reify-eval/src/engine_constraints.rs::Engine.measure_dfm_rules` — h12, h3

measure_dfm_rules already knows each measurement's kind statically (DfmRuleKind::Overhang/Draft, thickness pair). It still reports through reify_stdlib::dfm_diagnose with a builtin-name string ('unsupported_overhang_faces', 'min_draft_angle', 'min_wall_thickness', 'min_feature_size_measure') and an untyped Value verdict whose meaning varies by arm. For overhang, wall and feature, Bool(true) means violation, the opposite of fits_build_volume's polarity. For draft the verdict is List[Bool draft, Bool undercut] by position. dfm_diagnose's `_ => Vec::new()` arm means a misspelled name emits nothing. Under the C1 rule ('never a false Violated') emitting nothing is also what a conforming or unmeasurable verdict does, so a typo is indistinguishable from a pass. Rule recognition is likewise duck-typed by field-name strings ('severity' as Enum 'DFMSeverity', 'applies_to', 'max_overhang_angle', 'draft_angle', 'min_feature_size'), and the severity/applies_to prelude is repeated in dfm_rule_spec and dfm_thickness_spec.

**Proposal:** Have the engine call typed violation constructors (overhang_violation(severity), draft_violation, ...) or a typed DfmVerdict enum, and keep the string entry point only for the language-level builtin hook in reify-expr.

### R399 · fk-747e27932117 · low · open
`crates/reify-eval/src/engine_constraints.rs::Engine.measure_gdt_conformance` — h11, comments

measure_gdt_conformance rebuilds three engine views that already exist elsewhere. First, a prelude+module trait registry, built inline twice (here and in enumerate_gdt_callouts) although structural_query::build_trait_registry exists and check_constraints_against_templates uses it. Second, a prelude+module template_by_name map, built twice with the same 'module wins' override. Third, a live-realization-handle injection keyed by realization.name, also done in measure_dfm_rules into a different container, with a comment pointing at it by a stale ':842-854' cite. The 'is this a GeometricTolerance' test (template lookup + satisfies_trait_bound) appears three times.

**Proposal:** Build one GD&T context (trait registry, template lookup, augmented values) once per check and pass it to enumerate_gdt_callouts, measure_gdt_conformance and measure_dfm_rules.

### R400 · fk-9e6d548589d8 · low · open
`crates/reify-eval/src/realization_content.rs::project_realization_read_handle` — h11, comments, h1

The Sdf/Voxel arm of project_realization_read_handle bypasses the three helpers the other content arms share (resolve_realization_kernel, memoize_projection, degrade_projection). It inlines its own memoize and two degrade tails, and resolves the kernel by the hard-coded openvdb_kernel_name() rather than node_data.produced_kernel. The surrounding prose is stale. The module header says 'γ … will REPLACE the Mesh/VolumeMesh arms', but γ has landed. degrade_projection's doc says it is shared with 'the not-yet-wired Sdf / Voxel arm', which is wired and does not call it. RealizationProjectionStore and its get/insert carry `#[allow(dead_code)] // … silenced until step-4 wires it` although project_realization_read_handle now calls both.

**Proposal:** Route the Sdf/Voxel arm through memoize_projection/degrade_projection, resolving the kernel from produced_kernel. Delete the stale allows and header lines.

### R401 · fk-240270804762 · low · filed:12422
`crates/reify-eval/src/realization_read_test_support.rs::seed_kernel_realization` — tests, comments, h7

Tests stance: the realization-read γ seam tests (realization_read_gamma.rs and realization_content's tests, through realization_read_test_support) seed Engine's private realization_handles map and graph.realizations directly, instead of building a realization through Engine. realization_read_gamma.rs:7-13 justifies this as 'the production build path can't deliver a Value::GeometryHandle to a compute target until task 4091', and realization_content.rs:31,41 treat 4091 as future work. Task #4091 is done: it merged 2026-06-26 (dddf42b693), wiring elastic_static's VolumeMesh demand. So the seeded private state stands in for a path that now exists, and the prose justifying it is stale.

**Proposal:** Re-drive the γ seam test through a compiled .ri whose @optimized compute target receives a realized VolumeMesh (the path #4091 delivered), delete the private-state seeding helpers, and drop the stale 4091 deferral prose. S2 ι/ζ (#8534) is touching the same module's prose.

### R402 · fk-9063f57c1daf · low · open
`crates/reify-eval/src/realization_staleness.rs::sub_consumers_the_reverse_index_drops` — h11, h12

sub_consumers_the_reverse_index_drops re-implements the reverse index's GeomRef::Sub resolver (deps.rs resolve_geom_sub_edge / resolve_sub_ref / resolve_sibling_ref). It routes on the same meaningful string, a '.' in the operand selects cross-entity vs same-entity, using its own split_once('.') and its own exporter map. The two are kept in step by a mirror test (the_dropped_operand_rule_agrees_with_the_reverse_index), not by sharing code, although both live in reify-eval and the resolver is only module-private.

**Proposal:** Expose a pub(crate) `deps::sub_operand_resolves(name, consumer, &member_index) -> bool` and call it here. Longer term, give GeomRef::Sub a structured {sub: Option<..>, member} payload.

### R403 · fk-01d48351bb9a · low · filed:12422
`crates/reify-eval/src/selector_resolve.rs::resolve_against_face_normals` — h11, h9, h13

Selector resolution is implemented twice. resolve_with_attributes (live kernel) and resolve_against_carried_topology (kernel-free) each carry their own copy of the Union/Intersect/Difference composition with first-seen order and HashSet dedup. resolve_leaf_against_carried re-implements the ByNormal predicate of faces_by_normal 'byte-for-byte', so the PRD §7.2 two-way parity that the doc says holds 'by construction' actually depends on two copies staying identical. Inside resolve_leaf, the ByRole, CreatedByFeature and SplitByFeature arms repeat the same collect-filter-sort-map table walk three times. The resolver also closes a module cycle: resolve_leaf calls crate::selector_vocabulary_v2 twelve times, while selector_vocabulary_v2.rs imports seven names back from topology_selectors.

**Proposal:** Factor one generic compose(node, leaf_fn) over SelectorNode, used by both resolvers; extract a shared normal_within(normal, target, tol) predicate. Put the resolver in its own module above topology_selectors and selector_vocabulary_v2 so both become leaves.

### R404 · fk-d0569c316d46 · low · filed:9136
`crates/reify-eval/src/structural_classifier.rs::classify_cell` — comments, h13

In this slice's eval modules, production code is outweighed by prose, and the prose is largely reviewer-answering history rather than rationale the next agent needs: 'The divergence is deliberate and is pinned by…', 'Residual risk … accepted on the same terms', 'verified 2026-06-27', 'Do NOT fix the extra level…', 'Measured, not assumed, by…', 'This used to be a mirror… Task #6170 retired it'. classify_cell carries 181 doc lines and 24 body comment lines over 27 code lines. relate_solve's fix history since 2026-07-06 is dominated by repairs to this prose rather than to code.

**Proposal:** Move decision rationale to the cited PRDs (precision-nominal-representation-guarantee, declared-intent-consumption-accounting) and the measurement or defence prose to commit messages and task records. Leave each function a short contract plus a pointer.

### R405 · fk-9f2a530a6921 · low · filed:9019
`crates/reify-eval/src/tolerance_combine.rs` — h6, h1

tolerance_combine.rs is named and documented as the 'Output-occurrence × active-purpose tolerance combiner', but combine_demanded_tolerance is one of five unrelated responsibilities it hosts. The others: RepresentationWithin recognition, evaluation, C-BOUND bound table and export refusal; a trait-refinement walk (conforms_to_trait/conforms_to_output, consumed by bom_report); and Output export-spec extraction (OutputTarget/OutputExportSpec), which routes on string type and variant names ('OutputFormat', 'STEP', 'STL', 'ThreeMF', 'Display', 'STEPVersion', 'AP203', …). The trait walk and export-spec reader say they were co-located to satisfy a task directive ('share one Output-recognition path'). Nothing about tolerance connects them.

**Proposal:** Split along the five groups: representation_within.rs (matcher, eval, C-BOUND, refusal), output_spec.rs (typed from the compiled enum, not variant strings), the trait walk deleted in favour of reify_compiler::satisfies_trait_bound, and tolerance_combine keeping only combine_demanded_tolerance. Each split file passes heuristic 13 because the only cross-import is downward, from tolerance_scope to the matcher.

### R406 · fk-ee411fb016d2 · low · filed:12421
`crates/reify-kernel-conformance/tests/occt_gmsh_attributed_conformance.rs` — tests, h1, kind:coverage

Tests stance (a conformance claim that cannot fail): occt_box_attributed_volume_preserves_face_attribution asserts only `vm.boundary.is_some()` plus the structural volume-mesh checks. GmshKernel::mesh_surface_to_volume_attributed unconditionally sets `volume.boundary = Some(report.boundary)` (gmsh kernel_real.rs ~830), so the assertion is always true. A producer that matched zero faces (Some(empty), the case #8113 described) or attributed nodes to the wrong faces would pass. The test name promises face-attribution preservation that it never checks. This is the 'conformance passes but is vacuous' pattern the briefing's kernel-seam key_decision warns about. The attributed arm is slated for deletion by meshing-service ε #8288 (#8113's content was ported there), so the replacement conformance arm should assert the C5 invariants (every face ordinal has ≥1 triangle, every boundary node exactly one entry).

**Proposal:** Until #8288 lands, assert that each of the box's 6 face anchors owns at least one attributed boundary node. Make #8288's conformance replacement assert C5's invariants.

### R408 · fk-9bdc5186f6a1 · low · filed:12421
`crates/reify-kernel-gmsh/src/kernel_real.rs::TRAIT_DISPATCH_MSG` — h1

Every refused GeometryKernel method on GmshKernel (execute, query, export, tessellate) returns TRAIT_DISPATCH_MSG: 'Gmsh trait dispatch through GeometryKernel::execute is not yet routed for Mesh→VolumeMesh; call `GmshKernel::mesh_to_volume` directly.' That is no longer true. Since #8965/#8968, Mesh→VolumeMesh is routed through the VolumeMeshing capability: GmshKernel::volume_meshing() returns Some(self), and engine_build reaches it via kernel_calls::mesh_surface_to_volume. The error tells a caller to bypass the trait route that production uses. The module doc says the same thing ('trait dispatch through GeometryKernel::execute() continues to error with a descriptive message that points callers at mesh_to_volume').

**Proposal:** Reword the refusal to name the capability, e.g. 'gmsh serves only VolumeMeshing; reach it through GeometryKernel::volume_meshing()', or use the shared unsupported_op/unsupported_query helpers the other kernels use, and fix the module doc.

### R409 · fk-a0ce1853f2da · low · filed:8971
`crates/reify-kernel-manifold/src/kernel.rs::manifold_from_reify_mesh` — h7, h11

The INV-GEO-1 mesh-contract posture (Enforce/Warn) has two homes with different sources, and only one of them is reachable through the Engine.

Engine home: Engine reads MeshContractMode::from_env() at construction (engine_admin.rs:285), exposes pub set_mesh_contract_mode, and threads the value explicitly through RealizationOpsInput to the eval-side conversion handoff (engine_build.rs 3588/4455/5793/6299/12490 → 8461).

Manifold home: the Manifold kernel's ingest ignores all of that. It reads its own process-global `static MODE: OnceLock<MeshContractMode>` from the same env var on first use. The GeometryKernel trait carries no mode parameter.

The two agree only while the env var is the sole input. An Engine configured with set_mesh_contract_mode(Warn), which today only mesh_contract_handoff_diagnostic.rs does, warns at the eval handoff while Manifold ingest still enforces whatever the process env said when the first mesh was ingested.

**Proposal:** Pass the posture to the kernel. Either add it to the ingest call (or to a per-operation options struct the Engine already threads), or have Engine push it at registration through a kernel configuration method. Delete the kernel-local OnceLock so MeshContractMode::from_env has one caller.

### R410 · fk-3a828bb1d2be · low · filed:12421
`crates/reify-kernel-occt/src/execute.rs::execute` — h10, h11, h2

Argument validation in execute's arms has two mechanisms. Some arms call the op_args validators (validate_positive_finite, validate_all_positive_finite, validate_plane_normal, validate_extrude_distance). Others spell the same checks inline. The axis-magnitude check `mag_sq < RUST_AXIS_MAG_SQ_MIN`, with its hand-computed sum of squares, appears in Rotate, RotateAround, ExtrudeInfinite and Arc. Per-component is_finite chains are written out in Translate, Rotate, RotateAround, ApplyTransform, ScaleNonUniform, ExtrudeInfinite and LinearPattern2D (twice). Non-negative-finite checks in Cone and Wedge are inline ifs. Messages differ in shape ('must not be zero-length' vs 'has zero/degenerate magnitude (mag_sq=…)'), and only some name the offending values. This adds decision points to a 1100-line match and makes a new floor or message change an N-site edit.

**Proposal:** Add op_args helpers for the repeated shapes (validate_axis(axis, label), validate_finite(&[f64], label), validate_non_negative_finite) and route the inline arms through them, so each invariant has one message format that names its values.

### R413 · fk-8ca67633aec1 · low · filed:8531
`crates/reify-kernel-occt/src/op_args.rs::extract_length_f64` — comments, h13

Production comments in lib.rs navigate by line numbers that have all drifted. extract_length_f64 points to `geometry_ops.rs:482`/`:523` for required_length_value(s); those now sit at 615/839, and lines 482/523 are unrelated code. shell_solid_faces says "Structural copy of draft_faces (lib.rs:1597)"; draft_faces is at 1995. The execute arms cite "lib.rs:2167-2174", "lib.rs:2398-2418 pattern" and "lib.rs:2742"; each now lands inside unrelated code. The production half also carries 43 task/escalation references in comments.

**Proposal:** Replace each line cite with the symbol name (e.g. `draft_faces`, `required_length_value`).

### R416 · fk-19b6bca89aca · low · open
`crates/reify-kernel-openvdb/src/ingest.rs::map_interpolation` — inv-sf-5, h1, comments

Importing a .vdb grid that declares Quadratic interpolation silently swaps in Cubic, and Staggered becomes Linear. The only notice is a warning that reads 'mapping to Cubic for v0.2' / 'mapping to Linear for v0.2', under DiagnosticCode::InterpolationDeferred, and the doc says 'deferred to v0.2'. The project is past v0.6, no task is cited, and the lossy substitution has no owner: a placeholder that is loud but unowned, which INV-SF-5 (placeholders-owned-and-loud) forbids.

**Proposal:** Either file an owning task and cite it in the warning and doc ("#NNNN"), or decide that the mappings are the permanent policy and reword the warning to state the substitution without a version promise. This choice is for the owner of imported fields.

### R420 · fk-2a84de05271f · low · filed:12430
`crates/reify-stdlib/src/geometry.rs::datum_fault_diagnostic` — inv-sf-1, h10, kind:deep-read

A degenerate datum construction gives a root Undef with no diagnostic. eval_plane_through (collinear points), eval_axis_through (coincident points), eval_midplane (antiparallel normals, na+nb=0) and eval_frame_at (x parallel to z) each return Value::Undef when direction_value or normalize3 fails. The shared classifiers they read (classify_plane_through_args, classify_axis_through_args, classify_midplane_args, classify_frame_at_args) check only arity, decoding and LENGTH. DatumFault has two variants, NotLength and Shape, so geometry::diagnose -> datum_fault_diagnostic gets Ok/None for a degenerate call and reports nothing. reify-expr's emit_undef_builtin_diagnostics therefore emits nothing either. The sibling dir() builtin handles the same fault class loudly: direction::diagnose maps DirFault::Unnormalisable(DirectionFault) to E_DegenerateDirection (DiagnosticCode::DegenerateDirection). So `plane_through(a, a, b)` is a silent undef while `dir(0,0,0)` names its fault. That is the unexplained-root-undef case INV-SF-1 forbids, and the degeneracy invariant is enforced non-uniformly (h10).

**Proposal:** Have each datum classifier compute the derived direction and return DatumFault::Degenerate(DirectionFault), taken from UnitVec3::from_vector's Err, so eval and diagnose read one judgement as they already do for NotLength. datum_fault_diagnostic would then render it with DiagnosticCode::DegenerateDirection, naming the operands (collinear / coincident / antiparallel / x parallel to z). Pin each arm with a behaviour test through eval_builtin plus diagnose.

### R421 · fk-dd366a5fb84d · low · open
`crates/reify-stdlib/src/geometry.rs::eval_frame_at` — h11, h10, kind:defect, kind:cross-module

Datum and orientation constructors judge 'degenerate' by four tolerance policies. (1) eval_frame_at's x-parallel-to-z test is normalize3(cross3(z_hat, x_in)), which rejects only an exactly zero norm. orientation's orient_look_at uses normalize_vec3_arr(cross3(up, z)) with the same exact-zero rule. Worked example: frame_at(o, dir(1e-13,0,1), dir(0,0,1)) gives cross = (0, 1e-13, 0), which is accepted, so the function returns a Frame whose x axis (1,0,0) is set by the 1e-13 perturbation and not by the user's x. (2) eval_axis_through, eval_plane_through and eval_midplane mint through direction_value -> UnitVec3::from_vector, which rejects magnitudes <= DIRECTION_DEGENERACY_FLOOR (1e-12, reify-core/src/direction.rs). eval_plane_through applies that absolute floor to cross3(u, v) of two SI-metre difference vectors, which is an area in m². A non-collinear triangle with 1 µm sides (|u||v| = 1e-12 m²) is therefore rejected as collinear. (3) Quaternion degeneracy: geometry::normalize_quat_input rejects norm_sq < 1e-24 (norm < 1e-12). Its doc says the old f64::EPSILON gate was 'needlessly strict'. orientation::normalize_quaternion, which frame_to_frame, orient_* and orientation_from_basis use, rejects norm < f64::EPSILON. (4) The small vector kernels are copied: cross3 appears in geometry.rs, orientation.rs, linalg.rs and reify-constraints relate_solve.rs (plus joints' cross), and quat_mul in orientation.rs and relate_solve.rs.

**Proposal:** Give 'degenerate vector' and 'degenerate quaternion' one home each. Route every derived axis, normal and basis vector through UnitVec3::from_vector, scaling cross products of length vectors by the operands' magnitudes (or normalising u and v first) so that the floor is dimensionless. Delete normalize3, normalize_vec3 and normalize_vec3_arr. Pick one quaternion floor and keep only one normaliser. Move cross3, dot3 and quat_mul into one shared module (for example beside UnitVec3 in reify-ir) that both crates import. Add behaviour tests for the near-parallel frame_at and orient_look_at cases and for the micrometre plane_through case.

### R423 · fk-152e4fb58bd7 · low · filed:9229
`crates/reify-stdlib/src/stackup.rs::parse_chain_checked` — h10, h1, h12

Heuristic 10, informatively: parse_chain_checked folds three unrelated failures into StackupError::DimMismatch. They are a chain item that is not a Map, a 'distribution' value that is not a Distribution enum, and a Distribution enum with an unknown variant. diagnose reports all three as 'E_StackupDimMismatch: contributor field must be a finite LENGTH scalar', which names the wrong cause and no offending value or index. Heuristic 12: the distribution also round-trips through strings. contributor_asym's parse_distribution returns a &str ('Normal'/'Uniform'/'Triangular'), make_contributor_map stores it, and parse_chain_checked re-matches the same three strings into the private Distribution enum, so the variant list is written twice in one file.

**Proposal:** Add StackupError variants for a malformed item and an unknown distribution, each carrying the item index (and variant name), and make parse_distribution return the Distribution enum used by both paths.

### R424 · fk-452afde2698e · low · filed:6942
`crates/reify-stdlib/src/trig.rs::eval_trig` — h10, inv-AD-1, h11, kind:defect

Heuristic 10 (one invariant, enforced uniformly) is broken at runtime in the transcendental builtins. Forward trig checks its argument's dimension: trig_input (helpers.rs:102-118) rejects any non-ANGLE Scalar, so sin(5mm) is Undef as the briefing scenario says. The inverse trig, exponential/log and hyperbolic arms take a different path. asin, acos, atan, atan2, log, log10, exp, sinh, cosh and tanh go through unary_f64/binary_f64 (helpers.rs:31-49), which call Value::as_f64. as_f64 (reify-ir value.rs:1638-1645) returns si_value for ANY Scalar and discards its dimension. So asin(0.5mm) silently returns an Angle of asin(0.0005), exp(5mm) returns exp(0.005), and atan2(3mm, 2s) returns a value from mixed dimensions, all with no diagnostic. The compiler documents these arguments as 'accept dimensionless Real' (math_signatures.rs:120, :406) but never checks them; that compile-time half is already #6249. Under INV-AD-1 this is an unchecked path that turns a Length into an Angle.

**Proposal:** Add one dimensionless_input(v) helper beside trig_input (Real/Int, or a DIMENSIONLESS Scalar) and route the inverse-trig, log/exp and hyperbolic arms through it, so asin(5mm) is Undef just as sin(5mm) is. Fold this into #6249's scope as its runtime half.

### R425 · fk-cf0495976195 · low · filed:12421
`crates/reify-step-import/src/lib.rs::StepImportProvider::with_clock` — h1, h10, kind:stub

build.rs's require(NativeDep::Occt) panics when OCCT is absent, and reify-kernel-occt always emits REIFY_OCCT_SONAME (falling back to "7.8"), so the has_occt cfg is always on and occt_soname() is always Some. with_clock still maps None to Unavailable("this build has no OCCT"), and the crate doc promises that error: an arm that cannot be reached, documented as a behaviour (h1). Pending #8957 owns removing the has_occt cfg in these files, but its signal does not cover the dead arm.

**Proposal:** Within #8957's sweep, make occt_soname() return &'static str, and delete the dead arm and its doc sentence.

### R426 · fk-8d92217a1d17 · low · filed:12421
`scripts/check-manifold-deps.sh::occt_hint` — h1, comments

The operator-facing 'WHY THIS IS FATAL' text that the preflight prints on every red native-dep arm describes the pre-#8935 stub world. occt_hint says that without OCCT 'reify-kernel-occt's build.rs never emits has_occt, so its #[cfg(all(test, has_occt))] module and its ~25 #![cfg(has_occt)] integration binaries are not compiled AT ALL — the suite reports zero tests REPORTED'. dep_hint (shared by gmsh_hint and openvdb_hint) says the same for gmsh and openvdb. Both are false today. require() panics on absence, so the build fails rather than going green. The adoption-ratchet rows native-cfg-gate-kernel-{occt,gmsh,openvdb} hold every has_* cfg read in those crates at 0, so no such gated module exists. The same file's header, under 'THE FAIL-CLOSED RULE', states the current truth: the build fails closed and these arms are only the fast first failure. Task 8935's review commit ea96810ad5a ('retire stale stub-era rationale left in comments') cleaned the comments but missed these runtime err strings. The same stale claim has spread into review/briefing.yaml's what_working_means.

**Proposal:** Rewrite occt_hint's and dep_hint's fatality paragraph to the header's rule: the build would fail anyway in require() after minutes of compile, and this arm says so in seconds. Remove the surfaces varargs from gmsh_hint and openvdb_hint, since they list test surfaces that no longer vanish. Do not add a test that pins the new wording.

### R427 · fk-f5fb770394e4 · low · filed:12423
`dark-factory-orchestrator.yaml` — comments, h1, h11

Since the Python cutover, scripts/verify.sh is a 3-line shim. The restart-tier config and a hook still name its deleted internals as the owners of behaviour. In dark-factory-orchestrator.yaml: 'CARGO_MAKEFLAGS is owned solely by scripts/verify.sh apply_env()' (the owner is now reify_verify/environment.py::_jobserver); 'verify.sh's _RELEASE_DELTA_SKIP decision block (verify.sh:1160-1177)', 'verify.sh:1575-1576' and 'verify.sh S4' (now releasescope.decide_release_delta and testregion.RELEASE_SKIP_MARKER); 'the DO_TYPECHECK && !DO_LINT guard at verify.sh:351' (now build._cargo_check); 'psi_gate()'; and '(mirrors verify.sh:431)'. hooks/project-checks attributes select_staged_whole_tree_gate to verify.sh, but it now lives in reify_verify/selection.py. The yaml is 1,588 lines, of which 1,317 are comments (83%), with 31 file:line cites. What is new beyond the carried line-number finding: these are ownership claims about a body that no longer exists, not just drifted line numbers, so an agent following them to change jobserver or release-skip behaviour edits nothing.

**Proposal:** Replace each verify.sh internal named in the yaml and hooks with a pointer to the owning reify_verify module::symbol, or delete it when the verify-pipeline-knobs.md digest already covers it. Do not use line numbers.

### R429 · fk-84cc54a4208e · low · filed:12423
`scripts/assert-module-scc.py` — h9, h10

The machine-checked layer model covers only the compilation spine. assert-crate-dag.sh (B1-B6, run by crates/reify-build-utils/tests/crate_dag_assertion.rs) constrains 4 of the 36 workspace packages: core, ast, ir and syntax. PLAYER's .jcodemunch.jsonc assigns 13 crate src dirs to 7 layers, emits only Low findings, and leaves 23 packages unassigned. The unassigned set includes every kernel, reify-solver-elastic, reify-stdlib, reify-constraints, reify-compute-contract, reify-mesh-morph, reify-test-support, reify-audit, reify-fdm, reify-gcode, reify-shell-extract and reify-geometry.

Every inversion this seat measured lies in that unassigned band:
- compute-contract -> solver-elastic;
- solver-elastic -> kernel-gmsh;
- kernel-occt -> (optional) mesh-morph -> eval;
- audit -> test-support -> eval;
- expr -> fdm -> gcode;
- constraints -> stdlib (re-export only).

The layer file's own comment for expr ('depends on core + ast + ir + stdlib') already omits reify-fdm. Intra-crate module cycles, such as reify-eval's 24-module SCC, are checked by nothing.

**Proposal:** -

### R432 · fk-7c32441975a6 · low · open
`scripts/gc-worktree-targets.sh::remove_target_under_lane_lock` — h10, h11, kind:invariant, kind:cross-module

lib_lane_lock.sh claims sole ownership of the lane lock: 'No reify script derives the path or opens the lock FD itself (adoption-ratchet rows lane-lock-path-construction and lane-lock-exec-open hold that at zero)'. scripts/gc-worktree-targets.sh does both, with `lock="$1.lock"` and `exec {lock_fd}>>"$lock"`, for the same <worktree>.lock convention, which its header names as dark_factory's verify_cancel.lane_lock_path. The ratchet rows do not catch it because their path glob is scripts/*warm-lane*.sh. The row's ERE would match `$1.lock` through its `[${][0-9]` arm if the glob covered the file. The script also uses the lane lock as a liveness oracle. It runs `rm -rf <worktree>/target` whenever the lock is free and target/'s own mtime is older than MIN_AGE_HOURS. The repo invariant (CLAUDE.md Warm lanes, PRD §8.4) says the flock is never held across an implement-phase build. The script's header admits this and calls the mtime 'a weak signal'. Unlike thin and gc, it has no live-process-reference gate. Its safety therefore rests on being installed only on a verify host by dark_factory's install_laptop_merge_verify_trim.sh, and the script never checks that. Its default sweep root, $HOME/src/reify/.worktrees, exists on the primary host too.

**Proposal:** Widen the two lane-lock ratchet rows to every script that can name a lane lock (scripts/*.sh, with refresh-warm-base's ${gen}.lock still excluded by the ERE), so the lib's ownership claim is enforced. Then either give gc-worktree-targets.sh a live-reference check before the rm (the file must stay self-contained, so ship lib_live_refs.sh beside it in the installer), or make it refuse to run outside a declared verify-host role.

### R433 · fk-b0abbccfe141 · low · filed:9184
`scripts/jobserver-balancer.py::main` — h4, comments, h12

Heuristics 4 and 12, and the Comments stance. main() is 224 lines (594-818). FIFO lifecycle, owner stamps, seeding, signal setup, the whole per-tick control loop (sense, pressure stage, idle counter, decide, give-back suppression, transfer) and shutdown cleanup are all inline. The tick therefore has no seam a unit test can drive. Its stage outputs are bare strings ('hold'/'release' from pressure_decide; 't2m'/'m2t'/'none' from decide) dispatched by if/elif equality. About half the body is prose, including reviewer-answering text such as 'Confirmed safe against jobserver-canary.sh (review comment 4, round 2)', a sub-millisecond ORDER NOTE race defence, and 'Tests assert the PARTITION PROPERTY, not a numeric value'.

**Proposal:** Extract a `tick(state, fds) -> state` function with enum actions, and keep main() as setup, the loop and teardown. Move the review-defence prose to the commit and PRD homes. Pair with ρ (#8727), which already moves the balancer's unit oracle to stdlib unittest.

### R436 · fk-47015a73be38 · low · open
`scripts/reify_verify/build.py::_compose` — h10, kind:invariant, h3, tests

The merge gate's two coverage invariants are enforced by different mechanisms. Scope: the role table enforces it. scope.resolve_scope widens any request to --scope all when ROLE_TABLE[role].force_scope_all, with a notice and a Widening value. Profile: nothing in verify enforces it. build._compose sets profile_selection = invocation.profile_arg or role_policy.default_profile, so `DF_VERIFY_ROLE=merge verify.sh test --profile debug` plans a merge run with no release pass and prints no warning (confirm._recordings uses the same `or`). The briefing's first key scenario, 'merge forces --profile both', holds only because two caller texts omit or pin the flag. Each is guarded by grep over source text: test_hooks_call_verify.sh greps the yaml's `^test_command:` line for the absence of '--profile', and test_release_mode_in_test_command.sh Test 8 and test_hooks_call_verify.sh grep hooks/pre-merge-commit for 'all --profile both --scope all'. A second effect follows. The harness dep-info check is emitted only as after_debug_pass (testregion.steps -> _after(spec, Profile.DEBUG, ...)), and policy.refuse_partial_dep_info_check ties it only to force_scope_all. So a merge run given --profile release silently drops it as well.

**Proposal:** Hold the merge profile in the role table, as scope already is. Add a RolePolicy field (for example required_profiles or force_profile_selection) and resolve it in one place beside resolve_scope. A narrower --profile under that role is then either widened with a notice, mirroring Widening.ROLE_FORCES_ALL, or refused with exit 64. Then retire the yaml/hook greps in favour of a behavioural assertion on `--print-plan=json` under DF_VERIFY_ROLE=merge --profile debug. Choosing widen or refuse is a design decision.

### R437 · fk-d892d96ab852 · low · filed:12423
`scripts/reify_verify/confirm.py` — comments, kind:convention

The confirm module docstring carries a 'KNOWN GAP' paragraph (added in f458365f530, task 12226). It describes a wrong answer: a red detect record goes unread beside a stale same-tree recording, so a preflight red is answered from old manifest ids with exit 0 or 100. The paragraph names no owner. The gap is tracked as pending #12284, but the docstring does not cite it. By the briefing's TODO-tracking convention, a known wrong behaviour stays a known_gaps candidate until a task owns it. By the Comments stance, its rationale belongs in that task with a pointer from the code.

**Proposal:** Shrink the paragraph to one line citing #12284 (for example 'Known gap: a red detect record is not read when a leg recorded ids — #12284'). Leave the analysis in the task.

### R438 · fk-b2717f17bfa4 · low · open
`scripts/reify_verify/knobs.py::CONFIRM_JUNIT` — h11, kind:deep-read, h1, kind:defect

Where nextest writes its JUnit report is decided by gen-nextest-config.sh, which appends `[profile.default.junit] path = "reify-confirm.xml"`. nextest has no --junit CLI flag, and the path resolves under <target-dir>/nextest/default/. verify restates that fact as the knob REIFY_VERIFY_CONFIRM_JUNIT, default 'target/nextest/default/reify-confirm.xml', with the meaning 'JUnit report nextest writes'. That name lies. Setting the knob moves only verify's readers and never the writer. The readers are confirm._subset_pass/_report_ids, testcounts._junit (the dark-factory test-count attestation), journal (the --junit boundary) and nextest.ConfirmRecording (the recorder's --junit). All four join the knob to repo_root, so they also ignore CARGO_TARGET_DIR/CARGO_BUILD_TARGET_DIR, which canon_run.build_dir_for honours. A related defect: confirm._scratch_dir derives the scratch dir as `junit.rpartition('/')[0] if '/' in junit else junit`. A slash-less value therefore puts the scratch dir *inside* the report's file name ('reify-confirm.xml/confirm-child'), and a mkdir failure is suppressed. The only user of the knob as an override is tests/infra/executor_harness.py, whose stub cargo copies a report to wherever the knob points. It is a test seam presented as an operator knob.

**Proposal:** Give the report path one home. One option: gen-nextest-config.sh prints, or takes as an argument, the JUnit path it configures, and verify carries it on NextestConfig. Another: verify computes the path from the target dir and the generator's constant, and stops exposing it as a knob. Make the harness redirect through that seam. Separately, make _scratch_dir use the parent directory (Path(junit).parent). Choosing which side owns the path is a design decision.

### R439 · fk-e93a8c49f99f · low · filed:12423
`scripts/reify_verify/policy.py::ROLE_TABLE` — h3, h11, h10

DF_VERIFY_ROLE (task|merge|offline|background) is decided by 19 inline string comparisons at 16 decision sites in scripts/verify.sh. There are also strict `= "merge"` exemptions in scripts/cpu-admit.sh::cpu_admit and scripts/lib_test_semaphore.sh, and tests/infra/run_all.sh's _RA_INBOUND_ROLE snapshot. Each site hard-codes one per-role property: default profile, CARGO_PRIO class, heavy exclude/select, no-fail-fast, release wall, forced scope=all, jobserver FIFO, release delta skip, attempt-0 sidecar, background ledger, release selector, gui-feature skip, wholesale vs selective infra pool, and the plan NOTE. The `merge || background` disjunction is spelled out 5 times. Adding the background role (task 5210) took 4 GREEN step commits in verify.sh plus follow-up amendments correcting its rationale (b454053d8a, 6204b1e219). The run_all pre-build comment concedes that background reaches an admission-gate-free block and that the fix 'is to route background through compile_gate()/psi_gate()'. No single place declares a role's admission property.

**Proposal:** One role-policy table: a single `case "$DF_VERIFY_ROLE"` that sets named properties (ROLE_DEFAULT_PROFILE, ROLE_FORCE_SCOPE_ALL, ROLE_PRIO_CLASS, ROLE_INFRA_TIER=wholesale|selective, ROLE_HEAVY=exclude-eligible|only|none, ROLE_FAIL_FAST, ROLE_ADMISSION_EXEMPT, ROLE_RELEASE_WALL). Every site reads a property instead of comparing the role. Export ROLE_ADMISSION_EXEMPT so cpu-admit.sh and lib_test_semaphore.sh read it instead of each re-testing `= merge`.

### R440 · fk-f1d5b4963f7e · low · filed:12423
`scripts/reify_verify/scope.py::_gui_pinned` — h11, h10, kind:derived-copy

decide_scope classifies tests/prd-gate/fixtures/*.ri edits by membership in two hand-maintained space-delimited literals in verify.sh. _RUST_COUPLED_RI_FIXTURES (40 names) is the set of fixtures named by tracked *.rs. _GUI_COUPLED_RI_FIXTURES (145 names) is the set of EXPECTED_CLEAN pins in gui/src/__tests__/reifyGrammarCorpus.test.ts. Both copy facts that live elsewhere. test_verify_scope.sh's PG-DRIFT and PG-DRIFT-GUI re-derive both sets from source and fail on divergence, so the derivation already exists, but only in the guard. verify.sh is a verify-pipeline file, so every registration forces the full gate. A crates/** change that starts reading a fixture does not select test_verify_scope.sh on the task lane, so the missing registration first surfaces in the merge-tier run_all pool. Four more copies have the same shape. select_cheap_ptodo_gate's extension list copies ptodo.rs::is_swept_ext, and its guard checks only one direction. pdiag_swept_path and pdoccover_input_path copy Rust predicates. select_harness_kloc_guard hard-codes a 5-crate literal with no drift guard at all, although tests/infra/harness-layout-lib.sh::harness_layout_consolidatable_crates is the source of truth; its comment points at the test's CONSOLIDATABLE_CRATES instead.

**Proposal:** Make the coupled sets data, not code: one tracked manifest (or the pin list moved out of the .ts into a data file the vitest test also reads) that verify.sh and the guard both consume. Alternatively, compute the Rust set in decide_scope with the guard's own git-grep predicate (sub-second on the hook path). Call harness_layout_consolidatable_crates instead of the crate literal.

### R441 · fk-4a78d1b3b214 · low · filed:12423
`scripts/seed-warm-lane.sh` — h11, h12, kind:cross-module

Seed's exit-code vocabulary (0, 1, 2, 64, 70, 75, 76, 77) is defined only in seed's prose and re-stated by hand in dark-factory's git_ops._seed_rc_to_unavailable docstring, and the copies have drifted. DF's docstring says of 76: 'DORMANT: no shipped seed-warm-lane.sh emits 76 today'. Reify's seed has exited 76 at its base-absent guard since 3291bd16328 (2026-07-04, task 4989). Task 8624 has just added exit 70 (LANE_LOCK_NOT_HELD), which reaches DF only through the catch-all FAULT arm, with no named entry. DF's mapping code is still correct for 76, so the cost is misleading guidance at the seam, not wrong routing.

**Proposal:** Publish the exit codes as data seed can print, for example `--exit-codes` beside `--capabilities`, or as one table in a doc both sides point at. Correct DF's 76 note when DF 6855 touches the same probe.

### R442 · fk-8c800edc9296 · low · filed:12423
`scripts/seed-warm-lane.sh::CAPABILITIES` — h11, h12, tests, comments, kind:cross-module

Task 8670 made the capability set data, readonly CAPABILITIES=(--assume-lane-lock-held --distinct-lock-refusal-rc), but the flag set is still spelled in several places. The parser arms spell each flag literally. CAP_BASE_FLAGS in test_seed_warm_lane.sh hand-copies the seven base flags. CAP_EXPECTED pins the two literally. CAP-B9e keeps CAPABILITIES equal to the parser by running an awk extractor over seed's source text (_cap_parser_flags): an ad-hoc parser of an internal artifact, and the same test-reaches-source shape the tests stance flags. Commit f87026527ac deleted the three 'must stay a LITERAL' notes on the grounds that 'dark-factory no longer needs to text-grep seed's parser'. At DF main, git_ops._seed_script_supports still decides by `flag in _seed_script_text(...)`, a substring search of the lane's file. The companion switch, DF 6855, is pending. So the constraint still binds, and reify's side no longer records it anywhere. The surface itself is vacuous-with-live-owner (DF 6855), which is legitimate.

**Proposal:** Make the parser accept a flag only if it is in BASE_FLAGS or CAPABILITIES, both arrays in seed: one arm loops over the arrays, so equality holds by construction. CAP-B9 then needs only the behavioural checks (B9a-c), and the awk extractor and CAP_BASE_FLAGS go. Until DF 6855 lands, restore a one-line pointer saying that dark-factory's substring probe still reads this file's text.

### R443 · fk-882bde3953cf · low · filed:9320
`scripts/seed-warm-lane.sh::_close_inherited_fds` — tests, h11

Tests stance (test access to internals is an interface smell) and heuristic 11. test_seed_warm_lane.sh reaches seed-warm-lane.sh's private helper by source text. V18 extracts the shipped `_close_inherited_fds` body with `sed -n '/^_close_inherited_fds() {$/,/^}$/p' "$SCRIPT"` (5214). It sources the body into a probe, then builds its mutation control by awk substring replacement of the eval line. V8, V13 and V17 (4896-5190) lint seed's whole source with an awk DETACH predicate that requires every backgrounded `&` line to carry a stdout redirect, `_close_inherited_fds` and `</dev/null`. That predicate, `is_detach` with `/[^&>|]&[[:space:]]*$/`, is a hand copy of `_flock_fork_offenders`' is_detach in test_flock_detached_fork_guard.sh:162-164, kept in agreement by a comment saying it 'borrows' the definition. The private helper has no public seam, such as a sourced lib function, so its contract is pinned through regexes over the production file's layout. Moving the helper into a lib or reformatting its closing brace would silently empty V18's fixture, which only a grep sentinel guards.

**Proposal:** Move _close_inherited_fds, which a future thin and gc consumer would also need, into a small sourced lib with its own hermetic test. Move the DETACH predicate into one shared test lib used by both guards.

### R446 · fk-cee9ca6b041a · low · filed:12423
`scripts/warm-lane-gc.sh::_do_reclaim` — h4, h2

_do_reclaim is one 337-line function (135 code lines) with indent depth 6. Pass 1 and Pass 2 each re-implement the same sequence: flock acquire, live_ref_present gate, act, release. Outcome accounting (reset, removed, preserved, preserved_live_ref, reset_cold) is incremented inside nested branches, with preserved_count bumped at 10 separate sites. The branch for a seed that refused to certify nests the probe, discard and rm-failure decisions five levels deep.

**Proposal:** Use per-entry functions _reset_lane and _remove_orphan that each return one outcome token, a shared _with_entry_gate <entry> <fn> for the flock and live-ref check, and a single tally case in each loop.

### R447 · fk-7dba1d7f3f47 · low · filed:12423
`scripts/warm-lane-gc.sh::_usage` — h1

warm-lane-gc.sh's operator-facing --help names a component by its PRD leaf letter. It says 'reset via α seed primitive', '--seed-script PATH Path to α seed primitive' and 'instead of the α reflink-reseed clone'; warm-lane-gc-sweep.sh does the same with 'δ sweep', 'ε reclaim', 'γ disk-guard' and 'fail-to-α'. A reader must open docs/prds/warm-lane-pool-space-safety.md to learn that α means scripts/seed-warm-lane.sh. CLAUDE.md already rejects Greek-letter aliases in task cites for the same reason: they do not resolve without a lookup.

**Proposal:** In gc's _usage text, replace α with the seed-warm-lane.sh name and phrase the reflink-reseed clone in plain words. Apply the same change to the sweep's help text.

### R448 · fk-cb27e6ba131b · low · filed:9126
`slug:infra-test-navigation-prose-rot` — comments, h13

The navigation prose in this slice's large files is unverified and has mostly rotted. File:line cites into large scripts are nearly all wrong: every verify.sh line cite now lands on unrelated code. Examples: verify.sh:1283 for the tree-sitter-generate leaf, now 3858; :3636/:3661 for the plan markers, now 4559/4593; :718/:725 for the scope diff sites, now 1751/1758. The six 'caller obligation, scripts/seed-warm-lane.sh:63-79' cites now point at the FD-9 lock contract, while the obligation text is at line 85. gc.sh 'line 417/461' are now 600/500, and run-all-classification.manifest:229 now names another member. Header block indexes omit most blocks: warm_lane_audit lists 1 of 20, warm_lane_pool 6 of 16, warm_lane_gc 16 of 17 (no H). The slice also carries 18 esc-NNNN pointers as rationale, which no dispatched role can read. test_verify_scope.sh states the policy once ('no line number: the previous cite had already drifted'), but no gate enforces it.

**Proposal:** Cite by function or symbol name, not line, as test_verify_scope.sh already does for cited_test_path_citations. Add a cheap lint, in the ptodo-ratchet style, that rejects '<file>.sh:<digits>' in tests/infra comments. Drop header block indexes and keep the in-place '# Block X' headers as the map.

### R449 · fk-4186fb4f7289 · low · filed:9123
`slug:line-number-citations-in-infra-prose` — comments, h11

Infra prose points readers at code by file:line, and those pointers drift silently. In a sample of 13 in-repo path:line pointers from this slice's files, 7 no longer land on what they describe. test_nan_safe_ordering_guard_wired.sh cites elastic_static.rs:4243 for `#[cfg(test)] pub(crate) fn extract_pressure_loads`, which now sits at 5376. test_jcodemunch_index_reify.sh cites jcodemunch-index-reify.sh:496-503 for the word-split seam, now about 649-654. test_jcodemunch_index_units.sh cites with-jcodemunch-serve.sh:248-257 for 'enumerates the four sites'. test_nextest_absent_lib.sh's self-references ':36-41' and ':183-188' and its test_verify_semaphore_wiring.sh ':198' (now 204) have drifted. plan_capture_lib.sh's 'verify.sh:3636' header marker is now at 4559.

**Proposal:** Cite by symbol (file::fn, or a `# BEGIN <marker>` the code already carries), not by line number. Where a line pointer must stay, have test_cited_test_paths_resolve.sh's referential-integrity mechanism resolve symbol anchors.

### R450 · fk-465b5eec51e2 · low · filed:9125
`slug:line-number-citations-in-infra-test-prose` — comments, h11

Infra-test prose cites other scripts, and itself, by line number, and the cited lines have moved. tests/infra holds 334 file:line citations. Of 44 citations I checked in this slice, 34 point at the wrong line. Every citation into scripts/seed-warm-lane.sh is stale: ':1133' is now 1651/1653, ':563' (exec 9>) is now 1005, ':663' (RESEED_TRASH_DIR) is now 1216, ':171' (_SCRIPT_DIR) is now 193, and ':1666/:1668' are now 1764/1766. All warm-lane-gc.sh citations are stale, 9 of 10 run_all.sh citations are stale (offset about +193), and 7 of 10 self-citations in test_seed_warm_lane.sh are stale ('~L1140' is now 1369; 'L1199-1221' is now 1414-1446). Both big files record being bitten already: test_slot_timeout_marker.sh says 'every line-number cite into test_helpers.sh ... went stale', and test_seed_warm_lane.sh says 'an amendment to this same task had to repair a set of numeric citations'.

**Proposal:** Cite by symbol or a stable marker, as both files already do in their newer prose (`_close_inherited_fds`'s doc-comment, '§9.5 inv.13'). Add a lint, next to test_cited_test_paths_resolve.sh, that refuses new `<file>.sh:<digits>` citations in tests/infra prose.

### R454 · fk-9c99c0223cb3 · low · filed:8712
`tests/infra/test_reify_audit_ptodo.sh` — h11, h4, h10

Scenarios (d), (e), (f) and (g) are copy-transpositions of one recipe: git-init repo, marker assembled from vars, inline sqlite3 CREATE TABLE plus seed, run, UPDATE to pending, rerun, sentinel. The tasks schema is hand-copied 5 times, the Rust canonical being TASKS_DB_SCHEMA in crates/reify-audit/tests/common/schema.rs. The copying has already drifted. Scenario (e) calls "$REIFY_AUDIT_BIN" directly with 2>/dev/null, so it bypasses run_audit, the retry-plus-stderr-breadcrumb wrapper task #4800 added for this flake class. Scenarios (e), (f) and (g) emit @@HARDGATE_E/F/G_PASSED@@ sentinels, with comments claiming they fix silent_pass_on_failure, but no consumer exists. test_reify_audit_ptodo_orphan_hardgate.sh greps only C and D, so the stale-binary property is unpinned for (e) through (g).

**Proposal:** Factor one `_ptodo_hardgate_fixture <marker-line> <cite-id> <status>` helper that seeds through a single schema (read from the Rust test fixture or one shared .sql file) and always runs through run_audit. Then either have orphan_hardgate.sh assert every emitted sentinel, or drop the unconsumed ones.

### R456 · fk-d47473e4d8d8 · low · open
`tests/infra/test_verify_scope.sh` — h12, h3, tests

verify.sh exposes its scope classification to tests only as the prose comment line '# scope decision — RUN_RUST=$RUN_RUST RUN_GUI=$RUN_GUI RUN_OCCT_GATE=$RUN_OCCT_GATE RUN_GUI_VITEST=$RUN_GUI_VITEST' (scripts/verify.sh, plan-header emission). test_verify_scope.sh asserts on it by grepping the unanchored ORDERED substring. The field order is therefore a contract enforced only by a comment in verify.sh: 'every existing assertion greps this as the unanchored substring … survives a trailing append and does not survive a reordering', with the same note for the narrowing line. Plan_capture_lib has a typed per-field reader for exactly one field (plan_narrow_active). Every other field, and command-order claims such as freshness-before-cargo in test_tree_sitter_pipeline.sh, are read by substring or byte offset (ts_offset_of / ts_last_offset_of on 'cargo ') over prose plan text. GUI-lane assertions pin literal shell text ('cd gui && .*npm ci && npm run typecheck'').

**Proposal:** Emit the scope decision as a machine-readable record, either a stable '# scope-kv' line with unordered key=value tokens or a --print-plan=json mode. Give plan_capture_lib a plan_scope_field <dump> <NAME> reader, and make assertions compare per field. Express leaf-ordering assertions over a parsed leaf list rather than byte offsets in prose.

### R457 · fk-75e28dab2f08 · low · filed:12423
`tests/infra/test_warm_lane_gc.sh::_seed_stub_body` — h11, h4

test_warm_lane_gc.sh rebuilds the same per-block fixture inline. The base-generation layout that refresh-warm-base.sh owns (target -> target.gen.1 plus a sibling target.gen.1.lock) is hand-built at 29 sites. The seed-script stub exists as the helper _seed_stub_body (15 uses), yet 12 blocks still inline an identical 109-character copy. Each copy hard-codes the seed's positional contract (LANE_DIR="$2").

**Proposal:** Add a make_gc_fixture <root> helper that returns repo/worktrees/base with the gen layout. Replace the 12 inline stubs with _seed_stub_body.

### R458 · fk-092bdcd2e3df · low · filed:12425
`crates/reify-compiler/src/geometry.rs` — comments, h11, kind:convention

Follow-up work in this slice is recorded as curator-ticket ids (`tkt_…`) in production prose instead of `#NNNN` task cites. That breaks the briefing's TODO/citation convention and the Comments stance: a pointer the next agent cannot resolve by path does not count. There are six production sites: commands.rs:275 and :910, engine.rs:2955, :3121 and :5498, and large_stack.rs:20. Three more are in tests. commands.rs:906-912 states the evasion outright: the argv-launch residual of #5193 ('an argv-LAUNCHED GUI still paints stem-only files[].path') is 'Filed as a follow-up under ticket tkt_0RSMMJKNAYC6YCYNNNA86P9AYQ, not as a tracked-pattern comment, since the curator assigns the task id asynchronously'. A search_tasks paraphrase of that residual at 0.6 returns nothing, so from the code there is no way to tell whether the follow-up exists or is live, and the PTODO detector cannot see the marker.

**Proposal:** Resolve each ticket to its task id and rewrite the pointer as `#NNNN` (or delete it when the ticket was refused or combined). A reify-audit lane could flag `tkt_` in tracked source as an unresolvable cite.

### R459 · fk-e9cfb12170f4 · low · filed:12424
`gui/src-tauri/src/debug_server.rs::DebugServerState` — comments, kind:convention, h11

The owner of 'route debug writes through the EvalQueue' is named two ways. DebugServerState.evals ('Routing debug writes through it is #7854'), eval_queue.rs (the EvalProgress doc: 'the debug server's run_on_engine (#7854)') and docs/debug-mcp-contract.md ('runs outside the queue (#7854)') cite #7854, which is cancelled, subsumed by #8954 on 2026-10-14. commands.rs::reload_recording_failure and the large_stack.rs module doc cite #8954. Each of the three #7854 cites is an orphaned owner pointer.

**Proposal:** Re-point the three #7854 cites to #8954, or rephrase them as provenance.

### R460 · fk-19a30824e41b · low · filed:9174
`gui/src-tauri/src/debug_server.rs::confined_write_target` — h10, kind:defect

The #7816 confinement of AI write targets is checked separately from the write, and the window between them is unbounded. confined_write_target resolves the target with no lock held. The write happens later inside the seam's run_on_engine closure, which first waits for the engine lock, and that wait can last a whole queued evaluation. For reify_save_file the write is crate::commands::save_file_impl (std::fs::write), which follows a symlink at the resolved path. For reify_export it is the kernel exporter, opening the path. So a symlink created at a not-yet-existing confined path, or a directory swapped for one, during that wait redirects the write outside the design directory. The sidecar's claude CLI can write inside the design directory (it is the landlock workspace), so the requester itself can create that symlink. docs/debug-mcp-contract.md states this residual ('a directory swapped for a symlink between them can redirect the write'), but no task owns it: search_tasks finds only #8471 (screenshot save_path), and briefing known_gaps does not list it. The invariant is therefore enforced at check time only, not at use (heuristic 10, redundantly), and the residual is documented but has no owner, against the umbrella principle 'nothing-vacuous-and-unowned'.

**Proposal:** Re-check at use: open the resolved target with O_NOFOLLOW (or write to a temp file in the confined directory and renameat into it), then fstat-compare against the design directory. Or file a task that owns the documented residual.

### R461 · fk-3c4c1e4e6696 · low · open
`gui/src-tauri/src/debug_server_slot.rs::DebugServerSlot::ensure_live` — h10, h1

ensure_live sets live_port = Some(bound) as soon as the bind succeeds and then hands the listener to serve. In main.rs that spawns spawn_debug_server, which can still fail after the bind: serve_debug_routes' local_addr, TcpListener::from_std, or axum::serve. The failure only reaches eprintln!('Debug server failed'), and live_port is never cleared. is_debug_enabled, ModeState.debug_port and the REIFY_DEBUG_MCP_URL a later sidecar receives then all report a server that is not serving. The slot's doc defines live as bound ('task 7816's "live == bound"'), so the name live_port says more than the code guarantees.

**Proposal:** Have serve report a terminal failure back into the slot so the slot can clear live_port, or rename the slot's notion of liveness to 'bound' and make the consumers that need a serving server probe health.

### R462 · fk-65db0c1c9ef3 · low · filed:9278
`gui/src-tauri/src/diff.rs` — h13, inv-arch-1, h9, kind:cross-module

diff.rs is a re-export shim by its own account (heuristic 13). Lines 10-12 say `pub use crate::types::{StateDelta, delta_to_events, diff_gui_state}` exists 'so every existing crate::diff::{…} import path … is unchanged'. It also closes the reify-gui module cycle that INV-ARCH-1 carries as a baseline row (scripts/module-scc-baseline.json reify-gui: [diff, gui_state_schema, types]). The cycle runs: types invokes gui_state!, whose expansion calls `$crate::diff::push_serialized_event` (gui_state_schema.rs:328,367); diff imports crate::types::GuiState and re-exports types' generated items. push_serialized_event is macro support ('pub (bumped from pub(crate) for L5)'), not diffing, so it lives a layer above its only user. main.rs, eval_queue.rs, debug_server.rs and tests import the generated types through the shim path.

**Proposal:** Move push_serialized_event into gui_state_schema (beside diff_keyed/diff_whole). Import StateDelta/delta_to_events/diff_gui_state from crate::types, and keep diff.rs to advance_baseline/compute_delta over crate::types. Lower the baseline row in the same diff.

### R463 · fk-55213deb2362 · low · filed:8945
`gui/src-tauri/src/engine.rs` — h12, h11

engine.rs decodes eval-produced Values through ad-hoc string-keyed parsers: 11 `type_name == "…"` tests (BucklingResult, ElasticResult, TensegrityWire, TensegritySurface), 41 `fields.get("…")` reads over 32 field names, and 13 `Value::String("…")` map-key lookups (mechanism 'kind'/'bodies'/'at'/'world', multi-case 'cases'). The DisplayStyle/Appearance finish enum is mapped to u8 by two identical `"Matte" => 0, "Satin" => 1, "Gloss" => 2` blocks (extract_display_style_data, project_appearance). resolve_driving_params_from_ast also repeats its descriptor/joint-slot scan in both BindValue arms.

**Proposal:** Have reify-eval expose typed accessors (as detect_multi_case_result already does) for the result shapes the GUI consumes, and give the finish mapping one home.

### R464 · fk-70d435aa0170 · low · filed:8542
`gui/src-tauri/src/engine.rs` — comments, h1

engine.rs prose has measurably drifted.

**Stale line-number pointers.** 9 of its 16 line-number pointers point at the wrong code:
- '(:3259-3265)' for resolve_source, now at 3563 (pointer added 2026-08-31);
- 'engine.rs:30-44' for the atomic-commit invariant, which is now import lines;
- '(:3515-3529)' for collect_display_routing, now at 5746;
- 'commands.rs:539', which now points at a JSON projection;
- 'engine_build.rs:5440-5465' and ':5415-5424' for the DELTA CONTRACT, which is now at engine_build.rs:6101;
- 'module_dag.rs:607' for compile_project_with_entry_source, now at 677;
- 'analysis.rs:106' for set_capture_undef_causes, which is at 123.

**Misplaced doc blocks.** Three `///` blocks sit above the wrong item, so rustdoc and hover attach them to a neighbour:
- build_values' doc ('Build the Vec<ValueData>…# Freshness') runs into display_scalar's;
- build_template_node's doc ('Build an EntityTreeNode…# Preconditions') runs into collect_consumed_sibling_names';
- emit_auto_resolve_if_any's doc runs into drain_and_emit_warm_pool_events'.

As a result, build_values, build_template_node and emit_auto_resolve_if_any have no doc of their own.

**Proposal:** Replace the 16 line pointers with symbol names, and move the three doc blocks back onto build_values, build_template_node and emit_auto_resolve_if_any.

### R467 · fk-5c57b5f4d852 · low · filed:12424
`gui/src-tauri/src/tests/debug_write_tool_routing_tests.rs::every_anchor_this_module_cites_still_exists` — tests, kind:convention, comments

This test's subject is prose. It asserts that six function names cited by the test module's own doc comments (tool_defs, dispatch_tool, handle_reify_open_file, open_path_into_engine, open_source_into_engine_and_refresh_baseline, write_on_engine_and_refresh_baseline) still exist in debug_server.rs/debug_protocol.rs, and its failure message reads 're-point the prose at whatever replaced them'. The briefing convention says tests pin behaviour, never prose, and that comment-content invariants belong in crates/reify-audit detectors. Its secondary purpose, a non-vacuity check on FnIndex, is already covered by the corpus-sweep gate's own registry and seam counts.

**Proposal:** Delete the test. If FnIndex non-vacuity needs its own pin, assert it over an inline fixture source, as the other scanner tests do.

### R469 · fk-5067404e6b75 · low · filed:12424
`gui/src/__tests__/viewStateStore.test.ts` — tests, comments

The describe block 'viewStateStore — source comments' reads stores/viewStateStore.ts with readFileSync and asserts that a `// Mutations` divider comment is immediately followed by `function setVisibility(` and that a historical comment phrase is absent; a second test self-tests that regex. It pins comment layout, not behaviour.

**Proposal:** Delete the 'viewStateStore — source comments' describe block.

### R471 · fk-14171ae04e0e · low · filed:12424
`gui/src/debug/types.ts::ReifyDebugContext` — tests, h11, h13

The debug context keeps two legacy single slots whose only stated purpose is test injection: viewport ('kept for backward compat with direct-stub-injection tests') and feaMode ('kept for backward compat with direct-stub-injection tests exactly as `viewport` is'). Production pays for them in three places. Viewport.tsx writes window.__REIFY_DEBUG__.viewport on every mount and has a guarded delete on unmount. pickViewport has a fourth precedence rung for the slot. set_fea_channel falls back to ctx.feaMode. Each fact (which viewport, which FEA store) therefore has two registries in production code, so tests that seed the slot exercise a path the real app reaches only when the keyed map is empty.

**Proposal:** Move the tests that use direct stubs onto the keyed maps (ctx.viewports[id], ctx.feaModes[id]) through a small test helper. Then delete both slots, the Viewport write/delete, and the fallback rungs in pickViewport and set_fea_channel.

### R472 · fk-0819ab6ab79e · low · open
`gui/src/editor/Editor.tsx::Editor` — h6, h9, h5, h4, comments, kind:deep-read

Heuristic 6 (well-defined purpose) and heuristic 9 (deep modules): the client half of the LSP document lifecycle has no module of its own. It lives as closure locals of the Editor component: docVersions, versionKey, currentUri, fileOpsPromise, lspDebounceTimer, destroyed, sendDidChange, flushPendingLspChange and onceServerIsCurrent. Those locals are mutated from onMount (lines 218-705, a 488-line closure), three createEffects, the keymap, the rename sinks and onCleanup. The same component also builds the rename overlay DOM, the three WorkspaceEdit disk/store/LSP sinks, the two-channel diagnostics merge, the save keymap, nav history, and the store→view content sync. 322 of 943 lines are comments, many explaining ordering between those effects (comments stance). The cost is measured: in the last 3 days #7510/#7512 landed 12 commits here, and they left three pending point-fix follow-ups in this same lifecycle: #8596 (rename re-issues at stale coordinates), #8603 (a didChange can precede initialize/didOpen because sendDidChange is not chained on fileOpsPromise), and #8604 (didClose sent for documents never opened). The URI-spelling defect recorded separately here is a fourth. Each follow-up has to reason about the whole closure because the ordering invariant (open→changes→close per URI, one version sequence) has no owner that enforces it.

**Proposal:** Extract an LSP document session (for example editor/lspDocumentSession.ts) that owns open/change/close ordering, per-document versions under one key function, and flush-before-request. Editor then calls open(uri,text), change(uri,text), close(uri), syncForRequest() and keeps only the view wiring. Move the rename overlay and the WorkspaceEdit sinks into their own modules beside rename.ts. #8603 and #8604 then become invariants of that module rather than separate patches.

### R477 · fk-0b62433f5807 · low · filed:9072
`gui/src/types.ts::PersistentViewState` — h9, h13

types.ts is the TS mirror of gui/src-tauri/src/types.rs and has 0 import statements. PersistentViewState, an IPC type returned by bridge.ts readViewSidecar, nevertheless reaches up into two stores through inline import() types: stores/autoViewGenerator ViewDefinition and stores/viewportStore CameraState. types.ts:973 is the import graph's only cycle-closing deferred import, and it produces the graph's only hidden cycle, because autoViewGenerator.ts imports EntityTreeNode/VisibilityState from types. The Rust side defines both shapes in types.rs as ViewDefinitionData and CameraStateData, documented as mirroring the stores. So on the TS side the wire stratum does not own two of its own wire types.

**Proposal:** -

### R478 · fk-7bac6b0c5de3 · low · filed:12424
`gui/test/visual/railLengtheningGate.mjs::scanDeclarations` — h12, comments, h14

The rail-lengthening e2e gate decides whether a cell is a writable param with a default by scanning the .ri source with regexes (ENTITY_OPEN, MEMBER_DECL) and brace counting. It is a third frontend-side reading of .ri syntax, after the Lezer mirror and unitLadder's quantity grammar. Its docstring lists its own blind spots: braces in string literals, an opening brace on the line after the header, and a first '=' inside a type argument taken as the default. One of those is a documented false PASS. The backend already decides the same question structurally (resolve_param_default_span refuses a non-param or default-less cell). The file is 1553 lines, 737 of them comment lines (47%).

**Proposal:** Have the gate ask the engine rather than re-parse: use a debug or MCP read that reports each cell's declaration kind and whether it has a default literal, or assert on reify_set_parameter's refusal reason. Then delete scanDeclarations and findEditableParams, and move the remaining PRD-row prose to the PRD.

### R481 · fk-5e611b84370d · low · filed:8889
`crates/reify-stdlib/src/flexures/common.rs::classify_geometry_invalid` — h10, inv-sf-1, h11

PRB flexure constructor rejections are silent for every class except one degenerate-geometry check, and that check is enforced by redundant reconstruction (heuristic 10: 'a census that re-derives state ... is the smell'; INV-SF-1). Each family's parser returns Option: parse_beam_inputs, parse_notch_inputs, parse_bending_hinge_inputs, parse_let_inputs, parse_prismatic_inputs, parse_compound_inputs and parse_cartwheel_inputs. Every rejection collapses to Value::Undef with no reason. flexure_diagnose then re-derives the geometry from the raw args through classify_geometry_invalid. That function holds a second copy of every constructor's positional argument layout, keyed by 13 name strings (common.rs:449-479), and a second copy of the t ≥ L / t ≥ 2r rules the parsers already apply (e.g. beam.rs:75). A missing youngs_modulus, a non-positive width or E, a non-unit axis, or a wrong arity stays silent by design (diagnostics.rs:124-137; common.rs:441-443). S8 α2 #8889 moves the flexure advisories with 'byte-identical' signals, so it does not by itself give the silent classes a code.

**Proposal:** Have each parser return Result<Inputs, FlexureInputError>, with one error enum naming the failed field and its value. Have the constructor arm return it as a coded rejection (S8's Rejection) and delete classify_geometry_invalid's layout table.

### R482 · fk-a8df59509cdb · low · filed:12430
`crates/reify-stdlib/src/flexures/prismatic.rs::SMALL_DEFLECTION_FRACTION` — h11, comments

The flexure submodules restate shared facts instead of importing them from flexures/common.rs (heuristic 11, SPOT). prismatic.rs redeclares SMALL_DEFLECTION_FRACTION = 0.1 with a near-identical doc, although common::SMALL_DEFLECTION_FRACTION is pub(super) (prismatic.rs:41 vs common.rs:31). neutral_length_si is copied byte-for-byte in beam.rs:253 and prismatic.rs:138. diagnostics.rs hard-codes PRB_ANGLE_LIMIT_DEG = 5.0 beside the imported PRB_ANGLE_LIMIT_RAD = 5°, instead of deriving one from the other (diagnostics.rs:27 vs common.rs:14). The 13 constructor names live in three runtime lists: diagnostics::PRB_CTOR_NAMES, the classify_geometry_invalid match, and the per-module eval_* dispatch arms. A fourth list in the compiler, flexure_signatures::FLEXURE_CTOR_FN_NAMES, is kept in step only by a fixture test. Both neutral_*_si readers also turn a present-but-unreadable neutral argument into 0.0 (common.rs:212-219; beam.rs:253-259), a default-on-error pattern the briefing's 'errors must be noisy' convention prohibits.

**Proposal:** Import SMALL_DEFLECTION_FRACTION and one neutral_length_si from common.rs, and derive PRB_ANGLE_LIMIT_DEG from PRB_ANGLE_LIMIT_RAD. Have neutral_*_si return None on an unreadable present argument so the constructor rejects it.

### R484 · fk-2460331cb0ff · low · filed:8852
`crates/reify-stdlib/src/loop_closure_solver.rs::solve_loop_closure` — h12, h13, h7

Stdlib modules call their siblings by user-facing builtin name through the crate-root dispatcher (crate::eval_builtin), which walks the registry and the family dispatcher ladder. In joints.rs, transform_at's coupling arm recurses via eval_builtin("transform_at"), and the planar arm composes via eval_builtin("transform_compose"). The same function's origin step instead calls the typed crate::geometry::compose_transforms. screw/gear/rack_and_pinion call eval_builtin("couple"). loop_closure_solver::solve_loop_closure calls eval_builtin("joint_jacobian") once per free joint and discards the result; its only effect is a tracing::debug event that tests capture. Each such call is an untyped, rename-fragile edge: a failure comes back as Value::Undef, not a compile error.

**Proposal:** Expose typed pub(crate) Rust functions (transform_at(&Joint, &JointValue), compose, couple) that the builtin arms and the internal callers both use. Turn the KCC-γ availability probe into a direct tracing call, or drop it.

### R485 · fk-f148c0f9103c · low · filed:12430
`crates/reify-stdlib/src/loop_closure_value.rs` — h13, h11

#8829 step-4 deleted the stdlib JointKind and kept `pub use reify_ir::JointKind;` in loop_closure_value.rs so the old path still resolves. That is a re-export shim. Eleven references (loop_closure.rs, loop_closure_solver.rs, snapshot.rs tests) still name crate::loop_closure_value::JointKind. joints/, test_fixtures.rs and dynamics/eval.rs import reify_ir::JointKind directly. So the same type is reached by two paths, and the module doc of a JointValue module advertises the kind facts as living 'here'.

**Proposal:** Import reify_ir::JointKind at the eleven sites and delete the re-export.

### R486 · fk-49105d89fd7b · low · filed:8839
`crates/reify-stdlib/src/snapshot.rs::make_binding` — h13, h9

snapshot.rs and dynamics::eval import each other, and the binding constructor sits in the wrong layer. snapshot imports `crate::dynamics::eval::mass_properties_from_value`, and also `crate::resolve_body_mass`, a crate-root reach-back to a function defined in dynamics/eval.rs. dynamics/eval.rs calls `crate::snapshot::make_binding`, which was made pub(crate) for that one consumer according to its doc. make_binding is a constructor for a value type (`kind="binding"`). The `bind` validation in eval_snapshot, sweep (via eval_builtin("bind")) and dynamics all depend on it, but it lives in the FK-evaluation module.

**Proposal:** Move make_binding and the binding-shape validation into a small lower bindings module that snapshot, sweep and dynamics::eval all import downward.

### R488 · fk-6f4c08903a8a · low · open
`crates/reify-stdlib/src/trajectory/mod.rs::eval_trajectory` — inv-sf-5, kind:stub, h1, comments

`"piecewise_polynomial" => Some(Value::Undef)` is a permanent always-Undef builtin arm that cites no task, and the trajectory family registers no diagnose hook. The module docstring opens 'Trajectory stdlib module — `piecewise_polynomial` ctor and evaluator intrinsics', so it calls a stub the constructor. The trajectory-input-shaping PRD's §1 example code builds profiles with `piecewise_polynomial([...])`. A reader following the PRD gets Undef; the most it can get is the generic undef backstop warning, never a coded cause. The real constructor is the PiecewisePolynomialProfile(...) structure, which all five examples/trajectory/*.ri files use. Its only owner is #6007 (registry tau5, pending), whose scope is to ledger the stub, not implement it. reify-compiler's unresolved_function list calls it 'a permanent Value::Undef stub'.

**Proposal:** Remove the name, as for any rare feature: delete the arm and its unresolved-function row, fix the module docstring, and rewrite the PRD §1/§4.1 examples to use PiecewisePolynomialProfile(...). The alternative is to make piecewise_polynomial an alias that builds the structure. Either way the stub row leaves #6007's scope.

### R492 · fk-98f62f3f0562 · low · filed:8850
`crates/reify-stdlib/src/trajectory/tots.rs::TotsOutcome` — h12, h10

TOTS solver outcomes are named by diagnostic-code strings that the diagnostics system does not know and that never reach the user. TotsOutcome::code_str returns "W_TrajectorySolverNonConvergence" / "E_TrajectoryConstraintInfeasible". Neither exists in reify-core's DiagnosticCode, and code_str's only callers are tots.rs tests. Both input_shape dispatch arms map ConstraintInfeasible to a bare Value::Undef with no diagnostic, and NonConvergence to a normal-looking result. The PRD codes appear only in comments at those arms.

**Proposal:** Replace code_str with a typed DiagnosticCode mapping and emit it through the trajectory module's diagnose hook from the arm that produces the result.

### R494 · fk-bb91baa3ac34 · low · open
`.claude/skills/eval-core-store-validity/coverage.toml` — h10, kind:coverage, h11, tests

The five skills record what they cover in two different ways. Only store-validity has a machine-checked record: coverage.toml blob-pins 23 files, and tests/infra/test_eval_core_store_validity_record.sh enforces it. All 23 match HEAD. The other four keep prose 'Coverage record' tables plus a `git diff --stat` probe that an agent has to run by hand. Files that are central to those promises are in no machine-checked record. For trial-truth: view.rs, substitution.rs, serve/view_read.rs, serve/read.rs, serve/child.rs, resolve.rs. For released-once: held.rs, resource.rs, reach.rs, section.rs, job.rs, trim.rs, serve/section.rs. For snapshot-function: display.rs, intermediate.rs, waits.rs, limit_check.rs. Their behavioural tests still run in the gate. What can go stale without warning is each skill's 'Shown to fail' mutation evidence, which is the proof that those tests can fail: a change to serve/view_read.rs lands with nothing prompting a re-check.

**Proposal:** Use one record mechanism for all five skills: a coverage.toml per skill, or one shared table keyed by skill, all checked by the existing test_eval_core_store_validity_record harness generalised to every skill. Alternatively, record in the design-invariants census row that those four records are convention-only. This chooses a design: one uniform enforced record.

### R495 · fk-7701a3f302e3 · low · filed:12428
`crates/reify-ast/src/decl.rs::KeyedSubMemberEntry` — comments, h1

decl.rs production code (lines 1-2110) is 51.6% comment lines, and some of that prose has drifted. KeyedSubMemberEntry's doc says 'Keyed TYPE kind recognition, NodeId identity, E_DUP_MEMBER_KEY, resolution, eval, connect, and structural-classifier are deferred to downstream tasks (PRD tasks β/γ/δ/ε); only the grammar + AST shape + lowering are in scope here'. The same struct's `param_overrides` doc says 'The compiler compiles these in the parent scope into SubComponentDecl.keyed_member_overrides and applies them as per-key elaboration args'. SubDecl.derivation carries a '# Why this is boxed' section of byte-size measurements (232 bytes, 536→768, the clippy threshold), which is reviewer-answering prose for a commit message. SubDecl.spec_param_overrides still says 'The compiler acts only on ExprKind::Auto entries in this task … non-auto resolution is deferred to task ε'. tree-sitter-reify/grammar.js is 44.6% comments, with 36 task-cite/MEASURED/probe annotations. Its string_literal comment says `\{` 'is still handled by the seq('\\', /./) arm', which contradicts spec §2.4 ('`\{` is not a valid escape').

**Proposal:** Delete the task-progress and measurement prose from decl.rs and grammar.js docs. It belongs in the commit history. Keep one sentence per field stating what it holds. Resolve the `\{` contradiction with the string-escape fix.

### R496 · fk-43728fddd322 · low · filed:12428
`crates/reify-ast/src/decl.rs::walk_members` — h10, kind:convention, inv-sf-3

walk_members returns `ControlFlow::Continue(())` when `depth > MAX_MEMBER_NESTING_DEPTH` (32), cutting off the subtree with no diagnostic. No producer refuses member nesting deeper than 32: reify-syntax has no nesting check, and MAX_MEMBER_NESTING_DEPTH is referenced only in reify-ast. The compiler does not apply this bound to compilation. The walkers that inherit the silent cut-off include semantic checks: reify-compiler compile_builder::assignment_path_check, priv_redundant_lint (E_PRIV_REDUNDANT), dot_chain_lint and purpose_application all go through walk_all_member_bodies, and the §8.7 specialization check uses walk_specialization_scope_members. Members at depth 33+ are compiled but never checked. The decl.rs tests pin the cut-off as intended behaviour ('a param beyond MAX_MEMBER_NESTING_DEPTH must be cut off'). The input is pathological, but the briefing requires errors to be noisy.

**Proposal:** Enforce the bound at the producer: lower_member_list reports a ParseError naming MAX_MEMBER_NESTING_DEPTH when nesting exceeds it. The walkers can then treat the bound as an invariant (debug_assert) instead of a silent stop, or return a truncation marker that the checks report.

### R498 · fk-d2541e0026dd · low · filed:9187
`crates/reify-compiler/src/annotations/schema.rs::AnnotationSchema` — h1, h11, comments, kind:deep-read

Heuristic 1, informative names (a declaration that lies), with heuristic 11. Every SCHEMAS entry declares `on_extra: ExtraArgsPolicy::WarnIgnore`, and ArgSchema entries declare `required: true`. Neither field, nor `flag_set`, is read anywhere in the workspace. ExtraArgsPolicy::Error is never constructed. The real arg-shape and severity policy lives in the per-annotation `arg_check` fn pointers. A reader of the declarative table is therefore told a policy the code does not enforce, and the in-file comments keep two homes in sync by hand ('matching on_extra: WarnIgnore'). Five `#[allow(dead_code)]` attributes suppress the compiler's own report of this. Each cites 'later phases (δ, ζ, ι)' of docs/prds/annotation-args.md, Greek PRD-relative aliases the TODO convention rejects as malformed cites, and phase δ (#3555) and ε (#3556) are done. The allow on EvalTime/ArgType/ArgSchema is also stale: materialize.rs now reads eval_time, positional_index and ty.

**Proposal:** Delete the unread fields and the never-constructed variant, or make validate_via_schema enforce them (and drop the per-helper duplication). Remove the stale #[allow(dead_code)]s, and cite a live #NNNN for any phase still owed.

### R499 · fk-33801a7c7a36 · low · filed:6014
`crates/reify-compiler/src/builtin_registry.rs::registry_result_type` — h3, h11, comments

Builtin result typing has two mechanisms for one axis of variation (name -> result type). One is the reify-builtins registry this module fronts, which holds 7 rows. The other is a 22-arm string-predicate ladder in expr.rs over per-family modules: orientation_signatures, joint_signatures, flexure_signatures and list_helpers in this slice. Each family module spells every name twice, once in a name slice and once in a match arm, with a placeholder `_` arm. The prose that guides a change has drifted. The ladder's precedence comment lists 17 of the 22 arms. The orientation and joint module docs, and the ladder comment, say disjointness is pinned 'in the units.rs test module', but builtin_name_families_are_pairwise_disjoint lives in unresolved_function.rs. joint_signatures cites expr.rs:1718-1730 and '~line 1793' for an arm now at expr.rs:3738.

**Proposal:** Resume β (#6002) and the τ migrations so each family becomes registry rows and the ladder shrinks to one arm. Meanwhile repoint the disjointness references to unresolved_function.rs, drop the line-number anchors, and make the precedence comment point at the code rather than restate it.

### R500 · fk-ab6b5e3359ac · low · filed:12425
`crates/reify-compiler/src/compile_builder/units_phase.rs::phase_units` — h11, h12, inv-sf-6, tests, kind:cross-module

The duplicate-unit diagnostic decides the stdlib versus user-module provenance with `Some(m) if m.starts_with("std/")`. Here `m` is UnitEntry::source_module, an Option<String> that seed_prelude_units fills with `module.to_string()`. ModulePath's Display joins segments with '/', so the test only works because of that Display choice. It restates the std-tier rule that name_env::module_tier owns via STDLIB_ROOT_SEGMENT, and module_dag::follow_std restates it a third time with `module_path == "std"` (heuristic 11). The user-module arm prints the slash form ('already defined in module 'a/b''), while every other compiler diagnostic names modules dotted (to_dotted). All three duplicate-unit Errors are code-less: units_phase.rs holds 3 in crates/reify-audit/pdiag-baseline.txt (INV-SF-6). So the tests can only pin message text: diagnostic_coverage_checkpoint.rs::duplicate_unit_shadows_stdlib and m9_error_cases.rs match 'already defined in stdlib prelude'.

**Proposal:** Store the origin as ModulePath (or name_env::Origin/Tier) on UnitEntry rather than a String. Branch on name_env::module_tier. Render with to_dotted. Give the three errors a DiagnosticCode, lower the PDIAG row, and move the tests to code identity. No design choice.

### R502 · fk-400e69bbca2c · low · open
`crates/reify-compiler/src/lib.rs` — tests, h9, kind:coverage

Tests stance: test access to a module's internals is an interface-design smell. reify-compiler's crate root carries four `#[cfg(any(test, feature = "test-support"))] #[doc(hidden)] pub fn __*_for_test` shims. They exist only so integration tests can call private functions directly: annotations::validate_annotations, type_compat::infer_mul_div_result, builtin_registry::registry_result_type and builtin_registry::registry_owns. Each G-allow cites a DONE task (#3530, #5063, #6001) as its reason. The same file widens eight builtin-name families from pub(crate) to `pub use units::{...}` so reify-eval's registry_drift_tests can read them (lib.rs comment). reify-syntax repeats the pattern with `#[doc(hidden)] pub fn visit_structure_member_root_exprs`, which its doc calls 'a test-support helper and not part of the parser's production API'. The parity and registry-seam properties these tests guard are therefore pinned at private functions, not at compile()'s observable output.

**Proposal:** Drive the parity and seam tests through compile_source on .ri fixtures (static result type is observable in CompiledModule), or give the registry seam a narrow public query surface that production also uses. Then delete the __ shims and the test-only widening.

### R503 · fk-8871687e2407 · low · filed:12425
`crates/reify-compiler/src/member_access.rs` — comments, inv-doc-1, kind:deep-read

member_access.rs, moved out of expr.rs by #8631, is 53% comment lines in production (729 of 1356). Much of it is history and reviewer-answering prose ('reviewer amendment, robustness', 'belt-and-braces', task-by-task rationale). It also carries four stemless line cites that point into the file it left: ':3674' (incoming-poison short-circuit), ':3374-3394', ':3370' (purpose-subject sibling) and '~:3106'. member_access.rs is 1,360 lines, so none of them can resolve in their own file. The PLINECITE ratchet cannot see these: its grammar needs a file stem (`cache.rs:617`), so a bare `:NNNN` passes the gate. The same stemless form appears 7 times in functions.rs, 3 times in traits.rs and once each in entity.rs and conformance/checker.rs. builtin_families.rs (moved out of units.rs) is 58% comments, operator_typing.rs 50%.

**Proposal:** Replace the four member_access.rs cites with the enclosing symbol names (e.g. member_access_on_structure_like's poison short-circuit, the purpose-subject branch). Move the history prose to the commit or task record. Extend the PLINECITE grammar to bare `:NNNN` / `~:NNNN` in comments (a reify-audit change) so the gate covers this form.

### R505 · fk-8a59bdef8cbd · low · filed:8904
`crates/reify-compiler/src/operator_typing.rs::resolve_binop` — h12, h11

AST operators reach the compiler as strings (reify_ast ExprKind::BinOp/UnOp `op: String`). type_compat.rs then parses them ad hoc in several places that must agree with each other: resolve_binop and resolve_unop map strings to BinOp/UnOp, is_comparison_op keeps its own string set ("<","<=",...) that must match resolve_binop's comparison arms, and is_syntactic_zero_literal tests `op == "-"`. Outside this file, type_resolution.rs const-folding matches op.as_str() on "+","-","*","/" (line 449) and on unary "-" (line 488) without going through resolve_binop, and expr.rs:1858 tests `unary_op.as_str() == "-"`.

**Proposal:** Parse operators into BinOp/UnOp at the syntax boundary (ts_parser) so ExprKind carries the enum. is_comparison_op then becomes a method on BinOp, and the string parsers are deleted.

### R506 · fk-cb941b3d058e · low · filed:12425
`crates/reify-compiler/src/relation_signatures.rs::relation_delta_dof` — h11, h3, h12, h1

Each geometric relation's facts are spread across parallel string-keyed tables in relation_signatures.rs:
- `RELATION_FN_NAMES`
- `is_relation_shared_verb`
- `relation_fn_result_type`
- `relation_delta_dof`
- `relation_delta_dof_kinds`
- `relation_metric_slot`
- `relation_operand_datum`
- `check_relation_arg_types` (`name == "tangent"`, `name == "distance"`)

The 'only the arity-3 form is a relation' policy for angle, distance and offset is encoded as 10 separate `args.len() == 3` guards. Agreement is kept by comment: '…so all four offset arms agree'. offset's arity-2 form is resolved in yet another file (units.rs `datum_constructor_result_type`).

The test that pins rot+trans == ΔDOF iterates a third hand-written list (`curated`), not RELATION_FN_NAMES. The constant's own doc says '**9 names**', but it holds 10 (fasten was added).

**Proposal:** Use one `RelationSig` descriptor per relation: `{name, arity: Arity, operands: OperandPolicy, metric_slot, codim: Codim}`, where Codim is `Fixed{rot,trans}`, `ByDatum(fn)` or `Tangent`. Keep them in a single static table that every resolver reads. Tests then iterate the table, so adding a relation is one row.

### R507 · fk-d402f7243603 · low · filed:12425
`crates/reify-compiler/src/type_resolution.rs::resolve_parameterized_builtin_type_with_subst` — h3, h11

Type-expression resolution varies on two independent axes: substitution or not, and full Type vs DimensionVector result. Each combination has its own hand-written function: resolve_type_alias_expr, resolve_type_alias_expr_with_subst, resolve_type_alias_expr_to_dimension and resolve_type_alias_expr_to_dim_with_subst, plus the builtin pair resolve_parameterized_builtin_type and resolve_parameterized_builtin_type_with_subst. The 12-name parameterized-builtin table is therefore written four times: is_parameterized_builtin_name, two independent 12-arm `match name` blocks, and the drift-guard test list. The two builtin matchers have diverged. The base resolver's Scalar, Vector3 and Point3 arms classify dimension-param slots (classify_dim_slot, about 30 lines each, emitting DimParamKind). The subst variant's arms go straight to the dimension resolver. The drift test pins only the predicate's name set, so an arm added to or changed in one matcher is not caught in the other.

**Proposal:** Drive both matchers from one per-constructor table (arity, slot kinds, how to build the Type), with substitution as a parameter of a single resolver rather than a twin function.

### R508 · fk-dec861b7a4c0 · low · filed:12425
`crates/reify-compiler/src/type_unification.rs::type_mentions_conflicted_param` — h11, h3

reify_core::Type (41 variants) has no shared child traversal. So 'does any nested type satisfy P' is re-implemented as separate exhaustive matches that list the same inner-Type-bearing constructor set and differ only in the leaf predicate: type_mentions_conflicted_param (type_compat.rs) vs type_carries_type_param and type_carries_dim_param (reify-core overload.rs). Five more walkers repeat the same constructor classification: unify, substitute_type_params, normalize_type_guarded, walk_type_for_applied, Type's Display. Their doc comments say they are kept 'in lock-step' with each other. Exhaustive matching makes the compiler flag a missing arm, but not a misclassified one: a new inner-bearing variant listed as a leaf in one walker compiles fine.

**Proposal:** Add a `Type::children(&self) -> impl Iterator<Item=&Type>` (and `Type::any_descendant(pred)`) in reify-core, as the single exhaustive classification. Express type_carries_type_param, type_carries_dim_param and type_mentions_conflicted_param as one-line predicates over it. type_carries_trait_object's deliberately narrower walk stays explicit.

### R510 · fk-2e1e82c1d1c6 · low · filed:9139
`crates/reify-core/src/diagnostics.rs::hex_wedge_mesh_diagnostic` — comments, h6

reify-core exports a domain-specific, unwired public API: HexWedgeMeshOutcome plus hex_wedge_mesh_diagnostic, a hex/wedge swept-mesh outcome mapper belonging to the reify-eval volume-mesh dispatcher. It has no caller outside diagnostics.rs. Its 'Dead-code note' says wiring is 'blocked on VolumeMesh realization (task #2947)', and #2947 is cancelled. It also says it mirrors p2_substitution_diagnostic's status 'task #2991', which is done. The real blocker for the sibling helper is now #4746 (pending), cited only at engine_build.rs::p2_substitution_diagnostic. The cancelled cite is prose, not in TODO form, so the PTODO ratchet does not see it.

**Proposal:** Move HexWedgeMeshOutcome and hex_wedge_mesh_diagnostic next to p2_substitution_diagnostic in reify-eval, re-cited to #4746 (or delete them and let #4746 author them at the wiring site).

### R511 · fk-863955f49c19 · low · filed:9143
`crates/reify-core/src/ty.rs` — comments, h13, h9

ty.rs, the definition of the most widely shared type in the workspace, opens with a 305-line //! module doc before its first `use`. That doc declares itself 'the single normative home of the quantity-slot conformance rule', a rule implemented in reify-compiler's conformance/mod.rs (an upper layer). It is mostly ruling history and measurement prose: 'the corpus gate was re-run green at this HEAD', 'Task 6159 had corrected only what task 6159 itself authored', and an 'expired premise' section. It also points at the retired crate `crates/reify-types/src/value.rs` for Value::infer_type, which now lives in reify-ir/src/value.rs. Production prose share is 67.3%.

**Proposal:** Move the quantity-slot ruling to docs/ (or to the PRD it came from, dimensioned-construction-strictness.md §12) and point at it from conformance/mod.rs, the implementing site. Keep a short //! in ty.rs describing the type. Drop the measurement and history prose.

### R512 · fk-fa8ae17d5930 · low · open
`crates/reify-eval-core/src/executor.rs::Executor.advance` — h4, kind:deep-read, h2

`advance` runs about 120 lines and does six things. It dispatches to lookups and re-checks, polls under `catch_unwind`, tells progress, publishes a partial (which can end the run), closes dropped views, and then matches six `Posted` arms. The `Ask::Read` arm alone is about 40 lines with its own early returns. Because each step can mutate `self`, the body re-fetches the task three times through `expect("telling progress leaves the body")`, `expect("publishing a partial that does not end the run leaves the body")` and `expect("closing a body's views leaves the body")`. Those `expect`s carry the reasoning about which calls can remove the task, and none of it is in the types.

**Proposal:** Split `advance` into a poll step that returns a small outcome enum (finished / failed / posted, plus whether the run was ended by its partial) and a `serve_posted(key, posted)` that holds the six arms. Move the `Ask::Read` arm into its own method beside `read_through_view`. This does not choose between designs.

### R513 · fk-8aa22a06861f · low · filed:12431
`crates/reify-eval-core/src/executor.rs::Executor.keep_store_within_budgets` — comments

The crate's source carries 29 `esc-NNNN-N` citations ('as ruled, esc-10574-4', 'Leo's ruling of esc-10571-3'). Most come paired with a contract section, which is fine. Some lean on the escalation record alone: `keep_store_within_budgets` ends its doc with '(note N2 of that ruling)', and N2 appears in neither docs/evaluation-core-contract.md nor its amendment log. recorder.rs cites 'esc-10573-3, R2'. The Comments stance says a pointer into an escalation record does not count, because dispatched roles other than the steward cannot read it.

**Proposal:** Where the contract or its amendment log already holds the ruling, cite the contract section and drop the esc tag. Where it does not (N2), put the ruled sentence into the contract and cite that. This does not choose between designs.

### R514 · fk-42b03d538e63 · low · filed:12431
`crates/reify-eval-core/src/host.rs::Core` — h9, h11, comments

`Core` is a pass-through. Each of its 18 methods forwards in one line to an `Executor` method of the same name, and Executor's own `pub fn`s are the real surface. The contract prose is written twice: `evaluate`, `end`, `replace_demand`, `trim` and `last_final` each have a doc on `Core` and a second, differently worded doc on `Executor` that covers the same rules (contract 2.4, 4.4, 5.5, 10). That gives two prose homes per rule, and they can drift apart without anyone noticing.

**Proposal:** Keep `Core` as the documented public seam and cut the `Executor` docs on forwarded methods down to a pointer (`see Core::end`), or the reverse. Either way, give each rule one prose home. This does not choose between designs.

### R515 · fk-62ef74dcb3da · low · filed:12431
`crates/reify-eval-core/tests/eval_core/snapshot_function_wider.rs` — tests, h14, h13, kind:convention

Two test files import from files that are themselves test files. snapshot_function_wider.rs imports about 38 walk functions and constants from snapshot_function/gate.rs, which holds 52 #[test]s, and 8 more from snapshot_function/gate_runs.rs (16 #[test]s). store_validity_wider.rs imports `Extent`, `walked` and `walked_across_a_version_bump` from store_validity/gate.rs (19 #[test]s). snapshot_function/reached.rs has a function-local `use crate::snapshot_function::gate::a_measure_over_a_shape_as_requests` inside its test module. Heuristic 14's test rule says shared fixtures move down into a helper module first and a test file never imports from another test file. Four test files are also past the soft ceiling: toy.rs 2,350 lines, a fixture; sequences/reference/tests.rs 2,000; rested_on.rs 1,971; nested_views.rs 1,909.

**Proposal:** Move the walk definitions the wider tests share (the `*_as_a_chain` / `*_as_requests` walks, `Extent`, `walked*`) out of gate.rs/gate_runs.rs into helper modules with no #[test]s. The gate and wider files then both import from those helpers, and the function-local import in reached.rs becomes a module-level one. This does not choose between designs.

### R516 · fk-47d5d27fac43 · low · filed:12431
`crates/reify-eval-instances/src/declarations.rs` — comments, h11, kind:deep-read

declarations.rs opens with a module doc of about 105 lines that lists, kind by kind, what each declaration binds. The per-function docs (member, made_instance, opened_instance, holding_a_value, solves, port, supplied) restate the same facts, and the code ultimately states them through the binding-name constants. The same pattern opens step_map.rs (about 55 lines listing every space) and instance.rs (about 140 lines). This is a third prose copy of a contract the code already holds once, and nothing checks it. The same shape in engine_edit.rs is carried finding fk-de6e6f9e6b14.

**Proposal:** Move the binding roster to the PRD section it implements, or to the per-function docs alone. Keep a module doc that states the module's purpose and points there.

### R517 · fk-c69c239c4f1e · low · open
`crates/reify-eval-instances/src/step_map.rs::site_text` — h12, h9, kind:deep-read

step_map is 'the one map' between typed paths and core steps. It encodes structured values as text and parses them back through reify-core's path printer. site_text builds a fake path under an invented root definition `Site`, prints it, then strips prefix strings: the host text, '/auto[' and ']'. It panics if reify-core ever prints an auto step differently. site_of_text does the reverse by `format!`-ing a fake path and calling InstancePath::from_str. definition_text and definition_of_text do the same for DefinitionName, and that text is also parsed back at runtime. adapter/make.rs::Make::of_request parses reify-expr's MakeRequest.definition string and panics on failure, and adapter/open.rs::opened parses StructureInstanceData.type_name. declarations.rs::member_table_key embeds the same text in an InputKey name. reify-core's AutoSite has no codec of its own, and the core's StepKey offers only Name(text), Index and Chain.

**Proposal:** Give the AutoSite and DefinitionName keys one codec: Display/FromStr on AutoSite in reify-core (or a typed StepKey variant in reify-eval-core). Carry DefinitionName, not path text, in reify-expr's MakeRequest, so that no stage re-parses another stage's printed text.

### R518 · fk-f37f1db3a920 · low · open
`crates/reify-eval-instances/src/structure_value.rs::DECIDED_VALUES_FIELD` — h12, h10, kind:cross-module

The new core adds a third reserved string key to StructureInstanceData's user-field map: `@@decided`, a Value::Map keyed by relative-path text strings. Its doc says it 'takes part in equality, order and hashing, because reify-ir's overlay exclusion names only its own two keys'. So the three engine-metadata keys now differ in equality semantics because of where each was declared, not by any decision. Consumers repeat the reserved-key list. adapter/open.rs::opened filters fields against a hand array [DECIDED_VALUES_FIELD, MATERIALIZED_ANNOTATIONS_KEY, SOURCE_SPAN_KEY]. The corpus runner (value_match.rs) imports the constant to special-case it. The definition itself travels as path text in type_name and is parsed back (see the step_map finding).

**Proposal:** Have the new core carry decided values in a typed slot of the structure value rather than a reserved user-field key. Or, at minimum, have reify-ir own one 'reserved keys' set, with one equality policy, that every consumer filters through.

### R519 · fk-8918cd907cf6 · low · filed:12431
`crates/reify-eval-kind-checks/src/two_places.rs::check` — h10, kind:deep-read

`check` gathers SecondPlaceMismatch values that carry both places, both answers and the run counts, then shrinks them to `Mismatch::Differs{kind}` or `SecondPlaceRan{kind}`. A failing consumer assert reports only the kind id: not which half diverged, not the two answers, not B's run count (h10, 'informatively').

**Proposal:** Have Mismatch carry the two answers, the run delta and which core diverged.

### R520 · fk-96f77eb37ae0 · low · filed:12431
`crates/reify-eval-source/src/affect_closures.rs::AffectClosures` — h11, kind:cross-module

Two passes each define a private `Closures` type with an `absorb` that reports growth, and each hand-writes the same monotone fixpoint driver: build the definitions map from program and stdlib, order by table_walk::reachable, then loop over the order, absorbing closures_of_new until nothing grows. The two are can_read.rs::Pass::settled and affect_closures.rs::AffectClosures::settled. The traversal helpers are already shared through table_walk; the fixpoint driver is not.

**Proposal:** Factor the settle loop into table_walk (a generic `settle(order, closures_of_new)` over an Absorb trait), leaving each pass only its closure rule.

### R521 · fk-17ef84b428b3 · low · filed:12431
`crates/reify-eval-source/src/objective_terms.rs` — h9, kind:convention

lib.rs declares `pub mod objective_terms`, added by #11836 on 2026-12-17. It exports TermFrame, BracesFrame, terms() and re-exports Factor, Located, Term and TermUnits. No crate outside reify-eval-source references the module: reify-eval-instances, reify-eval-solve and the tests have no use of it. No public fn in it carries the G-allow marker the briefing's convention requires on a public producer with no production consumer.

**Proposal:** Make the module crate-private (`mod objective_terms`), or add G-allow markers naming the consumer leaf that will call it.

### R522 · fk-7bac006f31f8 · low · filed:12431
`crates/reify-eval-source/src/table_reads.rs::TableReads` — h1, h7, h8, kind:deep-read

TableReads ('what the table's constraints can read') also carries `affects: Box<TableAffects>`, what each source can affect, which is a different relation computed by a different pass. can_affect::set_affects clones the table's reads, overwrites the affects field, and writes the clone back through MemberTable::set_reads. A MemberTable is built with Default reads and filled by two passes that must run in order: can_read::record, then can_affect::record, the second documented as 'run right after'. Readers reach affects through `table.reads().affects`, so the accessor names one relation and returns another.

**Proposal:** Store affects beside reads on MemberTable (an `affects()` accessor of its own). Have the passes produce the finished table data together rather than patching a default-filled field.

### R523 · fk-b76f4d901c6f · low · filed:12422
`crates/reify-eval/src/compute_targets/load_cases.rs::run_load_cases` — comments, kind:convention, inv-sf-5

Ordinary-prose owner cites in the slice name done tasks:
- load_cases.rs::run_load_cases says 'cross-case warm-state reuse is task 4152'. #4152 is done and owned realization-cache reuse plus a CacheStats counter, never cross-case warm-state reuse, so the work has no owner.
- tests/harness_fea_solver_e2e/as_printed_material_e2e.rs says the CLI e2e 'is owned by FDM ε (#3787)'; #3787 is done.
- tests/harness_constraint_verdicts/objective_seed_parking_e2e.rs says 'owned by #6692/#6655'; both are done. The same comment also carries a file:line cite, `solver.rs:402-419`.

**Proposal:** Rephrase each as provenance ('introduced by #NNNN'), or re-point it at a live owner. For cross-case warm reuse, file an owning task or drop the claim. Replace the solver.rs line range with the symbol extract_initial_point.

### R524 · fk-73145187f8a6 · low · open
`crates/reify-eval/src/dirty.rs::compute_dirty_cone_with_realizations` — h11, h10, h1

The ValueCell BFS body, including the edge-#12 Compute→output-cell expansion, is written twice: in `compute_dirty_cone` and again inside `compute_dirty_cone_with_realizations`. The second copy differs by one extra realization re-seed. Only the realization-frontier loop dispatches on `NodeId` with an exhaustive `match`; both ValueCell loops use `if let` chains, so a new `NodeId` variant is silently treated as a leaf there.

The two functions also have different transitive closure. The plain one does not walk through realizations, and the doc of the other states 'every arm rounds toward INCLUSION'. Yet `compute_dirty_cone_with_realizations` has exactly one production caller, which passes an empty ValueCell seed set (engine_edit.rs:685), so its name describes an input it is never given.

**Proposal:** Use one walker, `dirty_cone(seeds: Seeds { cells, realizations }, policy)`, with a single exhaustive `match` on `NodeId` per frontier, and name it for what the edit path actually seeds.

### R525 · fk-262e1b441cdd · low · filed:12422
`crates/reify-eval/src/dispatcher.rs` — comments, h1

Doc prose in the slice has drifted from the code:
- 43 references to `reify_types` across 16 reify-eval src files, mostly intra-doc links. That crate was retired on 2026-05-27 (3f3da9f03dd).
- dispatcher.rs's determinism contract says ReprKind has '4 variants' and so 'terminates after at most 4 expansions', and dispatch's comment orders 'BRep < Mesh < Sdf < Voxel'. ReprKind (reify-ir geometry/handle.rs) has 5 variants, including VolumeMesh.
- engine_hash_algo.rs cites 'crates/reify-types/src/hash.rs:55-58', a line cite into a deleted file, and carries reviewer-answering prose ('This directly addresses reviewer issue #2').

**Proposal:** Re-point the reify_types links to reify_ir / reify_core. Correct the ReprKind count, or state the bound as 'one per ReprKind variant'. Replace the hash.rs line cite with ContentHash's Display impl, and move the reviewer-answering text to history.

### R526 · fk-ba1aa6d8a3b3 · low · open
`crates/reify-eval/src/engine_admin.rs::Engine.on_refine_trigger` — h10, comments

Engine::on_refine_trigger and Engine::invalidate_morph_source are `pub fn` with no production caller; only morph_producer.rs unit tests call them. Neither carries the `// G-allow:` marker the briefing convention requires for a public producer without a production consumer. Their dormancy is instead stated in rustdoc prose, under the 'Wiring status' and 'no such call site exists yet' sections, which name no task id. Heuristic 10 (uniformly enforced): the orphan-producer invariant has one marker mechanism that scripts/audit-orphan-producers.sh and reify-audit P1 read, and this site bypasses it. The G-tool orphan report flags on_refine_trigger as new versus its baseline. The consumer is filed: #8298 (pending) wires the GUI to call it at settled moments.

**Proposal:** Add `// G-allow: consumer pending #8298 (GUI settled-moment refine trigger)` above both fns, or fold that into #8298's scope so the marker goes when the call site lands.

### R527 · fk-c88bf8dc4754 · low · open
`crates/reify-eval/src/engine_admin.rs::realization_kernel_provenance` — h12, h11

Engine::realization_kernel_provenance formats each RealizationNodeId with `node.id.to_string()` into RealizationKernelProvenance.realization. It then sorts by re-parsing that string with `split_once("#realization[")` and `parse::<u32>`, falling back to (whole string, u32::MAX) for 'unrecognised format'. Meanwhile node.id already has the structured `entity: String, index: u32` fields, and reify-core/src/identity.rs owns the canonical parser, which uses rsplit_once and so differs from this split_once on entity names that contain the marker.

**Proposal:** Sort on (node.id.entity, node.id.index) before formatting.

### R528 · fk-c473cc3d0efa · low · open
`crates/reify-eval/src/engine_build.rs::current_eval_version` — h11

Version-id handling had three conventions: raw allocate-and-bump duplicated verbatim at 5 sites; a private current_eval_version() that engine_admin.rs could not call and so re-implemented as next_version_id.saturating_sub(1) with different edge semantics. Per-build reset invariants (feature_tag_table & co.) were hand-copied 3-line blocks at 4 entry points with no structural guarantee for a 5th table (proposed reset_per_build_state with exhaustive destructure).

**Proposal:** -

### R529 · fk-7378f0be931f · low · open
`crates/reify-eval/src/engine_demand.rs::Engine.add_demand` — h7, h9, tests

Engine exposes two mirrored pass-through method sets over DemandRegistry, one for the production registry (engine_demand.rs) and one for the observed registry (observed_demand.rs). The incremental mutators add_demand and remove_demand are public with no production caller. They are temporally coupled: the caller must call rebuild_demand_cone afterwards, and they skip the mark_demand_pruned_pending prune-safety step that set_demand_selective performs. Several inspection methods exist only for tests.

**Proposal:** Collapse the production mutation surface to set_demand_selective (or a single toggle that rebuilds and marks atomically), make add/remove private or delete them, and expose one read-only demand view for tests instead of per-field inspection methods.

### R530 · fk-82271f54167a · low · open
`crates/reify-eval/src/engine_eval.rs::emit_param_override_rejection_warning` — tests, h12

21 of the 35 Diagnostic::warning/error constructors in engine_eval.rs's production code carry no DiagnosticCode. These include the param-override type-kind and dimension rejections, unknown-structure, the three cycle errors, 'Constraint solver made no progress', and auto(free) non-uniqueness. reify-lsp's own guidance is 'match on the code, never on this prose'. For three of them, tests do not match on a code. Instead, the Engine keeps test-instrumentation counters: last_param_override_type_kind_rejections, last_param_override_dimension_rejections and last_sub_component_unknown_structure_errors. These are reset at the top of both eval and eval_cached and threaded by &mut through GuardedParamCtx and emit_param_override_rejection_warning's signature, and they are read only by tests via cfg(test-instrumentation) accessors. Production signatures carry test state because the diagnostic is not structured.

**Proposal:** Give these diagnostics DiagnosticCodes, have tests count by code in EvalResult.diagnostics, and delete the three counters and their threading.

### R532 · fk-c4c9f6271686 · low · filed:12422
`crates/reify-eval/src/geometry_ops/query.rs::is_geometry_consumer_call` — h9, h13, h6

reify-eval's 84 top-level modules contain one strongly connected component of 24 modules totalling 95,192 raw lines: cache, cell_commit, compute_persist, demand, deps, dirty, engine_admin, engine_build, engine_compute, engine_edit, engine_eval, engine_fixpoint, freshness_walk, geometry_ops, invariants, journal, observed_demand, realization_content, realization_staleness, resolve_order, shell_extract_compute, undef_tracer, unfold and warm_pool. The dependency/cache stratum would sit below the engine-phase modules but for 13 upward reference sites in 8 modules. Nearly all of them fetch pure predicates over CompiledExpr/CompiledGeometryOp that happen to be defined inside engine-phase files:
- deps.rs:399 -> geometry_ops::is_geometry_query_call;
- invariants.rs:337-351 -> 4 geometry_ops predicates (is_feature_datum_projection_call, consumes_geometry_or_selector, is_symbolic_eval_wired_selector_ctor, is_geometry_consumer_call);
- resolve_order.rs:709,808 -> engine_eval::expand_solver_position_expr and is_optimized_userfn_cell;
- realization_staleness.rs:79,191 -> engine_build::compute_realization_upstream_values_hash_from_ops and sub_refs_in_op;
- dirty.rs:282 -> engine_fixpoint::run_unified_pass_seeded;
- geometry_ops.rs:12914 -> engine_build::realize_sub_override_handles;
- realization_content.rs:21 and shell_extract_compute.rs:49 -> contract types through the engine_compute re-export shim.
The predicates live in 13,242-line geometry_ops.rs and 15,307-line engine_eval.rs. Understanding why deps.rs records an edge therefore means loading the engine. The run's import-graph instrument reported no Rust cycle here because it does not follow inline crate:: paths.

**Proposal:** Add an intra-crate module-SCC ratchet (count and members per crate) beside assert-crate-dag.sh so upward crate:: paths are measured on every change.

### R533 · fk-9cafb17e9741 · low · filed:12422
`crates/reify-eval/src/geometry_ops/tests.rs::compile_geometry_op_has_no_nested_per_kind_match` — tests, kind:convention, kind:coverage

This test include_str!s src/geometry_ops.rs, cuts it at the literal '\n#[cfg(test)]\nmod tests;', and fails on any line containing both a per-kind enum name and '=>'. That breaches the briefing convention 'No test may … include_str! a production source file and match substrings'. Since the split it is also blind: it scans only geometry_ops.rs, not args/positional.rs, args/named.rs, query.rs, pose.rs or kinematic.rs. A multi-line match arm also evades it.

**Proposal:** Delete the test. If the 'dispatch only through the fn tables' property must be guarded, pin it behaviourally: geometry_ops/dispatch_table_uniqueness.rs already covers table completeness. Otherwise move it into a reify-audit detector.

### R534 · fk-41a4c305d9db · low · open
`crates/reify-eval/src/graph.rs::insert_contributed_cell` — h11, h4, h10, kind:identity-hash

The content-hash identity of a value-cell node is `ContentHash::of_str(&format!("{}", id)).combine(default_expr.map(content_hash).unwrap_or(ContentHash(0)))`. It is written out inline at 6 sites in `EvaluationGraph::from_templates`: top-level cells, collection elements, keyed members, plain subs, guard members, and else members. It is written again at 2 sites in engine_edit.rs, the collection-count re-elaboration (and its second copy). `ValueCellNode` has only public fields and no constructor. `ConstraintNodeData` is likewise built literally 4 times in graph.rs and twice in engine_edit.rs.

The cold path (from_templates) and the edit path (engine_edit re-elaboration) must produce byte-identical hashes for the same cell, or incremental cache keys diverge from cold ones (the INV-EVAL-4 class). Nothing links the two except copy discipline. structural_classifier.rs restates the formula in a doc comment and reasons about what it excludes.

`from_templates` itself is one 424-line function (322 code lines) nested 13 indents deep. It also scans the count-literal of collection subs by hand, through nested `if let` on `CompiledExprKind::Literal` and `ValueRef`.

**Proposal:** Add `ValueCellNode::new(id, kind, cell_type, default_expr)` and `ConstraintNodeData::from_compiled(&CompiledConstraint)` (with a scoped-id variant). Have them compute `content_hash`, and keep the hash field writable only through those constructors. Split from_templates per declaration kind, so that each arm calls the constructor.

### R535 · fk-420be0954017 · low · filed:9142
`crates/reify-eval/src/lib.rs` — comments, h13, h14

lib.rs is 48% comments, and the Engine struct alone is 699 comment lines out of 770. Those comments hold task history, the names of tests that pin behaviour, and file:line pointers, all of which have drifted at this tree:
- `realization_cache.rs:101-116` now points at the `ConversionSlot` enum; `lookup` is at :307.
- `types.rs:854-857` now points at `find_template`.
- `tests/tolerance_wiring_e2e.rs` has moved to `tests/harness_tolerance/`.
- The mod comments on `cell_commit` and `detectors` say 'no external callers yet', but cell_commit is called from 4 files and detectors from 2.
- `morph_source`'s doc says its consumer 'lands in #4744 step-16' and keeps `#[allow(dead_code)]`, but engine_build.rs now calls it twice.

The file also carries a re-export shim chain kept 'so the crate-root paths … keep resolving unchanged': 6 reify_compute_contract types, `pub(crate) use reify_ir::arg_acceptance`, and `graph::CancellationHandle`, which graph.rs itself re-exports from reify_compute_contract.

**Proposal:** Move each field's rationale into the PRD the field's task cites (most already have one), and keep a one-line purpose per field. Delete the line-number pointers in favour of symbol names. Retire the compat re-exports by migrating downstream imports to reify_compute_contract.

### R538 · fk-d2c64e9d3868 · low · filed:9044
`crates/reify-eval/src/snapshot.rs::Snapshot` — h1, h8, comments

Snapshot's doc makes two claims that the code contradicts. It calls the type 'An immutable snapshot of evaluation state', yet all 7 fields are pub and production code mutates them in place. Its `values` field doc says kernel handles are 're-checked at the READ boundary by the Engine' via Engine::read_value_revalidated, yet that method's own doc says it has no production caller and that GUI and other reads bypass it.

**Proposal:** Correct the type and field docs to match the code: copy-on-write via PersistentMap, mutated on the working clone, and revalidation opt-in through read_value_revalidated with a task cite. Separately decide whether production reads should route through read_value_revalidated.

### R539 · fk-3aeb721eaaa6 · low · open
`crates/reify-eval/src/snapshot.rs::Snapshot` — h7, h10

The snapshot-reading entry points check_snapshot, build_snapshot and tessellate_snapshot take a &CompiledModule. They combine its templates with whatever EvaluationState the previous eval, edit_param or edit_source left. Snapshot records no identity for the module it was built from: its fields are id, version, graph, values, topology_fingerprint, provenance and forall_emitted, with no content hash. topology_fingerprint is computed, but none of the three entry points compares it, so the pairing of module and snapshot is purely temporal.

The consumers compensate on their side. reify-lsp keeps its own mirror, EvalState.last_content_hash, beside the engine. Its diagnostics.rs carries a debug-only warning for the case where 'last_content_hash was set without a preceding eval()', and then forces a cold start. The GUI keeps compiled and engine paired inside EngineSession::core to call tessellate_snapshot.

**Proposal:** Record the source module's content_hash in Snapshot or EvaluationState at eval. Have each *_snapshot entry point return an error (or None with a diagnostic) on a mismatch, then delete the LSP mirror.

### R540 · fk-e51ded73acb1 · low · filed:12428
`crates/reify-expr/src/calculus.rs::validate_differentiable_field` — h10, inv-SF-1, kind:deep-read

reify-expr reports an op-contract failure through two unrelated mechanisms, which breaks the 'uniformly' clause of heuristic 10 and INV-SF-1 undef-has-provenance. lib.rs has `push_op_contract_failure(ctx, DiagnosticCode)` plus UndefCause recording (13 sites). calculus.rs (13 sites) and analysis.rs (5 sites) instead return `None`/`Value::Undef` after a `#[cfg(debug_assertions)] eprintln!("[reify-expr] …")`. lib.rs adds 3 more of these (match on a non-enum, sample() on a non-Field or non-Lambda slot). Those 21 sites record no UndefCause and push nothing to the EvalContext runtime-diagnostics sink. In release builds they are completely silent. In debug builds they write to stderr, which neither the GUI nor the CLI diagnostic stream carries. The only remaining signal is the generic W_UNDEF_UNEXPLAINED backstop. calculus.rs and analysis.rs contain zero push_op_contract_failure or UndefCause sites.

**Proposal:** Route each site through push_op_contract_failure with a DiagnosticCode (or record an UndefCause via the γ sink) and delete the debug eprintln channel.

### R541 · fk-6e93db65e2eb · low · filed:9289
`crates/reify-expr/src/dual_builtin_rules.rs::builtin_partials` — h11, h12, kind:cross-module

dual_eval.rs keeps three more hand-written (name, arity) string tables of builtin semantics: is_differentiable_builtin (13 smooth builtins), builtin_partials (their derivatives) and is_kink_builtin (non-smooth min/max/abs/sign/floor/ceil/round/clamp/mod and reductions). They are separate from the reify-builtins registry, reify-stdlib's evaluators (e.g. trig.rs) and reify-compiler math_signatures.rs (heuristic 11 SPOT; heuristic 12 routing on name strings). Renaming a builtin or changing its arity in the registry or stdlib leaves the dual path silently treating it as non-differentiable or smooth, and nothing fails at compile time. S8's classify_call covers only the interception half of dual_eval's mirroring; these tables are a separate dimension it does not name.

**Proposal:** Carry differentiability (smooth / kink / none) as a reify-builtins row column that dual_eval reads, and keep the derivative closures keyed by BuiltinId.

### R543 · fk-5b6284e261af · low · filed:9144
`crates/reify-expr/src/lib.rs` — comments, h14

The production part of reify-expr lib.rs (lines 1-4865) is 38.5% comment lines. One rationale accounts for much of that: helpers are #[inline(never)] to keep eval_expr's frame under the 3 MiB test stack at MAX_RECURSION_DEPTH. It is restated in a separate paragraph on 17+ helpers ('3 MiB' appears 17 times and eval_user_fn_recursion_depth_exceeded 22 times). Other docstrings list which test pins each guard (eval_worst_case_dispatch's doc enumerates 7 pinning tests), or carry reviewer-facing history ('suggestion 2', 'review esc-5385-3'). The lib.rs:NNN self-references have drifted too, e.g. 'lib.rs:206' and 'lib.rs:2848'.

**Proposal:** State the stack-budget rule once, in the module doc next to MAX_RECURSION_DEPTH, so that #[inline(never)] needs no per-site prose. Leave pin lists to the tests and move reviewer history to commits.

### R545 · fk-b6215ab3b105 · low · filed:12428
`crates/reify-expr/src/lib.rs::find_matching_compiled_function` — h11, comments, h1, kind:cross-module

reify_core::overload is the shared home of the three per-slot tier predicates. The ladder policy is still written twice. reify-compiler overload_resolution::resolve_function_overload builds tier-3 matches, filters exact and head out of them, and classifies the survivor set by size into Resolved, Ambiguous or NoMatch. find_matching_compiled_function re-implements the same exact→head→wildcard order, the filter-over-tier-3 rule and the empty-tier fall-through as a fused first-match scan. Its doc ends 'If the resolution rule ever grows … update only this function; both call sites will inherit the fix automatically', but the compile side does not call it. So a change to tier order or screening must be made in both places, and only agreement on uniquely-resolved calls keeps them aligned. The function carries about 110 lines of doc and inline prose for about 40 lines of code, much of it reviewer-answering history ('#5689 inverted it here', why one scan instead of three).

**Proposal:** Move the ladder into reify_core::overload as one function that, given candidates and arg types, returns the surviving tier set (or Unique, Ambiguous or None). The compiler classifies that set, and reify-expr takes the unique member or the first. Cut the prose to a pointer at the module doc.

### R546 · fk-2b1ec759ae30 · low · filed:12428
`crates/reify-expr/src/making.rs::in_function_body` — h7, h3

Under the new engine's reader, a user function call passes its argument origins through a RefCell slot instead of the call. making::evaluate_arguments stores them (Origins::keep_call_arguments overwrites the slot), and making::in_function_body takes them later. Between the two, eval_user_function_call runs find_matching_compiled_function and the compute-dispatch probe. Correctness rests on the doc's sequence rule ('nothing may be evaluated between it and in_function_body') and on a runtime assert. The recursion-depth, not-found and dispatch early returns leave the slot stale until the next call overwrites it. The stated reason is stack-frame size on the recursion-depth test. More broadly, the old-reader/new-reader axis is checked inline at 13 `reads_every_operand()` and 14 `pending_since` sites in lib.rs.

**Proposal:** No refactor while both readers live. When #10510's switch retires the old reader, delete the old-reader arms and pass origins with the values (or keep them in the frame making opens). Make sure the retirement work lists these 27 inline sites.

### R547 · fk-9ff461e9c93f · low · filed:12428
`crates/reify-expr/src/option_recovery.rs` — h12, h11, kind:deep-read

The shape of the stdlib Result enum is respelled as string literals at about 10 production sites in reify-expr: `type_name == "Result" && variant == "Ok"/"Err"` guards (option_recovery.rs ×8, plus lib.rs's Result-mapping arm ×2), payload lookups `field == "value"` / `field == "error"`, and the constructors that rebuild Ok/Err payloads. The definition lives in stdlib .ri, and the compiler's variant_construct guarantees the `error` field. The evaluator re-derives it each time and silently degrades to Undef (`.unwrap_or(Value::Undef)`) if a field is missing.

**Proposal:** Add one typed view in reify-ir (for example `Value::as_result() -> Option<Result<&Value, &Value>>` plus `Value::ok`/`Value::err` constructors) holding the four spellings once. The option_recovery and lib.rs arms then match on it.

### R548 · fk-d965364c4676 · low · filed:12429
`crates/reify-foreign-module/src/provider.rs::ForeignError` — inv-sf-6, h12, h11, kind:cross-module

The new reify-foreign-module crate (step-assembly-import C2/C3) reports its errors as raw mnemonic strings. ForeignError::code() returns 7 and GenerateError::code() 4 `&'static str` codes (E_FOREIGN_SOURCE_UNREADABLE, E_GENERATED_MODULE_EDITED, E_STEP_IMPROPER_PLACEMENT, …), and GenerateWarning::code() returns W_STEP_PRODUCT_NO_SOLIDS. None of these is a reify_core::DiagnosticCode variant or a row of DiagnosticCode::MNEMONICS, which reify-core's doc calls 'the ONE table mapping the PRD-prose mnemonics to typed codes'. Yet E_GENERATED_MODULE_EDITED and E_STEP_IMPROPER_PLACEMENT are PRD-prose mnemonics (docs/prds/v0_6/step-assembly-import.md §B8 and the placement rule). The compiler does not consume the crate yet (its Cargo.toml dev-dep note says so). The leaf that wires it will therefore have to convert string codes into diagnostics, which is the code-less or string-matched diagnostic shape INV-SF-6 forbids.

**Proposal:** Before the compiler consumes the provider, add DiagnosticCode variants for these codes and their MNEMONICS rows. Make ForeignError/GenerateError/GenerateWarning::code() return DiagnosticCode, rendering the text through mnemonic(). reify-foreign-module already depends on reify-core.

### R552 · fk-4d3d14dde0b7 · low · filed:8698
`crates/reify-ir/src/value/::Value::as_f64` — h11

reify-ir already provides `Value::as_f64` (Int, Real, Scalar -> f64, otherwise None), used on 312 production lines. Even so, 8 private helpers across 3 crates re-implement the same match:
- appearance::color_cell_f64, whose doc says 'Intentional mirror of dynamics_ops::cell_f64'.
- bom_report::value_as_f64.
- dynamics_ops::cell_f64.
- the inner fn cell_f64 in dynamics_psd.
- reify-stdlib dynamics/eval::cell_f64.
- trajectory/input_shape::read_scalar_si.
- trajectory/trampoline::read_scalar_si.
- gui engine.rs::scalar_to_f64.

Two more copies have already drifted from it: tensegrity_crack::scalar_f64 drops the Int arm, and modal_ops::read_scalar_si maps non-numeric values to 0.0. The canonical accessor is dimension-blind, so the copies cannot be distinguished by unit policy either.

**Proposal:** Delete the 8 equivalent copies in favour of Value::as_f64. If a dimension-checked read is wanted, add it once as a Value method (for example `as_si(expected: DimensionVector)`) and migrate the two drifted variants to an explicit policy.

### R553 · fk-74a0200b709b · low · filed:12429
`crates/reify-ir/src/value/value_type.rs::infer_type` — tests, h6, kind:convention

Value::infer_type is a public reify-ir method whose doc says 'Used by test builders'. Its only non-recursive caller in any crate's production src is reify-test-support builders/expr.rs. Its contract is to guess. It panics for Tensor, Matrix, Frame and Transform, and for an empty Point or Vector via expect. It defaults empty or ambiguous List, Set, Map and Range element types with `.unwrap_or(Type::dimensionless_scalar())` under G-allow notes, the unwrap_or(<default Type>) pattern the briefing forbids. A production type therefore exposes a panicking, default-guessing API that exists for test convenience.

**Proposal:** Move infer_type into reify-test-support beside the builder that uses it, over the public try_infer_type. Production reify-ir then keeps only try_infer_type.

### R554 · fk-b5ee02912c37 · low · filed:11163
`crates/reify-runtime/src/lib.rs::SequentialScheduler` — h6, kind:stub, kind:convention, comments

SequentialScheduler::execute, the NodeEvaluator trait and the Task struct are `pub` and have no consumer outside reify-runtime's own unit tests (git grep across crates/ and gui/src-tauri). None carries the G-allow marker the briefing's 'scaffold without a caller' convention requires. NodeEvaluator's doc promises 'The Engine in reify-eval will implement this trait in a future integration step' and names no task. The crate depends on reify-eval::cache::{EvalOutcome, NodeId}, and reify-eval's cache.rs is held behind #10510 for replacement. The scheduler is therefore old-core-only scaffold. The briefing calls the pair unused but does not own it.

**Proposal:** Delete SequentialScheduler, NodeEvaluator and Task (and the reify-eval dependency they need), leaving Priority, traits_to_priority and commitment.rs. Leo's old-core hold principle says to cancel old-core-only work rather than keep it.

### R556 · fk-2de5cb3c7c83 · low · filed:12429
`crates/reify-spec-conformance/src/anchors.rs::AnchorIndex` — h11, h1

The anchors.rs module doc says the index reads the anchor substrate 'with the same line grammar' as scripts/spec-anchor-lint.sh. The two fence rules differ. AnchorIndex::from_texts toggles fence state on lines starting with ``` OR ~~~ (after trim_start). The lint's awk toggles only on `^[[:space:]]*```` and has a rule 7 that reports anchors it considers fenced. A `~~~` line in the spec would make the Rust index skip anchors the lint accepts as live, and the conformance harness would then report those cites as Missing. The spec has zero `~~~` lines today, so this is latent, and it would fail loudly rather than silently. The anchor line grammar has two hand-written parsers, Rust and awk, with no parity test.

**Proposal:** Make the Rust index use the lint's fence rule exactly and correct the doc claim. Better: have one side consume the other's output (e.g. the lint emits its `A\t<line>\t<id>` records and the harness reads those) so there is one parser.

### R557 · fk-2de49689e8a4 · low · filed:12428
`crates/reify-syntax/src/keywords.rs::KEYWORDS` — h11, tests, kind:convention

KEYWORDS calls itself 'The reify language's one keyword table' (PRD D15), and its rows' kinds are measured against the parser. The word SET, though, is checked against spec §2.10 prose: keyword_words_match_spec_section_2_10 extracts backticked words from the markdown between '### 2.10 Keywords' and '**Removed keywords'. A hand list GRAMMAR_ONLY = ["joint"] is added on top. grammar.js was never consulted, and keyword tokens it uses (`priv`, `aux`, `at`, `relate`, `sketch`, `mirror`, `of`, `across`, `image`, `under`, `using`, `with`, `keep`, `exclude`, `bidi`, `sampled`) have no row. The parse-behaviour check therefore never runs on them, and the consumers treat them as non-keywords. Those consumers are the reify-lsp rename gate (references/rename.rs: `!lookup_keyword(new_name).is_some_and(Keyword::rename_refused)`), cursor.rs keyword-use detection, and reify-audit's PDOCCOVER oracle. Whether each missing word parses as a binding name was not measured (no build under this brief), so the rename consequence is unverified. The completeness test reads prose, against the briefing rule 'tests pin behaviour, never prose'. reify-lsp completion.rs keeps its own TOP_LEVEL/BODY/EXPR keyword lists, which are only membership-checked against KEYWORDS.

**Proposal:** Derive the candidate word set from the grammar: the anonymous keyword tokens in tree-sitter-reify's node-types.json or grammar.json, generated into OUT_DIR. Assert KEYWORDS equals that set, with parse-measured kinds for every row. Drop the spec-section scrape and GRAMMAR_ONLY, and if spec §2.10 needs syncing, do it with a doc lint in reify-audit.

### R558 · fk-39797230491b · low · filed:8552
`crates/reify-syntax/src/lib.rs` — h13, kind:reexport-shim

reify-syntax keeps `pub use reify_ast::*;`, labelled TRANSIENT so that integration tests using `use reify_syntax::*` keep resolving AST types until a test-import sweep. That premise no longer holds. No code anywhere imports an AST type through reify_syntax: the only `use reify_syntax::*` in the tree is the doc comment describing the shim. The remaining dependents are two rustdoc intra-doc links in reify-compiler (dot_chain_lint.rs:192 `reify_syntax::MAX_MEMBER_NESTING_DEPTH`, diagnostics.rs:4 `reify_syntax::NumberClass::LossyReal`) plus prose comments.

**Proposal:** Delete the glob re-export and its TRANSIENT doc block, and repoint the two intra-doc links to reify_ast.

### R560 · fk-6bbc8f783dac · low · filed:12428
`crates/reify-syntax/src/ts_parser.rs::Lowering.lower_declaration` — h11, h7, h1

A `#cfg(...)` pragma is stored twice. lower_source_file pushes it to `module_pragmas` and clones it into `pending.cfg`, and lower_declaration moves `pending.cfg` into `ImportDecl.cfg_predicates` or drops it for any other declaration. reify-compiler module_pragmas::apply_cfg_no_import_warning then works out 'attached or not' by span equality between the two copies. Its doc concedes a spurious W_CFG_NO_IMPORT whenever lower_import refuses the import. The attachment decision is made in the parser but has to be re-derived across the crate boundary from a side channel, which is the reconstruction smell named in h10/h11. Separately, the PendingAnnotations::Reject arm reports a cfg pragma on a default declaration as "'#[cfg]' attribute on … is not supported". `#[...]` is not reify syntax (grammar `pragma` is `'#' name ( args )`, and the compiler's own messages spell it `#cfg(...)`), so the message misnames the construct (h1). That pragma also still draws W_CFG_NO_IMPORT, so it is reported twice.

**Proposal:** Have the parser record the attachment outcome once, e.g. a ParsedModule list of unattached cfg pragmas or a per-pragma attachment field, and have the compiler warn from that instead of comparing spans. Fix the Reject message to print `#{name}`.

### R563 · fk-c74fdb2af785 · low · filed:12426
`crates/reify-audit/src/bin/reify-audit.rs::pre_done_posture_from_env` — h3, h7, h1

The pre-done gate's fail-open/fail-closed posture is split across two layers, with two knobs of opposite polarity and different defaults:
- REIFY_AUDIT_FRESHNESS_STRICT in scripts/reify-audit-freshness.sh defaults to fail-open. It runs a stale binary unless set to 1.
- REIFY_AUDIT_PREDONE_WARN_ONLY, read with std::env::var inside the detector by p5_phantom_done::pre_done_refusal_severity, defaults to refuse (High). It downgrades to Low when set to 1.

The detector reads its knob from the ambient environment rather than through AuditContext, so the CLI's --pattern/--pre-done surface cannot see or report it. The deploy script (deploy-reify-audit-predone-hook.sh) documents only the STRICT knob in its probe messages. The repo already has a single posture primitive for the same enforce/bypass question in hooks: hooks/main-gate-lib.sh::gate_switch_on, which reads env, then git config, then a flag file, and serves 4 knobs. Neither pre-done knob uses it.

**Proposal:** Carry a single pre-done posture (strict | fail-open | warn-only) into AuditContext from the bin, and have the freshness wrapper pass it through. Alternatively, source both from one gate_switch_on-style resolver, so the effective posture is printed once per run.

### R564 · fk-6940c2824252 · low · filed:12426
`crates/reify-audit/src/jcodemunch_ops.rs::MockJCodemunchOps` — tests, kind:coverage

MockJCodemunchOps answers find_references keyed on `(file, name)`, so it drops references to a same-named symbol declared elsewhere. RealJCodemunchOps::find_references queries jcodemunch by bare `identifier: symbol.name` and cannot do this. JCodemunchOps::find_references's doc accepts the over-approximation as a 'false-negative bias'. A P1 or P5 H2 test that seeds a same-name collision through the mock therefore asserts an orphan finding that production would suppress. This is the collision class the orphan pin file documents for `reset` (34 incidental hits). The tests then certify disambiguation the shipped substrate never performs.

**Proposal:** Make the mock key on the name alone, as the real substrate does (with an opt-in disambiguating mode only where a test is explicitly about a future substrate). Add one P1 test that pins the production false-negative, so the bias is visible in the suite.

### R565 · fk-b5c48c6b0b8c · low · filed:12426
`crates/reify-audit/src/kind.rs::Pattern` — comments, h1

Comment lines make up 52-59% of non-blank lines in the production regions of lib.rs, p5_phantom_done.rs, pdiag.rs, pdoccover.rs and ptodo.rs. Much of that prose is reviewer-answering: dated corpus counts, rejected alternatives, 'do not simplify' warnings, and the names of the tests that pin each property. It has drifted from the code. At least nine statements are false at this tree:
- lib.rs Pattern::PTodo says 'all Medium severity' and 'participates … at Medium severity (exit-neutral)', but Kind::severity maps untracked and bare-ignore to High, and orphaned and g-allow-orphaned are High.
- ptodo.rs's module doc says 'all emitting Medium-severity findings'.
- pdiag.rs says 'Unlike PTODO's warn-first Medium lanes'.
- lib.rs's crate doc says 'currently ships three detectors'; there are 13.
- Pattern's naming convention says every variant carries `P<N>` 'so downstream dispatch can route on prefix', but 10 of 18 variants have no digit.
- Severity's doc says Medium 'is reserved for metadata-cleanliness findings'.
- AuditContext's doc says 'the crate never owns a connection or spawns processes itself', but ptodo and pdcheck open tasks.db.
- RealGitOps's doc says 'Untested by the slice-1 integration suite', but tests/real_git_ops.rs has 13 tests.
- pdoccover's section header says 'Pure scanners (stubs — filled in by the TDD steps that follow)'.

**Proposal:** Move measurements, rejected alternatives and test-name pins into the PRDs (the files already cite §-anchors) or into the commit messages that made them. Keep one-line pointers in the code. Let the severity table be derived from code, for example a `Kind::severity` per pattern listed in `--help`, instead of restated in rustdoc.

### R566 · fk-9f57c80add27 · low · open
`crates/reify-audit/src/kind.rs::Pattern` — h3, kind:deep-read, h11

'Which kind of finding is this' is answered at two levels, depending on how old the detector is (heuristic 3, one mechanism per axis). P1, P5, PDEAD and PUNTESTED encode their finding kinds as separate Pattern variants: P5 alone owns five (P5PhantomDone, P5MetadataFilesGitignored, P5TestsAssertEmpty, P5LivePathStranded, P5LivePathUnexamined), all behind the one `--pattern P5` token. Every later detector has one Pattern and puts its kinds in Kind (PTodo has 12 PtodoKinds). The 'unexamined' axis has three encodings. Some are dedicated Pattern variants (PDeadCodeUnexamined, PUntestedUnexamined). Some are a Pattern plus UnexaminedScope (P1TaskUnexamined(scope), P5LivePathUnexamined(scope)). The rest use the generic Kind::Unexamined{pattern}, and Kind::records_unexamined has to list all five to keep them apart. A wire consumer selecting 'P5's findings' must know five `pattern` values, while one value selects PTODO's. A new detector author has two precedents to copy.

**Proposal:** Make Pattern mean 'detector' (one variant per pattern_flag token) and move every finding kind into Kind. Fold the dedicated unexamined variants into Kind::Unexamined{pattern, scope}. This changes the JSON `pattern` values that the /audit skill, reify_audit_findings.py consumers and the baselines key on, so it needs a coordinated migration of those readers. The alternative is to record the two-level convention as permanent and document it.

### R567 · fk-07b89917c48f · low · filed:12426
`crates/reify-audit/src/model.rs::TaskMetadata` — h12, kind:cross-module, h11, h1

A task status crosses the boundary as a raw String and is classified by at least four independent tables whose handling of an unknown or missing value differs (heuristic 12, structured data; heuristic 11, SPOT). task_rows::is_terminal_status is `done|cancelled`, so anything else is live. pprdstatus::STATUS_WORDS maps nine words to Live/Done/Cancelled, and an unknown status counts as live. p1_producer_orphan::pending_consumer_prds allow-lists `pending|in-progress|review`, so `blocked` and `deferred` consumers do not suppress. poldcore::holder_defects tests `!= "pending"`, and P1/P5 gate on `== "done"`. fused_memory_client::task_metadata_from_wire turns a missing status into "", which every classifier above reads as live or non-done without a word. Nothing normalises at the boundary: task_metadata_from_wire copies the wire value verbatim, and the --tasks-file path deserialises it verbatim. Yet pending_consumer_prds' doc says 'the T-4 CLI normalizes at the boundary' (heuristic 1: the comment lies). p2_consumer_stub::check's doc also spells the state `in_progress`, while P1 and the wire use `in-progress`.

**Proposal:** Parse the status once, in task_metadata_from_wire and status_pairs_from_reply (and in TaskMetadata's Deserialize for fixtures), into a TaskStatus enum with an explicit Unknown(String) arm. Give it the classifications the detectors need (is_terminal, is_live_consumer) as methods, and make the empty or unknown case loud (a breadcrumb or refusal), never live by default. Delete the per-detector tables. Fix the P1 and P2 doc lines.

### R568 · fk-7287bfb94f45 · low · filed:12367
`crates/reify-audit/src/p5_phantom_done.rs` — comments, h1

Several statements are false at the pinned tree. All of them survived task 9145's docs-truth pass of 2026-12-17 (heuristic 1; Comments stance: comments drift). p5_phantom_done's module doc says 'Slice-1 (T-1) ships the corroboration core only; T-4 will wire the CLI', and check_pre_done's doc says 'T-4 will host the CLI subprocess', but the CLI and the pre-done wrapper are live. p1_producer_orphan::pending_consumer_prds says 'the T-4 CLI normalizes at the boundary', and nothing normalises statuses. The fused_memory_client module doc says task_metadata_from_wire is 'public so unit tests in this module can exercise it', but it is a private fn. The jcodemunch_client header says MockJCodemunchOps 'lives in lib.rs', but it lives in jcodemunch_ops.rs. Cargo.toml's dev-dependency comment and git_ops/mock.rs::MockGitOps both cite `tests/p5.rs`, which task 8820 split into p5_sweep.rs, p5_pre_done.rs and others.

**Proposal:** Correct or delete each of these lines. Prefer deleting the forward-looking T-1/T-4 slice narrative outright.

### R571 · fk-954243388ee9 · low · open
`crates/reify-audit/src/ratchet_ledger/regenerator.rs::Regenerator` — h11, h1

The four committed-baseline generators follow two protocols (heuristic 11, SPOT), and the shared module's doc names a sharing that does not exist (heuristic 1).
- ratchet_ledger says it is 'What every committed-ratchet ledger shares', and regenerator calls itself 'The driver every ratchet ledger's `*-baseline-gen` binary shares'.
- Only pdoccover-baseline-gen and plinecite-baseline-gen use the driver.
- ptodo-baseline-gen and pdiag-baseline-gen hand-roll argv. They accept a bare positional project root, which the driver deliberately refuses ('a stray positional is refused ... never silently taken as a different tree'). They emit only to stdout, with a documented `> baseline.txt` redirect recipe, and each has its own exit-code contract. ptodo-baseline-gen's `--help` exits 0 under that redirect, the hazard pdiag-baseline-gen and the driver both document guarding against.
- Committed-ledger reads differ too: ratchet_ledger::committed_rows reads only a git-tracked ledger ('an untracked copy is inert'), while pdiag::check reads pdiag-baseline.txt from the working tree whether tracked or not.
- Pending task #8925 ('Move pdoccover-baseline-gen onto the shared driver') is already satisfied on main by #6935's amend 651128f46b, so it is stale.

**Proposal:** Either move PDIAG's count manifest and PTODO's fingerprint set onto Regenerator/committed_rows, giving Ledger<R> or the driver a count-manifest variant, or narrow the module docs to name the lanes the driver serves. Cancel #8925 as already delivered.

### R572 · fk-1c5be797fac8 · low · filed:12426
`crates/reify-audit/src/source_shape.rs::CfgGate` — h11, h10, h13

The question 'is this source line or path test-only or opted out?' has several homes inside one crate, with divergent semantics:
- cfg(test) attribute (4 recognisers):
  - pdiag::is_cfg_test_attr accepts `#[cfg(test)]` and `cfg(any(test,…))`, rejects anything containing `not(`, and explicitly rejects `feature = "test-*"` as production-reachable.
  - p2_consumer_stub::is_test_cfg_attr ACCEPTS `feature = "test…"` and `all(test,…)`.
  - pdoccover::is_cfg_test_attr accepts only exact `#[cfg(test)]` / `#![cfg(test)]`.
  - jcodemunch_client::extract_suppression uses `line.contains("cfg(test)")`.
- test path (2 rules): lib.rs::is_test_path calls itself 'the crate's *single* canonical test-path predicate' (matches `_test.rs`, `.test.`, `__tests__/`). pdiag::is_swept_path gate 4 is a different rule (a `tests` segment, or a `tests`/`*_tests` stem).
- allow(dead_code): ptodo::allow_dead_code_attr scans for a whole `dead_code` token and rejects `dead_codex`. jcodemunch_client::extract_suppression uses a substring `contains("dead_code")`.
- G-allow body grammar (3 copies, 2 semantics): ptodo::g_allow_marker_body, jcodemunch_client::extract_g_allow, and scripts/audit-orphan-producers.sh `G_ALLOW_RE.search` (free-floating).
- cfg(test)-region trackers (2, deliberately different): pdiag's brace counting is literal-unaware; pdoccover's blanks literals first.

**Proposal:** Move the Rust source-shape vocabulary into one lower module, next to scan_util: a code view with comment and literal masking, a cfg(test)-region tracker, the attribute recognisers, and the G-allow body grammar. Where a detector genuinely needs a different policy (pdiag's line-granular mask), make the policy a named parameter of that module rather than a private copy. Have lib::is_test_path and pdiag's test-locus gate share one rule or carry distinct names.

### R573 · fk-3ba4f97f2e90 · low · open
`crates/reify-step-import/src/clock.rs::civil_from_days` — h11, kind:cross-module

Hinnant's calendar algorithm is hand-written twice, once in each direction: reify-step-import::clock::civil_from_days (format RFC 3339) and reify-audit::fused_memory_client::days_from_civil (parse RFC 3339), with separate fixtures and no shared tests.

**Proposal:** Give RFC 3339 format and parse one home (a leaf module with round-trip tests, or a workspace date dependency).

### R574 · fk-3ac9e9e68879 · low · filed:12429
`docs/legibility/design-invariants.md` — inv-sf-3, comments

INV-SF-3's evidence still says '`relate` on a scope with no `at auto` sub returns `RelateSolution::default()` — relations neither solved nor verified (relate_solve.rs, zero-auto early return)'. In the present tree that is false: solve_scopes sends zero-auto scopes to verify_static_scope (#5415), and its doc says so. INV-ARCH-1's evidence also cites 'a 5-module' reify-eval SCC, while the baseline row is now 2 modules {compute_targets, modal_ops}. That one is a dated measurement, but readers take it as current.

**Proposal:** Mark the relate example as discharged by #5415 (the doc already does this for the CP-SAT example in the same paragraph), and date or point the SCC sizes at the baseline file.

### R575 · fk-0c586d27d803 · low · filed:12427
`crates/reify-cli/src/check_verdict.rs::check_gating_error` — inv-sf-2, h10, h11

INV-SF-2's exit rule ('any Error-severity diagnostic exits nonzero') has three spellings in reify-cli. The first is has_error_diagnostic, used by build and eval. The second is check_gating_error, used by check: same body (`error_diagnostics(..).next()`), a second name, and a test (check_gating_error_agrees_with_has_error_diagnostic) whose only job is keeping the two equal. The third is ten inline `.any(|d| d.severity == Severity::Error)` copies in cmd/build.rs, check.rs, doc.rs, eval.rs, explain.rs (x2), report.rs (x2) and test.rs, which gate the compile-error early returns and the explain and report exits. Heuristic 10 requires the invariant to have one home that every enforcement point calls. Here, the design-invariants doctrine's next refinement (fail on unexpected-cause indeterminacy; demote diagnostics a healthy path hits) has to be applied at a dozen sites, and missing any one silently reopens an exit-0-with-error path.

**Proposal:** Keep one function (has_error_diagnostic, or a renamed exits_nonzero) and delete check_gating_error and its agreement test. Replace the inline .any copies with calls to it. The compile-time early return repeated in every cmd_* could be folded into parse_and_prepare_program/parse_and_compile_program, which already print those diagnostics.

### R580 · fk-677d67cb2ac8 · low · open
`crates/reify-config/src/lib.rs::Manifest` — h1, comments, h6

No shipped binary ever loads a reify.toml. Manifest::load_from_path and Manifest::from_toml_str have zero callers outside reify-config and test code. The only production call of Engine::with_registered_kernels_and_manifest (engine_admin.rs with_registered_kernels) passes None. So the whole parsed schema is inert in production: kernel pins, [auto_type_params], [warm_state] and [[node_overrides]]. The crate's own rustdoc misdescribes this in both directions. It says 'no other workspace crate consumes it yet', but reify-cli, reify-compiler and reify-eval all depend on it. It also says of warm_state_budget_bytes that 'The engine consumer calls this ... env > manifest > default', a ladder whose manifest rung is never fed. Only node_overrides is documented as inert (docs/notes/reify-toml-schema.md). The defaults docs ('callers MUST consume it via Manifest::auto_type_params') are likewise unmet: the compiler uses AutoTypeParamsConfig::default() directly.

**Proposal:** Either wire one production loader (CLI/GUI resolve the project reify.toml and pass it to with_registered_kernels_and_manifest), or state the inert status once on Manifest and point the per-section docs at it. Correct the 'no other crate consumes it' and 'engine consumer calls this' sentences either way.

### R584 · fk-be76de0128e5 · low · filed:10312
`crates/reify-exec-lookup/src/lib.rs::find_executable_on_path` — h11, h12, kind:cross-module

The crate is 'the workspace's single PATH lookup' and models an unset or non-UTF-8 PATH exactly (Option<&OsStr>), yet reify-eval compute_targets::fdm_slice::fdm_slice_trampoline does std::env::var("PATH").unwrap_or_default() and reify-fdm::discover_slicer takes &str. A non-UTF-8 PATH becomes "" and yields W_FDM_SLICER_UNAVAILABLE, a silent default the briefing forbids. reify-audit tests' resolve_uvx reimplements the lookup with is_file() only.

**Proposal:** Make discover_slicer take Option<&OsStr> fed by var_os("PATH"), and have resolve_uvx call find_executable_on_path.

### R585 · fk-50e419a90846 · low · filed:12427
`crates/reify-git-env/src/lib.rs` — comments, kind:convention

About 25 lines of code sit under roughly 75 lines of module doc plus long item and test docs, much of it answering a reviewer: the measured reproduction, 'why an enumerated set', the carve-out defence. Under the comments stance this rationale belongs in a tracked doc with a pointer; as it stands it names other crates' harnesses by location and will drift.

**Proposal:** Move the rationale to a docs/notes page and keep the rule plus a one-line pointer.

### R586 · fk-fa7547c38086 · low · filed:12427
`crates/reify-git-env/src/lib.rs::command` — h10, kind:convention

The crate states a workspace rule that every repo-targeting git invocation goes through command/sanitize, enforced only by a manual git grep sweep, with no ratchet and no design-invariants census row. The sweep finds a breach today: gui/src-tauri/src/tests/debug_server_tests/rebuild_cost.rs::head_sha runs an unsanitized `git rev-parse` with current_dir(root) and defaults to "unknown" (an #[ignore] measurement test).

**Proposal:** Route head_sha through reify_git_env::command. Then either add an adoption-ratchet row that counts Command::new("git") outside reify-git-env, or add a census row marking the rule convention-only.

### R588 · fk-13bbf2c15011 · low · filed:12427
`crates/reify-lsp/src/blocking_work.rs::test_support::IDLE_POOL_WOULD_HAVE_RUN_IT_BY` — tests

The placement tests prove a negative by sleeping. blocking_work.rs's fixture self-test and lib.rs's stdio placement test each call `tokio::time::sleep(IDLE_POOL_WOULD_HAVE_RUN_IT_BY)` (500 ms of real time on a current_thread runtime), then assert that the work is still Pending. The idea is that an idle pool would have run it by then. The Tests stance allows timing only when timing is the behaviour under test. Here it is not, and the direction of failure is a false green: on a loaded verify host where the blocking pool needs more than 500 ms to schedule, a fixture whose pool is not actually saturated would still pass the self-test. Every run also pays half a second of wall-clock time.

**Proposal:** Make the fixture prove saturation without a clock. For example, have the occupying task report the pool's thread count, or queue a probe spawn_blocking whose start is signalled over a channel and assert with try_recv that it has not started, and release only after the assertion. Then drop the sleep from both tests.

### R589 · fk-d5dfe97a5613 · low · open
`crates/reify-lsp/src/completion.rs` — h14, h13

Under heuristic 14, the review-all record's h14 measurement for completion.rs is `stays_whole: false`. The file is 3132 raw lines (prose_share 0.19). The record names a 4-unit partition: context detection; completion assembly; the BuiltinFunctionInfo/BUILTIN_FUNCTIONS/TYPE_NAMES/COMPLEX_METHODS/LENGTH_GATED_EXAMPLES data table of about 600 production lines; and the keyword tables, which it marks 'misplaced' because references.rs imports them. Unlike the other four stays_whole:false files in this slice (main.rs, analysis.rs, references.rs, diagnostics.rs), no S27 partition leaf was filed for it. tooling-front-end.md §1 lists only those four, and its §11 mentions completion.rs only for the KEYWORDS dependency. Two pending tasks reshape most of the units: #6012 replaces BUILTIN_FUNCTIONS with registry-generated rows, and #8910 moves the reserved keyword table to reify-syntax. What remains unowned is the context-detection and assembly split, plus the decision whether the file stays whole once those land.

**Proposal:** Record the completion.rs disposition as a note on #6012 or #8910, saying whether it stays whole after they land or gets a ψ-style move-only leaf.

### R590 · fk-419ebb996480 · low · filed:6012
`crates/reify-lsp/src/completion.rs::BUILTIN_FUNCTIONS` — h11

Completion advertises 96 builtin functions from a hand-written table of signature and doc strings, with no parity link to the compiler. reify-lsp does not depend on reify-builtins, and only 3 of the 96 names appear in the registry's seeded rows today. The builtin-signature-registry PRD measured 35 LSP signatures that the type checker contradicts and owns the fix (its success table, row 12). Until then, a compiler-side signature change leaves completion advertising the old one.

**Proposal:** Per the PRD's row 12, render completion and hover signatures from reify-builtins rows as names migrate. Meanwhile, a drift test could assert that every BUILTIN_FUNCTIONS name the compiler knows has a matching result type.

### R591 · fk-dc9c467ba3d2 · low · filed:12427
`crates/reify-lsp/src/completion.rs::LENGTH_GATED_EXAMPLES` — h10, comments

This breaks the TODO citation convention (cited ≠ tracked). LENGTH_GATED_EXAMPLES' doc carries `TODO(#5752): once ι lands, re-check this table against its allowlist`, and the test length_gated_tables_stay_in_sync's doc refers to 'the TODO(#5752) residual'. Task #5752 (units-length ι closure guard) has been done since 2026-09-20; it was merged as 646320f1af. The cite is therefore orphaned, and the re-check it asks for was never recorded as done. The same doc also cites `crates/reify-eval/src/arg_acceptance.rs`, a module that moved to crates/reify-ir (task 5791). That is the stale-citation class pending #8225 sweeps outside reify-compiler.

**Proposal:** Re-check the table against units_length_closure_guard.rs's ALLOWLIST. Then either delete the TODO or re-cite a live task, and repoint the arg_acceptance path.

### R592 · fk-3e8bf5666555 · low · filed:8762
`crates/reify-lsp/src/convert.rs::convert_diagnostic` — h11, comments, h1

convert_diagnostic emits a `reify_lsp::auto_type_param` tracing event only for a hand-enumerated list of AutoTypeParam* codes. The list has 6 entries, while DiagnosticCode now has 9 AutoTypeParam* variants: BoundedInfeasible, CandidateNotConstructible and ConstraintUnevaluated are silently excluded. The comment above the list says 'the four AutoTypeParam diagnostic codes'. The test asserts exactly 6 events while claiming to cover 'every auto-type-param diagnostic surface', so it pins the stale list rather than the family. DiagnosticCode has no family predicate. The same block carries a 'Behavioral note: unlike the previous #[cfg(debug_assertions)] eprintln!' paragraph, which is commit-message prose.

**Proposal:** Add `DiagnosticCode::is_auto_type_param()` in reify-core, generated from or exhaustively matched against the enum. Call it here, have the test iterate the family, and drop the stale count and the behavioral-note prose.

### R594 · fk-5854202d4aed · low · filed:12427
`crates/reify-lsp/src/diagnostics.rs::EvalState` — tests, h9

DiagnosticsResult returns only diagnostics, geometry_output and log_messages, so the tests that need the evaluated constraint outcomes or the engine's posture read EvalState's private fields instead. diagnostics.rs tests reach state.engine and the private last_content_hash and version_counter fields directly. The posture lock calls state.engine.check_snapshot itself to get constraint results. Elsewhere in the slice, instrumentation for tests sits inside production state: mcp_context's CliState carries a #[cfg(test)] engine_construction_count field, and server.rs exposes a #[cfg(test)] pub(crate) eval_state() accessor.

**Proposal:** Return the CheckResult (or a constraint-outcome summary) and the engine posture in DiagnosticsResult, and make the tests assert through it.

### R595 · fk-14195f0a11d2 · low · filed:9146
`crates/reify-lsp/src/diagnostics/eval_guard.rs` — comments, h13

Production prose in this slice is mostly reviewer-answering rationale: measurements, rejected alternatives, task-scope disclaimers and task numbers. Inline it drifts, and the drift is visible. eval_guard.rs's 400 production lines are 78% comment. Doc comments contain sentences such as 'Rendering the offender in the hover panel itself would mean editing hover.rs, outside this task's file scope' (analysis.rs) and 'declaring one means a mod line in lib.rs, which is outside this task's file scope' (eval_guard.rs). Pointers are stale: 'server.rs:268-284' (hover is at 565) and 'cache.rs:482-513' twice for mark_pending (now at reify-eval cache.rs:989). Commits such as 4a15e3d4cb ('retire the four rustdoc claims this change makes literally false') and 7d4e7555f8 ('correct two overstated claims in the containment predicate's doc') show the prose being repaired after the fact.

**Proposal:** Move the measurements, rejected alternatives and scope notes into the task records and commit messages they came from, and the durable rationale into docs/ (for example a docs/notes page on the eval-guard containment), with a one-line pointer from code. Replace file:line pointers with symbol names.

### R596 · fk-bbaf4d3260fd · low · open
`crates/reify-lsp/src/server.rs` — h14, tests

server.rs is 3892 raw lines, past the 2000 alarm: lines 1-1076 are production (394 of them comments) and an in-file `mod tests` of ~2815 lines follows. In this review window, diagnostics.rs, hover.rs, goto_def.rs and references/* each moved their tests into a sibling `<module>/tests.rs` (diagnostics/tests.rs 2821, hover/tests.rs 1900, goto_def/tests.rs 1930 lines). server.rs did not. The test module has one subject, the handlers, so the size alone does not call for a split under heuristic 14. Moving it would bring the production file under the ceiling with no stitching, because a child `server/tests.rs` imports downward via `use super::*`. completion.rs has the same shape (production ends at line 1084, then about 2857 test lines) and grew from 3132 to 3941 lines this window. That file's measurement is carried as fk-d5dfe97a5613.

**Proposal:** Move server.rs's `mod tests` to server/tests.rs, as the sibling modules did. Record the h14 measurement (production about 1076 lines, stays whole) in the commit.

### R599 · fk-cc4329a75e3e · low · filed:8952
`crates/reify-mcp/src/types.rs::ParameterInfo` — h12, h11

The MCP wire types carry enum-valued facts as free `String`s: ParameterInfo.kind and .determinacy, ConstraintInfo.status, EvalStatusInfo.phase, and DiagnosticInfo.severity (from reify-core). reify-mcp defines no vocabulary for them, so each ReifyToolContext host invents its own. For kind, the CLI emits "Auto(free)" for a free auto cell while the GUI's cell_kind_gui_str emits "Auto" for both. For status, the CLI always emits "unknown" while the GUI emits satisfied/violated/indeterminate via satisfaction_token. Yet reify_get_constraints advertises filtering by 'satisfied'/'violated' with an exact `!=` compare, so on the CLI host that filter matches nothing. The severity filter, by contrast, is case-insensitive. ValueCellKind has no canonical keyword method. It is rendered to strings by four separate functions in three vocabularies: hover.rs "param/let/auto(free)/auto", CLI mcp_context "Param/Let/Auto(free)/Auto", and GUI engine.rs "Param/Let/Auto" and "param/let/auto".

**Proposal:** Make these fields serde enums in reify-mcp, or reuse reify-core's enums with a fixed serde rename, and give ValueCellKind one `keyword()` rendering that hover, both MCP hosts and the GUI derive from. The filter then compares typed values.

### R600 · fk-c7112257aa9f · low · open
`crates/reify-test-support/src/ptodo_cite_marker.rs::has_liveness_marker` — h11, h12, kind:cross-module

has_liveness_marker hand-codes the PTODO cite grammar: is_canonical_cite (1-5 digits, id at least 1) and hash_digit_occurrences. Its module doc states the rule 'as reify-audit's cite_occurrences reads it'. reify-audit's cite_grammar.rs says its single cite_occurrences/digit_run_id scanner exists because the grammar 'was previously three hand-rolled copies required to stay lock-step by three doc comments, which is a promise rather than a guarantee'. This file is a fourth copy, outside the crate, because those functions are pub(crate). The copy already diverges at the edges. hash_digit_occurrences counts every `#` followed by a digit, so a line with `#123456` or `#0` counts as a second cite here, while reify-audit's scanner does not count either. Its one consumer, units_length_closure_guard.rs, uses the predicate to prove its table rows' cites are liveness-checked. If the grammar drifts, that proof stops being true without anything failing.

**Proposal:** Export a narrow predicate from reify-audit's cite_grammar, either 'canonical cite occurrences on a line' or a has_sole_canonical_cite(line, id), and build has_liveness_marker on it. reify-test-support would gain a dependency on reify-audit, or the grammar would move into a small leaf crate both depend on. Either way, delete the local parser.

