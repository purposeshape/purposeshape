use super::*;

// -----------------------------------------------------------------------
// Task 3803 — resolve_unit_expr: registry-folding evaluator for UnitExpr
// -----------------------------------------------------------------------
//
// Inline fixture registry shared by step-1 through step-10 tests.
// Seeded with a minimal set of SI units sufficient to cover all test cases:
//   m   → (1.0,    LENGTH)
//   kN  → (1000.0, FORCE)
//   mm  → (0.001,  LENGTH)
//   kg  → (1.0,    MASS)
//   s   → (1.0,    TIME)
//   degC → (1.0,   TEMPERATURE, offset=273.15)  ← affine; seeded in step-9
//
// All UnitEntry fields are pub → struct literals constructed directly;
// no test-support helper needed.

fn make_resolver_registry() -> UnitRegistry {
    use reify_core::{ContentHash, DimensionVector, SourceSpan};
    let mut reg = UnitRegistry::new();
    for (name, dimension, factor, offset) in &[
        ("m", DimensionVector::LENGTH, 1.0_f64, None),
        ("kN", DimensionVector::FORCE, 1000.0_f64, None),
        ("mm", DimensionVector::LENGTH, 0.001_f64, None),
        ("kg", DimensionVector::MASS, 1.0_f64, None),
        ("s", DimensionVector::TIME, 1.0_f64, None),
    ] {
        reg.register(UnitEntry {
            name: name.to_string(),
            dimension: *dimension,
            factor: *factor,
            offset: *offset,
            is_pub: true,
            span: SourceSpan::empty(0),
            content_hash: ContentHash::of_str(name),
            source_module: None,
        })
        .unwrap();
    }
    reg
}

// --- Step-1: Unit fold arm (RED — resolve_unit_expr / UnitResolveError absent) ---

#[test]
fn resolve_unit_expr_unit_m_returns_length_factor_1() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(10, 11);
    let result = resolve_unit_expr(&reify_ast::UnitExpr::Unit("m".to_string()), &reg, use_span);
    let (factor, dim) = result.expect("m must resolve successfully");
    assert!(
        (factor - 1.0).abs() < 1e-9,
        "m: factor must ≈ 1.0, got {factor}"
    );
    assert_eq!(dim, DimensionVector::LENGTH, "m: dimension must be LENGTH");
}

#[test]
fn resolve_unit_expr_unit_kn_returns_force_factor_1000() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(10, 12);
    let result =
        resolve_unit_expr(&reify_ast::UnitExpr::Unit("kN".to_string()), &reg, use_span);
    let (factor, dim) = result.expect("kN must resolve successfully");
    assert!(
        (factor - 1000.0).abs() < 1e-9,
        "kN: factor must ≈ 1000.0, got {factor}"
    );
    assert_eq!(dim, DimensionVector::FORCE, "kN: dimension must be FORCE");
}

#[test]
fn resolve_unit_expr_unknown_unit_returns_err_with_use_site_span() {
    use reify_core::SourceSpan;
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(20, 23);
    let err = resolve_unit_expr(
        &reify_ast::UnitExpr::Unit("kgg".to_string()),
        &reg,
        use_span,
    )
    .expect_err("kgg must not resolve");
    assert_eq!(
        err,
        UnitResolveError::UnknownUnit {
            name: "kgg".to_string(),
            span: use_span,
        },
        "error must carry the offending name and the use-site span"
    );
}

// --- Step-3/4: Mul fold arm ---

#[test]
fn resolve_unit_expr_mul_kn_m_returns_torque_factor_1000() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(30, 35);
    // 5kN*m = Mul(Unit("kN"), Unit("m"))
    let expr = reify_ast::UnitExpr::Mul(
        Box::new(reify_ast::UnitExpr::Unit("kN".to_string())),
        Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("kN*m must resolve successfully");
    assert!(
        (factor - 1000.0).abs() < 1e-9,
        "kN*m: factor must ≈ 1000.0 (1000.0 * 1.0), got {factor}"
    );
    // FORCE (kg·m·s⁻²) × LENGTH (m) = kg·m²·s⁻²  (= ENERGY)
    let expected_dim = DimensionVector::FORCE.mul(&DimensionVector::LENGTH);
    assert_eq!(dim, expected_dim, "kN*m: dimension must be FORCE·LENGTH");
}

// --- Step-5: Div fold arm (RED — todo!() panics) ---

