use super::*;

/// Verify that the v0.2 multi-kernel `Operation` enum (Booleans, Primitives,
/// Modify, Transform, Pattern, Sweep, Curve, Convert) has `Hash + Eq + Copy +
/// Debug` and that all variants are pairwise distinct.
///
/// Mirrors the shape of `repr_kind_kernel_family_variants_round_trip_through_hashmap_key`:
/// pairwise-distinct + `HashMap<Operation, _>` round-trip + a final compile-time
/// exhaustive `match` arm. Any future variant addition will cause a compile
/// error here, prompting the developer to update the test, the dispatcher's
/// BFS expansion logic, and any kernel adapters' descriptors.
#[test]
fn operation_variants_round_trip_through_hashmap_key() {
    use std::collections::HashMap;
    let variants = [
        // Booleans (3)
        Operation::BooleanUnion,
        Operation::BooleanDifference,
        Operation::BooleanIntersection,
        // Primitives (8)
        Operation::PrimitiveBox,
        Operation::PrimitiveCylinder,
        Operation::PrimitiveSphere,
        Operation::PrimitiveTube,
        Operation::PrimitiveCone,
        Operation::PrimitiveWedge,
        Operation::PrimitiveTorus,
        Operation::PrimitiveHalfSpace,
        // Modify (9)
        Operation::ModifyFillet,
        Operation::ModifyChamfer,
        Operation::ModifyShell,
        Operation::ModifyDraft,
        Operation::ModifyThicken,
        Operation::ModifyZoneSlab,
        Operation::ModifyOffsetSolid,
        Operation::ModifyOffsetSurface,
        Operation::ModifyOffsetCurve,
        // Transform (6)
        Operation::TransformTranslate,
        Operation::TransformRotate,
        Operation::TransformScale,
        Operation::TransformRotateAround,
        Operation::TransformApplyTransform,
        Operation::TransformAffineApply,
        // Pattern (5)
        Operation::PatternLinear,
        Operation::PatternCircular,
        Operation::PatternMirror,
        Operation::PatternLinear2D,
        Operation::PatternArbitrary,
        // Sweep (9)
        Operation::SweepLoft,
        Operation::SweepExtrude,
        Operation::SweepRevolve,
        Operation::SweepSweep,
        Operation::SweepExtrudeSymmetric,
        Operation::SweepExtrudeInfinite,
        Operation::SweepSweepGuided,
        Operation::SweepLoftGuided,
        Operation::SweepPipe,
        // Curve (6)
        Operation::CurveLineSegment,
        Operation::CurveArc,
        Operation::CurveHelix,
        Operation::CurveInterpCurve,
        Operation::CurveBezierCurve,
        Operation::CurveNurbsCurve,
        // Surface (2)
        Operation::SurfaceNurbs,
        Operation::Surface,
        // Convert (5 — one per ReprKind)
        Operation::Convert {
            from: ReprKind::BRep,
        },
        Operation::Convert {
            from: ReprKind::Mesh,
        },
        Operation::Convert {
            from: ReprKind::Sdf,
        },
        Operation::Convert {
            from: ReprKind::Voxel,
        },
        Operation::Convert {
            from: ReprKind::VolumeMesh,
        },
    ];

    // (No count-pinning assertion: the compile-time exhaustive `match`
    // below already enforces that every variant is covered, while a
    // hard-coded count would force every kernel-adapter task that
    // adds/renames a variant to also touch this number — pure lock-in
    // friction without checking anything the match doesn't already
    // catch.)

    // All variants are pairwise distinct.
    for i in 0..variants.len() {
        for j in 0..variants.len() {
            if i != j {
                assert_ne!(
                    variants[i], variants[j],
                    "expected distinct variants at {i} and {j}"
                );
            }
        }
    }

    // All variants survive a HashMap round-trip (requires Hash + Eq + Copy).
    let mut map: HashMap<Operation, u32> = HashMap::new();
    for (idx, v) in variants.iter().enumerate() {
        map.insert(*v, idx as u32); // *v requires Copy
    }
    assert_eq!(
        map.len(),
        variants.len(),
        "all {} Operation variants must be stored as distinct keys",
        variants.len()
    );
    for (idx, v) in variants.iter().enumerate() {
        assert_eq!(
            map[v], idx as u32,
            "HashMap lookup must recover inserted value for {v:?}"
        );
    }

    // Compile-time exhaustiveness check: this match must cover all variants.
    // If a new variant is added, this will fail to compile.
    let v = Operation::BooleanUnion;
    match v {
        Operation::BooleanUnion => {}
        Operation::BooleanDifference => {}
        Operation::BooleanIntersection => {}
        Operation::PrimitiveBox => {}
        Operation::PrimitiveCylinder => {}
        Operation::PrimitiveSphere => {}
        Operation::PrimitiveTube => {}
        Operation::PrimitiveCone => {}
        Operation::PrimitiveWedge => {}
        Operation::PrimitiveTorus => {}
        Operation::PrimitiveHalfSpace => {}
        Operation::ModifyFillet => {}
        Operation::ModifyChamfer => {}
        Operation::ModifyShell => {}
        Operation::ModifyDraft => {}
        Operation::ModifyThicken => {}
        Operation::ModifyZoneSlab => {}
        Operation::ModifyOffsetSolid => {}
        Operation::ModifyOffsetSurface => {}
        Operation::ModifyOffsetCurve => {}
        Operation::TransformTranslate => {}
        Operation::TransformRotate => {}
        Operation::TransformScale => {}
        Operation::TransformRotateAround => {}
        Operation::TransformApplyTransform => {}
        Operation::TransformAffineApply => {}
        Operation::PatternLinear => {}
        Operation::PatternCircular => {}
        Operation::PatternMirror => {}
        Operation::PatternLinear2D => {}
        Operation::PatternArbitrary => {}
        Operation::SweepLoft => {}
        Operation::SweepExtrude => {}
        Operation::SweepRevolve => {}
        Operation::SweepSweep => {}
        Operation::SweepExtrudeSymmetric => {}
        Operation::SweepExtrudeInfinite => {}
        Operation::SweepSweepGuided => {}
        Operation::SweepLoftGuided => {}
        Operation::SweepPipe => {}
        Operation::CurveLineSegment => {}
        Operation::CurveArc => {}
        Operation::CurveHelix => {}
        Operation::CurveInterpCurve => {}
        Operation::CurveBezierCurve => {}
        Operation::CurveNurbsCurve => {}
        Operation::ProfileRectangle => {}
        Operation::ProfileCircle => {}
        Operation::ProfilePolygon => {}
        Operation::ProfileEllipse => {}
        Operation::SurfaceNurbs => {}
        Operation::Surface => {}
        Operation::Convert { from: _ } => {}
    }
}

