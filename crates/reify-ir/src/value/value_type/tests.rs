use super::*;
use crate::value::LeafQuery;
use crate::value::test_fixtures::{
    make_affine_identity, make_axis, make_bbox, make_direction, make_frame,
    make_orientation_identity, make_plane, make_point3_length, make_point3_max, make_transform,
    make_vector3_length, make_vector3_unit_z, orient, sample_field_1d_fixture,
};
use reify_core::hash::ContentHash;
use reify_core::ty::SelectorKind;

/// Dimensioning an angle literal does not change the number any `as_f64`
/// consumer sees — the premise PRD
/// `docs/prds/v0_6/angle-units-surface-convergence.md` decision D2 rests on
/// (task 5777, angle-units α).
///
/// `as_f64`'s `Scalar` arm returns `si_value` verbatim, and
/// `Value::angle(r)` stores `r` as `si_value` with no scaling (`rad` has a
/// conversion factor of exactly 1.0). So `Value::angle(x)` and
/// `Value::Real(x)` are indistinguishable to every consumer that reads
/// through `as_f64`. The kernels are not among those consumers: no
/// `GeometryOp` field is a `Value`, and a typed angle is read by `.radians()`.
///
/// This is a CHARACTERIZATION pin, expected green against unchanged
/// production code. Its value is prospective: it is what would fail if
/// `as_f64` ever started scaling or rejecting dimensioned scalars, which
/// would otherwise silently re-dimension the whole migrated corpus.
///
/// The inputs are chosen to DISCRIMINATE, not to restate the migration:
/// the asserted property is value-independent, so repeating it over α's
/// four migrated constants would be the same assertion four times. `TAU` is
/// kept as one representative migrated value; the rest are the values that
/// would actually catch a future `as_f64` that scales or sanitises —
/// `MIN_POSITIVE` (any factor other than exactly 1.0 perturbs or flushes
/// it), `INFINITY` (a rejecting `as_f64` returns `None`), and `-0.0` (a
/// sanitising one drops the sign). `NAN` is deliberately absent: it is
/// never `assert_eq!`-comparable.
///
/// Compares are on BIT PATTERNS, never an epsilon and never bare `==` —
/// `==` cannot tell `-0.0` from `0.0`, so it would silently defeat the one
/// input that tests sign preservation.
#[test]
fn angle_and_real_agree_bit_exactly_under_as_f64() {
    for x in [
        std::f64::consts::TAU,
        0.0,
        -0.0,
        f64::MIN_POSITIVE,
        f64::INFINITY,
    ] {
        assert_eq!(
            Value::angle(x).as_f64().map(f64::to_bits),
            Value::Real(x).as_f64().map(f64::to_bits),
            "Value::angle({x}) and Value::Real({x}) must be indistinguishable \
             through as_f64 (PRD D2 behaviour-preservation premise)"
        );
        assert_eq!(
            Value::angle(x).as_f64().map(f64::to_bits),
            Some(x.to_bits()),
            "Value::angle({x}).as_f64() must return the source magnitude \
             unscaled, bit for bit — `rad` converts by a factor of exactly 1.0"
        );
        // Anti-vacuity: the pin above would also hold if BOTH sides
        // degenerated to a bare `Real`. Require the dimension to actually
        // be there.
        assert_eq!(
            Value::angle(x).dimension(),
            DimensionVector::ANGLE,
            "Value::angle({x}) must genuinely carry ANGLE dimension, else the \
             equivalence above passes vacuously"
        );
    }
}

// ── Value::StructureInstance variant (task 3540 / SIR-α) ─────────────────
mod structure_instance {
    use super::*;
    use crate::structure_type_id::StructureTypeId;

    /// Build a `Value::StructureInstance` with a fixed `type_id`/`version`
    /// and the given `(name, value)` field pairs.
    fn si(name: &str, version: u32, pairs: &[(&str, Value)]) -> Value {
        let fields: PersistentMap<String, Value> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: name.to_string(),
            version,
            fields,
        }))
    }

    #[test]
    fn construct_and_destructure() {
        let v = si("Steel_AISI_1045", 1, &[("youngs_modulus", Value::Real(205e9))]);
        match &v {
            Value::StructureInstance(data) => {
                assert_eq!(data.type_name, "Steel_AISI_1045");
                assert_eq!(data.version, 1);
                assert_eq!(
                    data.fields.get(&"youngs_modulus".to_string()),
                    Some(&Value::Real(205e9))
                );
            }
            other => panic!("expected StructureInstance, got {other:?}"),
        }
    }

    #[test]
    fn clone_preserves_nested_fields() {
        let v = si(
            "Beam",
            1,
            &[
                ("length", Value::length(1.0)),
                ("material", si("Steel_AISI_1045", 1, &[("e", Value::Real(2.0))])),
            ],
        );
        let c = v.clone();
        assert_eq!(v, c, "clone is structurally equal (PersistentMap sharing)");
    }

    #[test]
    fn partial_eq_is_field_order_insensitive() {
        let a = si("S", 1, &[("x", Value::Int(1)), ("y", Value::Int(2))]);
        let b = si("S", 1, &[("y", Value::Int(2)), ("x", Value::Int(1))]);
        assert_eq!(a, b, "PersistentMap content equality ignores insert order");
    }

    #[test]
    fn partial_eq_discriminates_name_version_and_fields() {
        let base = si("S", 1, &[("x", Value::Int(1))]);
        assert_ne!(base, si("T", 1, &[("x", Value::Int(1))]), "name differs");
        assert_ne!(base, si("S", 2, &[("x", Value::Int(1))]), "version differs");
        assert_ne!(
            base,
            si("S", 1, &[("x", Value::Int(2))]),
            "field value differs"
        );
        assert_ne!(
            base,
            si("S", 1, &[("x", Value::Int(1)), ("z", Value::Int(0))]),
            "extra field"
        );
    }

    #[test]
    fn content_hash_is_deterministic() {
        let v = si("S", 1, &[("a", Value::Int(1))]);
        assert_eq!(
            v.content_hash(),
            v.content_hash(),
            "content_hash is a deterministic pure function"
        );
    }

    #[test]
    fn content_hash_equal_for_equal_structures() {
        let a = si("S", 1, &[("a", Value::Int(1)), ("b", Value::Real(2.0))]);
        let b = si("S", 1, &[("a", Value::Int(1)), ("b", Value::Real(2.0))]);
        assert_eq!(a.content_hash(), b.content_hash());
    }

    #[test]
    fn content_hash_independent_of_field_insertion_order() {
        let a = si(
            "S",
            1,
            &[
                ("alpha", Value::Int(1)),
                ("beta", Value::Int(2)),
                ("gamma", Value::Int(3)),
            ],
        );
        let b = si(
            "S",
            1,
            &[
                ("gamma", Value::Int(3)),
                ("alpha", Value::Int(1)),
                ("beta", Value::Int(2)),
            ],
        );
        assert_eq!(
            a.content_hash(),
            b.content_hash(),
            "content_hash must sort fields by key before folding"
        );
    }

    #[test]
    fn content_hash_differs_on_name() {
        let a = si("Steel_AISI_1045", 1, &[("x", Value::Int(1))]);
        let b = si("Aluminium_6061_T6", 1, &[("x", Value::Int(1))]);
        assert_ne!(a.content_hash(), b.content_hash());
    }

    #[test]
    fn content_hash_differs_on_version() {
        let a = si("S", 1, &[("x", Value::Int(1))]);
        let b = si("S", 2, &[("x", Value::Int(1))]);
        assert_ne!(
            a.content_hash(),
            b.content_hash(),
            "@version(N) bump must invalidate the content hash"
        );
    }

    #[test]
    fn content_hash_differs_on_field_value() {
        let a = si("S", 1, &[("x", Value::Int(1))]);
        let b = si("S", 1, &[("x", Value::Int(2))]);
        assert_ne!(a.content_hash(), b.content_hash());
    }

    #[test]
    fn content_hash_distinct_from_map_lookalike() {
        // Linguistic Map-vs-Structure distinction: a Value::Map with the
        // same String→Value entry must not collide with a StructureInstance.
        let structure = si("S", 1, &[("x", Value::Int(1))]);
        let mut m = BTreeMap::new();
        m.insert(Value::String("x".to_string()), Value::Int(1));
        let map = Value::Map(m);
        assert_ne!(structure.content_hash(), map.content_hash());
    }
}

// ── Value::GeometryHandle variant (task 3604 / GHR-β) ────────────────────
mod geometry_handle {
    use super::*;
    use reify_core::identity::RealizationNodeId;
    use crate::geometry_id::GeometryHandleId;

