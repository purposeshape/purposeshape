//! The `ElasticOptions` decoders, one per consuming read set (PRD C1 inv 5):
//!
//! - [`ElasticOptions`]: what `solver::elastic_static` reads, the
//!   [`ShellRouteParams`], [`ExecutionParams`] and [`AdaptiveParams`];
//! - [`ShellRouteParams`] alone: what the engine's shell-extract graph wiring
//!   reads, so wiring and trampoline route the same way;
//! - [`ShellExtractOptions`]: what `shell-extract::extract` reads.
//!
//! [`ELASTIC_STATIC_HONORED_SET`] is the one statement of which params
//! `solver::elastic_static` honors and which live task owns each of the rest.
//!
//! Every declared field is read as declared, and none falls back to a value
//! restated from the `.ri`: an absent non-`Option` field is `Missing`.
//!
//! Undef policy (ruling R5 B1; PRD `dimension-checked-readers.md` decision 2
//! / row B6): every position, the options value included, is `Unresolved` on
//! `Undef`, so a trampoline fails quietly through `into_failed`.

use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};
use reify_ir::{StructureInstanceData, Value};
use reify_solver_elastic::CgSolverOptions;
use reify_solver_elastic::linear_solve::LinearSolverChoice;

use super::honored_set::declared_default_value;
use super::{
    DecodeStdlibInput, InputDecodeError, optional_field, required_bool, required_count,
    required_enum, required_field, required_positive_count, required_positive_finite_field,
    spellings_of,
};
use crate::arg_acceptance::{dimensionless_spec, length_spec};
use crate::compute_targets::shell_solve::ShellForce;

const STRUCTURE: &str = "ElasticOptions";

/// INV-PD-1's C1 declaration for `solver::elastic_static`. The shell-extract
/// node the engine wires upstream of the shell route reads
/// `shell_voxel_size` and `shell_branch_prune_ratio`; `solver::multi_case`
/// solves each `LoadCase.options` through this trampoline. The body overload
/// forces the tet route, so the `shell_*` params reach no kernel there: the
/// known limit PRD §12.2 records. `max_iter` is honored because the iterative
/// tier and the shell route read it; the linear-solve adapter warns when a
/// direct solve does not.
#[rustfmt::skip]
pub(crate) const ELASTIC_STATIC_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::elastic_static",
    structure: "ElasticOptions",
    honored: &[
        "max_iter",
        "cg_tolerance",
        "threads",
        "shell_threshold",
        "shell_voxel_size",
        "shell_branch_prune_ratio",
        "shell_force",
        "deterministic",
        "adaptive",
        "target_accuracy",
        "max_refinement_iterations",
        "max_dofs",
        "linear_solver",
    ],
    ignored: &[
        IgnoredParam { param: "mesh_size", owner: 7074 },
        IgnoredParam { param: "element_order", owner: 7075 },
        IgnoredParam { param: "target_quantity_of_interest", owner: 7457 },
        IgnoredParam { param: "force_tet", owner: 4746 },
        IgnoredParam { param: "require_hex_wedge", owner: 4746 },
    ],
    not_applicable: &[],
};

/// The `.ri` spelling of each [`ShellForce`]: the one statement of that fact.
const SHELL_FORCES: [(&str, ShellForce); 3] = [
    ("Off", ShellForce::Off),
    ("Auto", ShellForce::Auto),
    ("On", ShellForce::On),
];

const SHELL_FORCE_NAMES: [&str; SHELL_FORCES.len()] = spellings_of(&SHELL_FORCES);

/// The `.ri` spelling of each [`LinearSolverChoice`]: the one statement of
/// that fact.
const LINEAR_SOLVERS: [(&str, LinearSolverChoice); 3] = [
    ("Auto", LinearSolverChoice::Auto),
    ("Direct", LinearSolverChoice::Direct),
    ("Iterative", LinearSolverChoice::Iterative),
];

const LINEAR_SOLVER_NAMES: [&str; LINEAR_SOLVERS.len()] = spellings_of(&LINEAR_SOLVERS);

/// The two params that pick the shell or tet route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ShellRouteParams {
    pub(crate) shell_force: ShellForce,
    /// The thickness/extent ratio below which `Auto` takes the shell route.
    pub(crate) shell_threshold: f64,
}