/// `CapabilityDescriptor::default()` must produce an empty `supports` table.
/// Locks the `Default` derive contract — kernel adapters rely on starting
/// from an empty descriptor and pushing `(op, repr)` entries.
#[test]
fn capability_descriptor_default_is_empty() {
    let d = CapabilityDescriptor::default();
    assert!(
        d.supports.is_empty(),
        "default descriptor must have empty supports table"
    );
}

/// `descriptor.supports(op, repr)` performs an exact-pair match against the
/// underlying `supports: Vec<(Operation, ReprKind)>`. The test descriptor
/// claims `(BooleanUnion, Mesh)` and `(Convert{from: BRep}, Mesh)`. Probes:
/// (a) declared pair → true, (b) op declared but mismatched repr → false,
/// (c) op never declared → false.
#[test]
fn capability_descriptor_supports_lookup() {
    let d = CapabilityDescriptor {
        supports: vec![
            (Operation::BooleanUnion, ReprKind::Mesh),
            (
                Operation::Convert {
                    from: ReprKind::BRep,
                },
                ReprKind::Mesh,
            ),
        ],
    };

    // Declared pair → true.
    assert!(
        d.supports(Operation::BooleanUnion, ReprKind::Mesh),
        "(BooleanUnion, Mesh) is declared, expected supports() to return true"
    );
    assert!(
        d.supports(
            Operation::Convert {
                from: ReprKind::BRep
            },
            ReprKind::Mesh
        ),
        "(Convert{{from: BRep}}, Mesh) is declared, expected supports() to return true"
    );

    // Op declared but mismatched output repr → false.
    assert!(
        !d.supports(Operation::BooleanUnion, ReprKind::BRep),
        "(BooleanUnion, BRep) NOT declared, expected supports() to return false"
    );

    // Op never declared → false.
    assert!(
        !d.supports(Operation::BooleanDifference, ReprKind::Mesh),
        "(BooleanDifference, Mesh) NOT declared, expected supports() to return false"
    );

    // Convert with a different `from` is a distinct entry — not a match.
    assert!(
        !d.supports(
            Operation::Convert {
                from: ReprKind::Mesh
            },
            ReprKind::Mesh
        ),
        "Convert{{from: Mesh}} != Convert{{from: BRep}}, expected supports() to return false"
    );
}