    /// Build a `Value::GeometryHandle` with the given realization_ref,
    /// upstream_values_hash, and kernel_handle (realized, Some-wrapped).
    fn gh(entity: &str, index: u32, hash: [u8; 32], kernel_id: u64) -> Value {
        Value::GeometryHandle {
            realization_ref: RealizationNodeId::new(entity, index),
            upstream_values_hash: hash,
            kernel_handle: Some(GeometryHandleId(kernel_id)),
        }
    }

    #[test]
    fn construct_and_destructure() {
        let v = gh("Bracket", 0, [7u8; 32], 42);
        match &v {
            Value::GeometryHandle {
                realization_ref,
                upstream_values_hash,
                kernel_handle,
            } => {
                assert_eq!(realization_ref.entity, "Bracket");
                assert_eq!(realization_ref.index, 0);
                assert_eq!(upstream_values_hash, &[7u8; 32]);
                assert_eq!(*kernel_handle, Some(GeometryHandleId(42)));
            }
            other => panic!("expected GeometryHandle, got {other:?}"),
        }
    }

    #[test]
    fn clone_preserves_all_three_fields() {
        let v = gh("Bracket", 0, [7u8; 32], 42);
        let c = v.clone();
        match (&v, &c) {
            (
                Value::GeometryHandle {
                    realization_ref: rr_a,
                    upstream_values_hash: h_a,
                    kernel_handle: kh_a,
                },
                Value::GeometryHandle {
                    realization_ref: rr_b,
                    upstream_values_hash: h_b,
                    kernel_handle: kh_b,
                },
            ) => {
                assert_eq!(rr_a, rr_b);
                assert_eq!(h_a, h_b);
                assert_eq!(kh_a, kh_b);
            }
            _ => panic!("clone changed variant"),
        }
    }

    #[test]
    fn partial_eq_excludes_kernel_handle() {
        // Same realization_ref + same hash but different kernel_handle ⇒ equal
        let a = gh("Bracket", 0, [7u8; 32], 42);
        let b = gh("Bracket", 0, [7u8; 32], 99);
        assert_eq!(a, b, "kernel_handle must not participate in PartialEq");

        // Differing upstream_values_hash ⇒ not equal
        let c = gh("Bracket", 0, [8u8; 32], 42);
        assert_ne!(a, c, "different upstream_values_hash must produce !=");

        // Differing realization_ref entity ⇒ not equal
        let d = gh("Hinge", 0, [7u8; 32], 42);
        assert_ne!(a, d, "different entity must produce !=");

        // Differing realization_ref index ⇒ not equal
        let e = gh("Bracket", 1, [7u8; 32], 42);
        assert_ne!(a, e, "different index must produce !=");
    }

    #[test]
    fn content_hash_mirrors_partial_eq() {
        // Equal-by-PartialEq handles ⇒ equal content_hash
        let a = gh("Bracket", 0, [7u8; 32], 42);
        let b = gh("Bracket", 0, [7u8; 32], 99); // kernel_handle differs
        assert_eq!(a, b, "precondition: a == b");
        assert_eq!(
            a.content_hash(),
            b.content_hash(),
            "kernel_handle-only difference must not affect content_hash"
        );

        // Different upstream_values_hash ⇒ different content_hash
        let c = gh("Bracket", 0, [8u8; 32], 42);
        assert_ne!(
            a.content_hash(),
            c.content_hash(),
            "different upstream_values_hash must produce different content_hash"
        );

        // Different realization_ref ⇒ different content_hash
        let d = gh("Hinge", 0, [7u8; 32], 42);
        assert_ne!(
            a.content_hash(),
            d.content_hash(),
            "different entity must produce different content_hash"
        );
    }

    #[test]
    fn ord_agrees_with_eq() {
        use std::cmp::Ordering;

        // Equal-by-PartialEq (kernel_handle-only difference) ⇒ cmp returns Equal
        let a = gh("Bracket", 0, [7u8; 32], 42);
        let b = gh("Bracket", 0, [7u8; 32], 99);
        assert_eq!(a, b, "precondition: a == b");
        assert_eq!(
            a.cmp(&b),
            Ordering::Equal,
            "Ord must return Equal for == handles"
        );

        // Different upstream_values_hash ⇒ not Equal
        let c = gh("Bracket", 0, [8u8; 32], 42);
        assert_ne!(a.cmp(&c), Ordering::Equal);

        // Different entity ⇒ not Equal
        let d = gh("Hinge", 0, [7u8; 32], 42);
        assert_ne!(a.cmp(&d), Ordering::Equal);

        // Directional asserts: pin the documented lexicographic order
        // (entity → index → upstream_values_hash); kernel_handle excluded.

        // entity: "A" < "B" regardless of other fields
        assert_eq!(
            gh("A", 0, [0u8; 32], 1).cmp(&gh("B", 0, [0u8; 32], 1)),
            Ordering::Less,
            "entity ordering: A < B"
        );
        // index: 0 < 1 when entity is equal
        assert_eq!(
            gh("A", 0, [0u8; 32], 1).cmp(&gh("A", 1, [0u8; 32], 1)),
            Ordering::Less,
            "index ordering: 0 < 1 when entity equal"
        );
        // upstream_values_hash: [0;32] < [1;32] when entity + index equal
        assert_eq!(
            gh("A", 0, [0u8; 32], 1).cmp(&gh("A", 0, [1u8; 32], 1)),
            Ordering::Less,
            "upstream_values_hash ordering: [0;32] < [1;32] when entity+index equal"
        );
    }

    #[test]
    fn display_format_is_realization_ref_only() {
        // §9 Q3: format must be `<Geometry: entity#realization[index]>`,
        // kernel_handle is omitted for golden-test stability.
        let v = gh("Bracket", 0, [7u8; 32], 42);
        assert_eq!(
            format!("{v}"),
            "<Geometry: Bracket#realization[0]>",
            "Display must use <Geometry: {{realization_ref}}> with no kernel_handle"
        );
    }

    // ── R2a: symbolic handle identity (task #4652) ────────────────────────
    //
    // These tests force `kernel_handle: Option<GeometryHandleId>` (DD-2).
    // They will FAIL TO COMPILE on main (the RED signal) because the field
    // is currently `GeometryHandleId`, not `Option<GeometryHandleId>`.
    // Step-2 changes the field type to make them compile and pass.

    #[test]
    fn symbolic_handle_none_and_realized_some_are_equal() {
        // (a) symbolic == realized: PartialEq excludes kernel_handle, so
        //     None vs Some(42) must not affect equality when realization_ref
        //     and upstream_values_hash are identical (GHR-β §DD).
        let rr = RealizationNodeId::new("Bracket", 0);
        let uvh = [7u8; 32];
        let symbolic = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: None, // ← forces Option; compile-error on main
        };
        let realized = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: Some(GeometryHandleId(42)),
        };
        assert_eq!(
            symbolic, realized,
            "symbolic (None) and realized (Some(42)) must be equal when \
             realization_ref + upstream_values_hash match (PartialEq excludes kernel_handle)"
        );
    }

    #[test]
    fn symbolic_and_realized_content_hash_equal() {
        // (b) content_hash excludes kernel_handle, so symbolic and realized
        //     handles with matching realization_ref+uvh must hash identically.
        let rr = RealizationNodeId::new("Bracket", 0);
        let uvh = [7u8; 32];
        let symbolic = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: None,
        };
        let realized = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: Some(GeometryHandleId(42)),
        };
        assert_eq!(
            symbolic.content_hash(),
            realized.content_hash(),
            "symbolic and realized handles must produce identical content_hash \
             when realization_ref + upstream_values_hash match"
        );
    }

    #[test]
    fn geometry_handle_ref_threads_option_kernel_handle() {
        // (c) Value::as_geometry_handle_ref must propagate the
        //     Option: symbolic yields kernel_handle == None, realized yields
        //     kernel_handle == Some(GeometryHandleId(42)).
        let rr = RealizationNodeId::new("Bracket", 0);
        let uvh = [7u8; 32];
        let symbolic = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: None,
        };
        let realized = Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: Some(GeometryHandleId(42)),
        };
        let sym_ref = symbolic
            .as_geometry_handle_ref()
            .expect("as_geometry_handle_ref must return Some for Value::GeometryHandle");
        let real_ref = realized
            .as_geometry_handle_ref()
            .expect("as_geometry_handle_ref must return Some for Value::GeometryHandle");
        assert_eq!(
            sym_ref.kernel_handle, None,
            "symbolic GeometryHandleRef must have kernel_handle == None"
        );
        assert_eq!(
            real_ref.kernel_handle,
            Some(GeometryHandleId(42)),
            "realized GeometryHandleRef must have kernel_handle == Some(GeometryHandleId(42))"
        );
    }

    // (a) Value::as_geometry_handle_ref extracts fields correctly;
    //     kernel_handle excluded from Value-level equality.
    #[test]
    fn as_geometry_handle_ref_extracts_fields() {
        let v = gh("Bracket", 0, [7u8; 32], 42);
        let r = v
            .as_geometry_handle_ref()
            .expect("as_geometry_handle_ref must return Some for Value::GeometryHandle");
        assert_eq!(r.realization_ref.entity, "Bracket");
        assert_eq!(r.realization_ref.index, 0);
        assert_eq!(r.upstream_values_hash, [7u8; 32]);
        assert_eq!(r.kernel_handle, Some(GeometryHandleId(42)));
    }

    #[test]
    fn as_geometry_handle_ref_is_none_for_other_variants() {
        // as_geometry_handle_ref on a non-GeometryHandle variant returns None
        assert!(Value::Real(1.0).as_geometry_handle_ref().is_none());
        assert!(Value::Int(0).as_geometry_handle_ref().is_none());
    }
}

