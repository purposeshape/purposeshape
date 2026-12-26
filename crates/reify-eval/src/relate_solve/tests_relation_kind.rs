//! Kernel-free unit tests of how a relate member binds to its
//! `reify_builtins::RelationKind` (S6 γ, task #8830).
//!
//! A child file rather than a fifth in-file test module, following the
//! partition #10968 recommends for `relate_solve.rs`. The datums are hand-built
//! through `super::test_fixtures`, so no geometry kernel is involved.

use std::collections::HashSet;

use reify_builtins::RelationKind;
use reify_constraints::relate_solve::{Operand, RelationInstance};
use reify_core::{DiagnosticCode, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, DatumAttrs, DatumForm, FaceSurfaceKind, Value};
use strum::IntoEnumIterator;

use super::test_fixtures::{axis_v, frame_v, plane_v, realized, realized_with_attrs, relate_scope};
use super::{
    RealizedDatums, RelateScope, StaticRelateFacts, build_relation_instances, describe_demand,
    solve_relate_scope, verify_static_scope,
};

const SOURCE: &str = r#"
structure Peg {
    let seat = rectangle(10mm, 10mm)
    let seat_plane : Plane = seat.plane
    let rod = cylinder(1mm, 10mm)
    let rod_axis : Axis = rod.axis
}

structure Block {
    let top = rectangle(10mm, 10mm)
    let top_plane : Plane = top.plane
    let rail = cylinder(1mm, 10mm)
    let rail_axis : Axis = rail.axis
}

structure MateScope {
    sub peg : Peg at auto
    sub block : Block

    relate {
        flush(peg.seat_plane, block.top_plane)
        concentric(peg.rod_axis, block.rail_axis)
    }
}

structure FixedMateScope {
    sub peg : Peg
    sub block : Block

    relate {
        flush(peg.seat_plane, block.top_plane)
        concentric(peg.rod_axis, block.rail_axis)
    }
}

structure FastenedScope {
    sub bush : Peg
    sub plate : Block

    relate {
        fasten(bush.frame, plate.frame)
    }
}
"#;

/// The datums of `MateScope` and `FixedMateScope`, seating the peg at
/// identity: both planes face +z through the origin, and both axes run along +z
/// through it.
fn seated_datums() -> RealizedDatums {
    let origin = (0.0, 0.0, 0.0);
    let z = (0.0, 0.0, 1.0);
    realized(&[
        ("peg", "seat_plane", plane_v(origin, z)),
        ("block", "top_plane", plane_v(origin, z)),
        ("peg", "rod_axis", axis_v(origin, z)),
        ("block", "rail_axis", axis_v(origin, z)),
    ])
}

/// `structure` (`MateScope` or `FixedMateScope`) with its second member, the
/// `concentric` call, rewritten by `mutate`. The member stays a
/// `Type::Relation` `FunctionCall`.
fn scope_with_second_member(structure: &str, mutate: fn(&mut CompiledExpr)) -> RelateScope {
    let mut scope = relate_scope(SOURCE, structure);
    let member = &mut scope.relations[1];
    assert!(
        matches!(member.kind, CompiledExprKind::FunctionCall { .. }),
        "{structure}'s second member must compile to a FunctionCall"
    );
    mutate(member);
    assert_eq!(member.result_type, Type::Relation);
    scope
}

/// Renames the `concentric` call to a name no Relation row carries.
fn rename_to_an_unregistered_name(member: &mut CompiledExpr) {
    let CompiledExprKind::FunctionCall { function, .. } = &mut member.kind else {
        unreachable!("checked by scope_with_second_member");
    };
    function.name = "wibbly".to_string();
    function.qualified_name = "std::wibbly".to_string();
}

/// Gives the `concentric` call a third argument. The compiler accepts
/// `concentric(peg.rod_axis, block.rail_axis, 5mm)`, so this shape is
/// reachable from `.ri` source.
fn add_a_third_argument(member: &mut CompiledExpr) {
    let CompiledExprKind::FunctionCall { args, .. } = &mut member.kind else {
        unreachable!("checked by scope_with_second_member");
    };
    args.push(CompiledExpr::literal(Value::length(0.005), Type::length()));
}

/// One way a relation-typed member misses its Relation row, and the cause each
/// seam's diagnostic must name for it.
struct RowMiss {
    case: &'static str,
    mutate: fn(&mut CompiledExpr),
    /// The cause the auto-ful seam's `RelateExpectsRelation` Error names.
    solve_cause: &'static str,
    /// The cause the zero-auto seam's `RelateStaticUnverifiable` Warning names.
    static_cause: &'static str,
}

const ROW_MISSES: [RowMiss; 2] = [
    RowMiss {
        case: "an unregistered name",
        mutate: rename_to_an_unregistered_name,
        solve_cause: "is not a direct call to a geometric relation",
        static_cause: "`wibbly` on peg.rod_axis and block.rail_axis could not be checked: \
                       this relate member is not a relation call",
    },
    RowMiss {
        case: "a registered relation at an arity its row does not admit",
        mutate: add_a_third_argument,
        solve_cause: "`concentric` expects 2 arguments, got 3",
        static_cause: "`concentric` on peg.rod_axis and block.rail_axis could not be checked: \
                       `concentric` expects 2 arguments, got 3",
    },
];

