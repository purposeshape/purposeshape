# confusion census 2026-12-18

Project: reify

## Method

```yaml
run_id: census-reify-20261218
as_of_sha: b3291de6d3e335504c4ae0dbcf3565e3d8182746
since: 9a2e222eb18c2e294bd585bf1b283b495e831cef
evidence:
  window:
  - '2026-11-18T00:00:00+00:00'
  - '2026-12-18T00:00:00+00:00'
  sessions_enumerated: 7769
  skipped_coded: 644
  skipped_zero_signal: 3337
  mined: 100
  ledger_rows: 669
verification:
  confirmed: 1
  weakened: 0
  refuted: 26
  unverified: 0
cost:
  miner_calls: 100
  verify_calls: 30
  synthesis_calls: 1
  probe_calls: 6
  embedding_calls: 1
  wall_clock_secs: 1726.55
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
  adjudicated: 11
  ledger_created_this_run: false
  ledger_state: ok
  ledger_pruned: 25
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
    due: 3
    offered: 3
    gone: 3
    present: 0
    inconclusive: 0
    deferred: 0
  slug_rejections:
    count: 0
    values: []
    values_omitted: 0
```

## Saturation

- batches: 5
- stop reason: saturated
- operator batch cap: 50 batch(es) (not reached -- mining stopped by: saturated)
  - batch 0: dup_rate=0.80 (total=20, succeeded=20, failed=0, saturated=False)
  - batch 1: dup_rate=0.80 (total=20, succeeded=20, failed=0, saturated=False)
  - batch 2: dup_rate=0.70 (total=20, succeeded=20, failed=0, saturated=False)
  - batch 3: dup_rate=0.95 (total=20, succeeded=20, failed=0, saturated=True)
  - batch 4: dup_rate=1.00 (total=20, succeeded=20, failed=0, saturated=True)

## Screened

- per rule: title 0, session 0, key 0, cross_instrument 0
- inputs consumed: review-reify-20261015, review-all-reify-20261010
- inputs note: /hotspot-survey: no record matching plans/bug-hotspot-survey-<YYYY-MM-DD>[-<n>]-full-findings.json

## Adjudication

- model text-embedding-3-small; attach at cosine >= 0.9, cluster at >= 0.85; at most 10 queue cluster(s) per run
- embeddings: 1 request(s), 38 embedded, 914 cached, 14 pruned
- queue depth: 806 pending candidate(s) in 805 cluster(s)
- processed this run: 10 cluster(s), 11 candidate(s)
- rejected: "Shared lexer test depends on a multibyte-aware awk, so the system awk under LC_ALL=C.UTF-8 fails the assertion" (cand-20261213-3) for 2 candidate(s) across 2 session(s)
- rejected: "Verify step redirects output to a /tmp log path that does not exist, retried across attempts without diagnosis" (cand-20261217-1) for 1 candidate(s) across 1 session(s)
- rejected: "Task note scopes already-landed fixes as pending work (stale premise about races already fixed upstream)" (cand-20261216-4) for 1 candidate(s) across 1 session(s)
- rejected: "Task spec assumes a shared failure-record substrate that the confirm gate does not read for non-nextest steps, risking a silent false 'cleared' result" (cand-20261216-3) for 1 candidate(s) across 1 session(s)
- rejected: "Warm-lane seed-stamp and worktree paths guessed under warm-lanes/worktrees/ with varying _iact prefixes, repeatedly not found" (cand-20261216-2) for 1 candidate(s) across 1 session(s)
- rejected: "Escalation claim_warm_worktree MCP call hangs silently for 300s and aborts, with no progress and no recovery path" (cand-20261216-1) for 1 candidate(s) across 1 session(s)
- rejected: "Nonexistent pathspec reads as a clean no-match in the polarity lint, so a missing test scope passes silently" (cand-20261215-3) for 1 candidate(s) across 1 session(s)
- rejected: "Shared MCP session module hard-imports httpx at module scope, so ad-hoc scripts importing it fail under a plain python3" (cand-20261215-2) for 1 candidate(s) across 1 session(s)
- rejected: "Bash command killed mid-run by session shutdown leaves a possibly half-applied file edit with no verification step" (cand-20261215-1) for 1 candidate(s) across 1 session(s)
- rejected: "Task spec describes a code exit already replaced by a landed change, so its premise is stale" (cand-20261214-2) for 1 candidate(s) across 1 session(s)

## Verification

- handed all 17 novel cluster(s) to the verifier; operator verify cap: 150 (not reached).

## Origin x Manifestation Matrix

| origin \ manifested | unknown |
| --- | --- |
| unknown | 1 |

## Synthesis

- applied: 0 phase refinement(s) to 0 cluster(s) and 0 new entr(ies); 0 correction(s) applied, 0 skipped
- standing, no new evidence: 104
- invariant violations this run: none
- unkeyed entries re-observed: 18

### New

