# Units and Dimensional Analysis

## Core Model

Dimensions are part of the type. Units are part of literal syntax. Two quantities with the same dimension and different units are the SAME type. The type checker operates on dimensions; unit conversion is automatic.

## Dimension Representation

A vector of rational exponents over 10 base dimensions (7 SI + Angle + SolidAngle + Money):
```reify-schematic
[Length, Mass, Time, Current, Temperature, Amount, Luminosity, Angle, SolidAngle, Money]

Length       = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]
Force        = [1, 1, -2, 0, 0, 0, 0, 0, 0, 0]   // M*L*T^-2
Pressure     = [-1, 1, -2, 0, 0, 0, 0, 0, 0, 0]  // M*L^-1*T^-2
```

Multiplication adds exponent vectors. Division subtracts. Checked at compile time.

## Unit Declarations

```reify-fragment
unit mm : Length = 0.001m
unit USD : Money
unit degC : Temperature offset 273.15K
```

## Named Dimension Aliases

```reify-schematic
type Force    = Mass * Length / Time^2
type Pressure = Force / Length^2
type Density  = Mass / Length^3
```

**Notation, not source as written.** `type` aliases are real, and `*` and `/`
compose dimensions — but v1 has no `^` exponent operator in a dimension
expression, so all three lines above are a syntax error if you copy them.
Repeat the factor instead: `type Pressure = Force / Length / Length`.

The named dimensions below are built in. Each is a type name you write directly, with no import
and no `type` declaration, `Torque` included. Two pairs are two names for one dimension:
`Impulse` and `Momentum`, and `Stiffness` and `TranslationalStiffness`.

<!-- NAMED-DIMENSIONS -->
`Length`, `Mass`, `Time`, `Current`, `Temperature`, `AmountOfSubstance`, `LuminousIntensity`, `Angle`, `SolidAngle`, `Money`, `Area`, `Volume`, `Frequency`, `Force`, `Energy`, `Power`, `Pressure`, `Voltage`, `Charge`, `Capacitance`, `Resistance`, `Conductance`, `Inductance`, `MagneticFlux`, `MagneticFluxDensity`, `LuminousFlux`, `Illuminance`, `AbsorbedDose`, `AngularVelocity`, `DynamicViscosity`, `MomentOfInertia`, `Density`, `Velocity`, `Acceleration`, `ForceDensity`, `ThermalConductivity`, `SpecificHeat`, `ThermalExpansion`, `ElectricResistivity`, `ElectricalConductivity`, `DielectricStrength`, `Stiffness`, `TranslationalStiffness`, `RotationalStiffness`, `Torque`, `RotationalDamping`, `TranslationalDamping`, `AbsorptionCoeff`, `Curvature`, `FractureToughness`, `Impulse`, `Momentum`, `AngularAcceleration`.

## What Reify Prints, Reify Reads

Every unit label Reify prints, whether in `reify eval` output, in a diagnostic or in the GUI's unit
picker, reads back as the same dimension and scale. `reify eval` prints a torque as
`5 m^2·kg·s^-2·rad^-1`. Glued to its number with no space, `5m^2·kg·s^-2·rad^-1` is the same torque,
so a printed value can be pasted back into a file.

`·` (U+00B7, the middle dot) is accepted as unit multiplication, so a pasted `5N·m/rad` is
`5N*m/rad`. It is a unit operator only: `5 · 3` is a syntax error. Write `*` between numbers.

The curated labels, meaning the GUI's unit ladders and the `@display` vocabulary, are plain ASCII:
`mm^2`, `kg/m^3`, `g/cm^3`, and `L` for litres. Superscript characters are not read there.

**`@display` labels changed spelling.** `@display("mm^2")` is now the accepted spelling.
`@display("mm²")`, which was accepted before the labels became ASCII, is now an error that names the
fix:

```text
@display("mm²") is not a valid display unit for dimension Area; did you mean "mm^2"?
```

No `.ri` file in this repository used a superscript label, so nothing shipped needed changing.

```reify
import std.prelude

structure def Tank {
    @display("mm^2")
    let port_area : Area = 20mm * 30mm
    @display("kg/m^3")
    param density : Density = 7850kg/m^3
    @display("L")
    param capacity : Volume = 2L

    // A pasted middle dot, and a label exactly as `reify eval` prints it.
    param pasted  : Torque = 5N·m/rad
    param printed : Torque = 5m^2·kg·s^-2·rad^-1
}
```