/// C2: an unknown relation stops being silent. A relation-typed call whose
/// `(name, argc)` resolves to no Relation row is not consumed as a relation
/// with no residual rows: it takes the skipped-member path and its diagnostic,
/// which names why the member missed.
#[test]
fn a_relation_typed_call_with_no_relation_row_is_skipped_and_diagnosed() {
    for miss in ROW_MISSES {
        let case = miss.case;
        let scope = scope_with_second_member("MateScope", miss.mutate);
        let solution = solve_relate_scope(&scope, &seated_datums());

        let skipped: Vec<&str> = solution
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::RelateExpectsRelation))
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            skipped.len(),
            1,
            "{case}: exactly one RelateExpectsRelation diagnostic, got {:?}",
            solution.diagnostics
        );
        assert!(
            skipped[0].contains("relate-block member 2"),
            "{case}: the diagnostic names the member's position: {}",
            skipped[0]
        );
        assert!(
            skipped[0].contains(miss.solve_cause),
            "{case}: the diagnostic names the cause {:?}: {}",
            miss.solve_cause,
            skipped[0]
        );
        assert_eq!(
            solution.driving + solution.redundant,
            1,
            "{case}: only the flush relation is consumed, got {} driving + {} redundant",
            solution.driving,
            solution.redundant
        );
    }
}

/// The zero-auto seam: a relation-typed call with no Relation row is still
/// COUNTED by the static verifier, never dropped, and reported as unverifiable
/// with the cause of its miss. The satisfied `flush` beside it stays verified.
#[test]
fn a_static_relation_typed_call_with_no_relation_row_is_counted_unverifiable() {
    for miss in ROW_MISSES {
        let case = miss.case;
        let scope = scope_with_second_member("FixedMateScope", miss.mutate);
        assert!(
            scope.auto_unknowns.is_empty(),
            "FixedMateScope must have no `at auto` sub"
        );
        let solution = verify_static_scope(&scope, &seated_datums());

        assert_eq!(
            solution.static_facts,
            Some(StaticRelateFacts {
                verified: 1,
                violated: 0,
                unverifiable: 1,
            }),
            "{case}: both members are counted, the missed one as unverifiable; \
             diagnostics {:?}",
            solution.diagnostics
        );
        let unverifiable: Vec<&str> = solution
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::RelateStaticUnverifiable))
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            unverifiable.len(),
            1,
            "{case}: exactly one RelateStaticUnverifiable diagnostic, got {:?}",
            solution.diagnostics
        );
        assert!(
            unverifiable[0].contains(miss.static_cause),
            "{case}: the warning names the member and the cause {:?}: {}",
            miss.static_cause,
            unverifiable[0]
        );
    }
}

/// A `kind` instance over two datum operands, which `describe_demand` never
/// reads, followed by `metrics` as its metric operands in declaration order.
fn instance(kind: RelationKind, metrics: &[Value]) -> RelationInstance {
    let datum = |sub: &str| Operand {
        sub: Some(sub.to_string()),
        attrs: None,
        datum: Value::Undef,
    };
    let mut operands = vec![datum("a"), datum("b")];
    operands.extend(metrics.iter().map(|metric| Operand {
        sub: None,
        attrs: None,
        datum: metric.clone(),
    }));
    RelationInstance {
        kind,
        operands,
        nominal_delta_dof: None,
    }
}