// ── normalize_range_flags unit tests ─────────────────────────────────────

#[test]
fn test_normalize_range_flags() {
    // Both bounds present → flags pass through unchanged
    assert_eq!(
        normalize_range_flags(&Some(1), &Some(2), true, true),
        (true, true)
    );

    // Lower is None → lower_inclusive forced false
    assert_eq!(
        normalize_range_flags::<i32>(&None, &Some(2), true, true),
        (false, true)
    );

    // Upper is None → upper_inclusive forced false
    assert_eq!(
        normalize_range_flags(&Some(1), &None::<i32>, true, true),
        (true, false)
    );

    // Both None → both forced false
    assert_eq!(
        normalize_range_flags::<i32>(&None, &None, true, true),
        (false, false)
    );

    // Both present but flags already false → stays false
    assert_eq!(
        normalize_range_flags(&Some(1), &Some(2), false, false),
        (false, false)
    );
}

// ── from_real_scalar unit tests (task 843) ───────────────────────────────

#[test]
fn from_real_scalar_dimensionless_returns_real() {
    // from_real_scalar(v, DIMENSIONLESS) should return Value::Real(v).
    // (Avoid 3.14-style literals — clippy::approx_constant flags them as PI.)
    let v = Value::from_real_scalar(2.5, DimensionVector::DIMENSIONLESS);
    assert_eq!(
        v,
        Value::Real(2.5),
        "from_real_scalar with DIMENSIONLESS must return Value::Real"
    );
}

#[test]
fn from_real_scalar_length_returns_scalar() {
    // from_real_scalar(v, LENGTH) should return Value::Scalar { si_value: v, dimension: LENGTH }.
    let v = Value::from_real_scalar(1.0, DimensionVector::LENGTH);
    assert_eq!(
        v,
        Value::Scalar {
            si_value: 1.0,
            dimension: DimensionVector::LENGTH,
        },
        "from_real_scalar with LENGTH must return Value::Scalar"
    );
}

#[test]
fn from_real_scalar_preserves_nan() {
    // NaN-safety contract: from_real_scalar does NOT sanitize — NaN is preserved,
    // NOT converted to Undef. Callers are responsible for wrapping in sanitize_value()
    // if the input is arithmetically derived. Value::PartialEq uses to_bits(),
    // so `Real(NaN) == Real(NaN)` holds in tests.
    let v = Value::from_real_scalar(f64::NAN, DimensionVector::DIMENSIONLESS);
    assert_eq!(
        v,
        Value::Real(f64::NAN),
        "from_real_scalar(NaN, DIMENSIONLESS) must preserve NaN (not convert to Undef)"
    );
}

#[test]
fn value_map_get_or_undef() {
    let mut map = ValueMap::new();
    let id = ValueCellId::new("Bracket", "width");
    map.insert(id.clone(), Value::length(0.08));
    assert!(!map.get_or_undef(&id).is_undef());
    assert!(
        map.get_or_undef(&ValueCellId::new("Bracket", "missing"))
            .is_undef()
    );
}

#[test]
fn value_map_clone_structural_sharing() {
    let mut original = ValueMap::new();
    let id_width = ValueCellId::new("Bracket", "width");
    let id_height = ValueCellId::new("Bracket", "height");
    let id_depth = ValueCellId::new("Bracket", "depth");

    original.insert(id_width.clone(), Value::length(0.08));
    original.insert(id_height.clone(), Value::length(0.10));

    // Clone the map (O(1) structural sharing via im::HashMap)
    let mut cloned = original.clone();

    // Insert into the clone
    cloned.insert(id_depth.clone(), Value::length(0.05));

    // Original is unmodified
    assert_eq!(original.len(), 2);
    assert!(!original.contains(&id_depth));
    assert!(original.contains(&id_width));

    // Clone has all three entries
    assert_eq!(cloned.len(), 3);
    assert!(cloned.contains(&id_depth));
    assert!(cloned.contains(&id_width));

    // Original values are still correct
    match original.get(&id_width) {
        Some(Value::Scalar { si_value, .. }) => assert!((si_value - 0.08).abs() < 1e-10),
        other => panic!("Expected Scalar, got {:?}", other),
    }
}

#[test]
fn value_map_remove() {
    use reify_core::identity::ValueCellId;

    let id_a = ValueCellId::new("E", "a");
    let id_b = ValueCellId::new("E", "b");
    let id_c = ValueCellId::new("E", "c");

    let mut map = ValueMap::new();
    map.insert(id_a.clone(), Value::Int(1));
    map.insert(id_b.clone(), Value::Int(2));
    map.insert(id_c.clone(), Value::Int(3));
    assert_eq!(map.len(), 3);

    // Remove the middle entry
    map.remove(&id_b);

    assert_eq!(map.len(), 2);
    assert!(map.get(&id_b).is_none(), "removed entry should be gone");
    assert_eq!(
        map.get(&id_a),
        Some(&Value::Int(1)),
        "other entries should remain"
    );
    assert_eq!(
        map.get(&id_c),
        Some(&Value::Int(3)),
        "other entries should remain"
    );
}

// --- Enum tests (step-3) ---

#[test]
fn value_enum_debug() {
    let v = Value::Enum {
        type_name: "Color".into(),
        variant: "Red".into(),
        payload: vec![],
    };
    let dbg = format!("{:?}", v);
    assert!(dbg.contains("Color"));
    assert!(dbg.contains("Red"));
}

// ── Value::Complex dimension() test (step-7) ──────────────────────────────

#[test]
fn value_complex_dimension_returns_stored() {
    let v = Value::Complex {
        re: 1.0,
        im: 2.0,
        dimension: DimensionVector::LENGTH,
    };
    assert_eq!(v.dimension(), DimensionVector::LENGTH);
}

