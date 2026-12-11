//! Kernel-free unit tests of how a relate member binds to its
//! `reify_builtins::RelationKind` (S6 γ, task #8830).
//!
//! A child file rather than a fifth in-file test module, following the
//! partition #10968 recommends for `relate_solve.rs`. The datums are hand-built
//! through `super::test_fixtures`, so no geometry kernel is involved.

use reify_core::{DiagnosticCode, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, Value};

use super::test_fixtures::{axis_v, plane_v, realized, relate_scope};
use super::{RealizedDatums, RelateScope, solve_relate_scope};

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
"#;

/// `MateScope`'s datums, seating the peg at identity: both planes face +z
/// through the origin, and both axes run along +z through it.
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

/// `MateScope` with its second member, the `concentric` call, rewritten by
/// `mutate`. The member stays a `Type::Relation` `FunctionCall`.
fn scope_with_second_member(mutate: impl FnOnce(&mut CompiledExpr)) -> RelateScope {
    let mut scope = relate_scope(SOURCE, "MateScope");
    let member = &mut scope.relations[1];
    assert!(
        matches!(member.kind, CompiledExprKind::FunctionCall { .. }),
        "MateScope's second member must compile to a FunctionCall"
    );
    mutate(member);
    assert_eq!(member.result_type, Type::Relation);
    scope
}

/// C2: an unknown relation stops being silent. A relation-typed call whose
/// `(name, argc)` resolves to no Relation row is not consumed as a relation
/// with no residual rows: it takes the skipped-member path and its diagnostic.
#[test]
fn a_relation_typed_call_with_no_relation_row_is_skipped_and_diagnosed() {
    let unregistered_name = scope_with_second_member(|member| {
        let CompiledExprKind::FunctionCall { function, .. } = &mut member.kind else {
            unreachable!("checked by scope_with_second_member");
        };
        function.name = "wibbly".to_string();
        function.qualified_name = "std::wibbly".to_string();
    });
    let unadmitted_arity = scope_with_second_member(|member| {
        let CompiledExprKind::FunctionCall { args, .. } = &mut member.kind else {
            unreachable!("checked by scope_with_second_member");
        };
        args.push(CompiledExpr::literal(Value::length(0.005), Type::length()));
    });

    for (case, scope) in [
        ("an unregistered name", unregistered_name),
        (
            "a registered relation at an arity its row does not admit",
            unadmitted_arity,
        ),
    ] {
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
        assert_eq!(
            solution.driving + solution.redundant,
            1,
            "{case}: only the flush relation is consumed, got {} driving + {} redundant",
            solution.driving,
            solution.redundant
        );
    }
}