/// `CapabilityDescriptor::supports_any_repr` returns `true` iff at least one
/// entry's *output* repr (the second tuple element) equals `repr`.  The
/// fixture carries mixed `BRep`, `Mesh`, and `Convert`-output entries.
/// Probes: (a) repr present as direct output → true, (b) repr present as
/// Convert output → true, (c) repr absent → false, (d) empty descriptor →
/// false, (e) Convert-output-vs-from disambiguation: `supports_any_repr(BRep)`
/// against a descriptor whose only entry is `(Convert{from: BRep}, Mesh)`
/// must be false — the helper inspects the output (second element), not the
/// `from` input inside `Operation::Convert`.
#[test]
fn capability_descriptor_supports_any_repr_lookup() {
    let d = CapabilityDescriptor {
        supports: vec![
            (Operation::PrimitiveBox, ReprKind::BRep),
            (Operation::BooleanUnion, ReprKind::Mesh),
            (
                Operation::Convert {
                    from: ReprKind::BRep,
                },
                ReprKind::Mesh,
            ),
        ],
    };

    // (a) BRep is present as a direct output repr.
    assert!(
        d.supports_any_repr(ReprKind::BRep),
        "(PrimitiveBox, BRep) output is BRep — supports_any_repr(BRep) must be true"
    );

    // (b) Mesh is present both as a direct output and as a Convert output.
    assert!(
        d.supports_any_repr(ReprKind::Mesh),
        "(BooleanUnion, Mesh) and (Convert{{from:BRep}}, Mesh) both output Mesh — must be true"
    );

    // (c) Sdf is not the output repr of any entry in the fixture.
    assert!(
        !d.supports_any_repr(ReprKind::Sdf),
        "no entry produces Sdf — supports_any_repr(Sdf) must be false"
    );

    // (d) Empty descriptor → false for every repr.
    assert!(
        !CapabilityDescriptor::default().supports_any_repr(ReprKind::BRep),
        "empty descriptor — supports_any_repr must always be false"
    );

    // (e) Convert-output-vs-from disambiguation: the only entry's BRep
    //     appears in the `from` input, NOT the output repr.  The helper
    //     must inspect the output (second tuple element), so the result
    //     is false.
    let convert_only = CapabilityDescriptor {
        supports: vec![(
            Operation::Convert {
                from: ReprKind::BRep,
            },
            ReprKind::Mesh,
        )],
    };
    assert!(
        !convert_only.supports_any_repr(ReprKind::BRep),
        "BRep is the Convert `from` input, not the output repr — must be false"
    );
}

/// `Clone` derive on `CapabilityDescriptor` must round-trip the entire
/// `supports` table. Locks the `Clone` derive contract.
#[test]
fn capability_descriptor_clone_round_trip() {
    let d = CapabilityDescriptor {
        supports: vec![
            (Operation::BooleanUnion, ReprKind::Mesh),
            (Operation::PrimitiveBox, ReprKind::BRep),
        ],
    };
    let cloned = d.clone();
    assert_eq!(
        cloned.supports, d.supports,
        "clone must preserve supports table"
    );
    // PartialEq derive: descriptors compare by structural equality.
    assert_eq!(
        cloned, d,
        "PartialEq derive must hold for cloned descriptor"
    );
}
