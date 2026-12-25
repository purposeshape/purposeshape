//! The `difference` peephole (task 5317): a difference whose right operand is
//! a `union_all(..)` fold — written inline or reached through one geometry
//! let — or ends in a pattern op compiles to ONE
//! `CompiledGeometryOp::BatchDifference { base, tools }` instead of a chain of
//! binary `Boolean` ops, so a kernel can subtract every tool in one pass.
//!
//! Every other difference keeps its `Boolean { op: Difference }` lowering, and
//! the fold's diagnostics are unchanged.

use reify_compiler::geometry_traits_inference::{
    InferredTraits, combine_difference, combine_union, infer_traits_for_op,
};
use reify_compiler::{
    BooleanOp, CompiledGeometryOp, CompiledModule, GeomRef, PatternKind, PrimitiveKind,
    RealizationDecl,
};
use reify_core::DiagnosticCode;
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Three translated through-hole cylinders, shared by several sources.
const HOLE_LETS: &str = r#"
    let a = translate(cylinder(2mm, 12mm), -10mm, 0mm, -6mm)
    let b = translate(cylinder(2mm, 12mm), 0mm, 0mm, -6mm)
    let c = translate(cylinder(2mm, 12mm), 10mm, 0mm, -6mm)
"#;

/// `structure def S { <HOLE_LETS> <body> }`.
fn structure_with(body: &str) -> String {
    format!("structure def S {{\n{HOLE_LETS}\n{body}\n}}\n")
}

/// Compile `source` as `reify check`'s front end does.
fn faithful_check(source: &str) -> FaithfulCheck {
    check_source_as("batch_difference_peephole", source)
}

/// Compile `source`, asserting it carries no Error diagnostic.
fn compile_clean(source: &str) -> CompiledModule {
    let check = faithful_check(source);
    let errors = check.errors();
    assert!(errors.is_empty(), "expected a clean compile, got errors: {errors:?}");
    check.entry().clone()
}

/// The realization named `name` in structure `S`.
fn realization<'m>(module: &'m CompiledModule, name: &str) -> &'m RealizationDecl {
    let template = module
        .templates
        .iter()
        .find(|t| t.name == "S")
        .unwrap_or_else(|| panic!("no template `S` in the compiled module"));
    template
        .realizations
        .iter()
        .find(|r| r.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "no realization `{name}` in S; have {:?}",
                template.realizations.iter().map(|r| &r.name).collect::<Vec<_>>()
            )
        })
}

/// Every geometry operand an op reads, in field order.
fn operand_refs(op: &CompiledGeometryOp) -> Vec<&GeomRef> {
    match op {
        CompiledGeometryOp::Primitive { .. }
        | CompiledGeometryOp::Curve { .. }
        | CompiledGeometryOp::Profile { .. }
        | CompiledGeometryOp::Surface { .. } => Vec::new(),
        CompiledGeometryOp::Boolean { left, right, .. } => vec![left, right],
        CompiledGeometryOp::Modify { target, .. }
        | CompiledGeometryOp::Transform { target, .. }
        | CompiledGeometryOp::Pattern { target, .. } => vec![target],
        CompiledGeometryOp::Sweep { profiles, .. } => profiles.iter().collect(),
        CompiledGeometryOp::Isosurface { grid, .. } => vec![grid],
        CompiledGeometryOp::BatchDifference { base, tools } => {
            std::iter::once(base).chain(tools).collect()
        }
    }
}

/// Every `GeomRef::Step` in `ops` names an EARLIER op of the same list.
fn assert_steps_point_backwards(ops: &[CompiledGeometryOp]) {
    for (i, op) in ops.iter().enumerate() {
        for r in operand_refs(op) {
            if let GeomRef::Step(s) = r {
                assert!(*s < i, "op {i} ({op:?}) reads Step({s}), not an earlier op");
            }
        }
    }
}

fn step_index(r: &GeomRef) -> usize {
    match r {
        GeomRef::Step(s) => *s,
        other => panic!("expected a GeomRef::Step operand, got {other:?}"),
    }
}

/// The realization's LAST op as `(base step, tool steps)`, asserting it is a
/// `BatchDifference`.
fn final_batch_difference(r: &RealizationDecl) -> (usize, Vec<usize>) {
    match r.operations.last() {
        Some(CompiledGeometryOp::BatchDifference { base, tools }) => {
            (step_index(base), tools.iter().map(step_index).collect())
        }
        other => panic!(
            "the last op of `{:?}` must be BatchDifference, got {other:?}; ops {:?}",
            r.name, r.operations
        ),
    }
}