#[test]
fn resolve_unit_expr_div_left_assoc_dynamic_viscosity() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(40, 49);
    // kg/m/s = Div(Div(Unit("kg"), Unit("m")), Unit("s"))
    let expr = reify_ast::UnitExpr::Div(
        Box::new(reify_ast::UnitExpr::Div(
            Box::new(reify_ast::UnitExpr::Unit("kg".to_string())),
            Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
        )),
        Box::new(reify_ast::UnitExpr::Unit("s".to_string())),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("kg/m/s must resolve successfully");
    // All SI base units → factor = 1.0/1.0/1.0 = 1.0
    assert!(
        (factor - 1.0).abs() < 1e-9,
        "kg/m/s: factor must ≈ 1.0, got {factor}"
    );
    assert_eq!(
        dim,
        DimensionVector::DYNAMIC_VISCOSITY,
        "kg/m/s dimension must be DYNAMIC_VISCOSITY (kg·m⁻¹·s⁻¹)"
    );
}

#[test]
fn resolve_unit_expr_div_factor_divides() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(50, 54);
    // kN/m = Div(Unit("kN"), Unit("m"))
    let expr = reify_ast::UnitExpr::Div(
        Box::new(reify_ast::UnitExpr::Unit("kN".to_string())),
        Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("kN/m must resolve successfully");
    // 1000.0 / 1.0 = 1000.0
    assert!(
        (factor - 1000.0).abs() < 1e-9,
        "kN/m: factor must ≈ 1000.0, got {factor}"
    );
    let expected_dim = DimensionVector::FORCE.div(&DimensionVector::LENGTH);
    assert_eq!(dim, expected_dim, "kN/m: dimension must be FORCE/LENGTH");
}

// --- Step-7: Pow fold arm (RED — todo!() panics) ---

#[test]
fn resolve_unit_expr_pow_mm_squared_is_area() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(60, 64);
    // mm^2 = Pow(Unit("mm"), 2)
    let expr = reify_ast::UnitExpr::Pow(
        Box::new(reify_ast::UnitExpr::Unit("mm".to_string())),
        reify_core::Rational::new(2, 1),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("mm^2 must resolve successfully");
    // 0.001.powi(2) = 1e-6
    assert!(
        (factor - 1e-6).abs() < 1e-15,
        "mm^2: factor must ≈ 1e-6, got {factor}"
    );
    assert_eq!(dim, DimensionVector::AREA, "mm^2: dimension must be AREA");
}

#[test]
fn resolve_unit_expr_pow_negative_exponent_s_minus2() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(70, 74);
    // s^-2 = Pow(Unit("s"), -2)
    let expr = reify_ast::UnitExpr::Pow(
        Box::new(reify_ast::UnitExpr::Unit("s".to_string())),
        reify_core::Rational::new(-2, 1),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("s^-2 must resolve successfully");
    assert!(
        (factor - 1.0).abs() < 1e-9,
        "s^-2: factor must ≈ 1.0 (1.0^-2), got {factor}"
    );
    let expected_dim = DimensionVector::TIME.pow(-2);
    assert_eq!(dim, expected_dim, "s^-2: dimension must be TIME^-2");
}

#[test]
fn resolve_unit_expr_pow_zero_exponent_is_dimensionless() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(80, 83);
    // m^0 = Pow(Unit("m"), 0)
    let expr = reify_ast::UnitExpr::Pow(
        Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
        reify_core::Rational::ZERO,
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("m^0 must resolve successfully");
    assert!(
        (factor - 1.0).abs() < 1e-9,
        "m^0: factor must ≈ 1.0 (1.0^0), got {factor}"
    );
    assert_eq!(
        dim,
        DimensionVector::DIMENSIONLESS,
        "m^0: dimension must be DIMENSIONLESS"
    );
}

#[test]
fn resolve_unit_expr_div_pow_kg_per_m3_is_mass_density() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let use_span = SourceSpan::new(90, 96);
    // kg/m^3 = Div(Unit("kg"), Pow(Unit("m"), 3))
    let expr = reify_ast::UnitExpr::Div(
        Box::new(reify_ast::UnitExpr::Unit("kg".to_string())),
        Box::new(reify_ast::UnitExpr::Pow(
            Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
            reify_core::Rational::new(3, 1),
        )),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, use_span).expect("kg/m^3 must resolve successfully");
    // factor = 1.0 / 1.0^3 = 1.0
    assert!(
        (factor - 1.0).abs() < 1e-9,
        "kg/m^3: factor must ≈ 1.0, got {factor}"
    );
    assert_eq!(
        dim,
        DimensionVector::MASS_DENSITY,
        "kg/m^3: dimension must be MASS_DENSITY"
    );
}

// --- Task #9236: rational exponents fold through the Pow arm ---

/// `Pow(Unit(name), num/den)`.
fn rational_pow(name: &str, num: i16, den: i16) -> reify_ast::UnitExpr {
    reify_ast::UnitExpr::Pow(
        Box::new(reify_ast::UnitExpr::Unit(name.to_string())),
        reify_core::Rational::new(num, den),
    )
}