```reify-invalid
structure def OldLabel {
    @display("mm²")
    let port_area : Area = 20mm * 30mm
}
```

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose.
     Same format as the SYNC notes above: every cite WHOLE on ONE line as `<path>::<fn_name>`.

  every label a unit surface emits reads back to its dimension and scale — PINNED by
    crates/reify-compiler/tests/harness_units/unit_label_round_trip.rs::every_label_a_unit_surface_emits_reads_back_to_its_dimension_and_scale
  `·` is unit multiplication, matching its `*` twin — PINNED by
    crates/reify-compiler/tests/harness_units/unit_middot_mul_tests.rs::middot_shapes_no_other_layer_covers_match_their_star_twins
  `L` is a Volume unit — PINNED by
    crates/reify-compiler/tests/harness_units/volume_unit_tests.rs::l_litre_unit_resolves_to_volume
  the ASCII @display vocabulary, and the did-you-mean hint on a superscript label — PINNED by
    crates/reify-compiler/src/annotations/display.rs::display_label_vocabulary_is_ascii_after_the_curated_relabel
    crates/reify-compiler/src/annotations/display.rs::superscript_display_label_error_hints_the_ascii_spelling
  the whole quoted @display message as `reify check` renders it, `5 · 3` being a syntax error,
    and the `reify eval` rendering of a torque — UNPINNED here; measured with the 2026-12-15
    release binary. -->

## Temperature Handling

`degC` and `degF` are offset units:
```reify-fragment
param max_temp : Temperature = 150degC        // Absolute: 423.15 K
param delta_t  : TemperatureDiff = 20degC      // Difference: 20 K
```

- `Temperature + TemperatureDiff → Temperature` (valid)
- `Temperature - Temperature → TemperatureDiff` (valid)
- `Temperature + Temperature` → type error

## The Construction Boundary