fn is_boolean(op: &CompiledGeometryOp, which: BooleanOp) -> bool {
    matches!(op, CompiledGeometryOp::Boolean { op, .. } if *op == which)
}

fn has_any_boolean(ops: &[CompiledGeometryOp]) -> bool {
    ops.iter()
        .any(|op| matches!(op, CompiledGeometryOp::Boolean { .. }))
}

fn has_any_batch_difference(ops: &[CompiledGeometryOp]) -> bool {
    ops.iter()
        .any(|op| matches!(op, CompiledGeometryOp::BatchDifference { .. }))
}

fn assert_box_at(ops: &[CompiledGeometryOp], step: usize) {
    assert!(
        matches!(
            ops[step],
            CompiledGeometryOp::Primitive {
                kind: PrimitiveKind::Box,
                ..
            }
        ),
        "the base must be the box step, got {:?}",
        ops[step]
    );
}

fn assert_pattern_at(ops: &[CompiledGeometryOp], step: usize, kind: PatternKind) {
    assert!(
        matches!(&ops[step], CompiledGeometryOp::Pattern { kind: k, .. } if *k == kind),
        "tool step {step} must be a {kind:?} pattern, got {:?}",
        ops[step]
    );
}

fn assert_translate_at(ops: &[CompiledGeometryOp], step: usize) {
    assert!(
        matches!(&ops[step], CompiledGeometryOp::Transform { .. }),
        "tool step {step} must be the translated hole, got {:?}",
        ops[step]
    );
}

/// The perforated-plate shape (examples/perforated_plate.ri):
/// `difference(box, union_all(grid_a, grid_b))`.
const PLATE_SOURCE: &str = r#"
structure def S {
    let plate = difference(
        box(40mm, 40mm, 4mm),
        union_all(
            linear_pattern_2d(
                translate(cylinder(2mm, 12mm), -10mm, -10mm, -6mm),
                dir(1, 0, 0), 3, 10mm,
                dir(0, 1, 0), 3, 10mm
            ),
            linear_pattern_2d(
                translate(cylinder(2mm, 12mm), -5mm, -5mm, -6mm),
                dir(1, 0, 0), 2, 10mm,
                dir(0, 1, 0), 2, 10mm
            )
        )
    )
}
"#;

// ── (1) the perforated-plate shape ──────────────────────────────────────────

#[test]
fn difference_of_a_union_all_of_patterns_is_one_batch_difference() {
    let module = compile_clean(PLATE_SOURCE);
    let plate = realization(&module, "plate");
    let ops = &plate.operations;

    let (base, tools) = final_batch_difference(plate);
    assert_box_at(ops, base);
    assert_eq!(tools.len(), 2, "one tool per union_all operand, got {tools:?}");
    assert!(tools[0] < tools[1], "tools keep argument order, got {tools:?}");
    for &t in &tools {
        assert_pattern_at(ops, t, PatternKind::Linear2D);
    }
    assert!(!has_any_boolean(ops), "no binary Boolean op remains; ops {ops:?}");
    assert_steps_point_backwards(ops);
}

// ── (2) a pattern right operand ─────────────────────────────────────────────

#[test]
fn difference_of_a_pattern_is_a_single_tool_batch_difference() {
    let module = compile_clean(&structure_with(
        "let plate = difference(box(40mm, 40mm, 4mm), \
         linear_pattern(translate(cylinder(2mm, 12mm), -10mm, 0mm, -6mm), dir(1, 0, 0), 3, 10mm))",
    ));
    let plate = realization(&module, "plate");
    let ops = &plate.operations;

    let (base, tools) = final_batch_difference(plate);
    assert_box_at(ops, base);
    assert_eq!(tools.len(), 1, "the pattern is the one tool, got {tools:?}");
    assert_pattern_at(ops, tools[0], PatternKind::Linear);
    assert!(!has_any_boolean(ops), "no binary Boolean op remains; ops {ops:?}");
    assert_steps_point_backwards(ops);
}

