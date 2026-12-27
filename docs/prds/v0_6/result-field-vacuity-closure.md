# Result-field vacuity closure: a declared result field is populated, degraded-with-reason, or owned

**Milestone:** v0_6 · **Status:** **SHIPPED (v0.6)** — all decomposition leaves **landed**: α #7099, β #7100, δ #7101, γ #7102, ε #7103; the ζ discharge filed the owners #7097, #7098 and rewrote #7012 (none is a leaf of this PRD; #7097 owns work that outlives it; #7098 landed D6's bookmark as PTODO lane δ-C; #7012 ruled the §2.3 family). Close leaf η #7105. · **Date:** 2026-08-31 · **Shipped-status recorded:** 2026-12-26 · **Approach:** B + H (contract + two-way boundary tests)

**The body below is the AS-AUTHORED design record, with in-place amendments.** The parts the map
below names AS-AUTHORED are the 2026-08-31 design record and its pre-implementation measurements
(plus leaf-time amendments), retained as provenance for why the decomposition was shaped as it
was. Their present-tense gap descriptions
(`placeholder_part()` as the only `.part` producer, "no detector", "no declaration mechanism",
undeclared files in the ~22-file family) describe the codebase **before this PRD's own leaves
closed those gaps** — the PRD succeeding is what made them false. They are not current statements
of fact, and their code anchors have drifted. **Do not "refresh" the as-authored half**; it is a
snapshot.

**Which half of this document is live.**