impl DecodeStdlibInput for ShellRouteParams {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(ShellRouteParams {
            shell_force: required_enum(
                data,
                STRUCTURE,
                "shell_force",
                &SHELL_FORCES,
                &SHELL_FORCE_NAMES,
            )?,
            shell_threshold: shell_threshold(data)?,
        })
    }
}

/// The solver's execution knobs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ExecutionParams {
    /// The answer must not depend on an earlier evaluation: no warm start.
    pub(crate) deterministic: bool,
    /// Assembly threads; `None` resolves to the host CPU count.
    pub(crate) threads: Option<usize>,
}

impl ExecutionParams {
    /// The `ElasticOptions` field the thread count is read from.
    pub(crate) const THREADS_FIELD: &'static str = "threads";

    /// The mode a solve runs in when its overload declares no options to ask
    /// for one: the solver's own choice. It is not the `.ri`'s
    /// `ElasticOptions()`, and never stands in for an options value that
    /// failed to decode.
    pub(crate) const NO_REQUEST: ExecutionParams = ExecutionParams {
        deterministic: false,
        threads: None,
    };
}

impl DecodeStdlibInput for ExecutionParams {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(ExecutionParams {
            deterministic: required_bool(data, STRUCTURE, "deterministic")?,
            threads: thread_count(data)?,
        })
    }
}

/// The a-posteriori refinement gate and its budget knobs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AdaptiveParams {
    pub(crate) adaptive: bool,
    /// The relative energy-norm error target.
    pub(crate) target_accuracy: f64,
    pub(crate) max_refinement_iterations: usize,
    pub(crate) max_dofs: usize,
}

impl DecodeStdlibInput for AdaptiveParams {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        let count = |key| required_count(data, STRUCTURE, key);
        Ok(AdaptiveParams {
            adaptive: required_bool(data, STRUCTURE, "adaptive")?,
            target_accuracy: required_field(
                data,
                STRUCTURE,
                "target_accuracy",
                &dimensionless_spec(),
            )?,
            max_refinement_iterations: count("max_refinement_iterations")?,
            max_dofs: count("max_dofs")?,
        })
    }
}

/// The conjugate-gradient limits every elastic-static route solves under:
/// `max_iter`, a positive count within `u32` so a reported iteration count
/// always fits `ElasticResult.iterations`, and `cg_tolerance`, a positive
/// finite ratio. Both are refusals the CG kernel would otherwise panic on.
impl DecodeStdlibInput for CgSolverOptions {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        let max_iter: u32 =
            required_positive_count(data, STRUCTURE, ElasticOptions::MAX_ITER_FIELD)?;
        Ok(CgSolverOptions {
            tolerance: required_positive_finite_field(
                data,
                STRUCTURE,
                "cg_tolerance",
                &dimensionless_spec(),
            )?,
            max_iter: usize::try_from(max_iter).expect("a u32 count fits usize"),
        })
    }
}

/// The CG limits of the stdlib's own `ElasticOptions()`: what a solve runs
/// under when its overload declares no options to ask for others.
///
/// # Panics
/// If the stdlib's declared default does not decode, an invariant breach
/// the decoder's tests exercise.
pub(crate) fn declared_cg_solver_options() -> CgSolverOptions {
    CgSolverOptions::decode(&declared_default_value(STRUCTURE)).unwrap_or_else(|err| {
        panic!("INV: the stdlib's ElasticOptions() CG limits do not decode: {err}")
    })
}

/// The tier the stdlib's own `ElasticOptions()` asks for: what a solve runs
/// on when its overload declares no options to ask for another.
///
/// # Panics
/// As [`declared_cg_solver_options`].
pub(crate) fn declared_linear_solver() -> LinearSolverChoice {
    let declared = declared_default_value(STRUCTURE);
    ElasticOptions::decode(&declared)
        .unwrap_or_else(|err| {
            panic!("INV: the stdlib's ElasticOptions() linear_solver does not decode: {err}")
        })
        .linear_solver
}

/// The `ElasticOptions` params `solver::elastic_static` reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ElasticOptions {
    pub(crate) shell_route: ShellRouteParams,
    pub(crate) execution: ExecutionParams,
    pub(crate) adaptive: AdaptiveParams,
    pub(crate) cg: CgSolverOptions,
    pub(crate) linear_solver: LinearSolverChoice,
}

