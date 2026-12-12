# Struct-ctor field-type conformance — corpus survey

**Base commit:** `d852f13390e0a6a2eb6ba807dfeefc95b8a76c6c`
**Tool:** `crates/reify-compiler/tests/harness_ctor_conformance_survey.rs`
**Design:** `docs/prds/struct-ctor-field-type-conformance.md` (task β, §8)
**Sites:** 131 in the tracked `.ri` corpus; 257 in inline Rust fixtures
**Corpus:** 1298 members of the `tracked .ri corpus` (enumeration parity floor 100); 3973 snippets extracted from the `inline Rust fixture hosts` (enumeration parity floor 300 hosts)
**`.ri` coverage:** 1280 surveyed, 18 not surveyed, 181 partial

**Drifted corpus members since the anchor:** 7 tracked corpus members — `.ri` files, `.rs` hosts,
or both — differ between the anchor and the commit surveyed, so for those files
the anchor names OLDER bytes than the rows below describe. The list is filtered
to the two corpora, so it names exactly the files whose bytes a row could
describe and no unrelated churn. They are disclosed rather than refused because
they are COMMITTED: each is reachable from the surveyed commit, so a reader can
read back exactly what was swept. (Uncommitted bytes are reachable from no
commit, which is why a dirty tree is refused outright instead — see
`stamp_decision`.)

- `crates/reify-cli/tests/harness_cli/corpus_no_bare_scalar.rs`
- `crates/reify-compiler/tests/harness_ctor_conformance_survey/disposition.rs`
- `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri`
- `tests/prd-gate/fixtures/dcr_material_dimension_silent.ri`
- `tests/prd-gate/fixtures/dcr_reader_ctor_dimension_silent.ri`
- `tests/prd-gate/fixtures/dcr_shaper_frequency_dimension_silent.ri`
- `tests/prd-gate/fixtures/dcr_yield_stress_dimension_silent.ri`

This is a point-in-time **snapshot**, not a freshness-gated golden file. γ will
legitimately invalidate it — that is the point. Its job is to enumerate and size,
once, at the base commit stamped above.

## Provenance

Every row and every count here is **machine-generated — zero hand-derived
entries**. The corpus is `git ls-files -- '*.ri'`; each member is compiled
in-process by the compiler at the commit surveyed (`parse_with_stdlib` →
`compile_with_stdlib`) and every diagnostic carrying one of the seven
ctor-conformance codes becomes one row. The `file:line` comes from the
diagnostic's own label span; `expected`/`found` come from the label message.
Nothing below was typed in by hand, and a column that could not be recovered
renders as `—` rather than as a guess.

Three things to know before reading a row:

- **`line` is the CTOR CALL-SITE line, not the offending argument's line.** α
anchors the label at the `Foo(...)` call's own span (PRD §10 Q1;
`compile_builder/entities_phase.rs`), so a multi-line ctor reports the line of
its opening `Foo(`. The offending argument is named in the `field` column and
sits within that call — e.g.
`examples/trajectory/printer_print_envelope.ri:169` is the `TOTSShaper(` line,
while `velocity_limit: 300.0` is three lines further down.
- **`def` is whatever identifier sits at that anchor, and `def source` says where
it came from.** The recovery reads an identifier followed by `(` — which cannot
by itself tell a `structure def` ctor from a plain function call. A few rows
carry codes that reach this survey from a NON-ctor path (selector composition,
overload resolution), where that identifier is a *function* name. Those are not
left in the actionable group: a recovered name is cross-checked against every
`structure def` declared in the corpus and the stdlib, and a name that does not
resolve is filed under *name recovered, but it is not a known structure def*.
- **A `—` in `def` is explained, not asserted.** The `def source` column carries
the machine-derived reason recovery failed for that specific row (span starts at
a non-identifier, identifier not followed by `(`, span out of range, …), so no
prose here has to guess a cause on a reader's behalf.

The **`disposition` column is γ's RULING**, projected from the site's measured
severity and wording and the three per-site tables (`CTOR_CONFORMANCE_CORPUS_RESIDUAL`
and `CTOR_CONFORMANCE_REJECTION_FIXTURES` in the survey's `disposition` module,
`CTOR_CONFORMANCE_MIGRATION_DEBT` in `reify_test_support::ctor_conformance_debt`)
rather than typed here. It has five states, and they call for five DIFFERENT
actions:

- **`deferred`** names the LIVE task that owns retiring the site, and the reason
migrating it here would destroy something — most of these are committed RED
before-images whose violation IS the fixture's content. Leave them alone.
- **`n/a`** carries a ctor-conformance CODE but names no ctor ARGUMENT, so the
conformance knob is not what emitted it and it is outside the
zero-ctor-conformance-sites signal entirely. Every such row today is a
deliberate REJECTION fixture reached from a NON-ctor path (selector
composition, overload resolution, trait conformance): the rejection IS the
behaviour under test. **Not actionable, and not residual either** — it carries no
owner because it needs none, and reading it as unclaimed work would send you to
delete another PRD’s signal.
- **`intended rejection`** is an in-scope site whose violation IS the
deliverable: a committed rejection fixture that `reify check` is
asserted to REJECT by a probe in
`tests/prd-gate/struct-ctor-conformance-probe-set.json`. It differs from `n/a` on
scope — the knob's ctor-argument walk really is what emitted it — and from
`deferred` on ownership: no task retires it, so it names none. **Leave it alone**;
migrating the site deletes the fixture's own signal and reds that CLI gate.
- **`unattributed`** is an in-scope site claimed by nobody: that is the
actionable state, and after γ the tracked `.ri` corpus holds none.
- **`census`** is every row from the **inline** half — a Reify snippet embedded
in a Rust test fixture — and its host test owns the verdict. δ (#5306) fixed the
inline sites its severity flip exposed and kept the rest as deliberate Error
pins, so a surviving row is one its host test asserts, tolerates, or never
compiles. Rows are listed so the class stays countable and cannot recur
unnoticed on the next severity change. **Do not read a census row as unclaimed
work, and do not read it as waived either** — no waiver table names it, because
the tables key on `.ri` files.

The **`hint` column is ADVISORY**, derived purely from the (expected, found)
type pair. It is **not** a D9 ruling. PRD §4 D9 defines the split between class
(1) *call-site bug* and class (2) *wrong declared field type* as "per-case
judgment … whichever is the actual bug" and assigns it to **γ**. γ has now
ruled, and the ruling is the `disposition` column beside the hint: where the two
disagree, the disposition wins. What β decided mechanically is the `owner`
grouping below.

## Format (PRD §10 Q6)

**Q6 is answered here — grouped by D9 owner class, with a flat
`(file, line, field)`-sorted table inside each group.** Grouping first by owner
makes the FEA do-not-touch partition unmissable for γ, whose actual consumption
question is *which sites may I touch*; a flat table inside each group keeps the
result directly sizable and sortable. Recorded in this artifact header rather
than by editing the PRD's §10, which the sibling α/γ/δ/ζ tasks concurrently read.

## Sites

### FEA — deferred to v0.6 (DO NOT FIX HERE) — 19 site(s)

Per PRD §4 D9, these defs are declared in the FEA stdlib modules: γ may make
**call-site changes ONLY**. Field-type flips remain v0.6-owned
(`docs/prds/v0_6/fea-load-support-selector-migration.md`). **DO NOT FIX the
declared field types here.**

| site | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|
| `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri:86` | PointLoad | ctor call-site anchor | force | Scalar[m·kg·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'force' has type 'Real' but param 'force' requires type 'Scalar[m·kg·s^-2]'; pass a dimensioned Force literal such as `1N` |
| `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri:87` | PressureLoad | ctor call-site anchor | magnitude | Scalar[kg·m^-1·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'magnitude' has type 'Real' but param 'magnitude' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri:89` | BodyForce | ctor call-site anchor | force_density | Scalar[kg·m^-2·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'force_density' has type 'Real' but param 'force_density' requires type 'Scalar[kg·m^-2·s^-2]'; pass a dimensioned ForceDensity literal such as `1kg/m^2/s^2` |
| `tests/prd-gate/fixtures/dcr_yield_stress_dimension_silent.ri:62` | Steel_AISI_1045 | ctor call-site anchor | yield_stress | Scalar[kg·m^-1·s^-2] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'yield_stress' has type 'Scalar[m]' but param 'yield_stress' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/direction_b09_point_load_vector_rejected.ri:10` | PointLoad | ctor call-site anchor | direction | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'Vector3<Int>' but param 'direction' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b21_pressure_direction_string_rejected.ri:9` | PressureLoad | ctor call-site anchor | direction | Enum(PressureDirection) | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'String' but param 'direction' requires type 'Enum(PressureDirection)' |
| `tests/prd-gate/fixtures/fea_region_target_pose_rejected.ri:18` | PressureLoad | ctor call-site anchor | face | FaceSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'face' has type 'Frame3' but param 'face' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `tests/prd-gate/fixtures/fea_region_target_pose_rejected.ri:19` | PointLoad | ctor call-site anchor | point | VertexSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'point' has type 'Frame3' but param 'point' requires selector type 'VertexSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `tests/prd-gate/fixtures/fea_region_target_pose_rejected.ri:20` | FixedSupport | ctor call-site anchor | target | Selector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'target' has type 'Frame3' but param 'target' requires selector type 'Selector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `tests/prd-gate/fixtures/migration_v0_3_load_directions_before.ri:8` | PointLoad | ctor call-site anchor | direction | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'Vector3<Int>' but param 'direction' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_load_directions_before.ri:9` | Gravity | ctor call-site anchor | direction | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'Vector3<Int>' but param 'direction' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_before.ri:6` | PointLoad | ctor call-site anchor | force | Scalar[m·kg·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'force' has type 'Real' but param 'force' requires type 'Scalar[m·kg·s^-2]'; pass a dimensioned Force literal such as `1N` |
| `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_before.ri:7` | PressureLoad | ctor call-site anchor | magnitude | Scalar[kg·m^-1·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'magnitude' has type 'Real' but param 'magnitude' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_before.ri:8` | TractionLoad | ctor call-site anchor | traction | Scalar[kg·m^-1·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'traction' has type 'Real' but param 'traction' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_before.ri:9` | BodyForce | ctor call-site anchor | force_density | Scalar[kg·m^-2·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'force_density' has type 'Real' but param 'force_density' requires type 'Scalar[kg·m^-2·s^-2]'; pass a dimensioned ForceDensity literal such as `1kg/m^2/s^2` |
| `tests/prd-gate/fixtures/migration_v0_3_pressure_direction_before.ri:4` | PressureLoad | ctor call-site anchor | direction | Enum(PressureDirection) | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'String' but param 'direction' requires type 'Enum(PressureDirection)' |
| `tests/prd-gate/fixtures/s15_pressure_direction_unknown.ri:27` | PressureLoad | ctor call-site anchor | direction | Enum(PressureDirection) | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'String' but param 'direction' requires type 'Enum(PressureDirection)' |
| `tests/prd-gate/fixtures/struct_ctor_conformance_pose_at_selector_field.ri:24` | PressureLoad | ctor call-site anchor | face | FaceSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'face' has type 'Frame3' but param 'face' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `tests/prd-gate/fixtures/struct_ctor_conformance_string_at_selector_field.ri:19` | PressureLoad | ctor call-site anchor | face | FaceSelector | String | `ArgTypeMismatch` | Error | selector field given a string — typed ctor such as face(b, "x_max") or vertex(b, "tip") is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'face' has type 'String' but param 'face' requires selector type 'FaceSelector' |

### non-FEA structure def — γ per-case judgment — 40 site(s)

The recovered name IS a `structure def` declared in the corpus or the stdlib,
and it is not FEA-owned. D9's per-case judgment applied here, and **γ has
now ruled every in-scope row in this group** — read the `disposition` column.
A site γ judged a call-site bug was fixed and is simply absent below; a site γ
deferred names the LIVE task that owns retiring it.

That check is against ONE GLOBAL namespace — *some* corpus or stdlib file
declares the name, not necessarily one this row's file can see. See named
limitation 3 below before treating a row here as actionable.

| site | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-cli/tests/fixtures/joint_direction_axis_rejections.ri:24` | Revolute | ctor call-site anchor | axis | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'Vector3<Int>' but param 'axis' requires type 'Direction'; write dir(x, y, z) |
| `crates/reify-cli/tests/fixtures/joint_direction_axis_rejections.ri:28` | Revolute | ctor call-site anchor | axis | Direction | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'String' but param 'axis' requires type 'Direction' |
| `crates/reify-cli/tests/fixtures/quantity_slot_dimensionless_ctor_and_default.ri:15` | Joint | ctor call-site anchor | ctor_axis | Scalar[m] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 'ctor_axis' has quantity 'Int' but param 'ctor_axis' requires quantity 'Scalar[m]' (the compared shape 'Vector3<Int>' is otherwise accepted at 'Vector3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-eval-instances/tests/corpus/evaluator-reads/or-operand-constructor-call-makes-instance.ri:11` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/auto-in-conditional-arm-is-compile-error.ri:4` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/auto-in-constructor-argument-is-holders-unknown.ri:2` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/auto-in-function-body-is-compile-error.ri:2` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/auto-inside-sub-argument-call-owned-by-writer.ri:9` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/two-autos-in-one-expression-two-unknowns.ri:12` | Lo | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/two-autos-in-one-expression-two-unknowns.ri:12` | Hi | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-eval-instances/tests/corpus/unknowns/use-site-auto-borne-through-passed-value.ri:4` | Plate | ctor call-site anchor | t | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 't' has type 'Real' but param 't' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `examples/trajectory/printer_print_envelope.ri:189` | TOTSShaper | ctor call-site anchor | acceleration_limit | Scalar[m·s^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | deferred — owned by #5847: un-migrated examples/ call site that cannot be dimensioned in isolation; waived per-site in CTOR_CONFORMANCE_MIGRATION_DEBT and retired by its owning task's own diff | argument 'acceleration_limit' has type 'Real' but param 'acceleration_limit' requires type 'Scalar[m·s^-2]'; pass a dimensioned Acceleration literal such as `1m/s^2` |
| `examples/trajectory/printer_print_envelope.ri:189` | TOTSShaper | ctor call-site anchor | velocity_limit | Scalar[m·s^-1] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | deferred — owned by #5847: un-migrated examples/ call site that cannot be dimensioned in isolation; waived per-site in CTOR_CONFORMANCE_MIGRATION_DEBT and retired by its owning task's own diff | argument 'velocity_limit' has type 'Real' but param 'velocity_limit' requires type 'Scalar[m·s^-1]'; pass a dimensioned Velocity literal such as `1m/s` |
| `tests/prd-gate/fixtures/coordinate_target_fea_pose_rejected.ri:11` | ProbePointForce | ctor call-site anchor | at | Point3<Scalar[m]> | Frame3 | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'at' has type 'Frame3' but param 'at' requires type 'Point3<Scalar[m]>' |
| `tests/prd-gate/fixtures/dcr_material_dimension_silent.ri:58` | Material | ctor call-site anchor | youngs_modulus | Scalar[kg·m^-1·s^-2] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'youngs_modulus' has type 'Scalar[m]' but param 'youngs_modulus' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/dcr_reader_ctor_dimension_silent.ri:79` | MassProperties | ctor call-site anchor | mass | Scalar[kg] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'mass' has type 'Scalar[m]' but param 'mass' requires type 'Scalar[kg]'; pass a dimensioned Mass literal such as `1kg` |
| `tests/prd-gate/fixtures/dcr_reader_ctor_dimension_silent.ri:80` | ZVShaper | ctor call-site anchor | target_frequency | Scalar[s^-1] | Scalar[rad·s^-1] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'target_frequency' has type 'Scalar[rad·s^-1]' but param 'target_frequency' requires type 'Scalar[s^-1]'; pass a dimensioned Frequency literal |
| `tests/prd-gate/fixtures/dcr_reader_ctor_dimension_silent.ri:82` | AsPrintedOptions | ctor call-site anchor | line_width | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'line_width' has type 'Real' but param 'line_width' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `tests/prd-gate/fixtures/dcr_reader_ctor_dimension_silent.ri:83` | FDMCouponOverride | ctor call-site anchor | ex | Scalar[kg·m^-1·s^-2] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'ex' has type 'Scalar[m]' but param 'ex' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `tests/prd-gate/fixtures/dcr_shaper_frequency_dimension_silent.ri:71` | ZVShaper | ctor call-site anchor | target_frequency | Scalar[s^-1] | Scalar[rad·s^-1] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'target_frequency' has type 'Scalar[rad·s^-1]' but param 'target_frequency' requires type 'Scalar[s^-1]'; pass a dimensioned Frequency literal |
| `tests/prd-gate/fixtures/direction_b06_revolute_axis_rejected.ri:8` | Revolute | ctor call-site anchor | axis | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'Vector3<Int>' but param 'axis' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b06_revolute_axis_rejected.ri:9` | Revolute | ctor call-site anchor | axis | Direction | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'String' but param 'axis' requires type 'Direction' |
| `tests/prd-gate/fixtures/direction_b06_revolute_axis_rejected.ri:10` | Revolute | ctor call-site anchor | axis | Direction | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'Int' but param 'axis' requires type 'Direction' |
| `tests/prd-gate/fixtures/direction_b06_revolute_zero_axis_rejected.ri:8` | Revolute | ctor call-site anchor | axis | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'Vector3<Int>' but param 'axis' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b10_mass_properties_origin_rejected.ri:8` | MassProperties | diagnostic prose | origin | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | E_CTOR_UNKNOWN_FIELD: unknown named argument 'origin' in call to 'MassProperties'; 'MassProperties' has no parameter with that name |
| `tests/prd-gate/fixtures/direction_b22_datum_slots_rejected.ri:18` | FrameHolder | ctor call-site anchor | f | Frame3 | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'f' has type 'String' but param 'f' requires type 'Frame3' |
| `tests/prd-gate/fixtures/direction_b22_datum_slots_rejected.ri:19` | AxisHolder | ctor call-site anchor | a | Axis | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'a' has type 'Int' but param 'a' requires type 'Axis' |
| `tests/prd-gate/fixtures/direction_b22_datum_slots_rejected.ri:20` | PlaneHolder | ctor call-site anchor | p | Plane | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'p' has type 'Vector3<Int>' but param 'p' requires type 'Plane' |
| `tests/prd-gate/fixtures/direction_typing_p1_bad_int.ri:6` | S | ctor call-site anchor | f | Frame3 | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'f' has type 'Int' but param 'f' requires type 'Frame3' |
| `tests/prd-gate/fixtures/direction_typing_p1_bad_str.ri:6` | S | ctor call-site anchor | f | Frame3 | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'f' has type 'String' but param 'f' requires type 'Frame3' |
| `tests/prd-gate/fixtures/migration_v0_2_ctor_field_type_before.ri:6` | Plate | ctor call-site anchor | thickness | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'thickness' has type 'Real' but param 'thickness' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `tests/prd-gate/fixtures/migration_v0_2_ctor_unknown_field_before.ri:6` | Plate | diagnostic prose | thicknes | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | E_CTOR_UNKNOWN_FIELD: unknown named argument 'thicknes' in call to 'Plate'; 'Plate' has no parameter with that name |
| `tests/prd-gate/fixtures/migration_v0_3_frames_before.ri:11` | AnisotropicMaterial | ctor call-site anchor | frame | Frame3 | Point3<Scalar[m]> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'frame' has type 'Point3<Scalar[m]>' but param 'frame' requires type 'Frame3' |
| `tests/prd-gate/fixtures/migration_v0_3_joint_axis_before.ri:4` | Revolute | ctor call-site anchor | axis | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis' has type 'Vector3<Int>' but param 'axis' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_load_directions_before.ri:10` | StepForce | ctor call-site anchor | direction | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'direction' has type 'Vector3<Int>' but param 'direction' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_load_directions_before.ri:11` | FDMProcess | ctor call-site anchor | build_direction | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'build_direction' has type 'Vector3<Int>' but param 'build_direction' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_mass_properties_origin_before.ri:5` | MassProperties | diagnostic prose | origin | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | E_CTOR_UNKNOWN_FIELD: unknown named argument 'origin' in call to 'MassProperties'; 'MassProperties' has no parameter with that name |
| `tests/prd-gate/fixtures/struct_ctor_conformance_int_at_string_field.ri:20` | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `tests/prd-gate/fixtures/struct_ctor_conformance_over_arity.ri:22` | Widget | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | E_CTOR_ARITY: Widget() expects at most 1 argument, got 2 |
| `tests/prd-gate/fixtures/struct_ctor_conformance_unknown_field.ri:23` | Widget | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget'; 'Widget' has no parameter with that name |

### name recovered, but it is not a known structure def — needs manual triage — 66 site(s)

An identifier was recovered at the diagnostic's anchor, but it is not a
`structure def` declared anywhere in the corpus or the stdlib. Recovery reads
an identifier followed by `(`, which cannot distinguish a ctor from a plain
function call, so these are typically FUNCTION names reaching the survey from
a non-ctor path (selector composition, overload resolution) — the `severity`
and `message` columns show which. Held out of the actionable group rather than
sized into it. **Triage manually before touching.**

| site | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-cli/tests/fixtures/joint_direction_axis_rejections.ri:11` | prismatic | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | prismatic: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `crates/reify-cli/tests/fixtures/joint_direction_axis_rejections.ri:15` | revolute | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | revolute: axis argument expects Direction, got String |
| `crates/reify-cli/tests/fixtures/joint_direction_axis_rejections.ri:20` | prb_cantilever_beam | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | prb_cantilever_beam: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:8` | half_space | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | half_space: normal argument expects Direction, got Scalar[m] |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:12` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: end_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:12` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: normal argument expects Direction, got Scalar[rad] |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:12` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: start_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:17` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: direction argument expects Direction, got Int |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:17` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: spacing argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:22` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: direction1 argument expects Direction, got Int |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:22` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: direction2 argument expects Direction, got Int |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:22` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:22` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: spacing2 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri:27` | circular_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | circular_pattern: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-cli/tests/fixtures/relate_metric_unit_compile.ri:16` | angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | angle: metric argument expects Angle, got Scalar[m] |
| `crates/reify-cli/tests/fixtures/sweep_direction_forms_rejections.ri:12` | revolve_full | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | revolve_full: direction argument expects Direction, got Scalar[m] |
| `crates/reify-cli/tests/fixtures/sweep_direction_forms_rejections.ri:16` | extrude_infinite | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | extrude_infinite: direction argument expects Direction, got Int |
| `crates/reify-compiler/tests/fixtures/euler_convention_arg_reject.ri:19` | orient_euler | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_euler: convention argument expects EulerConvention, got String |
| `crates/reify-compiler/tests/fixtures/euler_convention_arg_reject.ri:20` | orient_to_euler | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_to_euler: convention argument expects EulerConvention, got String |
| `crates/reify-eval/tests/fixtures/selectors/bt1_wrong_kind_union.ri:15` | union | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | selector composition kind mismatch: cannot compose FaceSelector and EdgeSelector |
| `crates/reify-eval/tests/fixtures/selectors/bt6_kind_typed_param.ri:24` | needs_face | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | no matching overload for needs_face(EdgeSelector), candidates: needs_face(FaceSelector) -> Int |
| `tests/prd-gate/fixtures/bare_angle_silently_accepted.ri:58` | rotate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/bare_angle_silently_accepted.ri:61` | circular_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | circular_pattern: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/direction_b13_scalar_forms_retired.ri:10` | extrude_infinite | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | extrude_infinite: direction argument expects Direction, got Int |
| `tests/prd-gate/fixtures/direction_b13_scalar_forms_retired.ri:11` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: direction argument expects Direction, got Int |
| `tests/prd-gate/fixtures/direction_b13_scalar_forms_retired.ri:11` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: spacing argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `tests/prd-gate/fixtures/direction_b14_orient_axis_angle_vector_rejected.ri:6` | orient_axis_angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_axis_angle: axis argument expects Direction, got Vector3<Scalar[m]>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b15_faces_by_normal_vector_rejected.ri:7` | faces_by_normal | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | faces_by_normal: dir argument expects Direction, got Vector3<Real>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b19_direction_operator_errors.ri:9` | magnitude | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | magnitude: undefined for argument types (Direction); write vector(d) |
| `tests/prd-gate/fixtures/direction_b19_direction_operator_errors.ri:10` | dot | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | dot: undefined for argument types (Direction, Vector3<Real>); write vector(d) |
| `tests/prd-gate/fixtures/direction_b23_frame_at_vector_rejected.ri:7` | frame_at | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | frame_at: x argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b23_frame_at_vector_rejected.ri:7` | frame_at | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | frame_at: z argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b25_angle_vector_rejected.ri:9` | angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | angle: a argument expects Direction, got Vector3<Real>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/direction_b25_angle_vector_rejected.ri:9` | angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | angle: b argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_2_geometry_length_unit_before.ri:2` | sphere | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | sphere: radius argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:2` | orient_axis_angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_axis_angle: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:3` | orient_look_at | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_look_at: forward argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:3` | orient_look_at | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_look_at: up argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:4` | orient_basis | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_basis: x_axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:4` | orient_basis | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_basis: y_axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_orientation_before.ri:4` | orient_basis | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | orient_basis: z_axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:3` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: direction argument expects Direction, got Int |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:3` | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern: spacing argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:4` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: direction1 argument expects Direction, got Int |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:4` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: direction2 argument expects Direction, got Int |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:4` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:4` | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | linear_pattern_2d: spacing2 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:5` | circular_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | circular_pattern: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:6` | half_space | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | half_space: normal argument expects Direction, got Scalar[m] |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:7` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: end_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:7` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: normal argument expects Direction, got Scalar[rad] |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri:7` | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | arc: start_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:3` | faces_by_normal | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | faces_by_normal: dir argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:4` | faces_perpendicular_to | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | faces_perpendicular_to: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:5` | edges_parallel_to | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | edges_parallel_to: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:6` | edges_perpendicular_to | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | edges_perpendicular_to: axis argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:9` | angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | angle: a argument expects Direction, got Vector3<Real>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri:9` | angle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | angle: b argument expects Direction, got Vector3<Int>; write dir(x, y, z) |
| `tests/prd-gate/fixtures/migration_v0_3_sweeps_before.ri:4` | revolve_full | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | revolve_full: direction argument expects Direction, got Scalar[m] |
| `tests/prd-gate/fixtures/migration_v0_3_sweeps_before.ri:5` | extrude_infinite | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | extrude_infinite: direction argument expects Direction, got Int |
| `tests/prd-gate/fixtures/migration_v0_3_sweeps_before.ri:6` | extrude_infinite | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | extrude_infinite: direction argument expects Direction, got Int |
| `tests/prd-gate/fixtures/migration_v0_3_transforms_before.ri:4` | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | rotate_around: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `tests/prd-gate/fixtures/migration_v0_3_transforms_before.ri:4` | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | rotate_around: axis argument expects Direction, got Scalar[m] |
| `tests/prd-gate/fixtures/s8_geometry_ctor_conformance_inline.ri:16` | box | ctor call-site anchor | len | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | deferred — owned by #8898: S8 leaf η's §5 row 9 before-image (docs/prds/v0_6/builtin-registry-migration-and-interception-classifier.md); "fixing" the call site deletes η's recorded pre-state | argument 'len' has type 'Real' but param 'len' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `tests/prd-gate/fixtures/s8_geometry_ctor_conformance_inline.ri:16` | box | ctor call-site anchor | name | String | Real | `ArgTypeMismatch` | Error | string field given a non-string literal | deferred — owned by #8898: S8 leaf η's §5 row 9 before-image (docs/prds/v0_6/builtin-registry-migration-and-interception-classifier.md); "fixing" the call site deletes η's recorded pre-state | argument 'name' has type 'Real' but param 'name' requires type 'String' |
| `tests/prd-gate/fixtures/s8_geometry_ctor_conformance_inline.ri:16` | box | ctor call-site anchor | origin | Point3<Scalar[m]> | Real | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | deferred — owned by #8898: S8 leaf η's §5 row 9 before-image (docs/prds/v0_6/builtin-registry-migration-and-interception-classifier.md); "fixing" the call site deletes η's recorded pre-state | argument 'origin' has type 'Real' but param 'origin' requires type 'Point3<Scalar[m]>' |

### unattributed def — needs manual triage — 6 site(s)

No def name could be attributed. The `def source` column gives the
machine-derived reason PER ROW rather than asserting one cause for the group:
known shapes that land here include the sub `=` per-arg anchor and param
default-initializer checks, both of which anchor the label somewhere other
than a `Def(` call site. Deliberately its own group: folding an
unattributable site into the touchable pile is the one classification error
with a real cost. **Triage manually before touching.**

| site | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-cli/tests/fixtures/joint_dof_gate_non_kind.ri:6` | — | unrecovered: identifier not followed by `(` | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | joint `j` DOF `foo`: type `Axis` is not a valid joint DOF kind (expected Angle, Length, or Orientation) |
| `crates/reify-cli/tests/fixtures/quantity_slot_dimensionless_ctor_and_default.ri:11` | — | unrecovered: identifier not followed by `(` | default_axis | Scalar[m] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | unattributed — actionable | argument 'default_axis' has quantity 'Int' but param 'default_axis' requires quantity 'Scalar[m]' (the compared shape 'Vector3<Int>' is otherwise accepted at 'Vector3<Scalar[m]>'; only the quantity slot disagrees) |
| `tests/prd-gate/fixtures/direction_b08_direction_default_rejected.ri:6` | — | unrecovered: identifier not followed by `(` | d | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'd' has type 'Vector3<Int>' but param 'd' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/gicb_gamma_free_fn_arg_conformance_control.ri:10` | — | unrecovered: identifier not followed by `(` | other | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | type 'Foam' does not conform to trait 'Rigid' required by param 'other' |
| `tests/prd-gate/fixtures/migration_v0_3_direction_default_before.ri:2` | — | unrecovered: identifier not followed by `(` | axis_dir | Direction | Vector3<Int> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | intended rejection — this fixture's violation is the signal: nothing to retire | argument 'axis_dir' has type 'Vector3<Int>' but param 'axis_dir' requires type 'Direction'; write dir(x, y, z) |
| `tests/prd-gate/fixtures/raw_lambda_material_field_rejected.ri:27` | — | unrecovered: identifier not followed by `(` | material | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | n/a — names no ctor argument, outside the ctor-conformance signal: nothing to retire | type 'Field<<error>, AnisotropicMaterial>' does not conform to trait 'ConstitutiveLaw' required by param 'material' |

## Inline Rust fixtures

Reify snippets embedded in Rust test sources as raw-string literals, swept by
the SAME pipeline as the tracked `.ri` corpus above. A row's `site` cell is the
HOST `.rs` position to open; the `snippet line` cell locates the declaration
inside the literal.

Every row here carries the `census` disposition: its host test owns the
verdict, and the rows are enumerated rather than ruled on so the class stays
countable and cannot recur unnoticed on the next severity change.

### FEA — deferred to v0.6 (DO NOT FIX HERE) — 12 site(s)

| site | snippet line | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:310` | 2 | LoadCase | ctor call-site anchor | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Load' required by param 'loads' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:310` | 2 | LoadCase | ctor call-site anchor | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Load' required by param 'loads' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:310` | 2 | LoadCase | ctor call-site anchor | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Load' required by param 'loads' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:347` | 3 | LoadCase | ctor call-site anchor | supports | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Support' required by param 'supports' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:347` | 3 | LoadCase | ctor call-site anchor | supports | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Support' required by param 'supports' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:347` | 3 | LoadCase | ctor call-site anchor | supports | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Int' does not conform to trait 'Support' required by param 'supports' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/multi_load_case_stdlib_tests.rs:383` | 2 | LoadCase | ctor call-site anchor | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'FixedSupport' does not conform to trait 'Load' required by param 'loads' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:492` | 5 | PressureLoad | ctor call-site anchor | face | FaceSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'face' has type 'Frame3' but param 'face' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:6070` | 5 | PressureLoad | ctor call-site anchor | face | FaceSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'face' has type 'Frame3' but param 'face' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:6084` | 4 | PressureLoad | ctor call-site anchor | face | FaceSelector | String | `ArgTypeMismatch` | Error | selector field given a string — typed ctor such as face(b, "x_max") or vertex(b, "tip") is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'face' has type 'String' but param 'face' requires selector type 'FaceSelector' |
| `crates/reify-eval/tests/pressure_load.rs:167` | 2 | PressureLoad | ctor call-site anchor | direction | Enum(PressureDirection) | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'direction' has type 'String' but param 'direction' requires type 'Enum(PressureDirection)' |
| `crates/reify-eval/tests/structure_instance_e2e.rs:315` | 7 | PointLoad | ctor call-site anchor | mat | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'PointLoad' does not conform to trait 'ElasticMaterial' required by param 'mat' |

### non-FEA structure def — γ per-case judgment — 123 site(s)

| site | snippet line | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:172` | 4 | Plain | ctor call-site anchor | m | Material | Plain | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'm' has type 'Plain' but param 'm' requires structure type 'Material' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:563` | 2 | RayleighDamping | ctor call-site anchor | alpha | Scalar[s^-1] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'alpha' has type 'Real' but param 'alpha' requires type 'Scalar[s^-1]'; pass a dimensioned Frequency literal |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:563` | 2 | RayleighDamping | ctor call-site anchor | beta | Scalar[s] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'beta' has type 'Real' but param 'beta' requires type 'Scalar[s]'; pass a dimensioned Time literal such as `1s` |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:639` | 2 | RayleighDamping | ctor call-site anchor | alpha | Scalar[s^-1] | Scalar[s] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'alpha' has type 'Scalar[s]' but param 'alpha' requires type 'Scalar[s^-1]'; pass a dimensioned Frequency literal |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:639` | 2 | RayleighDamping | ctor call-site anchor | beta | Scalar[s] | Scalar[s^-1] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'beta' has type 'Scalar[s^-1]' but param 'beta' requires type 'Scalar[s]'; pass a dimensioned Time literal such as `1s` |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2430` | 12 | ForcingTimeHistory | ctor call-site anchor | part | Part | String | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'part' has type 'String' but param 'part' requires structure type 'Part' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2623` | 2 | StepForce | ctor call-site anchor | at | Selector | Real | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'at' has type 'Real' but param 'at' requires selector type 'Selector' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2665` | 2 | StepForce | ctor call-site anchor | at | Selector | String | `ArgTypeMismatch` | Error | selector field given a string — typed ctor such as face(b, "x_max") or vertex(b, "tip") is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'at' has type 'String' but param 'at' requires selector type 'Selector' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2707` | 2 | StepForce | ctor call-site anchor | at | Selector | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'at' has type 'Int' but param 'at' requires selector type 'Selector' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2750` | 3 | StepForce | ctor call-site anchor | at | Selector | Real | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'at' has type 'Real' but param 'at' requires selector type 'Selector' |
| `crates/reify-compiler/tests/harness_physical_modeling/vec3_type_tests.rs:311` | 5 | AxisHolder | ctor call-site anchor | axis | Vector3<Scalar[m]> | Real | `TypeNotConformingToVector` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'axis' has type 'Real' but param 'axis' requires vector type 'Vector3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:112` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:329` | 5 | Holder | ctor call-site anchor | mat | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'mat' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:379` | 5 | Holder | ctor call-site anchor | loc | FaceSelector | EdgeSelector | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'loc' has selector kind 'EdgeSelector' but param 'loc' requires selector kind 'FaceSelector' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:427` | 4 | Holder | ctor call-site anchor | loc | FaceSelector | String | `ArgTypeMismatch` | Error | selector field given a string — typed ctor such as face(b, "x_max") or vertex(b, "tip") is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'loc' has type 'String' but param 'loc' requires selector type 'FaceSelector' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:530` | 5 | Holder | ctor call-site anchor | loc | FaceSelector | Frame3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'loc' has type 'Frame3' but param 'loc' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:565` | 5 | Holder | ctor call-site anchor | loc | FaceSelector | Transform3 | `ArgTypeMismatch` | Error | selector field given a coordinate pose — a pose locates a datum, it does not name a region target | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'loc' has type 'Transform3' but param 'loc' requires selector type 'FaceSelector'; a coordinate pose is not a region target; select a face/edge/vertex instead |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:716` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:733` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:733` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:743` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:743` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:752` | 6 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:761` | 5 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:769` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:775` | 3 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:850` | 3 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1570` | 3 | W | ctor call-site anchor | origin | Point3<Scalar[m]> | Scalar<Q> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has type 'Scalar<Q>' but param 'origin' requires type 'Point3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1619` | 4 | Anchor | ctor call-site anchor | origin | Point3<Scalar[m]> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has type 'String' but param 'origin' requires type 'Point3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1657` | 4 | Anchor | ctor call-site anchor | origin | Point3<Scalar[m]> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has type 'String' but param 'origin' requires type 'Point3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1711` | 4 | Body | ctor call-site anchor | inertia | Matrix3x3<Scalar[m^2·kg]> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertia' has type 'String' but param 'inertia' requires type 'Matrix3x3<Scalar[m^2·kg]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1728` | 4 | Body | ctor call-site anchor | inertia | Matrix3x3<Scalar[m^2·kg]> | List<String> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertia' has type 'List<String>' but param 'inertia' requires type 'Matrix3x3<Scalar[m^2·kg]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1756` | 4 | Body | ctor call-site anchor | inertias | Matrix3x3<Scalar[m^2·kg]> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertias' has type 'String' but param 'inertias' requires type 'Matrix3x3<Scalar[m^2·kg]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1778` | 4 | Body | ctor call-site anchor | stress | Tensor2x3<Scalar[kg·m^-1·s^-2]> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'stress' has type 'String' but param 'stress' requires type 'Tensor2x3<Scalar[kg·m^-1·s^-2]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1835` | 4 | Body | ctor call-site anchor | inertia | Matrix3x3<Scalar[m^2·kg]> | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertia' has type 'Int' but param 'inertia' requires type 'Matrix3x3<Scalar[m^2·kg]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1852` | 4 | Body | ctor call-site anchor | inertia | Matrix3x3<Scalar[m^2·kg]> | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertia' has type 'Scalar[kg]' but param 'inertia' requires type 'Matrix3x3<Scalar[m^2·kg]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1869` | 4 | Body | ctor call-site anchor | stress | Tensor2x3<Scalar[kg·m^-1·s^-2]> | Scalar[kg·m^-1·s^-2] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'stress' has type 'Scalar[kg·m^-1·s^-2]' but param 'stress' requires type 'Tensor2x3<Scalar[kg·m^-1·s^-2]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1909` | 4 | Holder | ctor call-site anchor | t | Scalar[m] | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 't' has quantity 'Scalar[kg]' but param 't' requires quantity 'Scalar[m]' (the compared shape 'Scalar[kg]' is otherwise accepted at 'Tensor0x3<Scalar[m]>'; only the quantity slot disagrees); pass a dimensioned Length literal such as `1m` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1936` | 3 | W | ctor call-site anchor | m | Matrix3x3<Scalar[m]> | Scalar<Q> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'm' has type 'Scalar<Q>' but param 'm' requires type 'Matrix3x3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2025` | 4 | Holder | ctor call-site anchor | mode_shape | Field<Point3<Scalar[m]>, Vector3<Scalar[m]>> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'mode_shape' has type 'String' but param 'mode_shape' requires type 'Field<Point3<Scalar[m]>, Vector3<Scalar[m]>>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2046` | 4 | Holder | ctor call-site anchor | modes | Field<Point3<Scalar[m]>, Vector3<Scalar[m]>> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'modes' has type 'String' but param 'modes' requires type 'Field<Point3<Scalar[m]>, Vector3<Scalar[m]>>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2329` | 3 | W | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2334` | 3 | W | ctor call-site anchor | flag | Bool | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'flag' has type 'String' but param 'flag' requires type 'Bool' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2339` | 3 | W | ctor call-site anchor | n | Int | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'n' has type 'String' but param 'n' requires type 'Int' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2344` | 3 | W | ctor call-site anchor | mag | Real | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'mag' has type 'String' but param 'mag' requires type 'Real' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2454` | 3 | W | ctor call-site anchor | p | Scalar[kg·m^-1·s^-2] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'p' has type 'Scalar[m]' but param 'p' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2459` | 3 | W | ctor call-site anchor | p | Scalar[m·s^-1] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'p' has type 'Real' but param 'p' requires type 'Scalar[m·s^-1]'; pass a dimensioned Velocity literal such as `1m/s` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2464` | 3 | W | ctor call-site anchor | p | Scalar[m·s^-1] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'p' has type 'Int' but param 'p' requires type 'Scalar[m·s^-1]'; pass a dimensioned Velocity literal such as `1m/s` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2469` | 3 | W | ctor call-site anchor | d | Scalar[kg·m^-3] | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'd' has type 'String' but param 'd' requires type 'Scalar[kg·m^-3]'; pass a dimensioned Density literal such as `1kg/m^3` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2474` | 3 | W | ctor call-site anchor | d | Scalar[kg·m^-3] | Bool | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'd' has type 'Bool' but param 'd' requires type 'Scalar[kg·m^-3]'; pass a dimensioned Density literal such as `1kg/m^3` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2536` | 7 | Steel | ctor call-site anchor | density | Scalar[kg·m^-3] | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'density' has type 'String' but param 'density' requires type 'Scalar[kg·m^-3]'; pass a dimensioned Density literal such as `1kg/m^3` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2536` | 7 | Steel | ctor call-site anchor | youngs_modulus | Scalar[kg·m^-1·s^-2] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'youngs_modulus' has type 'Scalar[m]' but param 'youngs_modulus' requires type 'Scalar[kg·m^-1·s^-2]'; pass a dimensioned Pressure literal such as `1Pa` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2976` | 3 | W | ctor call-site anchor | label | String | Scalar<Q> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Scalar<Q>' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2981` | 3 | W | ctor call-site anchor | flag | Bool | Scalar<Q> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'flag' has type 'Scalar<Q>' but param 'flag' requires type 'Bool' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2986` | 3 | W | ctor call-site anchor | len | Scalar[m] | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'len' has type 'Scalar[kg]' but param 'len' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2991` | 3 | W | ctor call-site anchor | len | Scalar[m] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'len' has type 'Int' but param 'len' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3108` | 4 | Joint | ctor call-site anchor | axis | Scalar[m] | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'axis' has quantity 'Scalar[kg]' but param 'axis' requires quantity 'Scalar[m]' (the compared shape 'Vector3<Scalar[kg]>' is otherwise accepted at 'Vector3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3136` | 4 | Joint | ctor call-site anchor | axis | Scalar[m] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'axis' has quantity 'Int' but param 'axis' requires quantity 'Scalar[m]' (the compared shape 'Vector3<Int>' is otherwise accepted at 'Vector3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3199` | 4 | Frame | ctor call-site anchor | dir | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'dir' has quantity 'Scalar[m]' but param 'dir' requires quantity 'Real' (the compared shape 'Vector3<Scalar[m]>' is otherwise accepted at 'Vector3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3382` | 4 | Frame | ctor call-site anchor | dir | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'dir' has quantity 'Scalar[m]' but param 'dir' requires quantity 'Real' (the compared shape 'Vector3<Scalar[m]>' is otherwise accepted at 'Vector3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3412` | 4 | Joint | ctor call-site anchor | axis | Vector3<Scalar[m]> | Vector2<Scalar[m]> | `TypeNotConformingToVector` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'axis' has type 'Vector2<Scalar[m]>' but param 'axis' requires vector type 'Vector3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3477` | 4 | Origin | ctor call-site anchor | origin | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has quantity 'Scalar[m]' but param 'origin' requires quantity 'Real' (the compared shape 'Point3<Scalar[m]>' is otherwise accepted at 'Point3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3484` | 4 | Origin | ctor call-site anchor | origin | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has quantity 'Scalar[m]' but param 'origin' requires quantity 'Real' (the compared shape 'Point3<Scalar[m]>' is otherwise accepted at 'Point3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3568` | 4 | Bead | ctor call-site anchor | centerline | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'centerline' has quantity 'Scalar[m]' but param 'centerline' requires quantity 'Real' (the compared shape 'Point3<Scalar[m]>' is otherwise accepted at 'Point3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3633` | 4 | Anchor | ctor call-site anchor | origin | Scalar[m] | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has quantity 'Scalar[kg]' but param 'origin' requires quantity 'Scalar[m]' (the compared shape 'Point3<Scalar[kg]>' is otherwise accepted at 'Point3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3693` | 5 | Anchor | ctor call-site anchor | origin | Scalar[m] | Scalar[kg] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has quantity 'Scalar[kg]' but param 'origin' requires quantity 'Scalar[m]' (the compared shape 'Point3<Scalar[kg]>' is otherwise accepted at 'Point3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3746` | 4 | Anchor | ctor call-site anchor | origin | Scalar[m] | Int | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has quantity 'Int' but param 'origin' requires quantity 'Scalar[m]' (the compared shape 'Point3<Int>' is otherwise accepted at 'Point3<Scalar[m]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3778` | 4 | Anchor | ctor call-site anchor | origin | Point3<Scalar[m]> | Point2<Scalar[m]> | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has type 'Point2<Scalar[m]>' but param 'origin' requires type 'Point3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3847` | 4 | Joint | ctor call-site anchor | axis | Vector3<Scalar[m]> | String | `TypeNotConformingToVector` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'axis' has type 'String' but param 'axis' requires vector type 'Vector3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3886` | 4 | Body | ctor call-site anchor | inertia | Scalar[m^2·kg] | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'inertia' has quantity 'Scalar[m]' but param 'inertia' requires quantity 'Scalar[m^2·kg]' (the compared shape 'Tensor2x3<Scalar[m]>' is otherwise accepted at 'Matrix3x3<Scalar[m^2·kg]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3933` | 4 | Jacobian | ctor call-site anchor | jac | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'jac' has quantity 'Scalar[m]' but param 'jac' requires quantity 'Real' (the compared shape 'Tensor2x3<Scalar[m]>' is otherwise accepted at 'Matrix3x3<Real>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:3994` | 4 | Compliance | ctor call-site anchor | k | Scalar[m^2·kg·s^-2·rad^-2] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'k' has quantity 'Real' but param 'k' requires quantity 'Scalar[m^2·kg·s^-2·rad^-2]' (the compared shape 'Tensor2x2<Real>' is otherwise accepted at 'Matrix2x2<Scalar[m^2·kg·s^-2·rad^-2]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4036` | 4 | Compliance | ctor call-site anchor | k | Scalar[m^2·kg·s^-2·rad^-2] | Scalar[kg·s^-2] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'k' has quantity 'Scalar[kg·s^-2]' but param 'k' requires quantity 'Scalar[m^2·kg·s^-2·rad^-2]' (the compared shape 'Tensor2x2<Scalar[kg·s^-2]>' is otherwise accepted at 'Matrix2x2<Scalar[m^2·kg·s^-2·rad^-2]>'; only the quantity slot disagrees) |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4121` | 4 | Widget11 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4211` | 4 | Widget11 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4211` | 4 | Widget11 | diagnostic prose | lable2 | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'lable2' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4378` | 4 | Widget12 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget12() expects at most 1 argument, got 2 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4472` | 4 | Widget12 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget12() expects at most 1 argument, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4508` | 4 | W0 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: W0() expects at most 0 arguments, got 1 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4537` | 4 | Widget12 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget12() expects at most 1 argument, got 2 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4656` | 3 | Widget11 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4680` | 5 | Widget11 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4709` | 3 | Widget12 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget12() expects at most 1 argument, got 2 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4729` | 4 | Widget13 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget13() expects at most 1 argument, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4729` | 4 | Widget13 | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4729` | 4 | Widget13 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget13'; 'Widget13' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4803` | 4 | Widget14 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget14'; 'Widget14' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4845` | 4 | Widget15 | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget15() expects at most 1 argument, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4845` | 4 | Widget15 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget15'; 'Widget15' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4893` | 4 | Widget11 | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget11'; 'Widget11' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5072` | 7 | WidgetAutoTypo | diagnostic prose | zz | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'zz' in call to 'WidgetAutoTypo'; 'WidgetAutoTypo' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5212` | 7 | WidgetAutoSurplus | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: WidgetAutoSurplus() expects at most 2 arguments, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5326` | 6 | WLet | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: WLet() expects at most 0 arguments, got 1 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5361` | 7 | WLetParam | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: WLetParam() expects at most 1 argument, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5396` | 8 | WMixed | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: WMixed() expects at most 2 arguments, got 3 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5458` | 6 | WPrivAuto | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: WPrivAuto() expects at most 0 arguments, got 1 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5539` | 7 | WLetMember | diagnostic prose | k | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'k' in call to 'WLetMember'; 'WLetMember' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5549` | 7 | WAuxLet | diagnostic prose | k | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'k' in call to 'WAuxLet'; 'WAuxLet' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5559` | 7 | WPubLet | diagnostic prose | k | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'k' in call to 'WPubLet'; 'WPubLet' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5569` | 7 | WGeomLet | diagnostic prose | g | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'g' in call to 'WGeomLet'; 'WGeomLet' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5580` | 8 | WSubMember | diagnostic prose | inner | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'inner' in call to 'WSubMember'; 'WSubMember' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5643` | 4 | WRepeat | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'WRepeat'; 'WRepeat' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5643` | 4 | WRepeat | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'WRepeat'; 'WRepeat' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5917` | 2 | RayleighDamping | diagnostic prose | bta | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'bta' in call to 'RayleighDamping'; 'RayleighDamping' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:6077` | 4 | Widget | ctor call-site anchor | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:6091` | 4 | Widget | diagnostic prose | labl | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'labl' in call to 'Widget'; 'Widget' has no parameter with that name |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:6098` | 4 | Widget | diagnostic prose | — | — | — | `CtorArity` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_ARITY: Widget() expects at most 1 argument, got 2 |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_spec_table_tests.rs:68` | 5 | G | ctor call-site anchor | geoms | List<Geometry> | FaceSelector | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'FaceSelector' does not match wrapper shape required by param 'geoms' (expected 'List<Geometry>') |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_spec_table_tests.rs:130` | 6 | K | ctor call-site anchor | face | FaceSelector | Selector | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'face' has selector kind 'Selector' but param 'face' requires selector kind 'FaceSelector' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_spec_table_tests.rs:173` | 6 | W | ctor call-site anchor | b | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'b' has type 'Int' but param 'b' requires type 'String' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:314` | 4 | NotAMaterial | ctor call-site anchor | m | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'm' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:425` | 6 | Rigid | ctor call-site anchor | m | Material | Rigid | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'm' has type 'Rigid' but param 'm' requires structure type 'Material' |
| `crates/reify-compiler/tests/harness_type_checking/unresolved_function_tests.rs:849` | 2 | Widget | diagnostic prose | w | — | — | `CtorUnknownField` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | E_CTOR_UNKNOWN_FIELD: unknown named argument 'w' in call to 'Widget'; 'Widget' has no parameter with that name |
| `crates/reify-eval-fea-tests/tests/r3b_modal_selector_displacement.rs:692` | 2 | RayleighDamping | ctor call-site anchor | alpha | Scalar[s^-1] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'alpha' has type 'Real' but param 'alpha' requires type 'Scalar[s^-1]'; pass a dimensioned Frequency literal |
| `crates/reify-eval-fea-tests/tests/r3b_modal_selector_displacement.rs:692` | 2 | RayleighDamping | ctor call-site anchor | beta | Scalar[s] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'beta' has type 'Real' but param 'beta' requires type 'Scalar[s]'; pass a dimensioned Time literal such as `1s` |
| `crates/reify-eval/tests/harness_dynamics/trajectory_gcode_dialect_eval.rs:195` | 7 | NotADialect | ctor call-site anchor | d | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotADialect' does not conform to trait 'GcodeDialect' required by param 'd' |
| `crates/reify-eval/tests/pinned_support.rs:206` | 8 | NotASupport | ctor call-site anchor | sup | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotASupport' does not conform to trait 'Support' required by param 'sup' |
| `crates/reify-eval/tests/pressure_load.rs:280` | 8 | NotALoad | ctor call-site anchor | load | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotALoad' does not conform to trait 'Load' required by param 'load' |

### name recovered, but it is not a known structure def — needs manual triage — 80 site(s)

| site | snippet line | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:81` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:81` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:81` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:93` | 4 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:215` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:215` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:215` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:525` | 5 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: direction1 argument expects Direction, got Int |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:525` | 5 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: direction2 argument expects Direction, got Int |
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:525` | 5 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/src/expr.rs:10885` | 5 | takes_face | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | no matching overload for takes_face(EdgeSelector), candidates: takes_face(FaceSelector) -> Real |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:291` | 3 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: direction1 argument expects Direction, got Int |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:291` | 3 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: direction2 argument expects Direction, got Int |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:291` | 3 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1732` | 3 | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate_around: axis argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1786` | 3 | rotate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1786` | 3 | rotate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate: axis argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1836` | 3 | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate_around: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1836` | 3 | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate_around: axis argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_binding_selector_coercion_tests.rs:143` | 5 | needs_face | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | no matching overload for needs_face(EdgeSelector), candidates: needs_face(FaceSelector) -> Int |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/selector_composition_tests.rs:15` | 3 | union | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | selector composition kind mismatch: cannot compose FaceSelector and EdgeSelector |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/selector_composition_tests.rs:23` | 3 | intersect | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | selector composition kind mismatch: cannot compose FaceSelector and EdgeSelector |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/selector_composition_tests.rs:31` | 3 | difference | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | selector composition kind mismatch: cannot compose FaceSelector and EdgeSelector |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/selector_composition_tests.rs:463` | 5 | difference | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | selector `difference` requires exactly 2 operands, got 3 |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/selector_composition_tests.rs:749` | 3 | union | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | selector composition kind mismatch: cannot compose VertexSelector and FaceSelector |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:122` | 2 | circular_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | circular_pattern: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:168` | 2 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: direction1 argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:426` | 2 | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate_around: angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:426` | 2 | rotate_around | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate_around: axis argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:455` | 2 | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | arc: start_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:413` | 3 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:413` | 3 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:413` | 3 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:443` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:443` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:443` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:850` | 5 | intersection | ctor call-site anchor | g | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | geometry argument 'g' does not conform to trait 'Connected' |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1768` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dx argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1768` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dy argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1768` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dz argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1864` | 2 | extrude | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | extrude: distance argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_langcore/type_hygiene_integration_gate.rs:208` | 3 | moment_of_inertia | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | moment_of_inertia: density argument expects Density, got Real; pass a dimensioned Density literal such as `7850kg/m^3` |
| `crates/reify-compiler/tests/harness_physical_modeling/half_space_compile_tests.rs:77` | 2 | half_space | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | half_space: normal argument expects Direction, got Scalar[m] |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:160` | 2 | generate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | generate: n argument expects Int, got Scalar[m] |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:182` | 2 | generate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | generate: n argument expects Int, got Real |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:743` | 4 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Widget; pass a dimensioned length such as `5mm` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_spec_table_tests.rs:69` | 6 | face | ctor call-site anchor | geoms | List<Geometry> | FaceSelector | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'FaceSelector' does not match wrapper shape required by param 'geoms' (expected 'List<Geometry>') |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:538` | 4 | some | ctor call-site anchor | m | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'm' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1595` | 8 | some | ctor call-site anchor | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:546` | 2 | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | arc: end_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:546` | 2 | arc | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | arc: start_angle argument expects Angle, got Scalar[m]; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-eval/tests/harness_cache/unified_dag_geometry_executors.rs:916` | 6 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Real; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_corpus_gates/units_length_corpus_end_state.rs:428` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_corpus_gates/units_length_corpus_end_state.rs:428` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_corpus_gates/units_length_corpus_end_state.rs:428` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/geometry_length_args_units_e2e.rs:140` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dx argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/geometry_length_args_units_e2e.rs:140` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dy argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/geometry_length_args_units_e2e.rs:140` | 2 | translate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | translate: dz argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:173` | 2 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:263` | 2 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:347` | 2 | chamfer | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | chamfer: distance argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:429` | 3 | chamfer_asymmetric | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | chamfer_asymmetric: d1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:429` | 3 | chamfer_asymmetric | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | chamfer_asymmetric: d2 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs:558` | 2 | extrude | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | extrude: distance argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:154` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:154` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:154` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:233` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:233` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_y argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:233` | 2 | box | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | box: size_z argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs:253` | 2 | circle | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | circle: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/pattern_spacing_units_e2e.rs:72` | 2 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/pattern_spacing_units_e2e.rs:72` | 2 | linear_pattern_2d | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern_2d: spacing2 argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/pattern_spacing_units_e2e.rs:140` | 2 | linear_pattern | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | linear_pattern: spacing argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-eval/tests/region_resolution_boundary.rs:757` | 4 | needs_face | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | no matching overload for needs_face(EdgeSelector), candidates: needs_face(FaceSelector) -> Int |
| `crates/reify-eval/tests/region_resolution_boundary.rs:771` | 4 | needs_face | ctor call-site anchor | — | — | — | `SelectorKindMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | no matching overload for needs_face(BodySelector), candidates: needs_face(FaceSelector) -> Int |
| `crates/reify-eval/tests/rotate_e2e.rs:233` | 2 | rotate | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | rotate: angle argument expects Angle, got Real; pass a dimensioned angle such as `45deg` or `1.5rad` |
| `crates/reify-eval/tests/type_hygiene_integration_gate.rs:310` | 3 | moment_of_inertia | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | moment_of_inertia: density argument expects Density, got Real; pass a dimensioned Density literal such as `7850kg/m^3` |
| `crates/reify-test-support/src/helpers.rs:2182` | 2 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |
| `crates/reify-test-support/src/helpers.rs:2193` | 2 | fillet | ctor call-site anchor | — | — | — | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | fillet: radius argument expects Length, got Int; pass a dimensioned length such as `5mm` |

### unattributed def — needs manual triage — 42 site(s)

| site | snippet line | def | def source | field | expected | found | code | severity | hint (advisory) | disposition (γ ruling) | message |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:208` | 6 | — | unrecovered: identifier not followed by `(` | m | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Electrical' does not conform to trait 'Mechanical' required by param 'm' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:246` | 5 | — | unrecovered: identifier not followed by `(` | m | Material | Scalar[m] | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'm' has type 'Scalar[m]' but param 'm' requires structure type 'Material' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:171` | 4 | — | unrecovered: identifier not followed by `(` | p.fluid_type | Real | Enum(FluidType) | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'p.fluid_type' has type 'Enum(FluidType)' but param 'p.fluid_type' requires type 'Real' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:196` | 3 | — | unrecovered: identifier not followed by `(` | c | Real | Enum(Color) | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'c' has type 'Enum(Color)' but param 'c' requires type 'Real' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:220` | 2 | — | unrecovered: identifier not followed by `(` | x | Real | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'x' has type 'Scalar[m]' but param 'x' requires type 'Real' |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:469` | 1 | — | unrecovered: identifier not followed by `(` | d | Scalar[m] | Real | `ArgTypeMismatch` | Error | dimensioned scalar field given a bare number — a dimensioned literal (e.g. 1m/s) is the usual replacement | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'd' has type 'Real' but param 'd' requires type 'Scalar[m]'; pass a dimensioned Length literal such as `1m` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:472` | 4 | — | unrecovered: identifier not followed by `(` | s | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 's' has type 'Int' but param 's' requires type 'String' |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:887` | 6 | — | unrecovered: identifier not followed by `(` | g | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | geometry argument 'g' does not conform to trait 'Connected' |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:967` | 7 | — | unrecovered: identifier not followed by `(` | g | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | geometry argument 'g' does not conform to trait 'Connected' |
| `crates/reify-compiler/tests/harness_geometry_solver/solver_elastic_static_stdlib_compile.rs:242` | 2 | — | unrecovered: identifier not followed by `(` | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Steel_AISI_1045' does not conform to trait 'Load' required by param 'loads' |
| `crates/reify-compiler/tests/harness_mechanics/fea_supertrait_conformance_tests.rs:173` | 2 | — | unrecovered: identifier not followed by `(` | material | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Real' does not conform to trait 'ConstitutiveLaw' required by param 'material' |
| `crates/reify-compiler/tests/harness_mechanics/fea_supertrait_conformance_tests.rs:232` | 2 | — | unrecovered: identifier not followed by `(` | material | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'ElasticOptions' does not conform to trait 'ConstitutiveLaw' required by param 'material' |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:2470` | 2 | — | unrecovered: identifier not followed by `(` | part | Part | String | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'part' has type 'String' but param 'part' requires structure type 'Part' |
| `crates/reify-compiler/tests/harness_modules_ports/reserved_name_lint_tests.rs:213` | 3 | — | unrecovered: identifier not followed by `(` | d | Direction | Enum(Direction) | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'd' has type 'Enum(Direction)' but param 'd' requires type 'Direction' |
| `crates/reify-compiler/tests/harness_physical_modeling/solid_param_tests.rs:637` | 2 | — | unrecovered: identifier not followed by `(` | — | — | — | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | param 'g' has type 'Geometry' but its default expression has non-geometry type 'Int' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:152` | 4 | — | unrecovered: label span starts at a non-identifier | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:232` | 4 | — | unrecovered: label span starts at a non-identifier | face | FaceSelector | Int | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'face' has type 'Int' but param 'face' requires selector type 'FaceSelector' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:617` | 2 | — | unrecovered: identifier not followed by `(` | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:723` | 4 | — | unrecovered: label span starts at a non-identifier | label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'label' has type 'Int' but param 'label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:936` | 5 | — | unrecovered: identifier not followed by `(` | — | — | — | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | param 'mount.region' has type 'Geometry' but its default expression has non-geometry type 'Scalar[m]' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:998` | 5 | — | unrecovered: identifier not followed by `(` | mount.label | String | Int | `ArgTypeMismatch` | Error | string field given a non-string literal | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'mount.label' has type 'Int' but param 'mount.label' requires type 'String' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1022` | 6 | — | unrecovered: identifier not followed by `(` | mount.part | Widget | String | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'mount.part' has type 'String' but param 'mount.part' requires structure type 'Widget' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:1564` | 4 | — | unrecovered: label span starts at a non-identifier | origin | Point3<Scalar[m]> | Scalar[m] | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'origin' has type 'Scalar[m]' but param 'origin' requires type 'Point3<Scalar[m]>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2118` | 7 | — | unrecovered: identifier not followed by `(` | r | Result<Scalar[m], String> | String | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'r' has type 'String' but param 'r' requires type 'Result<Scalar[m], String>' |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2154` | 11 | — | unrecovered: identifier not followed by `(` | c | Enum(Hue) | Enum(Outline) | `ArgTypeMismatch` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'c' has type 'Enum(Outline)' but param 'c' requires type 'Enum(Hue)' |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:225` | 15 | — | unrecovered: identifier not followed by `(` | joint | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'FixedThing' does not conform to trait 'DrivingJoint' required by param 'joint' |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:375` | 6 | — | unrecovered: identifier not followed by `(` | joint | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Real' does not conform to trait 'DrivingJoint' required by param 'joint' |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:421` | 7 | — | unrecovered: identifier not followed by `(` | joint | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Real' does not conform to trait 'DrivingJoint' required by param 'joint' |
| `crates/reify-compiler/tests/harness_traits/fn_param_struct_ctor_default_tests.rs:481` | 6 | — | unrecovered: identifier not followed by `(` | material | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'ElasticMaterial' required by param 'material' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:466` | 3 | — | unrecovered: label span starts at a non-identifier | m | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Real' does not conform to trait 'MaterialSpec' required by param 'm' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:625` | 8 | — | unrecovered: label span starts at a non-identifier | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:712` | 8 | — | unrecovered: identifier not followed by `(` | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:774` | 8 | — | unrecovered: identifier not followed by `(` | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1101` | 8 | — | unrecovered: label span starts at a non-identifier | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1181` | 6 | — | unrecovered: identifier not followed by `(` | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Inert' does not conform to trait 'Carrier' required by param 'ms' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1312` | 7 | — | unrecovered: label span starts at a non-identifier | m | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'List<Steel>' does not conform to trait 'MaterialSpec' required by param 'm' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1357` | 7 | — | unrecovered: identifier not followed by `(` | ms | List<MaterialSpec> | Map<String, Steel> | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'Map<String, Steel>' does not match wrapper shape required by param 'ms' (expected 'List<MaterialSpec>') |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1402` | 5 | — | unrecovered: identifier not followed by `(` | m | Material | List<Material> | `TypeNotConformingToStructureRef` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | argument 'm' has type 'List<Material>' but param 'm' requires structure type 'Material' |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1454` | 5 | — | unrecovered: identifier not followed by `(` | ms | Set<M> | List<M> | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'List<M>' does not match wrapper shape required by param 'ms' (expected 'Set<M>') |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1499` | 5 | — | unrecovered: identifier not followed by `(` | ms | Map<String, M> | List<M> | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'List<M>' does not match wrapper shape required by param 'ms' (expected 'Map<String, M>') |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:1552` | 8 | — | unrecovered: identifier not followed by `(` | ms | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotAMaterial' does not conform to trait 'MaterialSpec' required by param 'ms' |
| `crates/reify-eval/tests/gravity_load.rs:358` | 8 | — | unrecovered: label span starts at a non-identifier | loads | — | — | `TypeNotConformingToTrait` | Error | no mechanical hint — γ per-case judgment | census — inline Rust fixture: enumerated, not ruled; its host test owns the verdict | type 'NotALoad' does not conform to trait 'Load' required by param 'loads' |

### Inline coverage

Of 3973 inline member(s) — one per extracted snippet, plus one per host that could not be read at all — **3854 were swept** and **119 were not**. A further **893** were swept only PARTIALLY. A member is keyed `<host>:<line>`, the host line the snippet's own line 1 sits on.

#### Not swept (contributed no sites)

| file | reason |
|---|---|
| `crates/reify-cli/tests/harness_cli_check/cli_check_bare_length_exit.rs:71` | `format-template` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:536` | `format-template` |
| `crates/reify-compiler/tests/harness_constructor_typing/math_signatures.rs:662` | `format-template` |
| `crates/reify-compiler/tests/harness_constructor_typing/math_signatures.rs:696` | `format-template` |
| `crates/reify-compiler/tests/harness_ctor_conformance_survey/disposition.rs:1353` | `parse-error` |
| `crates/reify-compiler/tests/harness_ctor_conformance_survey/sweep.rs:697` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:139` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:217` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:281` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:342` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:412` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:564` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_material_integration_gate.rs:165` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_material_integration_gate.rs:55` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_material_integration_gate.rs:92` | `format-template` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/guard_compilation.rs:796` | `parse-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:708` | `parse-error` |
| `crates/reify-compiler/tests/harness_doc_chunks/doc_forms.rs:798` | `parse-error` |
| `crates/reify-compiler/tests/harness_doc_chunks/doc_forms.rs:841` | `parse-error` |
| `crates/reify-compiler/tests/harness_doc_chunks/prose_idiom_gate.rs:187` | `parse-error` |
| `crates/reify-compiler/tests/harness_doc_chunks/written_calls.rs:519` | `parse-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:1814` | `format-template` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_tests.rs:125` | `format-template` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_tests.rs:209` | `format-template` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_user_asserted_tests.rs:272` | `format-template` |
| `crates/reify-compiler/tests/harness_geometry_solver/solver_hint_tests.rs:300` | `format-template` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:455` | `parse-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1025` | `format-template` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1087` | `format-template` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:827` | `format-template` |
| `crates/reify-compiler/tests/harness_langcore/uniform_member_path_tests.rs:141` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:138` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/ground_sugar_tests.rs:76` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/modal_direction_conformance.rs:110` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/modal_direction_conformance.rs:50` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:1219` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/trajectory_stdlib_compile.rs:1484` | `format-template` |
| `crates/reify-compiler/tests/harness_mechanics/trajectory_stdlib_compile.rs:2089` | `format-template` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2009` | `parse-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2751` | `format-template` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2785` | `format-template` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2837` | `format-template` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:877` | `format-template` |
| `crates/reify-compiler/tests/harness_modules_ports/sub_placement_lowering_tests.rs:476` | `parse-error` |
| `crates/reify-compiler/tests/harness_patterns/enum_unknown_type_param_tests.rs:190` | `format-template` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:447` | `format-template` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:477` | `format-template` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:566` | `format-template` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:607` | `format-template` |
| `crates/reify-compiler/tests/harness_patterns/match_arm_decl_group_compile_tests.rs:685` | `format-template` |
| `crates/reify-compiler/tests/harness_physical_modeling/process_stdlib_compile.rs:798` | `format-template` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:217` | `format-template` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_connect_deferred_check_tests.rs:20` | `format-template` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:166` | `format-template` |
| `crates/reify-compiler/tests/harness_statement_semantics/string_interp_lowering_tests.rs:136` | `format-template` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5806` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:100` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:136` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:171` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:512` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:56` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:577` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:614` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:646` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:674` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:735` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/fn_arg_trait_conformance_tests.rs:780` | `format-template` |
| `crates/reify-compiler/tests/harness_traits/trait_arg_conformance_bench.rs:44` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/add_sub_operand_guard_tests.rs:407` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/add_sub_operand_guard_tests.rs:63` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/and_or_operand_guard_tests.rs:39` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/and_or_operand_guard_tests.rs:57` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:592` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/mul_div_operand_guard_tests.rs:256` | `parse-error` |
| `crates/reify-compiler/tests/harness_type_checking/mul_div_operand_guard_tests.rs:39` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/mul_div_operand_guard_tests.rs:57` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:306` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:348` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:369` | `format-template` |
| `crates/reify-compiler/tests/harness_type_checking/unresolved_function_tests.rs:1363` | `format-template` |
| `crates/reify-eval-fea-tests/tests/instance_scope_optimized_dispatch_e2e.rs:54` | `format-template` |
| `crates/reify-eval-fea-tests/tests/instance_scope_optimized_dispatch_e2e.rs:82` | `format-template` |
| `crates/reify-eval-fea-tests/tests/instance_scope_optimized_dispatch_e2e.rs:98` | `format-template` |
| `crates/reify-eval-fea-tests/tests/r3b_modal_selector_displacement.rs:518` | `format-template` |
| `crates/reify-eval/src/relate_solve.rs:2087` | `format-template` |
| `crates/reify-eval/tests/circular_pattern_angle.rs:23` | `format-template` |
| `crates/reify-eval/tests/cost_subtree_aggregate_eval.rs:135` | `format-template` |
| `crates/reify-eval/tests/cost_subtree_aggregate_eval.rs:86` | `format-template` |
| `crates/reify-eval/tests/dfm_fits_build_volume_e2e.rs:120` | `format-template` |
| `crates/reify-eval/tests/edit_source.rs:187` | `format-template` |
| `crates/reify-eval/tests/edit_source.rs:436` | `format-template` |
| `crates/reify-eval/tests/forall_runtime_re_elaboration.rs:1391` | `format-template` |
| `crates/reify-eval/tests/gcode_import_eval_e2e.rs:293` | `format-template` |
| `crates/reify-eval/tests/harness_auto_resolution/auto_sub_override_resolution.rs:61` | `format-template` |
| `crates/reify-eval/tests/harness_engine/joint_drive_cluster_formation.rs:86` | `format-template` |
| `crates/reify-eval/tests/harness_fea_solver_e2e/edit_path_optimized_dispatch.rs:141` | `parse-error` |
| `crates/reify-eval/tests/harness_geometry/rounded_corner_runtime_constraint.rs:32` | `format-template` |
| `crates/reify-eval/tests/harness_geometry/rounded_corner_runtime_constraint.rs:384` | `format-template` |
| `crates/reify-eval/tests/harness_mechanism/mechanism_modal_shift_unsupported_e2e.rs:33` | `format-template` |
| `crates/reify-eval/tests/harness_modal/modal_material_damping_e2e.rs:525` | `format-template` |
| `crates/reify-eval/tests/harness_tolerance/value_eval_consumes_minted_selector.rs:185` | `parse-error` |
| `crates/reify-eval/tests/harness_tolerance/value_eval_consumes_minted_selector.rs:236` | `parse-error` |
| `crates/reify-eval/tests/harness_tolerance/value_eval_consumes_minted_selector.rs:434` | `parse-error` |
| `crates/reify-eval/tests/joint_drive_expansion_boundary.rs:206` | `format-template` |
| `crates/reify-eval/tests/relate_solve_e2e.rs:324` | `format-template` |
| `crates/reify-kernel-occt/tests/harness_occt/inline_pattern_ratchet.rs:1663` | `parse-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:2262` | `parse-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:529` | `parse-error` |
| `crates/reify-syntax/tests/common/tracked_corpus.rs:216` | `format-template` |
| `crates/reify-syntax/tests/common/tracked_corpus.rs:244` | `parse-error` |
| `crates/reify-syntax/tests/harness_syntax/boundary1_producer.rs:373` | `parse-error` |
| `crates/reify-syntax/tests/harness_syntax/boundary1_producer.rs:466` | `parse-error` |
| `crates/reify-syntax/tests/harness_syntax/boundary1_producer.rs:47` | `parse-error` |
| `crates/reify-syntax/tests/harness_syntax/interpolated_string_tests.rs:204` | `format-template` |
| `crates/reify-syntax/tests/harness_syntax/interpolated_string_tests.rs:277` | `parse-error` |
| `crates/reify-syntax/tests/harness_syntax/interpolated_string_tests.rs:58` | `format-template` |
| `crates/reify-test-support/tests/rust_fixture_scan.rs:46` | `parse-error` |
| `crates/reify-test-support/tests/rust_fixture_scan.rs:490` | `format-template` |
| `crates/reify-test-support/tests/rust_fixture_scan.rs:95` | `parse-error` |

#### Partially swept (sites collected, but the snippet also failed to compile)

| file | reason |
|---|---|
| `crates/reify-cli/tests/harness_cli/units_length_boundary_gate.rs:521` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:169` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:195` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:229` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:271` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:309` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:363` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:390` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/priv_redundant_lint.rs:498` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:671` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:707` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:747` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:783` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:816` | `compile-error` |
| `crates/reify-compiler/src/compile_builder/specialization_scope_check.rs:848` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2007` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2134` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2185` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2200` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2224` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2239` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2257` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2296` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2321` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2539` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2555` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2569` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2678` | `compile-error` |
| `crates/reify-compiler/src/conformance/mod.rs:2699` | `compile-error` |
| `crates/reify-compiler/src/entity.rs:6292` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10215` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10462` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10495` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10527` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10569` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10620` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10652` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10683` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10713` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10743` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10775` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:10844` | `compile-error` |
| `crates/reify-compiler/src/expr.rs:8427` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3442` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3473` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3505` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3537` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3572` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3657` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3698` | `compile-error` |
| `crates/reify-compiler/src/geometry.rs:3844` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_binding_sites_remaining_tests.rs:476` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_binding_sites_remaining_tests.rs:516` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_arg_lowering_tests.rs:111` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_arg_lowering_tests.rs:377` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_arg_lowering_tests.rs:73` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_member_access_tests.rs:267` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_member_access_tests.rs:359` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:1350` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:1649` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:1699` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:1728` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:702` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:786` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:854` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_param_monomorphize_tests.rs:952` | `compile-error` |
| `crates/reify-compiler/tests/harness_auto_binding/auto_type_params_max_depth_config.rs:30` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1197` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1266` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1286` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1335` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1422` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1563` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1603` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1638` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1661` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1684` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1707` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1730` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1756` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1784` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1809` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1834` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:1905` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:210` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:2192` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:2196` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:244` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:289` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:426` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:470` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:490` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:588` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:622` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:63` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:656` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:690` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:734` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:768` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:960` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/compile_api_tests.rs:994` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:103` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:129` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:162` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:217` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:397` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:433` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/meta_compile_tests.rs:75` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/pragma_compile_tests.rs:2905` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:105` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:1514` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2178` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2230` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2270` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2314` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2357` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:2400` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:242` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:359` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:404` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:439` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:485` | `compile-error` |
| `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs:856` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:189` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:371` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:448` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/ambient_default_injection_tests.rs:454` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/boundary2_producer.rs:1568` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/boundary2_producer.rs:898` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:117` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:142` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:189` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:242` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:278` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:349` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:360` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:37` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:371` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:382` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:394` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:405` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:416` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:433` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:446` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:461` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:484` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:854` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:87` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:882` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:904` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:926` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:947` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:972` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/deep_dot_chain_tests.rs:998` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/determinacy_compile_tests.rs:112` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/determinacy_compile_tests.rs:148` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/determinacy_compile_tests.rs:78` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1017` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1149` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1185` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1518` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1556` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1593` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1634` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1676` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:1722` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:188` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:225` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:264` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:305` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:345` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:388` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:439` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:489` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:542` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:581` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:624` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:668` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:706` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:744` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:784` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:824` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/diagnostic_coverage_checkpoint.rs:865` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/guard_compilation.rs:571` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/guard_compilation.rs:606` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/guard_compilation.rs:642` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:1022` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:1133` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:1169` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:1211` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:1250` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:128` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:278` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:308` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:351` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:401` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:449` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:498` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:535` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:576` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:620` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:656` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:66` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:691` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:729` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:765` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:802` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:838` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/m9_error_cases.rs:97` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_binding_selector_coercion_tests.rs:110` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:20` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:244` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:265` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:285` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:304` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:322` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:349` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:469` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:536` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:76` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:16` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:186` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:211` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:364` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:743` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:775` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/silent_defaults_tests.rs:805` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:107` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:173` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:212` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:278` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:315` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:375` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:430` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:519` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:580` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:622` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:711` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:760` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:839` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/termination_check_tests.rs:864` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:127` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:158` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:191` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:222` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:255` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:289` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:325` | `compile-error` |
| `crates/reify-compiler/tests/harness_diagnostics_robustness/unresolved_diagnostic_code_audit_tests.rs:93` | `compile-error` |
| `crates/reify-compiler/tests/harness_doc_chunks/geometry_chunk_smoke.rs:616` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:105` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:121` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:137` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:151` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:167` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:182` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:195` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:208` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:223` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:236` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:255` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:268` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:281` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:294` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:310` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:325` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:338` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:353` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:367` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:381` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:395` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:410` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:425` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:441` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:454` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:467` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:482` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:495` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:508` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:60` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:75` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_arg_count_span_tests.rs:90` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_centered_primitives_tests.rs:146` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_centered_primitives_tests.rs:438` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1034` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1046` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1060` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1076` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1091` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1103` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1115` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1131` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1149` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:1191` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:396` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:411` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:422` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:440` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:602` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:921` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:945` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:954` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs:962` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:1724` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:1753` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:1886` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:1957` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:2017` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs:2055` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_sibling_chase_tests.rs:220` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_sibling_chase_tests.rs:249` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_sibling_chase_tests.rs:277` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_sibling_chase_tests.rs:637` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_sibling_chase_tests.rs:657` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/solver_hint_payload_tests.rs:123` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_physical_tests.rs:1555` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_physical_tests.rs:791` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_query_compile_tests.rs:140` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_query_filter_compile_tests.rs:147` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_query_filter_compile_tests.rs:194` | `compile-error` |
| `crates/reify-compiler/tests/harness_geometry_solver/structural_query_filter_compile_tests.rs:96` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_annotation_type_mismatch_tests.rs:190` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_annotation_type_mismatch_tests.rs:20` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_annotation_type_mismatch_tests.rs:289` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1639` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1709` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1731` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1767` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1817` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:1863` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:2111` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:2196` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:2557` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:2628` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:396` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_scope_tests.rs:457` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:147` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:243` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:290` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:695` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:758` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/let_type_disambiguation_tests.rs:921` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/parametric_alias_def_site_validation_tests.rs:113` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/parametric_field_resolution_tests.rs:251` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/parametric_field_resolution_tests.rs:278` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/parametric_vector_point_resolution_tests.rs:297` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/prelude_sub_member_typing_tests.rs:289` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/prelude_sub_member_typing_tests.rs:465` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1170` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1218` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1301` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1340` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1377` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:1413` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:195` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:262` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:328` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:398` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:454` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:924` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_member_visibility_tests.rs:984` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_redundant_tests.rs:48` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/priv_redundant_tests.rs:90` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/purpose_application_tests.rs:19` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:101` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:142` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:169` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:197` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:226` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:233` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:243` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:255` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:270` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:413` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/sketch_member_unsupported_tests.rs:75` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1086` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1108` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1151` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1171` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1248` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_alias_compile_tests.rs:1268` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_error_propagation_tests.rs:106` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_error_propagation_tests.rs:184` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_error_propagation_tests.rs:230` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_error_propagation_tests.rs:43` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_error_propagation_tests.rs:75` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_hygiene_integration_gate.rs:106` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_hygiene_integration_gate.rs:139` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_hygiene_integration_gate.rs:252` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/type_hygiene_integration_gate.rs:58` | `compile-error` |
| `crates/reify-compiler/tests/harness_langcore/uniform_member_path_tests.rs:112` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/coupling_motionvalue_integration_gate.rs:198` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:711` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:748` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:780` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:789` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/dynamics_stdlib_compile.rs:798` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/flexures_stdlib_compile.rs:1159` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/flexures_stdlib_compile.rs:1239` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:145` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:211` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:274` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:311` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:342` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:374` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:45` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/mechanism_nondriving_joint_compile.rs:79` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/modal_options_validation_tests.rs:514` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/trajectory_stdlib_compile.rs:3388` | `compile-error` |
| `crates/reify-compiler/tests/harness_mechanics/trajectory_stdlib_compile.rs:3418` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:136` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:308` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:364` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:391` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:464` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:509` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:608` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:680` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:719` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/chain_desugar_tests.rs:83` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:1117` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:1143` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:1192` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:158` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:196` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2360` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2391` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2422` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2478` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:2618` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:265` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:293` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:320` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:346` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:371` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:400` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:551` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:599` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:633` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:658` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:685` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/connect_compile_tests.rs:842` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:116` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:17` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:181` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:228` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:274` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/entity_overload_tests.rs:67` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/port_compile_tests.rs:383` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/prelude_context_tests.rs:221` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/qualified_access_compile_tests.rs:131` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/qualified_access_compile_tests.rs:171` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/qualified_access_compile_tests.rs:252` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/sub_placement_lowering_tests.rs:207` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports/task_1570_tests.rs:246` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports_stdlib/ports_stdlib_compile.rs:2517` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports_stdlib/ports_stdlib_compile.rs:695` | `compile-error` |
| `crates/reify-compiler/tests/harness_modules_ports_stdlib/ports_stdlib_compile.rs:733` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/enum_unknown_type_param_tests.rs:283` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/enum_unknown_type_param_tests.rs:57` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:533` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/generic_enum_pattern_binder_tests.rs:643` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/match_arm_decl_group_compile_tests.rs:741` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/match_arm_decl_group_compile_tests.rs:797` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/match_block_decl_lowering_tests.rs:219` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/match_block_decl_lowering_tests.rs:268` | `compile-error` |
| `crates/reify-compiler/tests/harness_patterns/match_compile_tests.rs:59` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/half_space_compile_tests.rs:76` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/physical_constants_tests.rs:653` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/process_stdlib_compile.rs:380` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/process_stdlib_compile.rs:681` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/process_stdlib_compile.rs:829` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:1104` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:494` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:504` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:541` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:563` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:591` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:896` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:906` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:921` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:936` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/rounded_primitives_tests.rs:992` | `compile-error` |
| `crates/reify-compiler/tests/harness_physical_modeling/solid_param_tests.rs:986` | `compile-error` |
| `crates/reify-compiler/tests/harness_relate/relate_threading_tests.rs:168` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/cross_sub_geometry_diagnostic_tests.rs:240` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/cross_sub_geometry_diagnostic_tests.rs:300` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/cross_sub_geometry_diagnostic_tests.rs:368` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l0_poison_tests.rs:117` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l0_poison_tests.rs:67` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l5_boundary_tests.rs:139` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l5_boundary_tests.rs:295` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l5_boundary_tests.rs:345` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/ds_sentinel_l5_boundary_tests.rs:472` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/expected_type_pushdown_integration.rs:315` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/expected_type_pushdown_integration.rs:340` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/expected_type_pushdown_let_tests.rs:142` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/expected_type_pushdown_let_tests.rs:171` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1168` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1324` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1354` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1388` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1413` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:1442` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:502` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:564` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:621` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:650` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:674` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:84` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:911` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs:923` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/objective_dimension_coherence.rs:61` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_combinator_overload_tests.rs:88` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_combinator_resolution_tests.rs:347` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_combinator_resolution_tests.rs:440` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_fallback_resolution_tests.rs:115` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_match_binder_tests.rs:110` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_match_binder_tests.rs:198` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_match_binder_tests.rs:235` | `compile-error` |
| `crates/reify-compiler/tests/harness_result_annotation/result_match_binder_tests.rs:76` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/ad_hoc_selector_compile_tests.rs:11` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/ad_hoc_selector_compile_tests.rs:118` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/ad_hoc_selector_compile_tests.rs:200` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/ad_hoc_selector_compile_tests.rs:260` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/ad_hoc_selector_compile_tests.rs:293` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/analysis_stress_fn_compile.rs:340` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/analysis_stress_fn_compile.rs:363` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:129` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:147` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:164` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:263` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:298` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:346` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:371` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:389` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:407` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:424` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:493` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:514` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:536` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:668` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:700` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:731` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs:88` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_def_compile_tests.rs:1331` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_def_compile_tests.rs:415` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_def_compile_tests.rs:456` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_def_compile_tests.rs:498` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_def_compile_tests.rs:690` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_inst_tests.rs:239` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_inst_tests.rs:266` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/constraint_inst_tests.rs:297` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/display_annotation_tests.rs:161` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/display_annotation_tests.rs:91` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:1920` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:2190` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:2885` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3003` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3059` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3138` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3198` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3297` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3379` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3449` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_lower_tests.rs:3599` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/forall_statement_stub_tests.rs:36` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:1094` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:1178` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:1418` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:1484` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:442` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:477` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:660` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:688` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:721` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:778` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:812` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:905` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/generate_combinator_tests.rs:955` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/index_access_selector_coercion_tests.rs:113` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:206` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:250` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:272` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:329` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:368` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:417` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:447` | `compile-error` |
| `crates/reify-compiler/tests/harness_statement_semantics/keyed_sub_resolution_tests.rs:485` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/collection_sub_tests.rs:750` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/field_compile_tests.rs:438` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_compile_tests.rs:220` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_compile_tests.rs:246` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_recovery_resolution_tests.rs:217` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_recovery_resolution_tests.rs:380` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_recovery_resolution_tests.rs:420` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/option_recovery_resolution_tests.rs:466` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/recursive_detection_tests.rs:461` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/recursive_detection_tests.rs:509` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/recursive_structure_tests.rs:218` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:1194` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:1229` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:1384` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:1453` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:899` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:979` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/same_module_structure_ctor_compile.rs:992` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/shadowing_warning_tests.rs:1465` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:2618` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4278` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:4890` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:5686` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:730` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/struct_ctor_field_conformance_tests.rs:766` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/structure_in_purpose_ambient_tests.rs:112` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/structure_in_purpose_ambient_tests.rs:155` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/structure_in_purpose_ambient_tests.rs:211` | `compile-error` |
| `crates/reify-compiler/tests/harness_structure_declarations/structure_in_purpose_ambient_tests.rs:31` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:187` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:277` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:338` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:503` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:544` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/assoc_type_projection_reduction_tests.rs:597` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_body_permissive_tests.rs:121` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_trait_bound_tests.rs:149` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_trait_bound_tests.rs:203` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_trait_bound_tests.rs:23` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_trait_bound_tests.rs:238` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_generic_trait_bound_tests.rs:308` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_overload_tests.rs:14` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_overload_tests.rs:206` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_param_default_consumption_tests.rs:100` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_param_default_consumption_tests.rs:294` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/fn_return_reconciliation_tests.rs:496` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_conformance_tests.rs:25` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:115` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:401` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:484` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:560` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:626` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:648` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:681` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_instance_tests.rs:710` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:199` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:238` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:395` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:630` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:793` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:813` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_overload_tests.rs:833` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_static_tests.rs:166` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_static_tests.rs:229` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_static_tests.rs:268` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_static_tests.rs:440` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_static_tests.rs:75` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_fn_structure_override_tests.rs:131` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_conformance_tests.rs:219` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_conformance_tests.rs:27` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_qualified_resolution_tests.rs:224` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_qualified_resolution_tests.rs:255` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_qualified_resolution_tests.rs:296` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_qualified_resolution_tests.rs:451` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_qualified_resolution_tests.rs:94` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_resolution_tests.rs:111` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_assoc_type_resolution_tests.rs:200` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_body_deferred_check_tests.rs:127` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_body_deferred_check_tests.rs:155` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_body_deferred_check_tests.rs:206` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_body_deferred_check_tests.rs:235` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_body_deferred_check_tests.rs:53` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:120` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:149` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:217` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:276` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:372` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:511` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:542` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_bounds_tests.rs:628` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:1016` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:1070` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:1121` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:129` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:161` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:286` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:419` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:596` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_tests.rs:858` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_type_error_tests.rs:111` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_type_error_tests.rs:138` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_type_error_tests.rs:200` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_type_error_tests.rs:229` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_conformance_type_error_tests.rs:261` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:186` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:248` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:392` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:456` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:52` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_default_collision_tests.rs:83` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:110` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:1504` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:214` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:254` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:296` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:334` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_merge_tests.rs:69` | `compile-error` |
| `crates/reify-compiler/tests/harness_traits/trait_typed_param_tests.rs:237` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/boolean_arg_cross_sub_diagnostic_tests.rs:159` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/boolean_arg_cross_sub_diagnostic_tests.rs:187` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/boolean_arg_cross_sub_diagnostic_tests.rs:223` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/boolean_arg_cross_sub_diagnostic_tests.rs:260` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/boolean_arg_cross_sub_diagnostic_tests.rs:300` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs:1640` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:108` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:140` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:157` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:174` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:192` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:217` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:420` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:458` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:534` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:562` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:589` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:76` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:761` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:777` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:793` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:834` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:861` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:901` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:927` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/comparison_operand_guard_tests.rs:977` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:113` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:148` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:180` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:209` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:233` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:272` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:298` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:324` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:346` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:378` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:413` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:448` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:486` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:540` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:62` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs:89` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/fn_body_prelude_resolution_tests.rs:125` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/implies_type_check_tests.rs:22` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/mul_div_operand_guard_tests.rs:213` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/mul_div_static_runtime_parity.rs:421` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:428` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:494` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:561` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:617` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:673` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:708` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/polymorphic_zero_tests.rs:893` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/real_dimensionless_unification_tests.rs:113` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1140` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1187` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1231` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1262` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1304` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1334` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:1501` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/self_keyword_tests.rs:525` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/unresolved_function_tests.rs:603` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/unresolved_function_tests.rs:856` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/wrong_receiver_member_tests.rs:121` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/wrong_receiver_member_tests.rs:266` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/wrong_receiver_member_tests.rs:49` | `compile-error` |
| `crates/reify-compiler/tests/harness_type_checking/wrong_receiver_member_tests.rs:85` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:118` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:156` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:182` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:210` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:215` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:222` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:229` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/cost_robustness_tradeoff_lowering.rs:54` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/materials_fea_tests.rs:1056` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/materials_param_surface_tests.rs:362` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/materials_param_surface_tests.rs:463` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/money_force_diagnostic_tests.rs:113` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/money_force_diagnostic_tests.rs:143` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/money_force_diagnostic_tests.rs:176` | `compile-error` |
| `crates/reify-compiler/tests/harness_units_materials/money_force_diagnostic_tests.rs:60` | `compile-error` |
| `crates/reify-eval-fea-tests/tests/solve_elastic_static_pressure_e2e.rs:387` | `compile-error` |
| `crates/reify-eval-source/tests/member_table.rs:1075` | `compile-error` |
| `crates/reify-eval-source/tests/member_table.rs:228` | `compile-error` |
| `crates/reify-eval-source/tests/member_table.rs:67` | `compile-error` |
| `crates/reify-eval/src/relate_solve.rs:2213` | `compile-error` |
| `crates/reify-eval/tests/boundary5_engine.rs:177` | `compile-error` |
| `crates/reify-eval/tests/chained_comparison_eval.rs:305` | `compile-error` |
| `crates/reify-eval/tests/chamfer_e2e.rs:21` | `compile-error` |
| `crates/reify-eval/tests/compose_example_smoke.rs:133` | `compile-error` |
| `crates/reify-eval/tests/compute_dispatch_registry.rs:2240` | `compile-error` |
| `crates/reify-eval/tests/connect_eval.rs:138` | `compile-error` |
| `crates/reify-eval/tests/connect_eval.rs:731` | `compile-error` |
| `crates/reify-eval/tests/connect_eval.rs:942` | `compile-error` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:45` | `compile-error` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:545` | `compile-error` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:563` | `compile-error` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:581` | `compile-error` |
| `crates/reify-eval/tests/curve_constructors_e2e.rs:599` | `compile-error` |
| `crates/reify-eval/tests/e2e_meta.rs:337` | `compile-error` |
| `crates/reify-eval/tests/e2e_meta.rs:365` | `compile-error` |
| `crates/reify-eval/tests/extrude_e2e.rs:21` | `compile-error` |
| `crates/reify-eval/tests/extrude_e2e.rs:58` | `compile-error` |
| `crates/reify-eval/tests/fillet_e2e.rs:21` | `compile-error` |
| `crates/reify-eval/tests/forall_runtime_re_elaboration.rs:915` | `compile-error` |
| `crates/reify-eval/tests/harness_cache/unified_dag_geometry_executors.rs:911` | `compile-error` |
| `crates/reify-eval/tests/harness_engine/relate_static_verification_e2e.rs:421` | `compile-error` |
| `crates/reify-eval/tests/harness_mechanism/mechanism_nondriving_joint_diag_e2e.rs:29` | `compile-error` |
| `crates/reify-eval/tests/harness_mechanism/mechanism_nondriving_joint_diag_e2e.rs:52` | `compile-error` |
| `crates/reify-eval/tests/harness_mechanism/mechanism_nondriving_joint_diag_e2e.rs:68` | `compile-error` |
| `crates/reify-eval/tests/harness_stress_scenarios/stress_error_messages.rs:125` | `compile-error` |
| `crates/reify-eval/tests/harness_stress_scenarios/stress_error_messages.rs:155` | `compile-error` |
| `crates/reify-eval/tests/harness_stress_scenarios/stress_error_messages.rs:87` | `compile-error` |
| `crates/reify-eval/tests/harness_stress_scenarios/stress_sweep_degenerate.rs:362` | `compile-error` |
| `crates/reify-eval/tests/harness_stress_scenarios/stress_sweep_degenerate.rs:406` | `compile-error` |
| `crates/reify-eval/tests/harness_sweep/sweep_pose_guard_e2e.rs:410` | `compile-error` |
| `crates/reify-eval/tests/keyed_identity_reelaboration.rs:119` | `compile-error` |
| `crates/reify-eval/tests/keyed_sub_eval.rs:78` | `compile-error` |
| `crates/reify-eval/tests/m5_integration.rs:794` | `compile-error` |
| `crates/reify-eval/tests/match_block_decls_e2e.rs:152` | `compile-error` |
| `crates/reify-eval/tests/money_acceptance_sweep_eval.rs:120` | `compile-error` |
| `crates/reify-eval/tests/nurbs_surface_e2e.rs:72` | `compile-error` |
| `crates/reify-eval/tests/structure_in_purpose_ambient_eval.rs:47` | `compile-error` |
| `crates/reify-eval/tests/sub_placement_surfacing.rs:740` | `compile-error` |
| `crates/reify-eval/tests/sub_placement_surfacing.rs:802` | `compile-error` |
| `crates/reify-lsp/src/analysis.rs:1967` | `compile-error` |
| `crates/reify-lsp/src/analysis.rs:2020` | `compile-error` |
| `crates/reify-lsp/src/diagnostics.rs:1281` | `compile-error` |
| `crates/reify-lsp/src/diagnostics/auto_type_param_fixtures.rs:298` | `compile-error` |
| `crates/reify-lsp/src/diagnostics/auto_type_param_fixtures.rs:326` | `compile-error` |
| `crates/reify-lsp/src/diagnostics/auto_type_param_fixtures.rs:75` | `compile-error` |
| `crates/reify-lsp/src/symbols.rs:1020` | `compile-error` |
| `crates/reify-lsp/src/symbols.rs:1118` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:1241` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:1482` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:649` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:678` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:706` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:734` | `compile-error` |
| `crates/reify-syntax/src/ts_parser/tests.rs:775` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/ad_hoc_selector_tests.rs:114` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/ad_hoc_selector_tests.rs:58` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/annotation_tests.rs:579` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/annotation_tests.rs:630` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/annotation_tests.rs:673` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/annotation_tests.rs:712` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:171` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:222` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:30` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:343` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:394` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:446` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/forall_statement_tests.rs:99` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:101` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:126` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:158` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:197` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:23` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:239` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:273` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:46` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/guard_tests.rs:75` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:125` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:300` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:343` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:37` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:374` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:456` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:63` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/keyed_sub_member_block_parser_tests.rs:95` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/match_tests.rs:118` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/match_tests.rs:163` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/match_tests.rs:76` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/option_tests.rs:156` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax/purpose_tests.rs:224` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax_lowering/enum_named_field_lowering_tests.rs:157` | `compile-error` |
| `crates/reify-syntax/tests/harness_syntax_lowering/sketch_block_lowering_tests.rs:97` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:1752` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:1847` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:1869` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:1882` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:2098` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:2108` | `compile-error` |
| `crates/reify-test-support/src/helpers.rs:2192` | `compile-error` |

## Coverage and limitations

Of 1298 tracked `.ri` members, **1280 were surveyed** and **18 were not**. A further **181** were surveyed only PARTIALLY. Both are listed below rather than dropped: a bounded sweep that does not state what it skipped reads as full coverage and would under-size γ.

### Not surveyed (contributed no sites)

| file | reason |
|---|---|
| `crates/reify-cli/tests/fixtures/bracket_parse_error.ri` | `parse-error` |
| `crates/reify-spec-conformance/fixtures/_placement-probe/placement_probe.ri` | `parse-error` |
| `docs/prds/v0_6/fixtures/indexed_sub_instantiation_surface.ri` | `parse-error` |
| `gui/test/fixtures/broken_syntax.ri` | `parse-error` |
| `tests/prd-gate/fixtures/arrow_type.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_bolt_feasible.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_bolt_gap.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_bolt_two_fit.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_int_range.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_local_catalogs.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_membership_check.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_sugar_equivalence.ri` | `parse-error` |
| `tests/prd-gate/fixtures/cmc_unextractable.ri` | `parse-error` |
| `tests/prd-gate/fixtures/migration_v0_2_not_keyword_before.ri` | `parse-error` |
| `tests/prd-gate/fixtures/migration_v0_2_trait_body_port_before.ri` | `parse-error` |
| `tests/prd-gate/fixtures/slc_root_error.ri` | `parse-error` |
| `tests/prd-gate/fixtures/slc_trait_body_port.ri` | `parse-error` |
| `tests/prd-gate/fixtures/step_import_surface.ri` | `parse-error` |

### Partially surveyed (sites collected, but the file also failed to compile)

| file | reason |
|---|---|
| `crates/reify-cli/tests/fixtures/bracket_compile_error.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/connect_direction_bare_mismatch.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/connect_direction_dotted_mismatch.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/connect_undeclared_sub_member.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/cyclic_let_dimensional.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/flexure_compliance_non_joint.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/joint_dof_gate_mismatch_control.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/keyed_missing_key.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file/bom_kit.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file/main.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file/test_rig.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file/tuned_rig.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file_cfg/main.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file_cfg/wasm_only.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file_facade/main.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/multi_file_facade/plain_main.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/objective_conflict.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/pattern_primitive_direction_forms_rejections.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/purpose_application_needs_new_engine.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/qualified_ref_undeclared_sub.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/qualified_ref_undeclared_type.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/quantity_slot_dimensionless_fn_arg.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/relate_operand_projection_compile.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/result_prelude_pinned_mismatch.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/sweep_direction_forms_rejections.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/variant_construct_missing_field.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/variant_construct_payload_type.ri` | `compile-error` |
| `crates/reify-cli/tests/fixtures/variant_construct_unknown_field.ri` | `compile-error` |
| `crates/reify-compiler/tests/fixtures/coupling_motionvalue_mismatch.ri` | `compile-error` |
| `crates/reify-compiler/tests/fixtures/parametric_alias_def_site_reject.ri` | `compile-error` |
| `crates/reify-compiler/tests/fixtures/specialization_scope_forbidden.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-let-read-from-parent-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-match-with-declarations-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-param-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-port-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-sketch-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/braces-sub-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/braces/purpose-line-in-braces-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/collections/forall-block-gives-one-verdict-per-element.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/constraints-and-summary/partial-design-told-from-other-undetermined-causes.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/evaluator-reads/undefined-argument-instance-made-in-either-order.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/absent-member-read-across-instance-undefined.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/child-guard-follows-instance-arguments.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/guard-decides-presence-for-sub-collection-constraint.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/present-of-undetermined-presence-is-undefined.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/present-tells-absent-from-undefined.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/read-below-undetermined-presence-gives-undefined.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/recursion-guard-reads-guarded-let.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/guards-and-presence/recursive-sub-without-guard-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/instances-and-arguments/argument-to-absent-parameter-violates-arguments-verdict.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/instances-and-arguments/failed-type-argument-choice-is-sub-failure.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/instances-and-arguments/undefined-argument-reported-by-arguments-verdict.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/one-name-several-guards/arm-only-member-read-across-instance.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/other/definition-declared-twice-is-compile-error.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/paths/constraint-braces-purpose-paths-by-position.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/absent-purpose-subject-gives-undetermined-verdicts.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/constrained-ignores-purpose-constraint.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/guarded-own-sub-as-purpose-subject-undetermined-when-absent.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/guarded-purpose-application-follows-its-guard.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/instance-made-in-purpose-constraint-does-not-bear.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-applied-in-made-definition-checked-per-instance.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-applied-twice-gives-two-instances.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-body-applies-constraint-definition.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-braces-and-use-site-auto-on-one-sub.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-inside-owner-still-only-checks.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-only-checks-subjects-own-auto.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-with-no-parameter-applied-empty.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/purpose-with-subject-and-value-parameter.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/purposes/value-as-purpose-subject-is-compile-error.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/roots/construction-in-purpose-body-does-not-count.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/roots/recursive-groups-judged-as-one.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/trial-infeasibility/trial-independent-undefined-input-is-model-fault.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/unknowns/auto-owned-by-writer-sub-and-value-alike.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/unknowns/parent-constraint-only-checks-forced-child-auto.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/unknowns/untyped-let-auto-is-rejected.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/values/opened-value-reproduces-guards.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/waiting-on-geometry/purpose-conforms-is-measured-not-scalar.ri` | `compile-error` |
| `crates/reify-eval-instances/tests/corpus/waiting-on-geometry/purpose-evaluates-geometry-queries.ri` | `compile-error` |
| `crates/reify-eval/tests/fixtures/specialization_scope_forbidden.ri` | `compile-error` |
| `crates/reify-syntax/tests/fixtures/sub_placement_spec_example.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/dic_min_no_autos.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/dic_min_unread.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/member_fn_geometry.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/member_geom_alias.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/placement_b3_operand_type.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/placement_b5_world_frame.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/placement_relations_surfaces.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/shadow_oblig_redeclared.ri` | `compile-error` |
| `docs/prds/v0_6/fixtures/shadow_oblig_required.ri` | `compile-error` |
| `examples/auto/bearing_computed_default_unevaluated.ri` | `compile-error` |
| `examples/auto/bearing_constraint_select.ri` | `compile-error` |
| `examples/auto/bearing_unsat.ri` | `compile-error` |
| `examples/conditional_compilation/main.ri` | `compile-error` |
| `examples/module_visibility/consumer.ri` | `compile-error` |
| `examples/multi_aspect_objective_mixed.ri` | `compile-error` |
| `tests/prd-gate/fixtures/adt_mirror_of_arm.ri` | `compile-error` |
| `tests/prd-gate/fixtures/adt_relation_verbs.ri` | `compile-error` |
| `tests/prd-gate/fixtures/adv_beta_undef_arith_control.ri` | `compile-error` |
| `tests/prd-gate/fixtures/collection_sub_at_placement_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compiler_type_hygiene_integration_gate.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compiler_type_hygiene_mul_scale_guard_defeat.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compiler_type_hygiene_mul_vec_silent_int.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compiler_type_hygiene_trait_args_silent_accept.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compose_middle_type_mismatch_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/compose_one_arg_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/dcr_fn_force_param_already_rejects.ri` | `compile-error` |
| `tests/prd-gate/fixtures/decl_passes_backward_geometry_alias.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_b04_normal_is_direction.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_b07_fn_slot_rejects_vector.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_b13_scalar_forms_retired.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_b16_relate_vector_operand_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_b19_direction_operator_errors.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_typing_p4_dce.ri` | `compile-error` |
| `tests/prd-gate/fixtures/direction_typing_p4_dce_qual.ri` | `compile-error` |
| `tests/prd-gate/fixtures/driver_parity_one_sided_auto.ri` | `compile-error` |
| `tests/prd-gate/fixtures/dwr_cantilever_qoi.ri` | `compile-error` |
| `tests/prd-gate/fixtures/dwr_qoi_without_adaptive.ri` | `compile-error` |
| `tests/prd-gate/fixtures/expected_type_pushdown_arg.ri` | `compile-error` |
| `tests/prd-gate/fixtures/expected_type_pushdown_let.ri` | `compile-error` |
| `tests/prd-gate/fixtures/forall_range_domain_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/getar_bare_result_annotation_match_panics.ri` | `compile-error` |
| `tests/prd-gate/fixtures/getar_fn_param_rejects_construct.ri` | `compile-error` |
| `tests/prd-gate/fixtures/getar_wildcard_headed_arg_silent.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_alpha2_sub_arity_excess.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_alpha_default_padding.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_alpha_nested_alias_arity.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_alpha_nested_generic_enum.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_delta_alias_body_deferred_entity.ri` | `compile-error` |
| `tests/prd-gate/fixtures/gicb_delta_alias_body_generic_enum.ri` | `compile-error` |
| `tests/prd-gate/fixtures/implicit_solids_collision_gate.ri` | `compile-error` |
| `tests/prd-gate/fixtures/implicit_solids_fea_body.ri` | `compile-error` |
| `tests/prd-gate/fixtures/implicit_solids_op_on_implicit_parent.ri` | `compile-error` |
| `tests/prd-gate/fixtures/indexed_sub_forall_range_baseline.ri` | `compile-error` |
| `tests/prd-gate/fixtures/indexed_sub_self_member_misrouted.ri` | `compile-error` |
| `tests/prd-gate/fixtures/indexed_sub_self_member_nogeom_unsupported.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_bare_scalar_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_comparison_unit_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_connect_direction_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_constraint_arg_unit_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_dimensioned_initializer_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_geometry_angle_unit_after.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_geometry_angle_unit_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_objective_inert_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_physical_trait_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_2_strong_trait_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_direction_arithmetic_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_frames_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_patterns_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_selectors_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_sweeps_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/migration_v0_3_transforms_before.ri` | `compile-error` |
| `tests/prd-gate/fixtures/purpose_nested_structure.ri` | `compile-error` |
| `tests/prd-gate/fixtures/quantifier_expr_member_access_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/quantifier_expr_range_domain_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/raw_lambda_material_field_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/s6_loopclosure_closing_joint_member.ri` | `compile-error` |
| `tests/prd-gate/fixtures/s7_resolution_alias_cycle.ri` | `compile-error` |
| `tests/prd-gate/fixtures/s8_geometry_inline_overload_error.ri` | `compile-error` |
| `tests/prd-gate/fixtures/scalar_codomain_mismatch.ri` | `compile-error` |
| `tests/prd-gate/fixtures/self_collection_count_redirect_rejected.ri` | `compile-error` |
| `tests/prd-gate/fixtures/shear_angles_component_deg_compare_pre.ri` | `compile-error` |
| `tests/prd-gate/fixtures/shear_angles_vec3_wrongq_ctrl.ri` | `compile-error` |
| `tests/prd-gate/fixtures/sketch_auto_seed_target.ri` | `compile-error` |
| `tests/prd-gate/fixtures/sketch_block_target.ri` | `compile-error` |
| `tests/prd-gate/fixtures/slc_field_imported_fault.ri` | `compile-error` |
| `tests/prd-gate/fixtures/solver_unification_tangent_silent_accept.ri` | `compile-error` |
| `tests/prd-gate/fixtures/stdlib_ns_mode_member.ri` | `compile-error` |
| `tests/prd-gate/fixtures/stdlib_ns_qualified_expr.ri` | `compile-error` |
| `tests/prd-gate/fixtures/stdlib_ns_qualified_type.ri` | `compile-error` |
| `tests/prd-gate/fixtures/typeparam_member_access.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/ambient-default-1.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/ambient-default-2.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/dce-construction-expr.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/gr-01-at-auto-relate.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/gr-02-at-auto-where.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/gr-05a-joint-with.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/gr-05b-joint-with-rec.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/mv-3-priv-sub-port.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/mv-4-priv-let-constraint.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/trait_assoc_type_bind.ri` | `compile-error` |
| `tree-sitter-reify/test/fixtures/trait_assoc_type_qual.ri` | `compile-error` |

### Named limitations

1. **Inline Reify snippets are reached as RAW-STRING LITERALS, and only as those.**
The *Inline Rust fixtures* section above sweeps every tracked `.rs` under
`crates/` — test file or production source alike, since a `#[cfg(test)] mod
tests` hosts fixtures like any other — for raw-string literals (`r"…"`,
`r#"…"#`) whose text reads as Reify declaration grammar, and compiles each
through the same pipeline as a tracked `.ri`. That reached **3973 inline
member(s)**, of which **94** were `format!` template(s) — listed
above under their own coverage reason rather than dropped, because a
template's `{…}` holes are not Reify syntax and a parse failure on one would
say nothing about conformance.
What a raw-string walker does **not** reach, each named by the construct to
grep for: Reify text carried in an ORDINARY `"…"` string literal (including
the backslash-continued multi-line form); text assembled by `concat!`; and text
built at run time by a `String` helper (`push_str`, `join`). Those are
unreached BY CONSTRUCTION, not by oversight — recovering them needs
const-evaluation or execution where this needs only a lexer — so a site in one
of those shapes is absent from the section above rather than reported clean.
`include_str!` and `read_to_string` goldens, by contrast, need no machinery at
all: their target `.ri` files are tracked, so the FIRST half already
enumerated them.
Unreached HOST files are the other half of this residual, and they are a SCOPE
decision rather than a walker limitation: `gui/src-tauri/**/*.rs` (the Tauri
sidecar) and `tree-sitter-reify/**/*.rs` (the grammar crate) are separate cargo
and grammar projects, so the host predicate anchors at `crates/` and never
opens them. Enumerate them with
`git ls-files -- 'gui/src-tauri/**/*.rs' 'tree-sitter-reify/**/*.rs'`; a
conformance site inside one is absent from the section above, not clean.
2. **`compile_with_stdlib` is the SINGLE-FILE path.** `reify check` instead uses
`program::compile_program_with_parsed_entry`, which follows `#cfg`-gated
user imports and runs `SimpleConstraintChecker`. Multi-module corpus members
(the `examples/module_visibility/consumer.ri` class) therefore cannot resolve
standalone and appear above under *not surveyed* or *partially surveyed* with
their reason, rather than being silently dropped.
3. **`def` resolution uses ONE GLOBAL namespace, not per-file module scope.** The
`owner` grouping cross-checks a recovered name against every `structure def`
declared anywhere in the corpus plus the stdlib — it does NOT ask whether that
declaration is visible from the file the row sits in. Two consequences, and
only one of them is safe:
**(a)** a row lands in *non-FEA — γ per-case judgment* whenever SOME corpus
file declares that name, even if the row's own file cannot see it. That is
over-inclusion in the TOUCHABLE direction, so **before treating a `non-FEA` row
as actionable, confirm the `def` is declared in that row's own file or one of
its imports.** The `message` and `severity` columns usually settle it in one
read.
**(b)** symmetrically, a non-FEA file that happened to declare a name the FEA
stdlib also declares would pull its sites into the do-not-touch partition. That
direction over-defers rather than over-touches, so it costs γ sizing accuracy,
never a wrong edit.
Per-member scoping (each file's own declarations plus its imports) would remove
the approximation, at the cost of resolving the import graph for every member —
more machinery than a one-shot snapshot warrants, so the approximation is stated
here instead of hidden.

## How to regenerate

```bash
env cargo test -p reify-compiler --test harness_ctor_conformance_survey -- --ignored --exact generator::generate_ctor_conformance_corpus_survey
```

The generator is `#[ignore]`d: it compiles the whole tracked corpus, which is
~2.5× the `examples/` walk already documented as the most expensive thing that
test binary does, and paying that on every merge gate would fight
`docs/prds/merge-gate-compile-cost.md`. Everything the generator *decides* —
enumeration, span→line, def/field/type extraction, D9 classification and this
rendering — is unit-tested on every gate run against synthetic inputs, plus one
cheap three-file end-to-end sweep, so the pipeline cannot bit-rot between runs.

Set `REIFY_CTOR_SURVEY_OUT` to write elsewhere (e.g. to diff a fresh run against
the committed copy without dirtying the tree).

> The `env` prefix on the command above bypasses reify's PreToolUse hook, which
> condenses `cargo test` output. It is harmless here — the generator writes the
> file rather than being scraped from stdout — but without it a reader of the run
> log sees only a `PASS: N | FAIL: M` summary and may think the sweep did nothing.
