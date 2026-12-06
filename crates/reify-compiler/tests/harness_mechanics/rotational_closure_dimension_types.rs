//! Compiler-side pins for the rotational-closure algebra: PRD
//! `docs/prds/v0_6/angle-dimension-completion.md` leaf δ (task #6182, §9 B3).
//!
//! `AngularAcceleration` resolves by name and folds; the identities it closes
//! with `MomentOfInertia` (kg·m²/rad²) and `Torque` (N·m/rad) are pinned at the
//! reify-core seam by the `angular_acceleration_*` tests in
//! `reify_core::dimension`, and end to end here through the exemplar
//! `examples/dynamics/rotational_closure.ri`, compiled exactly as `reify check`
//! compiles it.

use std::path::Path;

use crate::common;

use reify_compiler::{CompiledModule, TopologyTemplate, ValueCellDecl};
use reify_core::{DiagnosticCode, DimensionVector, Severity, Type};
use reify_test_support::examples_corpus::examples_dir;
use reify_test_support::strict_compile::compile_entry_file;

/// `2rad/s^2` folds to si_value 2 on the rad·s⁻² vector.
#[test]
fn angular_acceleration_param_resolves_and_folds() {
    let (si, dim) = common::stdlib_param_si_value("AngularAcceleration", "2rad/s^2");
    assert_eq!(si, 2.0, "2 rad/s² should fold to si_value 2");
    assert_eq!(
        dim,
        DimensionVector::ANGULAR_ACCELERATION,
        "`param x : AngularAcceleration` must resolve to ANGULAR_ACCELERATION (rad·s⁻²)"
    );
}

/// Every pin in the exemplar is a typed `param`: its declared `cell_type` is
/// the annotation, and its initializer's inferred `result_type` is what the
/// compiler derived. Both must be the expected vector — the annotation proves
/// the pin is armed, the inferred type proves the identity closes.
#[test]
fn rotational_closure_example_closes_every_typed_pin() {
    let path = examples_dir().join("dynamics/rotational_closure.ri");
    let program = compile_entry_file(&path)
        .unwrap_or_else(|errs| panic!("{} failed to parse: {errs:?}", path.display()));
    let module = program.entry();
    assert_compiles_clean(&path, module);

    let template = template(module, "RotationalClosure");
    let pins: &[(&str, DimensionVector, &str)] = &[
        ("inertia", DimensionVector::MOMENT_OF_INERTIA, "input"),
        ("omega", DimensionVector::ANGULAR_VELOCITY, "input"),
        ("tau", DimensionVector::TORQUE, "input"),
        ("spin_up", DimensionVector::TIME, "input"),
        ("k", DimensionVector::ROTATIONAL_STIFFNESS, "input"),
        ("theta", DimensionVector::ANGLE, "input"),
        ("f", DimensionVector::FREQUENCY, "input"),
        ("rot_ke", DimensionVector::ENERGY, "E = ½·I·ω²"),
        ("alpha", DimensionVector::ANGULAR_ACCELERATION, "α = τ/I"),
        ("l_rate", DimensionVector::TORQUE, "τ = dL/dt, as I·ω/Δt"),
        ("spring_torque", DimensionVector::TORQUE, "τ = k·θ"),
        ("spring_energy", DimensionVector::ENERGY, "E = ½·k·θ²"),
        (
            "omega_from_f",
            DimensionVector::ANGULAR_VELOCITY,
            "ω = 2π·f rad",
        ),
    ];
    for &(member, dimension, identity) in pins {
        let expected = Type::Scalar { dimension };
        let cell = cell(template, member);
        assert_eq!(
            cell.cell_type, expected,
            "RotationalClosure.{member} ({identity}) must be declared `{expected}`: \
             without the annotation the pin is disarmed"
        );
        let initializer = cell
            .default_expr
            .as_ref()
            .unwrap_or_else(|| panic!("RotationalClosure.{member} has no initializer"));
        assert_eq!(
            initializer.result_type, expected,
            "RotationalClosure.{member}: {identity} must close — the initializer should \
             infer to `{expected}`"
        );
    }
}

/// Zero Error diagnostics and no `ParamDefaultTypeMismatch` of any severity.
fn assert_compiles_clean(path: &Path, module: &CompiledModule) {
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "{} should compile with no errors, got: {errors:?}",
        path.display()
    );
    let mismatches: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ParamDefaultTypeMismatch))
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} should carry no ParamDefaultTypeMismatch of any severity, got: {mismatches:?}",
        path.display()
    );
}

fn template<'m>(module: &'m CompiledModule, name: &str) -> &'m TopologyTemplate {
    module
        .templates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("template `{name}` not found"))
}

fn cell<'t>(template: &'t TopologyTemplate, member: &str) -> &'t ValueCellDecl {
    template
        .value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| panic!("{}.{member} missing", template.name))
}