impl ElasticOptions {
    /// The `ElasticOptions` field `cg.max_iter` is read from.
    pub(crate) const MAX_ITER_FIELD: &'static str = "max_iter";
}

impl DecodeStdlibInput for ElasticOptions {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(ElasticOptions {
            shell_route: ShellRouteParams::decode_fields(data)?,
            execution: ExecutionParams::decode_fields(data)?,
            adaptive: AdaptiveParams::decode_fields(data)?,
            cg: CgSolverOptions::decode_fields(data)?,
            linear_solver: required_enum(
                data,
                STRUCTURE,
                "linear_solver",
                &LINEAR_SOLVERS,
                &LINEAR_SOLVER_NAMES,
            )?,
        })
    }
}

/// The `ElasticOptions` params `shell-extract::extract` reads, in SI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ShellExtractOptions {
    pub(crate) shell_threshold: f64,
    /// The medial-surface voxel size in metres; `None` leaves it to the
    /// extractor.
    pub(crate) shell_voxel_size: Option<f64>,
    pub(crate) shell_branch_prune_ratio: f64,
}

impl DecodeStdlibInput for ShellExtractOptions {
    const STRUCTURE: &'static str = STRUCTURE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(ShellExtractOptions {
            shell_threshold: shell_threshold(data)?,
            shell_voxel_size: optional_field(data, STRUCTURE, "shell_voxel_size", &length_spec())?,
            shell_branch_prune_ratio: required_field(
                data,
                STRUCTURE,
                "shell_branch_prune_ratio",
                &dimensionless_spec(),
            )?,
        })
    }
}

/// `ElasticOptions.shell_threshold`, a dimensionless ratio.
fn shell_threshold(data: &StructureInstanceData) -> Result<f64, InputDecodeError> {
    required_field(data, STRUCTURE, "shell_threshold", &dimensionless_spec())
}