- **LIVE — maintained, must stay true:** §1's guarantee (its blockquote) and its "After this PRD"
  bullets; §4 (the contract C1′–C4′, which
  INV-PD-2 in `docs/legibility/design-invariants.md` defers to, and which the module docs of
  `reify_ir::field_disposition`, PVAC, the declaring builders and the test-side checks cite); §6
  (the resolved design decisions D1–D9, cited by PVAC's module doc and by the declarations'
  gate-only D2 reasons); and §7 (the disposition table). §7's allowlist owners are the ones the
  producers' C1′ declarations carry, and PVAC reads those declarations for owner liveness, so a
  dead owner is re-pointed in the declaration and here together, never left. Four parts of
  sections the next bullet otherwise freezes are LIVE too, because code or a maintained doc defers
  to them:
  - **(a) §2.1's "Ratified disposition" paragraph** — part identity is a join key, not a payload.
    `crates/reify-compiler/stdlib/modal_analysis.ri` cites it in its module header's encoding
    note 2 and in the `structure def Part` comment.
  - **(b) §2.5's 2026-12-17 δ amendment (#7101)** — the census table, the C1′-2 registry note
    (`BUCKLING_RESULT_BASE_NODE_POSITIONS_UNDECLARED_WRITE`) and the "Measured and NOT declared"
    list. `docs/legibility/design-invariants.md` points here from INV-PD-2's **Enforcement** note
    (the census and the constructions deliberately left undeclared) and from the convention /
    unenforced census row "Rust-written result key sets … outside the C3 builders", which names it
    census handle and owner. Maintenance duty: a new Rust producer of a `.ri`-declared result
    structure adds its row to the census table, or its not-declared reason to the list.
  - **(c) §5's V1–V9 scenario table.** The V7/V8 tests in `crates/reify-eval/src/modal_ops.rs`,
    `crates/reify-eval/src/compute_targets/modal_result/test_support.rs` and
    `crates/reify-test-support/src/field_honesty.rs` cite it as V7's and V8's definition.
  - **(d) §12 OQ1's and OQ4's "Resolved in …" blocks** — OQ1's α #7099 resolution with the dated
    β #7100 and γ #7102 amendments under it, and OQ4's δ #7101 resolution. OQ1 is cited by
    `crates/reify-audit/src/pvac.rs` (its module doc's canonical definition),
    `crates/reify-ir/src/field_disposition.rs` and `tests/infra/test_trampoline_decode_ratchet.py`
    (`FIELD_DISPOSITION_DECLARATION`). OQ4(i) pins the `registry_free` idiom as mandatory for result
    producers; §6 D1's amendment defers to it, and OQ4(i)'s own 2026-12-26 amendment names the
    ratchet rows that hold it (PVAC does not rely on it).

  Inside a LIVE part, a dated count or tally ("Measured 2026-…", "On 2026-12-26 that was …") is
  an as-of measurement, not a maintained count; the amendment markers' dates record when a ruling
  entered and do not freeze it.
- **AS-AUTHORED RECORD — everything else:** the Code-anchors, Provenance and Normative-substrate
  paragraphs below this map; §1's "Today the fake and the orphan are both shipping" paragraph;
  the §2.1–§2.4, §2.6 and §2.7 narrative, outside (a); §2.5's first
  (2026-08-31) paragraph; §3; §5's G6 note with its #7100 amendment, and its Seam (G1) paragraph;
  §8, §9 and §10; §11; §12's question text, OQ2 and OQ3; and the Gap-fill amendments section.
  §10's leaf rows record *which task owns a leaf*; resolve status from the task record.
- **Enforcement lives elsewhere.** The gate is `reify-audit --pattern PVAC`
  (`tests/infra/test_reify_audit_pvac.sh`); the invariant and its census row are in
  `docs/legibility/design-invariants.md`.

**Leaf rows cite task IDs, never task status.** Status is queryable from the task record and would
rot here; the ID is immutable.

**Code anchors** verified against main `90e27653bb` (2026-08-31). Main moves fast — cite-by-symbol; re-locate lines at implementation time.

**Provenance:** Part-investigation session census (`investigate-reify-574090`, 2026-08-31), every
finding re-verified by symbol in the authoring session (`prd-reify-1067854`, same day). Scope,
loudness, naming and doc-promise dispositions in §6 were ruled by Leo in the authoring session and
are recorded here, not re-opened. **Amended at decompose (same day)** from the D3 adversarial
verification (workflow `wf_0f28544c-9dc`; findings cited as `ADV-*`; fixtures
`tests/prd-gate/fixtures/adv_beta_*.ri`, carried verbatim by **#7106** until it lands them — their
own landing surfaced the pre-commit hook-env leak that task fixes): the δ↔γ reorder, D8/D9, the
§2.3 fake-value family, and the C1′/C2′ refinements.

**Mandate (Leo, 2026-08-31, verbatim):** *"Nothing should exist vacuously and unowned. Ever.
Anywhere."*

**Normative substrate:** `docs/legibility/design-invariants.md` — this PRD establishes **INV-PD-2**
(`result-fields-populated-or-owned`) and the umbrella principle **`nothing-vacuous-and-unowned`**,
both landed in this PRD's own commit. The same commit closes a measured gap: the sibling PRD
`trampoline-param-drop-closure.md` declares it establishes **INV-PD-1**
(`declared-param-reaches-kernel`) in that file, but no trampoline leaf owns landing the section —
this commit lands the INV-PD-1 entry too (docs vehicle only; the trampoline PRD stays normative for
that contract).

## 1. Goal

One user-observable guarantee, the output-side sibling of INV-PD-1's input-side guarantee:

> A `.ri` author who reads a declared result field either gets a **real value**, an **honest
> degraded value** (`Undef`, with its reason recorded), or can find the **live task** that owns
> making it real. Never a plausible well-formed fake, and never a field nobody owns.

Today the fake and the orphan are both shipping. `ModalResult.part` is declared as the analysed-part
handle and populated by `placeholder_part()` — a well-formed, zero-field `Part` instance a reader
cannot distinguish from real data — while the "will be grown in a later task" promise on the
declaration cites **#4578**, which is `done`: the growth has no owner. `ModalResult.topology` is
written by the engine without being declared in the `.ri` at all, and is always `Value::Undef` on
the dims path.

*(Amendment 2026-12-26, task #7105: this paragraph is as-authored, per the header map. The
orphan is gone: ε #7103 rewrote the growth promise, so `modal_analysis.ri` cites #4578 only as
provenance and names #7097 as owner of `.part`'s join-key convergence, and β #7100 registered
`.topology` as the C1′-2 entry `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE`, owned by #7097. The fake
is owned: `placeholder_part()` stays, tolerated under `.part`'s allowlist entry (§7).)*

After this PRD:

- **The contract (INV-PD-2).** Every field a Rust producer writes into a `.ri`-declared result
  structure is *populated* (a real, sampleable value on the production path), *declared-degraded*
  (the honest `Undef` form plus a recorded reason), or *allowlisted* with a **live owning task**.
  The three sets are disjoint and their union **equals** the `structure_def`'s declared field set —
  and a written-but-undeclared field is itself a finding. There is no fourth state.
- **The honesty.** A degraded field holds the workspace's honest degraded form — `Undef`, with an
  `UndefCause` where that channel exists (INV-SF-1) — never a plausible well-formed fake.
- **The gate.** A new `reify-audit --pattern PVAC` cross-checks each producer's *declared*
  field-disposition set against the `.ri` `structure_def` fields, and reds on any field in no
  bucket, any written-but-undeclared field, any allowlist entry whose owner is absent/`done`/
  `cancelled`, and any bucket overlap. New vacancies cannot appear silently, and an allowlist entry
  cannot quietly become disowned.
- **The umbrella.** `docs/legibility/design-invariants.md` records the general principle with a
  **census table** of which declarable surfaces are detector-gated and which are convention-only —
  the residue is visible, not presumed covered.

## 2. Background — the measured vacancy census (2026-08-31)

### 2.1 The `Part` vacancy (empty AND inert AND disowned)

`ModalResult.part`, `ForcingTimeHistory.part`, `DisplacementTimeHistory.part : Part`
(`crates/reify-compiler/stdlib/modal_analysis.ri`). `Part` is a deliberately minimal opaque
`structure def Part { }` (task #4578, done) whose declaration comment promises "the actual
geometry+material+topology fields will be grown in a later task … cite task 4578" — a
ratified-then-orphaned owner. Runtime value: `placeholder_part()`
(`crates/reify-eval/src/modal_ops.rs`), sentinel `StructureTypeId(u32::MAX)`, zero fields, five
producer sites. A four-agent census found **zero readers** across the `.ri` corpus, Rust
production, GUI, and LSP. Only the `run_transient_response` echo site discards identity actually in
scope (the input result's `.part` is not re-echoed). The `Value::String("")` sites in the same file
are `#[cfg(test)]` fixtures, not a missed migration.

**Ratified disposition (Leo, 2026-08-31, Part-investigation session):** part identity is a **join
key, not a payload** — `.part` converges on the `CarriedTopology.part : GeometryHandleRef` identity
channel (`compute_targets/result_topology.rs`) when modal-on-real-geometry lands; until then it is
an **allowlist entry with a live owner**, never a parallel geometry+material+topology payload.

### 2.2 The undeclared engine-attached field

`ModalResult.topology`: the `.ri` `structure_def` declares six fields; the engine writes seven.
This is legal only because `StructureTypeId(u32::MAX)` construction bypasses field validation. The
value is always `Value::Undef` on the dims path (`build_modal_topology_value`). The populated form
exists — `CarriedTopology`, R3a task #4654 — but the modal path never reaches it. This is the
finding class the contract's written-but-undeclared arm (§4 C1′) exists for.

### 2.3 The mechanism-modal fake-value family (ruled by #7012)

`mechanism_modal` emitted every `Mode` with `shape = []` and `participation_mass = 0`
unconditionally — and (adversary-measured at decompose, fixture
`tests/prd-gate/fixtures/adv_beta_v7_degraded_arith.ri`) also wrote a **hard-coded**
`boundary_conditions = []` (not even an echo of the caller's) and `mass_matrix_norm` /
`stiffness_matrix_norm` `= 0.0`, with a source comment naming them known-unpopulated. These were
C2′ **fakes** (empty-list-masquerading-as-computed, zero-masquerading-as-measured), not the honest
`Undef` form. #7012 ruled the family and flipped it in the producer:

- `Mode.shape`, `Mode.participation_mass` and `ModalResult.boundary_conditions` are **degraded** —
  honest `Undef`. The lumped-model reasons are recorded once, at the producer's builders
  (`mechanism_mode_value` / `mechanism_modal_result_value`, beside `run_mechanism_modal` in
  `crates/reify-eval/src/modal_ops.rs`), and are not restated here.
- `mass_matrix_norm` / `stiffness_matrix_norm` are **populated** with the Frobenius norms of the
  physical lumped M / K the eigensolve ran on.

No upgrade task is cited: honest population of shape and participation arrives on the
connection-graph path (`docs/prds/v0_6/assembly-modal-connection-graph.md`), not on this legacy
producer. (The damping half was fixed by #6875.) The *degraded* bucket's other charter members are
the conventions that were already honest — §2.4. *(Amendment 2026-09-23, task #7012: the family
entered the gate as allowlist entries owned by #7012 pending this ruling; the dispositions above are
the ruling, and §7 carries them.)*

**Known conflict with the no-stale-`Undef` checker (owner #7819).** A cell that reads a degraded
field directly, such as `let pm = z_modal.modes[0].participation_mass`, is a root `Undef` whose
only dependency is resolved, and it carries no `UndefCause`: that channel does not reach a field
inside a compute result (C2′). `check_no_stale_undef` (`crates/reify-eval/src/invariants.rs`, the
INV-EVAL-5 interim test and INV-SF-1 backstop) therefore reports it as causeless staleness.
Measured 2026-09-24 on the #7012 e2e probe source
(`crates/reify-eval/tests/harness_mechanism/mechanism_modal_lumped_fields_e2e.rs`): the checker
flags the direct reads of `participation_mass`, `shape` and `boundary_conditions`, and exempts
`pm + 1.0` under its unresolved-dependency clause. Nothing is red today because no corpus member
reads a degraded field; the first `examples/` or eval-fixture file that does will red for a value
that is correct by contract. The conflict holds for every `degraded` field, not just this family,
and sharpens as #5399 promotes the checker to a production `W_UNDEF_UNEXPLAINED` warning (#7850 is
the same shape on `linear_combine`'s deliberate `Undef` fields). Never clear it by restoring a
fake: #7819 owns the design call, a structural exemption keyed on the degraded declarations or an
`UndefCause` for degraded result fields. *(Amendment 2026-09-24, task #7012 review.)*

### 2.4 The honest convention that already exists

Buckling's `pre_stress` and `degenerate_modal_result`'s `damping` use `Value::Undef` for
unpopulated fields — `degenerate_modal_result`'s own doc names it "the tet-result convention for
unpopulated fields". The value-honesty rule (§4 C2′) is this convention promoted to contract;
`placeholder_part()` is its charter violation (a well-formed fake where the convention says
`Undef`).

### 2.5 The enumeration handle

Rust-side result-structure producers construct with the registry-free sentinel
`StructureTypeId(u32::MAX)`. Measured 2026-08-31: **14 files in `crates/reify-eval/src`** (buckling,
elastic_static, modal_ops, dynamics_ops, membrane_load, multi_case, detectors, appearance,
trajectory_ops, form_find, tensegrity_load, as_printed_material, compute_persist, result_topology)
**plus 8 in `crates/reify-stdlib/src`** (analysis, dynamics/eval, dynamics/trampoline, fea,
snapshot, trajectory/input_shape, trajectory/tots, trajectory/trampoline). ~22 producer files. The
grep `StructureTypeId(u32::MAX)` is the census handle; leaf δ performs the measured sweep.

*(Amendment 2026-12-17, task #7101: the measured sweep, re-run on the δ branch. The enumeration
handle is no longer the `StructureTypeId(u32::MAX)` literal: S15 δ #8686 replaced it with
`StructureInstanceData::registry_free` and the helpers that wrap it (`reify_stdlib`'s
`helpers::mint_registry_free_instance`, imported as `mint_instance` in `dynamics/eval.rs`;
`compute_targets::structure`; shell-extract's `structure`; `modal_result`'s
`registry_free_instance`). The literal survives at one production site, `modal_ops`
`run_transient_response` (§12 OQ4). Every Rust producer of a `.ri`-declared result structure
outside the modal family, which α #7099 and β #7100 declared, now carries a C1′ declaration beside its
builder, each with its own partition test. The census, one row per (producer, structure), the
modal rows included:*

| Producer dispatch id | Structure | Declaration const | File |
|---|---|---|---|
| `fdm::as_printed_material_r_fast` | `TransverseIsotropicMaterial` | `FDM_AS_PRINTED_MATERIAL_R_FAST_TRANSVERSE_ISOTROPIC_MATERIAL_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r_fast` | `OrthotropicMaterial` | `FDM_AS_PRINTED_MATERIAL_R_FAST_ORTHOTROPIC_MATERIAL_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r0` | `OrthotropicMaterial` | `FDM_AS_PRINTED_MATERIAL_R0_ORTHOTROPIC_MATERIAL_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r_fast` | `AnisotropicMaterial` | `FDM_AS_PRINTED_MATERIAL_R_FAST_ANISOTROPIC_MATERIAL_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r0` | `AnisotropicMaterial` | `FDM_AS_PRINTED_MATERIAL_R0_ANISOTROPIC_MATERIAL_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r_fast` | `MaterialPropertyProvenance` | `FDM_AS_PRINTED_MATERIAL_R_FAST_MATERIAL_PROPERTY_PROVENANCE_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `fdm::as_printed_material_r0` | `MaterialPropertyProvenance` | `FDM_AS_PRINTED_MATERIAL_R0_MATERIAL_PROPERTY_PROVENANCE_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/as_printed_material.rs` |
| `solver::buckling` | `BucklingResult` | `SOLVER_BUCKLING_BUCKLING_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/buckling.rs` |
| `solver::buckling` | `BucklingMode` | `SOLVER_BUCKLING_BUCKLING_MODE_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/buckling.rs` |
| `solver::elastic_static` | `ElasticResult` | `SOLVER_ELASTIC_STATIC_ELASTIC_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/elastic_result.rs` |
| `solver::elastic_static` | `ShellStress` | `SOLVER_ELASTIC_STATIC_SHELL_STRESS_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/elastic_result.rs` |
| `solver::buckling` | `ElasticResult` | `SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/elastic_result.rs` |
| `fdm::slice` | `Toolpath` | `FDM_SLICE_TOOLPATH_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/fdm_slice.rs` |
| `fdm::slice` | `Layer` | `FDM_SLICE_LAYER_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/fdm_slice.rs` |
| `fdm::slice` | `Bead` | `FDM_SLICE_BEAD_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/fdm_slice.rs` |
| `solver::form_find` | `FormFindResult` | `SOLVER_FORM_FIND_FORM_FIND_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/form_find.rs` |
| `solver::form_find_free` | `FormFindResult` | `SOLVER_FORM_FIND_FREE_FORM_FIND_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/form_find.rs` |
| `solver::membrane_load` | `MembraneLoadResult` | `SOLVER_MEMBRANE_LOAD_MEMBRANE_LOAD_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/membrane_load.rs` |
| `modal::free_vibration` | `ModalResult` | `FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/modal_result.rs` |
| `modal::free_vibration` | `Mode` | `FREE_VIBRATION_MODE_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/modal_result.rs` |
| `modal::mechanism_modal` | `ModalResult` | `MECHANISM_MODAL_MODAL_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/modal_result.rs` |
| `modal::mechanism_modal` | `Mode` | `MECHANISM_MODAL_MODE_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/modal_result.rs` |
| `solver::prestress_stability` | `StabilityResult` | `SOLVER_PRESTRESS_STABILITY_STABILITY_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/prestress_stability.rs` |
| `solver::tensegrity_load` | `TensegrityLoadResult` | `SOLVER_TENSEGRITY_LOAD_TENSEGRITY_LOAD_RESULT_DISPOSITIONS` | `crates/reify-eval/src/compute_targets/tensegrity_load.rs` |
| `body_mass_props` | `MassProperties` | `BODY_MASS_PROPS_MASS_PROPERTIES_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `JointForce` | `DYNAMICS_INVERSE_DYNAMICS_JOINT_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `ScalarTorque` | `DYNAMICS_INVERSE_DYNAMICS_SCALAR_TORQUE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `ScalarForce` | `DYNAMICS_INVERSE_DYNAMICS_SCALAR_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `CylForce` | `DYNAMICS_INVERSE_DYNAMICS_CYL_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `PlanarForce` | `DYNAMICS_INVERSE_DYNAMICS_PLANAR_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `SphereForce` | `DYNAMICS_INVERSE_DYNAMICS_SPHERE_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `dynamics::inverse_dynamics` | `ZeroForce` | `DYNAMICS_INVERSE_DYNAMICS_ZERO_FORCE_DISPOSITIONS` | `crates/reify-eval/src/dynamics_ops.rs` |
| `modal::transient_response` | `DisplacementTimeHistory` | `TRANSIENT_RESPONSE_DISPLACEMENT_TIME_HISTORY_DISPOSITIONS` | `crates/reify-eval/src/modal_ops.rs` |
| `trajectory::simulate` | `EndEffectorTrack` | `TRAJECTORY_SIMULATE_END_EFFECTOR_TRACK_DISPOSITIONS` | `crates/reify-eval/src/trajectory_ops.rs` |
| `trajectory::input_shape` | `PiecewisePolynomialProfile` | `TRAJECTORY_INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS` | `crates/reify-eval/src/trajectory_ops.rs` |
| `trajectory::input_shape` | `Waypoint` | `TRAJECTORY_INPUT_SHAPE_WAYPOINT_DISPOSITIONS` | `crates/reify-eval/src/trajectory_ops.rs` |
| `stress_invariants` | `StressInvariants` | `STRESS_INVARIANTS_STRESS_INVARIANTS_DISPOSITIONS` | `crates/reify-stdlib/src/analysis.rs` |
| `ramp_profile_lower` | `MotionTrajectory` | `RAMP_PROFILE_LOWER_MOTION_TRAJECTORY_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `ramp_profile_lower` | `TrajectorySample` | `RAMP_PROFILE_LOWER_TRAJECTORY_SAMPLE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `JointForce` | `INVERSE_DYNAMICS_LOWER_JOINT_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `ScalarTorque` | `INVERSE_DYNAMICS_LOWER_SCALAR_TORQUE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `ScalarForce` | `INVERSE_DYNAMICS_LOWER_SCALAR_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `CylForce` | `INVERSE_DYNAMICS_LOWER_CYL_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `PlanarForce` | `INVERSE_DYNAMICS_LOWER_PLANAR_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `SphereForce` | `INVERSE_DYNAMICS_LOWER_SPHERE_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_lower` | `ZeroForce` | `INVERSE_DYNAMICS_LOWER_ZERO_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `JointForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_JOINT_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `ScalarTorque` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SCALAR_TORQUE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `ScalarForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SCALAR_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `CylForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_CYL_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `PlanarForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_PLANAR_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `SphereForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SPHERE_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `inverse_dynamics_at_snapshot_lower` | `ZeroForce` | `INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_ZERO_FORCE_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/eval.rs` |
| `point_mass` | `MassProperties` | `POINT_MASS_MASS_PROPERTIES_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/mass_props.rs` |
| `mass_properties` | `MassProperties` | `MASS_PROPERTIES_MASS_PROPERTIES_DISPOSITIONS` | `crates/reify-stdlib/src/dynamics/mass_props.rs` |
| `flexure_compliance` | `FlexureCompliance` | `FLEXURE_COMPLIANCE_FLEXURE_COMPLIANCE_DISPOSITIONS` | `crates/reify-stdlib/src/flexures/mod.rs` |
| `tensegrity_wires` | `TensegrityWire` | `TENSEGRITY_WIRES_TENSEGRITY_WIRE_DISPOSITIONS` | `crates/reify-stdlib/src/tensegrity.rs` |
| `tensegrity_surfaces` | `TensegritySurface` | `TENSEGRITY_SURFACES_TENSEGRITY_SURFACE_DISPOSITIONS` | `crates/reify-stdlib/src/tensegrity.rs` |
| `gcode_import` | `GcodeMotionSegment` | `GCODE_IMPORT_GCODE_MOTION_SEGMENT_DISPOSITIONS` | `crates/reify-stdlib/src/trajectory/gcode_import.rs` |
| `gcode_import` | `GcodeWaypoint` | `GCODE_IMPORT_GCODE_WAYPOINT_DISPOSITIONS` | `crates/reify-stdlib/src/trajectory/gcode_import.rs` |
| `input_shape` | `PiecewisePolynomialProfile` | `INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS` | `crates/reify-stdlib/src/trajectory/input_shape.rs` |
| `input_shape` | `Waypoint` | `INPUT_SHAPE_WAYPOINT_DISPOSITIONS` | `crates/reify-stdlib/src/trajectory/input_shape.rs` |

*(The `solver::prestress_stability` row was added at PRD close by η #7105: #12740 introduced that producer, with its declaration, after δ.)*

*(The `input_shape` / `Waypoint` row was added by S6 υ #8849: the builtin shapes the command and
builds its own waypoints. Before, it echoed the caller's, which #12269 owned.)*

*The one C1′-2 registry entry δ added is `BUCKLING_RESULT_BASE_NODE_POSITIONS_UNDECLARED_WRITE`
(`compute_targets/buckling.rs`, owner #12262): both `BucklingResult` builders write
`base_node_positions`, which `solver_buckling.ri` does not declare.*

*Measured and NOT declared, each with its reason:*
- *`solver::multi_case` and `solver::buckling_multi_case` delegate to their single-case producer's
  builder, which carries the declaration.*
- *`fdm::as_printed_material` (the fidelity ladder, introduced by #11876) delegates to the R-fast and
  R0 builders, whose declarations name `fdm::as_printed_material_r_fast` and
  `fdm::as_printed_material_r0`, as `solver::multi_case` delegates to its single-case builder.*
- *shell-extract's types are not `.ri`-declared; they form an engine-internal node.*
- *`result_topology`'s `CarriedTopology` / `FaceNormal` / `BoundaryNode` are not `.ri`-declared, and
  only tests write them.*
- *`Part` declares zero fields.*
- *`appearance.rs`'s `Color` / `Appearance` feed only engine_build's viewport colour resolution.*
- *`Joint::force_value` (`reify-stdlib` `joints/joint.rs`) is dead code pending σ #8847, which
  inherits the declaration duty when it wires the fn.*
- *Generic `.ri`-ctor instance evaluation (engine_eval, unfold, engine_constraints,
  reify-eval-instances) is the `.ri` constructor itself, not a Rust producer.*
- *`modal::displacement_at` writes no structure.*
- *`dynamics_ops::derive_mechanism_mass_props` is an engine_build post-process with no `.ri`
  dispatch identity. It writes `MassProperties` into Mechanism bodies only when the kernel query
  succeeds.)*

### 2.6 Why this is the same disease as INV-PD-1, one seam over

The input side (params discarded by trampolines) and the output side (result fields declared but
never populated) are the two halves of the same declared-surface honesty contract. The recurrence
mechanism is identical and measured: scope ships half-done, the task closes `done`, the declaration
keeps promising (#2911/#2987 on the input side; #4578's "then grow" on the output side; #2998's
ratified-forward-hook-with-terminal-owner on both). A census finds today's vacancies; only an
enumerating gate finds tomorrow's. Unenforced invariants decay in this repo — measured twice at the
infra layer (the rerere re-armer; the hooksPath clobber).

### 2.7 The doc-truth rot riding on the vacancy

`modal_analysis.ri`'s `Part` block and `ModalResult`/`ForcingTimeHistory` field-semantics comments
cite done #4578 as a future owner, and the `ForcingTimeHistory` comment claims "Consumer tasks θ/ι
locate the DOF assembly via this Part at runtime" — false; the trampolines enumerate their reads
and `part` is not among them. `placeholder_part`'s rustdoc cites #4578 the same way. These prose
promises escape both PTODO (no TODO-family marker) and PDOCCOVER (chunks↔registry only) — see D6.

## 3. Sketch of approach

Three layers, mirroring INV-PD-1's shape deliberately (§6 D1–D4 record where the mirror was
ratified rather than re-derived).

**Layer 1 — declare the disposition set.** Each producer gains an explicit in-code declaration of
its per-field dispositions for each result structure it constructs: `populated` /
`degraded(reason)` / `allowlisted(owner)`. The declaration is the source of truth the gate reads;
it is not inferred (the D3 rationale from INV-PD-1 carries over unchanged — inference cannot see
indirection, the esc-6739-1 blind spot). The declaration syntax follows whatever the PDROP
declaration mechanism (#7079) lands, so the two gates read one convention.

**Layer 2 — value honesty.** A `degraded` field holds `Value::Undef` (with an `UndefCause` where
the recording channel exists, per INV-SF-1) — never a plausible well-formed fake. No runtime
diagnostic ships in v1 (§6 D2): the gate plus the honest value form carry the loudness. Any future
runtime diagnostic carries a `DiagnosticCode` per INV-SF-6.

**Layer 3 — gate the class.** `reify-audit --pattern PVAC` reads the Layer-1 declarations and the
stdlib `structure_def` fields and reds on the §4 C4′ failure modes. Owner liveness resolves through
the audit crate's existing `fused_memory_client` (the PTODO liveness-lane precedent, same as
PDROP). PVAC **extends, never copies,** PDROP's `.ri` structure-reading and allowlist machinery —
extract-and-share, the way PTYPE shares PTODO's liveness lane.

## 4. Contract (H)

### C1′ — the field-disposition declaration

Each Rust producer declares, per constructed result structure, three disjoint sets:

- **populated** — the producer writes the real value whenever one exists on the path; an
  input-conditional absence writes the honest `Undef` form, never a fake (the mechanism-modal
  `damping` case: real when the caller supplies a descriptor, honest `Undef` otherwise).
- **degraded** — the producer writes the honest `Undef` form; carries a one-line reason (which may
  cite a task that owns a future upgrade).
- **allowlisted** — declared, not yet real; carries a live owning task id. The value written today
  must still be the honest `Undef` form for **new** entries; a pre-existing plausible-fake value
  (`placeholder_part()`, the `shape = []` / `participation_mass = 0` / `norms = 0.0` family) is
  tolerated only while its allowlist owner is live, and the flip to honest form belongs to that
  owner.

Invariants:

1. The three sets are disjoint and their union **equals** the `structure_def`'s declared field set
   — equality, not subset, so the gate is a universal quantifier.
2. Every field the producer *writes* appears in the declared field set — the written-but-undeclared
   arm (catches `ModalResult.topology`). An undeclared write is a **separate registry** from the
   field dispositions (it is keyed to writes, not to declared fields, so it can never satisfy
   invariant 1's equality); it is resolved by declaring the field in the `.ri`, deleting the write,
   or carrying an undeclared-write allowlist entry with a live owner.
3. Every `degraded`-cited upgrade task and every `allowlisted` owner is live (not absent, `done`,
   or `cancelled`) at gate time.
4. A structure constructed by two producers carries two independent declarations (the
   `degenerate_modal_result` vs `run_modal_analysis` pair is the worked case — the degenerate
   builder legitimately degrades fields the full path populates). *(Amendment 2026-12-12, task
   #7099: #9287 deleted `degenerate_modal_result`; the live worked case is `modal::free_vibration`
   vs `modal::mechanism_modal`, which both build `ModalResult` / `Mode` and disposition
   `boundary_conditions`, `shape` and `participation_mass` differently.)*

### C2′ — value honesty

A `degraded` or newly-`allowlisted` field holds `Value::Undef`, never a well-formed fake instance,
empty-list-masquerading-as-computed, or zero-masquerading-as-measured. Where the `UndefCause`
channel reaches the site, the cause is recorded (INV-SF-1); where it does not, the declaration's
reason string is the record. This is the existing tet-result convention (`pre_stress`, degenerate
`damping`) promoted to contract.

### C3′ — declared, proven by boundary test

Population is claimed by declaration and proven by the §5 boundary tests per slice — never inferred
by the gate from `.fields` writes. (The output-side analog of INV-PD-1's C3 default-comparison rule
does not exist: there is no user intent to compare on the read side, so presence/absence of the
honest form is the whole observable.)

### C4′ — the gate's failure modes

PVAC reds on, and distinguishes in its output: (a) a declared `.ri` field in no set; (b) a declared
set naming a field that no longer exists on the `structure_def`; (b′) a field the producer writes
that the `structure_def` does not declare; (c) a `degraded`/`allowlisted` entry whose cited task is
dead or absent; (d) sets not disjoint; (e) **vacuous scan** — discovery returning zero producers or
zero declarations on the real tree is itself RED (positive-control floor: the §2.5 family is known
non-empty, so an empty scan is a broken scanner, not a clean tree — the `armed-but-vacuous` /
`empty-scan-needs-a-control` hazard). (b), (b′) and (c) are the drift modes — why the gate runs
continuously rather than as a one-time census.

## 5. Boundary-test sketch (H)

Facing both sides of the producer seam.

| # | Scenario | Preconditions | Asserts |
|---|---|---|---|
| V1 | Gate catches an undisposed field | fixture producer + `structure_def` with one field in no set | PVAC reds, failure mode (a) |
| V2 | Gate catches a removed field | fixture declares a disposition for a field deleted from the `structure_def` | PVAC reds, failure mode (b) |
| V3 | Gate catches an undeclared write | fixture producer writes a field the `structure_def` lacks | PVAC reds, failure mode (b′) |
| V4 | Gate catches a dead owner | flip a fixture allowlist entry's owner to `cancelled` | PVAC reds, failure mode (c) |
| V5 | Gate catches overlap | one field in two sets | PVAC reds, failure mode (d) |
| V6 | Real tree is green with the debt visible | main, full family declared (δ precedes γ — see §10) | `reify-audit --pattern PVAC` exits 0 **and its stdout names each allowlist entry with its owner task id** — exit code alone cannot distinguish a working detector from a silent one (adversary finding ADV-γ-6) |
| V7 | Degraded fields are honest on the production path | construct a degenerate/degraded result via the production entry (Rust-side test, **never release-gated** — the modal e2e suite is `#[ignore]`d in debug lanes, so a release-gated V7 would never run in a task lane) | every `degraded`-declared field is `Value::Undef`, not a well-formed fake |
| V8 | Populated means the solve's own value | the modal happy path (Rust-side, never release-gated) | every `populated`-declared field holds a value the solve computed (e.g. `modes` non-empty with finite frequencies) — **not merely non-`Undef`/non-sentinel**, since `[]` and `0.0` satisfy that predicate while being exactly the fakes C2′ forbids (adversary fixtures `adv_beta_v7_degraded_arith.ri`, `adv_beta_v7_pm_is_real_zero.ri`) |
| V9 | An empty scan cannot green | point discovery at a producer-free tree (hermetic fixture) | PVAC reds, failure mode (e) — never exit 0 on zero discovered producers |

**G6 note.** No boundary test asserts a numeric bound, an exactness, or a rejection diagnostic — V1–V6
assert behaviour of a detector this PRD builds, V7/V8 assert value forms of existing production
paths (verified achievable: `degenerate_modal_result` already writes `Undef` damping on main;
`run_modal_analysis` already populates `modes`). No false-premise hazard of the esc-3453 class.
*(Amendment 2026-12-15, task #7100: the `degenerate_modal_result` achievability cite is superseded —
S15 ζ₀ #9287 deleted that builder. V7 runs on `mechanism_modal`'s degraded fields, honest `Undef`
since #7012.)*

**Seam (G1).** The producers are ComputeNode-dispatch consumers
(`docs/prds/v0_3/engine-integration-norm.md` §3.4) plus the `eval_builtin` trampolines in
`reify-stdlib`; the declarations attach beside the producers at those existing seams. PVAC's
consumer is the `/audit` sweep and the `reify-audit` gate; the honesty consumer is every `.ri`
author reading result fields. No new seam.

## 6. Resolved design decisions

**D1 — Scope: the full sentinel family, day one (Leo, 2026-08-31).** PVAC's v1 surface is every
Rust-side result-structure producer enumerable via the `StructureTypeId(u32::MAX)` construction
idiom — ~22 files across `reify-eval` and `reify-stdlib` (§2.5). A modal-only v1 was rejected: it
leaves the residue invisible until a follow-up lands, the exact decay pattern the umbrella exists
to prevent. The decomposition still lands one vertical slice first (β, modal) before the sweep (δ).
*(Amendment 2026-12-26, task #7105: the full-family scope stands; the enumeration idiom does not.
S15 δ #8686 replaced `StructureTypeId(u32::MAX)` with `StructureInstanceData::registry_free`, which
§12 OQ4(i) pins as mandatory for result producers; §2.5's δ amendment holds the census. PVAC
enumerates no producers by construction idiom: it finds each C1′ declaration by its typed
`const` / `static` header (§12 OQ1 (3)).)*

**D2 — Gate-only v1 plus the value-honesty rule (Leo, 2026-08-31).** No runtime diagnostic ships:
loudness comes from the gate plus C2′'s honest `Undef` form, which a reader *can* distinguish from
data (unlike `placeholder_part()`'s fake). A read-time `W_`/`E_` was considered and deferred — it
requires read-tracking in generic `StructureInstance` member access and is v2 territory; if built
it carries a `DiagnosticCode` (INV-SF-6). Dispositions-only (no value-form rule) was rejected: it
leaves the silent half alive.

**D3 — Declared disposition set, not inferred.** Inherited from INV-PD-1 D3 with the same
rationale, not re-argued: inference over field writes cannot see indirection (the esc-6739-1
aliasing blind spot). The declaration costs source churn once and buys a universal quantifier.

**D4 — Every entry has a live owner; the gate enforces it.** Inherited from INV-PD-1 D4: owner
liveness is a gate failure mode (C4′c), not a convention. The measured orphans — `.part`'s growth
promise (#4578, done) — get live owners via §7's dispositions.

**D5 — Naming (Leo, 2026-08-31).** Invariant **INV-PD-2**, slug `result-fields-populated-or-owned`
— paired with INV-PD-1 as one declared-surface family (input and output sides of the same
contract). Detector pattern **PVAC** (vacuous) — general enough to absorb future vacancy classes;
PECHO (echo-producer framing) rejected as too narrow. The umbrella section is named from Leo's
sentence: `nothing-vacuous-and-unowned`.

**D6 — Doc-promises: clean up here, detection bookmark to PTODO's grammar (Leo, 2026-08-31).**
The §2.7 prose-promise class (task cites in doc comments outside TODO markers) is fixed by leaf ε
for the measured sites, and a **bookmark task** is filed (leaf ζ) for extending PTODO's grammar to
prose task-cites, so the class has an owner, not just a census row. Folding it into PVAC was
rejected — cite-grammar is PTODO's precedent; PVAC gates value dispositions.

**D7 — The umbrella and both invariant entries land in this PRD's own commit.** The umbrella
principle plus the INV-PD-2 entry are this PRD's deliverable; the INV-PD-1 entry rides along to
close the measured gap (§header). Landing them as docs rather than as a leaf makes the principle
citable by every PRD authored from today, including the in-flight siblings.

**D8 — The allowlist IS the baseline (pinned at decompose, 2026-08-31).** No fingerprint baseline
file, no baseline-generator bin, no baseline-freshness guard — the PTODO baseline apparatus
(`ptodo-baseline.txt` + generator + freshness test) is NOT mirrored, because a second ratchet file
would be a second source of truth over the same debt. Pinned here rather than left as an open
question because the choice determines γ's own same-diff registration set (adversary finding
ADV-γ-9): with D8, γ registers exactly one infra runner row and no baseline-artifact guards.

**D9 — The vacuity floor requires new CLI plumbing; the "additive pattern" shape does not cover
it (adversary finding ADV-γ-8, measured).** Every existing pattern dispatches
`check(ctx) -> Vec<Finding>` from the `reify-audit` bin, which is findings-only: PTODO's own §6.6
scan-stats floor lives in `check_with_stats` and is consumed **only by its test harness — the CLI
never sees it** (measured: zero `check_with_stats` references in the bin/lib dispatch). C4′(e) as
a *CLI-observable* failure mode therefore charters new work in γ: a stats-carrying dispatch for
PVAC (and the floor asserts in both the CLI exit path and the infra runner). The §8 substrate
claim is honest only with this carve-out.

## 7. Disposition table

Every measured finding, with its exit. No finding is unassigned (D4).

| Finding | Disposition | Owner |
|---|---|---|
| `ModalResult.part` / `ForcingTimeHistory.part` / `DisplacementTimeHistory.part` | **allowlist** — join-key convergence on `GeometryHandleRef` when modal-on-real-geometry lands (§2.1 ratified direction) *(Amendment 2026-12-15, task #7100: `ForcingTimeHistory` has no Rust producer — the `.ri` ctor builds it from caller input — so its `.part` has no C1′ declaration; its #7097 ownership is stated in `modal_analysis.ri`'s field-semantics prose. `DisplacementTimeHistory.part` is allowlisted to #7097 in `TRANSIENT_RESPONSE_DISPLACEMENT_TIME_HISTORY_DISPOSITIONS`)* | **#7097** *(Amendment 2026-12-26, task #7105: as authored, "whole-printer-modal decomposition (in flight); leaf ζ files the owner if absent at decompose time" — superseded: ζ filed #7097, which the C1′ declarations carry)* |
| `ModalResult.topology` (written-but-undeclared, `Undef`) | **undeclared-write registry entry** (C1′-2's own arm — it is not a declared field, so it can never sit in the field allowlist; adversary finding ADV-β-3) — populated form is `CarriedTopology` (R3b twin) | **#7097** — same owner as `.part` (one convergence, one owner); `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE` carries it |
| `run_transient_response` `.part` re-echo identity discard | **allowlist** — rides the `.part` entry; noted for its owner | **#7097** (same owner as `.part`) |
| `mechanism_modal` `Mode.shape` / `participation_mass` | **degraded** — honest `Undef`, reason recorded at the producer (§2.3). The entry cites **no** task: #7012, which ruled it, is done, and a degraded entry citing a done task reds C4′(c) *(Amendment 2026-09-23, task #7012: was **allowlist** to #7012 while the values were the C2′ fakes `[]` / `0`)* | declared by α #7099 (`compute_targets::modal_result`), ruled by #7012 *(Amendment 2026-12-12, task #7099: was "declared by β #7100")* |
| `mechanism_modal` `ModalResult.boundary_conditions` | **degraded** — honest `Undef`, reason recorded at the producer (§2.3); cites **no** task, for the same C4′(c) reason *(Amendment 2026-09-23, task #7012: was **allowlist** to #7012 while the value was a hard-coded `[]`)* | declared by α #7099 (`compute_targets::modal_result`), ruled by #7012 *(Amendment 2026-12-12, task #7099: was "declared by β #7100")* |
| `mechanism_modal` `mass_matrix_norm` / `stiffness_matrix_norm` | **populated** — the Frobenius norms of the physical lumped M / K (§2.3) *(Amendment 2026-09-23, task #7012: was **allowlist** to #7012 while both were a hard-coded `0.0`)* | declared by α #7099 (`compute_targets::modal_result`), ruled by #7012 *(Amendment 2026-12-12, task #7099: was "declared by β #7100")* |
| `degenerate_modal_result` / degenerate-builder fields (`modes=[]`, `bcs=[]`, `norms=0.0`) | **deleted — error paths return Failed** (amended 2026-10-16, gap-fill K5-1: S15 ζ₀ #9287 deletes `degenerate_modal_result` and `degenerate_displacement_history`; a `Failed` cell carries no value, so β has no degenerate-builder flips) | S15 ζ₀ #9287 |
| buckling `pre_stress` / degenerate `damping` `Undef` convention | **degraded** — already honest; declarations land in δ *(Amendment 2026-12-17, task #7101: the pre-stress `ElasticResult`'s five derivative channels, `frame` and `shell_channels` are declared degraded in `SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS` (`compute_targets/elastic_result.rs`), with `iterations` allowlisted to #7884 and `convergence_status` to #8266. The degenerate `damping` builder no longer exists: S15 ζ₀ #9287 deleted it, so error paths return Failed)* | this PRD, leaf δ |
| `placeholder_part()` plausible-fake form | tolerated under `.part`'s allowlist entry per C1′; the honest-form flip belongs to the owner | `.part`'s owner |
| stale prose promises (§2.7) | **fix** — rewrite to cite live owners; delete false consumer claims | this PRD, leaf ε |
| prose-task-promise class (detection) | **bookmark** — PTODO grammar extension | **#7098** *(Amendment 2026-12-26, task #7105: as authored, "leaf ζ files it" — superseded: ζ filed #7098, which landed the extension as PTODO lane δ-C (`reify-audit-ptodo-detector.md` §21); `docs/legibility/design-invariants.md`'s census rows record which prose promises that lane gates)* |
| remaining ~20 producer files' dispositions | **sweep + declare** *(Amendment 2026-12-17, task #7101: declared by δ, census in §2.5. Allowlist owners: #8266 (`convergence_status`), #7884 (buckling `iterations`), #9283 (`EndEffectorTrack` `mechanism` / `modal_result`), #8881 (`EndEffectorTrack` pose matrices), #12121 (`FlexureCompliance`), #12122 (`fdm::slice` `Toolpath` lists, `Bead.nominal_temp`), #12123 (as-printed `*_provenance`, `MaterialPropertyProvenance`), #7097 (`.part`), and, filed by δ, #12262 (`BucklingResult.base_node_positions`, undeclared write), #12265 (`input_shape` Waypoint `vels` / `accels`), #12266 (`inverse_dynamics_at_snapshot` sprung-flexure `magnitude`), #12269 (`input_shape` body-fallback echo `waypoints`). Degraded-field upgrade owner, filed by δ: #12275 (`solver::elastic_static`'s `ElasticResult.frame`, which the shell solve computes and then drops before the value is built))* | this PRD, leaf δ |

## 8. Pre-conditions

None blocking. `reify-audit` exposes the live per-pattern substrate (`Pattern` enum;
`p1_producer_orphan.rs`, `ptodo.rs`, `puntested.rs`, `pdoccover.rs`, `pdssentinel.rs`, …), the
`fused_memory_client` liveness lane is shipped (PTODO lane β precedent), and the baseline/ratchet
precedents are live — **with the D9 carve-out**: the findings-only `check(ctx)` dispatch shape
covers failure modes (a)–(d), but the (e) vacuity floor needs new stats plumbing into the bin
dispatch, chartered in γ. No novel grammar — G3 N/A beyond the substrate named here (verified
against the trampoline PRD §8's identical check). Two soft sequencing edges, wired as real
dependencies at decompose: PVAC's declaration syntax follows **#7079** (PDROP α); PVAC's detector
extends **#7085**'s (PDROP η) structure-reading + allowlist machinery.

## 9. Cross-PRD relationship

| PRD / task | Direction | Mechanism | Owner |
|---|---|---|---|
| `v0_6/trampoline-param-drop-closure.md` | sibling, shared machinery | INV-PD-1 (input side) ↔ INV-PD-2 (output side); PVAC follows #7079's declaration syntax and extends #7085's `.ri`-reading + allowlist machinery — **extract-and-share, never copy** | that PRD owns PDROP + the shared substrate it lands first; this PRD owns PVAC + the extraction refactor if one is needed; this PRD's commit lands *both* invariants' `design-invariants.md` entries (docs vehicle only) |
| whole-printer-modal design (session `design-reify-3830-1055491`, in flight) | this PRD **defers to** | its decomposition is the expected live owner of the `.part`/`.topology`/re-echo allowlist entries (§7) | that design owns the modal capability; this PRD owns the invariant + detector. **Do not double-own.** If its tasks are absent at decompose time, leaf ζ files placeholder owners (the INV-PD-1 leaf-ι mirror) and that design adopts them |
| `v0_6/placeholder-type-eradication-ratchet.md` (PTYPE) | sibling, no seam | PTYPE gates the *type* axis (placeholder-typed signatures); PVAC gates the *value* axis (result-field dispositions); both cite the umbrella | no shared code beyond the PTODO liveness lane both already consume |
| `v0_6/eradicate-silent-undef.md` | this PRD **consumes** | INV-SF-1 `UndefCause` machinery cited by C2′; INV-SF-6 applies to any future runtime diagnostic | that PRD owns the machinery and rules |
| **#7012** (mechanism_modal degraded fields) | this PRD **defers to** | ruled the §2.3 family; PVAC's modal declarations are declared per #7012's §7 ruling *(Amendment 2026-09-23, task #7012: previously "owns the shape/participation upgrade-or-advisory decision; PVAC's `degraded` declaration cites it")* | #7012 |
| **#6346** (PPRDSTATUS) | census row only | named in the umbrella census table as chartered | #6346 |

No new contested-ownership pair is introduced (`phase-3-breadcrumb-map.md` §3 lists three; this
adds none).

## 10. Decomposition plan

Phase 1 — foundation. Phase 2 — vertical slice proving the contract on the modal family. Phase 3 —
full-family declarations, **then** the detector (δ precedes γ: adversary finding ADV-γ-7 falsified
the reverse order — with only the modal family declared, PVAC's real-tree run would red mode (a)
on the ~21 undeclared files, or the gate would have to be vacuous; the sweep is mechanical once α
exists, so it lands first and γ's real-tree green is honest). Phase 4 — docs-truth + close. (The
umbrella + invariant entries are **not** leaves — they land with this PRD's commit, D7.)

| Label | Task | Modules | Observable signal | Prereqs |
|---|---|---|---|---|
| α #7099 | Field-disposition declaration mechanism (C1′), following PDROP's syntax convention | `reify-eval`, `reify-stdlib` | declaration compiles on the modal producers and is consumable by a reader fn; unlocks β/δ/γ | **#7079** |
| β #7100 | Vertical slice: modal family fully declared + V7/V8 boundary tests (Rust-side, never release-gated) + honest-`Undef` flips on the **degenerate builders only** | `reify-eval` (modal_ops) | V7 + V8 pass; the modal declarations carry the §7 dispositions (`.part` allowlisted to #7097, `.topology` in the undeclared-write registry, the mechanism-modal §2.3 family declared per #7012's §7 ruling) *(Amendment 2026-09-23, task #7012: previously "the mechanism-modal fake family allowlisted to #7012")* | α |
| δ #7101 | Full-family sweep: dispositions declared for every §2.5 producer file (intermediate — unlocks γ's honest real-tree green) | `reify-eval`, `reify-stdlib` | declarations compile across the full ~22-file family; the reader fn enumerates them; consumer: γ | α, β |
| γ #7102 | `reify-audit --pattern PVAC` + allowlist + liveness + stats-carrying dispatch (D9) + infra ratchet runner, **drift-guard registrations in γ's own diff** (run-all-classification manifest row; wallclock registration if any elapsed-time assertion is added — the esc-4914-162 lesson, same-diff not prose-ordered; per D8 no baseline-artifact guards exist to register) | `reify-audit`, `tests/infra/` | V1–V6 + V9 pass; `reify-audit --pattern PVAC` exits 0 on the real tree with stdout naming each allowlist entry + owner id; `/audit` routes the pattern. Unknown-pattern discrimination: `--pattern PVAC` before γ exits 125 ("unknown pattern"), after γ it is an accepted value — tests must distinguish exit 1 (findings) from exit 125 (no such pattern) | α, δ, **#7085** |
| ε #7103 | Doc-truth cleanup: rewrite the §2.7 stale promises to cite live owners; delete the false θ/ι consumer claim; fix `placeholder_part` rustdoc | `reify-compiler` stdlib, `reify-eval` | no doc comment in `modal_analysis.ri`/`modal_ops.rs` cites a terminal task as a future owner; the ζ-filed owner #7097 is cited instead | ζ |
| ζ — discharged at decompose: **#7097** (`.part`/`.topology` owner, filed **deferred** as a trigger-gated bookmark; the whole-printer-modal decomposition adopts or rescopes it), **#7098** (PTODO-prose-grammar bookmark, D6), **#7012 rewritten** to cover the §2.3 extent | File the owners + bookmarks | — (task-filing) | every §7 allowlist entry names a live task whose text covers the entry's extent; the bookmark exists | — |
| η #7105 | PRD-close: terminal stamp + census-status refresh | this PRD + manifest + `design-invariants.md` census column | committed `SHIPPED` header with landed leaf ids + AS-AUTHORED freeze + LIVE/AS-AUTHORED map; the umbrella census table's PVAC row flipped chartered→shipped | all above |

## 11. Out of scope

- **Populating `.part`, `.topology`, or the re-echo** — owned by the whole-printer-modal
  decomposition (§9). This PRD makes their vacancy declared, honest, and owned; it does not wire
  them.
- **The #7012 decision** for the `mechanism_modal` §2.3 family — ruled by #7012 (see §7); PVAC
  only records the dispositions. *(Amendment 2026-09-23, task #7012: previously "that task rules;
  PVAC only records the degraded disposition citing it".)*
- **Runtime read diagnostics** — v2, per D2.
- **Sweeping the stdlib for gratuitous fields** — whether a declared field *should exist* is not
  audited here (the INV-PD-1 §11 posture, mirrored).
- **Other vacancy axes** — params (PDROP), placeholder types (PTYPE), TODO owners (PTODO), doc
  chunks (PDOCCOVER): each keeps its own gate; the umbrella census table binds them together
  without merging them.
- **Retro-migrating other `Undef` conventions** to recorded causes — INV-SF-1's opportunistic
  posture governs.

## 12. Open questions (tactical)

1. **Declaration syntax.** Follows #7079's resolution (const table vs macro). Adopt whichever PDROP
   lands; decide the PVAC-side reader in α.
   **Resolved in α (#7099):** PDROP's form, introduced by #7099.
   (1) A plain `const` `reify_ir::FieldDispositionDeclaration` struct literal per (producer, structure),
   no macro, held to one entry per line by `#[rustfmt::skip]`, beside the result builder: α's four
   declarations sit in reify-eval's `compute_targets/modal_result.rs`. `producer` is the `@optimized` compute target
   id, so C1′-4's two producers of one structure carry two consts. `producer` and `structure` are
   written as string literals, never as const paths, even where the file defines a const for the
   name, as PDROP's `ELASTIC_STATIC_HONORED_SET` writes `structure: "ElasticOptions"`: γ #7102's
   textual reader reads each value as written, and needs the structure name to load that `.ri`
   structure_def's field set for C4′(a)/(b). A `degraded` entry's `upgrade`
   (`Option<u32>`) and an `allowlisted` entry's `owner` (`u32`) are structured fields, and a `reason`
   is one line holding no `{` or `}`, so the literal's delimiters stay unambiguous. `check_partition`
   enforces that reason form alongside the partition (its `malformed_reasons` list), so each
   declaration's own test reds on a malformed reason before γ's reader could misparse it.
   (2) The C1′-2 arm is the separate `reify_ir::UndeclaredWrite { structure, field, owner }` registry
   entry, keyed by structure and checked by `check_undeclared`. #7099 moved the type out of
   `reify-test-support`; the interim `UNDECLARED_WRITES` list stays in
   `reify_test_support::result_parity` until β #7100 replaces it.
   *(Amendment 2026-12-15, task #7100: β replaced the interim `UNDECLARED_WRITES` with
   `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE`, declared beside `build_modal_result` in reify-eval's
   `compute_targets/modal_result.rs`. Its form, for γ's textual reader: a `#[rustfmt::skip]`
   one-line `: UndeclaredWrite = UndeclaredWrite {` const, with `structure` and `field` as string
   literals and `owner` a `u32`. `build_modal_result` writes the entry's `.field`, so the entry and
   the write share one spelling. `key_set_parity` takes the admitted entries from its caller.)*
   (3) The reader is the pure pair `FieldDispositionDeclaration::check_partition` and
   `UndeclaredWrite::check_undeclared`. The partition rule is one crate-private `reify-ir` module,
   shared with PDROP's `HonoredSetDeclaration::check_partition`. Each declaration's test applies it
   through `reify_test_support::result_parity::disposition_partition`, against the Engine registry's
   `field_layout` (the field set `key_set_parity` reads), and γ #7102 enforces it redundantly. γ
   discovers declarations textually, by `: FieldDispositionDeclaration = FieldDispositionDeclaration {`
   in `crates/*/src/**/*.rs`, skipping `#[cfg(test)]` items as PDROP's gate does, and reads `degraded`
   upgrades and `allowlisted` owners from those `u32` fields, never from reason prose.
   (4) α declared `ModalResult` and `Mode` for `modal::free_vibration` and `modal::mechanism_modal`.
   β #7100 declares `ForcingTimeHistory` / `DisplacementTimeHistory`, moves the `topology` entry into
   the registry, and adds V7/V8.
   *(Amendment 2026-12-15, task #7100: β declared `DisplacementTimeHistory` as
   `TRANSIENT_RESPONSE_DISPLACEMENT_TIME_HISTORY_DISPOSITIONS`, beside `run_transient_response` in
   reify-eval's `modal_ops.rs`, and added V7/V8 as `modal_ops::tests::mechanism_modal_degraded_fields_are_undef_on_the_production_path`,
   `free_vibration_populated_fields_hold_the_solves_values`, `mechanism_modal_populated_fields_hold_the_solves_values` and
   `transient_response_populated_fields_hold_the_solves_values`, through `reify_test_support::field_honesty`.
   `ForcingTimeHistory` has no Rust producer: the `.ri` ctor builds it from caller input, so it has
   no C1′ declaration.)*
   *(Amendment 2026-12-26, task #7102: γ shipped as `reify-audit --pattern PVAC`, opt-in, reading
   task statuses for its owner lane. Its resolutions:
   (i) Discovery reads every `const`/`static` header typed `FieldDispositionDeclaration` or
   `UndeclaredWrite`, path-qualified or not, in the declaration scope PDROP reads: tracked
   `crates/<crate>/src/**/*.rs` outside `crates/reify-audit/`, outside the test paths, and outside
   `#[cfg(test)]` items. The scope does not follow a parent's `#[cfg(test)] mod x;`. Its one
   offender, `crates/reify-stdlib/src/disposition_test_support.rs`, whose inner `mod tests` held
   fixture declarations, now carries `#[cfg(test)]` on that module.
   (ii) Mode (b′) is read from the C1′-2 registry only. An admitted entry is a Low
   `undeclared-write` naming `Structure.field` and `#owner`. An entry whose owner is terminal,
   parked or absent is a High `undeclared-write-unowned`, a kind distinct from (c)'s
   `owner-terminal` / `owner-parked` / `owner-absent`. An entry whose structure now declares the
   field is a High `undeclared-write-stale`. PVAC infers no writes from source text (C3′, D3), so a
   write with no registry entry stays the per-builder `key_set_parity` tests' to catch.
   (iii) The (e) floor has one home, `PvacStats::is_vacuous` (no readable declaration, or no stdlib
   structure). `pvac::check` turns it into a High run-level `scan-vacuous`, the exit path. Every run
   prints a stdout line `reify-audit: PVAC scan: declarations=N producers=N structures=N
   allowlisted=N undeclared-writes=N stdlib-structures=N` (D9's stats-carrying dispatch). The merge
   gate `tests/infra/test_reify_audit_pvac.sh` re-asserts that line on the real tree (declarations,
   producers and stdlib-structures above zero). It also checks one Low line naming `#<owner>` per
   allowlisted field and registry entry. On 2026-12-26 that was 61 declarations, 28 producers, 37
   structures, 61 allowlisted fields and 2 registry entries.
   (iv) D8 is honoured: there is no baseline file, generator or freshness guard. The allowlist is
   the declarations' own `allowlisted` sets, listed as Low `allowlist-entry` findings whether or not
   a census is open. A live `upgrade` cite emits nothing. The gate runs with no statuses, so no
   owner High fires there, and owner liveness is the on-demand `--pattern PVAC` run's.)*
2. ~~Allowlist-as-baseline~~ — **pinned as D8 at decompose** (the allowlist is the baseline; no
   second ratchet file). Removed from the open set because it determines γ's same-diff
   registration obligations (ADV-γ-9).
3. **Whether `topology` becomes a declared `.ri` field** when its populated form arrives, or stays
   an engine-attached extra. The undeclared-write owner's call; C1′-2 accepts either exit.
4. **Discovery convention for producers not using the `u32::MAX` idiom** (registry-backed
   construction of `.ri`-declared result structures, if any exist). **Suggested resolution:** δ's
   sweep measures; if found, either declare them too or pin the idiom as mandatory for result
   producers. Decide in δ.
   **Resolved in δ (#7101):**
   (i) A Rust producer of a `.ri`-declared result structure mints through
   `StructureInstanceData::registry_free`, directly or through a helper that calls it. This is
   pinned as mandatory for result producers: γ #7102's discovery and the C4 parity tests rely on
   it.
   *(Amendment 2026-12-26, task #7105: γ as landed does not rely on the idiom. PVAC reads each
   declaration by its typed `const` / `static` header (OQ1 (3)) and infers no writes from source
   text. The idiom stays mandatory: `tests/infra/test_trampoline_decode_ratchet.py`'s
   result-type-literal rows read a `registry_free(` / `mint_instance(` argument as a result-type
   write, and its `registry-free-literal` row counts the bare literal down.)*
   (ii) The measured constructions outside the idiom, and their status:
   - `modal_ops` `run_transient_response`'s `StructureTypeId(u32::MAX)` literal is the same
     sentinel. #9899 lowers it (trampoline-decode ratchet row `registry-free-literal`).
   - `flexures/common.rs` `make_compliance_record`'s `StructureTypeId(0)` is a ratchet-exempt
     ctor-equivalent until #7867. It is declared under producer `flexure_compliance`.
   - The `trajectory::input_shape` echo, and the `.ri` `input_shape` body fallback, keep their
     caller's identity because they functionally update a caller-minted instance. Both are declared.
   - reify-expr `invoke_solve_elastic_static`'s zero-field `ElasticResult` fallback is a C2′ fake,
     owned by #5961 / #8266 (ratchet `RESULT_TYPE_RESIDUALS`), not a producer to declare.
   - engine_eval / unfold / engine_constraints / reify-eval-instances are the `.ri` constructor
     itself, out of C1′.
   (iii) Conventions. `producer` names the dispatch identity a `.ri` call reaches. For an
   `@optimized` compute target that is the compute-target id, proven registered through
   `compute_dispatch`. For a reify-stdlib eval_builtin or a reify-eval intercept it is the
   builtin's name (`stress_invariants`, `body_mass_props`, `ramp_profile_lower`), proven real
   by a test that runs it through its production entry and checks the instance it writes
   (`reify_stdlib`'s `disposition_test_support::assert_builtin_declaration_holds`). One exception:
   `flexure_compliance`, whose `.ri` body calls `__flexure_compliance_get`, is named for the
   `.ri` fn. A declaration sits beside its builder, in the crate where the producer is dispatched. A structure built in
   reify-stdlib for a reify-eval compute target or intercept is declared beside the reify-eval
   trampoline or intercept. An `Option` field written `none` is *populated* when `none` is the
   producer's true answer (not applicable, or no value exists). When the value exists but is not
   computed, it is a C2′ fake needing an owner (#12265's quintic `vels` / `accels`).

## Gap-fill amendments (2026-10-16)

Rulings from the attended gap-fill sitting, `plans/gap-fill-deliberation-reify-20261016.md` (Leo, 2026-10-16).

- **K5-1** (`§K5-1`): an Error-severity diagnostic implies `ComputeOutcome::Failed`. §7's `degenerate_modal_result` / degenerate-builder row becomes "deleted — error paths return Failed" (amended in place above); its owner is S15 ζ₀ #9287. β #7100's degenerate-builder honest-`Undef` flips leave its scope, and β now depends on S15 ζ #8693 (the single ModalResult/Mode builders its C1′ dispositions attach to). D2 ("loudness from the gate plus honest Undef") is not contradicted: a Failed cell carries no value at all. The row was a 2026-08-31 PRD disposition, not a Leo ruling, and predates S15 C2's single-Failed rule and S16's INV-SF-2 line; no ruling is re-ruled.

