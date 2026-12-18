# confusion census 2026-12-13

Project: reify

## Method

```yaml
run_id: census-reify-20261213
as_of_sha: 9a2e222eb18c2e294bd585bf1b283b495e831cef
since: 959ed158f83c7ff5624955b353e3ee16d34f0f47
evidence:
  window:
  - '2026-11-13T00:00:00+00:00'
  - '2026-12-13T00:00:00+00:00'
  sessions_enumerated: 6833
  skipped_coded: 512
  skipped_zero_signal: 3000
  mined: 40
  ledger_rows: 511
verification:
  confirmed: 4
  weakened: 0
  refuted: 9
  unverified: 0
cost:
  miner_calls: 40
  verify_calls: 17
  synthesis_calls: 1
  probe_calls: 3
  embedding_calls: 1
  wall_clock_secs: 874.151
inputs_consumed:
- review-reify-20261015
- review-all-reify-20261010
extra:
  inputs_consumed_note: '/hotspot-survey: no record matching plans/bug-hotspot-survey-<YYYY-MM-DD>[-<n>]-full-findings.json'
  screened:
    title: 0
    session: 0
    key: 1
    cross_instrument: 0
  attached: 0
  adjudicated: 10
  ledger_created_this_run: false
  ledger_state: ok
  ledger_pruned: 40
  ledger_error: null
  verify_normalisations:
    anchor_rewritten: 0
    anchor_from_remediation: 0
    anchor_from_title: 0
    tag_dropped: 1
    severity_missing: 0
    severity_substituted: 0
    severity_reason_missing: 0
    route_defaulted: 0
    remediation_rejected: 0
    reason_missing: 0
  reverify:
    due: 4
    offered: 4
    gone: 4
    present: 0
    inconclusive: 0
    deferred: 0
  slug_rejections:
    count: 0
    values: []
    values_omitted: 0
```

## Saturation

- batches: 2
- stop reason: saturated
- operator batch cap: 50 batch(es) (not reached -- mining stopped by: saturated)
  - batch 0: dup_rate=0.90 (total=20, succeeded=20, failed=0, saturated=True)
  - batch 1: dup_rate=0.95 (total=20, succeeded=20, failed=0, saturated=True)

## Screened

- per rule: title 0, session 0, key 1, cross_instrument 0
- inputs consumed: review-reify-20261015, review-all-reify-20261010
- inputs note: /hotspot-survey: no record matching plans/bug-hotspot-survey-<YYYY-MM-DD>[-<n>]-full-findings.json
- attached by key: "Stale source comment names a nonexistent crate path, sending recon agents on a search for a symbol that does not exist" (cand-20261208-5) → entry-cand-20261212-2 under fk-2f43ac24db0a; primary tag disagreement: standing h11, verifier h1

## Adjudication

- model text-embedding-3-small; attach at cosine >= 0.9, cluster at >= 0.85; at most 10 queue cluster(s) per run
- embeddings: 1 request(s), 5 embedded, 926 cached, 0 pruned
- queue depth: 798 pending candidate(s) in 798 cluster(s)
- processed this run: 10 cluster(s), 10 candidate(s)
- verified: "Stale code comment names a symbol in a crate that does not exist, sending a search to a dead target" (cand-20261212-2) for 1 candidate(s) across 1 session(s)
- verified: "Verify gate entry point assumed to be scripts/verify.sh but actually invoked from scripts/reify_verify/build.py" (cand-20261212-1) for 1 candidate(s) across 1 session(s)
- rejected: "Task spec assumes a measurement harness can serve as RED evidence, but the harness only prints zero eigenvalues and is left on the branch as a NOT-FOR-COMMIT file that would run heavy solves in the gate" (cand-20261210-2) for 1 candidate(s) across 1 session(s)
- rejected: "Background clippy run's log path repeatedly polled after the file never existed, with no check that the launch actually created it" (cand-20261210-1) for 1 candidate(s) across 1 session(s)
- rejected: "Metadata-only task-store heal has no plan/commit completion route, so a finished deliverable blocks and needs human close" (cand-20261209-5) for 1 candidate(s) across 1 session(s)
- verified: "Test-support helper gated by #[cfg(test)] pub(crate) is unreachable from integration test binaries, constraining where tests can live" (cand-20261209-4) for 1 candidate(s) across 1 session(s)
- rejected: "Rejection assertion satisfied by a missing-fixture error exit code, so the gate reports PASS for the wrong reason" (cand-20261209-3) for 1 candidate(s) across 1 session(s)
- rejected: "Missing-script environmental state collapsed to None, indistinguishable from excluded scope" (cand-20261209-2) for 1 candidate(s) across 1 session(s)
- rejected: "Startup merge-journal recovery reports a merge request as blocked with suggested_action investigate_and_retry even when its branch is gone (unknown_branch), so a retry cannot succeed" (cand-20261209-1) for 1 candidate(s) across 1 session(s)
- verified: "Stale source comment names a nonexistent crate path, sending recon agents on a search for a symbol that does not exist" (cand-20261208-5) for 1 candidate(s) across 1 session(s)