- fk-a8ced7b72cdb "Read of a large contract doc with an oversized limit exceeds the token cap, forcing a re-read with a smaller range": One session's Read of a 560-line range of docs/evaluation-core-contract.md was rejected at 32371 tokens against the 25000 cap and had to be retried with a smaller range. The verdict measured the file at 1202 lines and 363,749 bytes. That is under the ~1,500-line soft ceiling of heuristic 14 (no file too large), so the raw-line alarm does not fire; the load on the reader comes from bytes per line. The verdict attributes the long lines partly to inline ruling and amendment prose, which is the Comments stance's concern about prose and its right home. The file's header (lines 1-40) gives status, provenance and a Part A-E outline, but no size and no section-to-line map, although the file has 57 headings. The finding is also tagged heuristic 11 (SPOT, single point of truth), but the brief's evidence does not name a fact or definition held in more than one place. Severity is low: the cost is one rejected call and one retry, and the file is navigable by grep and by its headings.

### Re-observed

- fk-9c36e1e93a30 "Skill location guessed under user-level ~/.claude/skills when the skill is project-scoped or elsewhere" (gained 248da316-095b-449f-af2e-9bd5c757d9b7): no change stated
- fk-5400eb2cc331 "Task spec prose names a not-yet-landed dependency or field as existing substrate" (gained e9e1afb7-54ef-4d37-aace-23738a70554b/subagents/agent-a2683a971e19770e2, 6f87ce89-90a3-46a9-9c06-72651bd1da2f/subagents/agent-af6df86193163722d, 26d3e7b4-ba4c-4e51-9617-7596ea77fcb8): no change stated

### Notes

