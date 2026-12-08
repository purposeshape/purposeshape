# confusion census 2026-12-06

Project: reify

## Method

```yaml
run_id: census-reify-20261206
as_of_sha: 959ed158f83c7ff5624955b353e3ee16d34f0f47
since: 2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4
evidence:
  window:
  - '2026-11-06T00:00:00+00:00'
  - '2026-12-06T00:00:00+00:00'
  sessions_enumerated: 5263
  skipped_coded: 376
  skipped_zero_signal: 2448
  mined: 40
  ledger_rows: 521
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
  wall_clock_secs: 733.62
inputs_consumed:
- review-reify-20261015
- review-all-reify-20261010
extra:
  inputs_consumed_note: '/hotspot-survey: no record matching plans/bug-hotspot-survey-<YYYY-MM-DD>[-<n>]-full-findings.json'
  screened:
    title: 0
    session: 0
    key: 0
    cross_instrument: 0
  attached: 0
  adjudicated: 10
  ledger_created_this_run: false
  ledger_state: ok
  ledger_pruned: 405
  ledger_error: null
  verify_normalisations:
    anchor_rewritten: 0
    anchor_from_remediation: 0
    anchor_from_title: 0
    tag_dropped: 0
    severity_missing: 0
    severity_substituted: 0
    severity_reason_missing: 0
    route_defaulted: 0
    remediation_rejected: 0
    reason_missing: 0
  reverify:
    due: 4
    offered: 4
    gone: 3
    present: 1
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

- per rule: title 0, session 0, key 0, cross_instrument 0
- inputs consumed: review-reify-20261015, review-all-reify-20261010
- inputs note: /hotspot-survey: no record matching plans/bug-hotspot-survey-<YYYY-MM-DD>[-<n>]-full-findings.json

## Adjudication

- model text-embedding-3-small; attach at cosine >= 0.9, cluster at >= 0.85; at most 10 queue cluster(s) per run
- embeddings: 1 request(s), 30 embedded, 891 cached, 17 pruned
- queue depth: 789 pending candidate(s) in 789 cluster(s)
- processed this run: 10 cluster(s), 10 candidate(s)
- verified: "Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch" (cand-20261205-4) for 1 candidate(s) across 1 session(s)
- rejected: "Heal tasks marked applied via task-store metadata.files with no repository commits on the task branch" (cand-20261205-3) for 1 candidate(s) across 1 session(s)
- verified: "Warm-lane .task/metadata.json assumed present but absent while plan.json exists at the same path" (cand-20261205-2) for 1 candidate(s) across 1 session(s)
- verified: "Task spec prose names a not-yet-landed dependency or field as existing substrate" (cand-20261205-1) for 1 candidate(s) across 1 session(s)
- rejected: "Shell test runner reports missing infrastructure tree as per-member test failures" (cand-20261204-2) for 1 candidate(s) across 1 session(s)
- rejected: "Escalation queue polled repeatedly with alternating level and compact filters instead of one consolidated query" (cand-20261204-1) for 1 candidate(s) across 1 session(s)
- rejected: "Test fixture field names assumed as x/y when the fixture defines width/height, so tests reference unknown cells" (cand-20261203-1) for 1 candidate(s) across 1 session(s)
- rejected: "Design doc topology.md states a blanket selector-coercion rule that contradicts spec §3.3.3 for fillet, chamfer, chamfer_asymmetric, draft and shell_open" (cand-20261201-1) for 1 candidate(s) across 1 session(s)
- rejected: "Git command targets a task branch name assumed to be a lane's tip, but the lane worktree is checked out to a different task branch" (cand-20261129-2) for 1 candidate(s) across 1 session(s)
- rejected: "Freshness script header misstates build dependencies, so an agent reading it draws a false conclusion about what cargo install builds" (cand-20261129-1) for 1 candidate(s) across 1 session(s)

## Verification

- handed all 3 novel cluster(s) to the verifier; operator verify cap: 150 (not reached).

## Origin x Manifestation Matrix

| origin \ manifested | implement | recon | unknown |
| --- | --- | --- | --- |
| prd | 1 | 1 | 0 |
| unknown | 0 | 0 | 2 |

## Synthesis

- applied: 1 phase refinement(s) to 1 cluster(s) and 1 new entr(ies); 0 correction(s) applied, 0 skipped
- standing, no new evidence: 120
- invariant violations this run: none
- unkeyed entries re-observed: 6

### New

- fk-0fe73c540ad9 "PRD acceptance criterion names a type (SchemaNode) that does not exist in code; the substitute mapping is recorded only in scattered comments and notes": Acceptance criterion 7 of docs/prds/auto-type-param-resolution.md (line 96, also lines 31, 68 and 109) is worded in terms of a SchemaNode's topology fingerprint, but no SchemaNode type exists in crates/. Every hit there is a comment or a test doc-comment. The PRD has 0 matches for topology_fingerprint, so the mapping to EvaluationGraph::topology_fingerprint() is recorded only in code comments and in crates/reify-eval/tests/harness_auto_resolution/auto_type_param_topology_trigger_tests.rs:50-54. Under heuristic 1, informative names, the criterion names a thing a reader cannot find as a symbol. Under heuristic 11, SPOT, the criterion-to-mechanism mapping has no single home and has to be reconstructed from several files. Under the Comments stance, rationale that must persist belongs in a tracked doc with a pointer from the code, and here it lives only inline. Severity is low: the cost is a grep for a missing symbol before the test file supplies the mapping. The proposal is a note on criterion 7 naming the real mechanism and its pinning test.
- fk-446efab13fd2 "Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch": crates/reify-eval/src/compute_targets/fea_loads.rs does not exist on main. The directory holds fea_diagnostics.rs, load_cases.rs, membrane_load.rs, tensegrity_load.rs and others. The only tracked mention of the path is docs/legibility/confusion-codebook.yaml. The stale reference sits in the task spec, which is task-store data outside the tree. Under heuristic 11, SPOT, the task record holds its own copy of a code location that nothing derives from the tree, so it does not follow when the code moves. Only the path's absence was verified. The cause's account of a refactor (eb237f0a2e) folding the mechanism into std.modal.analysis, and of an empty task branch, was not checked. Severity is low: one wasted investigation per stale spec, with no source touched. There is no proposal, because nothing in this tree carries the stale reference.
- fk-d05d3f25a300 "Warm-lane .task/metadata.json assumed present but absent while plan.json exists at the same path": In /home/leo/src/warm-lanes/worktrees/_lane-13/.task/ there are only two symlinks, plan.json and iterations.jsonl, both pointing into .task-meta/task-5010/. There is no metadata.json, so a read of it there fails as the session reported. A search of the reify tree's md, sh and py files found no mention of .task/metadata.json. Which artifacts are linked into a lane is decided by dark-factory's artifacts.py (ARTIFACT_ROOTS, LANE_SYMLINKED_ARTIFACTS), which this tree does not contain. Under heuristic 11, SPOT, the lane layout has one home, and it is outside the tree the agent is working in. Under heuristic 13, files make internal sense in isolation, the contents of a lane's .task/ cannot be predicted from the lane or from the reify tree alone. Severity is low: a few failed reads, recovery from plan.json, and no wrong change. There is no proposal, because the deciding code is in dark-factory.
- fk-5400eb2cc331 "Task spec prose names a not-yet-landed dependency or field as existing substrate": docs/prds/v0_6/spec-conformance-suite.md line 50 says the η/#5521 cross-driver parity harness 'does not exist yet' and that no in-tree parity test asserts cross-driver diagnostic-set equality. Line 113 and lines 215-216 wire task χ #6787 to #5521 as a dependency without repeating that caveat. Under heuristic 11, SPOT, the fact that the harness is pending is stated at one point, while the dependency is stated at others that do not point back to it. Under heuristic 10, clear invariants informatively, redundantly, uniformly enforced, the rule that a named dependency must already exist as substrate is not checked where the dependency is named, so a reader of the dependency table alone can take the harness for existing code. The verified evidence is in the PRD only. The task-spec text and the claim that a type lacks a field are outside the tree and were not checked. Severity is low, because the PRD does state the absence. The proposal is to mark #5521 as pending in the line-113 row and the χ wiring note.

### Re-observed

_none this run._

### Phase Refinements

- fk-5400eb2cc331: origin prd, manifested implement (The only evidence the verdict confirmed is in the PRD: docs/prds/v0_6/spec-conformance-suite.md names #5521 as a dependency on line 113 and lines 215-216 and flags its absence only on line 50. The task-spec text could not be checked. The brief therefore places the origin in the PRD rather than unknown. The manifested phase stays as stamped.)

### Notes

- unverified: The title and cause of fk-5400eb2cc331 are broader than what was confirmed. (evidence: The title speaks of task spec prose and of a field absent from a type. The verdict confirmed only the PRD's uneven statement of the #5521 harness's absence, and says the task-spec text and the missing-field claim could not be checked.)
- unverified: The cause of fk-446efab13fd2 includes a refactor history that no one checked. (evidence: The verdict says commit eb237f0a2e and the task's branch state were not checked. Only the absence of crates/reify-eval/src/compute_targets/fea_loads.rs and its single tracked mention, in docs/legibility/confusion-codebook.yaml, were confirmed. That mention is the codebook's own record of the path, not a source that teaches it.)
- unverified: The reify project instructions may already point to where a lane's metadata.json lives, which would narrow fk-d05d3f25a300's 'nothing in the tree teaches that path'. (evidence: The Pointers table in /home/leo/src/reify/CLAUDE.md, as supplied with this run, has a row titled "A lane's `.task/`: which task artifacts it links, where metadata.json / reviews / verdicts live". It points to dark-factory's orchestrator/src/orchestrator/artifacts.py and agents/lane_task_guidance.py. The verdict searched for the literal string .task/metadata.json, which that row does not contain. Whether the session's agent had this row in view was not established.)
- unverified: Two findings are routed mechanical with no proposal, and any fix for them would be made outside the reify tree. (evidence: fk-446efab13fd2's stale reference is in the task store. fk-d05d3f25a300's lane layout is decided by dark-factory's artifacts.py. Both verdicts carry proposal: null with route: mechanical.)
- unverified: For fk-446efab13fd2 and fk-d05d3f25a300 the brief's evidence does not place either phase better than the unknown stamp, so no refinement was made. (evidence: Each rests on a single session. For fk-446efab13fd2, how the task spec came to hold the path (written stale, or made stale by a later refactor) is unverified. For fk-d05d3f25a300, the brief does not say in which phase the agent attempted the read.)

## Findings

- area map: briefing review/briefing.yaml; areas analysis, assemblies, constraints-and-geometry, factory-infra, gui, kinematics-and-motion, language-pipeline, reify-audit, repo, tooling; overlay .claude/skills/review-all/project.md; rules `crates/reify-eval/src/{compute_persist,shell_extract_compute,morph_stage_*,engine_compute,modal_ops,dynamics_ops}.rs` → `analysis`, `crates/reify-eval/src/trajectory_ops.rs` → `kinematics-and-motion`, `crates/reify-eval/src/{geometry_ops*,topology_*,primitive_attribute_seed,selector_vocabulary_v2,sweep_classifier,structural_classifier,appearance,kernel_registry,dispatcher,warm_pool,realization_*,engine_constraints,relate_solve,tolerance_combine}` → `constraints-and-geometry`, `crates/reify-eval/` → `language-pipeline`, `crates/reify-stdlib/src/{trajectory/,joints,mechanism,loop_closure*,orientation,snapshot,flexures/}` → `kinematics-and-motion`, `crates/reify-stdlib/src/{dynamics/,modal/,fea,analysis,loads,supports,tensegrity}` → `analysis`, `crates/reify-stdlib/` → `constraints-and-geometry`, `crates/reify-compiler/src/connect.rs` → `assemblies`, `tree-sitter-reify/` → `language-pipeline`, `crates/{reify-constraints,reify-kernel-*,reify-geometry}/` → `constraints-and-geometry`, `crates/{reify-solver-elastic,reify-mesh-morph,reify-shell-extract,reify-fdm,reify-eval-fea-tests}/` → `analysis`, `crates/reify-gcode/` → `kinematics-and-motion`, `crates/{reify-cli,reify-lsp,reify-mcp,reify-config,reify-doc,reify-doc-build}/` → `tooling`, `crates/reify-audit/` → `reify-audit`, `dark-factory-orchestrator.yaml` → `factory-infra`, `gui/**` → `gui`

| id | key | area | sub_area | anchor | tags | severity | evidence_source | statement | proposal | verdict | disposition | first_seen | last_seen | supersedes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20261124-4 | fk-0fe73c540ad9 | repo |  | docs/prds/auto-type-param-resolution.md | h11, h1, comments, kind:confusion | low | agent-transcripts, present-tree | The PRD words a criterion in terms of a forward-looking architectural concept (SchemaNode) that was never built as a Rust type. The real stand-in, EvaluationGraph::topology_fingerprint(), is documented only in production comments, tests and notes. An agent working from the PRD searches for a nonexistent symbol and must reconstruct the mapping from several files, which raises the cost and risk of the next change. Verifier: docs/prds/auto-type-param-resolution.md criterion 7 (line 96, also lines 31, 68 and 109) says 'Resolution flips a SchemaNode's topology fingerprint'. No SchemaNode type exists in crates/. Every crates/ hit is a comment or a test doc-comment: auto_type_param.rs:100 and :1368, forall_elaborate.rs:141, :294 and :310, forall_statement_lower_tests.rs:2270 and :2456, and the test at crates/reify-eval/tests/harness_auto_resolution/auto_type_param_topology_trigger_tests.rs:50-54. That test file says the fingerprint stands in for the 'SchemaNode.compute()' concept in arch §6.2-6.4. The PRD never mentions topology_fingerprint (0 matches), so the mapping from SchemaNode to the real mechanism is recorded only in code comments and tests. An agent working from the PRD has to reconstruct it from several files. | Add a note to acceptance criterion 7 saying that SchemaNode is an architectural concept with no Rust type, and that the criterion is realised by EvaluationGraph::topology_fingerprint(), pinned by crates/reify-eval/tests/harness_auto_resolution/auto_type_param_topology_trigger_tests.rs. | confirmed | filed:11156 | census-reify-20261206 | census-reify-20261206 |  |
| entry-cand-20261205-4 | fk-446efab13fd2 | repo |  | slug:stale-task-target-path | h11, kind:confusion | low | agent-transcripts, present-tree | The task's target path (crates/reify-eval/src/compute_targets/fea_loads.rs) is absent from main. A prior refactor commit (eb237f0a2e) relocated the mechanism into std.modal.analysis, and the task branch has zero commits. The agent must reconstruct the current target from git history and the reaper's blocked-status record, which costs context and risks acting on a stale premise. Verifier: crates/reify-eval/src/compute_targets/fea_loads.rs does not exist. The directory holds fea_diagnostics.rs, load_cases.rs, membrane_load.rs, tensegrity_load.rs and others, but no fea_loads.rs. The only tracked mention of the path is docs/legibility/confusion-codebook.yaml. I did not check commit eb237f0a2e or the task's branch state, so the claim that a refactor moved the mechanism into std.modal.analysis is unverified. The stale reference sits in the task spec, which is task-store data outside this tree. |  | confirmed | open | census-reify-20261206 | census-reify-20261206 |  |
| entry-cand-20261205-2 | fk-d05d3f25a300 | repo |  | slug:warm-lane-task-metadata-absent | h11, h13, kind:confusion | low | agent-transcripts, present-tree | The agent reads .task/metadata.json in the warm-lane worktree on the assumption it exists. It is missing there while plan.json is present, so the agent spends repeated turns on failed reads and has to re-derive the bootstrap layout. Verifier: In the current tree, /home/leo/src/warm-lanes/worktrees/_lane-13/.task/ holds only two symlinks: plan.json and iterations.jsonl. They point into .task-meta/task-5010/. There is no metadata.json, so a read of it there fails as reported. A search of the reify tree's md, sh and py files found no mention of .task/metadata.json, so nothing in the tree teaches that path. Which artifacts get linked into a lane is decided by dark-factory's artifacts.py (ARTIFACT_ROOTS, LANE_SYMLINKED_ARTIFACTS), which this tree doesn't contain. |  | confirmed | open | census-reify-20261206 | census-reify-20261206 |  |
| entry-cand-20261205-1 | fk-5400eb2cc331 | repo |  | docs/prds/v0_6/spec-conformance-suite.md | h11, h10, kind:confusion | low | agent-transcripts, present-tree | Task specs reference substrate that does not exist yet (a parity harness pending in #5521, a field absent from the type). The agent must detect and work around each reference, and an agent without that check could cite or build on nonexistent code. Verifier: The tree supports the sighting. docs/prds/v0_6/spec-conformance-suite.md line 50 says the η/#5521 cross-driver parity harness 'does not exist yet' and that no in-tree parity test asserts cross-driver diagnostic-set equality. Lines 113 and 215-216 wire task χ #6787 to #5521 as a dependency. The harness is therefore described in several places as a dependency, with its absence flagged in only one. A reader of the dependency table could take it for existing substrate. The cited task-spec text is a task record outside the tree. I could not check it, and I could not check the claim that the type lacks a field. | In the dependency table row for resolution-unification (line 113) and the χ wiring note (lines 215-216), mark #5521 as a pending dependency whose harness does not yet exist, so the caveat is not stated only on line 50. | confirmed | filed:11306 | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261116-4 | fk-ba422c4726c1 | repo |  | docs/prds/v0_6/direction-typing.md | h11, kind:confusion | low | agent-transcripts | A task's RED-test premise (B17) assumed feature-datum projections are available when pattern and mirror operations compile. They actually resolve only after geometry ops compile, so those operations see undef. The false premise was found only when the architect examined the task, which blocked it (9638). The ordering of datum-projection resolution relative to geometry-op compilation is not stated where task authors would see it. Verifier: The ordering is now written down where task authors will read it. `docs/prds/v0_6/direction-typing.md` (line 276) and `direction-typing.capability-manifest.md` (line 140) both separate ε's displayed projection on feature datums from ε′ #10154, where kernel-minted datums reach geometry ops. The cause is covered by `docs/prds/v0_6/realized-world-evaluation.md`, which makes realization-dependent values resolve at one site. The direction-typing program is marked SHIPPED, with ε #9638 and ε′ #10154 landed. I did not find a sentence in the compiler source that states 'datum projections resolve after geometry ops compile'. The PRDs are enough for a task author, though, and the original block was a one-time false premise in a RED-test spec. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261118-4 | fk-5608661ec7e1 | repo |  | slug:cargo-metadata-offline-unchecked-exit | h10, kind:confusion | low | agent-transcripts | The agent redirects `cargo metadata --offline --locked` output to a file and parses it with python in the same command. On a cold registry cargo fails (rc=101, 'attempting to make an HTTP request, but --offline was specified'), the file is empty, and the real cause is buried above a JSONDecodeError 'Expecting value: line 1 column 1 (char 0)'. The cargo exit status is not checked before parsing, so the failure looks like a parse bug. A similar empty-input JSONDecodeError appears after an 'unparsed tree line' error in a second analysis script. Verifier: The cluster describes an ad-hoc shell pipeline that a subagent wrote in its own session. That pipeline redirects `cargo metadata --offline` into a file and runs python on it without checking cargo's exit status. No file in the tree contains it. The tree's own callers do check the status. `scripts/affected-crates-lib.sh` line 196 captures the metadata with `\|\| { ... }` and falls back to ALL with an explicit message naming a cold registry cache. `tests/infra/test_affected_crates_lib.sh` line 946 uses `if ! meta=... cargo metadata`. So the tree guards against this failure where it runs `cargo metadata`, and no specific existing file produces or teaches the confusion. The cause lies in the agent's own improvised commands. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261205-3 | fk-f92bd9216a74 | repo |  | slug:task-store-metadata-files-vs-repo-state | h11, kind:confusion | low | agent-transcripts | Task-store updates that record file lists (metadata.files) are treated as applied repository changes, so tasks show already-applied heals while the branch has 0 commits over main and the referenced paths do not exist in main. Agents cannot reconcile store state with the repository and stall the escalation. Verifier: The cluster describes the state of the task store (fused-memory `update_task` with a `files` key), not a file in this tree. I could not confirm it. Bash was denied, so I couldn't check the task store or `git log`. A glob of `.git/refs/heads/task/11216*` found no loose ref. That doesn't settle it, because the branch may be packed or already gone. If the confusion is real, it comes from the task-store and escalation tooling in fused-memory and dark-factory. This tree doesn't contain that tooling, and no existing file here produces or fails to guard against it. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261204-2 | fk-4f8a643ed11d | repo |  | tests/infra/run_all.sh | h10, kind:confusion | low | agent-transcripts | run_all emits one 'No such file or directory' FAILED line per member once the infra tree is gone, and the data-factory classifier treats these as test failures, with no self-check distinguishing missing infrastructure from real failures. Verifier: The current tests/infra/run_all.sh already has the self-check the cluster says is missing. Its header documents a worktree-removal interruption guard (task #5261). If INFRA_DIR vanishes mid-run, the script emits a single `=== INTERRUPTED (worktree removed) ===` marker and exits 99. It does this instead of emitting per-member 'No such file or directory' (rc 127) FAILED lines, and 99 is a distinct code so dark-factory's ENV_TRANSIENT classifier can key off it. The guard is implemented as `_ra_interrupt_if_worktree_gone`, which appears 14 times in the file. The sighting probably came from a run before this guard landed, or one where the guard was not armed. It is armed only for a real no-arg `bash run_all.sh` run, not for fixtures that point INFRA_DIR at a temp dir. Any remaining misclassification would sit in dark-factory's classifier, which this tree does not contain. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261204-1 | fk-01371752e47b | repo |  | slug:escalation-watcher-repeated-polling | h2, kind:confusion | low | agent-transcripts | The watcher re-issues mcp__escalation__get_pending_escalations many times (x3 at level 1, x9 at level 2 compact, x7 at level 1 compact) while the queue state appears unchanged, cycling filter parameters rather than fetching once and acting on the result. This wastes context and tool calls and obscures which escalations are actually pending. Verifier: The claim is about how a watcher agent behaves in one session (b8563538, 2026-12-04), and I can't observe that in this tree. The repeated mcp__escalation__get_pending_escalations calls come from the dark-factory orchestrator and watcher tooling, which this tree doesn't contain. The pattern is also not new. docs/legibility/confusion-codebook.yaml already records the same polling-retry behaviour in several earlier sightings, including 7 retries in one session and 6–10 retries after a CEILING exit. No file in /home/leo/src/reify produces or teaches this behaviour, and none could guard against it. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261203-1 | fk-d82e117208e8 | repo |  | slug:fixture-field-name-assumption | h13, kind:confusion | low | agent-transcripts | The agent assumed the fixture's autos use x/y coordinate fields without checking the fixture's actual schema, so box rows named cells the fixture does not define. Both the tests and a probe message had to be rewritten after the failure surfaced. Verifier: I couldn't find a fixture in tests/ that matches the cluster. The only 'autos' hits are an unrelated comment in tests/prd-gate/fixtures/driver_contract_allow_indeterminate.ri and the infra canon-cache fixtures, and none of them defines width/height autos or box rows. The evidence is one agent's own slip, and the agent fixed it in the same session. The tree doesn't show a file that teaches the x/y assumption or fails to guard against it. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261201-1 | fk-1d4a1990b194 | repo |  | crates/reify-mcp/src/tools/chunks/topology.md | h11, kind:confusion | low | agent-transcripts | A documentation paragraph asserted that a selector used outside three coercion sites gives a silent wrong answer. The spec lists several operations that resolve selectors against the built body, so the paragraph was false and would mislead a later agent working on those operations. Verifier: There is no docs/topology.md in the tree. The matching file is crates/reify-mcp/src/tools/chunks/topology.md. Lines 42-48 still say selectors are coerced at 'exactly three' sites and that anywhere else gives a silent wrong answer. The very next sentence, at lines 46-48, then says the selector argument of fillet, chamfer, chamfer_asymmetric, draft and shell_open is not such a place, because the op resolves it against the built body. That carve-out is the correction the cluster says was missing, so the contradiction has already been fixed. I did not open spec §3.3.3 to compare it against the carve-out. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261129-2 | fk-16693a5c7e28 | repo |  | slug:wrong-task-branch-assumed-in-lane-worktree | h10, kind:confusion | low | agent-transcripts | The agent ran git against task/10562 from a worktree whose HEAD was on task/10563, so the revision did not resolve and the agent's assumed branch state was wrong. A wrong branch assumption can route an escalation decision or merge to the wrong task. Verifier: The cluster describes one agent session's runtime error: `git` run against `task/10562` from a lane worktree whose HEAD was on `task/10563`. That is transient worktree and branch state in a session, not a fact about the current reify tree. The cluster cites no file in the tree that produces, teaches, or fails to guard against it. Lane acquisition and branch assignment are dark-factory orchestrator tooling, which this tree does not contain. I did not read or search the tree for this, so I found no tracked artifact that could be the source. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |
| cand-20261129-1 | fk-2050c8bc5f4b | repo |  | scripts/reify-audit-freshness.sh | kind:confusion | low | agent-transcripts | A code comment in the freshness script asserts that cargo install pulls in the full compiler stack via reify-test-support, which is inaccurate because that crate is only a dev-dependency and cargo install does not build dev-dependencies. An agent relying on the header would form the wrong picture of the install footprint. Verifier: The claim doesn't hold in the current tree. scripts/reify-audit-freshness.sh doesn't mention reify-test-support, a compiler stack, or a transitive build footprint. Its only `cargo install` mentions are a note that the script never invokes it (line 158) and a reinstall hint (line 498). A search of scripts/reify-audit-* found no such statement either. In crates/reify-audit/Cargo.toml, reify-test-support is a dev-dependency (line 42), so a header saying otherwise would be wrong. But no such header is present now, so the misleading text has already been removed or reworded. |  | refuted | refuted | census-reify-20261206 | census-reify-20261206 |  |

## Filed Tasks

| finding_key | title | step | resolution | task_id | ticket | disposition | project_root | note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| fk-0fe73c540ad9 | PRD acceptance criterion names a type (SchemaNode) that does not exist in code; the substitute mapping is recorded only in scattered comments and notes | semantic | existing | 11156 |  | filed:11156 |  |  |
| fk-5400eb2cc331 | Task spec prose names a not-yet-landed dependency or field as existing substrate | curator | created | 11306 | tkt_0RXT5X8MT788MF1QJW1JTBWRNG | filed:11306 |  |  |
| fk-8439f1f175a4 | git grep invoked with context flag after pathspec and a pathspec placed before `--`, failing with exit 128 | curator | created | 11307 | tkt_0RXT5X8XMGPMN8SACNPX794DW1 | filed:11307 |  |  |
| fk-e536a9dd5f09 | Plan.json or task-meta iteration artifact missing at bootstrap | curator | created | 11308 | tkt_0RXT5X982G6Q1BMN9QWVMMSDKT | filed:11308 |  |  |

## Structural

_no structural findings this run._

## Dispositions

- Re-verify at as_of_sha (D8): 4 due, 4 offered, 3 gone, 1 present, 0 inconclusive, 0 deferred by the verify cap.

| entry_id | finding_key | ticket | task_id | task_status | outcome | disposition | project_root |
| --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20260807-1 |  |  | 7894 | cancelled | cancelled (task 5910 decides the entry) | filed:5910 |  |
| entry-cand-20260807-1 |  |  | 5910 | pending | live | filed:5910 | /home/leo/src/dark-factory |
| entry-cand-20260921-14 |  |  | 7895 | cancelled | cancelled (task 5913 decides the entry) | filed:5913 |  |
| entry-cand-20260921-14 |  |  | 5913 | pending | live | filed:5913 | /home/leo/src/dark-factory |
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
| entry-cand-20260914-18 |  |  | 7912 | done | done (task 9431 decides the entry) | filed:9431 |  |
| entry-cand-20260914-18 |  | tkt_0RW309D3JN4WBQX52BWG3KESDE | 9431 | pending | live | filed:9431 |  |
| entry-cand-20260921-16 |  |  | 7913 | cancelled | cancelled (task 5979 decides the entry) | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20260921-16 |  | tkt_0RWNEF66XM5Y4NPV4MASWWG64S | 5979 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 | /home/leo/src/dark-factory |
| entry-cand-20260911-20 |  |  | 7914 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260819-19 |  |  | 7915 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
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
| entry-cand-20260924-8 | fk-e536a9dd5f09 |  | 9430 | done | done -> re-verified present (re-filed, supersedes 9430) | filed:11308 |  |
| entry-cand-20261010-3 | fk-9c36e1e93a30 | tkt_0RWCTNTDD53A2NJ735C8EB501K | 9587 | done | done -> re-verified gone (fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47) | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20260726-13 | fk-eaa27e3e892f |  | 9432 | blocked | live | filed:9432 |  |
| entry-cand-20260705-4 | fk-7fb018091f5a | tkt_0RWCTNTZB5BJ3A0K7BEGWKXJB4 | 9588 | blocked | live | filed:9588 |  |
| entry-cand-20261013-2 | fk-dcb1ccb996cf | tkt_0RWNEF3A2DDCR4SRK1MPTJGA16 | 9855 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20261023-2 | fk-4c97f2d190b8 | tkt_0RWNEF3PYXEMGF42PEXTKV33W2 | 9856 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20261021-5 | fk-bd1a1a099642 | tkt_0RWNEF458E1SXAV3MF7GFF7MTQ | 9441 | done | done -> re-verified gone (fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47) | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261021-5 | fk-bd1a1a099642 | tkt_0RWWQC64CMQGZA5AAEYHH9QJ7R | 9414 | done | done (task 9441 decides the entry) | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261102-1 | fk-b86df78cf29f |  | 9993 | done | done -> re-verified gone (fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47) | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |

- entry-cand-20261010-3: open -> fixed, fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47
- entry-cand-20261021-5: open -> fixed, fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47
- entry-cand-20261102-1: open -> fixed, fixed at 959ed158f83c7ff5624955b353e3ee16d34f0f47

## Recorded, Not Filed

- 2 verified cluster(s) were promoted into the codebook and marked withheld, not filed: each has fewer than 2 sightings and no in-tree remediation from the verifier. Each files automatically once a later census counts 2 sightings of it.
  - Task spec references a file path that no longer exists on main after a refactor folded it elsewhere, leaving the task blocked with an empty branch (sightings: 1)
  - Warm-lane .task/metadata.json assumed present but absent while plan.json exists at the same path (sightings: 1)

## Sighting Fit

- 1 withheld entr(ies) could reach 2 sightings only through attached sightings no rule placed. Each such sighting's quoted evidence was judged against the mechanism its entry's title names; only a confirmed one counts.
  - "git grep invoked with context flag after pathspec and a pathspec placed before `--`, failing with exit 128" (entry-cand-20261017-4): confirmed e011020f-147a-4fef-8454-1deaa9720d0b/subagents/agent-ab615e0b5b99a0839, d38922ae-d0a3-437c-aeff-dcffda15fc59/subagents/agent-a3efd82b981b0f972, 8c93a817-29cc-490b-b131-0e38ddca0e43, 146eafa1-728a-4192-8663-62c1acf07a97; refuted none; unchecked none

## Cost

invoke calls: sonnet miner=40, sonnet verify=17, fable synthesis=1, haiku headroom-probe=3, sonnet sighting-fit=1
