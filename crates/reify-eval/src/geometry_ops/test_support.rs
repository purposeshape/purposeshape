//! Builders shared by geometry_ops' child test modules and `tests.rs`
//! (selector-resolution-factoring β, task 8748). Moved out of `tests.rs`,
//! never copied: a test file never imports another test file, so a fixture
//! that both a child module's tests and the parent's `tests.rs` use lives
//! here, following `topology_selectors/test_support.rs` (task 8747).

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, ValueMap};

use crate::op_env::OpEnv;

    /// A `Value::Direction` built through its only constructor.
    pub(super) fn unit_dir(x: f64, y: f64, z: f64) -> reify_ir::Value {
        reify_ir::Value::Direction(
            reify_ir::UnitVec3::from_vector([x, y, z]).expect("test direction is non-degenerate"),
        )
    }

    /// Helper: build a CompiledExpr literal from a constant f64.
    pub(super) fn literal_f64(v: f64) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::literal(
            reify_ir::Value::Real(v),
            reify_core::Type::dimensionless_scalar(),
        )
    }

    /// Helper: build a CompiledExpr literal from a Scalar with LENGTH dimension.
    pub(super) fn literal_length(meters: f64) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::literal(
            reify_ir::Value::Scalar {
                si_value: meters,
                dimension: reify_core::DimensionVector::LENGTH,
            },
            reify_core::Type::length(),
        )
    }

    /// Helper: build a CompiledExpr literal from a Scalar with ANGLE dimension (radians).
    pub(super) fn literal_angle(radians: f64) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::literal(
            reify_ir::Value::Scalar {
                si_value: radians,
                dimension: reify_core::DimensionVector::ANGLE,
            },
            reify_core::Type::angle(),
        )
    }

    /// Helper: build an inline `CompiledExpr` literal from a `Value::Scalar`
    /// with an arbitrary `DimensionVector`. Used by task ε's inline-arg tests
    /// (the converted resolvers `eval_expr` the arg, so a `Literal` cell now
    /// flows through exactly like a `ValueRef → Scalar`). The `Type` carried by
    /// the literal is irrelevant to `eval_expr` (which clones the `Value`), so
    /// the dimension on the `Type::Scalar` simply mirrors the value's.
    pub(super) fn literal_scalar(
        si_value: f64,
        dimension: reify_core::DimensionVector,
    ) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::literal(
            reify_ir::Value::Scalar {
                si_value,
                dimension,
            },
            reify_core::Type::Scalar { dimension },
        )
    }

    /// Helper: wrap a bare `GeometryHandleId` in a `KernelHandle` with the
    /// default test kernel (`KernelId::Occt`).
    ///
    /// Bulk test fixtures use `kh(id)` to keep the named_steps map concise;
    /// contract tests that verify `.kernel` is ignored construct inline
    /// `KernelHandle { kernel: KernelId::Manifold/Fidget, id }` instead.
    pub(super) fn kh(id: GeometryHandleId) -> reify_ir::KernelHandle {
        reify_ir::KernelHandle {
            kernel: reify_ir::KernelId::Occt,
            id,
        }
    }

    /// Collect the dimension-rejection diagnostics from a run — the ones
    /// `ArgRejection::message` mints, identified by its own template rather
    /// than by position, so an unrelated Warning cannot be mistaken for one.
    pub(super) fn angle_rejections(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
        diagnostics
            .iter()
            .filter(|d| d.message.contains("argument expects Angle, got "))
            .collect()
    }

    /// Build a Value::Point with three Length scalars, mirroring how a
    /// let-bound `point3(x_mm, y_mm, z_mm)` realises in the `values` map.
    pub(super) fn point3_length_value(x_m: f64, y_m: f64, z_m: f64) -> reify_ir::Value {
        reify_ir::Value::Point(vec![
            reify_ir::Value::length(x_m),
            reify_ir::Value::length(y_m),
            reify_ir::Value::length(z_m),
        ])
    }

    /// Build a `Value::Transform` from a raw quaternion `[w,x,y,z]` and a
    /// LENGTH-dimensioned translation `[tx,ty,tz]` (metres).
    pub(super) fn transform_of(q: [f64; 4], t: [f64; 3]) -> reify_ir::Value {
        reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: q[0],
                x: q[1],
                y: q[2],
                z: q[3],
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(t[0]),
                reify_ir::Value::length(t[1]),
                reify_ir::Value::length(t[2]),
            ])),
        }
    }

    /// The canonical identity `Value::Transform` (mirrors `eval_sub_pose`'s
    /// `None` arm and step-8's `compose_pose_chain` seed).
    pub(super) fn identity_transform() -> reify_ir::Value {
        transform_of([1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0])
    }

    /// The exact `ArgRejection::message` template a δ rejection must mint, for
    /// one argument name. Built from the same pieces `arg_acceptance` uses
    /// (`length_spec`'s `type_name` + `migration_hint`) rather than pasted, so a
    /// reword of the shared text fails here as a compile-time-visible diff at
    /// ONE site instead of silently drifting per assertion.
    pub(super) fn expected_length_rejection(kind: &str, name: &str, got: &str) -> String {
        format!(
            "{kind}: {name} argument expects Length, got {got}; \
             pass a dimensioned length such as `5mm`"
        )
    }

    /// A `Value::Point` of three LENGTH-dimensioned components — the shape a
    /// dimensioned `point3(1mm, 2mm, 3mm)` / `plane_yz(10mm)` origin actually
    /// has once `reify-stdlib` has produced it.
    pub(super) fn length_point3(x: f64, y: f64, z: f64) -> reify_ir::Value {
        reify_ir::Value::Point(vec![
            reify_ir::Value::length(x),
            reify_ir::Value::length(y),
            reify_ir::Value::length(z),
        ])
    }

    /// A `Value::Vector` of three bare dimensionless `Real` components — the
    /// shape a BARE `point3(10, 0, 0)` origin has, and the one δ exists to
    /// reject.
    ///
    /// `plane_yz(10)` no longer mints it: units-length ε (task 5746, R11) gates
    /// the producer, which is exactly why the rows below build their input BY
    /// HAND. δ's consumer-side gate stays reachable through the five
    /// construction-datum producers ε leaves dimension-polymorphic, so the rows
    /// still cover live behaviour rather than a dead path.
    pub(super) fn bare_real_vector3(x: f64, y: f64, z: f64) -> reify_ir::Value {
        reify_ir::Value::Vector(vec![
            reify_ir::Value::Real(x),
            reify_ir::Value::Real(y),
            reify_ir::Value::Real(z),
        ])
    }

    /// Build a `Value::Plane` from an origin and a normal `Value`, both handed
    /// in whole so a row can pair ANY origin shape with ANY normal shape — which
    /// is the entire point of this block: the two halves are governed by
    /// DIFFERENT rules after δ.
    pub(super) fn plane_of(origin: reify_ir::Value, normal: reify_ir::Value) -> reify_ir::Value {
        reify_ir::Value::Plane {
            origin: Box::new(origin),
            normal: Box::new(normal),
        }
    }

    /// Build a `Value::Axis` from an origin and a direction `Value`, both handed
    /// in whole so a row can pair ANY origin shape with ANY direction shape.
    pub(super) fn axis_of(origin: reify_ir::Value, direction: reify_ir::Value) -> reify_ir::Value {
        reify_ir::Value::Axis {
            origin: Box::new(origin),
            direction: Box::new(direction),
        }
    }

    /// Build a `Value::Transform` with an identity rotation and the three given
    /// translation components stored VERBATIM (no `Value::length` wrapping), so a
    /// row can hand the gate a `Scalar{DIMENSIONLESS}`, a bare `Real` or an
    /// `Undef` in one coordinate. [`transform_of`] always mints LENGTH
    /// components and so cannot express the rejection rows.
    pub(super) fn transform_with_translation(components: [reify_ir::Value; 3]) -> reify_ir::Value {
        reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(components.to_vec())),
        }
    }

    /// Helper: build a `CompiledExpr` literal from a `Value::Bool`.
    pub(super) fn literal_bool(b: bool) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::literal(reify_ir::Value::Bool(b), reify_core::Type::Bool)
    }

    /// Build a one-element named-arg list for the ANGLE ladder tests.
    pub(super) fn angle_args(
        name: &str,
        expr: reify_ir::CompiledExpr,
    ) -> Vec<(String, reify_ir::CompiledExpr)> {
        vec![(name.to_string(), expr)]
    }

    /// Drive `required_angle_arg` against a synthetic arg list, returning both
    /// its result and the diagnostics it pushed.
    pub(super) fn run_required_angle_arg(
        name: &str,
        args: &[(String, reify_ir::CompiledExpr)],
    ) -> (Result<f64, String>, Vec<Diagnostic>) {
        let values = ValueMap::new();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::args::named::required_angle_arg(
            name,
            "rotate",
            args,
            &OpEnv::new(&values, &[], &HashMap::new()),
            &mut diagnostics,
        );
        (result, diagnostics)
    }