- unverified: fk-9c36e1e93a30 stands as fixed but gained a session this run. Either the session predates the fix, or the wrong-location guess still happens with the pointer in place. (evidence: The brief gives standing status fixed and one gained session, with no session date or content. The project instructions supplied alongside this brief now say that the merge-queue skill is the user-level command ~/.claude/commands/merge-queue.md and is not under ~/.claude/skills/ or the repo's .claude/skills/. That differs from the entry's cause text, which says the instructions give no on-disk location.)
- unverified: fk-5400eb2cc331 stands as fixed but gained three sessions this run, two of them subagent sessions. The fix may not cover every path by which task spec prose reaches an agent. (evidence: The brief gives standing status fixed and three gained sessions, with no session dates, no content and no verdict. Whether the sessions postdate the fix is not known.)
- unverified: For fk-a8ced7b72cdb, heuristic 14's raw-line thresholds understate the reading cost of a file with very long lines. A reader who sizes a Read range by line count gets no warning. (evidence: The verdict reports 363,749 bytes over 1202 lines, about 300 bytes per line, and a 560-line range that came to 32371 tokens. The whole-file figure of roughly 90k tokens is the verdict's estimate, not a measurement.)
- unverified: The origin and manifested phases of fk-a8ced7b72cdb stay unknown. (evidence: The brief names one session and the rejected Read call. It does not say what role or phase that session was in, or when the document's long-line prose was written.)

## Findings

- area map: briefing review/briefing.yaml; areas analysis, assemblies, constraints-and-geometry, factory-infra, gui, kinematics-and-motion, language-pipeline, reify-audit, repo, tooling; overlay .claude/skills/review-all/project.md; rules `crates/reify-eval/src/{compute_persist,shell_extract_compute,morph_stage_*,engine_compute,modal_ops,dynamics_ops}.rs` → `analysis`, `crates/reify-eval/src/trajectory_ops.rs` → `kinematics-and-motion`, `crates/reify-eval/src/{geometry_ops*,topology_*,primitive_attribute_seed,selector_vocabulary_v2,sweep_classifier,structural_classifier,appearance,kernel_registry,dispatcher,warm_pool,realization_*,engine_constraints,relate_solve,tolerance_combine}` → `constraints-and-geometry`, `crates/reify-eval/` → `language-pipeline`, `crates/reify-stdlib/src/{trajectory/,joints,mechanism,loop_closure*,orientation,snapshot,flexures/}` → `kinematics-and-motion`, `crates/reify-stdlib/src/{dynamics/,modal/,fea,analysis,loads,supports,tensegrity}` → `analysis`, `crates/reify-stdlib/` → `constraints-and-geometry`, `crates/reify-compiler/src/connect.rs` → `assemblies`, `tree-sitter-reify/` → `language-pipeline`, `crates/{reify-constraints,reify-kernel-*,reify-geometry}/` → `constraints-and-geometry`, `crates/{reify-solver-elastic,reify-mesh-morph,reify-shell-extract,reify-fdm,reify-eval-fea-tests}/` → `analysis`, `crates/reify-gcode/` → `kinematics-and-motion`, `crates/{reify-cli,reify-lsp,reify-mcp,reify-config,reify-doc,reify-doc-build}/` → `tooling`, `crates/reify-audit/` → `reify-audit`, `dark-factory-orchestrator.yaml` → `factory-infra`, `gui/**` → `gui`
- 2 re-observed finding(s) are unverified: the census does not re-verify a catalogued finding, so a sighting this run only appends to its last_seen.

| id | key | area | sub_area | anchor | tags | severity | evidence_source | statement | proposal | verdict | disposition | first_seen | last_seen | supersedes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20261216-8 | fk-a8ced7b72cdb | repo |  | docs/evaluation-core-contract.md | h14, comments, h11, kind:confusion | low | agent-transcripts, present-tree | The agent requested a 560-line range of docs/evaluation-core-contract.md in one Read call. The range came to 32371 tokens against the 25000 cap, so the call was rejected and had to be retried with limit <= 380 or by searching. Nothing in the file signals its size up front. A bounded-context reader pays for the failed call and the re-read. Verifier: docs/evaluation-core-contract.md is 1202 lines and 363,749 bytes, which is roughly 90k tokens. A 560-line range from offset 42 would plausibly come to about 32k tokens, and the logged call was rejected for that reason. The file's header (lines 1-40) gives status, provenance and a Part A-E outline but says nothing about size or how to read it in ranges. It has 57 headings, but the header gives no section-to-line map. The long lines, many of which carry inline ruling and amendment prose, make a line-count limit a poor guide to token cost. The file is under the 1,500-line soft ceiling, so the cost comes from bytes per line, not line count (heuristic 14 measures raw lines, which understates it here). | Add a short reading guide after the Part A-E outline that gives the file's size (about 360 KB, so read it in ranges of 300 lines or fewer) and a section-to-line-range index. | confirmed | filed:7898 | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-5 | fk-9c36e1e93a30 | repo |  | CLAUDE.md | h11, kind:confusion | low | agent-transcripts | The project guidance says to always pass statuses and fields when calling get_tasks. The agent applied the statuses argument to search_tasks, whose schema declares only project_root, query, limit, score_threshold, similar_to and the caller ids. The guidance does not say the filter is specific to get_tasks. The call was rejected before it ran, so the cost was a wasted round trip. The risk is that an agent drops the status filter and receives a flood of results, or assumes the filter is applied when it is not. Verifier: The CLAUDE.md 'Memory & tasks' section says 'Never call `get_tasks` without `statuses` and `fields`'. It names get_tasks only and says nothing about search_tasks, so the guidance is already specific to get_tasks. It lists search_tasks separately as a tool that takes `project_root`. The search_tasks schema, and the rejection of the unknown `statuses` argument, belong to the fused-memory MCP server, which this tree does not contain. The error was the agent's own over-generalization, and the tool's unknown_argument check caught it before it ran. Nothing in the tree teaches the wrong convention or fails to guard against it. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261123-1 | fk-9ef5d533d60f | repo |  | slug:nonexistent-mcp-background-wait-tool | comments, kind:confusion | low | agent-transcripts | The agent assumed a background-wait MCP tool existed in its toolset and used it for a background task id, and only after the failure fell back to a sleep-and-cat poll. The tool was not available, so the agent lacked a known way to wait for a background task. Verifier: The tree has no tool named mcp__jazz_crowd__t3_background_wait. A search of /home/leo/src/reify for 'jazz_crowd' and 't3_background_wait' matches only docs/legibility/confusion-codebook.yaml, which records past sightings. Those entries refer to a different server name, mcp__t3-code__t3_background_wait. The tool belongs to the harness and MCP configuration outside this tree, so a missing-tool error is not an observable fact about the code. No file in the tree produces, teaches or fails to guard against it. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-5 | fk-20fd821405bf | repo |  | slug:send-to-user-4000-char-cap | h10, kind:confusion | low | agent-transcripts | The agent composed a long multi-question report and sent it through mcp__t3-code__send_to_user. The tool's schema caps the message field at 4000 characters, and nothing in the brief or the prompt states that limit. The call was rejected with a parameter-validation error, so the message did not reach the user. The agent then has to split or condense the text and resend, and an unnoticed failure could leave a parent waiting on a hand-off that was never delivered. Verifier: The cluster describes behaviour of the mcp__t3-code__send_to_user tool, whose schema caps the message at 4000 characters, and of an agent's use of it. That tool is harness tooling outside /home/leo/src/reify. I read no file in the tree. No part of the claim is an observable fact about the tree's current state, so it cannot be confirmed from the tree and is treated as false. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261215-4 | fk-2a5a695c412e | repo |  | slug:fetch-then-extract-html-as-pdf | kind:confusion | low | agent-transcripts | The agent curls a URL, takes the result to be a PDF, and runs a text-extraction step in the same chained command, then counts words in the output. The server returned an HTML document, so the file is not a PDF. The extractor prints syntax errors and writes no output, and the later wc fails with 'No such file or directory'. The same failure appears twice, for bacon-rajan.txt and br.txt, so the first failure did not change the approach. Nothing in the chain checks the content type, so a bad download looks like a conversion problem. Verifier: The cluster describes an agent's ad hoc shell chain: curl, then pdftotext, then wc. Grep found no reference to pdftotext or bacon-rajan anywhere in /home/leo/src/reify. No script, doc or skill in the tree produces, teaches or fails to guard this fetch-then-extract flow. The failure comes from the agent's own commands and the remote server, which are outside the tree, so there is nothing in the tree to observe or fix. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261118-5 | fk-eefaca92ebd4 | repo |  | CLAUDE.md | kind:confusion | low | agent-transcripts | A project-instruction line cites a plan file outside the repo as the canonical sccache/cross-worktree design. The file is absent from ~/.claude/plans, and nothing in the repo records where the design went. An agent that follows the pointer spends reads and ls calls on a dead target, and cannot quote the design it was told to rely on. Verifier: The current tree no longer has this confusion. A Grep of /home/leo/src/reify/CLAUDE.md for 'nygaard' and '.claude/plans' returned no matches. The same search over every *.md file in the repo also returned nothing. No ~/.claude/plans/*nygaard* file exists either. The sccache row in the CLAUDE.md Pointers table now points at docs/notes/sccache-key-path-sensitivity.md, a tracked file in the repo, and the canonical-build-path section points at dark-factory's plans/canonical-build-path-shared-cache-prd.md. The dead pointer cited at CLAUDE.md:103 is gone. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-6 | fk-6c915315ff6b | repo |  | slug:plan-step-tool-name-mismatch | h1, kind:confusion | low | agent-transcripts | The agent assumed a plan-step completion tool named mark_step_done was available, but the harness does not expose it, so the call failed with 'No such tool available'. The step-completion mechanism is not discoverable from the agent's briefing. Verifier: The tree has no tool, doc, prompt or code that defines or teaches a bare `mark_step_done`. The only hits are two entries in docs/legibility/confusion-codebook.yaml. One of them (cand-20260801-23) shows the tool exists as `mcp__plan-tools__mark_step_done`, which is supplied by the dark-factory harness, not by this tree. The 'No such tool available' failure and the toolset the agent was shown both come from tooling this tree does not contain. No existing file here produces or teaches the confusion. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261202-1 | fk-f921669ffbdb | repo |  | slug:reify-task-targets-dark-factory-paths | h11, kind:confusion | low | agent-transcripts | A task was filed in the Reify project even though its work lies in dark-factory paths. Reify task agents work in Reify worktrees and cannot reach those paths, and the DarkFactoryPathScopeViolation guard refuses such paths in task descriptions. The mismatch was only found at unblock time, and the remedy is to cancel the Reify task, resolve its escalations and refile it elsewhere. Each such misfiled task costs the next change a blocked task and a manual unblock investigation. Verifier: The claim is about behaviour of tooling outside this tree: the DarkFactoryPathScopeViolation guard, task-project routing, and the cancel-and-refile procedure. The tree has no guard code and no task-filing routing. A grep for DarkFactoryPathScopeViolation finds only two documents. One is docs/architecture-audit/f-infra-filing-log.md, which records a single submission rejected by the guard and re-filed with the paths abstracted. That is a different case from a misfiled task found at unblock time. The other is docs/legibility/confusion-codebook.yaml, which holds earlier codebook entries. Nothing in the tree shows a misfiled Reify task that targets dark-factory paths, or a file that teaches or causes that mistake. The cluster's remedy sequence comes from a session transcript and cannot be checked against the tree. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261208-6 | fk-f3d39e4f4b7c | repo |  | slug:prover-absolute-fixture-path-binding | h11, kind:confusion | low | agent-transcripts | The prover's binding records the fixture as a verbatim absolute path under the main checkout (/home/leo/src/reify/tests/prd-gate/fixtures/...). The command runs a binary from a separate warm-lane worktree, and the fixture file is absent at the bound path. The adversary then gets 'No such file or directory' and cannot tell a missing fixture from a wrong path binding or an unlanded fixture. The control case F-12 ends up marked UNPROVABLE. Verifier: The tree does not contain the observable fact. tests/prd-gate/fixtures/xmls_cells/ does not exist, and the only mention of xmls_cells in the tree is in docs/legibility/confusion-codebook.yaml. That mention is a session quote saying the fixture is not present. The tree has no prover or adversary binding file. How the prover records the path and which worktree the adversary runs from are dark-factory orchestrator behaviour, so I can't confirm them from this tree. The absent fixture file is consistent with a fixture that hasn't landed. I can't tell whether that is the cause. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-6 | fk-8ac08e3e6adb | repo |  | slug:spawn-script-empty-prefix-path | h11, kind:confusion | low | agent-transcripts | The spawn script was invoked through a relative or unset-root path, so it resolved to /skills/spawn/spawn-claude.sh and failed with exit 127. The session recorded the fix as an absolute path into the dark-factory main checkout, not a worktree. Nothing in the invocation context states that root, so the next agent can hit the same failure. Verifier: The confusion concerns /skills/spawn/spawn-claude.sh, a dark-factory skill script under /home/leo/src/dark-factory. A Grep of /home/leo/src/reify for 'spawn-claude.sh' returned no matches, so no file in this tree invokes, documents or teaches that path. The failure comes from how the session built the path in tooling outside this tree. It is not an observable fact about reify. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-7 | fk-f5f8ddb245ba | repo |  | slug:task-record-ruling-completeness | h11, kind:confusion | low | agent-transcripts | A ruling that frames the problem as 'the bug is the wasted work, not the counting' was found only in the lead's spawn brief. It was absent from task #12070, escalation esc-12070-3 and the contract. An agent working from the task record alone cannot see the ruling and may plan against a different framing. Verifier: The claim is about where a ruling is recorded: task #12070, escalation esc-12070-3 and a lead's spawn brief. Those live in the task store, the escalation records and the orchestrator, not in /home/leo/src/reify. A search of the tree for 'wasted work, not the counting' found no match. The claim is not an observable fact about the tree's files. Its cause lies in the task, escalation and spawn tooling, which the tree does not contain. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-7 | fk-c874c0bb6ab8 | repo |  | slug:prd-names-absent-symbol-as-present | h11, kind:confusion | low | agent-transcripts | Prose in PRDs, contracts and task specs describes mechanisms, tracking or paths that are not in the code (for example 'tracking that does not exist today', a `.task-meta/10570` path). The agent has to mark its own reconstruction as INFERRED, and the next change builds on that inference instead of on verified fact. Verifier: I could not find the cited evidence in the current tree. A search of docs/ for "tracking that does not exist" and for `task-meta/10570` returns nothing outside the codebook's own entries. The only `.task-meta` hits are warm-lane paths outside the repo and codebook notes, not PRD or contract prose. The phrase "does not exist today" does appear in several PRDs and capability manifests, but there it marks a deliberate absence, backed by a measured count or a grep. That is not a claim that a symbol or path is present. The claim comes from one session's task spec or agent output, which this tree does not contain. I found no observable PRD or contract text that names a non-existent symbol as present. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-8 | fk-3164e70fda62 | repo |  | slug:cross-session-contract-reconciliation | h11, kind:confusion | low | agent-transcripts | A task's contract (#11941) must stay consistent with verdicts reached in other sessions' threads (esc-11514-3, #11515). The rulings arrive as messages in separate threads and as notes in task details, so the owner has to merge them by hand and wait for a final verdict before a RECONCILED line can be written. A stale or half-merged contract is easy to produce. Verifier: I did not read the tree for this. The cluster describes how task #11941's contract is reconciled with rulings in other sessions' threads (esc-11514-3, #11515) and in task details. That state lives in fused-memory task records and escalation threads, which are outside /home/leo/src/reify. It is a claim about multi-session coordination tooling, not an observable fact about files in the tree. No specific existing file or directory in the tree produces or fails to guard against it. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261123-2 | fk-daf4c3fcf112 | repo |  | scripts/warm-lane-gc.sh | h10, kind:confusion | low | agent-transcripts | dark-factory's warm-lane GC reclaim pass overlapped a live cargo test run in the same lane and removed the test binaries cargo had just reported as running. The failure looks like 218 independent test failures with missing-file errors, not a lane-lifecycle race. A reader or agent is likely to chase a source or build defect, or to retry the suite, instead of identifying the reclaim overlap. Verifier: I could not confirm this as an observable fact about the current tree. scripts/warm-lane-gc.sh already has a per-entry live-reference gate (task 5572, both passes). It runs immediately before each entry's reset or remove, so a lane with a live cargo build or test process is meant to be preserved. Its header names `_run_warm_lane_gc_reclaim` as a caller that now inherits this guard. CLAUDE.md says GC has cut over to dark-factory's own copy of the script, through `git.warm_lane_df_preferred_scripts` in `dark-factory-orchestrator.yaml`. The reclaim pass that deleted the binaries therefore ran outside this tree. The incident itself (218 'No such file or directory' failures) is a dark-factory runtime event that I cannot read from here. The guard text and the cutover note in CLAUDE.md already describe this hazard, so no file here teaches or leaves it unguarded. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261126-2 | fk-5cc0c720e786 | repo |  | docs/reify-stdlib-reference.md | h11, kind:confusion | low | agent-transcripts | The stdlib reference describes a 4-arg `..ar_pattern` form that was never implemented, and the task record only notes this in passing (with #5351 absorbed). An agent that trusts the reference may write or plan against an API that does not exist. Nothing marks the documented form as unimplemented, so each reader has to find out by trial and error. Verifier: The confusion no longer holds in the current tree. The stdlib reference (docs/reify-stdlib-reference.md:831,833) documents `linear_pattern(geometry, direction, count, spacing)` with 4 args and `linear_pattern_2d` with 7 args. The code now implements both forms. crates/reify-compiler/src/geometry.rs requires exactly 4 args for `linear_pattern`, citing direction-typing ι-c. crates/reify-compiler/src/builtin_signatures.rs accepts arities Exactly([4]) for `linear_pattern` and Exactly([7]) for `linear_pattern_2d`. The 'does not exist' wording comes from the direction-typing PRD (docs/prds/v0_6/direction-typing.md:92) and the study note. Those were written before ι-c landed, and the capability manifest records the form as delivered by that leaf. The circular_pattern 4-arg value form also exists, per the study note. The cluster refers to a '..ar_pattern' form, so it may mean circular_pattern; I found no sign that either form is undocumented or missing in code. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-9 | fk-0ae2a7d5ac65 | repo |  | slug:t3-code-send-to-user-length-limit | comments, kind:confusion | low | agent-transcripts | The mcp__t3-code__send_to_user tool caps the message field at 4000 characters, but nothing in the session shows the agent being told this beforehand. A long multi-part question write-up (Question 4 of 5, with recap and explanation) was composed in one call and rejected. The agent has to discover the limit by failure and then split or shorten the message. Verifier: The 4000-character limit belongs to the mcp__t3-code__send_to_user tool, which comes from the t3-code harness. A search of /home/leo/src/reify finds no reference to send_to_user. No file in this tree defines the tool, documents its limit, or guides agents on it. The claim is about tooling outside the tree, not an observable fact about the tree. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261201-2 | fk-f0a37b9bd1f1 | repo |  | slug:df-auto-dismiss-merge-restart-ordering | kind:confusion | low | agent-transcripts | When the steward's escalation is auto-dismissed on the 'WIP present, resume' path, the merge restarts immediately while the steward may still be about to commit its fix. The merge then tests the old branch tip and records a repeat failure that the pending fix would have avoided. This inflates failure counts and may trigger further escalation. Verifier: A search of /home/leo/src/reify for the 'WIP present, resume' path found nothing. The claim describes dark-factory orchestrator behaviour: the order in which an auto-dismissed steward escalation and the merge restart happen. That code is not in this tree. CLAUDE.md only points to dark-factory as an external seam. No file here produces, teaches or fails to guard against the confusion, so it is not an observable fact about this tree. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261213-3 | fk-cacb9dda14be | repo |  | tests/infra/test_kinematics_typed_dispatch_ratchet.py::require_multibyte_awk | h10, kind:confusion | low | agent-transcripts | A test expects awk to report a character length for a multibyte string, but the default system awk under LC_ALL=C.UTF-8 returns a byte count (2 instead of 1). The shared lexer's dependency on a multibyte-aware awk such as gawk is not enforced or documented where the test runs, so the failure is easy to misdiagnose as a code bug. Verifier: The claim says the awk dependency is 'not enforced or documented where the test runs'. The tree contradicts that. scripts/lib_rust_production_view.sh has a 'LOCALE CONTRACT' header, lines 86-95. It requires a multibyte-aware awk (gawk) in a UTF-8 locale and says mawk is always byte-mode. tests/infra/test_kinematics_typed_dispatch_ratchet.py::require_multibyte_awk enforces it with a probe, `BEGIN { print length("é") }`. On failure it raises a ScanError. The error names the awk binary, the locale, the observed output, and the need for a multibyte-aware awk such as gawk. It also points to the LOCALE CONTRACT in the lexer library. The quoted evidence is that error message, so the precondition guard worked as designed and the failure is not easy to misdiagnose as a code bug. What remains is a host-environment issue: /usr/bin/awk is mawk here, which this tree cannot change. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261217-1 | fk-79e289831c34 | repo |  | slug:tmp-log-redirect-missing | kind:confusion | low | agent-transcripts | The agent repeatedly runs verification commands whose bash redirection targets a /tmp log file that is absent (s7, then s8 repeatedly). It keeps re-issuing the same command rather than creating the target path or diagnosing the redirect failure, so each attempt fails the same way. Verifier: The only match for the log path pattern in /home/leo/src/reify is docs/legibility/confusion-codebook.yaml, which is the codebook itself. No script, verify step or doc in the tree creates or redirects to /tmp/<id>-s8-rcs.log. The missing /tmp file comes from an agent-issued bash redirect in a session sandbox, or from the dark-factory harness. That is tooling outside this tree, not an observable fact about the tree. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-4 | fk-3c3c64ca3677 | repo |  | slug:task-note-stale-scope | h11, kind:confusion | low | agent-transcripts | A task note was written asserting that steps 1-6 would fix both races, but an upstream change (#11573) had already fixed process_gone, so the stated scope was stale and only caught by a later premise correction. Verifier: The cluster describes a note written into a task record. The task record is in fused-memory, outside /home/leo/src/reify. A task note that gave a stale scope, and the premise correction that followed, are session and task-store events. They aren't observable facts about any file in this tree. I did not read the tree, so I found no file that teaches or fails to guard against this confusion. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-3 | fk-9cde70abbd26 | repo |  | scripts/reify_verify/confirm.py | h11, kind:confusion | low | agent-transcripts | The task wording says the GUI vitest step writes to 'the same record the other steps use', but confirm.py only reruns nextest ids from per-profile lists. A vitest id written there would match nothing and be reported as cleared, so the spec's premise does not hold for this step. Verifier: Refuted for the current tree. scripts/reify_verify/confirm.py now re-checks a separate gui vitest record. Its docstring (line 25) and lines 399-480 cover this: the record comes from REIFY_VERIFY_CONFIRM_RECORD_GUI, is written by scripts/vitest-confirm-record.py, and is read through vitestrecord.read, with its own refusal cases (no record, tree drift, no test named). Vitest ids are therefore not written into the nextest per-profile lists, and a missing or unusable vitest record is refused with a named reason instead of being reported as cleared. The quoted wording came from an earlier task spec, and the tree no longer has that gap. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-2 | fk-56b19c83d4bf | repo |  | slug:warm-lane-path-guessing | h11, kind:confusion | low | agent-transcripts | The agent has no documented location for the warm-lane worktree and seed-stamp files. It repeatedly probes guessed paths (with and without the _iact prefix and with varying slugs) and gets no such file or directory each time, which wastes context and gives no signal about where the lane actually lives. Verifier: The only evidence is one failed `ls` on a guessed glob, `/home/leo/src/warm-lanes/worktrees/_iact-11251*`. That glob matched nothing, but the parent directory `/home/leo/src/warm-lanes/worktrees` exists. The tree also documents the location: the same path appears in `dark-factory-orchestrator.yaml`, `scripts/warm-lane-gc.sh`, `scripts/setup-dev.sh` and `docs/notes/warm-lane-audit-runbook.md`'s neighbouring notes. A missing `_iact-11251*` entry is most likely an interactive session whose lane was never created or has been reaped. That is a fact about harness runtime state, which this tree does not contain, and the tree does not teach a wrong path. There is a single sighting, and no file here produces the guessing. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261216-1 | fk-67fd826810b0 | repo |  | slug:escalation-claim-warm-worktree-timeout | h10, kind:confusion | low | agent-transcripts | The escalation MCP server's claim_warm_worktree tool sends no response or progress, so the call aborts at the 300s idle timeout. The error message only suggests a global or per-server timeout override and gives no way to retry or diagnose the claim, so the warm lane stays unclaimed and the agent is blocked. Verifier: The only match for claim_warm_worktree in /home/leo/src/reify is docs/legibility/confusion-codebook.yaml, which is a record of confusion clusters. The tool itself is served by the dark-factory escalation MCP server, which this tree doesn't contain. The 300s idle abort comes from the MCP client or server tooling, so it is not an observable fact about this tree. No file here produces, teaches or fails to guard against it. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261215-3 | fk-2f8bc21b80c2 | repo |  | slug:polarity-lint-git-grep-pathspec | h10, kind:confusion | low | agent-transcripts | git grep exits 1 for a pathspec that matches nothing, the same code as a genuine no-match, so the polarity lint reports no stale scope for a path that never existed. Verifier: I found no polarity lint in /home/leo/src/reify. A case-insensitive search for 'polarity' across scripts/ and tests/infra/ finds only unrelated uses: the PDIAG-DRIFT corpus in tests/infra/test_verify_scope.sh, W1 in scripts/prd-decompose-verify.py, and a few test and seed scripts. None of them runs `git grep` over a test-scope pathspec to report stale scopes. The only place the cluster's wording appears is the confusion-codebook.yaml entry for this candidate. The sighting's own evidence quote describes tooling outside this tree, and it is not an observable fact about the tree. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261215-2 | fk-51e613e9c6df | repo |  | slug:external-dark-factory-mcp-session-httpx-import | h13, kind:confusion | low | agent-transcripts | shared/mcp_session.py imports httpx at module load (line 28). Any script that imports shared.mcp_session with an interpreter lacking httpx fails before it reaches its own logic, and the failure does not name the missing dependency's role in the project. Verifier: The cited module, shared/src/shared/mcp_session.py, lives in the dark-factory repo at /home/leo/src/dark-factory. A glob for mcp_session.py under /home/leo/src/reify returned nothing. The traceback shows an interpreter without httpx importing that external module. That is a tooling and environment fact outside this tree, not something the reify tree produces, teaches or fails to guard against. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261215-1 | fk-c3b027481f15 | repo |  | slug:harness-shutdown-killed-bash-edit-unverified | comments, kind:confusion | low | agent-transcripts | A Bash python3 heredoc that rewrites gui/vitest.config.ts was killed with exit 137 during Claude Code shutdown. The harness notice says the command 'may be half done'. The agent then checked host load and node_modules but did not check whether the config edit completed, so the next change could build on a partially written file. Verifier: The cluster describes Claude Code harness behavior: a Bash call killed at shutdown with exit 137, and the agent not re-checking afterward. That is session and tooling behavior outside the tree, not an observable fact about the current state of gui/vitest.config.ts or any other file in it. I did not read gui/vitest.config.ts, so I did not check whether it is intact. No tree file produces, teaches or fails to guard against this confusion. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| cand-20261214-2 | fk-568b2183cb54 | repo |  | slug:stale-task-spec-premise | h11, kind:confusion | low | agent-transcripts | The task spec lists three exits, including one that a previously landed change (#7456) had already replaced with a runtime constructor node. The agent had to find and correct the stale premise mid-task, which risks building against a superseded design. Verifier: The confusion lives in a task spec held in the task store, not in the tree. The tree does confirm that #7456 landed its runtime constructor: `crates/reify-ir/src/expr.rs` has a runtime variant-constructor node, and tests and stdlib comments cite it. I found no file in the tree that teaches or retains the stale 'non-constant-payload placeholder' premise, so no tree file produces or fails to guard against the confusion. |  | refuted | refuted | census-reify-20261218 | census-reify-20261218 |  |
| entry-cand-20261010-3 | fk-9c36e1e93a30 | repo |  | CLAUDE.md | h11, h13, kind:confusion | low | agent-transcripts | The agent assumed the merge-queue skill lives at /home/leo/.claude/skills/merge-queue/. The project instructions only name `/merge-queue` as a command and give no on-disk location for the skill. The guess failed with exit 2, so the agent had no discoverable pointer to where project skills are kept (for example the repo's .claude/skills/). |  | unverified | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 | census-reify-20261030 | census-reify-20261030, census-reify-20261218 |  |
| entry-cand-20261205-1 | fk-5400eb2cc331 | repo |  | docs/prds/v0_6/spec-conformance-suite.md | h11, h10, kind:confusion | low | agent-transcripts | Task specs reference substrate that does not exist yet (a parity harness pending in #5521, a field absent from the type). The agent must detect and work around each reference, and an agent without that check could cite or build on nonexistent code. |  | unverified | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef | census-reify-20261206 | census-reify-20261206, census-reify-20261213, census-reify-20261218 |  |

## Filed Tasks

| finding_key | title | step | resolution | task_id | ticket | disposition | project_root | note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| fk-a8ced7b72cdb | Read of a large contract doc with an oversized limit exceeds the token cap, forcing a re-read with a smaller range | semantic | existing | 7898 |  | filed:7898 |  |  |
| fk-d05d3f25a300 | Warm-lane .task/metadata.json assumed present but absent while plan.json exists at the same path | curator | combined | 9430 | tkt_0RY8Y78KXN6Y5H5B01XBTXE5VB | filed:9430 |  |  |
|  | pkill -f pattern textually matches its own invoking command line, self-killing the shell (exit 144) | curator | combined | 7922 | tkt_0RY8Y78WKPHAMF3C0HZ1EDDJEF | filed:7922 |  |  |

## Structural

_no structural findings this run._

## Dispositions

- Re-verify at as_of_sha (D8): 3 due, 3 offered, 3 gone, 0 present, 0 inconclusive, 0 deferred by the verify cap.

| entry_id | finding_key | ticket | task_id | task_status | outcome | disposition | project_root |
| --- | --- | --- | --- | --- | --- | --- | --- |
| entry-cand-20260807-1 |  |  | 7894 | cancelled | cancelled (task 5910 decides the entry) | filed:5910 |  |
| entry-cand-20260807-1 |  |  | 5910 | pending | live | filed:5910 | /home/leo/src/dark-factory |
| entry-cand-20260921-14 |  |  | 7895 | cancelled | cancelled (task 5913 decides the entry) | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20260921-14 |  |  | 5913 | done | done -> entry already fixed | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef | /home/leo/src/dark-factory |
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
| entry-cand-20260914-18 |  | tkt_0RW309D3JN4WBQX52BWG3KESDE | 9431 | done | done -> entry already fixed | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20260921-16 |  |  | 7913 | cancelled | cancelled (task 5979 decides the entry) | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 |  |
| entry-cand-20260921-16 |  | tkt_0RWNEF66XM5Y4NPV4MASWWG64S | 5979 | done | done -> entry already fixed | fixed:2eebd70872c1dce4c957f7ffcc5fb544f21fd1f4 | /home/leo/src/dark-factory |
| entry-cand-20260911-20 |  |  | 7914 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260819-19 |  |  | 7915 | cancelled | cancelled -> re-filing tkt_0RY2RYWF1FNHQWVXSWZPGMQ4F9 from run census-reify-20261213 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260908-10 |  |  | 7916 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260908-11 |  |  | 7917 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260903-25 |  |  | 7918 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260828-16 |  |  | 7919 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260915-20 |  |  | 7920 | cancelled | cancelled -> re-filing tkt_0RW309D9HGC305Y7YDSB0YJ465 from run census-reify-20261022 combined into this task by the curator; not re-filed while this task decides the entry | open |  |
| entry-cand-20260807-2 |  |  | 7921 | cancelled | abandoned (eligible to re-file; not sighted this run) | open |  |
| entry-cand-20260910-18 |  |  | 7922 | cancelled | abandoned (eligible to re-file; re-filed this run) | filed:7922 |  |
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
| entry-cand-20261017-4 | fk-8439f1f175a4 | tkt_0RXT5X8XMGPMN8SACNPX794DW1 | 11307 | done | done -> entry already fixed | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20261102-1 | fk-b86df78cf29f |  | 9993 | done | done -> entry already fixed | fixed:959ed158f83c7ff5624955b353e3ee16d34f0f47 |  |
| entry-cand-20261124-4 | fk-0fe73c540ad9 |  | 11156 | pending | live | filed:11156 |  |
| entry-cand-20261205-4 | fk-446efab13fd2 |  | 11733 | cancelled | accepted | accepted:11733 |  |
| entry-cand-20261205-1 | fk-5400eb2cc331 | tkt_0RXT5X8MT788MF1QJW1JTBWRNG | 11306 | done | done -> entry already fixed | fixed:9a2e222eb18c2e294bd585bf1b283b495e831cef |  |
| entry-cand-20261212-2 | fk-2f43ac24db0a | tkt_0RY2RYVD9V1SYQ74CPY7DAF8YW | 9530 | done | done -> re-verified gone (fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746) | fixed:b3291de6d3e335504c4ae0dbcf3565e3d8182746 |  |
| entry-cand-20261212-1 | fk-64e9273a90ed | tkt_0RY2RYVP4TVRB8FX87F8K3XYW3 | 11799 | done | done -> re-verified gone (fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746) | fixed:b3291de6d3e335504c4ae0dbcf3565e3d8182746 |  |
| entry-cand-20261209-4 | fk-e7a412ac9d37 |  | 11732 | done | done -> re-verified gone (fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746) | fixed:b3291de6d3e335504c4ae0dbcf3565e3d8182746 |  |

- entry-cand-20261205-4: open -> accepted, accepted by task 11733
- entry-cand-20261212-2: open -> fixed, fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746
- entry-cand-20261212-1: open -> fixed, fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746
- entry-cand-20261209-4: open -> fixed, fixed at b3291de6d3e335504c4ae0dbcf3565e3d8182746

## Sighting Fit

- 1 withheld entr(ies) could reach 2 sightings only through attached sightings no rule placed. Each such sighting's quoted evidence was judged against the mechanism its entry's title names; only a confirmed one counts.
  - "Warm-lane .task/metadata.json assumed present but absent while plan.json exists at the same path" (entry-cand-20261205-2): confirmed 146d52bf-5349-40b6-9ed7-2280f7f97de3; refuted none; unchecked none

## Cost

invoke calls: sonnet miner=100, sonnet verify=30, fable synthesis=1, haiku headroom-probe=6, sonnet sighting-fit=1