/// C2 / T17: every relation kind renders an explicit demand phrase, `fasten`'s
/// included. The table is closed over `RelationKind::iter()`, so a new kind is
/// noticed here as well as at `describe_demand`'s exhaustive match.
#[test]
fn describe_demand_names_every_relation_kind() {
    let mm = |v: f64| Value::length(v / 1000.0);
    let table: Vec<(RelationKind, Vec<Value>, &str)> = vec![
        (RelationKind::Concentric, vec![], "coincident (0 mm apart)"),
        (RelationKind::Coincident, vec![], "coincident (0 mm apart)"),
        (RelationKind::Flush, vec![], "coplanar (flush, 0 mm offset)"),
        (RelationKind::Parallel, vec![], "parallel"),
        (RelationKind::Antiparallel, vec![], "anti-parallel"),
        (RelationKind::Perpendicular, vec![], "perpendicular"),
        (RelationKind::On, vec![], "incident"),
        (
            RelationKind::Tangent,
            vec![mm(5.0)],
            "tangent (5 mm radius)",
        ),
        (
            RelationKind::Tangent,
            vec![mm(5.0), mm(7.0)],
            "tangent (5 mm and 7 mm radii — 12 mm between axes)",
        ),
        (RelationKind::Tangent, vec![], "tangent"),
        (RelationKind::Distance, vec![mm(5.0)], "5 mm apart"),
        (RelationKind::Distance, vec![], "a fixed distance apart"),
        (RelationKind::Offset, vec![mm(2.0)], "offset by 2 mm"),
        (RelationKind::Offset, vec![], "offset"),
        (
            RelationKind::Angle,
            vec![Value::angle(30f64.to_radians())],
            "at 30.0°",
        ),
        (RelationKind::Angle, vec![], "at a fixed angle"),
        (
            RelationKind::Fasten,
            vec![],
            "fastened (frames coincident: 0 mm apart, 0° relative rotation)",
        ),
    ];

    let mismatches: Vec<String> = table
        .iter()
        .filter_map(|(kind, metrics, expected)| {
            let rendered = describe_demand(&instance(*kind, metrics));
            (rendered != *expected).then(|| {
                format!("{kind:?} over {metrics:?}: expected {expected:?}, rendered {rendered:?}")
            })
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "demand phrases moved:\n{}",
        mismatches.join("\n")
    );

    let covered: HashSet<RelationKind> = table.iter().map(|(kind, _, _)| *kind).collect();
    let uncovered: Vec<RelationKind> = RelationKind::iter()
        .filter(|k| !covered.contains(k))
        .collect();
    assert!(
        uncovered.is_empty(),
        "every relation kind needs a pinned demand phrase; missing {uncovered:?}"
    );
}

/// C2 / T17 "fasten explicit", through the public seam: a violated `fasten` in a
/// zero-auto scope states what it demands, in geometry, rather than repeating
/// its own name.
#[test]
fn a_violated_fasten_names_its_demand() {
    let scope = relate_scope(SOURCE, "FastenedScope");
    // A shared origin, and bases 5° apart about +z.
    let origin = (0.0, 0.0, 0.0);
    let datums = realized(&[
        ("bush", "frame", frame_v(origin, 0.0)),
        ("plate", "frame", frame_v(origin, 5.0)),
    ]);

    let solution = verify_static_scope(&scope, &datums);

    let violated = solution
        .diagnostics
        .iter()
        .find(|d| d.code == Some(DiagnosticCode::RelateStaticViolated))
        .unwrap_or_else(|| {
            panic!(
                "frames 5° apart violate `fasten`; got {:?}",
                solution.diagnostics
            )
        });
    let expected = "`fasten` requires bush.frame and plate.frame fastened (frames coincident: \
                    0 mm apart, 0° relative rotation) — off by 5°";
    assert!(
        violated.message.contains(expected),
        "expected {expected:?} in {:?}",
        violated.message
    );
}

/// `MateScope`'s peers plus a metric scope: `offset` takes a trailing scalar.
fn source_with_offset_scope() -> String {
    format!(
        "{SOURCE}\nstructure OffsetScope {{\n    sub peg : Peg at auto\n    sub block : Block\n\n    \
         relate {{\n        offset(peg.seat_plane, block.top_plane, 5mm)\n    }}\n}}\n"
    )
}

/// solver-unification α — every DATUM operand of a built [`RelationInstance`]
/// carries its realized attributes, read through [`RealizedDatums::attrs`], and a
/// trailing metric operand carries none. The peg's and the block's cylinders
/// differ in radius, so a swapped lookup cannot pass.
#[test]
fn every_datum_operand_carries_its_realized_attributes() {
    let plane = DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Plane));
    let cylinder = |radius| DatumAttrs {
        radius: Some(radius),
        ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cylinder))
    };
    let origin = (0.0, 0.0, 0.0);
    let z = (0.0, 0.0, 1.0);
    let realized = realized_with_attrs(&[
        ("peg", "seat_plane", plane_v(origin, z), Some(plane)),
        ("block", "top_plane", plane_v(origin, z), Some(plane)),
        ("peg", "rod_axis", axis_v(origin, z), Some(cylinder(0.001))),
        (
            "block",
            "rail_axis",
            axis_v(origin, z),
            Some(cylinder(0.0011)),
        ),
    ]);

    let mate = relate_scope(SOURCE, "MateScope");
    let built = build_relation_instances(&mate, &realized);
    let attrs: Vec<Vec<Option<DatumAttrs>>> = built
        .instances
        .iter()
        .map(|i| i.operands.iter().map(|o| o.attrs).collect())
        .collect();
    assert_eq!(
        attrs,
        vec![
            vec![Some(plane), Some(plane)],
            vec![Some(cylinder(0.001)), Some(cylinder(0.0011))],
        ]
    );

    let source = source_with_offset_scope();
    let metric = relate_scope(&source, "OffsetScope");
    let built = build_relation_instances(&metric, &realized);
    let [instance] = built.instances.as_slice() else {
        panic!("one offset instance expected");
    };
    let attrs: Vec<Option<DatumAttrs>> = instance.operands.iter().map(|o| o.attrs).collect();
    assert_eq!(
        attrs,
        vec![Some(plane), Some(plane), None],
        "the trailing 5mm is a metric operand: {:?}",
        instance.operands
    );
}
