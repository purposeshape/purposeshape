# Design invariants

A gate checklist, not an essay. This is reify's adoption of the
dark-factory `docs/legibility/design-invariants.md` convention: `/prd`
decompose's G7 gate and `/review` phase 2 Read this path at run time and
walk every task/finding against each invariant's checkable question. It is
the single normative copy — do not restate invariant text elsewhere; cite
slugs. Stable slug ids are load-bearing (G7 waivers reference them).
Numeric aliases INV-SF-* are prose convenience only.

This first population is the **silent-failure family** (INV-SF-1..7),
from the 2026-07-24 silent-undef/placeholder eradication investigation
(dogfood session a0d342d4 → investigation session, probe evidence in the
task census: #5360, #5345, #5385, #5386, #5197, #5390, #5392). INV-SF-7
was appended 2026-07-25 from the same investigation's functional-
enumeration probe; its evidence (#5392, and #5492 as suspected drift of
the same seam) is recorded in its own section. Kleene 3-valued
logic and undef-as-value are deliberate design; these invariants target
**silence**, not undef. Conservative degradation (Indeterminate, skip,
refuse) stays correct — but must always leave an observable trace.

A second family, the **angle-crossing family** (INV-AD-1..4), was
appended 2026-08-10 from the angle-dimension-completion chartering
investigation (PRD `docs/prds/v0_6/angle-dimension-completion.md`,
decision D6). A third family, the **declared-surface family**
(INV-PD-1..2), plus the umbrella principle below, was appended
2026-08-31 from the trampoline param-drop and result-field vacancy
censuses (PRDs `docs/prds/v0_6/trampoline-param-drop-closure.md` and
`docs/prds/v0_6/result-field-vacuity-closure.md`). A fourth family, the
**architecture family** (INV-ARCH-1), was appended 2026-10-12 from
review-all program `review-all-reify-20261010`, stream S3 (PRD
`docs/prds/v0_6/dependency-invalidation-stratum.md`, D11). A fifth
family, the **kernel-seam family** (INV-GEO-5), was appended 2026-12-15
from PRD `docs/prds/v0_6/kernel-interface-typed-seam.md` §11. Other
invariant families may be appended later; keep slugs stable.

## The umbrella principle — `nothing-vacuous-and-unowned`

> Nothing should exist vacuously and unowned. Ever. Anywhere.
> — Leo, ratified 2026-08-31.

**Vacuous = declared-but-inert** — no machine reads or dispatches on
it. NOT empty: `NoDamping {}` / `FlexureJoint {}` are empty but
load-bearing (nominal type-tag dispatch, the ratified marker idiom of
`placeholder-type-eradication-ratchet.md`); the pre-closure `Part` was
empty AND inert. The banned state is the **conjunction** vacuous ∧
unowned — vacuous-with-a-live-owner is legitimate staged work, and IS
an allowlist entry in whichever gate covers the surface.

**Three exits per finding, no fourth state:** wire it / delete it /
allowlist-with-live-owner.

**Checkable design question(s)**: Does this feature declare anything —
a field, param, type, knob, hook, config key — that no machine reads
or dispatches on, and if so, which live task owns wiring or deleting
it? Does it add a new *declarable surface* on which vacuity can
accumulate — and if so, which detector gates it, or is its census row
below added marked convention-only?

**The census obligation.** Enforcement must be visible, never
presumed: every declarable surface is either detector-gated or
honestly marked convention-only. Unenforced invariants decay in this
repo (measured twice at the infra layer: the rerere re-armer, the
hooksPath clobber — see `CLAUDE.md` "Warm lanes"). The Status column
is mutable by design as detectors land; each owning PRD's close leaf
refreshes its row. **Adding a detector or a new declarable surface
requires a census row in the same change.**

| Surface | Gate | Status |
|---|---|---|
| trampoline-consumed `structure_def` params | PDROP C1 partition + coverage-ledger gate (tests/infra/test_reify_audit_pdrop.sh, which runs no owner lane); owner liveness via audit:PDROP with task statuses | shipped |
| result fields + engine-attached undeclared fields | PVAC C1′ partition + C1′-2 registry gate (tests/infra/test_reify_audit_pvac.sh, which runs no owner lane); owner liveness via audit:PVAC with task statuses | shipped |
| Rust-written result key sets of the C3 builders (ElasticResult, ModalResult/Mode, MassProperties: the fields each builder writes into its `.ri`-declared result structure; parity tests per builder, listed under INV-PD-2's **Enforcement**) | item:crates/reify-test-support/src/result_parity.rs::key_set_parity | shipped |
| Rust-written result key sets of every Rust-minted result structure outside the C3 builders (the PVAC producer family; census handle and owner: `docs/prds/v0_6/result-field-vacuity-closure.md` §2.5; MultiCaseResult / MultiCaseBucklingResult join the C3 builders with τ #9291) | convention | unenforced |
| placeholder-typed public signatures | PTYPE (`placeholder-type-eradication-ratchet.md`) | chartered |
| TODO/stub/ignore owners | PTODO | shipped |
| dead public symbols | PDEAD | shipped |
| untested symbols | PUNTESTED | shipped |
| producer-orphan symbols | P1 | shipped |
| doc-chunk ↔ registry truth | PDOCCOVER | shipped |
| line cites in tracked code comments (INV-DOC-1) | PLINECITE ledger ratchet (audit:PLINECITE; tests/infra/test_reify_audit_plinecite.sh) | shipped |
| `dimensionless_scalar()` reintroduction | PDSSENTINEL | shipped |
| layer-rule imports | PLAYER retired; crate layering is gated on declared Cargo edges by `scripts/assert-crate-dag.sh` and `scripts/assert-crate-strata.py` (`docs/notes/jcodemunch-player-determination.md`) | retired (task 6116) |
| intra-crate module import cycles | module_scc_ratchet (INV-ARCH-1) | shipped |
| delegating GeometryKernel impls' capability accessors | the delegation lint (INV-GEO-5) | shipped (flat capability methods unchecked until ε₅) |
| tracked integration-test files are cargo test targets (INV-TEST-1) | `scripts/harness_layout.py check` (registered, test-entry-shape) via `tests/infra/test_harness_layout.sh` at every tier, plus the task-tier selector; the standalone set's growth held by the `check-registration` planner step; every `.rs` under a harness unit's directory held a dep-info prerequisite by the `scripts/harness_layout.py check-dep-info` planner step right after the debug nextest pass at merge/background | shipped |
| code-less `Diagnostic::error`/`warning` sites | PDIAG | shipped |
| PRD terminal-status markers | PPRDSTATUS (#6346) | chartered |
| old-core hold edge on tasks listing held files; holder state | POLDCORE | shipped |
| verify knob registry and role/profile policy fields | `tests/infra/test_verify_policy.py` — every RolePolicy/ProfilePolicy field appears in `--print-role-policy`; every knob is documented in `docs/notes/verify-pipeline-knobs.md`; consumption itself is convention-only (`verify-structured-plan-and-role-table.md` D14) | shipped |
| prose task-promises naming an owner (`owned by #N`, `deferred to task N`, `#N will …`, `until #N lands`) | PTODO lane δ-C → `orphaned` via the §19(b) cadenced liveness sweep (`reify-audit-ptodo-detector.md` §8.1, §21) | shipped |
| prose task-promises outside δ-C's grammar (uncited "in a later task"; trailing `(task N)` on a future clause; promise split across lines) | convention-only — measured and declined (`reify-audit-ptodo-detector.md` §21) | unenforced |
| whether a declared knob should exist at all | convention-only — deliberately unaudited (`trampoline-param-drop-closure.md` §11) | unenforced |
| obligations O1–O10 on a node body of `reify-eval-core` (`docs/evaluation-core-contract.md` §2.2) | O4's lending: the compiler, its evidence kept by leaf χ's must-not-compile test (#10554); O9: the core fails the run; O2 and O8: the debug mode's sampled re-run (leaf ο, #10571); O3: the two-places test (leaf δ, #10557); convention-only: O1, O5, O6, O7, the two obligations PRD 13.2 point 29 adds to O4 (a resource type hands out no shared ownership of itself; a section blocks on nothing a body or the host must supply) and O10 (wrap what is made inside a resource) — `docs/prds/evaluation-core.md` §14 | chartered; the convention-only obligations unenforced (leaf ω, #10578, refreshes this row) |
| the waiting entries of the instances-on-the-core corpus and its needs vocabulary (`crates/reify-eval-instances/tests/corpus/`) | the corpus validity test (`crates/reify-eval-instances/tests/corpus_runner/validity.rs`): a word outside the vocabulary is refused, and the waiting entries counted under every owner of an unbuilt word must equal `waiting.toml`; whether a word's owner, or an `open` row's owner, is a live task is convention-only (the validity test reads no task store) | shipped; owner liveness unenforced |
| lowering dispatch tables / MemberListSpec member sets (crates/reify-syntax/src/ts_parser/member_list.rs) | grammar_contract_tests (crates/reify-syntax/tests/harness_syntax_grammar/grammar_contract_tests.rs; introduced by #9348) | shipped |
| check-surface constructs S12 retires or freezes: prose verdict-grammar producers and the LSP's rebuilt-message skip-set, `realization_belongs_to`, guard-branch `Bool` arms, inline trait/template registry inserts, the GUI's free-string diagnostic codes, `"DFMSeverity"` recognition | `tests/infra/test_check_surface_ratchets.py` (rows C3, C4, C5, C8, C9, C11, C13 of `check-surface-subject-and-measurement-context.md` §8; red above a row's baseline, STALE below; C3 and C4 frozen with no lowering leaf) | shipped |
| the known-failures baseline of the cross-module lexical-scoping cells (`crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`; `docs/prds/v0_6/cross-module-lexical-scoping.md` §7) | the cell harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs`: a baselined cell that meets its expectation, or an unbaselined cell that misses it, fails the member naming the row; a row's owner must be a `#NNNN` task number and a row may not name a control; whether the owner is live is convention-only | shipped; owner liveness unenforced |
| the variables `verify-units.toml` fixes or removes for a test under dark-factory's test-unit cache | `tests/infra/test_verify_units_policy.sh`: each is one the repository's sources name, one nextest sets (read off a real run in `tests/infra/test_test_programs_build.sh`), or one of its short table of variables set outside the repository, whose setters are convention-only; that nothing under `crates/` or `gui/` reads a removed one is convention-only too, stated in each row's reason | shipped |
| the `@own-slice` PSI-source sentinel (`scripts/cpu-admit.sh`, `scripts/jobserver-balancer.py`) and its `REIFY_OWN_SLICE_FS_ROOT` test seam; rule's home: dark-factory `docs/cgroup-slice-topology.md` | the PRD §6.3 parity fixtures: `tests/infra/test_cpu_admit.sh` Cycle OS, `tests/infra/test_jobserver_balancer.sh` Block 20 | shipped |
| verify_env rows `REIFY_PSI_GATE_PROC_PATH`, `REIFY_COMPILE_GATE_PROC_PATH` | `tests/infra/test_verify_plan_structure.py` TestAdmissionGateKnobParity (yaml == knob default, sentinel quoted); `run-all-ambient-vars.manifest` set equality | shipped |
| reify-jobserver.service's `Slice=df-reify.slice` and `Environment=REIFY_JOBSERVER_PSI_PROC_PATH=@own-slice` | `tests/infra/test_redeploy_jobserver_unit.py` pins the render; `scripts/redeploy-jobserver-unit.sh` asserts the live unit, run by task 7336 | shipped |
| the balancer's published resolved-path file `<REIFY_JOBSERVER_HELD_BACK_FILE>.psi-path` | consumer: `scripts/redeploy-jobserver-unit.sh`'s post-restart check; per-§6.3-row content read by `tests/infra/test_jobserver_balancer.sh` Block 20 | shipped |

## INV-SF-1 `undef-has-provenance`

**Rule**: Every *root* undef cell (one whose undef-ness is not inherited
from an undef dependency) carries a recorded `UndefCause`. An unexplained
root undef is itself a defect and surfaces as a diagnostic, never as
silence. Recorded causes are never overwritten with a wrong generic cause.

**Checkable design question(s)**: Can any code path this feature adds
leave a cell Undef without recording why? If a future coverage gap slips
through, does a backstop pass make it visible (a "cell X is undef for an
unrecorded reason" diagnostic), or does it vanish? Does any re-derivation
pass risk overwriting a true recorded cause with a guessed one?

**Evidence**: ~1,350 `Value::Undef` sites in reify-eval/reify-expr vs
~40 cause-recording sites over 5 variants; `trace_undef_causes` returns
empty for unrecorded roots and `cmd_eval` skips empty-cause cells
(reify-cli `main.rs`, undef-notes loop); `reify check` never enables
cause capture; kernel-less re-eval misattributes every geometry undef as
`OpContractViolation` (#5197); #5360 (chained sub reads), #5385
(`generate` of geometry), #5345 (inline geometry query) all silent.

**House pattern**: the undef-self-describing tracer + `UndefCause` origins
map (PRD `docs/prds/v0_6/undef-self-describing.md`); the
`check_no_stale_undef` causeless-staleness checker
(`crates/reify-eval/src/invariants.rs`) — the backstop shape, currently
wired only into the debug-gate corpus harness.

## INV-SF-2 `error-severity-exits-nonzero`

**Rule**: Any Error-severity diagnostic emitted on any channel (compile,
eval, constraint, kernel, build) makes the CLI command exit nonzero. No
per-code bolt-on escalation lists. Corollary (severity hygiene): a
diagnostic *expected* on a healthy path is by definition not
Error-severity — demote or recode it; never exempt it from the gate.

**Checkable design question(s)**: Can this feature print `error:` while
the process exits 0 on any command? Does it add a special-case escalation
for one code instead of relying on the severity gate? Does it emit
Error-severity output on a path that a healthy design can hit (kernel
absent, capability not installed)?

**Evidence**: `reify check` decides exit from constraint outcomes alone
(`finish_check`); eval-phase errors are printed and discarded; escalation
is per-code bolt-on (`GdtIllegalModifier`, `E_DFM_` message-prefix match);
#5386 (non-pub structure error text, exit 0); relate operand-type errors
exit 0.

**House pattern**: `cmd_eval`'s and `cmd_build`'s Severity::Error exit
gates (task 4458) — check must converge on the same rule.

## INV-SF-3 `declared-intent-consumed-or-diagnosed`

**Rule**: Every declaration expressing design intent — a constraint, a
`relate` block, an objective, a DFM rule — is either consumed by a
solve/verify pass this run, or generates a diagnostic naming why not. A
declaration structurally incapable of ever being consumed is a
compile-time error, not a silent no-op.

**Checkable design question(s)**: Enumerate the paths where this feature
drops declared work (filters it out, returns an empty solution, skips on
a missing precondition) — does each emit a diagnostic naming what was
dropped and why? If a user writes the declaration in a place where it can
never take effect, do they find out at compile time?

**Evidence**: `relate` on a scope with no `at auto` sub returns
`RelateSolution::default()` — relations neither solved nor verified
(`crates/reify-eval/src/relate_solve.rs`, zero-auto early return); DFM
rules with unrealized handles are "silently skipped". The 2026-07-24
census also found Bool autos falling back to the continuous
DimensionalSolver (CP-SAT unregistered) and minimize over Bool autos
never consulted — both discharged: #5468 (PRD2 β) gave `CpSatSolver`
its `solve_ranked` argmin override, and #5469 (PRD2 γ) made
`SolverRegistry::production()` install `CpSatSolver` (Logical slot)
and `DiscreteFirstFallback` (CrossDomain fallback), so an all-discrete
component is enumerated by CP-SAT in both shipped binaries and its
objective picks the configuration. Its successor on that seam, a STRICT
`auto` over a multi-model all-discrete component resolving silently, was
discharged by #6554 for components with no objective: such a solve is an
Error (`ConstraintNonUnique`) naming two of its solutions (see
`StrictWitnesses` in `crates/reify-constraints/src/cpsat/strict_auto.rs`).
Three silent residues remain on that seam. A strict `auto` whose objective
optimum is TIED still resolves silently, owned by #8026. A strict `auto`
under a declared objective that CP-SAT cannot score, such as the geometry
query in `tests/prd-gate/fixtures/mwaste_coupled_bool.ri`, still gets the
silent first-model pick, owned by MWASTE α #8487 (its B2 row). Strict
discrete autos on the mixed discrete+continuous path
(`crates/reify-constraints/src/mixed_solve.rs`) are outside the interim
rule and resolve as a plain `Solved { unique: false }` with no Error; #6901,
which absorbs the rule, owns them.

**House pattern**: the #5014 collateral-observability diagnostic (names a
whole unresolved cluster when a merged solve is skipped); the relate
redundant-remainder verify pass — the machinery to verify-instead-of-drop
already exists in `solve_relate_scope`.

## INV-SF-4 `indeterminate-attributable-transient`

**Rule**: `Indeterminate` is reserved for "not measurable in this run,
for a stated runtime reason" (no kernel, below resolution, no
measurement) and carries that reason. A constraint that would be
Indeterminate in every possible run (structurally unresolvable operand)
violates INV-SF-3 and is a compile error.

**Checkable design question(s)**: For each Indeterminate outcome this
feature can produce: what runtime condition clears it, and where is that
reason surfaced? Is there any input for which the constraint is
*permanently* indeterminate — and if so, why is that not a compile error?

**Evidence**: ad-hoc `@`-selector `frame_align` constraints are
permanently INDETERMINATE (inert) under a green check; non-strict check
reports "No constraints violated (N indeterminate)" and exits 0.

**House pattern**: the conservative-refusal discipline in
`engine_constraints.rs` ("degrades to Indeterminate and can NEVER produce
a false Violated") — keep the never-false-Violated half; add the
attributable-reason half. `reify check --strict` promotes indeterminate
to failure.

**Doctrine (ruled by Leo, 2026-08-26, solver-integration session)**: every
`Indeterminate` verdict and every undef output carries a typed cause, and
causes classify as **expected** (the design is declaredly or derivably
abstract at this point in the workflow) or **unexpected** (a mechanism
failed to run or deliver — a solve that never ran, a value that never
flowed, a constraint that never entered the solver problem). Plain
`reify check` fails on unexpected causes; `--strict` continues to gate
all indeterminacy. A newly discovered vacuity class is closed by giving
it a typed cause — never by widening "expected". Delivery vehicles:
declared-intent-consumption-accounting (#5415–#5421) and
eradicate-silent-undef (#5399–#5406). An optional author-side
"abstract here" declaration (complementing a
no-concrete-constraints-style determinacy predicate) is a candidate
follow-on that would let authors pin the expected class explicitly; it is
deliberately optional, not required by the doctrine.

## INV-SF-5 `placeholders-owned-and-loud`

**Rule**: Every placeholder in tracked source — placeholder-typed public
signature (`Real`/`String`/`Length` standing in for a richer type),
placeholder function body, sentinel default — cites a live, non-terminal
task per the PTODO grammar. Blanket escapes that name no owner (the
"awaiting future type-system PRD" pattern) are banned: "no task yet owns
the retarget" must be impossible. Where a placeholder type can silently
accept a wrong argument, it must additionally be loud: a non-matchable
marker/opaque type, or an eval-time misuse diagnostic — statically silent
AND dynamically silent is never acceptable.

**Checkable design question(s)**: Does this feature introduce a public
signature typed with a stand-in (`Real` for a handle, `String` for a
selector) — and if so, which live task owns the retarget, and what
happens today when a caller passes a plausible-but-wrong value? Does any
function body return a value it knows is wrong (typecheck-only body), and
what guarantees the runtime intercept shadows it?

**Evidence**: `flexure_compliance(joint: Length)` — a bare `5mm`
silently overload-matches and yields a sentinel-default record
(`crates/reify-compiler/stdlib/flexures.ri`, joint-type placeholder
block: "no task yet owns" the retarget); mechanism/joint-id `Real`
placeholders across trajectory.ri/dynamics.ri escaped the PTODO gate via
blanket allows; option_recovery.ri/result.ri bodies return incorrect
values, shadowed only by the reify-expr intercept.

**House pattern**: `docs/notes/stdlib-real-placeholder-audit.md` — the
six-bucket census whose task-owned buckets all got fixed (#3111, #3115,
#3116); the `W_FlexureNonJointArg` eval-time misuse warning (task 4547);
the PTODO detector (`docs/prds/reify-audit-ptodo-detector.md` §8) as the
enforcement substrate.

## INV-SF-6 `diagnostics-carry-codes`

**Rule**: Every emitted Warning/Error carries a `DiagnosticCode`.
Code-less diagnostics cannot be gated, filtered, counted, or de-noised
systematically, and force message-substring hacks downstream.

**Checkable design question(s)**: Does this feature emit any diagnostic
without a code? Does any consumer it adds match on message text where a
code should exist?

**Evidence**: the 2026-07-24 census counted 362
`Diagnostic::error/warning` ctor sites in reify-eval, 67 with codes —
the live successor measurement is the per-file code-less-site ratchet
in `crates/reify-audit/pdiag-baseline.txt` (broader scope: all swept
crate `src/` trees, test paths excluded), not a re-count of this same
ratio; the CLI's `E_DFM_` message-prefix escalation exists only
because co-resident Error diagnostics are code-less.

**House pattern**: `DiagnosticCode` registry + typed-code test assertions
(tasks 2255, 3416 flipped substring tests to code identity); the PDIAG
detector (`reify-audit --pattern PDIAG`, ratcheted against
`crates/reify-audit/pdiag-baseline.txt`, remediation recipe in
`docs/notes/diagnostic-severity-policy.md` §3, hard-gated by
`tests/infra/test_reify_audit_pdiag.sh`) as the enforcement substrate.

## INV-SF-7 `parse-is-value-faithful`

**Rule**: No grammar or parser ambiguity may silently change an
expression's value. Where the grammar admits more than one reading of a
token sequence (e.g. quantity-literal juxtaposition absorbing a
following line), the resolution is a parse error at the ambiguity site —
never a quiet pick. A misparse that yields a well-typed WRONG value is
the worst silent-failure shape: it satisfies SF-1..SF-6 while the number
is garbage.

**Checkable design question(s)**: Does this feature add grammar that
composes with quantity-literal juxtaposition or any other
adjacency-sensitive rule? If so, does it carry ambiguity-regression
corpus tests pinning that adjacent-token variation cannot change a
parsed value? Can any statement/expression boundary in the new grammar
absorb a following line without a diagnostic?

**Evidence**: #5392 (functional-enumeration probe 2026-07-24): a fn body
`let x0 = cos(0deg)` followed on the next line by `x0 * sgn(i, 0)` — no
semicolon — returned -1 where +1 is correct, with zero diagnostics; the
same seam yields four outcomes (correct / silently wrong / undef /
parse-error-at-wrong-line) depending on adjacent tokens. #5492's corpus
red on main is suspected drift of the same seam. Ratified by Leo
2026-07-25 (seam review); #5392 is the enforcement vehicle for the
fn-body seam, and #7094 for the member-body seam — the structure,
occurrence, trait, purpose, relate, constraint-def and guarded-block
bodies, whose separator-free `repeat(...)` lets a member absorb the
next line. #7094's mechanism is the post-parse check in
`crates/reify-syntax/src/member_continuation.rs`, which reports the join
as a hard parse error. That check is deliberately scoped to trees that
parsed CLEANLY: this invariant targets the SILENT join, so once the
grammar has itself errored on a source, the recovered member spans are
the parser's guesses rather than the author's layout and a second
diagnostic over them can only mislead.

## Angle-crossing family (INV-AD-1..4)

> Angle is primitive; the differential and tensor algebra is
> quotient-pure; every angle reading of a geometric ratio is an
> explicit named crossing carrying η = 1 rad.
> — Leo, ratified 2026-08-10.

The law has two operational halves: **quotient purity** (no operator
over fields or tensors ever manufactures `rad` from a derivative) and
**named crossings** (`rad` enters only at a named primitive, channel, or
helper that asserts an arc measure). It generalizes rulings already
made in this territory: #6164 (A+ — `ElasticResult.rotation` = curl/2
is the designated crossing), #6080 (`orient_log` is a genuine
arc-measure primitive, not a quotient), #6126/#6089 (translation stays
Length, never swept into angle), #5785 (η — TORQUE = N·m/rad), #5799
(rotational stiffness re-dimensioned to rad⁻²), and #5825→#5844 (moment
of inertia carries rad⁻²).

**Registry alias.** `docs/invariants.md` rolls this family up under a
single row, INV-DIM-1 (Enforcement `doc+test`) — an id-keyed audit
resolves INV-DIM-1 and INV-AD-1..4 to the same doctrine; INV-DIM-1
names no fifth invariant of its own.

## INV-AD-1 `angle-crossings-explicit`

**Rule**: Any proposal that gives a derived or geometric ratio an Angle
type is wrong unless it introduces `rad` at a named primitive, channel,
or helper. A bare quotient producer never yields Angle on its own.

**Checkable design question(s)**: Does this feature type anything Angle
whose producer is a quotient — and if so, which named crossing asserts
the arc measure? Is there any path to an Angle-typed value in this
feature that does not pass through a named primitive/channel/helper?

**Evidence**: inverse trig and `phase`/`arg` return `Type::angle()` at
the static layer (their arms of `math_fn_result_type` in
`crates/reify-compiler/src/math_signatures.rs`) and tag
`DimensionVector::ANGLE` at eval
(`crates/reify-stdlib/src/trig.rs:20-35`); the geometry queries `angle`
and `angle_between_surfaces` are the same shape — `Type::angle()` at
`crates/reify-compiler/src/units.rs:349` (`angle_between_surfaces`) and
`:1308` (`angle`), tagged `DimensionVector::ANGLE` at
`crates/reify-compiler/src/relation_signatures.rs:394` — every shipped
Angle producer is a named site, never a bare quotient.

**House pattern**: `asin`/`atan2` (shipped,
`crates/reify-stdlib/src/trig.rs:20-35`); `orient_log`
(`crates/reify-stdlib/src/orientation.rs:203`) as the ruled-pending
exemplar (#6080) — a 2·atan2 arc-measure primitive, not a quotient, not
yet Angle-tagged at eval; and #6164's `ElasticResult.rotation` = curl/2
channel, shipped (merge 850fd36f36) as `param rotation` in
`crates/reify-compiler/stdlib/solver_elastic.ri`, wrapped by
`sampled_rotation_field` in `crates/reify-eval/src/compute_targets/mod.rs`.

## INV-AD-2 `quotient-pure-derivative-algebra`

**Rule**: No operator over fields or tensors ever manufactures `rad`
from a spatial or temporal derivative. Operator registry rows
(gradient, divergence, curl, laplacian) stay pure quotient — basis
`Ruling("#6164")`.

**Checkable design question(s)**: Does this feature add or retype an
operator row such that `rad` appears in a codomain the domain did not
carry?

**Evidence**: `dim_quotient_type` / `differential_codomain`
(`crates/reify-core/src/field_calculus.rs:84+`), consumed by every
differential-operator arm (`crates/reify-compiler/src/units.rs:1190`
gradient, `:1204` divergence) — verified rad-free: the result dimension
is always the codomain/domain quotient, never a named angle unit.

**House pattern**: `differential_codomain` itself is the standing
precedent for quotient purity — the shape every future field/tensor
operator row copies.

## INV-AD-3 `tensor-single-quantity`

**Rule**: Never propose per-component or per-block tensor dimensions. A
tensor carries exactly one quantity slot; an angle reading of a tensor
is extracted by a named helper, never by giving individual components
their own dimension.

**Checkable design question(s)**: Does this feature want a tensor whose
components carry differing dimensions, or an in-place angle reading of
a tensor — and if so, which named extractor delivers it?

**Evidence**: `Type::Tensor { rank, n, quantity: Box<Type> }`
(`crates/reify-core/src/ty.rs:282-286`) carries one quantity slot, so
mixed per-component dimensions are UNREPRESENTABLE by construction —
even though rotation covariance would want exactly that. Authors have
no in-language tensor component access (`IndexAccess` and member access
both reject tensors), so a named extractor is structurally forced, not
merely a style preference.

**House pattern**: `ElasticResult.shear_angles` (shipped, PRD leaf σ,
#6183) beside `.rotation`: named `Vector3<Angle>` channels derived from the
`gradient` / `curl` Sampled Fields at wrap time
(`sampled_shear_angles_field` / `shear_angles_sf_from_gradient` in
`crates/reify-eval/src/compute_targets/mod.rs`), while `gradient` keeps its
single `Tensor<2,3,Real>` quantity slot.

## INV-AD-4 `boundaries-declare-angle-convention`

**Rule**: Any boundary that carries angular values out of or into
reify — a process boundary, file format, FFI call, or wire protocol —
names its convention (rad / deg / cycles) in a greppable contract
comment, schema text, or refusal guard. A silent rad=1 SI erasure is a
defect even when the number it produces is correct.

**Checkable design question(s)**: Does this feature move an angular
value across a process, file-format, FFI, or wire boundary — and where
is the convention declared? If undeclared today, is that named as a gap
rather than assumed correct by silence?

**Evidence**: rad=1 erasure at `as_f64` / `read_scalar_si` is correct SI
behaviour; the defect is that no boundary declares it — STEP, OCCT
`angle_rad`, SolveSpace `angle_deg`, MCP `set_parameter`, and GUI
channels all carry angular values today with no declared convention
(chartered as PRD leaves ι/υ).

**House pattern**: the `spring_rate_for_lumped_dof` refusal guard
(`crates/reify-eval/src/modal_ops.rs:1300`) and
`eigenvalue_to_frequency_hz` as the declared-bridge precedents.

### Crossing catalogue and identities

**Canonical copy: this section.** `docs/prds/v0_6/angle-dimension-completion.md`
§4 carries a near-identical table as its own content contract for this
doctrine — D6 charters the doctrine landing in *both invariant
surfaces* (this file and `docs/invariants.md`), not a third copy in
the PRD. Treat the PRD's table as derived: update the catalogue here
first, and refresh the PRD copy in the same change if it is touched.
The Status column below is mutable by design as sibling leaves (α, σ,
ι, υ, and #6080/#6164) land — exactly the condition under which two
unmarked copies would silently diverge.

**The crossing catalogue** — every named site where η = 1 rad enters,
its mechanism, and an honest shipped / ruled-pending / chartered
status:

| Crossing | η enters at | Mechanism | Status |
|---|---|---|---|
| inverse trig / `phase` / `arg` | return type | `math_signatures.rs` + eval Angle tag | shipped |
| `orient_log` / rotation vectors | return type (2·atan2 primitive) | #6080 | ruled, pending |
| geometry `angle`, `angle_between_surfaces` queries | return type | query typing | shipped |
| geometry `curvature` query | return type (dθ/ds primitive) | angle-dimension-completion leaf α | shipped (α, #6179) |
| `ElasticResult.rotation` = curl/2 | named channel | #6164 | shipped |
| `ElasticResult.shear_angles` | named channel | angle-dimension-completion leaf σ | shipped (σ, #6183) |
| MOI kernel seam (∫ρr²dV → rotational inertia) | deliberate rad⁻² tag at `dispatch_inertia_tensor`; also `body_mass_props` (`eval_body_mass_props_core` → `MassProperties::to_value`), whose bare-Real kernel cells take the same tag | #5825 ruling, #5844 implementation | shipped (#5844) |
| joint-DOF unwrap; unit literals (`45deg`, `1rad`) | literal/decode sites | unit-literal lowering + joint-DOF decode sites | shipped |
| hand-rolled `.ri` crossings | `expr * 1rad` (and `expr / 1rad` to leave) | unit arithmetic (probed) | shipped, undocumented (corpus example → leaf γ) |
| frequency ↔ angular frequency | 2π rad/cycle — a distinct constant, not η (see below) | FREQUENCY ≠ ANGULAR_VELOCITY forces it in `.ri`; Rust marshalling boundaries stay f64 with declared comments | shipped (typed layer), declaration chartered as leaf ι |
| IO boundaries (STEP, FFI, MCP, GUI) | rad=1 SI erasure — correct numerically, must be declared | angle-dimension-completion leaves ι/υ | chartered |

**Textbook identities under the law** (the quotient algebra yields the
η-free right-hand side; a named helper or the author's `* 1rad` supplies
the crossing):

- s = rθ/η
- v = (ω×r)/η
- r = η/κ
- γ ≈ η·(∂u_x/∂y + ∂u_y/∂x)
- H = η·∇²φ/2 (future helper — greenfield; no code computes this today)
- κ = η·|dT/ds| (future helper — greenfield; no code computes this today)

**The #5825 arc-length discharge.** Task #5825 (done) carved out
exactly this case: *"`arc = r * theta` evaluating to `m·rad` rather
than Length. Irreducible under any radian-as-dimension scheme without
an explicit conversion constant, broken today, unaffected by this
ruling. Needs its own task — do NOT fold it in."* This family is that
task, for the teaching half only. The idiom is `r * theta / 1rad`: to
enter a crossing, multiply by `1rad`; to leave one, divide by `1rad` —
always the **no-space** literal form, `1rad`. The spaced form `1 rad`
is a parse error (probe-verified) — deliberate, not a gap: see INV-SF-7
`parse-is-value-faithful`, which owns the quantity-literal juxtaposition
seam that makes `1rad` vs `1 rad` a meaningful distinction rather than
whitespace noise. No enforcement is possible or chartered for the
arc-length case itself — the teaching above is the whole deliverable.
Executable substrate: the committed fixture
`tests/prd-gate/fixtures/angle_crossing_idiom.ri` (read-only here; leaf
γ owns its probe row).

### The 2π rad/cycle distinction (D4)

Frequency ↔ angular frequency is its own crossing class, **not** η.
ω = 2π·f·(1rad) carries 2π rad/cycle — a distinct constant from the
η = 1 rad crossing above; never conflate the two. The typed layer
already forces the distinction: FREQUENCY ≠ ANGULAR_VELOCITY in `.ri`,
so an author cannot silently swap one for the other. Rust-side f64
marshalling boundaries (where the typed distinction does not reach)
stay f64 and gain a doctrine-citing comment instead of a retype
(chartered as leaf ι) — declaring the convention, not converting the
representation.

### ANGULAR_MOMENTUM: algebra without a chartered constant (D3, §11)

L = Iω = J·s/rad, and τ = dL/dt closes to TORQUE (probed against the
#5844 rad⁻² MOI). This algebra is recorded here so a future task does
not have to re-derive it — but no ANGULAR_MOMENTUM constant is
chartered by this family: it has zero producers and zero consumers
anywhere in the repo today, and minting a dimension with neither would
create a pure orphan. Promote it to a chartered constant when a
producer or consumer materializes.

### Enforcement honesty (D7)

The crossing idiom is **teachable but not yet mandatory**. `sin(2.5)`
passes silently **today** — nothing in this family changes that —
while `param x : Angle = 2.5` is rejected:

- **`param`/`let` annotations are strict**: a bare or negated
  dimensionless literal at a dimensioned `Scalar` param default or
  `let` annotation is rejected (`ParamDefaultTypeMismatch` /
  `LetAnnotationTypeMismatch`), the same as a dimensionless
  *expression* such as `param x : Angle = ratio * 2.0`. Both reach
  `type_compatible` (`type_compat.rs`), which carries no
  dimensionless→dimensioned rule; the former
  literal tolerance's reversal history is
  `docs/prds/v0_6/dimensioned-construction-strictness.md` §0.3.
  Function param defaults use strict equality
  (`fn_param_default_compatible` in `type_compat.rs`), so
  `fn f(a : Angle = 2.5)` errors `FnParamDefaultTypeMismatch`.
- **`sin(2.5)` isn't a widening — forward-trig arguments are
  dimension-checked, and dimensionless passes that check**: since
  task 6249, `sin`/`cos`/`tan` reject a dimensioned non-ANGLE
  argument at compile time with a coded `ArgTypeMismatch`
  (`check_forward_trig_arg_dimensions` in
  `crates/reify-compiler/src/math_signatures.rs`, called from
  `resolve_function_overload`'s `NoUserFunctions` arm in
  `crates/reify-compiler/src/expr.rs`). `sin(5.0mm)` (LENGTH)
  therefore no longer compiles clean. But `sin(2.5)` and
  `sin(ratio * 2.0)` still do, and for the same reason as each
  other: the check accepts `Angle`, dimensionless, and `Int` alike
  — mirroring the eval contract in
  `reify_stdlib::helpers::trig_input`
  (`crates/reify-stdlib/src/helpers.rs`), which reads a bare
  dimensionless value as radians. So the bullet's point survives:
  the literal/expression distinction is still not what decides
  `sin(2.5)`, and nothing here is a dimensionless→dimensioned
  widening. The check is DIMENSION-only — a `Bool` or `Geometry`
  argument still passes — and it lives inside the
  `NoUserFunctions` arm, so a user-defined `fn sin(...)` shadows
  both the builtin and its check.

  The rest of the transcendental family remains unchecked, each
  with a named owner: `exp`/`log` under task #6943
  (`docs/prds/v0_6/builtin-signature-registry.md` §3 decision
  6(b)), and the inverse-trig names `asin`/`acos`/`atan`/`atan2`
  under task #5809 (`docs/prds/v0_6/dimension-checked-readers.md`
  leaf κ). In `crates/reify-compiler/src/math_signatures.rs`,
  `MATH_TRANSCENDENTAL_NAMES` is still a bare name list for those
  six, and its "accept ANGLE-or-Real" comment is still intent only;
  `math_fn_result_type` still fixes only the RESULT type and never
  inspects an argument. Both
  non-enforcements are pinned by scope-fence tests in
  `crates/reify-compiler/tests/harness_constructor_typing/math_transcendental_signatures.rs`
  that name their owning task and are to be FLIPPED, not deleted,
  when that task lands.

Mandatoriness is owned elsewhere: the
real-dimensionless-unification decision D5 (current ruling:
`docs/prds/v0_6/dimensioned-construction-strictness.md` §0 — D5's own
three-position reversal history is at that decision's "D5 status"
section), and the
*angle-units-surface-convergence* PRD's own leaves β/γ/δ/ε (unlanded —
a distinct PRD from this family's angle-dimension-completion
programme, with its own independent leaf lettering). No enforcement
work is chartered by this family; those siblings are cited by name
only — their contracts are not restated here. The enforcement
*direction* this doctrine cites is strict dimension equality
(units-length-gate-completion D11, #5747).

## Declared-surface family (INV-PD-1..2)

The input and output halves of one contract: a declared surface either
does what it declares, or names the live task that owns making it do
so. Both are instances of the umbrella principle above; both are
declared-not-inferred (inference cannot see indirection — the
esc-6739-1 aliasing blind spot) and both make owner liveness a gate
failure mode, not a convention.

## INV-PD-1 `declared-param-reaches-kernel`

**Rule**: Every `param` declared on a structure a trampoline consumes
is *honored* (its value reaches the kernel and changes the result),
*declared-ignored* with a live owning task (setting it to a
non-default value is `E_PARAM_NOT_HONORED`, carrying the owner), or
*not_applicable* with a one-line reason (`W_PARAM_NOT_APPLICABLE`).
The three sets are disjoint and their union equals the
`structure_def`'s param set. Enforcement: `reify-audit --pattern
PDROP`, which also reds on dead/absent owners.

**Checkable design question(s)**: Does this feature add or consume a
`structure_def` param its trampoline does not read — and if so, which
bucket does it declare, and which live task owns the honor? Can a
caller set a knob and get a plausible-but-wrong number with exit 0?

**Evidence**: the 2026-08-31 drop census — ten answer-changing drops
(`solve_buckling` discarding required `supports`; `ElasticOptions.max_iter`
declared 1000, hardcoded 2000; a `force_limit` read on a field no
`.ri` structure declares; …). Normative contract, census and
decomposition: `docs/prds/v0_6/trampoline-param-drop-closure.md`
(C1–C4 there; not restated here).

**House pattern**: #4149's `buckling_unsupported_option_diagnostics` /
`DiagnosticCode::BucklingOptionUnsupported` — complete within
`BucklingOptions`, the shape PDROP universalizes.

## INV-PD-2 `result-fields-populated-or-owned`

**Rule**: Every field a Rust producer writes into a `.ri`-declared
result structure is *populated* (real, sampleable, non-sentinel value
on the production path), *degraded* (the honest `Undef` form plus a
recorded reason), or *allowlisted* with a live owning task. The three
sets are disjoint and their union equals the `structure_def`'s
declared field set; a written-but-undeclared field is itself a
finding. A degraded field holds `Undef` (with an `UndefCause` where
the channel exists, INV-SF-1) — never a plausible well-formed fake.

**Enforcement**: audit:PVAC; test:crates/reify-eval/src/compute_targets/elastic_result/tests.rs::build_elastic_result_mints_a_registry_free_instance_writing_the_declared_fields; test:crates/reify-eval/tests/harness_fea_solver_e2e/elastic_result_parity.rs::elastic_result_written_equals_declared; test:crates/reify-eval/src/compute_targets/buckling.rs::rehydrated_pre_stress_writes_every_declared_elastic_result_field; test:crates/reify-eval/src/compute_targets/modal_result/tests.rs::built_modal_results_write_exactly_the_declared_fields; test:crates/reify-eval/src/modal_ops.rs::free_vibration_modal_result_writes_exactly_the_declared_fields; test:crates/reify-eval/src/modal_ops.rs::mechanism_modal_result_writes_exactly_the_declared_fields; test:crates/reify-eval/tests/harness_dynamics/mass_properties_parity.rs::mass_properties_written_equals_declared; test:crates/reify-eval/src/modal_ops.rs::mechanism_modal_degraded_fields_are_undef_on_the_production_path; test:crates/reify-eval/src/modal_ops.rs::free_vibration_populated_fields_hold_the_solves_values; test:crates/reify-eval/src/modal_ops.rs::mechanism_modal_populated_fields_hold_the_solves_values; test:crates/reify-eval/src/modal_ops.rs::transient_response_populated_fields_hold_the_solves_values; test:crates/reify-eval/src/modal_ops.rs::transient_response_displacement_history_dispositions_hold; test:crates/reify-eval/src/compute_targets/test_support.rs::prelude_declared_fields_equal_the_registry_field_layout_for_every_prelude_structure; test:crates/reify-eval/src/compute_targets/elastic_result/tests.rs::every_elastic_result_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/elastic_result/tests.rs::buckling_pre_stress_degraded_fields_are_undef; test:crates/reify-eval/src/compute_targets/buckling.rs::every_buckling_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/buckling.rs::buckling_cache_replay_writes_exactly_the_declared_fields; test:crates/reify-eval/src/compute_targets/form_find.rs::every_form_find_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/tensegrity_load.rs::solver_tensegrity_load_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/membrane_load.rs::solver_membrane_load_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/fdm_slice.rs::every_fdm_slice_disposition_declaration_holds; test:crates/reify-eval/src/compute_targets/as_printed_material.rs::every_as_printed_material_disposition_declaration_holds; test:crates/reify-eval/src/trajectory_ops.rs::every_trajectory_disposition_declaration_holds; test:crates/reify-eval/src/trajectory_ops.rs::input_shape_writes_exactly_the_declared_fields; test:crates/reify-eval/src/dynamics_ops.rs::every_dynamics_disposition_declaration_holds; test:crates/reify-eval/src/dynamics_ops.rs::body_mass_props_declaration_partitions_and_its_core_writes_exactly_the_declared_fields; test:crates/reify-stdlib/src/disposition_test_support.rs::assert_builtin_declaration_holds_rejects_a_declaration_missing_a_field; test:crates/reify-stdlib/src/disposition_test_support.rs::assert_builtin_declaration_holds_rejects_an_instance_of_another_structure; test:crates/reify-stdlib/src/disposition_test_support.rs::assert_builtin_declaration_holds_rejects_a_non_instance; test:crates/reify-stdlib/src/dynamics/mass_props.rs::point_mass_and_mass_properties_declarations_hold; test:crates/reify-stdlib/src/dynamics/eval.rs::ramp_profile_lower_declarations_hold; test:crates/reify-stdlib/src/dynamics/eval.rs::inverse_dynamics_lower_declarations_hold; test:crates/reify-stdlib/src/dynamics/eval.rs::inverse_dynamics_at_snapshot_lower_declarations_hold; test:crates/reify-stdlib/src/analysis.rs::stress_invariants_declaration_holds; test:crates/reify-stdlib/src/tensegrity.rs::tensegrity_wire_and_surface_declarations_hold; test:crates/reify-stdlib/src/trajectory/gcode_import.rs::gcode_import_declarations_hold; test:crates/reify-stdlib/src/trajectory/input_shape/tests.rs::input_shape_fallback_declaration_holds; test:crates/reify-stdlib/src/flexures/mod.rs::flexure_compliance_declaration_holds

The static half is PVAC (`reify-audit --pattern PVAC`, introduced by
#7102), which also reds on dead, parked or absent owners; per the S15 OQ1
ruling (`plans/review-all-program-reify-20261012.md`, §Resolved
decisions — pass 1 open questions), PVAC, not the parity tests, is
INV-PD-2's static gate. The runtime half
covers the C3 builders only: each C4 parity test above asserts, through
`key_set_parity` in `crates/reify-test-support/src/result_parity.rs`,
that the fields its Rust builder writes equal the fields the Engine's
registry declares. **LIVE**: `key_set_parity` admits an undeclared
write only from the registry entries its caller passes, each declared
beside the builder that writes it; today that is `ModalResult.topology`'s
entry, `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE` beside
`build_modal_result`, under #7097. It reds on an entry that has gone
stale; PVAC lists each entry with its owner and reds on a dead one
(`undeclared-write-unowned`) when run with task statuses.
PVAC β (#7100) replaced the interim `UNDECLARED_WRITES` list with that
entry, so there is no second list. The V7/V8 tests (#7100) check values
against each modal producer's C1′ declaration through
`reify_test_support::field_honesty`: every degraded field is `Undef`,
and every populated field meets a named witness that the historical
fakes fail. `transient_response_displacement_history_dispositions_hold`
checks, through `disposition_partition`, that the
`DisplacementTimeHistory` declaration partitions the fields the prelude
declares and names a registered producer. PVAC δ (#7101) declared the
full family: every Rust producer of a `.ri`-declared result structure
carries a C1′ declaration beside its builder, checked by its own
partition test (the census, and the constructions deliberately left
undeclared, are in `docs/prds/v0_6/result-field-vacuity-closure.md`
§2.5).

**Checkable design question(s)**: Does this feature declare a result
field its producer leaves empty or sentinel — and if so, which bucket,
and which live task owns populating it? Does it write a field the
`.ri` does not declare? Can a reader mistake a degraded value for a
computed one (well-formed empty instead of `Undef`)?

**Evidence**: the 2026-08-31 vacancy census — `ModalResult.part`
populated by `placeholder_part()` (a well-formed zero-field fake) with
zero readers and its growth promise citing done #4578; the undeclared
engine-attached `ModalResult.topology`, always `Undef` on the dims
path; `mechanism_modal`'s `shape = []` / `participation_mass = 0`
(flipped to honest `Undef` by #7012; reason recorded at the
producer). Normative contract, census and decomposition:
`docs/prds/v0_6/result-field-vacuity-closure.md` (C1′–C4′ there; not
restated here).

**House pattern**: the tet-result `Undef`-for-unpopulated convention —
buckling `pre_stress`, `degenerate_modal_result`'s `damping` — is C2′
promoted to contract.

## Architecture family (INV-ARCH-1)

Layering inside a crate, the intra-crate twin of the crate-DAG gate
(`scripts/assert-crate-dag.sh`): a crate's top-level modules may depend
on one another, but no import cycle among them may appear or grow
silently.

## INV-ARCH-1 `module-sccs-only-shrink`

**Rule**: Within a workspace crate, no strongly connected component of
the top-level-module import graph (`crate::` paths, and `super::` chains
that reach the crate root) appears or grows. A shrink
or dissolution lowers the committed baseline in the same diff, so it is
recorded, not silent. Universe, edges and production text: PRD
`docs/prds/v0_6/dependency-invalidation-stratum.md` §5.1 (not restated
here). reify-compiler has been measured since #8657, after κ #8636
removed its crate-root globs; its rows live in the baseline file.

**Checkable design question(s)**: Does this change add a `crate::<m>`
reference to `<m>` from a module that `<m>` already reaches, so that an
SCC appears, grows or merges? Does
`python3 scripts/assert-module-scc.py check` print `GREW`? The ratchet
tracks SCC membership, not edges. An import between two modules already
in one baselined SCC is not flagged: `use crate::engine_eval::…` in
`deps.rs` stays green, because both modules are in reify-eval's
24-module SCC. To see the gate fire, add the edge from outside the SCC:
the same line in `structural_query.rs`, a module the SCC reaches, reds
as `GREW` naming `structural_query -> engine_eval`. If a change breaks
a cycle, does the same diff lower the row with `print`? Does a
predicate or type that a lower module needs live in an engine-phase
module, forcing an upward import?

**Evidence**: the 2026-10-12 landing measurement, which reproduces the
PRD's dated workspace measurement — reify-eval holds a 24-module SCC
and a 5-module one. The other crates' rows live in
`scripts/module-scc-baseline.json`, not here.

**Enforcement**: `crates/reify-build-utils/tests/module_scc_ratchet.rs`
over `scripts/module-scc-baseline.json`. The merge gate always runs it;
a per-task lane runs it only when reify-build-utils is affected (PRD
D11).

## Kernel-seam family (INV-GEO-5)

The `GeometryKernel` seam between the evaluator and the kernels. Its
other invariants, INV-GEO-1..4, live only in `docs/invariants.md`.

## INV-GEO-5 `delegating-kernels-forward-every-capability`

**Rule**: A `GeometryKernel` impl whose core methods forward to a field
forwards every capability accessor to that same field, by
`reify_ir::forward_kernel_capabilities!(<field>);` or by a single-call
hand forward. A kernel that serves a capability itself writes its `Some`
accessor and answers the rest with `no_kernel_capabilities!`. The core
methods and the accessors have no trait default, so an omitted one does
not compile. A delegating impl masks an accessor only with a
`/// INV-GEO-5 masked: <reason>` doc line, counted against the lint's
`MASKED_ACCESSOR_CEILING`. The flat capability methods keep their defaults until ε₃–ε₅
remove them.

**Checkable design question(s)**: Does a new `GeometryKernel` impl
forward a core method to a field, and if so does it invoke
`forward_kernel_capabilities!(that field)` or forward every accessor to
it? Does it hand-write `None`, or use `no_kernel_capabilities!`,
instead?

**Evidence**: the holder's nine missing forwarders (#8533), where
`SingleKernelHolder` answered nine trait methods with the trait default
instead of its kernel; and the three 16-method recorder doubles that
δ₇ (#8964) retired.

**Enforcement**: the delegation lint
`crates/reify-geometry/tests/kernel_wrappers_forward_every_capability.rs`,
a syntactic walk of every `impl GeometryKernel for` under `crates/*/src`
and `crates/*/tests`, beside the compiler for an omitted accessor. The
merge gate always runs it; a task lane runs it only when reify-geometry
is affected, like INV-ARCH-1.

## Census seam

Reify's confusion-codebook entries
(`docs/legibility/confusion-codebook.yaml`) MAY carry
`invariant_violated: <slug>`; the slug vocabulary is this doc. A slug
violated repeatedly across census batches is an enforcement gap: file a
guard task.
