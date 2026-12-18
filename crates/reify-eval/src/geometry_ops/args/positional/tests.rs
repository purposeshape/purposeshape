use super::*;
use crate::geometry_ops::test_support::{
    kh, literal_bool, literal_f64, literal_length, literal_scalar, point3_length_value,
};

    /// Bare `Value::Real` components in a `Value::Point` are NOT a valid
    /// production shape for a `Type::Point<Length>` cell.  The function MUST
    /// return `None` (returning `Some([...])` would silently reinterpret the
    /// raw floats as SI metres at the kernel boundary — exactly the hazard this
    /// closes).  All production mocks use `Value::length(...)` components (i.e.
    /// `Value::Scalar { dimension: LENGTH, .. }`).
    ///
    /// FLIP (task ε, evaluate-then-accept): the resolver now EVALUATES the arg
    /// and, on this defined-but-wrong shape, ALSO pushes exactly one
    /// `Severity::Warning` naming the builtin / arg / expected `Point<Length>`,
    /// instead of the prior silent fall-through to `None`.
    #[test]
    fn resolve_point3_length_arg_bare_real_components_return_none() {
        let cell = reify_core::ValueCellId::new("Bracket", "p");
        let expr = reify_ir::CompiledExpr::value_ref(
            cell.clone(),
            reify_core::Type::point3(reify_core::Type::length()),
        );
        let mut values = reify_ir::ValueMap::new();
        values.insert(
            cell,
            reify_ir::Value::Point(vec![
                reify_ir::Value::Real(1.0),
                reify_ir::Value::Real(2.0),
                reify_ir::Value::Real(3.0),
            ]),
        );
        let mut diags: Vec<Diagnostic> = Vec::new();
        assert_eq!(
            super::resolve_point3_length_arg(&expr, &values, "closest_point", "point", &mut diags),
            None,
            "bare Value::Real components must produce None — production cells \
             carry Type::Point<Length> so components must be \
             Value::Scalar {{ dimension: LENGTH, .. }}; a bare Real slipping \
             through would be silently reinterpreted as metres at the kernel \
             boundary, hence the function must return None"
        );
        // FLIP (task ε): the defined-but-wrong shape now emits exactly one
        // Severity::Warning, not a silent None.
        assert_eq!(
            diags.len(),
            1,
            "bare-Real Point must push exactly 1 Warning (FLIP from silent), got: {diags:?}"
        );
        assert_eq!(diags[0].severity, reify_core::Severity::Warning);
        let msg = diags[0].message.to_lowercase();
        assert!(
            msg.contains("closest_point"),
            "warning must name the builtin, got: {:?}",
            diags[0].message
        );
        assert!(
            msg.contains("point<length>"),
            "warning must name expected Point<Length>, got: {:?}",
            diags[0].message
        );
    }

    /// Task ε (evaluate-then-accept): `resolve_point3_length_arg` now EVALUATES
    /// the arg expr (gaining a `diagnostics` sink + builtin/arg labels). A
    /// `Value::Point` of exactly three LENGTH-dimensioned Scalars — whether an
    /// inline `Literal` or a `ValueRef → Point<Length>` cell — resolves to its
    /// `[m, m, m]` SI components with 0 diagnostics; a defined-but-wrong value
    /// (non-Point, or wrong arity) is Rejected with exactly one
    /// `Severity::Warning` naming the builtin, the arg, and the expected
    /// `Point<Length>` type (byte-uniform wording with the density / vec3 /
    /// range paths). A `Value::Undef` (missing cell) degrades quietly.
    ///
    ///   (a) inline `Literal(Point[LENGTH×3])` → `Some([..])`, 0 diags.
    ///   (b) `ValueRef → Point[LENGTH×3]` cell → `Some([..])`, 0 diags.
    ///   (c) non-Point (`Value::Real`) → `None` + 1 Warning.
    ///   (d) wrong arity (`Point` of 2) → `None` + 1 Warning.
    ///   (e) missing-cell `ValueRef` → `Undef` → `None`, 0 diags (quiet).
    ///
    /// Compile-RED until step-10 adds the `(builtin, arg, &mut diags)` signature.
    #[test]
    fn resolve_point3_length_arg_eval_and_diagnostics() {
        // (a) inline Literal(Point[LENGTH×3]) → Some([..]), 0 diags.
        {
            let expr = reify_ir::CompiledExpr::literal(
                point3_length_value(0.01, 0.02, 0.03),
                reify_core::Type::point3(reify_core::Type::length()),
            );
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_point3_length_arg(
                &expr,
                &values,
                "closest_point",
                "point",
                &mut diags,
            );
            assert_eq!(
                result,
                Some([0.01, 0.02, 0.03]),
                "(a) inline Point<Length> literal must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(a) Point literal must produce no diags, got: {diags:?}"
            );
        }

        // (b) ValueRef → Point[LENGTH×3] cell → Some([..]), 0 diags.
        {
            let cell = reify_core::ValueCellId::new("Bracket", "p");
            let expr = reify_ir::CompiledExpr::value_ref(
                cell.clone(),
                reify_core::Type::point3(reify_core::Type::length()),
            );
            let mut values = reify_ir::ValueMap::new();
            values.insert(cell, point3_length_value(0.1, 0.2, 0.3));
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_point3_length_arg(&expr, &values, "is_on", "point", &mut diags);
            assert_eq!(
                result,
                Some([0.1, 0.2, 0.3]),
                "(b) ValueRef Point<Length> must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(b) ValueRef Point must produce no diags, got: {diags:?}"
            );
        }

        // (c) non-Point (Value::Real) → None + 1 Warning naming builtin/arg/Point<Length>.
        {
            let expr = literal_f64(1.0);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_point3_length_arg(&expr, &values, "contains", "point", &mut diags);
            assert_eq!(result, None, "(c) non-Point must return None");
            assert_eq!(
                diags.len(),
                1,
                "(c) non-Point must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("contains"),
                "(c) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("point"),
                "(c) names arg, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("point<length>"),
                "(c) names expected Point<Length>, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("got"),
                "(c) names what it got, got: {:?}",
                diags[0].message
            );
        }

        // (d) wrong arity (Point of 2 LENGTH scalars) → None + 1 Warning.
        {
            let expr = reify_ir::CompiledExpr::literal(
                reify_ir::Value::Point(vec![
                    reify_ir::Value::length(0.01),
                    reify_ir::Value::length(0.02),
                ]),
                reify_core::Type::point3(reify_core::Type::length()),
            );
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_point3_length_arg(&expr, &values, "normal", "point", &mut diags);
            assert_eq!(result, None, "(d) wrong-arity Point must return None");
            assert_eq!(
                diags.len(),
                1,
                "(d) wrong-arity Point must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("point<length>"),
                "(d) names expected Point<Length>, got: {:?}",
                diags[0].message
            );
        }

        // (e) missing-cell ValueRef → Undef → None, 0 diags (quiet).
        {
            let cell = reify_core::ValueCellId::new("Bracket", "missing_point");
            let expr = reify_ir::CompiledExpr::value_ref(
                cell,
                reify_core::Type::point3(reify_core::Type::length()),
            );
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_point3_length_arg(&expr, &values, "curvature", "point", &mut diags);
            assert_eq!(result, None, "(e) missing cell must return None");
            assert!(
                diags.is_empty(),
                "(e) missing cell must be quiet, got: {diags:?}"
            );
        }
    }

    /// Task ε (evaluate-then-accept): `resolve_int_value_ref` (the kinematic
    /// body-id resolver for `interferes_with` / `min_clearance`) now EVALUATES
    /// the arg expr (gaining a `diagnostics` sink + builtin/arg labels) instead
    /// of shape-matching `CompiledExprKind::ValueRef`. A `Value::Int` — whether
    /// an inline `Literal` or a `ValueRef → Int` cell — resolves to its `i64`
    /// with 0 diagnostics; a defined-but-wrong value (non-Int) is Rejected with
    /// exactly one `Severity::Warning` naming the kinematic builtin, the arg,
    /// and the expected `Int` type (byte-uniform wording with the density /
    /// point / vec3 / range paths). A `Value::Undef` (missing cell) degrades
    /// quietly — behaviourally identical to the prior `values.get(id)` fall-through.
    ///
    ///   (a) inline `Literal(Int)` → `Some(n)`, 0 diags.
    ///   (b) `ValueRef → Int` cell → `Some(n)`, 0 diags.
    ///   (c) non-Int (`Value::Real`) → `None` + 1 Warning naming builtin/arg/Int/got.
    ///   (d) non-Int (`Value::Scalar`) → `None` + 1 Warning.
    ///   (e) missing-cell `ValueRef` → `Undef` → `None`, 0 diags (quiet).
    ///
    /// Compile-RED until step-12 adds the `(builtin, arg, &mut diags)` signature
    /// (today `resolve_int_value_ref` is `(expr, values) -> Option<i64>` and
    /// silently returns `None` on a non-Int, with no diagnostic).
    #[test]
    fn resolve_int_value_ref_eval_and_diagnostics() {
        // (a) inline Literal(Int) → Some(n), 0 diags.
        {
            let expr =
                reify_ir::CompiledExpr::literal(reify_ir::Value::Int(7), reify_core::Type::Int);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_int_value_ref(
                &expr,
                &values,
                "interferes_with",
                "body_a",
                &mut diags,
            );
            assert_eq!(result, Some(7), "(a) inline Int literal must be Accepted");
            assert!(
                diags.is_empty(),
                "(a) Int literal must produce no diags, got: {diags:?}"
            );
        }

        // (b) ValueRef → Int cell → Some(n), 0 diags.
        {
            let cell = reify_core::ValueCellId::new("Mech", "id_a");
            let expr = reify_ir::CompiledExpr::value_ref(cell.clone(), reify_core::Type::Int);
            let mut values = reify_ir::ValueMap::new();
            values.insert(cell, reify_ir::Value::Int(2));
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_int_value_ref(&expr, &values, "min_clearance", "body_b", &mut diags);
            assert_eq!(result, Some(2), "(b) ValueRef Int must be Accepted");
            assert!(
                diags.is_empty(),
                "(b) ValueRef Int must produce no diags, got: {diags:?}"
            );
        }

        // (c) non-Int (Value::Real) → None + 1 Warning naming builtin/arg/Int/got.
        {
            let expr = literal_f64(1.0);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_int_value_ref(
                &expr,
                &values,
                "interferes_with",
                "body_a",
                &mut diags,
            );
            assert_eq!(result, None, "(c) non-Int must return None");
            assert_eq!(
                diags.len(),
                1,
                "(c) non-Int must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("interferes_with"),
                "(c) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("body_a"),
                "(c) names arg, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("int"),
                "(c) names expected Int, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("got"),
                "(c) names what it got, got: {:?}",
                diags[0].message
            );
        }

        // (d) non-Int (Value::Scalar) → None + 1 Warning.
        {
            let expr = literal_length(0.05);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_int_value_ref(&expr, &values, "min_clearance", "body_b", &mut diags);
            assert_eq!(result, None, "(d) Scalar must return None");
            assert_eq!(
                diags.len(),
                1,
                "(d) Scalar must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("int"),
                "(d) names expected Int, got: {:?}",
                diags[0].message
            );
        }

        // (e) missing-cell ValueRef → Undef → None, 0 diags (quiet).
        {
            let cell = reify_core::ValueCellId::new("Mech", "missing_id");
            let expr = reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::Int);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_int_value_ref(
                &expr,
                &values,
                "interferes_with",
                "body_a",
                &mut diags,
            );
            assert_eq!(result, None, "(e) missing cell must return None");
            assert!(
                diags.is_empty(),
                "(e) missing cell must be quiet, got: {diags:?}"
            );
        }
    }

    /// Task ε (evaluate-then-accept): `resolve_string_literal_arg` (the selector
    /// name/label resolver for `face`/`edge`/`solid_body` and the ad-hoc
    /// `@face`/`@edge` base/label) now EVALUATES the arg expr (gaining a
    /// `diagnostics` sink + builtin/arg labels) and returns an OWNED `String`
    /// (was `Option<&str>` matching only `Literal(Value::String)`). A
    /// `Value::String` — whether an inline `Literal` or a `ValueRef → String`
    /// cell — resolves to its owned `String` with 0 diagnostics; a
    /// defined-but-wrong value (non-String) is Rejected with exactly one
    /// `Severity::Warning` naming the builtin, the arg, and the expected
    /// `String` type (byte-uniform wording with the density / point / vec3 /
    /// range / int paths). A `Value::Undef` (missing cell) degrades quietly.
    ///
    /// Both call contexts are covered via the builtin/arg labels: the named
    /// leaf selector (`face(body,"top")` → builtin `face`, arg `name`) and the
    /// ad-hoc selector (`@face("top")` → builtin `@face`, arg `label`).
    ///
    ///   (a) inline `Literal(String)` → `Some("top")`, 0 diags.
    ///   (b) `ValueRef → String` cell → `Some("side")`, 0 diags.
    ///   (c) non-String (`Value::Int`) → `None` + 1 Warning naming builtin/arg/String/got.
    ///   (d) missing-cell `ValueRef` → `Undef` → `None`, 0 diags (quiet).
    ///
    /// Compile-RED until step-14 changes the signature to
    /// `(expr, values, builtin, arg, &mut diags) -> Option<String>` (today
    /// `resolve_string_literal_arg(expr) -> Option<&str>` matches only an inline
    /// `Literal(Value::String)` and silently returns `None` otherwise).
    #[test]
    fn resolve_string_literal_arg_eval_and_diagnostics() {
        // (a) inline Literal(String) → Some("top"), 0 diags (named-leaf context).
        {
            let expr = reify_ir::CompiledExpr::literal(
                reify_ir::Value::String("top".to_string()),
                reify_core::Type::String,
            );
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_string_literal_arg(&expr, &values, "face", "name", &mut diags);
            assert_eq!(
                result,
                Some("top".to_string()),
                "(a) inline String literal must be Accepted as an owned String"
            );
            assert!(
                diags.is_empty(),
                "(a) String literal must produce no diags, got: {diags:?}"
            );
        }

        // (b) ValueRef → String cell → Some("side"), 0 diags (ad-hoc label context).
        {
            let cell = reify_core::ValueCellId::new("Part", "label");
            let expr = reify_ir::CompiledExpr::value_ref(cell.clone(), reify_core::Type::String);
            let mut values = reify_ir::ValueMap::new();
            values.insert(cell, reify_ir::Value::String("side".to_string()));
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_string_literal_arg(&expr, &values, "@face", "label", &mut diags);
            assert_eq!(
                result,
                Some("side".to_string()),
                "(b) ValueRef String must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(b) ValueRef String must produce no diags, got: {diags:?}"
            );
        }

        // (c) non-String (Value::Int) → None + 1 Warning naming builtin/arg/String/got.
        {
            let expr =
                reify_ir::CompiledExpr::literal(reify_ir::Value::Int(5), reify_core::Type::Int);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_string_literal_arg(&expr, &values, "edge", "name", &mut diags);
            assert_eq!(result, None, "(c) non-String must return None");
            assert_eq!(
                diags.len(),
                1,
                "(c) non-String must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("edge"),
                "(c) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("name"),
                "(c) names arg, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("string"),
                "(c) names expected String, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("got"),
                "(c) names what it got, got: {:?}",
                diags[0].message
            );
        }

        // (d) missing-cell ValueRef → Undef → None, 0 diags (quiet).
        {
            let cell = reify_core::ValueCellId::new("Part", "missing_label");
            let expr = reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::String);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_string_literal_arg(&expr, &values, "@edge", "label", &mut diags);
            assert_eq!(result, None, "(d) missing cell must return None");
            assert!(
                diags.is_empty(),
                "(d) missing cell must be quiet, got: {diags:?}"
            );
        }
    }

    /// Tests for `resolve_density_arg`: diagnostic behavior for the NEW
    /// Density-only contract (γ, task 4486).
    ///
    /// NEW contract under test:
    ///   (a) ValueRef → Scalar{MASS_DENSITY, 7850.0} → Some(7850.0), 0 diagnostics
    ///       [NEW accept — was Warning+None under the old contract].
    ///   (b) ValueRef → Value::Real(7850.0) → None + exactly 1 Severity::Warning
    ///       whose lowercased message contains "density" AND "7850kg/m^3"
    ///       [FLIP — was accepted silently].
    ///   (c) ValueRef → dimensionless Scalar → None + 1 Warning [FLIP — was accepted].
    ///   (d) ValueRef → Scalar{LENGTH} → None + 1 Warning [keep reject].
    ///   (e) ValueRef → Value::Bool(true) → None + 1 Warning [keep reject].
    ///   (f) Non-ValueRef expr (literal_f64) → None + exactly 1 Warning
    ///       [LOUD — was 0/silent under old "unsupported arg shape → silent" contract].
    ///
    /// Modelled on `resolve_point3_length_arg_bare_real_components_return_none` above
    /// — build a `value_ref` expr + a `ValueMap`, call the helper directly,
    /// assert the return value and diagnostic side-effect, compiler-independently.
    #[test]
    fn resolve_density_arg_diagnostics() {
        fn make_value_ref(cell: reify_core::ValueCellId) -> reify_ir::CompiledExpr {
            reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::dimensionless_scalar())
        }

        // (a) ValueRef → MASS_DENSITY Scalar → Some(7850.0), 0 diagnostics [NEW accept]
        {
            let cell = reify_core::ValueCellId::new("TestDef", "rho");
            let expr = make_value_ref(cell.clone());
            let mut values = reify_ir::ValueMap::new();
            values.insert(
                cell,
                reify_ir::Value::Scalar {
                    si_value: 7850.0,
                    dimension: reify_core::DimensionVector::MASS_DENSITY,
                },
            );
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(
                result,
                Some(7850.0),
                "(a) MASS_DENSITY Scalar must return Some(7850.0)"
            );
            assert!(
                diags.is_empty(),
                "(a) MASS_DENSITY Scalar must produce no diagnostics, got: {:?}",
                diags
            );
        }

        // (b) ValueRef → Value::Real(7850.0) → None + 1 Warning with "density" + "7850kg/m^3" [FLIP]
        {
            let cell = reify_core::ValueCellId::new("TestDef", "rho2");
            let expr = make_value_ref(cell.clone());
            let mut values = reify_ir::ValueMap::new();
            values.insert(cell, reify_ir::Value::Real(7850.0));
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(b) Value::Real must return None");
            assert_eq!(
                diags.len(),
                1,
                "(b) Value::Real must push exactly 1 diagnostic, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(b) diagnostic must be Warning severity"
            );
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("density"),
                "(b) warning must name 'density', got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("7850kg/m^3"),
                "(b) warning must contain '7850kg/m^3' migration hint, got: {:?}",
                diags[0].message
            );
        }

        // (c) ValueRef → dimensionless Scalar → None + 1 Warning [FLIP]
        {
            let cell = reify_core::ValueCellId::new("TestDef", "rho3");
            let expr = make_value_ref(cell.clone());
            let mut values = reify_ir::ValueMap::new();
            values.insert(
                cell,
                reify_ir::Value::Scalar {
                    si_value: 7850.0,
                    dimension: reify_core::DimensionVector::DIMENSIONLESS,
                },
            );
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(
                result, None,
                "(c) dimensionless Scalar must return None (no longer accepted)"
            );
            assert_eq!(
                diags.len(),
                1,
                "(c) dimensionless Scalar must push exactly 1 diagnostic, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(c) diagnostic must be Warning severity"
            );
            // units-length β (task 5743 step-5): Contract A's rejection gains the
            // SAME shared code as the LENGTH chokepoint — one runtime code across
            // dimensions, per PRD Open Question 1 — while keeping Warning severity,
            // because this reader quiet-degrades to None with no paired op-compile
            // Error (see `resolve_scalar_bound_arg_eval_and_diagnostics`'s doc).
            // RED until step-6.
            assert_eq!(
                diags[0].code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected),
                "(c) density rejection must carry the shared code; got: {:?}",
                diags[0]
            );
        }

        // (d) ValueRef → Scalar{LENGTH} → None + 1 Warning [keep reject]
        {
            let cell = reify_core::ValueCellId::new("TestDef", "rho4");
            let expr = make_value_ref(cell.clone());
            let mut values = reify_ir::ValueMap::new();
            values.insert(
                cell,
                reify_ir::Value::Scalar {
                    si_value: 1.0,
                    dimension: reify_core::DimensionVector::LENGTH,
                },
            );
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(d) LENGTH Scalar must return None");
            assert_eq!(
                diags.len(),
                1,
                "(d) LENGTH Scalar must push exactly 1 diagnostic, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(d) diagnostic must be Warning severity"
            );
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("density"),
                "(d) warning must name 'density', got: {:?}",
                diags[0].message
            );
        }

        // (e) ValueRef → Value::Bool(true) → None + 1 Warning [keep reject]
        {
            let cell = reify_core::ValueCellId::new("TestDef", "rho5");
            let expr = make_value_ref(cell.clone());
            let mut values = reify_ir::ValueMap::new();
            values.insert(cell, reify_ir::Value::Bool(true));
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(e) Bool must return None");
            assert_eq!(
                diags.len(),
                1,
                "(e) Bool must push exactly 1 diagnostic, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(e) diagnostic must be Warning severity"
            );
        }

        // (f) Non-ValueRef (literal_f64) → None + 1 Warning [LOUD — was silent]
        {
            let expr = literal_f64(7850.0);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(f) Literal expr must return None");
            assert_eq!(
                diags.len(),
                1,
                "(f) Non-ValueRef literal must push exactly 1 Warning (γ=LOUD), got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(f) diagnostic must be Warning severity"
            );
        }
    }

    /// Task ε (evaluate-then-accept): `resolve_density_arg` now EVALUATES an
    /// inline (non-`ValueRef`) arg expression instead of warning "not yet
    /// supported". The headline `moment_of_inertia(b, 7850kg/m^3)` inline form
    /// must be ACCEPTED; an inline bare `Real` / wrong-dimension `Scalar` must
    /// be REJECTED with exactly one Warning carrying the same wording as the
    /// `ValueRef` path.
    ///
    ///   (a) inline `Literal(Scalar{MASS_DENSITY, 7850})` → `Some(7850.0)`,
    ///       0 diagnostics [RED before ε: the non-`ValueRef` branch warned + None].
    ///   (b) inline `Literal(Real(7850.0))` → `None` + 1 Warning naming
    ///       `density` + `7850kg/m^3`.
    ///   (c) inline `Literal(Scalar{PRESSURE})` → `None` + 1 Warning
    ///       (Pressure-as-density hole stays closed for the inline shape too).
    #[test]
    fn resolve_density_arg_inline_evaluates() {
        // (a) inline MASS_DENSITY literal → Some(7850.0), 0 diagnostics.
        {
            let expr = literal_scalar(7850.0, reify_core::DimensionVector::MASS_DENSITY);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(
                result,
                Some(7850.0),
                "(a) inline MASS_DENSITY literal must evaluate + be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(a) inline MASS_DENSITY literal must produce no diagnostics, got: {:?}",
                diags
            );
        }

        // (b) inline bare Real literal → None + 1 Warning naming density + hint.
        {
            let expr = literal_f64(7850.0);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(b) inline bare Real must return None");
            assert_eq!(
                diags.len(),
                1,
                "(b) inline bare Real must push exactly 1 Warning, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(b) diagnostic must be Warning severity"
            );
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("density"),
                "(b) warning must name 'density', got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("7850kg/m^3"),
                "(b) warning must contain '7850kg/m^3' migration hint, got: {:?}",
                diags[0].message
            );
        }

        // (c) inline Pressure Scalar literal → None + 1 Warning [closed hole].
        {
            let expr = literal_scalar(2.0e11, reify_core::DimensionVector::PRESSURE);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result =
                super::resolve_density_arg(&expr, &values, "moment_of_inertia", &mut diags);
            assert_eq!(result, None, "(c) inline Pressure Scalar must return None");
            assert_eq!(
                diags.len(),
                1,
                "(c) inline Pressure Scalar must push exactly 1 Warning, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(c) diagnostic must be Warning severity"
            );
        }
    }

    /// Task ε (evaluate-then-accept): the scalar-bound wrappers
    /// `resolve_angle_scalar_arg` / `resolve_length_scalar_arg` now EVALUATE the
    /// arg expr and route the result through `accept_arg`, gaining a
    /// `diagnostics` sink + builtin/arg labels. An inline dimensioned literal of
    /// the expected dimension is Accepted (0 diags); a defined-but-wrong value
    /// (wrong dimension, dimensionless, or non-Scalar) is Rejected with exactly
    /// one Warning naming the builtin, the arg, and the expected type.
    ///
    /// EXTENDED by units-length β (task 5743 step-5): the Rejected arms now also
    /// carry `DiagnosticCode::DimensionedArgRejected`, so INV-SF-6 holds
    /// everywhere an `ArgSpec` rejection is emitted — while the severity stays
    /// `Severity::Warning` and the helper still returns `None`.
    ///
    /// The severity asymmetry against `eval_named_arg_length` (promoted to Error
    /// in step-4) is DELIBERATE, not an oversight, and is asserted here so it
    /// cannot be silently "fixed":
    ///
    /// `resolve_spec_arg` returns `Option<f64>` and its callers CONTINUE on
    /// `None` with no paired op-compile Error — quiet degradation, build
    /// proceeds. Promoting it would therefore flip `reify eval` from exit 0 to
    /// exit 1 for `edges_at_height` z/tol, `geo_equiv` tol, `faces_by_normal`
    /// tol (an ANGLE position owned by PRD 3) and the density ladder. None of
    /// those is in this leaf's 26-slot slice or in PRD §6's boundary rows, and
    /// nobody in this PRD owns their migration. Sharing the CODE while splitting
    /// the SEVERITY scopes INV-SF-2's promotion to the positions this leaf owns;
    /// the promotion is filed as a follow-up.
    ///
    /// RED until step-6 attaches the code: today `diags[0].code` is `None`.
    #[test]
    fn resolve_scalar_bound_arg_eval_and_diagnostics() {
        // (a) inline ANGLE literal → Some(rad), 0 diagnostics.
        {
            let expr = literal_scalar(0.25, reify_core::DimensionVector::ANGLE);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_angle_scalar_arg(
                &expr,
                &values,
                "faces_by_normal",
                "tol",
                &mut diags,
            );
            assert_eq!(
                result,
                Some(0.25),
                "(a) inline ANGLE literal must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(a) ANGLE literal must produce no diags, got: {diags:?}"
            );
        }

        // (b) inline LENGTH literal → Some(m), 0 diagnostics.
        {
            let expr = literal_scalar(0.005, reify_core::DimensionVector::LENGTH);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_length_scalar_arg(
                &expr,
                &values,
                "edges_at_height",
                "z",
                &mut diags,
            );
            assert_eq!(
                result,
                Some(0.005),
                "(b) inline LENGTH literal must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(b) LENGTH literal must produce no diags, got: {diags:?}"
            );
        }

        // (c) wrong dimension (ANGLE where LENGTH expected) → None + 1 Warning.
        {
            let expr = literal_scalar(0.25, reify_core::DimensionVector::ANGLE);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_length_scalar_arg(
                &expr,
                &values,
                "edges_at_height",
                "z",
                &mut diags,
            );
            assert_eq!(
                result, None,
                "(c) ANGLE where LENGTH expected must return None"
            );
            assert_eq!(
                diags.len(),
                1,
                "(c) must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(c) severity stays Warning — see this test's doc comment for why \
                 the quiet-degrade readers are NOT promoted with step-4's chokepoint"
            );
            assert_eq!(
                diags[0].code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected),
                "(c) the shared runtime code rides the Warning too (INV-SF-6); got: {:?}",
                diags[0]
            );
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("edges_at_height"),
                "(c) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("z"),
                "(c) names arg, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("length"),
                "(c) names expected Length, got: {:?}",
                diags[0].message
            );
        }

        // (d) non-Scalar (Bool) where ANGLE expected → None + 1 Warning.
        {
            let expr = literal_bool(true);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_angle_scalar_arg(
                &expr,
                &values,
                "faces_by_normal",
                "tol",
                &mut diags,
            );
            assert_eq!(
                result, None,
                "(d) Bool where ANGLE expected must return None"
            );
            assert_eq!(
                diags.len(),
                1,
                "(d) must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(
                diags[0].severity,
                reify_core::Severity::Warning,
                "(d) severity stays Warning — `faces_by_normal` tol is an ANGLE \
                 position owned by PRD 3, outside this leaf's slice"
            );
            assert_eq!(
                diags[0].code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected),
                "(d) ONE shared runtime code across dimensions — PRD 3 (ANGLE) reuses \
                 THIS variant rather than minting a per-dimension sibling; got: {:?}",
                diags[0]
            );
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("faces_by_normal"),
                "(d) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("angle"),
                "(d) names expected Angle, got: {:?}",
                diags[0].message
            );
            assert!(
                diags[0]
                    .message
                    .contains(reify_core::units::ANGLE_MIGRATION_HINT),
                "(d) the rejection must carry the repair instruction — angle_spec()'s \
                 shared hint, referenced as the const so this cannot drift from the \
                 spelling; got: {:?}",
                diags[0].message
            );
        }

        // (e) Undef (missing cell ValueRef) → None, 0 diagnostics (quiet).
        {
            let cell = reify_core::ValueCellId::new("Bracket", "missing");
            let expr = reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::length());
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_length_scalar_arg(
                &expr,
                &values,
                "edges_at_height",
                "z",
                &mut diags,
            );
            assert_eq!(result, None, "(e) missing cell must return None");
            assert!(
                diags.is_empty(),
                "(e) missing cell must be quiet, got: {diags:?}"
            );
        }
    }

    /// Helper: build an inline `CompiledExpr` literal carrying a `Value::Range`
    /// with the given optional `(lower, upper)` SI bounds, each a
    /// `Value::Scalar` of `dim`. `None` bounds model a half-open range. The
    /// `Type` is irrelevant to `eval_expr` (which clones the `Value`), so a
    /// `dimensionless_scalar` placeholder suffices.
    fn literal_range(
        lower: Option<f64>,
        upper: Option<f64>,
        dim: reify_core::DimensionVector,
    ) -> reify_ir::CompiledExpr {
        let mk = |si: f64| -> Box<reify_ir::Value> {
            Box::new(reify_ir::Value::Scalar {
                si_value: si,
                dimension: dim,
            })
        };
        reify_ir::CompiledExpr::literal(
            reify_ir::Value::Range {
                lower: lower.map(mk),
                upper: upper.map(mk),
                lower_inclusive: true,
                upper_inclusive: true,
            },
            reify_core::Type::dimensionless_scalar(),
        )
    }

    /// Task ε (evaluate-then-accept): `resolve_range_dim_arg` now EVALUATES the
    /// arg expr (gaining a `diagnostics` sink + builtin/arg labels). An inline
    /// `Range<dim>` with both bounds present and dimensioned `expected_dim`
    /// resolves to `Some((lo, hi))` with 0 diagnostics; a defined-but-wrong
    /// value — non-Range, half-open (one bound `None`), or bounds of the wrong
    /// dimension — is Rejected with exactly one `Severity::Warning` naming the
    /// builtin, the arg, and the expected `Range<dim>` type (byte-uniform
    /// wording with the density / vec3 paths). A `Value::Undef` (missing cell)
    /// degrades quietly.
    ///
    ///   (a) inline `Literal(Range{Some(LENGTH 0), Some(LENGTH 0.05)})`
    ///       → `Some((0.0, 0.05))`, 0 diags.
    ///   (b) inline `Literal(Real)` (non-Range) → `None` + 1 Warning.
    ///   (c) inline half-open `Range{Some, None}` → `None` + 1 Warning.
    ///   (d) inline wrong-dimension `Range{ANGLE, ANGLE}` where LENGTH expected
    ///       → `None` + 1 Warning.
    ///   (e) missing-cell `ValueRef` → `Value::Undef` → `None`, 0 diags (quiet).
    ///   (f) inline `Range<AREA>` (faces_by_area path) → `Some(..)`, 0 diags.
    ///
    /// Compile-RED until step-8 adds the
    /// `(expected_dim, builtin, arg, &mut diags)` signature.
    #[test]
    fn resolve_range_dim_arg_eval_and_diagnostics() {
        use reify_core::DimensionVector;

        // (a) inline Range<LENGTH> with both bounds → Some((0.0, 0.05)), 0 diags.
        {
            let expr = literal_range(Some(0.0), Some(0.05), DimensionVector::LENGTH);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::LENGTH,
                "edges_by_length",
                "length_range",
                &mut diags,
            );
            assert_eq!(
                result,
                Some((0.0, 0.05)),
                "(a) inline closed Range<Length> must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(a) closed Range must produce no diags, got: {diags:?}"
            );
        }

        // (b) non-Range (Value::Real) → None + 1 Warning naming builtin/arg/Range.
        {
            let expr = literal_f64(1.0);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::LENGTH,
                "edges_by_length",
                "length_range",
                &mut diags,
            );
            assert_eq!(result, None, "(b) non-Range must return None");
            assert_eq!(
                diags.len(),
                1,
                "(b) non-Range must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("edges_by_length"),
                "(b) names builtin, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("length_range"),
                "(b) names arg, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("range"),
                "(b) names expected Range, got: {:?}",
                diags[0].message
            );
            assert!(
                msg.contains("got"),
                "(b) names what it got, got: {:?}",
                diags[0].message
            );
        }

        // (c) half-open Range (upper: None) → None + 1 Warning.
        {
            let expr = literal_range(Some(0.0), None, DimensionVector::LENGTH);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::LENGTH,
                "edges_by_length",
                "length_range",
                &mut diags,
            );
            assert_eq!(result, None, "(c) half-open Range must return None");
            assert_eq!(
                diags.len(),
                1,
                "(c) half-open Range must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("range"),
                "(c) names expected Range, got: {:?}",
                diags[0].message
            );
        }

        // (d) wrong-dimension bounds (ANGLE where LENGTH expected) → None + 1 Warning.
        {
            let expr = literal_range(Some(0.0), Some(0.25), DimensionVector::ANGLE);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::LENGTH,
                "edges_by_length",
                "length_range",
                &mut diags,
            );
            assert_eq!(result, None, "(d) wrong-dimension bounds must return None");
            assert_eq!(
                diags.len(),
                1,
                "(d) wrong-dimension bounds must push exactly 1 Warning, got: {diags:?}"
            );
            assert_eq!(diags[0].severity, reify_core::Severity::Warning);
            let msg = diags[0].message.to_lowercase();
            assert!(
                msg.contains("range"),
                "(d) names expected Range, got: {:?}",
                diags[0].message
            );
        }

        // (e) missing-cell ValueRef → Undef → None, 0 diags (quiet).
        {
            let cell = reify_core::ValueCellId::new("Bracket", "missing_range");
            let expr =
                reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::dimensionless_scalar());
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::LENGTH,
                "edges_by_length",
                "length_range",
                &mut diags,
            );
            assert_eq!(result, None, "(e) missing cell must return None");
            assert!(
                diags.is_empty(),
                "(e) missing cell must be quiet, got: {diags:?}"
            );
        }

        // (f) inline Range<AREA> (faces_by_area path) → Some((0.0, 1.0)), 0 diags.
        {
            let expr = literal_range(Some(0.0), Some(1.0), DimensionVector::AREA);
            let values = reify_ir::ValueMap::new();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let result = super::resolve_range_dim_arg(
                &expr,
                &values,
                DimensionVector::AREA,
                "faces_by_area",
                "area_range",
                &mut diags,
            );
            assert_eq!(
                result,
                Some((0.0, 1.0)),
                "(f) inline closed Range<Area> must be Accepted"
            );
            assert!(
                diags.is_empty(),
                "(f) closed Range<Area> must produce no diags, got: {diags:?}"
            );
        }
    }

    // ── resolve_geometry_handle_arg cross-sub resolution (task 4358 ε) ────────
    //
    // Pins that `resolve_geometry_handle_arg` resolves the cross-sub
    // `proc.build_volume` geometry-handle arg. Per the CORRECTED esc-4358-124
    // premise, that arg lowers (via try_resolve_cross_sub_geometry_value_ref,
    // reify-compiler/src/expr.rs) to one of two shapes, BOTH carrying a scoped
    // `<parent>.<sub>` entity stamp:
    //   * `CrossSubGeometryRef(ValueCellId)` — a genuine child realization.
    //   * a forward-declared scoped `ValueRef(ValueCellId)`.
    // Either way the live handle is keyed in `named_steps` under the composed
    // `<sub>.<member>` key that `seed_cross_sub_named_steps` stamps
    // ("proc.build_volume", engine_build.rs) — NOT the bare member. The arm must
    // reconstruct that composed key for any dotted-entity id while still
    // resolving a plain same-template `ValueRef` via its bare member and
    // returning None for a missing key.
    //
    // RED until step-4: resolve_geometry_handle_arg matches ONLY ValueRef and
    // looks up named_steps by the BARE member ("build_volume"), so the dotted
    // cross-sub entity misses the "proc.build_volume" key → None (shape b), and
    // the CrossSubGeometryRef shape isn't matched at all → None (shape a).
    #[test]
    fn resolve_geometry_handle_arg_resolves_cross_sub_composed_key() {
        let cross_handle = reify_ir::GeometryHandleId(91);
        let bare_handle = reify_ir::GeometryHandleId(7);

        let mut named_steps: HashMap<String, reify_ir::KernelHandle> = HashMap::new();
        // Cross-sub handle keyed by the composed "<sub>.<member>" key, exactly as
        // seed_cross_sub_named_steps stamps it (engine_build.rs).
        named_steps.insert("proc.build_volume".to_string(), kh(cross_handle));
        // Same-template let-bound geometry keyed by its bare member.
        named_steps.insert("part".to_string(), kh(bare_handle));

        // The scoped ValueCellId both cross-sub shapes carry: entity
        // "<parent>.<sub>" ("Parent.proc"), member "build_volume".
        let scoped_id = reify_core::ValueCellId::new("Parent.proc", "build_volume");

        // (a) CrossSubGeometryRef shape (genuine child realization).
        let cross_ref = reify_ir::CompiledExpr::cross_sub_geometry_ref(
            scoped_id.clone(),
            reify_core::Type::Geometry,
        );
        assert_eq!(
            resolve_geometry_handle_arg(&cross_ref, &named_steps),
            Some(cross_handle),
            "CrossSubGeometryRef(Parent.proc.build_volume) must resolve via the \
             composed \"proc.build_volume\" named_steps key"
        );

        // (b) forward-declared scoped ValueRef shape (same scoped id).
        let fwd_ref = reify_ir::CompiledExpr::value_ref(scoped_id, reify_core::Type::Geometry);
        assert_eq!(
            resolve_geometry_handle_arg(&fwd_ref, &named_steps),
            Some(cross_handle),
            "forward-declared scoped ValueRef(Parent.proc.build_volume) must also \
             resolve via the composed \"proc.build_volume\" key"
        );

        // (c) regression: a plain same-template ValueRef (dot-free entity)
        // still resolves via its bare member.
        let plain_ref = reify_ir::CompiledExpr::value_ref(
            reify_core::ValueCellId::new("S", "part"),
            reify_core::Type::Geometry,
        );
        assert_eq!(
            resolve_geometry_handle_arg(&plain_ref, &named_steps),
            Some(bare_handle),
            "plain ValueRef(S.part) must still resolve via its bare member \"part\""
        );

        // (d) regression: a missing key returns None.
        let missing_ref = reify_ir::CompiledExpr::value_ref(
            reify_core::ValueCellId::new("S", "absent"),
            reify_core::Type::Geometry,
        );
        assert_eq!(
            resolve_geometry_handle_arg(&missing_ref, &named_steps),
            None,
            "a ValueRef whose member is absent from named_steps must return None"
        );
    }

    /// Task 3523 (amendment — reviewer: untested_failure_modes). The four
    /// kind/axis/sense arg resolvers each reject an unrecognised string — and a
    /// non-String value — by pushing exactly ONE Warning and returning None
    /// (leaving the cell at Value::Undef). The minting tests above exercise only
    /// the happy path + arity guard; this pins every rejection branch so a
    /// regression that drops the diagnostic, emits more than one, or stops
    /// returning None is caught.
    #[test]
    fn v2_kind_axis_sense_arg_resolvers_reject_bad_values() {
        use reify_core::Severity;

        fn str_lit(s: &str) -> reify_ir::CompiledExpr {
            reify_ir::CompiledExpr::literal(
                reify_ir::Value::String(s.to_string()),
                reify_core::Type::String,
            )
        }
        // A defined-but-wrong (non-String) value — an Int — routes through
        // resolve_string_literal_arg's ArgRejection branch (got "Int").
        fn int_lit() -> reify_ir::CompiledExpr {
            reify_ir::CompiledExpr::literal(reify_ir::Value::Int(5), reify_core::Type::Int)
        }

        // (case label, arg expr, resolver → true iff it returned None, substring
        //  the single Warning message must contain). The explicit Vec type coerces
        //  the four distinct closures to one Box<dyn Fn> so a single table drives all.
        #[allow(clippy::type_complexity)]
        let cases: Vec<(
            &str,
            reify_ir::CompiledExpr,
            Box<dyn Fn(&reify_ir::CompiledExpr, &mut Vec<Diagnostic>) -> bool>,
            &str,
        )> = vec![
            (
                "unknown surface kind",
                str_lit("Octahedron"),
                Box::new(|e, d| {
                    super::resolve_face_surface_kind_arg(
                        e,
                        &reify_ir::ValueMap::new(),
                        "faces_by_surface_kind",
                        d,
                    )
                    .is_none()
                }),
                "Octahedron",
            ),
            (
                "unknown curve kind",
                str_lit("Helix"),
                Box::new(|e, d| {
                    super::resolve_edge_curve_kind_arg(
                        e,
                        &reify_ir::ValueMap::new(),
                        "edges_by_curve_kind",
                        d,
                    )
                    .is_none()
                }),
                "Helix",
            ),
            (
                "unknown axis",
                str_lit("W"),
                Box::new(|e, d| {
                    super::resolve_axis_index_arg(
                        e,
                        &reify_ir::ValueMap::new(),
                        "extremal_by_bbox",
                        d,
                    )
                    .is_none()
                }),
                "axis",
            ),
            (
                "wrong-case sense \"max\"",
                str_lit("max"),
                Box::new(|e, d| {
                    super::resolve_extremal_sense_arg(
                        e,
                        &reify_ir::ValueMap::new(),
                        "extremal_by_bbox",
                        d,
                    )
                    .is_none()
                }),
                "sense",
            ),
            (
                "non-String axis value",
                int_lit(),
                Box::new(|e, d| {
                    super::resolve_axis_index_arg(
                        e,
                        &reify_ir::ValueMap::new(),
                        "extremal_by_bbox",
                        d,
                    )
                    .is_none()
                }),
                "axis",
            ),
        ];

        for (label, expr, resolve, want_substr) in cases {
            let mut diags = Vec::new();
            let returned_none = resolve(&expr, &mut diags);
            assert!(returned_none, "{label}: resolver must return None for a bad value");
            assert_eq!(
                diags.len(),
                1,
                "{label}: expected exactly one Warning diagnostic, got: {:?}",
                diags
            );
            assert_eq!(
                diags[0].severity,
                Severity::Warning,
                "{label}: rejection must be a Warning, got {:?}",
                diags[0].severity
            );
            assert!(
                diags[0].message.contains(want_substr),
                "{label}: Warning message must mention {:?}; got: {}",
                want_substr,
                diags[0].message
            );
        }
    }
