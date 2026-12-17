use std::collections::HashMap;

use reify_ir::ValueMap;

use super::*;
use crate::geometry_ops::test_support::{
    angle_rejections, axis_of, bare_real_vector3, expected_length_rejection, length_point3,
    literal_angle, literal_f64, literal_length, plane_of, unit_dir,
};

    /// Build a one-element named-arg list for the ANGLE ladder tests.
    fn angle_args(
        name: &str,
        expr: reify_ir::CompiledExpr,
    ) -> Vec<(String, reify_ir::CompiledExpr)> {
        vec![(name.to_string(), expr)]
    }

    /// Drive `required_angle_arg` against a synthetic arg list, returning both
    /// its result and the diagnostics it pushed.
    fn run_required_angle_arg(
        name: &str,
        args: &[(String, reify_ir::CompiledExpr)],
    ) -> (Result<f64, String>, Vec<Diagnostic>) {
        let values = ValueMap::new();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::required_angle_arg(
            name,
            "rotate",
            args,
            &OpEnv::new(&values, &[], &HashMap::new()),
            &mut diagnostics,
        );
        (result, diagnostics)
    }

    /// γ (a) ACCEPTED — an ANGLE-dimensioned `Scalar` passes through the whole
    /// ladder carrying its SI radians, quietly.
    ///
    /// `required_angle_value` re-wraps that accepted scalar as an ANGLE
    /// `Value::Scalar` with the SAME `si_value`, so gating a slot leaves the
    /// STORED representation — and therefore the kernel read — unchanged. That
    /// is the property that makes γ/δ/ε one-line swaps at their call sites
    /// rather than an IR migration.
    ///
    /// RED: `required_angle_arg` / `required_angle_value` do not exist yet.
    #[test]
    fn required_angle_ladder_accepts_a_dimensioned_angle_quietly() {
        let args = angle_args("angle", literal_angle(std::f64::consts::FRAC_PI_2));
        let (result, diagnostics) = run_required_angle_arg("angle", &args);
        assert_eq!(
            result,
            Ok(std::f64::consts::FRAC_PI_2),
            "an ANGLE Scalar must be Accepted carrying its SI radians"
        );
        assert!(
            diagnostics.is_empty(),
            "the accepted path must push no diagnostics, got: {diagnostics:?}"
        );

        let values = ValueMap::new();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let wrapped = super::required_angle_value(
            "angle",
            "rotate",
            &args,
            &OpEnv::new(&values, &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert_eq!(
            wrapped,
            Ok(reify_ir::Value::Scalar {
                si_value: std::f64::consts::FRAC_PI_2,
                dimension: reify_core::DimensionVector::ANGLE,
            }),
            "the R7 wrapper must re-wrap the ACCEPTED SI radians as an ANGLE \
             Scalar, leaving the stored representation unchanged"
        );
        assert!(
            diagnostics.is_empty(),
            "the accepted path must push no diagnostics, got: {diagnostics:?}"
        );
    }

    /// γ (b) REJECTED — a bare `Real`, a bare `Int` and a wrong-dimension
    /// `Scalar` each fail, each pushing EXACTLY ONE `Severity::Error`
    /// diagnostic carrying `DimensionedArgRejected` and `angle_spec()`'s
    /// wording, hint included.
    ///
    /// The Error severity is DELIBERATELY unlike β's Warning-emitting
    /// `resolve_angle_scalar_arg`, and the difference is in kind: β added a
    /// hint to a PRE-EXISTING quiet-degrade reader whose callers continue on
    /// `None`, whereas this is a NEW gate whose callers drop the op. C1
    /// inv. 3 requires Error/exit 1 here, matching `accept_length_value`.
    ///
    /// RED: the ladder does not exist yet.
    #[test]
    fn required_angle_arg_rejects_bare_and_wrong_dimension_as_error() {
        for (label, expr) in [
            ("bare Real", literal_f64(45.0)),
            (
                "bare Int",
                reify_ir::CompiledExpr::literal(
                    reify_ir::Value::Int(45),
                    reify_core::Type::dimensionless_scalar(),
                ),
            ),
            (
                "wrong-dimension Scalar (LENGTH)",
                literal_length(0.045),
            ),
        ] {
            let args = angle_args("angle", expr);
            let (result, diagnostics) = run_required_angle_arg("angle", &args);
            assert!(
                result.is_err(),
                "{label}: must be rejected, got: {result:?}"
            );

            let rejections = angle_rejections(&diagnostics);
            assert_eq!(
                rejections.len(),
                1,
                "{label}: exactly ONE rejection diagnostic (no cascade); got: {diagnostics:?}"
            );
            let rej = rejections[0];
            assert_eq!(
                rej.severity,
                reify_core::Severity::Error,
                "{label}: C1 inv. 3 requires the eval-layer angle rejection ITSELF to \
                 be Error, so `reify eval` exits nonzero through the pure severity \
                 gate — as `accept_length_value` already does; got: {rej:?}"
            );
            assert_eq!(
                rej.code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected),
                "{label}: the shared runtime code rides every ArgSpec rejection \
                 (INV-SF-6); got: {rej:?}"
            );
            for needle in [
                "rotate",
                "angle",
                "argument expects Angle, got ",
                reify_core::units::ANGLE_MIGRATION_HINT,
            ] {
                assert!(
                    rej.message.contains(needle),
                    "{label}: message must contain {needle:?}; got: {:?}",
                    rej.message
                );
            }
        }
    }

    /// The VALUE-LEVEL core carries the whole contract on its own, so a caller
    /// that already holds an evaluated `Value` — δ's draft field, ε's pattern
    /// field — inherits identical wording without going through the named-arg
    /// lookup. Same reason `accept_length_value` was lifted out of
    /// `eval_named_arg_length`: one `accept_arg` call, so the two routes cannot
    /// drift.
    ///
    /// RED: the ladder does not exist yet.
    #[test]
    fn accept_angle_value_classifies_all_three_states() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        assert_eq!(
            super::accept_angle_value(
                "angle",
                "draft",
                &reify_ir::Value::Scalar {
                    si_value: 0.25,
                    dimension: reify_core::DimensionVector::ANGLE,
                },
                &mut diagnostics,
            ),
            Ok(0.25),
            "an ANGLE Scalar is Accepted at the value layer too"
        );
        assert!(diagnostics.is_empty(), "quiet, got: {diagnostics:?}");

        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        assert!(
            super::accept_angle_value(
                "angle",
                "draft",
                &reify_ir::Value::Real(5.0),
                &mut diagnostics,
            )
            .is_err(),
            "a bare Real is Rejected at the value layer"
        );
        let rejections = angle_rejections(&diagnostics);
        assert_eq!(rejections.len(), 1, "exactly one; got: {diagnostics:?}");
        assert_eq!(
            rejections[0].severity,
            reify_core::Severity::Error,
            "the value-level route carries the SAME severity as the named-arg \
             one — one core, one contract; got: {:?}",
            rejections[0]
        );
        assert!(
            rejections[0].message.starts_with("draft: angle argument"),
            "the caller's own labels are rendered, not the ladder's; got: {:?}",
            rejections[0].message
        );

        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        assert_eq!(
            super::accept_angle_value(
                "angle",
                "draft",
                &reify_ir::Value::Undef,
                &mut diagnostics,
            ),
            Err("argument 'angle' for draft is unresolved (Undef)".to_string()),
            "Undef takes the distinct unresolved wording at the value layer too"
        );
        assert!(
            diagnostics.is_empty(),
            "Undef is quiet at the VALUE layer — the caller's Err is the signal; \
             got: {diagnostics:?}"
        );
    }

    /// γ (c) UNDEF — an unresolved cell is NOT a dimension rejection and NOT a
    /// silent continue. It gets its own wording, because claiming "missing or
    /// non-Angle" for a cell that is merely not yet resolved is actively
    /// misleading during solver iteration, where Undef cells are expected
    /// transient state. PRD-1 D10 adopted verbatim (C1 inv. 2, INV-SF-1).
    ///
    /// RED: the ladder does not exist yet.
    #[test]
    fn required_angle_arg_undef_is_unresolved_not_a_dimension_rejection() {
        let cell = reify_core::ValueCellId::new("Bracket", "missing");
        let args = angle_args(
            "angle",
            reify_ir::CompiledExpr::value_ref(cell, reify_core::Type::angle()),
        );
        let (result, diagnostics) = run_required_angle_arg("angle", &args);
        assert_eq!(
            result,
            Err("argument 'angle' for rotate is unresolved (Undef)".to_string()),
            "an Undef angle must take the DISTINCT unresolved wording"
        );
        assert!(
            angle_rejections(&diagnostics).is_empty(),
            "an Undef angle must push no dimension rejection, got: {diagnostics:?}"
        );
    }

    /// γ (d) NON-FINITE — a NaN or ±inf ANGLE `Scalar` has the right dimension
    /// and is still unusable. Mirrors `accept_length_value`'s non-finite arm,
    /// wording included.
    ///
    /// RED: the ladder does not exist yet.
    #[test]
    fn required_angle_arg_rejects_non_finite_angles() {
        for (label, radians) in [
            ("NaN", f64::NAN),
            ("+inf", f64::INFINITY),
            ("-inf", f64::NEG_INFINITY),
        ] {
            let args = angle_args("angle", literal_angle(radians));
            let (result, diagnostics) = run_required_angle_arg("angle", &args);
            assert!(
                result.is_err(),
                "{label}: a non-finite Angle must be rejected, got: {result:?}"
            );
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("evaluated to a non-finite Angle")),
                "{label}: must take the non-finite arm, mirroring \
                 `accept_length_value`'s; got: {diagnostics:?}"
            );
            assert!(
                angle_rejections(&diagnostics).is_empty(),
                "{label}: a non-finite Angle is not a DIMENSION rejection; got: {diagnostics:?}"
            );
        }
    }

    /// γ (e) MISSING — an absent arg inherits `eval_named_arg`'s own missing-arg
    /// Warning and adds no second diagnostic. That is the anti-cascade contract
    /// the ladder gets for free by routing its lookup through `eval_named_arg`
    /// rather than re-deriving an absent-arg policy.
    ///
    /// RED: the ladder does not exist yet.
    #[test]
    fn required_angle_arg_missing_inherits_the_anti_cascade_warning() {
        let args = angle_args("not_the_angle", literal_angle(1.0));
        let (result, diagnostics) = run_required_angle_arg("angle", &args);
        assert!(
            result.is_err(),
            "an absent angle arg must be rejected, got: {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "exactly ONE diagnostic for a missing arg — `eval_named_arg`'s own \
             Warning, with no dimension rejection stacked on top; got: {diagnostics:?}"
        );
        assert!(
            diagnostics[0]
                .message
                .contains("missing required geometry argument 'angle'"),
            "the missing-arg Warning is `eval_named_arg`'s, inherited unchanged; got: {:?}",
            diagnostics[0].message
        );
        assert!(
            angle_rejections(&diagnostics).is_empty(),
            "a missing arg must not also produce a dimension rejection; got: {diagnostics:?}"
        );
    }

    // ── decoded value-form LENGTH gate (units-length δ, task 5745) ────────────
    //
    // `accept_length_point3` is the THIRD route into β's Contract C chokepoint,
    // beside the NAMED-ARG route (`eval_named_arg_length`) and the VARIADIC one
    // (`accept_variadic_length_args`). It gates a POSITION that arrives as an
    // already-decoded `Value::Point`/`Value::Vector` rather than as an argument
    // list: the `decode_plane` / `decode_axis` ORIGINS and the NurbsSurface
    // control-point grid.
    //
    // Because it bottoms out in the same `accept_length_value` call as the other
    // two, its rejection wording is byte-identical BY CONSTRUCTION — that is what
    // these rows assert, not a hand-rolled copy of the text. The `shape_err`
    // rows are the counterweight: a wrong SHAPE is not a units rejection, so it
    // keeps its pre-δ caller-supplied wording and pushes no diagnostic at all.
    //
    // See `docs/prds/v0_6/units-length-gate-completion.md` (D3 adversary
    // finding, 2026-07-28 BINDING) for why the ORIGIN is gated while the plane
    // NORMAL / axis DIRECTION beside it deliberately are not.

    /// The `shape_err` a caller hands the gate for a malformed (non-3-component,
    /// non-`Point`/`Vector`) value. A distinctive sentinel so the assertions
    /// below can prove it comes back VERBATIM rather than being reworded by the
    /// gate.
    const SHAPE_SENTINEL: &str = "<<caller-owned shape message, must survive verbatim>>";

    /// (a) The fully clean path: three LENGTH components decode to their EXACT
    /// SI f64s and push NO diagnostic.
    ///
    /// `assert_eq!` on the raw f64 rather than a tolerance is SOUND here and is
    /// the point of the row: `accept_arg` returns `*si_value` by copy and the
    /// gate performs no arithmetic whatsoever, so a dimensioned input must
    /// decode BIT-IDENTICALLY to what `point3_components` returned pre-δ. That
    /// is what makes the characterization goldens byte-stable across this
    /// migration — an assertion, not an assumption.
    #[test]
    fn accept_length_point3_accepts_a_length_triple_exactly_and_quietly() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let got = accept_length_point3(
            &length_point3(0.01, 0.02, 0.03),
            ["ox", "oy", "oz"],
            "mirror",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );
        assert_eq!(
            got,
            Ok([0.01, 0.02, 0.03]),
            "a LENGTH Point3 must decode to its exact SI metres — the gate does \
             no arithmetic, so this is bit-identical to the pre-δ \
             `point3_components` read"
        );
        assert!(
            diagnostics.is_empty(),
            "the clean path must push NO diagnostic at all; got: {:?}",
            diagnostics
        );
    }

    /// (b) + (c) ALL FAILURES AT ONCE, FIRST error wins.
    ///
    /// A bare triple is written as one gesture (`point3(10, 0, 0)`), so it is
    /// usually bare in EVERY member. Short-circuiting on the first component
    /// would hand the author one coordinate name per rebuild — three edit-build
    /// cycles to fix one line. Every member is therefore evaluated (each pushing
    /// its own `Severity::Error` + `DimensionedArgRejected`) and only THEN is the
    /// first error returned, matching `required_length_args` /
    /// `accept_variadic_length_args`.
    #[test]
    fn accept_length_point3_rejects_every_bare_component_and_returns_the_first() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let got = accept_length_point3(
            &bare_real_vector3(0.01, 0.02, 0.03),
            ["ox", "oy", "oz"],
            "mirror",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );

        assert_eq!(
            got,
            Err("missing or non-Length argument 'ox' for mirror".to_string()),
            "FIRST error wins, and its wording is lifted verbatim from \
             `required_length_arg` so the decoded-value route reads like the \
             named-arg one"
        );

        assert_eq!(
            diagnostics.len(),
            3,
            "ALL THREE bare components must be diagnosed in ONE build, not just \
             the first; got: {:?}",
            diagnostics
        );
        for (d, name) in diagnostics.iter().zip(["ox", "oy", "oz"]) {
            assert_eq!(
                d.severity,
                reify_core::Severity::Error,
                "task 5743 promoted the shared `accept_length_value` rejection to \
                 Error; the decoded-value route inherits it for free"
            );
            assert_eq!(
                d.code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected),
                "every `ArgSpec`-backed rejection carries the shared code \
                 (INV-SF-6); got: {:?}",
                d
            );
            assert_eq!(
                d.message,
                expected_length_rejection("mirror", name, "Real"),
                "the wording is minted by `ArgRejection::message`, NOT by a \
                 hand-rolled copy in the gate"
            );
        }
    }

    /// (d) STRICT `DimensionVector` equality (ratified decision 2): a component
    /// that IS a dimensioned `Scalar` but carries the WRONG dimension is
    /// rejected exactly like a bare `Real`, and the `got` label names the
    /// dimension so the author can see what they actually passed.
    #[test]
    fn accept_length_point3_rejects_a_wrong_dimension_component() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let value = reify_ir::Value::Point(vec![
            reify_ir::Value::length(0.01),
            reify_ir::Value::Scalar {
                si_value: 2.0,
                dimension: reify_core::DimensionVector::PRESSURE,
            },
            reify_ir::Value::length(0.03),
        ]);
        let got = accept_length_point3(
            &value,
            ["ox", "oy", "oz"],
            "circular_pattern",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );

        assert_eq!(
            got,
            Err("missing or non-Length argument 'oy' for circular_pattern".to_string()),
            "the wrong-dimension component is the only failure, so it is the \
             first error"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "only the wrong-dimension component may be diagnosed — its two LENGTH \
             neighbours are clean; got: {:?}",
            diagnostics
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Error);
        assert_eq!(
            diagnostics[0].code,
            Some(reify_core::DiagnosticCode::DimensionedArgRejected)
        );
        assert_eq!(
            diagnostics[0].message,
            expected_length_rejection("circular_pattern", "oy", "Pressure Scalar"),
            "a PRESSURE Scalar is NOT a Length — strict `DimensionVector` \
             equality, with the dimension named in the message"
        );
    }

    /// (e) An `Undef` component is UNRESOLVED, not WRONG (PRD decision D10 /
    /// INV-SF-1): during solver iteration an Undef cell is expected transient
    /// state, and calling it "missing or non-Length" actively misleads. It gets
    /// its own message and pushes NO diagnostic (quiet degradation).
    #[test]
    fn accept_length_point3_reports_an_undef_component_as_unresolved() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let value = reify_ir::Value::Point(vec![
            reify_ir::Value::length(0.01),
            reify_ir::Value::Undef,
            reify_ir::Value::length(0.03),
        ]);
        let got = accept_length_point3(
            &value,
            ["ox", "oy", "oz"],
            "mirror",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );
        assert_eq!(
            got,
            Err("argument 'oy' for mirror is unresolved (Undef)".to_string()),
            "an Undef component gets the DISTINCT unresolved wording, lifted \
             verbatim from `required_length_arg`"
        );
        assert!(
            diagnostics.is_empty(),
            "an unresolved component degrades QUIETLY — no diagnostic; got: {:?}",
            diagnostics
        );
    }

    /// (e, second half) `Unresolved` at an EARLIER index beats `Invalid` at a
    /// later one — the same precedence `required_length_args` encodes, and the
    /// reason the gate records only the first error rather than the first
    /// *hard* one.
    #[test]
    fn accept_length_point3_unresolved_beats_a_later_invalid() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let value = reify_ir::Value::Point(vec![
            reify_ir::Value::Undef,
            reify_ir::Value::Real(0.02),
            reify_ir::Value::length(0.03),
        ]);
        let got = accept_length_point3(
            &value,
            ["ox", "oy", "oz"],
            "mirror",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );
        assert_eq!(
            got,
            Err("argument 'ox' for mirror is unresolved (Undef)".to_string()),
            "the FIRST error wins by position, so an earlier Unresolved must not \
             be masked by a later Invalid"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "the later bare `Real` is still diagnosed (every member is read) \
             while the Undef stays quiet; got: {:?}",
            diagnostics
        );
        assert_eq!(
            diagnostics[0].message,
            expected_length_rejection("mirror", "oy", "Real")
        );
    }

    /// (f) A wrong SHAPE is NOT a units rejection: the caller-supplied
    /// `shape_err()` comes back VERBATIM and no diagnostic is pushed. That is
    /// what keeps every pre-δ wrong-variant / wrong-arity message byte-identical
    /// across this migration — the gate replaces `point3_components`' ACCEPTANCE
    /// policy, not its shape check.
    #[test]
    fn accept_length_point3_returns_the_caller_shape_error_verbatim() {
        // Not a Point/Vector at all; a 2-component Point; a 4-component Vector.
        let cases: [reify_ir::Value; 3] = [
            reify_ir::Value::Real(1.0),
            reify_ir::Value::Point(vec![
                reify_ir::Value::length(0.01),
                reify_ir::Value::length(0.02),
            ]),
            reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.01),
                reify_ir::Value::length(0.02),
                reify_ir::Value::length(0.03),
                reify_ir::Value::length(0.04),
            ]),
        ];
        for value in cases {
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            let got = accept_length_point3(
                &value,
                ["ox", "oy", "oz"],
                "mirror",
                |_| SHAPE_SENTINEL.to_string(),
                &mut diagnostics,
            );
            assert_eq!(
                got,
                Err(SHAPE_SENTINEL.to_string()),
                "the caller's shape message must survive VERBATIM for {:?}",
                value
            );
            assert!(
                diagnostics.is_empty(),
                "a shape failure is not an `ArgSpec` rejection, so it pushes no \
                 units diagnostic for {:?}; got: {:?}",
                value,
                diagnostics
            );
        }
    }

    /// (g) The `GridCoordName` lazy renderer, used verbatim in BOTH the
    /// diagnostic and the `Err`.
    ///
    /// `control_points[0][1].y` names the exact grid cell AND axis, which is
    /// what makes a NurbsSurface pole rejection actionable — "control_points is
    /// not a Point3<Length>" over a 20×20 grid is not. It is a `Copy` `Display`
    /// newtype rather than an eagerly-built `String` for `CoordName`'s reason:
    /// the grid is arity-open and re-read on every solver iteration, while only
    /// the rejection branches ever render a name.
    #[test]
    fn accept_length_point3_renders_grid_coordinate_names() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let got = accept_length_point3(
            &bare_real_vector3(0.0, 0.01, 0.0),
            [
                GridCoordName::x(0, 1),
                GridCoordName::y(0, 1),
                GridCoordName::z(0, 1),
            ],
            "nurbs_surface",
            |_| SHAPE_SENTINEL.to_string(),
            &mut diagnostics,
        );

        assert_eq!(
            format!("{}", GridCoordName::y(0, 1)),
            "control_points[0][1].y",
            "row, column and axis are all named, in `control_points[r][c].a` form"
        );
        assert_eq!(
            got,
            Err(
                "missing or non-Length argument 'control_points[0][1].x' for nurbs_surface"
                    .to_string()
            ),
            "the rendered grid name reaches the `Err` too, not only the diagnostic"
        );
        assert_eq!(diagnostics.len(), 3, "got: {:?}", diagnostics);
        for (d, axis) in diagnostics.iter().zip(["x", "y", "z"]) {
            assert_eq!(
                d.message,
                expected_length_rejection(
                    "nurbs_surface",
                    &format!("control_points[0][1].{axis}"),
                    "Real"
                )
            );
        }
    }

    // ── δ: `decode_plane` gates its ORIGIN, not its NORMAL (task 5745) ────────

    /// The wrong-SHAPE message for a plane ORIGIN (pre-δ wording plus the
    /// builtin label): `accept_length_point3` receives it as `shape_err` and
    /// returns it verbatim, because a wrong shape is not a units rejection.
    const PLANE_ORIGIN_SHAPE_ERR: &str =
        "mirror: Plane origin is not a valid 3-component numeric Point/Vector";

    /// The ANTI-OVER-GATING half, and the more important of the pair: a
    /// dimensioned LENGTH origin beside a `Direction` normal is the fully clean
    /// path. The normal MUST NOT be units-gated — a Direction is dimensionless
    /// by type, and `plane_yz(10mm)` produces exactly this shape, so gating it
    /// would reject correct `.ri` code (D3 adversary finding, 2026-07-28,
    /// BINDING).
    #[test]
    fn decode_plane_accepts_length_origin_beside_a_direction() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let plane = plane_of(length_point3(0.01, 0.02, 0.03), unit_dir(0.0, 0.0, 1.0));
        let (origin, normal) = decode_plane(&plane, "mirror", &mut diagnostics)
            .expect("a LENGTH origin beside a Direction normal is the clean path");
        assert_eq!(
            origin,
            [0.01, 0.02, 0.03],
            "the gate copies `si_value` and does no arithmetic, so the origin is \
             bit-identical to the pre-δ `point3_components` read"
        );
        assert_eq!(normal, [0.0, 0.0, 1.0]);
        assert!(
            diagnostics.is_empty(),
            "the clean path must emit NOTHING — in particular no units complaint \
             about the dimensionless normal; got: {:?}",
            diagnostics
        );
    }

    /// A `Vector` normal is not a direction: the decoder rejects it with
    /// `decode_direction`'s own message behind the kind label, ending in the
    /// shared `dir(..)` migration hint, rather than normalising it silently.
    /// Not a units fault, so it pushes no diagnostic.
    #[test]
    fn decode_plane_rejects_a_vector_normal_with_the_direction_hint() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let plane = plane_of(length_point3(0.0, 0.0, 0.0), bare_real_vector3(0.0, 0.0, 1.0));
        assert_eq!(
            decode_plane(&plane, "mirror", &mut diagnostics),
            Err(format!(
                "mirror: Plane normal: expected a Direction, got Vector; {}",
                reify_core::direction::DIRECTION_MIGRATION_HINT
            ))
        );
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
    }

    /// The headline δ behaviour for `decode_plane`: a BARE origin is rejected at
    /// every component, with the same `ox`/`oy`/`oz` names and the same wording
    /// the SCALAR form of the same builtin already used since task 5214.
    ///
    /// That name choice was argued from `mirror(b, plane_yz(10))` reading
    /// identically to `mirror(b, 10, 0, 0, 1, 0, 0)`. Units-length ε (task 5746,
    /// R11) has since rejected `plane_yz(10)` at the PRODUCER, so that
    /// particular pairing no longer reaches here and now reads
    /// `plane_yz: offset argument expects Length`. The names stay `ox`/`oy`/`oz`
    /// for the route that DOES still reach here — a hand-built Plane, and the
    /// five construction-datum producers ε leaves dimension-polymorphic.
    #[test]
    fn decode_plane_rejects_a_bare_origin_at_every_component() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let plane = plane_of(
            bare_real_vector3(0.01, 0.02, 0.03),
            unit_dir(0.0, 0.0, 1.0),
        );
        let got = decode_plane(&plane, "mirror", &mut diagnostics);
        assert_eq!(
            got,
            Err("missing or non-Length argument 'ox' for mirror".to_string()),
            "the caller-facing `Err` is the named-arg route's, verbatim"
        );
        assert_eq!(
            diagnostics.len(),
            3,
            "ALL THREE bare origin components are diagnosed in one build — and \
             the NORMAL beside them contributes none; got: {:?}",
            diagnostics
        );
        for (d, name) in diagnostics.iter().zip(["ox", "oy", "oz"]) {
            assert_eq!(d.severity, reify_core::Severity::Error);
            assert_eq!(
                d.code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected)
            );
            assert_eq!(d.message, expected_length_rejection("mirror", name, "Real"));
        }
    }

    /// Every PRE-EXISTING `decode_plane` rejection keeps its EXACT wording, and
    /// pushes no units diagnostic. δ replaced `point3_components`' acceptance
    /// policy for the origin, not the decoder's variant check or its origin
    /// shape check — so a reader who knew these messages before still
    /// recognises them.
    #[test]
    fn decode_plane_pre_existing_rejections_are_unchanged() {
        let axis = reify_ir::Value::Axis {
            origin: Box::new(length_point3(0.0, 0.0, 0.0)),
            direction: Box::new(unit_dir(0.0, 0.0, 1.0)),
        };
        let cases: Vec<(reify_ir::Value, String)> = vec![
            // Wrong VARIANT — the message embeds the value's own `Display`.
            (
                axis.clone(),
                format!("mirror: expected a Plane value, got {}", axis),
            ),
            (
                reify_ir::Value::Undef,
                format!(
                    "mirror: expected a Plane value, got {}",
                    reify_ir::Value::Undef
                ),
            ),
            // Wrong SHAPE, origin side: a 2-component origin is not a units
            // failure, so it keeps the caller's pre-δ message and emits nothing.
            (
                plane_of(
                    reify_ir::Value::Point(vec![
                        reify_ir::Value::length(0.0),
                        reify_ir::Value::length(0.0),
                    ]),
                    unit_dir(0.0, 0.0, 1.0),
                ),
                PLANE_ORIGIN_SHAPE_ERR.to_string(),
            ),
        ];

        for (value, expected) in cases {
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            assert_eq!(
                decode_plane(&value, "mirror", &mut diagnostics),
                Err(expected.clone()),
                "pre-δ wording must survive byte-identical for {:?}",
                value
            );
            assert!(
                diagnostics.is_empty(),
                "none of these is an `ArgSpec` rejection, so none may push a \
                 units diagnostic ({expected}); got: {:?}",
                diagnostics
            );
        }
    }

    /// The one origin input δ genuinely CHANGED without changing its dimension
    /// verdict: a NON-FINITE LENGTH `Scalar`.
    ///
    /// This is deliberately NOT a row in the table above. Every row there
    /// asserts `diagnostics.is_empty()`, and that emptiness is itself the
    /// assertion — "a wrong shape / wrong variant is not a units rejection".
    /// A NaN LENGTH is the opposite: it DOES push exactly one diagnostic, so
    /// folding it in would have meant giving every row an expected-diagnostics
    /// column and diluting the emptiness claim to a count.
    ///
    /// The behaviour it pins, and why both halves matter:
    ///   - PRE-δ this input returned `PLANE_ORIGIN_SHAPE_ERR` and pushed
    ///     NOTHING, because `point3_components` filtered non-finite through
    ///     `as_f64().filter(is_finite)` and so reported it as a malformed SHAPE;
    ///   - POST-δ `accept_arg` ACCEPTS it (it IS a Length, merely NaN), takes
    ///     `accept_length_value`'s non-finite arm, and produces one
    ///     `Severity::Warning` with NO code plus the units `Err`.
    ///
    /// The Warning-vs-Error split is the whole point: only a DIMENSION rejection
    /// is backed by an `ArgRejection` and can carry
    /// `DimensionedArgRejected`. Asserting `code == None` here is what stops a
    /// future "promote everything to Error + code" edit from landing silently —
    /// that promotion is task 6157's severity residual, and it must be a
    /// deliberate, visible change of this assertion.
    #[test]
    fn decode_plane_non_finite_length_origin_warns_without_a_code() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let plane = plane_of(
            reify_ir::Value::Point(vec![
                reify_ir::Value::length(f64::NAN),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ]),
            unit_dir(0.0, 0.0, 1.0),
        );
        assert_eq!(
            decode_plane(&plane, "mirror", &mut diagnostics),
            Err("missing or non-Length argument 'ox' for mirror".to_string()),
            "a non-finite LENGTH takes the units `Err`, NOT the pre-δ shape \
             message — δ moved this input and the decoder doc says so"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "only the ONE non-finite component may be diagnosed; got: {:?}",
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Warning,
            "a non-finite LENGTH was ACCEPTED by `accept_arg`, so it is not a \
             dimension rejection and stays a Warning (task 6157 residual)"
        );
        assert_eq!(
            diagnostics[0].code, None,
            "no `ArgRejection` was minted, so there is nothing to hang \
             `DimensionedArgRejected` on"
        );
        assert_eq!(
            diagnostics[0].message,
            "argument 'ox' for mirror evaluated to a non-finite Length",
            "the wording is `accept_length_value`'s, inherited unchanged"
        );
    }

    // ── δ: `decode_axis` gates its ORIGIN, not its DIRECTION (task 5745) ──────

    /// The wrong-SHAPE message for an axis ORIGIN (pre-δ wording plus the
    /// builtin label), supplied to `accept_length_point3` as `shape_err`.
    const AXIS_ORIGIN_SHAPE_ERR: &str =
        "circular_pattern: Axis origin is not a valid 3-component numeric Point/Vector";

    /// The ANTI-OVER-GATING half: a dimensioned LENGTH origin beside a
    /// `Direction` is the fully clean path — the exact shape
    /// `axis_z(point3(0mm, 0mm, 0mm))` and the kernel's analytic axes
    /// (`feature_datum.rs`) produce — and must emit NOTHING.
    #[test]
    fn decode_axis_accepts_length_origin_beside_a_direction() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let axis = axis_of(length_point3(0.01, 0.02, 0.03), unit_dir(0.0, 0.0, 1.0));
        let (origin, dir) = decode_axis(&axis, "circular_pattern", &mut diagnostics)
            .expect("a LENGTH origin beside a Direction is the clean path");
        assert_eq!(
            origin,
            [0.01, 0.02, 0.03],
            "the gate copies `si_value` and does no arithmetic"
        );
        assert_eq!(dir, [0.0, 0.0, 1.0]);
        assert!(
            diagnostics.is_empty(),
            "no units complaint may be raised about the dimensionless \
             direction; got: {:?}",
            diagnostics
        );
    }

    /// `decode_plane_rejects_a_vector_normal_with_the_direction_hint`'s axis
    /// twin: a `Vector` direction is rejected, never normalised silently.
    #[test]
    fn decode_axis_rejects_a_vector_direction_with_the_direction_hint() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let axis = axis_of(length_point3(0.0, 0.0, 0.0), bare_real_vector3(0.0, 0.0, 1.0));
        assert_eq!(
            decode_axis(&axis, "circular_pattern", &mut diagnostics),
            Err(format!(
                "circular_pattern: Axis direction: expected a Direction, got Vector; {}",
                reify_core::direction::DIRECTION_MIGRATION_HINT
            ))
        );
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
    }

    /// The headline δ behaviour for `decode_axis`, and the 1000× hazard this
    /// whole PRD exists for: a BARE axis origin is rejected at every component
    /// rather than silently placing the rotation axis metres away.
    #[test]
    fn decode_axis_rejects_a_bare_origin_at_every_component() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let axis = axis_of(
            bare_real_vector3(0.01, 0.02, 0.03),
            unit_dir(0.0, 0.0, 1.0),
        );
        let got = decode_axis(&axis, "circular_pattern", &mut diagnostics);
        assert_eq!(
            got,
            Err("missing or non-Length argument 'ox' for circular_pattern".to_string()),
            "the caller-facing `Err` keeps the retired SCALAR form's \
             `ox`/`oy`/`oz` names (task 5350) under the label the caller threads \
             in: the builtin the author typed"
        );
        assert_eq!(
            diagnostics.len(),
            3,
            "ALL THREE bare origin components are diagnosed in one build — and \
             the DIRECTION beside them contributes none; got: {:?}",
            diagnostics
        );
        for (d, name) in diagnostics.iter().zip(["ox", "oy", "oz"]) {
            assert_eq!(d.severity, reify_core::Severity::Error);
            assert_eq!(
                d.code,
                Some(reify_core::DiagnosticCode::DimensionedArgRejected)
            );
            assert_eq!(
                d.message,
                expected_length_rejection("circular_pattern", name, "Real")
            );
        }
    }

    /// Every PRE-EXISTING `decode_axis` rejection keeps its EXACT wording and
    /// pushes no units diagnostic.
    #[test]
    fn decode_axis_pre_existing_rejections_are_unchanged() {
        let plane = reify_ir::Value::Plane {
            origin: Box::new(length_point3(0.0, 0.0, 0.0)),
            normal: Box::new(unit_dir(0.0, 0.0, 1.0)),
        };
        let cases: Vec<(reify_ir::Value, String)> = vec![
            (
                plane.clone(),
                format!("circular_pattern: expected an Axis value, got {}", plane),
            ),
            (
                reify_ir::Value::Undef,
                format!(
                    "circular_pattern: expected an Axis value, got {}",
                    reify_ir::Value::Undef
                ),
            ),
            (
                axis_of(
                    reify_ir::Value::Point(vec![
                        reify_ir::Value::length(0.0),
                        reify_ir::Value::length(0.0),
                    ]),
                    unit_dir(0.0, 0.0, 1.0),
                ),
                AXIS_ORIGIN_SHAPE_ERR.to_string(),
            ),
        ];

        for (value, expected) in cases {
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            assert_eq!(
                decode_axis(&value, "circular_pattern", &mut diagnostics),
                Err(expected.clone()),
                "pre-δ wording must survive byte-identical for {:?}",
                value
            );
            assert!(
                diagnostics.is_empty(),
                "none of these is an `ArgSpec` rejection ({expected}); got: {:?}",
                diagnostics
            );
        }
    }

    /// `decode_plane_non_finite_length_origin_warns_without_a_code`'s axis
    /// sibling — same delta, same Warning-vs-Error split, same reason it sits
    /// outside the `diagnostics.is_empty()` table above. Both decoders are
    /// pinned because both docs now make the claim, and one decoder drifting
    /// while the other holds is exactly the shape of regression a shared-helper
    /// refactor produces.
    #[test]
    fn decode_axis_non_finite_length_origin_warns_without_a_code() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let axis = axis_of(
            reify_ir::Value::Point(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(f64::INFINITY),
                reify_ir::Value::length(0.0),
            ]),
            unit_dir(0.0, 0.0, 1.0),
        );
        assert_eq!(
            decode_axis(&axis, "circular_pattern", &mut diagnostics),
            Err("missing or non-Length argument 'oy' for circular_pattern".to_string()),
            "a non-finite LENGTH takes the units `Err`, NOT the pre-δ shape \
             message; `oy` because the FIRST error wins and only `oy` failed"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "only the ONE non-finite component may be diagnosed; got: {:?}",
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Warning,
            "non-finite is not a dimension rejection (task 6157 residual)"
        );
        assert_eq!(
            diagnostics[0].code, None,
            "no `ArgRejection` was minted, so no `DimensionedArgRejected`"
        );
        assert_eq!(
            diagnostics[0].message,
            "argument 'oy' for circular_pattern evaluated to a non-finite Length"
        );
    }

    /// SCOPE LOCK (b) — the plane NORMAL and the axis DIRECTION, co-located so
    /// the whole ORIGIN-vs-DIRECTION split is readable in ONE place. GREEN by
    /// construction.
    ///
    /// The δ blocks above already assert each of these beside its own gated
    /// origin; restating them together here is deliberate. Someone auditing
    /// "which positions did δ decide NOT to gate?" should find one answer, not
    /// have to reconstruct it from three separate sections.
    #[test]
    fn delta_scope_lock_plane_normal_and_axis_direction_stay_dimensionless() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();

        let plane = reify_ir::Value::Plane {
            origin: Box::new(length_point3(0.01, 0.0, 0.0)),
            normal: Box::new(unit_dir(0.0, 0.0, 1.0)),
        };
        let (plane_origin, plane_normal) = decode_plane(&plane, "mirror", &mut diagnostics)
            .expect("a Direction NORMAL over a LENGTH origin must decode clean");
        assert_eq!(plane_origin, [0.01, 0.0, 0.0]);
        assert_eq!(plane_normal, [0.0, 0.0, 1.0]);

        let axis = reify_ir::Value::Axis {
            origin: Box::new(length_point3(0.0, 0.02, 0.0)),
            direction: Box::new(unit_dir(1.0, 0.0, 0.0)),
        };
        let (axis_origin, axis_dir) = decode_axis(&axis, "circular_pattern", &mut diagnostics)
            .expect("a Direction over a LENGTH origin must decode clean");
        assert_eq!(axis_origin, [0.0, 0.02, 0.0]);
        assert_eq!(axis_dir, [1.0, 0.0, 0.0]);

        assert!(
            diagnostics.is_empty(),
            "neither decoder may say anything about a dimensionless Direction; \
             got: {:?}",
            diagnostics
        );
    }

    // ── decode_plane unit tests (task η, step-1) ─────────────────────────────

    /// True producer→decode round-trip for plane_xy: the real stdlib producer
    /// is used so the test exercises the full Plane value shape that consumers
    /// will encounter at eval time.
    #[test]
    fn decode_plane_producer_round_trip_plane_xy() {
        // plane_xy(3mm) → Plane at z=0.003 m, normal=[0,0,1]
        let z_si = 0.003_f64;
        let val = reify_stdlib::eval_builtin("plane_xy", &[reify_ir::Value::length(z_si)]);
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (origin, normal) = decode_plane(&val, "mirror", &mut diagnostics)
            .expect("plane_xy should decode cleanly");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (origin[0] - 0.0).abs() < 1e-12,
            "ox must be 0.0, got {}",
            origin[0]
        );
        assert!(
            (origin[1] - 0.0).abs() < 1e-12,
            "oy must be 0.0, got {}",
            origin[1]
        );
        assert!(
            (origin[2] - z_si).abs() < 1e-12,
            "oz must be {z_si}, got {}",
            origin[2]
        );
        assert!(
            (normal[0] - 0.0).abs() < 1e-12,
            "nx must be 0.0, got {}",
            normal[0]
        );
        assert!(
            (normal[1] - 0.0).abs() < 1e-12,
            "ny must be 0.0, got {}",
            normal[1]
        );
        assert!(
            (normal[2] - 1.0).abs() < 1e-12,
            "nz must be 1.0, got {}",
            normal[2]
        );
    }

    /// True producer→decode round-trip for plane_xz: offset lands in Y
    /// (index 1) and the normal is [0,1,0].
    #[test]
    fn decode_plane_producer_round_trip_plane_xz() {
        // plane_xz(5mm) → Plane at y=0.005 m, normal=[0,1,0]
        let z_si = 0.005_f64;
        let val = reify_stdlib::eval_builtin("plane_xz", &[reify_ir::Value::length(z_si)]);
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (origin, normal) = decode_plane(&val, "mirror", &mut diagnostics)
            .expect("plane_xz should decode cleanly");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (origin[0] - 0.0).abs() < 1e-12,
            "ox must be 0.0, got {}",
            origin[0]
        );
        assert!(
            (origin[1] - z_si).abs() < 1e-12,
            "oy must be {z_si}, got {}",
            origin[1]
        );
        assert!(
            (origin[2] - 0.0).abs() < 1e-12,
            "oz must be 0.0, got {}",
            origin[2]
        );
        assert!(
            (normal[0] - 0.0).abs() < 1e-12,
            "nx must be 0.0, got {}",
            normal[0]
        );
        assert!(
            (normal[1] - 1.0).abs() < 1e-12,
            "ny must be 1.0, got {}",
            normal[1]
        );
        assert!(
            (normal[2] - 0.0).abs() < 1e-12,
            "nz must be 0.0, got {}",
            normal[2]
        );
    }

    /// True producer→decode round-trip for plane_yz: offset lands in X
    /// (index 0) and the normal is [1,0,0].
    #[test]
    fn decode_plane_producer_round_trip_plane_yz() {
        // plane_yz(7mm) → Plane at x=0.007 m, normal=[1,0,0]
        let z_si = 0.007_f64;
        let val = reify_stdlib::eval_builtin("plane_yz", &[reify_ir::Value::length(z_si)]);
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (origin, normal) = decode_plane(&val, "mirror", &mut diagnostics)
            .expect("plane_yz should decode cleanly");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (origin[0] - z_si).abs() < 1e-12,
            "ox must be {z_si}, got {}",
            origin[0]
        );
        assert!(
            (origin[1] - 0.0).abs() < 1e-12,
            "oy must be 0.0, got {}",
            origin[1]
        );
        assert!(
            (origin[2] - 0.0).abs() < 1e-12,
            "oz must be 0.0, got {}",
            origin[2]
        );
        assert!(
            (normal[0] - 1.0).abs() < 1e-12,
            "nx must be 1.0, got {}",
            normal[0]
        );
        assert!(
            (normal[1] - 0.0).abs() < 1e-12,
            "ny must be 0.0, got {}",
            normal[1]
        );
        assert!(
            (normal[2] - 0.0).abs() < 1e-12,
            "nz must be 0.0, got {}",
            normal[2]
        );
    }

    /// Value::Axis must be rejected by decode_plane — wrong variant.
    #[test]
    fn decode_plane_rejects_axis_value() {
        let origin = reify_ir::Value::Point(vec![
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
        ]);
        let dir = unit_dir(0.0, 0.0, 1.0);
        let axis = reify_ir::Value::Axis {
            origin: Box::new(origin),
            direction: Box::new(dir),
        };
        assert!(
            decode_plane(&axis, "mirror", &mut Vec::new()).is_err(),
            "Value::Axis must be rejected by decode_plane (wrong variant)"
        );
    }

    /// Value::Undef must be rejected by decode_plane — never silently pass through.
    #[test]
    fn decode_plane_rejects_undef() {
        assert!(
            decode_plane(&reify_ir::Value::Undef, "mirror", &mut Vec::new()).is_err(),
            "Value::Undef must be rejected by decode_plane"
        );
    }

    // ── decode_axis unit tests (task η, step-3) ─────────────────────────────

    /// Helper: build a Value::Point with three LENGTH-dimensioned components
    /// (metres), as produced by point3() in the stdlib.
    fn make_point3_length_val(x: f64, y: f64, z: f64) -> reify_ir::Value {
        reify_ir::Value::Point(vec![
            reify_ir::Value::length(x),
            reify_ir::Value::length(y),
            reify_ir::Value::length(z),
        ])
    }

    /// True producer→decode round-trip for axis_z with origin at (0,0,0).
    /// decode_axis must return origin=[0,0,0] and direction=[0,0,1].
    #[test]
    fn decode_axis_producer_round_trip_axis_z_origin() {
        let origin = make_point3_length_val(0.0, 0.0, 0.0);
        let val = reify_stdlib::eval_builtin("axis_z", std::slice::from_ref(&origin));
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (got_origin, got_dir) = decode_axis(&val, "circular_pattern", &mut diagnostics)
            .expect("axis_z should decode cleanly");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (got_origin[0] - 0.0).abs() < 1e-12,
            "ox must be 0.0, got {}",
            got_origin[0]
        );
        assert!(
            (got_origin[1] - 0.0).abs() < 1e-12,
            "oy must be 0.0, got {}",
            got_origin[1]
        );
        assert!(
            (got_origin[2] - 0.0).abs() < 1e-12,
            "oz must be 0.0, got {}",
            got_origin[2]
        );
        assert!(
            (got_dir[0] - 0.0).abs() < 1e-12,
            "dx must be 0.0, got {}",
            got_dir[0]
        );
        assert!(
            (got_dir[1] - 0.0).abs() < 1e-12,
            "dy must be 0.0, got {}",
            got_dir[1]
        );
        assert!(
            (got_dir[2] - 1.0).abs() < 1e-12,
            "dz must be 1.0, got {}",
            got_dir[2]
        );
    }

    /// axis_x round-trip: direction=[1,0,0], origin passes through in SI metres.
    #[test]
    fn decode_axis_producer_round_trip_axis_x_with_offset_origin() {
        // 1mm=0.001m, 2mm=0.002m, 3mm=0.003m
        let origin = make_point3_length_val(0.001, 0.002, 0.003);
        let val = reify_stdlib::eval_builtin("axis_x", std::slice::from_ref(&origin));
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (got_origin, got_dir) = decode_axis(&val, "circular_pattern", &mut diagnostics)
            .expect("axis_x with offset origin should decode");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (got_origin[0] - 0.001).abs() < 1e-12,
            "ox must be 0.001, got {}",
            got_origin[0]
        );
        assert!(
            (got_origin[1] - 0.002).abs() < 1e-12,
            "oy must be 0.002, got {}",
            got_origin[1]
        );
        assert!(
            (got_origin[2] - 0.003).abs() < 1e-12,
            "oz must be 0.003, got {}",
            got_origin[2]
        );
        assert!(
            (got_dir[0] - 1.0).abs() < 1e-12,
            "dx must be 1.0, got {}",
            got_dir[0]
        );
        assert!(
            (got_dir[1] - 0.0).abs() < 1e-12,
            "dy must be 0.0, got {}",
            got_dir[1]
        );
        assert!(
            (got_dir[2] - 0.0).abs() < 1e-12,
            "dz must be 0.0, got {}",
            got_dir[2]
        );
    }

    /// axis_y round-trip: direction=[0,1,0].
    #[test]
    fn decode_axis_producer_round_trip_axis_y() {
        let origin = make_point3_length_val(0.0, 0.0, 0.0);
        let val = reify_stdlib::eval_builtin("axis_y", std::slice::from_ref(&origin));
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let (got_origin, got_dir) = decode_axis(&val, "circular_pattern", &mut diagnostics)
            .expect("axis_y should decode cleanly");
        assert!(diagnostics.is_empty(), "got: {:?}", diagnostics);
        assert!(
            (got_dir[0] - 0.0).abs() < 1e-12,
            "dx must be 0.0, got {}",
            got_dir[0]
        );
        assert!(
            (got_dir[1] - 1.0).abs() < 1e-12,
            "dy must be 1.0, got {}",
            got_dir[1]
        );
        assert!(
            (got_dir[2] - 0.0).abs() < 1e-12,
            "dz must be 0.0, got {}",
            got_dir[2]
        );
        // origin must be [0,0,0]
        assert!((got_origin[0] - 0.0).abs() < 1e-12, "ox");
        assert!((got_origin[1] - 0.0).abs() < 1e-12, "oy");
        assert!((got_origin[2] - 0.0).abs() < 1e-12, "oz");
    }

    /// Value::Plane must be rejected by decode_axis — wrong variant.
    #[test]
    fn decode_axis_rejects_plane_value() {
        let origin = reify_ir::Value::Point(vec![
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
        ]);
        let normal = unit_dir(0.0, 0.0, 1.0);
        let plane = reify_ir::Value::Plane {
            origin: Box::new(origin),
            normal: Box::new(normal),
        };
        assert!(
            decode_axis(&plane, "circular_pattern", &mut Vec::new()).is_err(),
            "Value::Plane must be rejected by decode_axis (wrong variant)"
        );
    }

    /// Value::Undef must be rejected by decode_axis.
    #[test]
    fn decode_axis_rejects_undef() {
        assert!(
            decode_axis(&reify_ir::Value::Undef, "circular_pattern", &mut Vec::new()).is_err(),
            "Value::Undef must be rejected by decode_axis"
        );
    }
