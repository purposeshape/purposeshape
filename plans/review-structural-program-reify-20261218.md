# Structural findings of review-reify-20261218: rulings and where each finding went

Record of the structural sitting of 2026-12-18 on review run `review-reify-20261218`
(report: `review/reports/review-reify-20261218.md`, judged at main `d5304700ef6`). The review left
67 structural findings: findings that span modules, choose between designs or change a contract,
which are never filed straight as tasks. A team re-checked each against main `bc9ea8d11ab`, the
task store, the old-core hold list and earlier rulings, and put sixteen questions and three
follow-ups to Leo. This file is the record the filed tasks cite.

Every ruling below is the option Leo picked in a dialog, quoted as the dialog showed it. The
option texts are the sitting lead's wording; the pick is Leo's. Where Leo wrote their own words,
that is said.

## Result

| Disposition | Findings |
|---|---|
| Already fixed; nothing filed | 3 |
| Recorded on a task that already owned the work | 23 |
| New task filed, or a parked task rewritten or promoted | 31 (one of them, R322, for its defect half only) |
| Recorded on a parked or held task that stays parked | 4 |
| Accepted (will not fix) | 6 |

The five rows sum to 67. The second half of R322 is left open for the next review.

The review's one high-severity structural finding (R53, `reify-audit --since` scopes nothing) was
already fixed by task 8807 before the review ran; it had been carried over from October without
being re-measured. The same holds for R312 and R571.

## Rulings

| Q | Subject | Leo's pick |
|---|---|---|
| 1 | 25 findings that were fixed or already owned | "Record as listed (Recommended)": "No stopgap for the Debug-mode race: it stays on its held task #8954 until the session-layer re-read." |
| 2 | 8 large moves with little new code | "Batch the moves": "One move-only task per crate: about six tasks, about 35,000 lines moved, and the parked tasks are promoted." The lead had leaned to leaving them open. |
| 3 | 11 small single fixes | "Four bundles by area (Recommended)" |
| 4 | 6 findings to accept | "Accept all six (Recommended)" |
| 5 | The new core's executor: in-progress nodes have no single owner | "One owner type (Recommended)" |
| 6 | Three typed facts cross crates as strings in the new core | "Write in, leave parked (Recommended)" |
| 7 | `SubDecl` is a sum type stored as a 19-field struct | "Sum type now (Recommended)" |
| 8 | OCCT builds seven operations by two hand-copied functions each | "One builder per operation (Recommended)" |
| 9 | Vector and quaternion helpers have many homes and two tolerance rules | "One home (Recommended)" |
| 10 | As-printed FDM material fills in a zone's missing data silently | "Refuse": "A zone with no observed temperature or no usable timing is a coded failure and no material is built for the print." The lead had leaned to a warning. |
| 11 | OpenVDB grids that declare quadratic or staggered sampling | Leo's words: "Refuse such a grid, and either file a task to handle them properly or if there are too many open questions to do that, set a PRD milestone to design handling that properly." |
| 12 | The GUI agent's permission prompts have never fired | "Keep it, owned": "Nothing is removed. The finding is recorded on the held bridge-port task #9076, and whether the agent should ever ask is decided at the session-layer re-read of the GUI programs." The lead had leaned to deleting the chain. |
| 13 | reify-mcp's server, dispatcher and stdio transport have no host | "Delete the three (Recommended)". This narrows what the record of the 2026-08-26 ruling on task 6665 kept. |
| 14 | Diagnostic mnemonics are kept twice | "One home". This reverses decision D7 of `docs/prds/v0_6/spec-conformance-suite.md`. The lead had leaned to keeping D7. |
| 15 | Orphan pin files; scans of a test file's own text | "Retire and delete (Recommended)". The question had described the pin files wrongly as "eight dated test files"; put again with each file named, Leo picked "The seven pins (Recommended)". |
| 16 | Tasks #8749, #8750, #8751 edit held old-core files with no release on record | "Release the three by name (Recommended)" |
| 10, follow-up | An FDM zone with no beads at all | "Borrow, and say so (Recommended)" |
| 2, follow-up | The structured origin for imported-module diagnostics (not a move) | Leo's words: "Add it to the GUI design milestone task". The lead took that to be #10551, the session-layer milestone, which owns the GUI's switch. |
| 12, follow-up | The comment that says the agent's tool list restricts it | "Check and correct now (Recommended)" |

