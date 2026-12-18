use super::*;
use crate::value::test_fixtures::{
    make_affine_identity, make_axis, make_bbox, make_direction, make_frame, make_plane,
    make_point3_length, make_point3_max, make_range, make_transform, orient,
};
use reify_core::dimension::DimensionVector;
use std::collections::{BTreeMap, BTreeSet};

// --- Display tests ---

#[test]
fn value_display_bool() {
    assert_eq!(format!("{}", Value::Bool(true)), "true");
    assert_eq!(format!("{}", Value::Bool(false)), "false");
}

#[test]
fn value_display_int() {
    assert_eq!(format!("{}", Value::Int(42)), "42");
    assert_eq!(format!("{}", Value::Int(-7)), "-7");
    assert_eq!(format!("{}", Value::Int(0)), "0");
}

#[test]
fn value_display_real() {
    assert_eq!(format!("{}", Value::Real(3.15)), "3.15");
    assert_eq!(format!("{}", Value::Real(0.0)), "0");
    assert_eq!(format!("{}", Value::Real(-2.5)), "-2.5");
}

#[test]
fn value_display_string() {
    assert_eq!(format!("{}", Value::String("hello".into())), "\"hello\"");
    assert_eq!(format!("{}", Value::String("".into())), "\"\"");
}

#[test]
fn value_display_scalar() {
    let v = Value::length(0.08);
    assert_eq!(format!("{}", v), "0.08 m");
}

#[test]
fn value_display_undef() {
    assert_eq!(format!("{}", Value::Undef), "undef");
}

#[test]
fn value_display_enum() {
    let v = Value::Enum {
        type_name: "Color".into(),
        variant: "Red".into(),
        payload: vec![],
    };
    assert_eq!(format!("{}", v), "Color::Red");
}

#[test]
fn value_display_list() {
    let v = Value::List(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);
    assert_eq!(format!("{}", v), "[1, 2, 3]");
    assert_eq!(format!("{}", Value::List(vec![])), "[]");
}

#[test]
fn value_display_set() {
    let mut s = BTreeSet::new();
    s.insert(Value::Int(1));
    s.insert(Value::Int(2));
    assert_eq!(format!("{}", Value::Set(s)), "{1, 2}");
    assert_eq!(format!("{}", Value::Set(BTreeSet::new())), "{}");
}

#[test]
fn value_display_map() {
    let mut m = BTreeMap::new();
    m.insert(Value::String("a".into()), Value::Int(1));
    assert_eq!(format!("{}", Value::Map(m)), "{\"a\": 1}");
    assert_eq!(format!("{}", Value::Map(BTreeMap::new())), "{}");
}

#[test]
fn value_display_option() {
    assert_eq!(format!("{}", Value::Option(None)), "None");
    assert_eq!(
        format!("{}", Value::Option(Some(Box::new(Value::Int(42))))),
        "Some(42)"
    );
}

// --- Value::Real Display large float regression tests (step-14) ---

#[test]
fn value_display_real_large_positive() {
    // 1e20 is beyond i64::MAX (~9.2e18), so `*r as i64` saturates to i64::MAX.
    // Expected: the full float representation, not the saturated i64 value.
    assert_eq!(format!("{}", Value::Real(1e20)), "100000000000000000000");
}

#[test]
fn value_display_real_large_negative() {
    assert_eq!(format!("{}", Value::Real(-1e20)), "-100000000000000000000");
}

#[test]
fn value_display_real_max_safe_integer() {
    // 2^53 = 9007199254740992, the max integer exactly representable as f64
    assert_eq!(
        format!("{}", Value::Real(9.007199254740992e15)),
        "9007199254740992"
    );
}

#[test]
fn value_display_nested() {
    // List containing Option and Enum values
    let v = Value::List(vec![
        Value::Option(Some(Box::new(Value::Int(1)))),
        Value::Enum {
            type_name: "Color".into(),
            variant: "Red".into(),
        payload: vec![],
        },
        Value::Option(None),
    ]);
    assert_eq!(format!("{}", v), "[Some(1), Color::Red, None]");
}

// --- Value::Tensor tests ---

#[test]
fn value_tensor_display() {
    // rank-1 tensor of 3 length scalars
    let t1 = Value::Tensor(vec![
        Value::length(0.08),
        Value::length(0.10),
        Value::length(0.12),
    ]);
    assert_eq!(format!("{}", t1), "[0.08 m, 0.1 m, 0.12 m]");

    // rank-2 nested tensor of Ints
    let t2 = Value::Tensor(vec![
        Value::Tensor(vec![Value::Int(1), Value::Int(2)]),
        Value::Tensor(vec![Value::Int(3), Value::Int(4)]),
    ]);
    assert_eq!(format!("{}", t2), "[[1, 2], [3, 4]]");
}

// ── Value::Complex Display tests (step-3) ─────────────────────────────────