#[test]
fn resolve_unit_expr_pow_half_of_m_is_root_length_at_factor_exactly_one() {
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_resolver_registry();
    let (factor, dim) =
        resolve_unit_expr(&rational_pow("m", 1, 2), &reg, SourceSpan::new(0, 6))
            .expect("m^1/2 must resolve");
    assert_eq!(
        factor.to_bits(),
        1.0f64.to_bits(),
        "m^1/2: a factor-1.0 atom must fold to exactly 1.0, got {factor}"
    );
    assert_eq!(dim, DimensionVector::LENGTH.root(2));
}

#[test]
fn resolve_unit_expr_pow_half_of_mm_takes_the_real_square_root_of_the_factor() {
    use reify_core::SourceSpan;
    let reg = make_resolver_registry();
    let (factor, _) = resolve_unit_expr(&rational_pow("mm", 1, 2), &reg, SourceSpan::new(0, 7))
        .expect("mm^1/2 must resolve");
    // A value check, not a bit-for-bit one: a libm `pow` and a correctly rounded
    // `sqrt` may differ by an ULP (~2e-16 relative here), so allow 1e-15.
    let expected = 0.001f64.sqrt();
    let rel_err = ((factor - expected) / expected).abs();
    assert!(
        rel_err < 1e-15,
        "mm^1/2: factor must be sqrt(1e-3) = {expected} within 1e-15 relative, \
         got {factor} (rel err {rel_err:e})"
    );
}

#[test]
fn resolve_unit_expr_mpa_times_root_m_is_fracture_toughness() {
    use reify_core::{ContentHash, DimensionVector, SourceSpan};
    let mut reg = make_resolver_registry();
    reg.register(UnitEntry {
        name: "MPa".to_string(),
        dimension: DimensionVector::PRESSURE,
        factor: 1e6,
        offset: None,
        is_pub: true,
        span: SourceSpan::empty(0),
        content_hash: ContentHash::of_str("MPa"),
        source_module: None,
    })
    .unwrap();
    let expr = reify_ast::UnitExpr::Mul(
        Box::new(reify_ast::UnitExpr::Unit("MPa".to_string())),
        Box::new(rational_pow("m", 1, 2)),
    );
    let (factor, dim) =
        resolve_unit_expr(&expr, &reg, SourceSpan::new(0, 9)).expect("MPa*m^1/2 must resolve");
    assert_eq!(factor, 1e6, "MPa*m^1/2: factor must be 1e6");
    assert_eq!(dim, DimensionVector::FRACTURE_TOUGHNESS);
}

/// Each written exponent is in range, but the folded Length exponent is
/// 127^3: an error, never a debug panic or a release wrap.
#[test]
fn resolve_unit_expr_nested_pow_that_overflows_the_dimension_is_an_error() {
    use reify_core::{Rational, SourceSpan};
    let reg = make_resolver_registry();
    let pow = |base: reify_ast::UnitExpr, num: i16, den: i16| {
        reify_ast::UnitExpr::Pow(Box::new(base), Rational::new(num, den))
    };
    for (num, den) in [(127, 1), (1, 127)] {
        let expr = pow(pow(rational_pow("m", num, den), num, den), num, den);
        let err = resolve_unit_expr(&expr, &reg, SourceSpan::new(0, 12))
            .expect_err("a dimension exponent beyond i16 must be refused");
        assert!(
            matches!(err, UnitResolveError::DimensionOverflow { .. }),
            "m^{num}/{den} cubed: expected DimensionOverflow, got {err:?}"
        );
    }
}

/// `m^1/127*m^1/126*m^1/125` (and the `/` spelling) sums to a Length
/// exponent whose denominator is 2000250: an error, never a panic or wrap.
#[test]
fn resolve_unit_expr_product_that_overflows_the_dimension_is_an_error() {
    use reify_core::SourceSpan;
    let reg = make_resolver_registry();
    type Combine =
        fn(Box<reify_ast::UnitExpr>, Box<reify_ast::UnitExpr>) -> reify_ast::UnitExpr;
    for combine in [
        reify_ast::UnitExpr::Mul as Combine,
        reify_ast::UnitExpr::Div,
    ] {
        let expr = combine(
            Box::new(combine(
                Box::new(rational_pow("m", 1, 127)),
                Box::new(rational_pow("m", 1, 126)),
            )),
            Box::new(rational_pow("m", 1, 125)),
        );
        let err = resolve_unit_expr(&expr, &reg, SourceSpan::new(0, 20))
            .expect_err("a dimension exponent beyond i16 must be refused");
        assert!(
            matches!(err, UnitResolveError::DimensionOverflow { .. }),
            "expected DimensionOverflow, got {err:?}"
        );
    }
}