On question 11 the lead chose a design milestone over a task and told Leo why: the same
substitution exists for two more interpolation kinds (radial-basis and kriging), and staggered
sampling raises unanswered questions about vector fields and gradients.

## Where each finding went

Finding ids are the review's display ids; each has a section of that name in the report.

### Fixed before the sitting

R53 (task 8807), R312 (task 8363), R571 (the doc now names the two generators the driver serves).

### Recorded on a task that already owned the work

| Finding | Task |
|---|---|
| R59, R356 | #11876, wire the FDM fidelity ladder |
| R153 | #8689, split `run_all.sh` into three libraries |
| R162 | #8719, split `test_seed_warm_lane.sh` |
| R456 | #9113, convert the verify-scope greps to typed reads |
| R278 | #8749, #8750, #8751, split `geometry_ops.rs` by layer (released by question 16) |
| R126 | #8892, split stdlib `geometry.rs` |
| R494 | #11504, gate the core-check skills' coverage records |
| R300 | #9352, split expression lowering out of `ts_parser.rs` |
| R286 | #8911, partition `reify-expr/src/lib.rs` |
| R150 | #5616, delete reify's copies of the warm-lane GC scripts; dark-factory task 14403 ports the lane-lock fix |
| R94, R395 | #11864, Leo's decision on the old solver programs |
| R580, R329, R178, R230 | #10551, the session-layer milestone (requirements 32 to 35 of its list) |
| R281 | #9003, #9008 (analysis stratum; waits behind #10510 and #10937) |
| R502 | #6015 (waits behind #10937) |
| R589 | #6012, which already carried the finding as a part (waits behind #10937) |
| R488 | #6007, with "remove the name" added (waits behind #10937) |
| R171 | #8955 (held behind #10937) |
| R175 | #8954 (held behind #10937) |

### New tasks

| Task | Findings | What it does | Waits on |
|---|---|---|---|
| #10601 (rewritten and promoted) | R245, R246, R512 | One owner for the executor's in-progress nodes: an exclusivity assertion first, then the owner type, then `advance`'s clean-up | #11515 |
| #12456 | R214 | `SubDecl` becomes a header plus a form (`Instantiation`, `Collection`, `Colon`, `Derived`) | nothing |
| #12457 | R115 | One OCCT builder per operation | #12421 |
| #12458 | R421, R123 | One home for the 3-vector and quaternion helpers, one degeneracy rule, one unit-quaternion check; the threshold is escalated to Leo before the behaviour change lands | #12421, #12430 |
| #9257 (rewritten and promoted) | R339 | Delete reify-mcp's server, dispatcher and stdio transport; the GUI debug server uses the crate's envelope and no-reply rule | nothing |
| #12459 | R244 | The mnemonic table is the only home; doc tokens and the reconciler test go; D7 amended | nothing |
| #12460 | R251 | `Lowering::member` dispatches once; numbering returned as a value | #12431 |
| #12461 | R206 | Move the inline test modules of six reify-stdlib files | #12430 |
| #12462 | R114 | Carve `occt_wrapper.cpp` into translation units | #12457, #12421 |
| #12463 | R311, R306, R319 | Split `jcodemunch_client.rs`; a library entry point for the audit CLI's policy; retire the seven orphan pin files | #12426 |
| #11706 (promoted) | R596 | Move `reify-lsp/src/server.rs`'s inline tests | nothing |
| #8452 (promoted) | R368 | Measure and split `eigensolve.rs` | nothing |
| #11575 (promoted) | R340 | Split `reify-test-support/src/mocks.rs`; takes in #12126 | nothing |
| #12465 | R81, R358, R416, R364 | Analysis and fields bundle: form-finding fails when it does not converge; FDM R0 refuses missing temperature or timing and notes a borrowed zone; OpenVDB quadratic and staggered grids are refused; a stale crate doc | #12420, #12410, #11876 |
| #12466 | R436, R438, R432, R389, R109, R304 | Infra bundle: forced merge profile; one confirm-report path; lane lock and live-process gate in `gc-worktree-targets.sh`; two manifests; own-text scans deleted | #12423, #9194 |
| #12467 | R600, R461, and parts of R322 and R168 | Tooling and GUI bundle: unknown flags rejected; cite-grammar parity test; debug-server slot cleared on failure; the agent's tool list checked by hand and the comment corrected | #12427, #12424 |
| #12464 | part of R416 | Design milestone: how reify handles sampled-field interpolation kinds it cannot do today | nothing; it escalates to Leo when it dispatches |