#[test]
fn value_complex_display_positive_imaginary() {
    let v = Value::Complex {
        re: 3.0,
        im: 4.0,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(format!("{}", v), "3+4i");
}

#[test]
fn value_complex_display_negative_imaginary() {
    let v = Value::Complex {
        re: 3.0,
        im: -4.0,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(format!("{}", v), "3-4i");
}

#[test]
fn value_complex_display_fractional() {
    let v = Value::Complex {
        re: 3.5,
        im: 4.2,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(format!("{}", v), "3.5+4.2i");
}

#[test]
fn value_complex_display_dimensioned() {
    let v = Value::Complex {
        re: 3.0,
        im: 4.0,
        dimension: DimensionVector::LENGTH,
    };
    assert_eq!(format!("{}", v), "(3+4i) m");
}

/// The Complex arm sources its unit from `dimension_unit_label`, the same
/// resolver the Scalar arm and `format_hover` use, so one dimension renders
/// one way across a whole `reify eval` cell dump (task #6674 amendment).
///
/// `value_complex_display_dimensioned` above cannot witness that: LENGTH's
/// curated and composed spellings are both "m", so it passes either way.
/// These rows use dimensions whose two spellings DIFFER.
#[test]
fn value_complex_display_uses_the_curated_unit_label() {
    let curated = Value::Complex {
        re: 3.0,
        im: 4.0,
        dimension: DimensionVector::PRESSURE,
    };
    assert_eq!(
        format!("{}", curated),
        "(3+4i) Pa",
        "a curated dimension must render its registry label, not the composed base-SI form"
    );

    // The fallback arm, mirroring the Scalar arm's Torque row in
    // `display_scalar_fallback_and_composite_arms`: an uncurated dimension
    // keeps the composed base-SI label.
    let uncurated = Value::Complex {
        re: 1.0,
        im: -2.0,
        dimension: DimensionVector::TORQUE,
    };
    assert_eq!(
        format!("{}", uncurated),
        "(1-2i) m^2\u{00b7}kg\u{00b7}s^-2\u{00b7}rad^-1",
        "an uncurated dimension must keep its composed base-SI label"
    );
}

#[test]
fn value_complex_display_zero_imaginary() {
    let v = Value::Complex {
        re: 3.0,
        im: 0.0,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(format!("{}", v), "3+0i");
}

#[test]
fn value_complex_display_negative_real() {
    let v = Value::Complex {
        re: -3.0,
        im: -4.0,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(format!("{}", v), "-3-4i");
}

// ── Value::Orientation tests (step-3) ────────────────────────────────────

#[test]
fn value_orientation_display() {
    let o = orient(1.0, 0.0, 0.0, 0.0);
    assert_eq!(format!("{}", o), "[1, 0, 0, 0]q");
}

#[test]
fn value_orientation_display_fractional() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let o = orient(s, 0.0, 0.0, s);
    let display = format!("{}", o);
    assert!(display.starts_with('['));
    assert!(display.ends_with("]q"));
}

// ── Range Display tests (step-9) ─────────────────────────────────────────

#[test]
fn value_range_display_closed_inclusive() {
    let r = make_range(Some(Value::Int(0)), Some(Value::Int(10)), true, true);
    assert_eq!(format!("{}", r), "[0..10]");
}

#[test]
fn value_range_display_open_exclusive() {
    let r = make_range(Some(Value::Int(0)), Some(Value::Int(10)), false, false);
    assert_eq!(format!("{}", r), "(0..10)");
}

#[test]
fn value_range_display_half_open_lower_inclusive() {
    let r = make_range(Some(Value::Int(0)), Some(Value::Int(10)), true, false);
    assert_eq!(format!("{}", r), "[0..10)");
}

#[test]
fn value_range_display_half_open_upper_inclusive() {
    let r = make_range(Some(Value::Int(0)), Some(Value::Int(10)), false, true);
    assert_eq!(format!("{}", r), "(0..10]");
}

#[test]
fn value_range_display_unbounded_lower() {
    let r = make_range(None, Some(Value::Int(10)), false, true);
    assert_eq!(format!("{}", r), "(-inf..10]");
}

#[test]
fn value_range_display_unbounded_upper() {
    let r = make_range(Some(Value::Int(0)), None, true, false);
    assert_eq!(format!("{}", r), "[0..inf)");
}

#[test]
fn value_range_display_fully_unbounded() {
    let r = make_range(None, None, false, false);
    assert_eq!(format!("{}", r), "(-inf..inf)");
}

#[test]
fn value_range_display_real_bounds() {
    let r = make_range(Some(Value::Real(1.5)), Some(Value::Real(3.5)), true, false);
    assert_eq!(format!("{}", r), "[1.5..3.5)");
}

// ── Range Display with inclusive+None edge cases (task-364 step-4) ─────────

#[test]
fn value_range_display_none_lower_with_inclusive_true() {
    let r = Value::range(None, Some(Value::Int(10)), true, true);
    assert_eq!(format!("{}", r), "(-inf..10]");
}

#[test]
fn value_range_display_none_upper_with_inclusive_true() {
    let r = Value::range(Some(Value::Int(0)), None, true, true);
    assert_eq!(format!("{}", r), "[0..inf)");
}

#[test]
fn value_range_display_both_none_with_inclusive_true() {
    let r = Value::range(None, None, true, true);
    assert_eq!(format!("{}", r), "(-inf..inf)");
}

// ── Bypass normalization-verifying tests (task-364) ─────────────────────
// These construct Value::Range directly (bypassing Value::range()), setting
// invariant-violating flags. Each impl must silently re-normalize so the
// output is correct.

#[test]
fn value_range_bypass_display_renormalizes_lower() {
    // lower=None + lower_inclusive=true → Display must output '(' not '['
    let r = Value::Range {
        lower: None,
        lower_inclusive: true,
        upper: Some(Box::new(Value::Int(10))),
        upper_inclusive: false,
    };
    let s = format!("{}", r);
    assert!(s.starts_with('('), "expected '(' but got: {}", s);
}

#[test]
fn value_range_bypass_display_renormalizes_upper() {
    // upper=None + upper_inclusive=true → Display must output ')' not ']'
    let r = Value::Range {
        lower: Some(Box::new(Value::Int(0))),
        lower_inclusive: true,
        upper: None,
        upper_inclusive: true,
    };
    let s = format!("{}", r);
    assert!(s.ends_with(')'), "expected ')' but got: {}", s);
}

// ── Value::Matrix tests (step-3) ─────────────────────────────────────────

#[test]
fn value_matrix_display_2x3() {
    // (b) 2x3 matrix: [[1, 2, 3], [4, 5, 6]]
    let m = Value::Matrix(vec![
        vec![Value::Int(1), Value::Int(2), Value::Int(3)],
        vec![Value::Int(4), Value::Int(5), Value::Int(6)],
    ]);
    assert_eq!(format!("{}", m), "[[1, 2, 3], [4, 5, 6]]");
}

#[test]
fn value_matrix_display_1x1() {
    // (b) 1x1 matrix: [[1]]
    let m = Value::Matrix(vec![vec![Value::Int(1)]]);
    assert_eq!(format!("{}", m), "[[1]]");
}

// ── Value::Frame tests (step-3) ──────────────────────────────────────────

#[test]
fn value_frame_display() {
    let origin = Value::Point(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let basis = orient(1.0, 0.0, 0.0, 0.0);
    let frame = make_frame(origin, basis);
    let s = format!("{}", frame);
    assert_eq!(s, "frame(point(0 m, 0 m, 0 m), [1, 0, 0, 0]q)");
}

// ── Value::Transform tests (step-3) ──────────────────────────────────────

#[test]
fn value_transform_display() {
    let rotation = orient(1.0, 0.0, 0.0, 0.0);
    let translation = Value::Vector(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let transform = make_transform(rotation, translation);
    let s = format!("{}", transform);
    // Expected: transform([1, 0, 0, 0]q, vec(0 m, 0 m, 0 m))
    assert!(
        s.starts_with("transform("),
        "display should start with 'transform(', got: {}",
        s
    );
    assert!(
        s.contains("[1, 0, 0, 0]q"),
        "display should contain rotation, got: {}",
        s
    );
}

// ── Value::AffineMap tests (step-3 RED / task 3958 α) ───────────────────

#[test]
fn value_affine_map_display() {
    let s = format!("{}", make_affine_identity());
    assert!(
        s.starts_with("affine_map("),
        "display should start with 'affine_map(', got: {}",
        s
    );
}

// ── Value::Plane tests (pre-2) ────────────────────────────────────────────

#[test]
fn value_plane_display() {
    let origin = Value::Point(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let normal = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(1.0)]);
    let plane = make_plane(origin, normal);
    let s = format!("{}", plane);
    assert!(
        s.starts_with("plane("),
        "display should start with 'plane(', got: {}",
        s
    );
}

// ── Value::Axis tests (pre-3) ─────────────────────────────────────────────

#[test]
fn value_axis_display() {
    let origin = Value::Point(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let direction = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(1.0)]);
    let axis = make_axis(origin, direction);
    let s = format!("{}", axis);
    assert!(
        s.starts_with("axis("),
        "display should start with 'axis(', got: {}",
        s
    );
}

// ── Value::Direction tests ─────────────────────────────────────────────────

#[test]
fn value_direction_display() {
    // (d) Display is the round-trip spelling `dir(x, y, z)` (direction-typing
    // C2), through BOTH renderers.
    let d = make_direction(1.0, 0.0, 0.0);
    assert_eq!(format!("{d}"), "dir(1, 0, 0)");
    assert_eq!(d.format_display(), "dir(1, 0, 0)");
}

#[test]
fn value_direction_display_round_trips_bits() {
    // C2: the printed text parses back to the identical Direction — the
    // contract the `dir(..)` literal serialiser relies on.
    for v in [
        [1.0, 1.0, 0.0],
        [0.6, 0.8, 0.0],
        [1.0, 2.0, 3.0],
        [-0.3, 0.4, -0.866],
    ] {
        let d = make_direction(v[0], v[1], v[2]);
        let text = format!("{d}");
        let inner = text
            .strip_prefix("dir(")
            .and_then(|t| t.strip_suffix(')'))
            .unwrap_or_else(|| panic!("not a dir(..) rendering: {text}"));
        let parts: Vec<f64> = inner
            .split(", ")
            .map(|p| p.parse::<f64>().unwrap_or_else(|e| panic!("{p:?} in {text}: {e}")))
            .collect();
        let parsed: [f64; 3] = parts
            .try_into()
            .unwrap_or_else(|p| panic!("expected 3 components in {text}, got {p:?}"));
        let back = Value::Direction(
            crate::direction::UnitVec3::from_vector(parsed).expect("parsed direction"),
        );
        assert_eq!(back, d, "{text}");
        assert_eq!(back.content_hash(), d.content_hash(), "{text}");
    }
}

// ── Value::BoundingBox tests (pre-4) ──────────────────────────────────────

#[test]
fn value_bbox_display() {
    let bbox = make_bbox(make_point3_length(), make_point3_max());
    let s = format!("{}", bbox);
    assert!(
        s.starts_with("bbox("),
        "display should start with 'bbox(', got: {}",
        s
    );
}

// ── dimension_unit_label / format_hover Money tests ──────────────────────

#[test]
fn dimension_unit_label_money_returns_usd() {
    // dimension_unit_label must return "USD" for MONEY, not "SI".
    assert_eq!(
        dimension_unit_label(&DimensionVector::MONEY),
        "USD",
        "dimension_unit_label(MONEY) should return \"USD\" (source-form), not fall through to \"SI\""
    );
}

#[test]
fn format_hover_money_scalar_renders_usd() {
    // Value::Scalar with MONEY dimension must format as "25 USD", not "25 SI".
    let v = Value::Scalar {
        si_value: 25.0,
        dimension: DimensionVector::MONEY,
    };
    assert_eq!(
        v.format_hover(),
        "25 USD",
        "format_hover() on a Money scalar should render \"25 USD\", not \"25 SI\""
    );
}

// ── dimension_unit_label registry curation tests (task #5234) ────────────
// dimension_unit_label now sources curated names from L1's unit-ladder
// registry (reify_core::unit_ladders, via registry_display_default) for
// any dimension whose default rung has si_scale == 1.0 — Mass, Pressure,
// Density, Force, Energy, Power. format_display_pair's `to_display_units`
// is UNCHANGED by this task and still composes MASS_DENSITY's base-SI
// symbols ("kg·m^-3") — seeing "kg/m³" here (hover) and "kg·m^-3" there
// (GUI-cell / format_display_pair) for the same dimension is an
// expected, temporary divergence that L4/L6 (tasks #5235/#5237) unify.

#[test]
fn format_hover_mass_density_scalar_uses_curated_registry_name() {
    // body_density-style scalar must render the registry-curated unit,
    // not the composed "kg·m^-3" (nor the old "1270 SI" leak).
    let v = Value::Scalar {
        si_value: 1270.0,
        dimension: DimensionVector::MASS_DENSITY,
    };
    assert_eq!(
        v.format_hover(),
        "1270 kg/m^3",
        "format_hover() on a MASS_DENSITY scalar should render the registry-curated \"kg/m^3\""
    );
}

#[test]
fn format_display_pair_mass_density_scalar_renders_composed_units() {
    let v = Value::Scalar {
        si_value: 1270.0,
        dimension: DimensionVector::MASS_DENSITY,
    };
    assert_eq!(
        v.format_display_pair(),
        ("1270".to_string(), "kg\u{b7}m^-3".to_string()),
        "format_display_pair() on a MASS_DENSITY scalar should return composed base units, not \"SI\" — to_display_units is unchanged by task #5234"
    );
}

#[test]
fn format_hover_pressure_scalar_uses_curated_registry_name() {
    let v = Value::Scalar {
        si_value: 101_325.0,
        dimension: DimensionVector::PRESSURE,
    };
    assert_eq!(v.format_hover(), "101325 Pa");
}

// ── `impl Display for Value` Scalar-arm pins (task #6674) ────────────────
// The eval-cell render path: `reify eval` reaches this through
// `format!("{}", v)`. Before #6674 nothing pinned Display of a
// Pressure/Density/Force/dimensionless Scalar at all, so these three tests
// are the safety net under the label swap — the first group is the change,
// the other two are the fences that prove the swap is LABEL-ONLY.

/// Curated coherent-SI labels reach the eval cell: every dimension whose
/// registry ladder has a scale-1.0 default rung renders that rung's label
/// instead of the composed base-SI symbols.
#[test]
fn display_scalar_renders_curated_unit_labels() {
    let cases: &[(DimensionVector, f64, &str)] = &[
        (DimensionVector::FREQUENCY, 50.0, "50 Hz"),
        (DimensionVector::STIFFNESS, 1000.0, "1000 N/m"),
        (DimensionVector::PRESSURE, 101_325.0, "101325 Pa"),
        // The exact magnitude from the tensegrity_t_prism golden, so this
        // row doubles as a byte-identity witness for that file.
        (
            DimensionVector::FORCE,
            -3.767_734_597_403_026_5,
            "-3.7677345974030265 N",
        ),
        (DimensionVector::MASS_DENSITY, 1050.0, "1050 kg/m^3"),
        (DimensionVector::ENERGY, 7.0, "7 J"),
        (DimensionVector::POWER, 9.0, "9 W"),
    ];
    for &(dimension, si_value, expected) in cases {
        let v = Value::Scalar {
            si_value,
            dimension,
        };
        assert_eq!(
            format!("{}", v),
            expected,
            "Display of a {dimension:?} scalar should render the curated unit label"
        );
    }
}

/// The eval cell renders the RAW SI magnitude, full stop. This is the
/// acceptance's "no magnitude changes" clause made executable, and the
/// standing fence against a later reroute of this arm through
/// `resolve_display` / `format_display_number`: a scaled rung, a
/// significant-figure rounding, or engineering notation each break a row
/// here.
#[test]
fn display_scalar_never_rescales_or_rounds_the_magnitude() {
    let cases: &[(DimensionVector, f64, &str)] = &[
        // Length's registry default rung is SCALED (mm @ 1e-3); adopting
        // it would render "3 mm" for this value.
        (DimensionVector::LENGTH, 0.003, "0.003 m"),
        // Full f64 spelling, byte for byte: a 12-significant-figure
        // rounding would truncate this.
        (
            DimensionVector::LENGTH,
            0.005_500_000_000_000_000_5,
            "0.0055000000000000005 m",
        ),
        // No engineering notation: this must not become "1×10^-3 mm".
        (DimensionVector::LENGTH, 0.000_001, "0.000001 m"),
        // Angle's default rung is deg @ π/180.
        (DimensionVector::ANGLE, 0.5, "0.5 rad"),
        // Already byte-identical between the composed and curated forms.
        (DimensionVector::MASS, 2.0, "2 kg"),
        (DimensionVector::MONEY, 25.0, "25 USD"),
    ];
    for &(dimension, si_value, expected) in cases {
        let v = Value::Scalar {
            si_value,
            dimension,
        };
        assert_eq!(
            format!("{}", v),
            expected,
            "Display of a {dimension:?} scalar must render the raw SI magnitude under its raw-SI label"
        );
    }
}

/// The arms the curation does NOT reach, and the recursion by which every
/// composite value inherits it.
#[test]
fn display_scalar_fallback_and_composite_arms() {
    // An UNCURATED dimension keeps the composed base-SI form — middle-dot
    // separated, ASCII caret exponents, and never a bare "SI" placeholder
    // (PRD display-unit-preference §4b).
    let torque = Value::Scalar {
        si_value: 4.0,
        dimension: DimensionVector::TORQUE,
    };
    assert_eq!(
        format!("{}", torque),
        "4 m^2\u{00b7}kg\u{00b7}s^-2\u{00b7}rad^-1",
        "an uncurated dimension must keep its composed base-SI label"
    );

    // THE DIMENSIONLESS GUARD. `dimension_unit_label` returns "" here, so
    // an unguarded swap would emit "1.02 " with a trailing space. A
    // dimensionless Scalar is reachable in production — the constraint
    // solver maps non-Type::Scalar auto params onto DIMENSIONLESS and
    // writes them straight into eval-result cells.
    let bare = Value::Scalar {
        si_value: 1.02,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(
        format!("{}", bare),
        "1.02 dimensionless",
        "a dimensionless scalar must keep the composed \"dimensionless\" word, with no trailing space"
    );

    // Composite recursion: List/Point/Vector/StructureInstance/Option all
    // render their elements through this same arm, which is how the eval
    // goldens inherit the label change.
    let list = Value::List(vec![Value::Scalar {
        si_value: 12.0,
        dimension: DimensionVector::FORCE,
    }]);
    assert_eq!(
        format!("{}", list),
        "[12 N]",
        "composite values must inherit the scalar arm's unit label"
    );
}

// ── Value::Complex format_display_pair scaling (task 5198 amend) ─────────
// format_display_pair's Complex arm scales `im` via
// `DimensionVector::display_scale` instead of a second `to_display_units`
// call (reviewer efficiency finding: the discarded second unit label
// allocated needlessly for composed-fallback dimensions). These lock
// that `im` still receives the correct per-dimension scale factor —
// both for a curated scaling arm (LENGTH) and for the composed-fallback
// path (MASS_DENSITY) — so the refactor cannot silently leave `im`
// unscaled or otherwise diverge from `re`.

#[test]
fn format_display_pair_complex_scales_both_re_and_im_for_length() {
    let v = Value::Complex {
        re: 0.005,
        im: 0.003,
        dimension: DimensionVector::LENGTH,
    };
    assert_eq!(
        v.format_display_pair(),
        ("5 + 3i".to_string(), "mm".to_string()),
        "both re and im must be scaled metres->millimetres, not just re"
    );
}

#[test]
fn format_display_pair_complex_composed_dimension_renders_both_parts() {
    let v = Value::Complex {
        re: 1270.0,
        im: 4.0,
        dimension: DimensionVector::MASS_DENSITY,
    };
    assert_eq!(
        v.format_display_pair(),
        ("1270 + 4i".to_string(), "kg\u{b7}m^-3".to_string()),
        "im must render correctly through the composed-fallback (identity-scale) path too"
    );
}

// ── format_display_triple unit tests (Task 3648) ─────────────────────────

/// Scalar mm(4.2) → Some((4.2, "4.2", "mm")):
/// display_value is the engineering-unit f64, formatted string has no unit,
/// and unit_str is the engineering unit symbol.
#[test]
fn format_display_triple_scalar_fractional_returns_f64_formatted_unit() {
    // mm(4.2): si_value = 0.0042, dimension = LENGTH
    // to_display_units(0.0042) on LENGTH → (4.2, "mm")
    let v = Value::Scalar {
        si_value: 0.0042,
        dimension: DimensionVector::LENGTH,
    };
    let (display_value, formatted, unit) =
        v.format_display_triple().expect("Scalar must return Some");
    assert!(
        (display_value - 4.2).abs() < 1e-10,
        "display_value must be 4.2, got {}",
        display_value
    );
    assert_eq!(formatted, "4.2", "formatted must be '4.2'");
    assert_eq!(unit, "mm", "unit must be 'mm'");
}

/// Scalar mm(80.0) → Some((80.0, "80", "mm")):
/// format_display_number trims trailing `.0` for whole numbers.
#[test]
fn format_display_triple_scalar_whole_number_trims_decimal() {
    // mm(80.0): si_value = 0.080, dimension = LENGTH
    // to_display_units(0.080) → (80.0, "mm")
    // format_display_number(80.0) → "80" (no trailing .0)
    let v = Value::Scalar {
        si_value: 0.080,
        dimension: DimensionVector::LENGTH,
    };
    let (display_value, formatted, unit) =
        v.format_display_triple().expect("Scalar must return Some");
    assert!(
        (display_value - 80.0).abs() < 1e-10,
        "display_value must be 80.0, got {}",
        display_value
    );
    assert_eq!(formatted, "80", "formatted must be '80' (no trailing .0)");
    assert_eq!(unit, "mm", "unit must be 'mm'");
}

/// Value::Option(Some(Scalar)) recurses to the inner Scalar, returns Some.
#[test]
fn format_display_triple_option_some_scalar_recurses_to_inner() {
    let inner = Value::Scalar {
        si_value: 0.0042,
        dimension: DimensionVector::LENGTH,
    };
    let v = Value::Option(Some(Box::new(inner)));
    let (display_value, formatted, unit) = v
        .format_display_triple()
        .expect("Option(Some(Scalar)) must recurse and return Some");
    assert!(
        (display_value - 4.2).abs() < 1e-10,
        "Option(Some(Scalar)) must recurse: display_value must be 4.2, got {}",
        display_value
    );
    assert_eq!(formatted, "4.2", "formatted must be '4.2'");
    assert_eq!(unit, "mm", "unit must be 'mm'");
}

/// Non-Scalar variant (Bool) → None:
/// format_display_triple returns None for variants that are not physical
/// scalars; callers handle the None case by emitting their own sentinel.
#[test]
fn format_display_triple_non_scalar_returns_none() {
    assert!(
        Value::Bool(true).format_display_triple().is_none(),
        "Bool must return None — not a physical scalar"
    );
    assert!(
        Value::Int(5).format_display_triple().is_none(),
        "Int must return None — not a physical scalar"
    );
}

/// Value::Option(None) → None: pins the `_ => None` fallthrough arm for the
/// empty-Option case. Distinct from non-Scalar primitives like Bool/Int —
/// Option(None) is an Option wrapper carrying nothing, not a different value
/// family. If a future contributor changes the `_ => None` arm to something
/// more permissive, this test will catch it.
#[test]
fn format_display_triple_option_none_returns_none() {
    assert!(
        Value::Option(None).format_display_triple().is_none(),
        "Option(None) must return None — falls through the `_ => None` arm"
    );
}

// ── Cross-path sig-fig rounding lock (task 5198 amend) ────────────────────
//
// format_display_number is a private choke point; these lock rounding at
// the public boundaries that other crates/consumers actually call, per
// reviewer request, so the guarantee is pinned end-to-end and not just
// for the isolated free function above.

#[test]
fn format_display_method_rounds_ulp_noise() {
    // reify-expr's interp_render (string interpolation, e.g. "{t}" in a
    // quoted literal) calls `Value::format_display()` directly — lock
    // rounding at that method boundary.
    assert_eq!(Value::Real(6.3999999999999995).format_display(), "6.4");
}

#[test]
fn format_display_pair_rounds_ulp_noise_for_composed_dimension() {
    // End-to-end GUI-values-panel / debug-MCP path: Value::Scalar ->
    // DimensionVector::to_display_units (composed fallback, identity
    // scale for MASS_DENSITY) -> format_display_number. Locks that the
    // sig-fig rounding (fix a) and the composed base-unit fallback
    // (fix b) compose correctly through the same Scalar, not just each
    // in isolation.
    let v = Value::Scalar {
        si_value: 6.3999999999999995,
        dimension: DimensionVector::MASS_DENSITY,
    };
    assert_eq!(
        v.format_display_pair(),
        ("6.4".to_string(), "kg\u{b7}m^-3".to_string())
    );
}

// ── Value::format_display Point/Vector relative snap-to-zero (task 5339) ──
//
// End-to-end wiring: format_display seeds the whole-aggregate reference
// and threads it into each component. Value::Real components keep the
// ratios transparent; a dedicated case below covers Value::Scalar's
// display-unit scaling.

#[test]
fn format_display_point_snaps_centroid_dust_relative_to_z() {
    // Real artifact: BottomDeck.centroid. x/y are ~1e-13 dust next to the
    // z sibling (21.5084347502) and must snap to "0"; z is unaffected.
    let v = Value::Point(vec![
        Value::Real(3.86564423998e-13),
        Value::Real(1.56011476434e-13),
        Value::Real(21.5084347502),
    ]);
    assert_eq!(
        v.format_display(),
        format!("point(0, 0, {})", format_display_number(21.5084347502))
    );
}

#[test]
fn format_display_vector_snaps_dust_relative_to_sibling() {
    let v = Value::Vector(vec![
        Value::Real(4e-13),
        Value::Real(0.0),
        Value::Real(21.5),
    ]);
    assert_eq!(v.format_display(), "vec(0, 0, 21.5)");
}

#[test]
fn format_display_point_preserves_comparable_components() {
    // No component is dust relative to another — no-op, matches the
    // pre-5339 rendering exactly.
    let v = Value::Point(vec![
        Value::Real(1.0),
        Value::Real(2.0),
        Value::Real(3.0),
    ]);
    assert_eq!(v.format_display(), "point(1, 2, 3)");
}

#[test]
fn format_display_point_preserves_legit_small_tolerance() {
    // ratio = 0.00005 / 21.5 ≈ 2.33e-6, above the 1e-9 epsilon — a
    // legitimate small tolerance (task 5198) must survive unchanged even
    // alongside a much larger sibling.
    let v = Value::Point(vec![
        Value::Real(0.00005),
        Value::Real(0.0),
        Value::Real(21.5),
    ]);
    assert_eq!(v.format_display(), "point(0.00005, 0, 21.5)");
}

#[test]
fn format_display_point_all_comparable_tiny_not_snapped() {
    // All three components are equally tiny in absolute terms, so none
    // is dust *relative to* a sibling — the relative test must not
    // collapse the whole aggregate to zero just because every component
    // is small in absolute magnitude. Pin the exact rendering (not just
    // "isn't all-zero") so a partial snap or a garbled fallback also
    // fails this test.
    let v = Value::Point(vec![
        Value::Real(1e-13),
        Value::Real(1e-13),
        Value::Real(1e-13),
    ]);
    assert_eq!(
        v.format_display(),
        format!(
            "point({}, {}, {})",
            format_display_number(1e-13),
            format_display_number(1e-13),
            format_display_number(1e-13)
        )
    );
}

#[test]
fn format_display_point_infinite_sibling_disables_snapping() {
    // A non-finite sibling must never zero out an otherwise-dust finite
    // component: the aggregate reference becomes non-finite, which
    // disables the relative snap entirely (format_display_number_rel's
    // guard), so every component falls through to its own unsnapped
    // decimal rendering. Pin the exact string (not just "doesn't start
    // with point(0, ") so a partial snap of a later component, or a
    // garbled inf/NaN rendering, also fails this test.
    let v = Value::Point(vec![
        Value::Real(4e-13),
        Value::Real(f64::INFINITY),
        Value::Real(21.5),
    ]);
    assert_eq!(
        v.format_display(),
        format!(
            "point({}, {}, {})",
            format_display_number(4e-13),
            format_display_number(f64::INFINITY),
            format_display_number(21.5)
        )
    );
}

#[test]
fn format_display_point_nan_sibling_does_not_poison_reference() {
    // f64::max's NaN-ignoring semantics mean a NaN leaf is silently
    // dropped when folding the aggregate reference (unlike an inf
    // sibling, tested above, which propagates into the reference and
    // disables snapping entirely). Here the reference is still 21.5 —
    // computed from the finite 4e-13/21.5 pair alone — so 4e-13 snaps to
    // "0" exactly as it would without the NaN sibling present, and the
    // NaN component itself renders via the unchanged absolute path.
    let v = Value::Point(vec![
        Value::Real(4e-13),
        Value::Real(f64::NAN),
        Value::Real(21.5),
    ]);
    assert_eq!(
        v.format_display(),
        format!("point(0, {}, {})", format_display_number(f64::NAN), format_display_number(21.5))
    );
}

#[test]
fn format_display_list_excluded_from_relative_snap() {
    // List is a heterogeneous collection, not a geometric/tensor
    // aggregate sharing a coordinate frame — relative snapping must not
    // apply, unlike the Point case above with the same magnitudes. Pin
    // the exact absolute-path rendering (not just "isn't the snapped
    // form") so any other corruption also fails this test.
    let v = Value::List(vec![Value::Real(4e-13), Value::Real(21.5)]);
    assert_eq!(
        v.format_display(),
        format!(
            "[{}, {}]",
            format_display_number(4e-13),
            format_display_number(21.5)
        )
    );
}

#[test]
fn format_display_point_scalar_reference_computed_in_display_units() {
    // The centroid case expressed as Value::Scalar{si_value in metres,
    // LENGTH} instead of Value::Real — proves aggregate_magnitude computes
    // the reference from the *display*-unit value (mm, via display_scale's
    // ×1000) and not the raw SI value, matching format_display's own
    // to_display_units conversion for each component.
    //
    // The dust magnitude is chosen to sit inside the band where the ×1000
    // LENGTH scale flips the outcome, so the test actually discriminates
    // the raw-SI bug rather than passing under both:
    //   correct (display reference 21.5084347502 mm):
    //     1e-9 < 1e-9 * 21.5084347502 = 2.15e-8  → snaps to "0"
    //   bug (raw-SI reference 0.0215084347502 m):
    //     1e-9 < 1e-9 * 0.0215084347502 = 2.15e-11 is FALSE
    //     → renders "0.000000001" and this assertion fails.
    // Don't retune these magnitudes without re-checking both lines.
    let v = Value::Point(vec![
        Value::Scalar {
            si_value: 1e-12,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: 1e-12,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: 0.0215084347502,
            dimension: DimensionVector::LENGTH,
        },
    ]);
    assert_eq!(
        v.format_display(),
        format!("point(0, 0, {})", format_display_number(21.5084347502))
    );
}

#[test]
fn format_display_point_scalar_pins_real_centroid_artifact() {
    // The real BottomDeck.centroid magnitudes in Scalar form (x/y ~3.9e-13
    // and ~1.6e-13 mm next to a 21.5084347502 mm z). Kept alongside the
    // discriminating case above so the reported artifact stays pinned
    // end-to-end through the Scalar/display-units path.
    let v = Value::Point(vec![
        Value::Scalar {
            si_value: 3.86564423998e-16,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: 1.56011476434e-16,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: 0.0215084347502,
            dimension: DimensionVector::LENGTH,
        },
    ]);
    assert_eq!(
        v.format_display(),
        format!("point(0, 0, {})", format_display_number(21.5084347502))
    );
}

// ── Value::format_display Tensor relative snap-to-zero (task 5339) ───────
//
// The reference spans the WHOLE tensor, so a 3×3 nested Tensor-of-Tensor
// (the moment_of_inertia shape) judges an off-diagonal in any row against
// the global max, not just that row's own.

#[test]
fn format_display_tensor_snaps_inertia_off_diagonals_relative_to_whole_tensor_max() {
    // reference must be computed over the WHOLE tensor (max diagonal
    // 2.7), not per-row, and threaded unchanged into every row — so
    // every ~1e-18 off-diagonal snaps, including in rows whose own max
    // (e.g. row 0's 1.5) is smaller than the global reference.
    let v = Value::Tensor(vec![
        Value::Tensor(vec![
            Value::Real(1.5),
            Value::Real(8.681e-18),
            Value::Real(-3.0e-18),
        ]),
        Value::Tensor(vec![
            Value::Real(8.681e-18),
            Value::Real(2.1),
            Value::Real(1.0e-18),
        ]),
        Value::Tensor(vec![
            Value::Real(-3.0e-18),
            Value::Real(1.0e-18),
            Value::Real(2.7),
        ]),
    ]);
    assert_eq!(
        v.format_display(),
        "[[1.5, 0, 0], [0, 2.1, 0], [0, 0, 2.7]]"
    );
}

#[test]
fn format_display_tensor_flat_snaps_dust_relative_to_sibling() {
    let v = Value::Tensor(vec![Value::Real(4e-13), Value::Real(21.5)]);
    assert_eq!(v.format_display(), "[0, 21.5]");
}

#[test]
fn format_display_tensor_preserves_comparable_components() {
    let v = Value::Tensor(vec![Value::Real(1.0), Value::Real(2.0)]);
    assert_eq!(v.format_display(), "[1, 2]");
}

#[test]
fn format_display_tensor_nested_point_threads_outer_reference() {
    // A Point nested inside a Tensor must snap relative to the WHOLE
    // tensor's magnitude, not a magnitude recomputed from just its own
    // components: aggregate_magnitude recurses into a nested Point's
    // items when folding the outer reference, and format_display_rel's
    // Point arm threads that SAME outer reference back in — it does not
    // fall back to format_display() (which would recompute a smaller
    // local reference scoped to just that one Point). Without the Point
    // arm, the first Point below would render its own 4e-13 unsnapped,
    // since 4e-13 is its own row's max (ratio 1.0) even though it is
    // dust (ratio ~1.86e-14) relative to the second Point's 21.5.
    let v = Value::Tensor(vec![
        Value::Point(vec![Value::Real(4e-13), Value::Real(0.0), Value::Real(0.0)]),
        Value::Point(vec![Value::Real(21.5), Value::Real(0.0), Value::Real(0.0)]),
    ]);
    assert_eq!(
        v.format_display(),
        "[point(0, 0, 0), point(21.5, 0, 0)]"
    );
}

// ── Value::format_display Matrix relative snap-to-zero (task 5339) ───────
//
// The reference spans the whole matrix and is threaded into every cell of
// every row. The comparable-entries case guards the existing golden shape
// (gui types_tests / cli_eval_geometry pin `[[1, 2], [3, 4]]` output).

#[test]
fn format_display_matrix_snaps_near_zero_entries_relative_to_whole_matrix_max() {
    let v = Value::Matrix(vec![
        vec![Value::Real(1.5), Value::Real(4e-13)],
        vec![Value::Real(4e-13), Value::Real(2.1)],
    ]);
    assert_eq!(v.format_display(), "[[1.5, 0], [0, 2.1]]");
}

#[test]
fn format_display_matrix_preserves_comparable_entries() {
    let v = Value::Matrix(vec![
        vec![Value::Real(1.0), Value::Real(2.0)],
        vec![Value::Real(3.0), Value::Real(4.0)],
    ]);
    assert_eq!(v.format_display(), "[[1, 2], [3, 4]]");
}

// ── Complex as an aggregate member (task 5339) ───────────────────────────
//
// Complex is a numeric leaf, so it must participate on BOTH sides: it
// contributes to aggregate_magnitude's reference, and its own parts snap
// against that reference. Missing either half silently folds a
// Tensor/Matrix of Complex to reference == 0.0, losing the snap wholesale.

#[test]
fn format_display_tensor_complex_member_contributes_to_reference() {
    // Without the aggregate_magnitude Complex arm the reference folds to
    // 4e-13 (the Complex contributing 0.0), so the dust component is its
    // own max and renders unsnapped.
    let v = Value::Tensor(vec![
        Value::Real(4e-13),
        Value::Complex {
            re: 21.5,
            im: 0.0,
            dimension: DimensionVector::DIMENSIONLESS,
        },
    ]);
    assert_eq!(v.format_display(), "[0, 21.5 + 0i]");
}

#[test]
fn format_display_tensor_complex_parts_snap_against_outer_reference() {
    // Without the format_display_rel Complex arm this falls through to
    // format_display and renders "21.5 + 0.0000000000008i".
    let v = Value::Tensor(vec![
        Value::Complex {
            re: 21.5,
            im: 8e-13,
            dimension: DimensionVector::DIMENSIONLESS,
        },
        Value::Real(1.0),
    ]);
    assert_eq!(v.format_display(), "[21.5 + 0i, 1]");
}

#[test]
fn format_display_tensor_complex_reference_computed_in_display_units() {
    // Both the Complex's contribution to the reference and its own parts
    // are taken in display units (mm, via display_scale's ×1000), matching
    // format_display's to_display_units rendering: reference is 21.5 mm,
    // not 0.0215 m, so the 1e-9 mm dust part snaps (1e-9 < 2.15e-8) where
    // a raw-SI reference (threshold 2.15e-11) would leave it rendered.
    let v = Value::Tensor(vec![
        Value::Complex {
            re: 0.0215,
            im: 1e-12,
            dimension: DimensionVector::LENGTH,
        },
        Value::Scalar {
            si_value: 1e-12,
            dimension: DimensionVector::LENGTH,
        },
    ]);
    assert_eq!(v.format_display(), "[21.5 + 0i, 0]");
}

#[test]
fn format_display_standalone_complex_is_not_relatively_snapped() {
    // A lone Complex is a leaf, not an aggregate: like a lone Scalar it
    // has no containing aggregate to be judged dust against, so it keeps
    // the unchanged absolute-path rendering (matching
    // format_display_pair's Complex arm). The snap only applies once it
    // is a member of a Tensor/Point/Vector/Matrix, as pinned above.
    let v = Value::Complex {
        re: 21.5,
        im: 8e-13,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(
        v.format_display(),
        format!("21.5 + {}i", format_display_number(8e-13))
    );
}

// ── Value::Selector substrate tests (step-3 RED / task 4116 α) ───────────
//
// These tests reference GeometryHandleRef, SelectorValue, LeafQuery, SelectorNode,
// and Value::Selector which don't exist until step-4. They fail to compile
// until the step-4 implementation lands.
mod selector {
    use super::*;
    use reify_core::ty::SelectorKind;
    use crate::value::{SelectorValue, LeafQuery};
    use crate::value::test_fixtures::ghr;

    // (e) Display for Value::Selector produces a non-empty stable string.
    #[test]
    fn value_selector_display_non_empty() {
        let target = ghr("B", 0, [0u8; 32], 1);
        let q = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
        let sv = SelectorValue::leaf(SelectorKind::Face, target, q).unwrap();
        let v = Value::Selector(sv);
        let s = format!("{}", v);
        assert!(!s.is_empty(), "Display of Value::Selector must be non-empty");
        // Second construction produces the same Display string (stable)
        let target2 = ghr("B", 0, [0u8; 32], 1);
        let q2 = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
        let sv2 = SelectorValue::leaf(SelectorKind::Face, target2, q2).unwrap();
        let v2 = Value::Selector(sv2);
        assert_eq!(format!("{}", v), format!("{}", v2),
            "Display of equal selectors must produce identical strings");
    }
}

// ── Value::Geometry prints the description's tree ──────────────────────────
mod geometry {
    use super::*;
    use crate::value::GeometryDescription;

    fn a_box() -> GeometryDescription {
        GeometryDescription::operation(
            "box",
            vec![
                Value::length(0.04),
                Value::length(0.04),
                Value::length(0.005),
            ],
        )
        .expect("a well-formed box description")
    }

    #[test]
    fn display_is_the_description_s_printed_tree() {
        let d = a_box();
        let v = Value::Geometry(d.clone());
        assert_eq!(format!("{v}"), format!("{d}"));
    }

    #[test]
    fn hover_and_display_text_name_the_root_operation() {
        let v = Value::Geometry(a_box());
        assert!(v.format_hover().contains("box"), "{}", v.format_hover());
        assert!(v.format_display().contains("box"), "{}", v.format_display());
    }
}