Giving a material its stiffness (Young's modulus) or density, setting a speed limit or an
acceleration limit, writing a `param` default: each fills a slot declared with a dimension, and
that is why a plain number is not accepted there.
Worked, compile-gated exemplar: `examples/best_practices/dimensioned_construction.ri`.

A value may fill a slot declared with a dimension only when its own type has the **same**
dimension. A `Length` slot (`Scalar[m]`) takes `50mm`, and nothing that is not a length. Four
kinds of value are rejected there:

- **a bare number** — it is dimensionless. It is not "mm by default": there is no default unit
  system;
- **bare `0`** — it is not special-cased;
- **a quantity of another dimension** — `2.7kg` at a `Density` slot;
- **a non-scalar** — `"light"`.

This is a rule, not a style preference. Each one is a compile error, so `reify check` exits 1.

| Position | Rejected example | Code |
|---|---|---|
| constructor field (call argument or `sub` block field) | `Steel(density: 7850)` | `ArgTypeMismatch` |
| `param` default | `param width : Length = 50` | `ParamDefaultTypeMismatch` |
| annotated `let` | `let wall : Length = 0` | `LetAnnotationTypeMismatch` |
| `constraint def` argument | `constraint MinWall(w: 3)` | `ConstraintArgTypeMismatch` |

Spelled right, at every position:

```reify
structure def Steel {
    param density   : Density  = 7850kg/m^3
    param max_speed : Velocity = 300mm/s
}

constraint def MinWall {
    param w : Length
    w > 0mm
}

structure def Bracket {
    param width : Length = 50mm
    param ratio : Real   = 1.0
    let wall    : Length = 2mm
    let steel = Steel(density: 7900kg/m^3, max_speed: 250mm/s)
    sub base : Steel { density = 7800kg/m^3 }
    constraint MinWall(w: wall)
}
```

A `Real` slot is dimensionless, so it takes a bare number, an `Int` included.

Spelled bare, each offending line naming the code it reports:

```reify-invalid
structure def Steel {
    param density   : Density  = 7850kg/m^3
    param max_speed : Velocity = 300mm/s
}

constraint def MinWall {
    param w : Length
    w > 0mm
}

structure def Bracket {
    param width : Length = 50              // ParamDefaultTypeMismatch: a bare number
    param ratio : Real   = 1               // a Real slot is dimensionless, so this is fine
    let wall    : Length = 0               // LetAnnotationTypeMismatch: bare 0 is not special-cased
    let steel = Steel(density: 7850)       // ArgTypeMismatch: a bare number
    let alloy = Steel(density: 2.7kg)      // ArgTypeMismatch: another dimension
    let foam  = Steel(density: "light")    // ArgTypeMismatch: not a scalar
    sub base : Steel { max_speed = 300 }   // ArgTypeMismatch: a sub block field
    constraint MinWall(w: 3)               // ConstraintArgTypeMismatch
}
```

The rule is about scalar slots. A `Point3`, `Vector3`, `Matrix`, `Tensor` or `Field` slot checks
its quantity by its own convention, stated once in `crates/reify-core/src/ty.rs` ("Point / Vector
quantity-slot convention").

### Writing a compound quantity: two spellings

The compound-unit literal — `300mm/s`, `7850kg/m^3`, `2000mm/s^2` — is the standard spelling, and
it works in every structure position above. It needs the unit registry, though, and a `fn` body
and a `fn` parameter default compile without one, whatever the module imports. There it is an
error: `compound unit expression requires a unit registry in scope`. Write the compositional form
instead, `300.0 * 1mm / 1s`: the same value, the same type. The stdlib's own constants are `fn`s
written this way: `STANDARD_GRAVITY()` is `9.80665 * 1m / (1s * 1s)`.

```reify
fn rapid_speed() -> Velocity { 300.0 * 1mm / 1s }

fn feed_or(v : Velocity = 50.0 * 1mm / 1s) -> Velocity { v }

structure def Gantry {
    param travel : Velocity     = rapid_speed()
    param feed   : Velocity     = feed_or()
    param cruise : Velocity     = 250mm/s
    param accel  : Acceleration = 2000mm/s^2
}
```

<!-- SYNC: what verifies this section. One cite per line, written whole.
  every rejection reports the code its annotation names, and all four positions are shown —
    PINNED by
    construction_boundary_chunk_smoke.rs::units_construction_boundary_rejections_carry_the_codes_they_name
  an Int at a Real slot is accepted — PINNED by that same test only while the reify-invalid
    fence keeps its unannotated `param ratio : Real = 1` line, which must compile clean; nothing
    requires the line to stay, and the spelled-right fence writes `1.0`
  each rejection makes `reify check` exit 1 — UNPINNED at the CLI seam: the chunk tests compile
    in-process and never run the binary. Measured 2026-12-02 with a release build of the warm
    base: exit 1 on this section's reify-invalid fence (7 errors) and on those of parameters.md
    and structures.md (3 each). Re-verify before relying on it.
  both spelled-right modules compile clean — PINNED by
    construction_boundary_chunk_smoke.rs::units_construction_boundary_spelled_right_compiles_clean
  a compound literal is an error in a fn body and a fn parameter default, which the chunk tests
    never compile — PINNED by
    crates/reify-compiler/tests/harness_units/ri_literal_roundtrip.rs::compound_literals_do_not_compile_in_a_fn_body_or_fn_param_default -->

## Dimensioned Geometry Arguments

Geometry constructors take **dimensioned** lengths. At a length-semantic argument position — a box's
width, a fillet radius, a `translate` component, a polygon vertex coordinate — a bare number is
**rejected** with a diagnostic. It is not read as metres, and it is not read as millimetres.

That rejection is the whole point. The alternative — silently reading a bare `20` as the SI base
unit — would turn `box(20, 20, 10)` into a **20-metre** part where the author meant `20mm`: a
**1000x scale error** that nothing downstream catches, because the model stays perfectly
self-consistent at the wrong size. A rejected literal is the only place that mistake is cheap.

**Bare `0` is not special-cased.** A zero length still has a dimension, so `box(0, 0, 0)` and
`translate(g, 0, 0, 5)` are rejected exactly like any other bare number. This is the one an author
expects to be exempt; it is not.

```reify
structure def Bracket {
    param plate_h : Length = 10mm

    // Every length-semantic argument carries a unit. A bare `20` is not
    // "20 by default" — it is rejected outright.
    let plate = box(20mm, 20mm, plate_h)

    // `mirror` carries both halves of the rule in one call: the ORIGIN is a
    // point of lengths, so bare `0` is rejected there too — while the NORMAL
    // is a Direction whose components stay bare.
    let mirrored = mirror(plate, point3(0mm, 0mm, 0mm), dir(1, 0, 0))

    // Dividing a length by a bare number preserves the length, so the
    // hand-centring idiom needs no extra unit on `-plate_h/2`.
    let centred = translate(plate, 0mm, 0mm, -plate_h/2)
}
```

**What it looks like when you get it wrong.** Each row pairs the rejected form with the migration
that replaces it. `g` stands for any let-bound geometry.

<!-- The ```reify-rejected info string is what scopes this block, matched BYTE-EXACTLY. It is
     deliberately NOT ```reify: the forms in the left column are meant to FAIL, and a ```reify
     fence is compiled with a zero-error assertion, so tagging this block ```reify would report
     "the documented migration does not compile" — the opposite of what is wrong.

     units_chunk_smoke.rs::documented_rejected_forms_are_actually_rejected scrapes these rows and
     runs the real compiler over BOTH columns: the left must produce an Error that names the
     offending argument and carries the migration hint, and the right must compile CLEAN. So a
     row whose migration stopped working is RED here, not stale advice.
     units_chunk_smoke.rs::bare_zero_is_not_special_cased additionally requires the D1 row below
     to still be present.

     SCOPED TO THE COMPILE LAYER. Every row here is rejected by the COMPILER, which is what that
     test can observe. Constructors rejected only at build/eval time are a separate block; do not
     move a row between the two without moving it in the tests as well.

     FORMAT IS LOAD-BEARING: one row per line, the two columns separated by the arrow
     (units_chunk_smoke.rs's ROW_SEPARATOR), never wrapped.
     `//` annotations are stripped before scraping, so a row may carry one. The test binds
     `let g = box(10mm, 10mm, 10mm)` around each form, which is what makes the `g` rows real. -->

```reify-rejected
box(20, 20, 10)                    -->  box(20mm, 20mm, 10mm)
box(0, 0, 0)                       -->  box(0mm, 0mm, 0mm)                    // D1: no special case for zero
translate(g, 0, 0, 5)              -->  translate(g, 0mm, 0mm, 5mm)
fillet(box(10mm, 10mm, 10mm), 1)   -->  fillet(box(10mm, 10mm, 10mm), 1mm)
```

Every rejection reads the same way — one diagnostic per offending argument, so a `box` with three
bare dimensions reports three:

```text
box: size_x argument expects Length, got Int; pass a dimensioned length such as `5mm`
```

The `pass a dimensioned length such as `5mm`` tail is `reify-core::units::LENGTH_MIGRATION_HINT`,
rendered by both the compile-time and the run-time check, so one authoring mistake reads identically
whichever layer catches it.

**Which command catches it.** `reify eval`, `reify build` and `reify check` all reject every form
above with exit 1. What differs under `reify check` is WHERE it stops, and that depends on which
layer owns the constructor's argument slots.

`box`, `translate` and `fillet` are checked by the **compiler**: `reify check` stops before
evaluating anything, so it prints no verdict. `helix`, `polygon`, `arc`, `line_segment`, `interp`,
`bezier` and `nurbs` have no compile-time length slot at all, and neither do the `point3` origin of
`mirror` and the `point3` pivot of `rotate_around`: their bare arguments are caught at build/eval
time, so `reify check` evaluates the constraints first, prints `All constraints satisfied.` beside
the `error:` lines, and still **exits 1**.

<!-- These rows are the SAME rule as the block above; they differ only in which layer sees them.
     The ```reify-rejected-at-eval tag is matched BYTE-EXACTLY and carries the OPPOSITE
     compile-layer assertion to the ```reify-rejected block:
     units_chunk_smoke.rs::documented_eval_only_rejections_are_invisible_to_the_compile_layer
     requires each left column here to compile with ZERO errors. If a compile-layer slot is ever
     added for one of these, that test goes RED and the row must move to the other block in the
     same commit — so this note cannot outlive the gap it warns about. Same row format.

     A ROW HAS ALREADY MOVED BOTH WAYS. `mirror` left this block when its 7-argument pivot triple
     gained compile-layer `ox`/`oy`/`oz` LENGTH slots, and came back when direction-typing ι-a
     replaced that form with `mirror(g, point3(..), dir(..))`: no compile-layer slot kind
     describes a point, so the `point3` origin is gated only at build, by `accept_length_point3`.

     Moving a row between the two blocks also moves its row in cli_check_bare_length_exit.rs to
     the other `Layer`. -->

```reify-rejected-at-eval
helix(10, 2, 50)                          -->  helix(10mm, 2mm, 50mm)
polygon(0, 0, 10, 0, 5, 10)               -->  polygon(0mm, 0mm, 10mm, 0mm, 5mm, 10mm)
mirror(g, point3(0, 0, 0), dir(1, 0, 0))  -->  mirror(g, point3(0mm, 0mm, 0mm), dir(1, 0, 0))  // the normal stays bare
```

The `mirror` row is the one to read twice: the origin `point3(0, 0, 0)` becomes
`point3(0mm, 0mm, 0mm)` while the normal `dir(1, 0, 0)` stays exactly as it was. One call, both
halves of the rule.

**So read `reify check`'s exit status and its `error:` lines, never its verdict line alone.**
`All constraints satisfied.` speaks for the declared constraints only. The exit gate is decision D3
of `docs/prds/v0_6/check-diagnostic-truthfulness.md`.

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose — so the
     unpinned ones are visibly unpinned rather than looking equally guarded.

     FORMAT IS LOAD-BEARING. Every cite is written WHOLE on ONE line as `<path>::<fn_name>`, never
     wrapped and never tabulated into a two-column layout.
     units_chunk_smoke.rs::cited_test_paths_in_the_units_chunk_resolve resolves each one against
     the tree — the file must exist and must declare that fn — so a renamed or deleted test is RED
     there rather than silently turning a PINNED row into a false claim.

  bare dimensions rejected, with the migration hint — PINNED by
    units_chunk_smoke.rs::documented_rejected_forms_are_actually_rejected
    crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs::bare_box_dimensions_drop_the_op_with_a_coded_error
  bare `0` is not special-cased (D1) — PINNED by
    units_chunk_smoke.rs::bare_zero_is_not_special_cased
    crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs::bare_zero_box_dimensions_are_not_special_cased
  one authoring mistake reported by BOTH layers, with distinct codes — PINNED by
    crates/reify-eval/tests/harness_geometry/modify_sweep_length_units_e2e.rs::bare_fillet_source_carries_both_layers_with_distinct_codes
  the eval-only constructors are invisible to the COMPILER — PINNED by
    units_chunk_smoke.rs::documented_eval_only_rejections_are_invisible_to_the_compile_layer
  `reify check` EXITS 1 with no verdict line on a bare argument to the compiler-checked
    constructors above, and 0 on its migration — PINNED at the CLI seam by
    crates/reify-cli/tests/harness_cli_check/cli_check_bare_length_exit.rs::check_exits_1_before_its_verdict_on_a_bare_compiler_checked_length
  `reify check` EXITS 1 after its verdict line on a bare argument to the eval-checked
    constructors above, and 0 on its migration — PINNED at the CLI seam by
    crates/reify-cli/tests/harness_cli_check/cli_check_bare_length_exit.rs::check_exits_1_after_its_verdict_on_a_bare_eval_checked_length
  a unit on a scale factor or a pattern count is rejected at eval — PINNED by
    crates/reify-eval/tests/harness_geometry/dimensionless_positions_units_e2e.rs::dimensioned_scale_factor_drops_the_op_with_a_coded_error
    crates/reify-eval/tests/harness_geometry/dimensionless_positions_units_e2e.rs::dimensioned_pattern_counts_drop_the_op_with_a_coded_error
    crates/reify-cli/tests/harness_cli/cli_eval_dimensionless_positions.rs::eval_dimensioned_scale_factor_exits_1_naming_scale
  a unit in a NURBS degree, point count, weight or knot is not reported (#9256) — UNPINNED, prose only.
  a vec3(..) in a DIRECTION-typed slot IS reported, dimensioned or not (direction-typing θ-b) —
    at check for the four directional selectors and arity-2 angle, PINNED by
    crates/reify-compiler/tests/harness_type_checking/selector_angle_direction_slot_tests.rs;
    at eval for offset_curve's direction, PINNED by
    crates/reify-eval/src/geometry_ops/tests.rs::compile_geometry_op_offset_curve_3arg_vector_is_rejected_with_the_dir_hint
  and at check for rotate's and rotate_around's axis and mirror's normal (direction-typing ι-a) —
    rotate's and mirror's PINNED by
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_vector_axis_is_rejected_with_the_dir_hint
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::mirror_vector_normal_is_rejected_with_the_dir_hint
    rotate_around's axis is the same Direction slot kind, not separately pinned
  and at check for linear_pattern's direction (direction-typing ι-c) — PINNED by
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::linear_pattern_vector_direction_is_rejected_with_the_dir_hint
  a dimensioned dir() component, dir(1mm, 0, 0), is rejected at eval — PINNED by
    crates/reify-cli/tests/harness_cli/cli_eval_dir_builtin.rs::eval_dimensioned_dir_exits_nonzero_with_a_dimension_error -->

**What legitimately stays bare.** Not every geometry argument is a length. Repeat counts, NURBS
weights, knot values, polynomial degrees, `scale` factors and indices are dimensionless by
construction, and putting a unit on one of them says something the author does not mean.

Counts and `scale` factors are **checked in both directions**: a unit on one is rejected at eval,
`DimensionedArgRejected`, so `scale(g, 2mm)` is an error rather than a scale by 0.002. NURBS
weights, knots, degrees and point counts are not checked yet (#9256); write them bare because it
is what you mean.

A direction is not one of these slots. It is a typed `Direction`, written `dir(x, y, z)` with bare
components, and both directions of the rule are enforced for it. The four directional selectors,
`angle`'s operands, `rotate`'s and `rotate_around`'s axis, `mirror`'s, `half_space`'s and `arc`'s
normal, `offset_curve`'s and `linear_pattern`'s direction, `linear_pattern_2d`'s two directions and
the direction of `revolve`, `revolve_full`,
`extrude_infinite` and `extrude_infinite_symmetric` take a typed operand, so a `vec3(…)` there, dimensioned or not, is rejected (at check for all but
`offset_curve`, at eval for `offset_curve`); write `dir(x, y, z)`. And a dimensioned component,
`dir(1mm, 0, 0)`, is rejected at eval as `DimensionedArgRejected`.

<!-- LENGTH-ARGS-XREF -->
**Which argument of which constructor is length-semantic** is catalogued per position in the
`geometry` chunk — topic `geometry` of `reify_language_reference` — constructor by constructor.
This section states the rule and the idiom; that one enumerates the positions — read it before
dimensioning an unfamiliar signature.

Worked, compile-gated exemplar: `examples/best_practices/dimensioned_arguments.ri`.

## Writing an Angle
<!-- ANGLE-ARGS-SECTION -->

An angle argument takes an `Angle`, so write its unit: `45deg` or `1.5rad`. At an angle position a
bare number is **rejected** with a diagnostic. It is not read as degrees, and it is not read as
radians. **Bare `0` is not special-cased** either: write `0deg`.

The rule covers these positions:

- the angle of `rotate`, `rotate_around`, `revolve`, `draft` and `circular_pattern`;
- `arc`'s start and end angles;
- the `tol` of the four directional selectors: `faces_by_normal`, `edges_parallel_to`,
  `faces_perpendicular_to` and `edges_perpendicular_to`;
- the optional `tol` of the five edge-class selectors: `top_edges`, `bottom_edges`,
  `vertical_edges`, `concave_edges` and `convex_edges`.

The selectors themselves are catalogued in the `topology` chunk — topic `topology` of
`reify_language_reference`.

**`circular_pattern` no longer reads a bare number as degrees.** It used to take a bare `360` as
360 degrees and warn about it. That warning is gone: a bare `360` is now an error like a bare angle
anywhere else. Write `360deg`.

```reify
structure def AngleArguments {
    let g = box(10mm, 10mm, 10mm)

    // Every angle carries its unit, `deg` or `rad`. Directions stay bare.
    let turned  = rotate(g, dir(0, 0, 1), 45deg)
    let pivoted = rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5rad)
    let ring    = revolve(rectangle(10mm, 5mm), point3(20mm, 0mm, 0mm), dir(0, 1, 0), 360deg)
    let quarter = arc(point3(0mm, 0mm, 0mm), 10mm, 0deg, 90deg, dir(0, 0, 1))
    let tapered = draft(g, faces_by_normal(g, dir(1, 0, 0), 1deg), 5deg, plane_xy(-5mm))
    let bolts   = circular_pattern(g, axis_z(point3(20mm, 0mm, 0mm)), 6, 360deg)
    let rims    = top_edges(g, 2deg)
}
```

`draft` is shown in its four-argument form, with the faces to draft selected explicitly. The
three-argument form, which drafts every face, fails at build today (#7824).

**What it looks like when you get it wrong.** Each row pairs the rejected form with the same call
dimensioned. `g` stands for any let-bound geometry.

<!-- The ```reify-rejected-angle info string scopes this block, matched BYTE-EXACTLY. It is a tag
     of its own, not more rows of the ```reify-rejected block above: that block's rows are held to
     the LENGTH slot's diagnostic and hint, and these to the ANGLE slot's, so an angle row there
     would fail for the wrong reason.

     units_chunk_smoke.rs::documented_bare_angle_forms_are_actually_rejected scrapes these rows and
     runs the real compiler over BOTH columns: the left must produce an Error that names its angle
     argument and carries the angle migration hint, and the right must compile CLEAN. It also
     requires a row opening with each gated call its ANGLE_GATED_CALLEES lists, so the position
     list above cannot lose a position's executable row.

     FORMAT IS LOAD-BEARING, exactly as for the block above: one row per line, the two columns
     separated by the arrow, never wrapped. `//` annotations are stripped before scraping. The
     test binds `let g = box(10mm, 10mm, 10mm)` around each form. -->

```reify-rejected-angle
rotate(g, dir(0, 0, 1), 45)                                               -->  rotate(g, dir(0, 0, 1), 45deg)
rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5)                -->  rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5rad)
revolve(rectangle(10mm, 5mm), point3(20mm, 0mm, 0mm), dir(0, 1, 0), 360)  -->  revolve(rectangle(10mm, 5mm), point3(20mm, 0mm, 0mm), dir(0, 1, 0), 360deg)
arc(point3(0mm, 0mm, 0mm), 10mm, 0, 90, dir(0, 0, 1))                     -->  arc(point3(0mm, 0mm, 0mm), 10mm, 0deg, 90deg, dir(0, 0, 1))  // two diagnostics; bare 0 included
draft(g, faces_by_normal(g, dir(1, 0, 0), 1deg), 5, plane_xy(-5mm))       -->  draft(g, faces_by_normal(g, dir(1, 0, 0), 1deg), 5deg, plane_xy(-5mm))
circular_pattern(g, axis_z(point3(20mm, 0mm, 0mm)), 6, 360)               -->  circular_pattern(g, axis_z(point3(20mm, 0mm, 0mm)), 6, 360deg)  // no longer read as degrees
faces_by_normal(g, dir(0, 0, 1), 0.01)                                    -->  faces_by_normal(g, dir(0, 0, 1), 0.01rad)
top_edges(g, 2)                                                           -->  top_edges(g, 2deg)
```

Every rejection reads the same way, one diagnostic per bare angle, naming the argument:

```text
rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad`
```

The tail after the semicolon is `reify-core::units::ANGLE_MIGRATION_HINT`, so every angle position
gives the same advice.

**Which command catches it.** Every row above is rejected by the **compiler**. `reify check` stops
before evaluating anything: it prints the `error:` lines and no verdict line, and exits 1.

**Honest scope.** The rule covers geometry operations and topology selectors, not every place an
angle can appear. `sin(2.5)` is still accepted (see the honest-scope note under "Turning a Ratio
into an Angle" below), and so is a bare angle in `orient_axis_angle` and `orient_euler`, which read
it as radians. Write the unit there anyway: it says what you mean.

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose.
     Same format as the SYNC note above: every cite WHOLE on ONE line as `<path>::<fn_name>`,
     resolved by units_chunk_smoke.rs::cited_test_paths_in_the_units_chunk_resolve.

  every documented bare angle rejected, naming its argument, with the angle hint, and every
    migration compiles clean — PINNED by
    units_chunk_smoke.rs::documented_bare_angle_forms_are_actually_rejected
  the quoted diagnostic is one the compiler emits for those rows — PINNED by
    units_chunk_smoke.rs::quoted_angle_diagnostic_is_one_the_compiler_emits
  each producer's bare angle rejected at the compile layer — PINNED by
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_bare_angle_is_rejected_naming_the_angle
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_around_bare_angle_is_rejected_naming_the_angle
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::revolve_bare_angle_is_rejected_naming_the_angle
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::arc_bare_angles_are_both_rejected_in_one_pass
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::draft_bare_angle_is_rejected_at_both_arity_forms
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::circular_pattern_bare_angle_is_rejected
  a selector tol is an ANGLE slot carrying the full hint — PINNED by
    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::angle_slot_rejection_carries_the_migration_hint
    crates/reify-compiler/tests/harness_type_checking/edge_class_selector_typing_tests.rs::a_length_at_the_tol_slot_is_one_angle_mismatch
  circular_pattern's bare 360 is an error, no longer degrees — PINNED by
    crates/reify-eval/tests/circular_pattern_angle.rs::circular_pattern_bare_360_is_rejected
  `reify check` EXITS 1 with no verdict line on these rows — UNPINNED at the CLI seam;
    measured with the 2026-12-15 release binary on every row.
  `orient_axis_angle` / `orient_euler` read a bare angle as radians — UNPINNED, measured. -->

## Torque, Energy and the Angle Dimension
<!-- TORQUE-SECTION -->

Angle is the 8th base dimension, not dimensionless. That is what keeps a torque apart from an
energy: both are a force times a length, and a torque is that per radian of turn. Trig functions
are typed the same way: `sin : Angle → Dimensionless`.

**How to write a torque:** `5Nm` or `5N*m/rad`, which are the same value. `Nm` is case-distinct
from `nm`, so `5nm` is five nanometres, a Length.

**Why `5N*m` is not a torque.** Work is `tau * theta`, and `theta` carries `rad`, so `tau` must
carry `rad^-1` for the product to be an Energy. `5N*m` has no angle divisor, so it IS an Energy,
the same value as `5J`. Adding a torque to an energy is a type error, and so is declaring one as the
other:

```reify-invalid
import std.prelude

structure def MotorRating {
    param rated  : Torque = 5N*m        // an Energy: no angle divisor
    param stored : Energy = 5N*m/rad    // a Torque: the reverse mistake
}
```

```text
parameter 'rated' declared `Scalar[Torque]` but its initializer evaluates to `Scalar[Energy]`; declared type and initializer dimension must agree; torque in Reify carries an angle divisor — write `5N*m/rad` or `5Nm`, not `5N*m` (which is Energy)
parameter 'stored' declared `Scalar[Energy]` but its initializer evaluates to `Scalar[Torque]`; declared type and initializer dimension must agree; `N*m/rad` is Torque; an energy is `N*m` (or `J`)
```

Each names both dimensions and then the spelling to write instead.

`N`, `J` and `Nm` are standard-library units, so a file that writes them needs `import std.prelude`,
which brings in both `std.si_units` (`N`, `J`) and `std.units` (`Nm`). Without it, `reify check`
names the import to add. The dimension names `Torque` and `Energy` are built in and need no import.

```reify
import std.prelude

structure def Motor {
    param rated : Torque = 5Nm
    param peak  : Torque = 12N*m/rad

    // A torque times the angle it turns through is an energy.
    let work : Energy = rated * 90deg
    let lift : Energy = 5J
}
```

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose.
     Same format as the SYNC notes above: every cite WHOLE on ONE line as `<path>::<fn_name>`.

  the quoted diagnostics are what the compiler prints for the invalid sample — PINNED by
    units_chunk_smoke.rs::torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints
  the two teaching hints, and that every spelling they teach compiles — PINNED by
    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs::energy_at_torque_param_names_both_dimensions_and_teaches_the_angle_divisor
    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs::torque_at_energy_param_names_both_dimensions_and_teaches_the_energy_spelling
    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs::every_spelling_the_energy_torque_hints_teach_compiles_clean
  `Nm` is a Torque equal to `N*m/rad`, case-distinct from `nm` — PINNED by
    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_torque_is_case_distinct_from_nm_nanometre
    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_equals_n_times_m_per_rad_and_is_not_energy
  a file writing `N`, `J` or `Nm` needs `import std.prelude` — UNPINNED for these fences: the
    fence gate compiles with the whole stdlib in scope, so it cannot see a missing import.
    Measured with `reify check`. -->

## Turning a Ratio into an Angle (and Back)

When you have a geometric ratio and want an angle — or you have an angle and want a plain number, an arc length, or a rate — you write the crossing yourself: **multiply by `1rad`** to enter Angle, **divide by `1rad`** to leave it. `rad` never appears out of a quotient on its own.

**Which ratio, though.** This crossing is for an **arc-measure** ratio — `s / r`, a length over a length that *is* an angle in radians. A **trigonometric** ratio already has a named producer and needs no crossing: `atan`, `atan2`, `asin`, `acos` and the geometry `angle` / `angle_between_surfaces` queries all return `Angle` directly. Do not put `* 1rad` on a producer's result. On an *annotated* binding that is a hard error — `let bad : Angle = atan(o / a) * 1rad` declares `rad` but computes `rad^2`. Everywhere else the compiler stays quiet: unannotated, `let unann = atan(o / a) * 1rad` checks green and evaluates to `1.19… rad^2`; and on the **argument** side `atan((o / a) * 1rad)` also checks green, returning the same `1.19… rad` as `atan(o / a)` — the `rad` ignored rather than consumed. Picking the wrong one of the two readings is silent as well: for `o / a = 2.5`, `atan(o / a)` is `1.19… rad` and `(o / a) * 1rad` is `2.5 rad`, and both typecheck. `* 1rad` is one row of the crossing catalogue, not the whole of it.

```reify-fragment
let s : Length     = 5mm                 // an arc measured along the rim
let r : Length     = 2mm                 // its radius

let theta : Angle  = (s / r) * 1rad      // ENTER: ratio -> Angle       (2.5 rad)
let ratio          = theta / 1rad        // LEAVE: Angle -> plain ratio (2.5)
let arc   : Length = r * theta / 1rad    // round-trips back to s       (0.005 m)

let phi   : Angle  = 30deg               // an angle known independently
let arc2  : Length = r * phi / 1rad      // arc length s = r*phi/eta    (0.00104719… m)
```

`arc` recovers the `s` it started from — `r * (s/r)` is `s` by construction, so
it demonstrates the algebra but not the arithmetic. `arc2` is the direction an
author usually wants: an arc length computed from an angle that was *not* derived
from a ratio.

Always the **no-space** literal: `1rad`. The spaced form `1 rad` is `` Parse error: syntax error in structure body — if `rad` in `x` is a unit, it must follow its number with no whitespace: write `1rad` in place of `1 rad` ``.

This is not a style preference — the crossing is what makes the binding compile. On an annotated `param`/`let` whose initializer is an *expression*, omitting it is a hard error:

```reify-invalid
structure def MissingCrossing {
    param s     : Length = 5mm
    param r     : Length = 2mm
    param known : Angle  = 2.5rad    // an angle that DID cross properly

    // error: let binding 'theta' declared `Scalar[Angle]` but its
    //        initializer evaluates to `Real`
    let theta : Angle  = s / r

    // error: let binding 'arc' declared `Scalar[Length]` but its
    //        initializer evaluates to `Scalar[m·rad]`
    let arc   : Length = r * known
}
```

The sample is a complete module on purpose. Written as two bare top-level
`let`s it is a *syntax* error, and the compiler never reaches the dimensional
check that is the whole lesson — so the block would read as a demonstration of
something it never demonstrates.

The verbatim compiler wording for these is transcribed once, in the compile-gated exemplar `examples/best_practices/angle_crossings.ri` — treat that file as the canonical copy and this one as a paraphrase of the error *shape*.

Drop the annotation and the error becomes silence instead: `let arc = r * known` evaluates clean to `0.005 m·rad`, which is not a Length and will not compose with one.

Honest scope: this bites at annotated bindings, not universally. A bare *literal* at an annotated `param`/`let` is rejected too (`param theta : Angle = 2.5` errors `ParamDefaultTypeMismatch`), but `sin(2.5)` is still accepted. See "Enforcement honesty (D7)" in `docs/legibility/design-invariants.md`.

No field or tensor operator manufactures `rad` from a derivative — gradient, divergence, curl and laplacian stay pure quotient (`INV-AD-2 quotient-pure-derivative-algebra`). The catalogue of sites where `rad` legitimately enters is in `docs/legibility/design-invariants.md` under "Crossing catalogue and identities"; the governing rule is `INV-AD-1 angle-crossings-explicit`.

**Angular frequency is a different crossing** — the one to reach for to get from a frequency in `Hz` to an angular velocity in `rad/s`. `omega = 2*pi * f * 1rad` carries 2π rad/cycle, not the η = 1 rad above, and there is no `cycle` unit to write. `Frequency` and `AngularVelocity` are distinct types, so neither silently stands in for the other. See "The 2π rad/cycle distinction (D4)" in `docs/legibility/design-invariants.md`.

**Torque is `N·m/rad`** by the same crossing: work is `tau * theta` and `theta` carries `rad`, so `tau` must carry `rad^-1` for the product to close on Energy — see "Angle-crossing family (INV-AD-1..4)" in `docs/legibility/design-invariants.md`. How to *spell* a torque literal (`5Nm`, or `5N*m/rad`) is under "Torque, Energy and the Angle Dimension" above.

Worked, compile-gated exemplar: `examples/best_practices/angle_crossings.ri`.