/// examples/m5_geometry_flange.ri: `difference(body, holes)` with
/// `let holes = circular_pattern(..)` takes the single-tool peephole.
#[test]
fn flange_example_difference_of_a_circular_pattern_let_is_a_batch_difference() {
    let source = include_str!("../../../../examples/m5_geometry_flange.ri");
    let check = check_source_as("m5_geometry_flange", source);
    let errors = check.errors();
    assert!(errors.is_empty(), "the flange example must compile cleanly: {errors:?}");
    let template = check
        .entry()
        .templates
        .iter()
        .find(|t| t.name == "BoltFlange")
        .expect("BoltFlange template");
    let geometry = template
        .realizations
        .iter()
        .find(|r| r.name.as_deref() == Some("geometry"))
        .expect("the `geometry` Solid param realization");
    let ops = &geometry.operations;

    let (base, tools) = final_batch_difference(geometry);
    assert!(
        matches!(
            ops[base],
            CompiledGeometryOp::Primitive {
                kind: PrimitiveKind::Cylinder,
                ..
            }
        ),
        "the base is the body cylinder, got {:?}",
        ops[base]
    );
    assert_eq!(tools.len(), 1, "the circular pattern is the one tool, got {tools:?}");
    assert_pattern_at(ops, tools[0], PatternKind::Circular);
    assert!(!has_any_boolean(ops), "no binary Boolean op remains; ops {ops:?}");
    assert_steps_point_backwards(ops);
}

// ── (3) geometry-let indirection ────────────────────────────────────────────

#[test]
fn difference_of_a_union_all_geometry_let_is_a_batch_difference() {
    let module = compile_clean(&structure_with(
        "let holes = union_all(a, b, c)\n\
         let plate = difference(box(40mm, 40mm, 4mm), holes)",
    ));
    let plate = realization(&module, "plate");
    let ops = &plate.operations;

    let (base, tools) = final_batch_difference(plate);
    assert_box_at(ops, base);
    assert_eq!(tools.len(), 3, "one tool per union_all operand, got {tools:?}");
    assert!(tools.windows(2).all(|w| w[0] < w[1]), "argument order, got {tools:?}");
    for &t in &tools {
        assert_translate_at(ops, t);
    }
    assert!(!has_any_boolean(ops), "no binary Boolean op remains; ops {ops:?}");
    assert_steps_point_backwards(ops);

    // The `holes` let itself is untouched: still the binary Union fold.
    let holes = realization(&module, "holes");
    assert!(
        !has_any_batch_difference(&holes.operations),
        "`holes` is not a difference; ops {:?}",
        holes.operations
    );
    assert_eq!(
        holes
            .operations
            .iter()
            .filter(|op| is_boolean(op, BooleanOp::Union))
            .count(),
        2,
        "union_all(a, b, c) on its own folds to two binary unions; ops {:?}",
        holes.operations
    );
}

// ── (4) a geometry-list fold ────────────────────────────────────────────────

#[test]
fn difference_of_a_union_all_over_a_generated_list_has_one_tool_per_element() {
    let module = compile_clean(&structure_with(
        "let plate = difference(box(40mm, 40mm, 4mm), \
         union_all(generate(3, |i| translate(cylinder(2mm, 12mm), i * 10mm, 0mm, -6mm))))",
    ));
    let plate = realization(&module, "plate");
    let ops = &plate.operations;

    let (base, tools) = final_batch_difference(plate);
    assert_box_at(ops, base);
    assert_eq!(tools.len(), 3, "one tool per list element, got {tools:?}");
    for &t in &tools {
        assert_translate_at(ops, t);
    }
    assert!(!has_any_boolean(ops), "no binary Boolean op remains; ops {ops:?}");
    assert_steps_point_backwards(ops);
}

// ── (5) unchanged shapes ────────────────────────────────────────────────────