#10601 and #12460 are pinned, as new-core tasks.

### Recorded on a parked or held task that stays parked

| Finding | Task | Why it stays |
|---|---|---|
| R247 | #11899, read a top-level field definition on the new core | question 6: the fix lands with the feature |
| R517 | #11498, `AutoSite`'s text form | question 6 |
| R518 | #11465, decided values on a structure value | question 6 |
| R168 | #9076, the GUI bridge port (held behind #10937) | question 12 |

These tasks carry the finding as `x_finding_part` where a full key would have promoted them, so the
next review's key lookup does not find them and raises R247, R517 and R518 again; its semantic
lookup finds the tasks.

### Accepted

| Finding | Acceptance task | Reason |
|---|---|---|
| R341 | #12450 | Deliberate seam-level tests; the crate doc names the seven files and why. |
| R362 | #12451 | Routing is on the variant; only a log line reads the text. |
| R573 | #12452 | Both copies are tested; sharing them needs a new crate. |
| R566 | #12453 | The JSON wire format pins it; a rename touches 16 files and the skill docs. |
| R252 | #12454 | The instance plan's decision D11 took this cost: it goes when the old lowering does. |
| R472 | #12455 | The lifecycle half was done by task 9282; what remains is about 250 lines. |

### Left open

The second half of R322: each command's flags are written three times (usage text, help table,
hand parser). The commands' bodies are rewritten when the command line moves to the session layer
(#10551). Its defect half is item 1 of #12467.

## Cancelled as folded in

| Task | Into | Why |
|---|---|---|
| #11611 | #12461 | the same move for one of the six files |
| #12126 | #11575 | a part of the same split |
| #8332 | #12463 | the session-contract tests move with the client's split |
| #8240 | #12463 | it shared one helper across the pin files that #12463 deletes |

## Corrections found while carrying out the rulings

- Question 15 told Leo that eight dated test files of `reify-audit` restate the `// G-allow:`
  markers, and that parked tasks #8240 and #11605 only tidied them. In `crates/reify-audit/tests/`
  four files are dated pins (`new_orphans_2026_05_16`, `_05_30`, `_06_02`, `_06_09`), three more
  are the same kind of pin without a date (`engine_seam_orphans_g_allow.rs`,
  `unmasked_orphans_g_allow.rs`, `reify_git_env_g_allow.rs`), and the eighth the finding names
  (`engine_seam_g_allow_cites_live.rs`) is a different guard. Asked again, Leo picked the seven
  pins, accepting the loss of the witness that `reify-git-env` is swept by the orphan audit;
  the eighth file stays. #11605 is mainly a comment fix in
  `crates/reify-mesh-morph/src/diagnostics.rs`: it was cancelled in error for about 30 minutes
  and is reopened, parked as before.

- The sitting told Leo that no dark-factory task ported reify task 8624's lane-lock fix. One does:
  dark-factory 14403, already an external dependency of #5616. The curator combined the sitting's
  filing into it.
- Question 3's list said R109's fix would also correct `reify-geometry`'s description. The
  description already says the crate is for tests; the item removes the two unused dependency
  edges only.
- Question 15 counted "about 19" own-text scans in the tree-sitter build tests. The task (#12466
  item 6) says to delete every test whose subject is that file's own text and to count them at its
  base commit.

## Seen in passing, not acted on

- #5482 (indexed subs) lists held old-core files and carries neither a hold edge nor a release.
- #8719's text says it is held on a seam wait whose task (8624) is done.
- #11598 repoints comments in ten module docs, some in the pin files #12463 deletes; it is not
  cancelled, and only its rows outside those files remain. The same holds for the two pin-file
  lines of #11605.