## Verification

- **ALL 3 verified-candidate cluster(s) were REJECTED and none survived.** Suspect a SYSTEMIC verifier failure (model unreachable, tool access denied, or unparseable verdicts) rather than genuinely unfounded claims: this is the observable signature of the 2026-08-03 sandbox incident, in which the verify subprocess was rooted outside the censused tree and every read was permission-denied. Check the run's per-cluster 'verify failed' warnings before reading this census as unremarkable -- a run with real findings is being reported as an empty one if this is systemic.
- handed all 3 novel cluster(s) to the verifier; operator verify cap: 150 (not reached).

## Origin x Manifestation Matrix

| origin \ manifested | implement | recon | unknown |
| --- | --- | --- | --- |
| implement | 1 | 0 | 0 |
| unknown | 0 | 1 | 2 |

## Synthesis

- applied: 0 phase refinement(s) to 0 cluster(s) and 0 new entr(ies); 0 correction(s) applied, 0 skipped
- standing, no new evidence: 114
- invariant violations this run: none
- unkeyed entries re-observed: 8

### New

- fk-2f43ac24db0a "Stale code comment names a symbol in a crate that does not exist, sending a search to a dead target": crates/reify-stdlib/src/loop_closure.rs names `reify_constraints::loop_closure` on lines 5, 6, 52, 498 and 682. The reify-constraints crate exists but has no loop_closure module, file or match. The symbols those comments point to (`NewtonConfig`, `solve_loop_closure_with_diagnostics`, `strip_world_sentinel`) are defined in the sibling crates/reify-stdlib/src/loop_closure_solver.rs. Under heuristic 1, informative names, this is a name that lies: the path says one location while the code lives in another. Under heuristic 11, SPOT, the comments are a second copy of where the symbols live, and it disagrees with the definitions. It is also the drift the Comments stance warns of. Two subagent sessions of one parent session followed the reference to a search that found nothing. Severity is low because the correct file is adjacent.
- fk-64e9273a90ed "Verify gate entry point assumed to be scripts/verify.sh but actually invoked from scripts/reify_verify/build.py": scripts/verify.sh is a two-line shim that execs scripts/verify.py. That file's docstring points to the scripts/reify_verify package, where cli.main runs the stages in scripts/reify_verify/build.py. The shim names neither the package nor build.py, so under heuristic 13, files make internal sense in isolation, a reader starting there is not told where the gate logic lives. Under heuristic 1, informative names, the build.py docstring still describes its stages as "in scripts/verify.sh's order", which presents verify.sh as holding the logic. One session started from the premise that verify.sh was the runner and corrected itself before editing. Severity is low because the shim is visibly tiny.
- fk-e7a412ac9d37 "Test-support helper gated by #[cfg(test)] pub(crate) is unreachable from integration test binaries, constraining where tests can live": In crates/reify-solver-elastic/src/elements/shell_frame.rs, `tilted_q_for_shell_tests` sits in `#[cfg(test)] pub(crate) mod test_support`. Integration binaries under tests/ link the library built without cfg(test) and cannot see `pub(crate)` items, so they cannot call it. The doc comment says only that every shell test module imports it. Under heuristic 13, files make internal sense in isolation, the placement limit cannot be read from the declaration and is learned from a compile failure. Under heuristic 11, SPOT, the remaining options are to keep the test in-crate or to duplicate the helper, and duplication gives the fixture a second home. Under the Tests stance, shared fixtures belong in a helper module that every test location can reach. All current callers are in-crate unit-test modules: membrane_cst.rs, geometric_stiffness/membrane.rs, membrane_load.rs, shell_assembly.rs and shell_frame.rs. One implement-phase session hit the limit. Severity is low: a one-off compile error.

### Re-observed

- fk-8439f1f175a4 "git grep invoked with context flag after pathspec and a pathspec placed before `--`, failing with exit 128" (gained 519e6a4f-d780-4ba0-8a01-82d50bfd2db2): no change stated
- fk-446efab13fd2 "Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch" (gained 1863bed1-c23e-46bd-a80c-c87a573ab36d, 9f4ed6b9-0e63-4f11-8ae9-0b016d982caa): no change stated
- fk-5400eb2cc331 "Task spec prose names a not-yet-landed dependency or field as existing substrate" (gained 1a070fe5-7fbc-415d-86b2-b65f14807333, 1863bed1-c23e-46bd-a80c-c87a573ab36d): no change stated