#[test]
fn non_trigger_shapes_keep_the_binary_boolean_lowering() {
    let module = compile_clean(&structure_with(
        "let plain = difference(box(40mm, 40mm, 4mm), cylinder(2mm, 12mm))\n\
         let binary_union = difference(box(40mm, 40mm, 4mm), union(a, b))\n\
         let fold_alone = union_all(a, b, c)",
    ));

    let plain = realization(&module, "plain");
    assert!(
        is_boolean(plain.operations.last().unwrap(), BooleanOp::Difference),
        "difference(box, cylinder) stays a binary Difference; ops {:?}",
        plain.operations
    );

    let binary_union = realization(&module, "binary_union");
    let ops = &binary_union.operations;
    assert!(
        is_boolean(ops.last().unwrap(), BooleanOp::Difference),
        "a binary union is not a trigger; ops {ops:?}"
    );
    assert!(
        ops.iter().any(|op| is_boolean(op, BooleanOp::Union)),
        "the binary union is still emitted; ops {ops:?}"
    );

    let fold_alone = realization(&module, "fold_alone");
    assert!(
        is_boolean(fold_alone.operations.last().unwrap(), BooleanOp::Union),
        "a union_all that is no difference's right operand stays a Union fold; ops {:?}",
        fold_alone.operations
    );

    for r in [plain, binary_union, fold_alone] {
        assert!(
            !has_any_batch_difference(&r.operations),
            "`{:?}` must not take the peephole; ops {:?}",
            r.name,
            r.operations
        );
        assert_steps_point_backwards(&r.operations);
    }
}

// ── (6) nested unions are not flattened ─────────────────────────────────────

#[test]
fn a_union_inside_the_fold_stays_one_union_tool() {
    let module = compile_clean(&structure_with(
        "let plate = difference(box(40mm, 40mm, 4mm), union_all(union(a, b), c))",
    ));
    let plate = realization(&module, "plate");
    let ops = &plate.operations;

    let (base, tools) = final_batch_difference(plate);
    assert_box_at(ops, base);
    assert_eq!(tools.len(), 2, "union(a, b) and c, got {tools:?}");
    assert!(
        is_boolean(&ops[tools[0]], BooleanOp::Union),
        "the first tool is the binary union's step, got {:?}",
        ops[tools[0]]
    );
    assert_translate_at(ops, tools[1]);
    assert_eq!(
        ops.iter().filter(|op| is_boolean(op, BooleanOp::Union)).count(),
        1,
        "only the written binary union remains; ops {ops:?}"
    );
    assert_steps_point_backwards(ops);
}

// ── (7) diagnostics unchanged ───────────────────────────────────────────────

#[test]
fn an_empty_list_fold_still_reports_the_empty_fold_once() {
    let check = faithful_check(
        r#"
structure def S {
    let holes = generate(0, |i| cylinder(5mm, 20mm))
    let plate = difference(box(40mm, 40mm, 4mm), union_all(holes))
}
"#,
    );
    let errors = check.errors();
    assert_eq!(errors.len(), 1, "exactly one Error; got {errors:?}");
    assert_eq!(
        errors[0].code,
        Some(DiagnosticCode::GeometryListFoldEmpty),
        "the one Error is the empty fold; got {errors:?}"
    );
    let template = check
        .entry()
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("S");
    for r in template
        .realizations
        .iter()
        .filter(|r| r.name.as_deref() == Some("plate"))
    {
        assert!(r.operations.is_empty(), "plate lowers no op; got {:?}", r.operations);
    }
}

#[test]
fn a_non_geometry_fold_operand_reports_the_fold_slot() {
    let check = faithful_check(
        r#"
structure def S {
    let plate = difference(box(40mm, 40mm, 4mm), union_all(cylinder(2mm, 12mm), 5mm))
}
"#,
    );
    let errors = check.errors();
    assert_eq!(errors.len(), 1, "exactly one Error; got {errors:?}");
    assert_eq!(
        errors[0].code,
        Some(DiagnosticCode::GeometryOperandNotGeometry),
        "got {errors:?}"
    );
    assert!(
        errors[0].message.starts_with("union_all() argument 2 must be a geometry expression"),
        "the slot is the fold's own (op union_all, position 2); got {:?}",
        errors[0].message
    );
}

// ── (8) trait inference ─────────────────────────────────────────────────────

/// The traits of op `step` of `ops` (its own construction tree).
fn traits_at(ops: &[CompiledGeometryOp], step: usize) -> InferredTraits {
    infer_traits_for_op(&ops[..=step])
}

#[test]
fn a_batch_difference_infers_the_traits_of_the_difference_of_the_union() {
    let module = compile_clean(PLATE_SOURCE);
    let ops = &realization(&module, "plate").operations;
    let (base, tools) = final_batch_difference(realization(&module, "plate"));

    let expected = combine_difference(
        traits_at(ops, base),
        combine_union(traits_at(ops, tools[0]), traits_at(ops, tools[1])),
    );
    assert_eq!(infer_traits_for_op(ops), expected);
}