#[test]
fn value_complex_dimensionless_returns_dimensionless() {
    let v = Value::Complex {
        re: 1.0,
        im: 2.0,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(v.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── Value::Orientation tests (step-3) ────────────────────────────────────

#[test]
fn value_orientation_construction() {
    let o = orient(1.0, 0.0, 0.0, 0.0);
    // Should not be undef
    assert!(!o.is_undef());
}

#[test]
fn value_orientation_as_f64_none() {
    let o = orient(1.0, 0.0, 0.0, 0.0);
    assert_eq!(o.as_f64(), None);
}

#[test]
fn value_orientation_dimension_dimensionless() {
    let o = orient(1.0, 0.0, 0.0, 0.0);
    assert_eq!(o.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── quaternion_is_finite predicate tests ────────────────────────────────

#[test]
fn quaternion_is_finite_all_finite_returns_true() {
    assert!(
        quaternion_is_finite(1.0, 0.0, 0.0, 0.0),
        "all-finite quaternion should be finite"
    );
}

#[test]
fn quaternion_is_finite_nan_in_w_returns_false() {
    assert!(
        !quaternion_is_finite(f64::NAN, 0.0, 0.0, 0.0),
        "NaN in w should not be finite"
    );
}

#[test]
fn quaternion_is_finite_nan_in_x_returns_false() {
    assert!(
        !quaternion_is_finite(1.0, f64::NAN, 0.0, 0.0),
        "NaN in x should not be finite"
    );
}

#[test]
fn quaternion_is_finite_nan_in_y_returns_false() {
    assert!(
        !quaternion_is_finite(1.0, 0.0, f64::NAN, 0.0),
        "NaN in y should not be finite"
    );
}

#[test]
fn quaternion_is_finite_nan_in_z_returns_false() {
    assert!(
        !quaternion_is_finite(1.0, 0.0, 0.0, f64::NAN),
        "NaN in z should not be finite"
    );
}

#[test]
fn quaternion_is_finite_pos_inf_returns_false() {
    assert!(
        !quaternion_is_finite(f64::INFINITY, 0.0, 0.0, 0.0),
        "+Inf in w should not be finite"
    );
}

#[test]
fn quaternion_is_finite_neg_inf_returns_false() {
    assert!(
        !quaternion_is_finite(0.0, f64::NEG_INFINITY, 0.0, 0.0),
        "-Inf in x should not be finite"
    );
}

#[test]
fn quaternion_is_finite_all_non_finite_returns_false() {
    assert!(
        !quaternion_is_finite(f64::NAN, f64::NAN, f64::INFINITY, f64::NEG_INFINITY),
        "all-non-finite quaternion should not be finite"
    );
}

// ── Range inclusivity normalization tests (task-364) ─────────────────────

#[test]
fn value_range_normalize_lower_inclusive_when_none() {
    let r = Value::range(None, Some(Value::Int(10)), true, true);
    match r {
        Value::Range {
            lower_inclusive, ..
        } => assert!(!lower_inclusive),
        _ => panic!("expected Range"),
    }
}

#[test]
fn value_range_normalize_upper_inclusive_when_none() {
    let r = Value::range(Some(Value::Int(0)), None, true, true);
    match r {
        Value::Range {
            upper_inclusive, ..
        } => assert!(!upper_inclusive),
        _ => panic!("expected Range"),
    }
}

#[test]
fn value_range_normalize_both_when_none() {
    let r = Value::range(None, None, true, true);
    match r {
        Value::Range {
            lower_inclusive,
            upper_inclusive,
            ..
        } => {
            assert!(!lower_inclusive);
            assert!(!upper_inclusive);
        }
        _ => panic!("expected Range"),
    }
}

#[test]
fn value_range_no_normalize_when_some() {
    let r = Value::range(Some(Value::Int(0)), Some(Value::Int(10)), true, true);
    match r {
        Value::Range {
            lower_inclusive,
            upper_inclusive,
            ..
        } => {
            assert!(lower_inclusive);
            assert!(upper_inclusive);
        }
        _ => panic!("expected Range"),
    }
}

// ── Value::Matrix canonicalize_matrix / try_into_matrix tests (step-11) ─

#[test]
fn canonicalize_matrix_converts_to_nested_tensor() {
    // (a) Matrix([[1,2],[3,4]]) → Tensor([Tensor([1,2]), Tensor([3,4])])
    let matrix = Value::Matrix(vec![
        vec![Value::Int(1), Value::Int(2)],
        vec![Value::Int(3), Value::Int(4)],
    ]);
    let expected = Value::Tensor(vec![
        Value::Tensor(vec![Value::Int(1), Value::Int(2)]),
        Value::Tensor(vec![Value::Int(3), Value::Int(4)]),
    ]);
    assert_eq!(matrix.canonicalize_matrix(), expected);
}

#[test]
fn canonicalize_matrix_is_identity_for_non_matrix() {
    // (b) non-Matrix values pass through unchanged
    assert_eq!(Value::Int(42).canonicalize_matrix(), Value::Int(42));
    assert_eq!(
        Value::Tensor(vec![Value::Int(1), Value::Int(2)]).canonicalize_matrix(),
        Value::Tensor(vec![Value::Int(1), Value::Int(2)])
    );
    assert_eq!(Value::Undef.canonicalize_matrix(), Value::Undef);
}

#[test]
fn canonicalize_matrix_empty_rows() {
    // (c) Matrix([[],[]])  → Tensor([Tensor([]), Tensor([])])
    let matrix = Value::Matrix(vec![vec![], vec![]]);
    let expected = Value::Tensor(vec![Value::Tensor(vec![]), Value::Tensor(vec![])]);
    assert_eq!(matrix.canonicalize_matrix(), expected);
}

#[test]
fn try_into_matrix_rank2_tensor_converts() {
    // (d) rank-2 Tensor([Tensor([1,2]), Tensor([3,4])]) → Some(Matrix([[1,2],[3,4]]))
    let tensor = Value::Tensor(vec![
        Value::Tensor(vec![Value::Int(1), Value::Int(2)]),
        Value::Tensor(vec![Value::Int(3), Value::Int(4)]),
    ]);
    let expected = Some(Value::Matrix(vec![
        vec![Value::Int(1), Value::Int(2)],
        vec![Value::Int(3), Value::Int(4)],
    ]));
    assert_eq!(tensor.try_into_matrix(), expected);
}

#[test]
fn try_into_matrix_rank1_tensor_returns_none() {
    // (e) rank-1 Tensor([1,2,3]) → None (not all-Tensor elements)
    let tensor = Value::Tensor(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);
    assert_eq!(tensor.try_into_matrix(), None);
}

#[test]
fn try_into_matrix_non_tensor_returns_none() {
    // (f) non-Tensor values return None
    assert_eq!(Value::Int(42).try_into_matrix(), None);
    assert_eq!(
        Value::Matrix(vec![vec![Value::Int(1)]]).try_into_matrix(),
        None
    );
}

#[test]
fn canonicalize_matrix_round_trip() {
    // (g) round-trip: matrix.clone().canonicalize_matrix().try_into_matrix() == Some(matrix)
    let matrix = Value::Matrix(vec![
        vec![Value::Int(1), Value::Int(2)],
        vec![Value::Int(3), Value::Int(4)],
    ]);
    let round_tripped = matrix.clone().canonicalize_matrix().try_into_matrix();
    assert_eq!(round_tripped, Some(matrix));
}

// ── try_into_matrix Point/Vector exclusion tests ─────────────────────────
// These document that Point and Vector elements inside a Tensor are
// intentionally NOT treated as matrix rows (see exclusion comment on guard).

#[test]
fn try_into_matrix_tensor_of_points_returns_none() {
    // Tensor([Point([1,2,3]), Point([4,5,6])]) → None
    // A Tensor-of-Points is a point collection, not a matrix.
    let tensor = Value::Tensor(vec![
        Value::Point(vec![Value::Int(1), Value::Int(2), Value::Int(3)]),
        Value::Point(vec![Value::Int(4), Value::Int(5), Value::Int(6)]),
    ]);
    assert_eq!(tensor.try_into_matrix(), None);
}

#[test]
fn try_into_matrix_tensor_of_vectors_returns_none() {
    // Tensor([Vector([1,2]), Vector([3,4])]) → None
    // A Tensor-of-Vectors is a vector collection, not a matrix.
    let tensor = Value::Tensor(vec![
        Value::Vector(vec![Value::Int(1), Value::Int(2)]),
        Value::Vector(vec![Value::Int(3), Value::Int(4)]),
    ]);
    assert_eq!(tensor.try_into_matrix(), None);
}

#[test]
fn try_into_matrix_mixed_tensor_point_returns_none() {
    // Tensor([Tensor([1,2]), Point([3,4])]) → None
    // The guard requires ALL elements to be Tensor; any non-Tensor element rejects.
    let tensor = Value::Tensor(vec![
        Value::Tensor(vec![Value::Int(1), Value::Int(2)]),
        Value::Point(vec![Value::Int(3), Value::Int(4)]),
    ]);
    assert_eq!(tensor.try_into_matrix(), None);
}

// ── Value::Frame tests (step-3) ──────────────────────────────────────────

#[test]
fn value_frame_construction() {
    let origin = make_point3_length();
    let basis = make_orientation_identity();
    let frame = make_frame(origin.clone(), basis.clone());
    match frame {
        Value::Frame {
            origin: o,
            basis: b,
        } => {
            assert_eq!(*o, origin);
            assert_eq!(*b, basis);
        }
        other => panic!("expected Value::Frame, got {:?}", other),
    }
}

#[test]
fn value_frame_dimension_is_dimensionless() {
    let frame = make_frame(make_point3_length(), make_orientation_identity());
    assert_eq!(frame.dimension(), DimensionVector::DIMENSIONLESS);
}

#[test]
fn value_frame_dimension_explicit_arm() {
    // Ensures dimension() has an explicit Frame arm (not just the wildcard).
    let frame = make_frame(make_point3_length(), make_orientation_identity());
    assert_eq!(frame.dimension(), DimensionVector::DIMENSIONLESS);
}

#[test]
#[should_panic(expected = "infer_type() cannot infer Frame")]
fn value_frame_infer_type_panics() {
    let frame = make_frame(make_point3_length(), make_orientation_identity());
    let _ = frame.infer_type();
}

// ── Value::Transform tests (step-3) ──────────────────────────────────────

#[test]
fn value_transform_construction() {
    let rotation = make_orientation_identity();
    let translation = make_vector3_length();
    let transform = make_transform(rotation.clone(), translation.clone());
    match transform {
        Value::Transform {
            rotation: r,
            translation: t,
        } => {
            assert_eq!(*r, rotation);
            assert_eq!(*t, translation);
        }
        other => panic!("expected Value::Transform, got {:?}", other),
    }
}

#[test]
fn value_transform_dimension_is_dimensionless() {
    let transform = make_transform(make_orientation_identity(), make_vector3_length());
    assert_eq!(transform.dimension(), DimensionVector::DIMENSIONLESS);
}

#[test]
#[should_panic(expected = "infer_type() cannot infer Transform")]
fn value_transform_infer_type_panics() {
    let transform = make_transform(make_orientation_identity(), make_vector3_length());
    let _ = transform.infer_type();
}

// ── Value::AffineMap tests (step-3 RED / task 3958 α) ───────────────────

fn make_affine_diag(sx: f64, sy: f64, sz: f64, tx: f64, ty: f64, tz: f64) -> Value {
    Value::AffineMap {
        linear: [[sx, 0.0, 0.0], [0.0, sy, 0.0], [0.0, 0.0, sz]],
        translation: [tx, ty, tz],
    }
}

#[test]
fn value_affine_map_construction() {
    let v = make_affine_diag(2.0, 3.0, 4.0, 0.1, 0.2, 0.3);
    match v {
        Value::AffineMap { linear, translation } => {
            assert_eq!(linear[0][0], 2.0);
            assert_eq!(linear[1][1], 3.0);
            assert_eq!(linear[2][2], 4.0);
            assert_eq!(linear[0][1], 0.0);
            assert_eq!(translation[0], 0.1);
            assert_eq!(translation[1], 0.2);
            assert_eq!(translation[2], 0.3);
        }
        other => panic!("expected Value::AffineMap, got {:?}", other),
    }
}

#[test]
fn value_affine_map_dimension_is_dimensionless() {
    assert_eq!(make_affine_identity().dimension(), DimensionVector::DIMENSIONLESS);
}

#[test]
fn value_affine_map_try_infer_type_returns_affine_map_3() {
    // AffineMap has fixed-size arrays, so dimension is structurally pinned to 3
    assert_eq!(
        make_affine_identity().try_infer_type(),
        Some(reify_core::ty::Type::AffineMap(3))
    );
}

#[test]
fn value_affine_map_infer_type_returns_affine_map_3() {
    // Does NOT panic — unlike Frame/Transform which panic on infer_type()
    assert_eq!(make_affine_identity().infer_type(), reify_core::ty::Type::AffineMap(3));
}

// ── Value::Plane tests (pre-2) ────────────────────────────────────────────

#[test]
fn value_plane_construction() {
    let origin = make_point3_length();
    let normal = make_vector3_unit_z();
    let plane = make_plane(origin.clone(), normal.clone());
    match plane {
        Value::Plane {
            origin: o,
            normal: n,
        } => {
            assert_eq!(*o, origin);
            assert_eq!(*n, normal);
        }
        other => panic!("expected Value::Plane, got {:?}", other),
    }
}

#[test]
fn value_plane_dimension_dimensionless() {
    let plane = make_plane(make_point3_length(), make_vector3_unit_z());
    assert_eq!(plane.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── Value::Axis tests (pre-3) ─────────────────────────────────────────────

#[test]
fn value_axis_construction() {
    let origin = make_point3_length();
    let direction = make_vector3_unit_z();
    let axis = make_axis(origin.clone(), direction.clone());
    match axis {
        Value::Axis {
            origin: o,
            direction: d,
        } => {
            assert_eq!(*o, origin);
            assert_eq!(*d, direction);
        }
        other => panic!("expected Value::Axis, got {:?}", other),
    }
}

#[test]
fn value_axis_dimension_dimensionless() {
    let axis = make_axis(make_point3_length(), make_vector3_unit_z());
    assert_eq!(axis.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── Value::Direction tests ─────────────────────────────────────────────────

#[test]
fn value_direction_construction() {
    // (a) construction + component round-trip
    let u = crate::direction::UnitVec3::from_vector([1.0, 0.0, 0.0]).unwrap();
    match Value::Direction(u) {
        Value::Direction(held) => assert_eq!(held.components(), u.components()),
        other => panic!("expected Value::Direction, got {:?}", other),
    }
}

#[test]
fn value_direction_infer_type() {
    // (b) try_infer_type() returns Some(Type::Direction)
    let d = make_direction(0.0, 0.0, 1.0);
    assert_eq!(d.try_infer_type(), Some(reify_core::ty::Type::Direction));
}

#[test]
fn value_direction_dimension_dimensionless() {
    // (c) a Direction is dimensionless (dimensionless unit vector)
    let d = make_direction(0.0, 1.0, 0.0);
    assert_eq!(d.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── Value::BoundingBox tests (pre-4) ──────────────────────────────────────

#[test]
fn value_bbox_construction() {
    let min = make_point3_length();
    let max = make_point3_max();
    let bbox = make_bbox(min.clone(), max.clone());
    match bbox {
        Value::BoundingBox { min: mn, max: mx } => {
            assert_eq!(*mn, min);
            assert_eq!(*mx, max);
        }
        other => panic!("expected Value::BoundingBox, got {:?}", other),
    }
}

#[test]
fn value_bbox_dimension_dimensionless() {
    let bbox = make_bbox(make_point3_length(), make_point3_max());
    assert_eq!(bbox.dimension(), DimensionVector::DIMENSIONLESS);
}

// ── Value::neg() scalar tests ───────────────────────────────────────────

#[test]
fn neg_int_positive() {
    assert_eq!(-Value::Int(5), Value::Int(-5));
}

#[test]
fn neg_real() {
    assert_eq!(-Value::Real(2.5), Value::Real(-2.5));
}

#[test]
fn neg_scalar_length() {
    assert_eq!(
        -Value::Scalar {
            si_value: 1.0,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: -1.0,
            dimension: DimensionVector::LENGTH,
        }
    );
}

#[test]
fn neg_complex() {
    assert_eq!(
        -Value::Complex {
            re: 1.0,
            im: 2.0,
            dimension: DimensionVector::DIMENSIONLESS,
        },
        Value::Complex {
            re: -1.0,
            im: -2.0,
            dimension: DimensionVector::DIMENSIONLESS,
        }
    );
}

#[test]
fn neg_int_min_overflow_returns_undef() {
    assert_eq!(-Value::Int(i64::MIN), Value::Undef);
}

#[test]
fn neg_bool_returns_undef() {
    assert_eq!(-Value::Bool(true), Value::Undef);
}

#[test]
fn neg_undef_returns_undef() {
    assert_eq!(-Value::Undef, Value::Undef);
}

// ── Value::neg() composite tests ────────────────────────────────────────

#[test]
fn neg_tensor_int_elements() {
    assert_eq!(
        -Value::Tensor(vec![Value::Int(1), Value::Int(2)]),
        Value::Tensor(vec![Value::Int(-1), Value::Int(-2)])
    );
}

#[test]
fn neg_tensor_with_overflow_returns_undef() {
    // One element overflows → entire result is Undef
    assert_eq!(
        -Value::Tensor(vec![Value::Int(i64::MIN), Value::Int(1)]),
        Value::Undef
    );
}

#[test]
fn neg_vector_length_components() {
    assert_eq!(
        -Value::Vector(vec![Value::length(1.0), Value::length(2.0)]),
        Value::Vector(vec![Value::length(-1.0), Value::length(-2.0)])
    );
}

#[test]
fn neg_point_returns_undef() {
    // Affine geometry: point negation is undefined (spec 3.3.1)
    assert_eq!(
        -Value::Point(vec![Value::length(1.0), Value::length(2.0)]),
        Value::Undef
    );
}

// ── kind_name() name-table pin (task #6466) ────────────────────────────

/// The expected [`Value::kind_name`] string for `v`, spelled out
/// independently of the production table.
///
/// Deliberately NOT `v.kind_name()` — a delegating "expectation" would
/// assert nothing. Exhaustive with no `_` arm, so a newly added `Value`
/// variant fails to compile here as well as in `kind_name` itself.
fn expected_kind_name(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "Bool",
        Value::Int(_) => "Int",
        Value::Real(_) => "Real",
        Value::String(_) => "String",
        Value::Scalar { .. } => "Scalar",
        Value::Enum { .. } => "Enum",
        Value::List(_) => "List",
        Value::Set(_) => "Set",
        Value::Map(_) => "Map",
        Value::Option(_) => "Option",
        Value::Field { .. } => "Field",
        Value::Lambda { .. } => "Lambda",
        Value::Tensor(_) => "Tensor",
        Value::Point(_) => "Point",
        Value::Vector(_) => "Vector",
        Value::Complex { .. } => "Complex",
        Value::Orientation { .. } => "Orientation",
        Value::Frame { .. } => "Frame",
        Value::Transform { .. } => "Transform",
        Value::Plane { .. } => "Plane",
        Value::Axis { .. } => "Axis",
        Value::Direction(_) => "Direction",
        Value::BoundingBox { .. } => "BoundingBox",
        Value::Range { .. } => "Range",
        Value::Matrix(_) => "Matrix",
        Value::SampledField(_) => "SampledField",
        Value::StructureInstance(_) => "StructureInstance",
        Value::GeometryHandle { .. } => "GeometryHandle",
        Value::AffineMap { .. } => "AffineMap",
        Value::Selector(_) => "Selector",
        Value::Feature(_) => "Feature",
        Value::Geometry(_) => "Geometry",
        Value::Undef => "Undef",
    }
}

/// Every `Value` variant's `kind_name()` string, pinned one variant at a
/// time against an independently spelled expectation.
///
/// `kind_name` is the single source of truth for the variant-name table
/// that `ri_literal`'s `.ri`-serializer rejection text and
/// `reify_constraints::value_kind_label` both delegate to (task #6466),
/// and neither consumer pins the whole thing: the serializer's test covers
/// only the variants it rejects, and `value_kind_label` ends in an
/// `other => other.kind_name()` catch-all. Without this test a rename of
/// any arm would reach a user-facing diagnostic with nothing red.
///
/// Adding a `Value` variant breaks [`expected_kind_name`] to compile; the
/// coverage assertion at the end is what then forces a representative
/// into `variants` rather than leaving the new arm unexercised.
#[test]
fn kind_name_is_pinned_for_every_variant() {
    let dim = DimensionVector::LENGTH;
    let variants: Vec<Value> = vec![
        Value::Bool(true),
        Value::Int(42),
        Value::Real(1.0),
        Value::String("x".into()),
        Value::Scalar {
            si_value: 1.0,
            dimension: dim,
        },
        Value::Enum {
            type_name: "T".into(),
            variant: "V".into(),
            payload: vec![],
        },
        Value::List(vec![]),
        Value::Set(BTreeSet::new()),
        Value::Map(BTreeMap::new()),
        Value::Option(None),
        Value::Field {
            domain_type: reify_core::ty::Type::dimensionless_scalar(),
            codomain_type: reify_core::ty::Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        },
        Value::Lambda {
            params: vec![],
            body: Box::new(CompiledExpr {
                kind: crate::expr::CompiledExprKind::Literal(Value::Int(0)),
                result_type: reify_core::ty::Type::dimensionless_scalar(),
                content_hash: ContentHash::of(&[0]),
            }),
            captures: ValueMap::new(),
        },
        Value::Tensor(vec![]),
        Value::Point(vec![]),
        Value::Vector(vec![]),
        Value::Complex {
            re: 0.0,
            im: 0.0,
            dimension: dim,
        },
        orient(1.0, 0.0, 0.0, 0.0),
        Value::Frame {
            origin: Box::new(Value::Point(vec![])),
            basis: Box::new(orient(1.0, 0.0, 0.0, 0.0)),
        },
        Value::Transform {
            rotation: Box::new(orient(1.0, 0.0, 0.0, 0.0)),
            translation: Box::new(Value::Vector(vec![])),
        },
        Value::Plane {
            origin: Box::new(Value::Point(vec![])),
            normal: Box::new(Value::Vector(vec![])),
        },
        Value::Axis {
            origin: Box::new(Value::Point(vec![])),
            direction: Box::new(Value::Vector(vec![])),
        },
        make_direction(0.0, 0.0, 1.0),
        Value::BoundingBox {
            min: Box::new(Value::Point(vec![])),
            max: Box::new(Value::Point(vec![])),
        },
        Value::range(None, None, false, false),
        Value::Matrix(vec![]),
        Value::SampledField(sample_field_1d_fixture()),
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: crate::StructureTypeId(0),
            type_name: "S".into(),
            version: 1,
            fields: crate::PersistentMap::new(),
        })),
        Value::GeometryHandle {
            realization_ref: reify_core::identity::RealizationNodeId::new("T", 0),
            upstream_values_hash: [0u8; 32],
            kernel_handle: Some(crate::geometry_id::GeometryHandleId(0)),
        },
        make_affine_identity(),
        Value::Selector(
            SelectorValue::leaf(
                SelectorKind::Face,
                GeometryHandleRef {
                    realization_ref: reify_core::identity::RealizationNodeId::new("T", 0),
                    upstream_values_hash: [0u8; 32],
                    kernel_handle: None,
                },
                LeafQuery::ByNormal {
                    dir: [0.0, 0.0, 1.0],
                    tol_rad: 0.01,
                },
            )
            .expect("Face + ByNormal is a well-formed leaf selector"),
        ),
        Value::Feature(FeatureId::realization("Foo", 3)),
        Value::Geometry(
            crate::value::GeometryDescription::operation("box", vec![Value::length(1.0); 3])
                .expect("a well-formed box description"),
        ),
        Value::Undef,
    ];

    let mut seen: BTreeSet<&'static str> = BTreeSet::new();
    for v in &variants {
        let expected = expected_kind_name(v);
        assert_eq!(
            v.kind_name(),
            expected,
            "Value::kind_name drifted for a {expected} value"
        );
        assert!(
            seen.insert(expected),
            "two representatives for {expected} — one per variant, please"
        );
    }
    assert_eq!(
        seen.len(),
        33,
        "every Value variant needs exactly one representative above; \
         when you add a variant, add one here and bump this count"
    );
}

#[test]
fn try_infer_type_of_a_geometry_description_is_its_shape_or_selector_type() {
    use crate::value::GeometryDescription;
    let shape = GeometryDescription::operation("box", vec![Value::length(1.0); 3])
        .expect("a well-formed box description");
    let faces = GeometryDescription::selector_leaf(
        SelectorKind::Face,
        "faces",
        vec![Value::Geometry(shape.clone())],
    )
    .expect("a Face leaf over a shape");
    assert_eq!(
        Value::Geometry(shape).try_infer_type(),
        Some(reify_core::ty::Type::Geometry)
    );
    assert_eq!(
        Value::Geometry(faces).try_infer_type(),
        Some(reify_core::ty::Type::Selector(SelectorKind::Face))
    );
}

// ── try_infer_type() tests: None for genuinely ambiguous cases ─────────

/// A value records its enum by bare name only (C-I10), so it does not know
/// which module's enum it is of, and neither does a collection of them.
#[test]
fn try_infer_type_of_an_enum_value_returns_none() {
    let hard = Value::enum_unit("Grade", "Hard");
    assert_eq!(hard.try_infer_type(), None);
    assert_eq!(Value::List(vec![hard]).try_infer_type(), None);
}

#[test]
fn try_infer_type_empty_list_returns_none() {
    let v = Value::List(vec![]);
    assert_eq!(
        v.try_infer_type(),
        None,
        "empty List has no inferable element type"
    );
}

#[test]
fn try_infer_type_empty_set_returns_none() {
    let v = Value::Set(BTreeSet::new());
    assert_eq!(
        v.try_infer_type(),
        None,
        "empty Set has no inferable element type"
    );
}

#[test]
fn try_infer_type_empty_map_returns_none() {
    let v = Value::Map(BTreeMap::new());
    assert_eq!(
        v.try_infer_type(),
        None,
        "empty Map has no inferable key/value types"
    );
}

#[test]
fn try_infer_type_option_none_returns_none() {
    let v = Value::Option(None);
    assert_eq!(
        v.try_infer_type(),
        None,
        "Option(None) has no inferable inner type"
    );
}

// ── try_infer_type() tests: Some(correct_type) for populated values ────

#[test]
fn try_infer_type_nonempty_list_returns_some_list_int() {
    let v = Value::List(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(
        v.try_infer_type(),
        Some(reify_core::ty::Type::List(Box::new(reify_core::ty::Type::Int))),
        "non-empty List(Int) should return Some(List(Int))"
    );
}

#[test]
fn try_infer_type_nonempty_set_returns_some_set_int() {
    let mut s = BTreeSet::new();
    s.insert(Value::Int(42));
    let v = Value::Set(s);
    assert_eq!(
        v.try_infer_type(),
        Some(reify_core::ty::Type::Set(Box::new(reify_core::ty::Type::Int))),
        "non-empty Set(Int) should return Some(Set(Int))"
    );
}

#[test]
fn try_infer_type_nonempty_map_returns_some_map_string_int() {
    let mut m = BTreeMap::new();
    m.insert(Value::String("key".into()), Value::Int(1));
    let v = Value::Map(m);
    assert_eq!(
        v.try_infer_type(),
        Some(reify_core::ty::Type::Map(
            Box::new(reify_core::ty::Type::String),
            Box::new(reify_core::ty::Type::Int),
        )),
        "non-empty Map(String,Int) should return Some(Map(String,Int))"
    );
}

#[test]
fn try_infer_type_option_some_int_returns_some_option_int() {
    let v = Value::Option(Some(Box::new(Value::Int(7))));
    assert_eq!(
        v.try_infer_type(),
        Some(reify_core::ty::Type::Option(Box::new(reify_core::ty::Type::Int))),
        "Option(Some(Int)) should return Some(Option(Int))"
    );
}

#[test]
fn try_infer_type_scalar_values_return_some() {
    assert_eq!(
        Value::Bool(true).try_infer_type(),
        Some(reify_core::ty::Type::Bool)
    );
    assert_eq!(Value::Int(0).try_infer_type(), Some(reify_core::ty::Type::Int));
    assert_eq!(
        Value::Real(0.0).try_infer_type(),
        Some(reify_core::ty::Type::dimensionless_scalar())
    );
    assert_eq!(
        Value::String("".into()).try_infer_type(),
        Some(reify_core::ty::Type::String)
    );
}

// ── infer_type() defaults: compiler-aligned Real fallbacks ────────────

#[test]
fn infer_type_empty_list_uses_real_fallback() {
    use reify_core::ty::Type;
    let v = Value::List(vec![]);
    assert_eq!(
        v.infer_type(),
        Type::List(Box::new(Type::dimensionless_scalar())),
        "empty List should default element type to Real (matching compiler)"
    );
}

#[test]
fn infer_type_empty_set_uses_real_fallback() {
    use reify_core::ty::Type;
    let v = Value::Set(BTreeSet::new());
    assert_eq!(
        v.infer_type(),
        Type::Set(Box::new(Type::dimensionless_scalar())),
        "empty Set should default element type to Real (matching compiler)"
    );
}

#[test]
fn infer_type_empty_map_uses_string_real_fallback() {
    use reify_core::ty::Type;
    let v = Value::Map(BTreeMap::new());
    assert_eq!(
        v.infer_type(),
        Type::Map(Box::new(Type::String), Box::new(Type::dimensionless_scalar())),
        "empty Map should default value type to Real (key stays String, matching compiler)"
    );
}

#[test]
fn infer_type_option_none_uses_bool_fallback() {
    assert_eq!(
        Value::Option(None).infer_type(),
        reify_core::ty::Type::Option(Box::new(reify_core::ty::Type::Bool)),
        "Option(None).infer_type() should default inner type to Bool"
    );
}

// ── infer_type() on Option(Some(ambiguous_inner)): regression tests ──────

#[test]
fn infer_type_option_some_empty_list() {
    use reify_core::ty::Type;
    // Option(Some([])) — inner is an empty list, so try_infer_type returns
    // None for the inner value and then None for the whole Option.
    // infer_type() must NOT panic; it should recurse into infer_type() on
    // the inner value (applying the Real fallback) to produce Option(List(Real)).
    let v = Value::Option(Some(Box::new(Value::List(vec![]))));
    assert_eq!(
        v.infer_type(),
        Type::Option(Box::new(Type::List(Box::new(Type::dimensionless_scalar())))),
        "Option(Some(empty List)) should produce Option(List(Real)) via inner infer_type()"
    );
}

#[test]
fn infer_type_option_some_option_none() {
    use reify_core::ty::Type;
    // Option(Some(Option(None))) — the inner Option(None) is ambiguous.
    // infer_type() on the inner value yields Option(Bool) via the Bool fallback,
    // so the outer result is Option(Option(Bool)).
    let v = Value::Option(Some(Box::new(Value::Option(None))));
    assert_eq!(
        v.infer_type(),
        Type::Option(Box::new(Type::Option(Box::new(Type::Bool)))),
        "Option(Some(Option(None))) should produce Option(Option(Bool)) via inner infer_type()"
    );
}

#[test]
fn infer_type_option_some_empty_set() {
    use reify_core::ty::Type;
    // Option(Some(Set{})) — inner is an empty set, try_infer_type returns None.
    // infer_type() on the inner applies the Real fallback → Set(Real),
    // so outer result is Option(Set(Real)).
    let v = Value::Option(Some(Box::new(Value::Set(BTreeSet::new()))));
    assert_eq!(
        v.infer_type(),
        Type::Option(Box::new(Type::Set(Box::new(Type::dimensionless_scalar())))),
        "Option(Some(empty Set)) should produce Option(Set(Real)) via inner infer_type()"
    );
}

#[test]
fn infer_type_nested_empty_list_preserves_structure() {
    use reify_core::ty::Type;
    // List(vec![List(vec![])]) — the inner list is empty so try_infer_type
    // returns None for both inner and outer. infer_type() should recurse
    // into the first element, producing List(List(Real)) not List(Real).
    let v = Value::List(vec![Value::List(vec![])]);
    assert_eq!(
        v.infer_type(),
        Type::List(Box::new(Type::List(Box::new(Type::dimensionless_scalar())))),
        "List([List([])]) should produce List(List(Real)), not List(Real)"
    );
}

#[test]
fn infer_type_nested_empty_set_preserves_structure() {
    use reify_core::ty::Type;
    let v = Value::Set([Value::Set(BTreeSet::new())].into_iter().collect());
    assert_eq!(
        v.infer_type(),
        Type::Set(Box::new(Type::Set(Box::new(Type::dimensionless_scalar())))),
        "Set({{Set({{}})}}) should produce Set(Set(Real)), not Set(Real)"
    );
}

#[test]
fn infer_type_map_with_ambiguous_values_preserves_structure() {
    use reify_core::ty::Type;
    // Map with a string key and an empty list value — the value is ambiguous.
    let mut m = std::collections::BTreeMap::new();
    m.insert(Value::String("k".into()), Value::List(vec![]));
    let v = Value::Map(m);
    assert_eq!(
        v.infer_type(),
        Type::Map(
            Box::new(Type::String),
            Box::new(Type::List(Box::new(Type::dimensionless_scalar())))
        ),
        "Map with empty-list value should produce Map(String, List(Real))"
    );
}

#[test]
fn try_infer_type_option_some_ambiguous_returns_none() {
    // try_infer_type() propagates None upward for nested ambiguous cases.
    // Option(Some(empty List)) — the inner try_infer_type() returns None
    // (empty list is ambiguous), and the ? propagates that None outward.
    let v = Value::Option(Some(Box::new(Value::List(vec![]))));
    assert_eq!(
        v.try_infer_type(),
        None,
        "try_infer_type() on Option(Some(empty List)) should return None (inner is ambiguous)"
    );
}

// ── Point/Vector infer_type / try_infer_type tests (task 3749) ──────────

/// Empty Point has no inferable quantity type — try_infer_type() returns None.
///
/// Mirrors `try_infer_type_empty_list_returns_none`: the `?` on
/// `components.first()?` propagates None out of the Point arm.
#[test]
fn try_infer_type_empty_point_returns_none() {
    let v = Value::Point(vec![]);
    assert_eq!(
        v.try_infer_type(),
        None,
        "empty Point has no inferable quantity type"
    );
}

/// Empty Vector has no inferable quantity type — try_infer_type() returns None.
#[test]
fn try_infer_type_empty_vector_returns_none() {
    let v = Value::Vector(vec![]);
    assert_eq!(
        v.try_infer_type(),
        None,
        "empty Vector has no inferable quantity type"
    );
}

/// Non-empty Point — infer_type() returns the correct Type::Point.
///
/// This exercises the happy path (n > 0), which is unaffected by step-04.
#[test]
fn infer_type_nonempty_point_returns_point_real() {
    use reify_core::ty::Type;
    let v = Value::Point(vec![Value::Real(1.0), Value::Real(2.0)]);
    assert_eq!(
        v.infer_type(),
        Type::Point {
            n: 2,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
        "non-empty Point(Real, Real) should infer as Type::Point {{ n: 2, quantity: Real }}"
    );
}

/// Non-empty Vector — infer_type() returns the correct Type::Vector.
#[test]
fn infer_type_nonempty_vector_returns_vector_real() {
    use reify_core::ty::Type;
    let v = Value::Vector(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)]);
    assert_eq!(
        v.infer_type(),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
        "non-empty Vector(Real×3) should infer as Type::Vector {{ n: 3, quantity: Real }}"
    );
}

/// `infer_type()` on an empty `Value::Point` panics in debug builds (debug_assert).
///
/// Gated by `#[cfg(debug_assertions)]` — in release builds the debug_assert is a
/// no-op and the `unreachable!()` arm is not exercised (task 3749, step-04 tightening).
/// Expected panic message matches the string written to the debug_assert in step-04.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "empty Point")]
fn infer_type_empty_point_panics_in_debug() {
    let _ = Value::Point(vec![]).infer_type();
}

/// `infer_type()` on an empty `Value::Vector` panics in debug builds (debug_assert).
///
/// Gated by `#[cfg(debug_assertions)]` — in release builds the debug_assert is a
/// no-op and the `unreachable!()` arm is not exercised (task 3749, step-04 tightening).
/// Expected panic message matches the string written to the debug_assert in step-04.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "empty Vector")]
fn infer_type_empty_vector_panics_in_debug() {
    let _ = Value::Vector(vec![]).infer_type();
}

mod registry_free_constructor_tests {
    use super::{PersistentMap, StructureInstanceData, StructureTypeId, Value};

    #[test]
    fn registry_free_mints_the_registry_free_sentinel_at_version_one() {
        let fields: PersistentMap<String, Value> = [("area".to_string(), Value::Real(2.5))]
            .into_iter()
            .collect();
        let data = StructureInstanceData::registry_free("MidSurfaceMesh", fields.clone());

        assert_eq!(StructureTypeId::REGISTRY_FREE, StructureTypeId(u32::MAX));
        assert_eq!(data.type_id, StructureTypeId::REGISTRY_FREE);
        assert_eq!(data.type_name, "MidSurfaceMesh");
        assert_eq!(data.version, 1);
        assert_eq!(data.fields, fields);
    }
}

// ── Materialized annotation overlay tests (task 3556 / annotation-args ε) ───
//
// RED: fails to COMPILE until MATERIALIZED_ANNOTATIONS_KEY, MaterializedAnnotation,
// StructureInstanceData::annotation(), and StructureInstanceData::set_materialized_annotation()
// are added in step-2.
mod materialized_annotation_overlay_tests {
    use super::{
        MaterializedAnnotation, PersistentMap, StructureInstanceData, StructureTypeId, Value,
        MATERIALIZED_ANNOTATIONS_KEY,
    };

    fn make_base_data() -> StructureInstanceData {
        let fields: PersistentMap<String, Value> =
            [("dummy".to_string(), Value::Real(0.0))]
                .into_iter()
                .collect();
        StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: "Foo".to_string(),
            version: 1,
            fields,
        }
    }

    /// (a) Accessor round-trip: attach overlay, then query it via `annotation()`.
    #[test]
    fn annotation_overlay_roundtrip() {
        let mut data = make_base_data();
        data.set_materialized_annotation(
            "test_eval",
            "value",
            Value::Real(3.0),
        );
        // Verify the overlay is stored under the reserved key.
        assert!(
            data.fields.get(MATERIALIZED_ANNOTATIONS_KEY).is_some(),
            "overlay must be stored under MATERIALIZED_ANNOTATIONS_KEY"
        );
        let ann: Option<MaterializedAnnotation<'_>> = data.annotation("test_eval");
        assert_eq!(
            ann.and_then(|a| a.arg_value("value")),
            Some(&Value::Real(3.0)),
            "overlay round-trip failed"
        );
        // Missing annotation returns None.
        assert!(data.annotation("missing").is_none());
        // Missing arg returns None.
        assert!(
            data.annotation("test_eval")
                .and_then(|a| a.arg_value("nope"))
                .is_none()
        );
    }

    /// (b) Invariance: identical user-fields, one with overlay and one without,
    ///     must compare == AND have equal content_hash().
    #[test]
    fn overlay_excluded_from_identity() {
        let base = make_base_data();
        let mut with_overlay = base.clone();
        with_overlay.set_materialized_annotation("test_eval", "value", Value::Real(3.0));

        // PartialEq must ignore the reserved overlay key.
        assert_eq!(
            Value::StructureInstance(Box::new(base.clone())),
            Value::StructureInstance(Box::new(with_overlay.clone())),
            "PartialEq must ignore the overlay key"
        );

        // content_hash must be identical.
        let hash_base = Value::StructureInstance(Box::new(base)).content_hash();
        let hash_overlay = Value::StructureInstance(Box::new(with_overlay)).content_hash();
        assert_eq!(hash_base, hash_overlay, "content_hash must ignore the overlay key");
    }
}

// ── Source-span overlay tests (task 4089 / FEA result-model R2) ─────────────
//
// RED: fails to COMPILE until SOURCE_SPAN_KEY, StructureInstanceData::
// with_source_span(), and StructureInstanceData::source_span() are added in
// step-2.
mod source_span_overlay_tests {
    use super::{
        PersistentMap, SourceSpan, StructureInstanceData, StructureTypeId, Value,
        SOURCE_SPAN_KEY,
    };

    fn make_base_data() -> StructureInstanceData {
        let fields: PersistentMap<String, Value> =
            [("target".to_string(), Value::String("tip".to_string()))]
                .into_iter()
                .collect();
        StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: "FixedSupport".to_string(),
            version: 1,
            fields,
        }
    }

    /// Round-trip: `with_source_span(Some(s))` round-trips through `source_span()`;
    /// a bare instance (never given a span) reports `None`.
    #[test]
    fn source_span_roundtrip() {
        let span = SourceSpan::new(10, 25);
        let spanned = make_base_data().with_source_span(Some(span));
        assert_eq!(
            spanned.source_span(),
            Some(span),
            "with_source_span(Some) must round-trip through source_span()"
        );

        let bare = make_base_data();
        assert_eq!(
            bare.source_span(),
            None,
            "an instance never given a span must report source_span() == None"
        );

        // with_source_span(None) is a no-op (per the materialized-annotation
        // overlay precedent: an absent overlay key, not a present-but-empty one).
        let explicit_none = make_base_data().with_source_span(None);
        assert_eq!(explicit_none.source_span(), None);
        assert!(
            explicit_none.fields.get(SOURCE_SPAN_KEY).is_none(),
            "with_source_span(None) must not insert the overlay key"
        );
    }

    /// `user_fields()` (exercised indirectly via content_hash/PartialEq/Ord
    /// below) must exclude the SOURCE_SPAN_KEY entry — assert directly that the
    /// raw `fields` map carries the key (so the test would catch a no-op stub)
    /// while the public surface never leaks it as a user field.
    #[test]
    fn source_span_key_present_in_raw_fields_but_excluded_from_user_view() {
        let span = SourceSpan::new(0, 5);
        let spanned = make_base_data().with_source_span(Some(span));
        assert!(
            spanned.fields.get(SOURCE_SPAN_KEY).is_some(),
            "overlay must be stored under SOURCE_SPAN_KEY in the raw fields map"
        );
    }

    /// Invariance: identical user-fields, one with a source span and one
    /// without, must compare PartialEq-equal, Ord::cmp == Equal, and have
    /// equal content_hash() — source location must never perturb the
    /// persistent cache key (PRD §4.1/§5 grid-metadata invariant feeding
    /// multi-case `grids_equal`).
    #[test]
    fn source_span_excluded_from_identity() {
        let base = make_base_data();
        let mut with_span = base.clone();
        with_span = with_span.with_source_span(Some(SourceSpan::new(3, 30)));

        let v_base = Value::StructureInstance(Box::new(base.clone()));
        let v_span = Value::StructureInstance(Box::new(with_span.clone()));

        assert_eq!(v_base, v_span, "PartialEq must ignore the source-span overlay key");
        assert_eq!(
            v_base.cmp(&v_span),
            std::cmp::Ordering::Equal,
            "Ord::cmp must ignore the source-span overlay key"
        );
        assert_eq!(
            v_base.content_hash(),
            v_span.content_hash(),
            "content_hash must ignore the source-span overlay key"
        );
    }
}
