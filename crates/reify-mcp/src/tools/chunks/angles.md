# Angles and Torque

How to write an angle, and how to spell a torque. The rest of the unit system — dimensions,
literals, length arguments, and turning a ratio into an angle — is in the `units` chunk, topic
`units` of `reify_language_reference`.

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
     of its own, not more rows of the ```reify-rejected block in the `units` chunk: that block's rows are held to
     the LENGTH slot's diagnostic and hint, and these to the ANGLE slot's, so an angle row there
     would fail for the wrong reason.

     angles_chunk_smoke.rs::documented_bare_angle_forms_are_actually_rejected scrapes these rows and
     runs the real compiler over BOTH columns: the left must produce an Error that names its angle
     argument and carries the angle migration hint, and the right must compile CLEAN. It also
     requires a row opening with each gated call its ANGLE_GATED_CALLEES lists, so the position
     list above cannot lose a position's executable row.

     FORMAT IS LOAD-BEARING, exactly as for that block: one row per line, the two columns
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
edges_parallel_to(g, dir(0, 0, 1), 0.01)                                  -->  edges_parallel_to(g, dir(0, 0, 1), 0.01rad)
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
into an Angle" in the `units` chunk), and so is a bare angle in `orient_axis_angle` and `orient_euler`, which read
it as radians. Write the unit there anyway: it says what you mean.

Rotating a part by an angle, worked and compile-gated:
`examples/best_practices/angles_and_torque.ri`.

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose.
     Same format as the units chunk's SYNC notes: every cite WHOLE on ONE line as `<path>::<fn_name>`,
     resolved by angles_chunk_smoke.rs::cited_test_paths_in_the_angles_chunk_resolve.

  every documented bare angle rejected, naming its argument, with the angle hint, and every
    migration compiles clean — PINNED by
    angles_chunk_smoke.rs::documented_bare_angle_forms_are_actually_rejected
  the quoted diagnostic is one the compiler emits for those rows — PINNED by
    angles_chunk_smoke.rs::quoted_angle_diagnostic_is_one_the_compiler_emits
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

**How to write a torque**, such as a motor's torque rating: `5Nm` or `5N*m/rad`, which are the same
value. `Nm` is case-distinct from `nm`, so `5nm` is five nanometres, a Length.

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

Rating a torque, worked and compile-gated: `examples/best_practices/angles_and_torque.ri`.

<!-- SYNC: which claim in this section is pinned by an executable test, and which is prose.
     Same format as the SYNC note above: every cite WHOLE on ONE line as `<path>::<fn_name>`.

  the quoted diagnostics are what the compiler prints for the invalid sample — PINNED by
    angles_chunk_smoke.rs::torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints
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