### Notes

- unverified: The git grep argument-order failure (fk-8439f1f175a4) gained a session even though reify's project CLAUDE.md states the grammar and the exit-128 messages, so the written rule may not be reaching, or not be steering, the agents that hit it. (evidence: The Warm lanes section of /home/leo/src/reify/CLAUDE.md gives the order (options, pattern, revisions, `--`, pathspecs) and both error strings. The brief lists session 519e6a4f-d780-4ba0-8a01-82d50bfd2db2 as gained this run. Whether that session had the file loaded, or postdates the bullet, was not checked.)
- unverified: The cause of fk-2f43ac24db0a attributes the stale `reify_constraints::loop_closure` references to a refactor, but the verdict establishes only that the references are stale, not how they came to be. (evidence: The verdict reason reports the absent module and where the symbols are defined now. It cites no commit or history showing a move. Origin and manifested phase stay unknown for the same reason.)
- unverified: The proposal for fk-64e9273a90ed may leave half of the confusion in place: it adds a comment to the shim but does not touch the build.py docstring that says the stages run "in scripts/verify.sh's order". (evidence: The verdict reason names both the silent shim and the build.py docstring as teaching the wrong location. The proposal addresses only the shim.)
- unverified: fk-446efab13fd2 and fk-5400eb2cc331 may be two views of one underlying condition, a task spec out of step with main, rather than independent findings. (evidence: Both gained session 1863bed1-c23e-46bd-a80c-c87a573ab36d this run. One concerns a spec path that no longer exists on main, the other spec prose naming substrate that has not landed. No session content was available to tell whether one task spec produced both.)
- unverified: The proposal for fk-e7a412ac9d37 documents the placement limit rather than removing it. Moving the helper to a location reachable from tests/ would remove the limit, but the brief does not weigh that option. (evidence: The proposal adds a statement on `test_support`. The severity reason names moving the helper to a shared test-support location as an alternative fix. The proposal's own wording says integration binaries need a shared helper under tests/common.)

## Findings

- area map: briefing review/briefing.yaml; areas analysis, assemblies, constraints-and-geometry, factory-infra, gui, kinematics-and-motion, language-pipeline, reify-audit, repo, tooling; overlay .claude/skills/review-all/project.md; rules `crates/reify-eval/src/{compute_persist,shell_extract_compute,morph_stage_*,engine_compute,modal_ops,dynamics_ops}.rs` → `analysis`, `crates/reify-eval/src/trajectory_ops.rs` → `kinematics-and-motion`, `crates/reify-eval/src/{geometry_ops*,topology_*,primitive_attribute_seed,selector_vocabulary_v2,sweep_classifier,structural_classifier,appearance,kernel_registry,dispatcher,warm_pool,realization_*,engine_constraints,relate_solve,tolerance_combine}` → `constraints-and-geometry`, `crates/reify-eval/` → `language-pipeline`, `crates/reify-stdlib/src/{trajectory/,joints,mechanism,loop_closure*,orientation,snapshot,flexures/}` → `kinematics-and-motion`, `crates/reify-stdlib/src/{dynamics/,modal/,fea,analysis,loads,supports,tensegrity}` → `analysis`, `crates/reify-stdlib/` → `constraints-and-geometry`, `crates/reify-compiler/src/connect.rs` → `assemblies`, `tree-sitter-reify/` → `language-pipeline`, `crates/{reify-constraints,reify-kernel-*,reify-geometry}/` → `constraints-and-geometry`, `crates/{reify-solver-elastic,reify-mesh-morph,reify-shell-extract,reify-fdm,reify-eval-fea-tests}/` → `analysis`, `crates/reify-gcode/` → `kinematics-and-motion`, `crates/{reify-cli,reify-lsp,reify-mcp,reify-config,reify-doc,reify-doc-build}/` → `tooling`, `crates/reify-audit/` → `reify-audit`, `dark-factory-orchestrator.yaml` → `factory-infra`, `gui/**` → `gui`
- 3 re-observed finding(s) are unverified: the census does not re-verify a catalogued finding, so a sighting this run only appends to its last_seen.

| id | key | area | sub_area | anchor | tags | severity | evidence_source | statement | proposal | verdict | disposition | first_seen | last_seen | supersedes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20261212-2 | fk-2f43ac24db0a | repo |  | crates/reify-stdlib/src/loop_closure.rs | h11, h1, comments, kind:confusion | low | agent-transcripts, present-tree | A code comment left behind after a refactor names a path and symbol that no longer exist, so an agent following the comment searches for something absent and loses context on the dead lead. Verifier: The stale reference is still there. /home/leo/src/reify/crates/reify-stdlib/src/loop_closure.rs names `reify_constraints::loop_closure` on lines 5, 6, 52, 498 and 682. The reify-constraints crate exists, but it has no loop_closure module or file, and no `loop_closure` match in its .rs files or Cargo.toml. The symbols those comments point to, `solve_loop_closure_with_diagnostics`, `strip_world_sentinel` and `NewtonConfig`, are defined in crates/reify-stdlib/src/loop_closure_solver.rs. A search for `reify_constraints::loop_closure` therefore lands on nothing. | Replace each `reify_constraints::loop_closure` reference (lines 5, 6, 52, 498, 682) with `crate::loop_closure_solver`, where `NewtonConfig`, `solve_loop_closure_with_diagnostics` and `strip_world_sentinel` are defined. | confirmed | filed:9530 | census-reify-20261213 | census-reify-20261213 |  |
| entry-cand-20261212-1 | fk-64e9273a90ed | repo |  | scripts/verify.sh | h13, h1, kind:confusion | low | agent-transcripts, present-tree | The location of the verification gate's runner is not discoverable from the expected entry script, so an agent can edit the wrong file; the agent only avoided this by a self-recorded premise correction. Verifier: scripts/verify.sh is a two-line shim that execs scripts/verify.py. That file's docstring points to the scripts/reify_verify package, and cli.main then runs the stages in scripts/reify_verify/build.py. The shim itself names neither the package nor build.py. The docstring of scripts/reify_verify/build.py still describes its stages as 'in scripts/verify.sh's order', which teaches that verify.sh holds the logic. An agent that starts from verify.sh, as the cluster's premise did, is not told where the runner lives. The shim is visibly tiny, so the risk is contained. | Add a one-line comment saying this is only a shim and the gate logic lives in scripts/verify.py and the scripts/reify_verify package (planning in build.py). | confirmed | filed:11799 | census-reify-20261213 | census-reify-20261213 |  |
| entry-cand-20261209-4 | fk-e7a412ac9d37 | repo |  | crates/reify-solver-elastic/src/elements/shell_frame.rs::test_support | h13, h11, tests, kind:confusion | low | agent-transcripts, present-tree | A test helper (tilted_q_for_shell_tests) is compiled only under cfg(test) and pub(crate), so integration tests under tests/ cannot call it. The agent must place tests inside the crate's unit-test module or duplicate the helper, and it cannot see from the helper's declaration alone which placements are valid. Verifier: In crates/reify-solver-elastic/src/elements/shell_frame.rs, `tilted_q_for_shell_tests` sits in `#[cfg(test)] pub(crate) mod test_support`. Integration binaries under tests/ link the library built without cfg(test), and `pub(crate)` is not visible outside the crate, so they cannot call it. The doc comment says only that every shell test module imports it. It does not say integration tests cannot reach it. Every current caller is an in-crate unit-test module: membrane_cst.rs, geometric_stiffness/membrane.rs, membrane_load.rs, shell_assembly.rs and shell_frame.rs itself. An agent therefore has to learn the placement limit from a compile failure. | State on `test_support` that `tilted_q_for_shell_tests` is visible only to in-crate `#[cfg(test)]` unit-test modules, not to tests/ integration binaries, which need a shared helper under tests/common. | confirmed | filed:11732 | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261124-5 | fk-7c118ae49c63 | repo |  | slug:search-tasks-miss-treated-as-absence | h10, kind:confusion | low | agent-transcripts | The agent used search_tasks to check whether a task had been created from a lost candidate. The search did not return task 10504, which already existed, so the agent wrote a close note saying no task existed. It found the error later and corrected it. A search miss is treated as proof of absence, and the lookup gives no signal that it is unreliable for this query, so a wrong record could have been left behind. Verifier: The claim is about the behaviour of the fused-memory `search_tasks` MCP tool, which this tree does not contain. The only evidence is one agent's own correction note, and the tree holds no task store or search code that could show whether the search misses task 10504. /home/leo/src/reify/CLAUDE.md only tells agents to use `search_tasks` for task operations. It says nothing that treats a miss as proof of absence, and no file in the tree produces, teaches or fails to guard against the false 'no task exists' conclusion. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261203-2 | fk-1bdddacfe045 | repo |  | slug:agent-shell-deleted-cwd-cleanup | kind:confusion | low | agent-transcripts | A one-line Bash command cd's into a mktemp -d extraction and then runs rm -rf on that directory in the same shell. The shell is left with a deleted cwd, and the trailing pwd/getcwd error makes the whole call exit 1 even though the unittest output says OK. The agent then reads a green run as a tool_error. Each later command also needs a check that it was not hit by the same deleted-cwd error. The fix is to run the extraction and test in a subshell, or to cd back out before cleanup. Verifier: The test class named in the evidence, TestMjsWorkflowReturnPinned, does exist in scripts/test_prd_decompose_verify_mjs.py. The confusion itself comes from a one-off Bash command that the agent wrote. That command cd's into a mktemp directory and then runs rm -rf on it in the same shell, which leaves a deleted cwd. No file in this tree produces, teaches, or fails to guard against that pattern. The cause is in the agent's shell usage and the tooling around it, and the test run itself was green (OK). |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261209-6 | fk-4dbfc32239f4 | repo |  | slug:grep-unscoped-lane-timeout | kind:confusion | low | agent-transcripts | The Grep call gave no path and only a negated glob (!plans/**), so it searched the whole lane tree. That tree is large, and the search did not finish within the tool's 20s limit. The tool's hint to use a more specific path or pattern is the only recovery signal, and the digest shows no narrowed retry. Verifier: The cluster describes a one-off Grep timeout in an agent session. It does not describe a fact about the current tree that I could check. The cause is how the agent called the tool (no path, only a negated glob) and how the tool behaves, and neither is tree content. I did not run a search to measure the tree or reproduce the timeout. The tree already advises scoped searches: reify's CLAUDE.md, under 'Warm lanes', says to search a lane with the Grep tool and to scope it. No existing file or directory in the tree produces or teaches this confusion, so there is nothing to remediate. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261210-2 | fk-7adbac24f893 | repo |  | slug:measurement-harness-not-red-evidence | comments, kind:confusion | low | agent-transcripts | The task spec gave a premise about what an existing measurement harness can prove. The harness does not provide that evidence, and its uncommitted-by-design header was ignored, leaving a heavy harness on the branch that the gate would execute. Verifier: The only match for the NOT-FOR-COMMIT harness in /home/leo/src/reify is the codebook entry that records this cluster, in docs/legibility/confusion-codebook.yaml. No harness file with that header exists in the tree. The cluster describes a task-spec premise and a file left on a task branch, so I can't observe either on the current main tree. I also found no tracked file that teaches or fails to guard against the confusion. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261210-1 | fk-9eea2d2b5944 | repo |  | slug:background-log-poll-without-launch-check | comments, kind:confusion | low | agent-transcripts | The agent treats /tmp/task-5841-clippy-default.log as a live progress file and re-checks it across many turns, getting no-such-file each time, without verifying the background launch or the path. The missing log is never diagnosed, so the same dead poll repeats. Verifier: The only trace of this in the tree is the codebook entry that records the sighting. Nothing else under /home/leo/src/reify mentions task-5841-clippy-default.log. The cluster describes one agent session's habit of polling a /tmp log that never existed. That is transient agent behavior in a session transcript, and it is not a property of any file in the tree. I could not read /tmp, because Bash was denied. The tree has no script, doc or file that creates, teaches or fails to guard that path, so there is nothing here to fix. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261209-5 | fk-dcc69c0f3a31 | repo |  | slug:metadata-only-heal-no-plan-commit-route | inv-9, kind:confusion | low | agent-transcripts | The pipeline's only completion path runs through a plan/commit route. A deliverable that is a metadata update applied directly via update_task has no such route, so the task cannot close without a human. Verifier: The only evidence is a single orchestrator escalation about task 11533. It says the task had no plan/commit route for a metadata-only deliverable that was applied through update_task. That completion gating belongs to the dark-factory orchestrator and the fused-memory task store, and neither is in /home/leo/src/reify. A search of reify's docs for 'metadata-only' and 'plan/commit route' found nothing that describes or governs such a route. This tree has no file I can point to that produces, teaches or fails to guard against the confusion, so I cannot confirm it as an observable fact about the current tree. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261209-3 | fk-31e29189cc79 | repo |  | scripts/prd-capability-check.py::observe_with_evidence | kind:confusion | low | agent-transcripts | A `rejection` assertion matches exit_code 1, and `reify check` on a nonexistent fixture also exits 1 with an I/O error. Because fixture_absent_evidence only runs for FAIL/UNPROVABLE, the PASS is never examined and the missing fixture goes unseen. Verifier: The claimed mechanism is gone from the current tree. `fixture_absent_evidence` no longer exists in any script. It was a stderr-sentinel parser that the typed-outcome PRD (docs/prds/v0_6/prd-probe-gate-typed-outcomes.md, task #8642) schedules for deletion. `scripts/prd-capability-check.py` now measures `fixture_present` at launch with `os.path.isfile`. `observe_with_evidence` returns INDETERMINATE for an absent fixture before any kind dispatch, so a CHECK probe's exit-1 match can no longer yield PASS on a missing fixture. `scripts/prd-decompose-verify.py` classifies from the typed `fixture_present` field: a record with `fixture_present: false` is set aside as fixture-absent, whatever its verdict. The quoted evidence describes a state that has since been superseded. I did not run the code or its tests. I also did not find a separate 'rejection' assertion type in the scripts. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261209-2 | fk-918ba86af0b1 | repo |  | crates/reify-test-support/src/orphan_audit.rs::run_orphan_audit | h10, kind:confusion | low | agent-transcripts | run_orphan_audit_at returns a distinct EnvUnavailable variant when the audit script is absent, but run_orphan_audit collapses EnvUnavailable and ExcludedScope into None after an eprintln. A later change cannot tell the two states apart from the return value, and the distinction survives only in prose and a private test. Verifier: The claim's premise is false in the current tree. In crates/reify-test-support/src/orphan_audit.rs, run_orphan_audit_at panics when the audit script is missing, with the message 'scripts/audit-orphan-producers.sh not found ... never an environment condition'. It does not return EnvUnavailable. EnvUnavailable is returned only when repo_root is not inside a git work tree. The test named in the claim, missing_script_is_env_unavailable, does not appear in a grep of *.rs files, and the file's own comment cites missing_script_panics_naming_the_path. The collapse to None does exist, but it is not lossy. settle() handles the two cases differently: EnvUnavailable panics when REIFY_REQUIRE_ORPHAN_AUDIT is set, and ExcludedScope never does. The skip policy is documented in the doc comment on run_orphan_audit, and the doc comment on the private OrphanAudit enum records the decision not to export it until a caller needs the distinction. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| cand-20261209-1 | fk-695401d0869f | repo |  | slug:merge-recovery-unknown-branch-retry-suggestion | h10, kind:confusion | low | agent-transcripts | The recovery path labels a non-retryable terminal state (branch not found) with a retry suggestion, so an agent following the suggestion repeats a futile action. Verifier: The code that emits suggested_action investigate_and_retry for unknown_branch during startup merge-journal recovery is not in /home/leo/src/reify. The string appears there only in the confusion-codebook entry that records this candidate. The only other mention of unknown_branch is docs/design/warm-lane-ref-visibility-seam.md, which describes the dark-factory classifier and does not mention suggested_action. The scripts in this tree that use suggested_action (docs-truth-sweep, pprdstatus-escalate, reify-audit-reinstall-escalate) have nothing to do with merge recovery. The claim therefore cannot be confirmed from this tree, and the cause lies in dark-factory tooling that this tree does not contain. |  | refuted | refuted | census-reify-20261213 | census-reify-20261213 |  |
| entry-cand-20261017-4 | fk-8439f1f175a4 | repo |  | slug:git-grep-argument-order | h10, kind:confusion | low | agent-transcripts | The agent appends `-A12` after the pattern and path, and writes `git grep -n PATTERN crates/ -- ':!*/tests/*'`. Git treats the path before `--` as a revision, so it reports 'unable to resolve revision: crates/'. Git also requires options to come before non-option arguments. The failure aborts the compound command, so the intended code read does not happen. Rewriting would need git grep's argument grammar, which is: options, then the pattern, then optional revisions, then `--`, then pathspecs. |  | unverified | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef | census-reify-20261112 | census-reify-20261112, census-reify-20261213 |  |
| entry-cand-20261205-4 | fk-446efab13fd2 | repo |  | slug:stale-task-target-path | h11, kind:confusion | low | agent-transcripts | The task's target path (crates/reify-eval/src/compute_targets/fea_loads.rs) is absent from main. A prior refactor commit (eb237f0a2e) relocated the mechanism into std.modal.analysis, and the task branch has zero commits. The agent must reconstruct the current target from git history and the reaper's blocked-status record, which costs context and risks acting on a stale premise. |  | unverified | filed:11733 | census-reify-20261206 | census-reify-20261206, census-reify-20261213 |  |
| entry-cand-20261205-1 | fk-5400eb2cc331 | repo |  | docs/prds/v0_6/spec-conformance-suite.md | h11, h10, kind:confusion | low | agent-transcripts | Task specs reference substrate that does not exist yet (a parity harness pending in #5521, a field absent from the type). The agent must detect and work around each reference, and an agent without that check could cite or build on nonexistent code. |  | unverified | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef | census-reify-20261206 | census-reify-20261206, census-reify-20261213 |  |

## Filed Tasks

| finding_key | title | step | resolution | task_id | ticket | disposition | project_root | note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| fk-2f43ac24db0a | Stale code comment names a symbol in a crate that does not exist, sending a search to a dead target | curator | combined | 9530 | tkt_0RY2RYVD9V1SYQ74CPY7DAF8YW | filed:9530 |  |  |
| fk-64e9273a90ed | Verify gate entry point assumed to be scripts/verify.sh but actually invoked from scripts/reify_verify/build.py | curator | created | 11799 | tkt_0RY2RYVP4TVRB8FX87F8K3XYW3 | filed:11799 |  |  |
| fk-e7a412ac9d37 | Test-support helper gated by #[cfg(test)] pub(crate) is unreachable from integration test binaries, constraining where tests can live | key | existing | 11732 |  | filed:11732 |  |  |
| fk-2f43ac24db0a | Stale source comment names a nonexistent crate path, sending recon agents on a search for a symbol that does not exist | key | combined | 9530 | tkt_0RY2RYVD9V1SYQ74CPY7DAF8YW | filed:9530 |  | same finding key as 'Stale code comment names a symbol in a crate that does not exist, sending a search to a dead target', routed earlier this run |
| fk-446efab13fd2 | Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch | key | existing | 11733 |  | filed:11733 |  |  |
|  | Deferred tool (Monitor) invoked before its schema is loaded via ToolSearch, causing wrong-parameter InputValidationError | curator | combined | 7915 | tkt_0RY2RYWF1FNHQWVXSWZPGMQ4F9 | filed:7915 |  |  |

## Structural

_no structural findings this run._

## Dispositions

- Re-verify at as_of_sha (D8): 4 due, 4 offered, 4 gone, 0 present, 0 inconclusive, 0 deferred by the verify cap.

| entry_id | finding_key | ticket | task_id | task_status | outcome | disposition | project_root |
| --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20260807-1 |  |  | 7894 | cancelled | cancelled (task 5910 decides the entry) | filed:5910 |  |
| entry-cand-20260807-1 |  |  | 5910 | pending | live | filed:5910 | /home/leo/src/dark-factory |
| entry-cand-20260921-14 |  |  | 7895 | cancelled | cancelled (task 5913 decides the entry) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20260921-14 |  |  | 5913 | done | done -> re-verified gone (fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef | /home/leo/src/dark-factory |
| entry-cand-20260823-13 |  |  | 7896 | done | done -> entry already fixed | fixed:ad0ab1acf3b7b3bb5220e2e9c36e4ac3f5e43f67 |  |
| entry-cand-20260912-9 |  |  | 7897 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260805-1 |  |  | 7898 | pending | live | filed:7898 |  |
| entry-cand-20260818-22 |  |  | 7899 | done | done -> entry already fixed | fixed:ad0ab1acf3b7b3bb5220e2e9c36e4ac3f5e43f67 |  |
| entry-cand-20260831-14 |  |  | 7902 | cancelled | cancelled -> re-filing tkt_0RW309C15X3Y9GB5DQKBWFKM0H from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260813-9 |  |  | 7903 | cancelled | cancelled -> re-filing tkt_0RW309CEWK4ZMJAYFZGKBXJP7M from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260821-14 |  |  | 7905 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260901-16 |  |  | 7907 | cancelled | cancelled (task 7960 decides the entry) | fixed:77df97265253c514ebd4fa0ef77361aafebeb929 |  |
| entry-cand-20260901-16 |  | tkt_0RW309CQ46Y4XMV82SNCC58XRQ | 7960 | done | done -> entry already fixed | fixed:77df97265253c514ebd4fa0ef77361aafebeb929 |  |
| entry-cand-20260803-1 |  |  | 7908 | done | done -> entry already fixed | fixed:ad0ab1acf3b7b3bb5220e2e9c36e4ac3f5e43f67 |  |
| entry-cand-20260901-17 |  |  | 7909 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260914-17 |  |  | 7910 | cancelled | cancelled -> re-filing tkt_0RWNEF5J8S2DVXAZ6GN8H5H4T6 from run census-reify-20261106 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260914-18 |  |  | 7912 | done | done (task 9431 decides the entry) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20260914-18 |  | tkt_0RW309D3JN4WBQX52BWG3KESDE | 9431 | done | done -> re-verified gone (fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20260921-16 |  |  | 7913 | cancelled | cancelled (task 5979 decides the entry) | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20260921-16 |  | tkt_0RWNEF66XM5Y4NPV4MASWWG64S | 5979 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 | /home/leo/src/dark-factory |
| entry-cand-20260911-20 |  |  | 7914 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260819-19 |  |  | 7915 | cancelled | abandoned (eligible to re-file; re-filed this run) | filed:7915 |  |
| entry-cand-20260908-10 |  |  | 7916 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260908-11 |  |  | 7917 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260903-25 |  |  | 7918 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260828-16 |  |  | 7919 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260915-20 |  |  | 7920 | cancelled | cancelled -> re-filing tkt_0RW309D9HGC305Y7YDSB0YJ465 from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260807-2 |  |  | 7921 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260910-18 |  |  | 7922 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260813-12 |  |  | 7923 | done | done -> entry already fixed | fixed:ad0ab1acf3b7b3bb5220e2e9c36e4ac3f5e43f67 |  |
| entry-cand-20260818-23 |  |  | 7924 | cancelled | cancelled -> re-filing tkt_0RW309DGXQA61N6SEEVYYAP8VT from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260923-10 |  |  | 7925 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260918-15 |  |  | 7926 | cancelled | cancelled -> re-filing tkt_0RW309VX04WN8MQPM15XB3DN7K from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260916-19 |  |  | 7927 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260916-20 |  |  | 7928 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260920-8 |  |  | 7929 | cancelled | cancelled -> re-filing tkt_0RW309W5XY2B5MPD2ZC79XVZMA from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260826-33 |  |  | 7930 | done | done -> re-filing tkt_0RW309WDNRGXQ0E7BSG19XRWBA from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260904-15 |  |  | 7931 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260912-11 |  |  | 7932 | cancelled | cancelled -> re-filing tkt_0RW309WPD3FDBWHRHPVRN24S90 from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260830-14 |  |  | 7933 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260926-5 |  |  | 8477 | cancelled | cancelled -> re-filing tkt_0RWNEF6HGX3V9AC38Y9Y63PC52 from run census-reify-20261106 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20261006-7 |  |  | 8476 | done | done -> re-filing tkt_0RW309WXG8BWE3XX2DBAEEGMN6 from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260924-8 | fk-e536a9dd5f09 |  | 9430 | done | done (task 11308 decides the entry) | accepted:11308 |  |
| entry-cand-20260924-8 | fk-e536a9dd5f09 | tkt_0RXT5X982G6Q1BMN9QWVMMSDKT | 11308 | cancelled | accepted | accepted:11308 |  |
| entry-cand-20261010-3 | fk-9c36e1e93a30 | tkt_0RWCTNTDD53A2NJ735C8EB501K | 9587 | done | done -> entry already fixed | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20260726-13 | fk-eaa27e3e892f |  | 9432 | cancelled | accepted | accepted:9432 |  |
| entry-cand-20260705-4 | fk-7fb018091f5a | tkt_0RWCTNTZB5BJ3A0K7BEGWKXJB4 | 9588 | cancelled | accepted | accepted:9588 |  |
| entry-cand-20261013-2 | fk-dcb1ccb996cf | tkt_0RWNEF3A2DDCR4SRK1MPTJGA16 | 9855 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20261023-2 | fk-4c97f2d190b8 | tkt_0RWNEF3PYXEMGF42PEXTKV33W2 | 9856 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20261021-5 | fk-bd1a1a099642 | tkt_0RWNEF458E1SXAV3MF7GFF7MTQ | 9441 | done | done -> entry already fixed | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261021-5 | fk-bd1a1a099642 | tkt_0RWWQC64CMQGZA5AAEYHH9QJ7R | 9414 | done | done (task 9441 decides the entry) | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261017-4 | fk-8439f1f175a4 | tkt_0RXT5X8XMGPMN8SACNPX794DW1 | 11307 | done | done -> re-verified gone (fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20261102-1 | fk-b86df78cf29f |  | 9993 | done | done -> entry already fixed | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261124-4 | fk-0fe73c540ad9 |  | 11156 | pending | live | filed:11156 |  |
| entry-cand-20261205-1 | fk-5400eb2cc331 | tkt_0RXT5X8MT788MF1QJW1JTBWRNG | 11306 | done | done -> re-verified gone (fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |

- entry-cand-20260921-14: open -> fixed, fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef
- entry-cand-20260914-18: open -> fixed, fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef
- entry-cand-20260924-8: open -> accepted, accepted by task 11308
- entry-cand-20260726-13: open -> accepted, accepted by task 9432
- entry-cand-20260705-4: open -> accepted, accepted by task 9588
- entry-cand-20261017-4: open -> fixed, fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef
- entry-cand-20261205-1: open -> fixed, fixed at 9a2e222eb18c2e294bd585bf1b283b495e831cef

## Sighting Fit

- 1 withheld entr(ies) could reach 2 sightings only through attached sightings no rule placed. Each such sighting's quoted evidence was judged against the mechanism its entry's title names; only a confirmed one counts.
  - "Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch" (entry-cand-20261205-4): confirmed 08aa54eb-54ab-43be-86d4-fe57caa757b3, 1863bed1-c23e-46bd-a80c-c87a573ab36d, 9f4ed6b9-0e63-4f11-8ae9-0b016d982caa; refuted c5eeba71-ba47-4491-a0cd-2112e221427d; unchecked none

## Cost

invoke calls: sonnet miner=40, sonnet verify=17, fable synthesis=1, haiku headroom-probe=3, sonnet sighting-fit=1