/// `ElasticOptions.threads : Option<Int>`: absent or `none` is `None`, and a
/// pinned count of zero is refused. No `.ri` constraint declares that
/// refusal: it is this decoder's rule, where the old reader silently swapped
/// a non-positive count for the host CPU count.
fn thread_count(data: &StructureInstanceData) -> Result<Option<usize>, InputDecodeError> {
    const KEY: &str = ExecutionParams::THREADS_FIELD;
    match data.fields.get(KEY) {
        None | Some(Value::Option(None)) => Ok(None),
        Some(_) => required_positive_count(data, STRUCTURE, KEY).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, DimensionVector};
    use reify_ir::Value;
    use reify_test_support::stdlib_defaults::{
        stdlib_default_instance, with_fields, without_field,
    };

    use super::super::test_support::{assert_one_coded_error, assert_partitions_its_structure};
    use super::super::{DecodeFailure, DecodeStdlibInput, InputDecodeError};
    use super::{
        ELASTIC_STATIC_HONORED_SET, ElasticOptions, ShellExtractOptions, ShellRouteParams,
        declared_cg_solver_options, declared_linear_solver,
    };
    use crate::arg_acceptance::FieldRejection;
    use crate::compute_targets::scalar;
    use crate::compute_targets::shell_solve::ShellForce;
    use reify_solver_elastic::CgSolverOptions;
    use reify_solver_elastic::linear_solve::LinearSolverChoice;

    const INPUT: &str = "ElasticOptions";

    fn defaults() -> Value {
        stdlib_default_instance(INPUT)
    }

    fn defaults_with(key: &str, field: Value) -> Value {
        with_fields(defaults(), &[(key, field)])
    }

    fn some(value: Value) -> Value {
        Value::Option(Some(Box::new(value)))
    }

    fn at(key: &'static str, failure: DecodeFailure) -> InputDecodeError {
        InputDecodeError::new(INPUT, Some(key), failure)
    }

    fn assert_wrong_shape_at<T: std::fmt::Debug>(decoded: Result<T, InputDecodeError>, key: &str) {
        match decoded {
            Err(InputDecodeError {
                input,
                field: Some(field),
                failure: DecodeFailure::WrongShape { .. },
            }) => assert_eq!((input, field), (INPUT, key)),
            other => panic!("expected WrongShape at {INPUT}.{key}, got {other:?}"),
        }
    }

    fn assert_rejected_at<T: std::fmt::Debug>(decoded: Result<T, InputDecodeError>, key: &str) {
        let path = format!("{INPUT}.{key}");
        match decoded {
            Err(InputDecodeError {
                failure: DecodeFailure::Rejected(FieldRejection { path: got, .. }),
                ..
            }) => assert_eq!(got, path),
            other => panic!("expected Rejected at {path}, got {other:?}"),
        }
    }

    // ── (a) the ctor-built instance decodes, and a spelled field reaches it ──

    #[test]
    fn the_ctor_built_default_instance_decodes_through_every_decoder() {
        let options = defaults();
        ElasticOptions::decode(&options).expect("ElasticOptions() decodes");
        ShellRouteParams::decode(&options).expect("ElasticOptions() decodes as a shell route");
        ShellExtractOptions::decode(&options).expect("ElasticOptions() decodes for shell-extract");
    }

    #[test]
    fn a_spelled_field_is_what_the_decode_reads() {
        let options = with_fields(
            defaults(),
            &[
                ("shell_force", Value::enum_unit("ShellForce", "On")),
                ("threads", some(Value::Int(4))),
                ("deterministic", Value::Bool(true)),
                ("adaptive", Value::Bool(true)),
                ("target_accuracy", Value::Real(0.01)),
                ("max_refinement_iterations", Value::Int(3)),
                ("max_dofs", Value::Int(1234)),
                ("max_iter", Value::Int(50)),
                ("cg_tolerance", Value::Real(0.01)),
            ],
        );
        let decoded = ElasticOptions::decode(&options).expect("the spelled options decode");
        assert_eq!(
            decoded.cg,
            CgSolverOptions {
                tolerance: 0.01,
                max_iter: 50,
            }
        );
        assert_eq!(decoded.adaptive.target_accuracy, 0.01);
        assert_eq!(decoded.adaptive.max_refinement_iterations, 3);
        assert_eq!(decoded.shell_route.shell_force, ShellForce::On);
        assert_eq!(decoded.execution.threads, Some(4));
        assert!(decoded.execution.deterministic);
        assert!(decoded.adaptive.adaptive);
        assert_eq!(decoded.adaptive.max_dofs, 1234);
    }

    #[test]
    fn every_shell_force_spelling_decodes_to_its_variant() {
        for (name, force) in [
            ("Off", ShellForce::Off),
            ("Auto", ShellForce::Auto),
            ("On", ShellForce::On),
        ] {
            let decoded = ShellRouteParams::decode(&defaults_with(
                "shell_force",
                Value::enum_unit("ShellForce", name),
            ));
            assert_eq!(decoded.map(|route| route.shell_force), Ok(force), "{name}");
        }
    }

    // ── (b) an absent declared field is Missing; an absent Option is None ────

    #[test]
    fn every_absent_param_the_elastic_solve_reads_is_missing() {
        for key in [
            "shell_force",
            "shell_threshold",
            "deterministic",
            "adaptive",
            "target_accuracy",
            "max_refinement_iterations",
            "max_dofs",
            "max_iter",
            "cg_tolerance",
            "linear_solver",
        ] {
            assert_eq!(
                ElasticOptions::decode(&without_field(defaults(), key)).map(|_| ()),
                Err(at(key, DecodeFailure::Missing)),
                "{key}"
            );
        }
    }

    #[test]
    fn every_absent_param_shell_extract_reads_is_missing() {
        for key in ["shell_threshold", "shell_branch_prune_ratio"] {
            assert_eq!(
                ShellExtractOptions::decode(&without_field(defaults(), key)).map(|_| ()),
                Err(at(key, DecodeFailure::Missing)),
                "{key}"
            );
        }
    }

    #[test]
    fn an_absent_or_none_optional_param_decodes_to_none() {
        for options in [
            without_field(defaults(), "threads"),
            defaults_with("threads", Value::Option(None)),
        ] {
            assert_eq!(
                ElasticOptions::decode(&options).map(|decoded| decoded.execution.threads),
                Ok(None)
            );
        }
        for options in [
            without_field(defaults(), "shell_voxel_size"),
            defaults_with("shell_voxel_size", Value::Option(None)),
        ] {
            assert_eq!(
                ShellExtractOptions::decode(&options).map(|decoded| decoded.shell_voxel_size),
                Ok(None)
            );
        }
    }

    // ── (c) Undef is Unresolved ──────────────────────────────────────────────

    #[test]
    fn undef_options_and_an_undef_field_are_unresolved() {
        let unresolved = InputDecodeError::new(INPUT, None, DecodeFailure::Unresolved);
        assert_eq!(
            ElasticOptions::decode(&Value::Undef).map(|_| ()),
            Err(unresolved.clone())
        );
        assert_eq!(
            ShellRouteParams::decode(&Value::Undef).map(|_| ()),
            Err(unresolved.clone())
        );
        assert_eq!(
            ShellExtractOptions::decode(&Value::Undef).map(|_| ()),
            Err(unresolved)
        );
        assert_eq!(
            ElasticOptions::decode(&defaults_with("max_dofs", Value::Undef)).map(|_| ()),
            Err(at("max_dofs", DecodeFailure::Unresolved))
        );
    }

    // ── (d) shell_force is a closed set ──────────────────────────────────────

    #[test]
    fn an_unknown_shell_force_is_an_unknown_variant_naming_the_three_spellings() {
        let err = ShellRouteParams::decode(&defaults_with(
            "shell_force",
            Value::enum_unit("ShellForce", "Sideways"),
        ))
        .expect_err("Sideways is not a ShellForce");
        assert_eq!(
            err,
            at(
                "shell_force",
                DecodeFailure::UnknownVariant {
                    got: "Sideways".into(),
                    supported: &["Off", "Auto", "On"],
                }
            )
        );
        assert_wrong_shape_at(
            ShellRouteParams::decode(&defaults_with("shell_force", Value::Real(1.0))),
            "shell_force",
        );
    }

    // ── (d2) linear_solver is a closed set, Auto unless spelled ─────────────

    #[test]
    fn every_linear_solver_spelling_decodes_to_its_choice() {
        let decode =
            |options: &Value| ElasticOptions::decode(options).map(|decoded| decoded.linear_solver);
        assert_eq!(decode(&defaults()), Ok(LinearSolverChoice::Auto));
        for (name, choice) in [
            ("Auto", LinearSolverChoice::Auto),
            ("Direct", LinearSolverChoice::Direct),
            ("Iterative", LinearSolverChoice::Iterative),
        ] {
            let spelled = defaults_with("linear_solver", Value::enum_unit("LinearSolver", name));
            assert_eq!(decode(&spelled), Ok(choice), "{name}");
        }
    }

    #[test]
    fn an_unknown_linear_solver_is_an_unknown_variant_naming_the_three_spellings() {
        let err = ElasticOptions::decode(&defaults_with(
            "linear_solver",
            Value::enum_unit("LinearSolver", "Cg"),
        ))
        .expect_err("Cg is not a LinearSolver");
        assert_eq!(
            err,
            at(
                "linear_solver",
                DecodeFailure::UnknownVariant {
                    got: "Cg".into(),
                    supported: &["Auto", "Direct", "Iterative"],
                }
            )
        );
        assert_wrong_shape_at(
            ElasticOptions::decode(&defaults_with("linear_solver", Value::Real(1.0))),
            "linear_solver",
        );
    }

    #[test]
    fn the_declared_linear_solver_is_that_of_the_ctor_built_default_instance() {
        assert_eq!(
            Ok(declared_linear_solver()),
            ElasticOptions::decode(&defaults()).map(|decoded| decoded.linear_solver)
        );
    }

    // ── (e) shell_threshold reads through the dimensionless spec ────────────

    #[test]
    fn a_dimensioned_shell_threshold_is_rejected_in_the_shared_wording() {
        let options = defaults_with("shell_threshold", scalar(0.2, DimensionVector::PRESSURE));
        assert_rejected_at(ShellRouteParams::decode(&options), "shell_threshold");
        let err = ElasticOptions::decode(&options).expect_err("a pressure is no ratio");
        assert_one_coded_error(
            &err.into_failed("solver::elastic_static"),
            DiagnosticCode::DimensionedArgRejected,
            "ElasticOptions.shell_threshold",
        );
    }

    #[test]
    fn an_int_spelled_shell_threshold_reads_as_its_value() {
        assert_eq!(
            ShellRouteParams::decode(&defaults_with("shell_threshold", Value::Int(1)))
                .map(|route| route.shell_threshold),
            Ok(1.0)
        );
    }

    // ── (f) counts: what each refuses, and what each holds ──────────────────

    #[test]
    fn a_zero_thread_count_is_a_wrong_shape() {
        assert_wrong_shape_at(
            ElasticOptions::decode(&defaults_with("threads", some(Value::Int(0)))),
            "threads",
        );
    }

    #[test]
    fn a_negative_refinement_iteration_count_is_a_wrong_shape() {
        assert_wrong_shape_at(
            ElasticOptions::decode(&defaults_with("max_refinement_iterations", Value::Int(-1))),
            "max_refinement_iterations",
        );
    }

    #[test]
    fn a_dof_budget_past_u32_reads_whole() {
        let budget = i64::from(u32::MAX) + 1;
        assert_eq!(
            ElasticOptions::decode(&defaults_with("max_dofs", Value::Int(budget)))
                .map(|decoded| decoded.adaptive.max_dofs),
            Ok(usize::try_from(budget).expect("a 64-bit usize holds it"))
        );
    }

    // ── (f2) the CG limits: a positive u32 cap and a positive finite ratio ───

    #[test]
    fn a_zero_cg_cap_is_a_wrong_shape() {
        assert_wrong_shape_at(
            ElasticOptions::decode(&defaults_with("max_iter", Value::Int(0))),
            "max_iter",
        );
    }

    #[test]
    fn a_cg_cap_past_u32_is_a_wrong_shape() {
        let cap = i64::from(u32::MAX) + 1;
        assert_wrong_shape_at(
            ElasticOptions::decode(&defaults_with("max_iter", Value::Int(cap))),
            "max_iter",
        );
    }

    #[test]
    fn a_non_positive_or_nan_cg_tolerance_is_a_wrong_shape() {
        for tolerance in [0.0, -1.0, f64::NAN] {
            assert_wrong_shape_at(
                ElasticOptions::decode(&defaults_with("cg_tolerance", Value::Real(tolerance))),
                "cg_tolerance",
            );
        }
    }

    #[test]
    fn a_dimensioned_cg_tolerance_is_rejected() {
        assert_rejected_at(
            ElasticOptions::decode(&defaults_with(
                "cg_tolerance",
                scalar(0.01, DimensionVector::PRESSURE),
            )),
            "cg_tolerance",
        );
    }

    #[test]
    fn an_int_spelled_cg_tolerance_reads_as_its_value() {
        assert_eq!(
            ElasticOptions::decode(&defaults_with("cg_tolerance", Value::Int(1)))
                .map(|decoded| decoded.cg.tolerance),
            Ok(1.0)
        );
    }

    #[test]
    fn the_declared_cg_limits_are_those_of_the_ctor_built_default_instance() {
        assert_eq!(
            Ok(declared_cg_solver_options()),
            ElasticOptions::decode(&defaults()).map(|decoded| decoded.cg)
        );
    }

    // ── (g) shell_voxel_size is an optional length ───────────────────────────

    #[test]
    fn a_some_voxel_size_reads_in_metres_and_a_bare_one_is_rejected() {
        assert_eq!(
            ShellExtractOptions::decode(&defaults_with(
                "shell_voxel_size",
                some(scalar(0.002, DimensionVector::LENGTH))
            ))
            .map(|decoded| decoded.shell_voxel_size),
            Ok(Some(0.002))
        );
        assert_rejected_at(
            ShellExtractOptions::decode(&defaults_with(
                "shell_voxel_size",
                some(Value::Real(0.002)),
            )),
            "shell_voxel_size",
        );
    }

    // ── (h) a decoder reads its own read set only ────────────────────────────

    #[test]
    fn the_shell_route_decodes_without_reading_the_execution_knobs() {
        let options = defaults_with("deterministic", Value::Real(1.0));
        assert_wrong_shape_at(ElasticOptions::decode(&options), "deterministic");
        ShellRouteParams::decode(&options).expect("the route pair ignores deterministic");
    }

    #[test]
    fn the_elastic_static_declaration_partitions_elastic_options() {
        assert_partitions_its_structure(&ELASTIC_STATIC_HONORED_SET);
    }
}
