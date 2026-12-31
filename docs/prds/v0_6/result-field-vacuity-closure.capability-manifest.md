# Capability manifest — result-field-vacuity-closure

**Status: SHIPPED (v0.6).** The PRD's leaves α #7099, β #7100, δ #7101, γ #7102 and ε #7103 have
landed; close leaf η #7105 recorded the terminal stamp on 2026-12-26.

**The body below is the AS-AUTHORED record.** The "confirmed RED today" executions, the D3
adversarial-verification narrative, the "batch queues clean" statements and the leaf table's
`(stamped in yaml)` placeholders are dated 2026-08-31 decompose-time measurements, retained as
provenance. They are not current statements of fact: every deliverable `delivered_check` now
passes on main (ε's `stale-prose-present-today` after its 2026-12-24 re-anchor, esc-7105-1). Of
the `manual` bindings, the owner-liveness ones are checked by PVAC's failure mode (c) on an
on-demand `reify-audit --pattern PVAC` run (the merge gate runs PVAC with no task statuses), and
value honesty by β's V7/V8 Rust tests; every other `manual` binding's yaml `reason` states its
own cover, if it has one. **Do not "refresh" them.**

- **LIVE:** the PRD parts named in the LIVE vs AS-AUTHORED map of the PRD's own header
  (`result-field-vacuity-closure.md`, "Which half of this document is live."; not restated here);
  and the yaml sidecar, which stays the normative home of the `delivered_check` descriptors (the
  task ids stamped there are the immutable leaf ids).
- **AS-AUTHORED:** everything in this file's prose — decompose-time As-of anchor (main `4dc3e1da77`),
  the D3 resolution summary, the leaf table, and the bindings mirror.

**PRD:** `docs/prds/v0_6/result-field-vacuity-closure.md` · **Decomposed:** 2026-08-31 ·
**As-of:** main `4dc3e1da77` (2026-08-31; the PRD's own landing commit — anchors by symbol).

Machine-readable twin: `result-field-vacuity-closure.capability-manifest.yaml` (stamped with real
task ids by `commit_planning`; the sidecar is normative for `delivered_check` descriptors — this
file is the human-readable mirror).

Every deliverable-shaped `delivered_check` was **executed against the tree at decompose time and
confirmed RED today** (flips green only on delivery); every substrate binding was confirmed PASS by
measurement, not assertion.

**D3 adversarial verification ran and initially BLOCKED the batch** (workflow `wf_0f28544c-9dc`,
16 findings). Resolution before filing, recorded in the PRD's amended sections: the δ↔γ reorder
(ADV-γ-7), D8 allowlist-is-the-baseline pinned (ADV-γ-9), D9 stats-plumbing carve-out (ADV-γ-8,
correcting this manifest's original "same extension shape" claim), the §2.3 mechanism-modal
fake-value family re-bucketed to allowlist-owned-by-#7012 with a #7012 extent rewrite
(ADV-β-1/-4), `.topology` moved to the undeclared-write registry (ADV-β-3), V8's predicate
sharpened (ADV-β-5), V7/V8 pinned not-release-gated (ADV-β-6), and the ζ-owner discharge closing
ADV-β-7. ADV-γ-1/2/3 were disposed as harness-scope (the α probe harness cannot execute
`reify-audit`; see the `premise-probe-harness-disposition` capability). Adversary fixtures authored as
evidence: `tests/prd-gate/fixtures/adv_beta_v7_degraded_arith.ri`, `tests/prd-gate/fixtures/adv_beta_v7_pm_is_real_zero.ri`,
`tests/prd-gate/fixtures/adv_beta_undef_arith_control.ri` — their landing exposed a further measured defect: git's
pre-commit hook env (`GIT_INDEX_FILE`/`GIT_DIR`) leaks into the PTODO infra test's hermetic fixture
repos, deterministically redding any main commit that adds tracked source (6/22 subtests fail under
the hook env, 22/22 green outside it). **#7106** fixes the leak and lands these three fixtures (their
contents are embedded verbatim in that task). After these amendments no binding resolves to a FAIL
value — the batch queues clean.

*(Amendment 2026-12-15, task #7100: the three fixtures were re-measured with a release `reify` built
from main `e8c71d9346` plus #7100 steps 1-6 (task/7100 pre-rebase) and rewritten to that
measurement. `tests/prd-gate/fixtures/adv_beta_undef_arith_control.ri` never reached eval: `reify check` exits 1 with
`structure 'ModalResult' has no member 'topology'`, because `topology` is a written-but-undeclared
field (its registry entry `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE` sits beside `build_modal_result`,
owner #7097). It is now the control for that disposition, a single member read: declaring
`topology` in the `.ri` would pass check and stale the registry entry. Its Undef value is held
Rust-side. `tests/prd-gate/fixtures/adv_beta_v7_pm_is_real_zero.ri`: eval exits 0 with `pm = undef` and `recip = undef`,
no note. Dividing by a Real 0.0 is not an eval error: it yields undef with an
`OpContractViolation` note, which the new in-file control `recip_of_real_zero` shows, so the
discriminators are pm's printed value and that note. `tests/prd-gate/fixtures/adv_beta_v7_degraded_arith.ri`: eval exits 0
with `pm`, `pm_plus_one` and `bc_count` undef and `norm_ratio = 64063`, the sum of the real
Frobenius norms (0.5 + 64062.5). Its header states that post-#7012 state and keeps the `Real(0.0)`
claim as the AS-AUTHORED pre-state.)*

## Leaf table

| Label | Task | Capability bindings |
|---|---|---|
| α | (stamped in yaml) | declaration mechanism (INV-PD-2 C1′) following #7079's syntax convention |
| β | (stamped in yaml) | modal family declared; V7/V8 value-honesty boundary tests (not release-gated); degenerate-builder honest flips *(Amendment 2026-12-15, task #7100: the flips were descoped by gap-fill K5-1; S15 ζ₀ #9287 deleted the degenerate builders, so there is nothing to flip)* |
| δ | (stamped in yaml) | full ~22-file producer-family sweep + declarations — **intermediate, precedes γ** (ADV-γ-7) |
| γ | (stamped in yaml) | `reify-audit --pattern PVAC` + allowlist + D9 stats dispatch + same-diff infra registration |
| ε | (stamped in yaml) | doc-truth cleanup (stale `task 4578` prose; false θ/ι consumer claim) |
| ζ-owner-part-topology | (stamped in yaml) | discharge: live owner for `.part`/`.topology`/re-echo entries |
| ζ-bookmark-ptodo-prose-cites | (stamped in yaml) | discharge: PTODO prose-cite grammar bookmark (D6) |
| η | (stamped in yaml) | PRD-close terminal stamp + census chartered→shipped refresh |

## Bindings (mirror of the yaml; the yaml is normative)

**α — pdrop-declaration-syntax-convention-upstream** (PASS): syntax decided by **#7079** (pending,
verified 2026-08-31); real `depends_on` edge wired. Check: `manual` — no grep can be authored
against an undecided form without manufacturing the esc-6739-1 false-red shape; γ's V1–V6 are the
behavioural cover. **no-new-diagnostic-code-in-v1** (PASS): D2 gate-only — deliberate contrast with
PDROP α; `manual` (bare-token absent-check would violate the scoping rule).

**β — modal-producer-sites-wired** (PASS): `placeholder_part` + five echo sites,
`build_modal_topology_value`, `degenerate_modal_result` all on the production path in
`modal_ops.rs`, grep-verified. **undef-degraded-convention-exists** (PASS): the honest form is
already the house convention (degenerate `damping`, buckling `pre_stress`) — V7's premise is
achievable on main today. **degraded-cite-7012-live** (PASS): #7012 pending, verified.
**part-topology-allowlist-owner-live** (PASS): owner filed at this decompose (ζ discharge — the
whole-printer-modal session had no filed tasks at decompose time, checked twice). All `manual`:
substrate/task-store facts whose continuous check is PVAC failure mode (c).
*(Amendment 2026-12-15, task #7100: **modal-producer-sites-wired**: `placeholder_part` has two
production sites, `build_modal_result` and `run_transient_response`; `build_modal_topology_value`
and `degenerate_modal_result` were deleted by ζ #8693 / ζ₀ #9287. **degraded-cite-7012-live**:
#7012 is done, and the degraded entries cite no task (PRD §7). The yaml's
**mechanism-modal-fake-family-allowlisted-to-7012** is superseded by #7012's ruling:
`boundary_conditions`, `shape` and `participation_mass` are degraded and the two norms populated.
The yaml sidecar's β binding text is the AS-AUTHORED decompose record, and this amendment
supersedes it.)*

**γ — pattern-enum-substrate** (PASS, corrected per ADV-γ-8): `pub enum Pattern` + per-pattern
module family live — the additive shape covers failure modes (a)–(d) only; the (e) vacuity floor
needs the D9 stats plumbing (PTODO's `check_with_stats` never reaches the bin dispatch, measured).
Unknown-pattern CLI exit is 125, distinct from findings-exit 1 — γ's tests must discriminate.
Check: grep `P[Vv][Aa][Cc]` in `crates/reify-audit/src/lib.rs`, `crates/reify-audit/src/model.rs` or `crates/reify-audit/src/kind.rs` (widened 2026-10-26: #8806 moved the Pattern enum into model.rs; widened again 2026-12-26, esc-7102-1: the Pattern enum moved to kind.rs), expect **present** — case-tolerant
deliberately (variant casing is γ's call); RED today, verified. The yaml adds
`premise-probe-harness-disposition` (γ premises are not α-probe-bindable) and β adds
`mechanism-modal-fake-family-allowlisted-to-7012` + `v7-v8-not-release-gated` — see the yaml for
their full text.
**infra-ratchet-registration-same-diff** (PASS): the esc-4914-162 rule — registration in γ's own
diff. Check: grep `[Pp][Vv][Aa][Cc]` in `tests/infra/run-all-classification.manifest`, expect
**present**; RED today, verified. **liveness-lane-and-pdrop-machinery-upstream** (PASS):
`fused_memory_client.rs` live; **#7085** pending, real `depends_on` edge; extract-and-share, never
copy. **vacuous-scan-floor** (PASS): C4′(e) with V9 as the negative control.

**δ — producer-family-enumerable** (PASS): the `StructureTypeId(u32::MAX)` grep measured 14
`reify-eval` + 8 `reify-stdlib` files (151 sites) at `90e27653bb`. δ is **intermediate and
precedes γ** (ADV-γ-7 — the reverse order falsifies γ's real-tree green). Check: `manual` —
coverage is enforced behaviourally and continuously by γ's V6 exit-0 under the C4′(e) floor, which
is stronger than any static file list (files move; the floor doesn't).

**ε — stale-prose-present-today** (PASS): 5+1 hits of `task 4578`, 1 hit of the θ/ι claim, all
verified present. Checks: grep `task 4578` (both files) expect **absent** — accepted gap named in
the yaml: forbids the malformed prose form only, canonical `#4578` mentions stay legal, so fix and
check cannot race; grep `locate the DOF assembly` expect **absent**. Both RED today (targets
present), verified. The first pattern was re-anchored 2026-12-24 to the forms this leaf
removed, `\(task 4578, per|cite task 4578|task 4578\)`: folding `modal_analysis_fns.ri` into
`modal_analysis.ri` brought in one provenance mention, the false red this gap accepted.

**ζ discharges** (PASS ×2): the tasks ARE the deliverables; `manual`. The owner task carries the
#7074-precedent clause — **no PRD leaf wires an edge onto an allowlist owner** (it would invert the
liveness contract).

**η — terminal-stamp** (PASS): check grep `\*\*Status:\*\*.*SHIPPED` in the PRD, expect
**present** — construct-anchored so the §10 row's prose mention of SHIPPED cannot satisfy it
(executed: no match today; not description-matchable). **census-status-refresh** (PASS): grep
`PVAC.*shipped` in `docs/legibility/design-invariants.md`, expect **present**; RED today (row reads
`chartered`).

## Amendment 2026-12-25 — delivered checks widened for the run-all bucket pragma

Task #9303 (S19 υ, `docs/prds/v0_6/run-all-runner-infra-harness.md`) retires `tests/infra/run-all-classification.manifest`: each `tests/infra/test_*.sh` member now declares its bucket on its own `# run-all-bucket: <bucket>` line, which `tests/infra/run-all-classification-lib.sh` reads and `scripts/check-infra-classification-manifest.sh` validates. The checks below were widened so they give the same verdict before the manifest is deleted and after (three writes: task metadata, the `.yaml` sidecar, this note). Each keeps its original pattern and path, adds the member as a second path, and adds the alternative `^# run-all-bucket: (pool|intra-run-serial|host-exclusive)$`, which matches the member's bucket line:

- `infra-ratchet-registration-same-diff` (#7102; the second path is a glob because the PVAC runner's file name is not fixed yet, and γ creates it, so the check stays red until γ lands): paths now `tests/infra/run-all-classification.manifest`, `tests/infra/test_*pvac*.sh`; pattern now `[Pp][Vv][Aa][Cc]|^# run-all-bucket: (pool|intra-run-serial|host-exclusive)$`.

## Amendment 2026-12-26 — the retired manifest path dropped from the widened checks

Task #9303 has landed (merge fd69a52949) and `tests/infra/run-all-classification.manifest` is deleted, so the check below now names only the member and asserts only its bucket line. This supersedes the 2026-12-25 shape above (three writes: task metadata, the `.yaml` sidecar, this note; task #12994):

- `infra-ratchet-registration-same-diff` (#7102; the path stays a glob because the PVAC runner's name is not fixed): paths now `tests/infra/test_*pvac*.sh`; pattern now `^# run-all-bucket: (pool|intra-run-serial|host-exclusive)$`.