/// The denominator is bounded too: `reify_core::unit_exponent_in_range`.
#[test]
fn resolve_unit_expr_pow_denominator_outside_i8_is_out_of_range() {
    use reify_core::SourceSpan;
    let reg = make_resolver_registry();
    let err = resolve_unit_expr(&rational_pow("m", 1, 200), &reg, SourceSpan::new(0, 8))
        .expect_err("m^1/200 must be rejected");
    assert!(
        matches!(err, UnitResolveError::ExponentOutOfRange { .. }),
        "expected ExponentOutOfRange, got {err:?}"
    );
}

// --- Step-9: affine-rejection tests (RED — AffineUnitInCompound variant absent) ---

fn make_affine_registry() -> UnitRegistry {
    use reify_core::{ContentHash, DimensionVector, SourceSpan};
    let mut reg = make_resolver_registry();
    // degC is an affine unit: si_value = value * 1.0 + 273.15
    reg.register(UnitEntry {
        name: "degC".to_string(),
        dimension: DimensionVector::TEMPERATURE,
        factor: 1.0,
        offset: Some(273.15),
        is_pub: true,
        span: SourceSpan::empty(0),
        content_hash: ContentHash::of_str("degC"),
        source_module: None,
    })
    .unwrap();
    reg
}

#[test]
fn resolve_unit_expr_affine_in_compound_div_rejected() {
    use reify_core::SourceSpan;
    let reg = make_affine_registry();
    let use_span = SourceSpan::new(100, 108);
    // 5degC/m = Div(Unit("degC"), Unit("m"))
    let expr = reify_ast::UnitExpr::Div(
        Box::new(reify_ast::UnitExpr::Unit("degC".to_string())),
        Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
    );
    let err = resolve_unit_expr(&expr, &reg, use_span).expect_err("degC/m must be rejected");
    assert_eq!(
        err,
        UnitResolveError::AffineUnitInCompound {
            name: "degC".to_string(),
            span: use_span,
        },
        "error must be AffineUnitInCompound with offending name and use-site span"
    );
}

#[test]
fn resolve_unit_expr_bare_affine_unit_also_rejected() {
    // Even a bare `Unit("degC")` returns AffineUnitInCompound — the fold
    // never silently drops an offset. Bare affine literals must use the
    // standalone lookup_unit_in_registry / unit_to_scalar path.
    use reify_core::SourceSpan;
    let reg = make_affine_registry();
    let use_span = SourceSpan::new(110, 114);
    let err = resolve_unit_expr(
        &reify_ast::UnitExpr::Unit("degC".to_string()),
        &reg,
        use_span,
    )
    .expect_err("bare Unit(degC) must be rejected by resolve_unit_expr");
    assert_eq!(
        err,
        UnitResolveError::AffineUnitInCompound {
            name: "degC".to_string(),
            span: use_span,
        },
        "bare affine unit must produce AffineUnitInCompound error"
    );
}

#[test]
fn resolve_unit_expr_non_affine_compound_still_resolves() {
    // Regression: adding the affine guard must not break non-affine units.
    use reify_core::{DimensionVector, SourceSpan};
    let reg = make_affine_registry();
    let use_span = SourceSpan::new(120, 124);
    let expr = reify_ast::UnitExpr::Mul(
        Box::new(reify_ast::UnitExpr::Unit("kg".to_string())),
        Box::new(reify_ast::UnitExpr::Unit("m".to_string())),
    );
    let (factor, dim) = resolve_unit_expr(&expr, &reg, use_span)
        .expect("kg*m must still resolve after affine guard is added");
    assert!((factor - 1.0).abs() < 1e-9);
    assert_eq!(dim, DimensionVector::MASS.mul(&DimensionVector::LENGTH));
}

// --- Task 4173: bare SI base units A / mol / cd in unit_to_scalar ---

#[test]
fn unit_to_scalar_resolves_bare_si_base_units_a_mol_cd() {
    use reify_core::DimensionVector;

    // Table-driven: (unit string, expected DimensionVector) — all factor 1.0.
    for (unit, expected) in [
        ("A", DimensionVector::CURRENT),
        ("mol", DimensionVector::AMOUNT_OF_SUBSTANCE),
        ("cd", DimensionVector::LUMINOUS_INTENSITY),
    ] {
        let (val, dim) = unit_to_scalar(2.0, unit)
            .unwrap_or_else(|| panic!("bare SI base unit {unit} must resolve"));
        assert_eq!(dim, expected, "{unit}: returned DimensionVector mismatch");
        match val {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                assert!(
                    (si_value - 2.0).abs() < 1e-12,
                    "{unit}: si_value must ≈ 2.0 (factor 1.0), got {si_value}"
                );
                assert_eq!(
                    dimension, expected,
                    "{unit}: Value inner dimension mismatch"
                );
            }
            _ => panic!("{unit}: expected Value::Scalar, got different variant"),
        }
    }
}
