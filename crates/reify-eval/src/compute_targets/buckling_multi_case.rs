//! Trampoline for `solver::buckling_multi_case` — the
//! `fn solve_buckling_load_cases` @optimized target (PRD §13 task η,
//! docs/prds/v0_5/buckling-eigensolver.md §7).
//!
//! # Contract
//!
//! Receives the 6 `value_inputs` matching the `fn solve_buckling_load_cases`
//! signature:
//!
//! ```text
//! [0] material : ElasticMaterial   (Value::StructureInstance)
//! [1] length   : Length            (Value::Scalar { dimension: LENGTH })
//! [2] width    : Length            (Value::Scalar { dimension: LENGTH })
//! [3] height   : Length            (Value::Scalar { dimension: LENGTH })
//! [4] cases    : List<LoadCase>    (Value::List of LoadCase StructureInstances)
//! [5] options  : BucklingOptions   (Value::StructureInstance — shared default)
//! ```
//!
//! Arity < 6 → `Failed`, and so are shared options that do not decode or
//! that break `BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET`. Otherwise
//! `load_cases::run_load_cases` sweeps the cases through
//! `buckling::solve_buckling_trampoline` and owns the shared contract:
//! LoadCase extraction and its check against
//! `BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET`, error propagation and the
//! `Value::Map{"cases" -> Value::Map<String, BucklingResult>}` result consumed by
//! `extract_cases_map`, `worst_buckling_case` and `envelope_critical_load` in
//! `crates/reify-stdlib/src/fea.rs`.
//!
//! Each case is dispatched as
//! `[material, length, width, height, loads, supports, shared_options]`: the
//! shared `BucklingOptions` (`value_inputs[5]`) govern every case. A case that
//! sets `LoadCase.options` (an `ElasticOptions`, which no buckling solve reads)
//! gets a `W_PARAM_NOT_APPLICABLE` warning
//! (`BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET`). A `BucklingOptions` param
//! that `BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET` lists as ignored, set off
//! its default, fails the sweep with `E_PARAM_NOT_HONORED` before any case
//! solves.

use reify_core::Diagnostic;
use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam, InapplicableParam};
use reify_ir::{OpaqueState, Value};

use super::load_cases::{LoadCaseParts, LoadCaseSweep, run_load_cases};
use super::stdlib_inputs::{BucklingOptions, DecodeStdlibInput, check_honored_set};
use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

/// INV-PD-1's C1 declaration of what `solver::buckling_multi_case` does with
/// its shared `BucklingOptions`: every case forwards them to
/// `solver::buckling`, whose kernel reads the honored params (the `sigma`
/// shift was introduced by #7260). Enforced once, before any case solves.
#[rustfmt::skip]
pub(crate) const BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::buckling_multi_case",
    structure: "BucklingOptions",
    honored: &[
        "n_modes",
        "tol",
        "max_iters",
        "element_order",
        "sigma",
    ],
    ignored: &[
        IgnoredParam { param: "mode", owner: 7179 },
        IgnoredParam { param: "auto_dense", owner: 7179 },
    ],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration of what `solver::buckling_multi_case` does with
/// each `LoadCase` param: a case's `options` is an `ElasticOptions`, which no
/// buckling solve reads.
#[rustfmt::skip]
pub(crate) const BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::buckling_multi_case",
    structure: "LoadCase",
    honored: &[
        "name",
        "loads",
        "supports",
    ],
    ignored: &[],
    not_applicable: &[
        InapplicableParam { param: "options", reason: "it holds ElasticOptions, the static solve's knobs, while a buckling solve is configured only by the shared BucklingOptions argument of solve_buckling_load_cases, which governs every case" },
    ],
};

const SWEEP: LoadCaseSweep = LoadCaseSweep {
    label: "solve_buckling_load_cases (solver::buckling_multi_case)",
    empty_cases_message: "Multi-load-case buckling analysis requires at least one LoadCase. \
                          Use solve_buckling for single-case analysis.",
    solve_case: super::buckling::solve_buckling_trampoline,
    load_case_honored_set: &BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET,
};

/// Trampoline for `solver::buckling_multi_case`.
///
/// Checks the shared `BucklingOptions` (`value_inputs[5]`) against
/// `BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET`, then sweeps the runtime
/// `List<LoadCase>` in `value_inputs[4]` through the `buckling` trampoline with
/// those options, and collects the per-case `Completed.result` into a
/// `Value::Map{"cases"→Map}` matching the `MultiCaseBucklingResult` runtime
/// shape.
///
/// See module-level docs for the full contract.
pub fn solve_buckling_multi_case_trampoline(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    _prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    if value_inputs.len() < 6 {
        return ComputeOutcome::Failed {
            diagnostics: vec![Diagnostic::error(format!(
                "{}: expected 6 value_inputs, got {} — possible arity mismatch at dispatch site",
                SWEEP.label,
                value_inputs.len()
            ))],
            structured_detail: vec![],
        };
    }

    let material_and_dims = &value_inputs[0..4];
    let shared_options = &value_inputs[5];
    // Decode first, so a malformed option is reported as malformed rather
    // than as not honored; each case still receives the raw value.
    if let Err(err) = BucklingOptions::decode(shared_options) {
        return err.into_failed(SWEEP.label);
    }
    let pre_sweep =
        match check_honored_set(shared_options, &BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET) {
            Ok(warnings) => warnings,
            Err(err) => return err.into_failed(SWEEP.label),
        };
    run_load_cases(
        &SWEEP,
        &value_inputs[4],
        pre_sweep,
        // A case's options override is not applicable here: the sweep's
        // LoadCase declaration warns for it, and every case gets the shared
        // BucklingOptions.
        |LoadCaseParts {
             loads,
             supports,
             options_override: _,
         }| {
            let mut inputs = material_and_dims.to_vec();
            inputs.extend([loads, supports, shared_options.clone()]);
            inputs
        },
        realization_inputs,
        cancellation,
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, DimensionVector, Severity};
    use reify_ir::Value;
    use reify_test_support::stdlib_defaults::{stdlib_default_instance, with_fields};

    use super::{
        BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET, BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET, SWEEP,
        solve_buckling_multi_case_trampoline,
    };
    use crate::compute_targets::stdlib_inputs::test_support::{
        assert_one_coded_error, assert_partitions_its_structure, down, fixed_support,
        hand_built_material, named_target, point_load, steel_youngs_modulus,
    };
    use crate::compute_targets::{length, scalar, structure};
    use crate::{CancellationHandle, ComputeOutcome};

    /// A `LoadCase` named `name`: a 1 N downward point load with the `z_min`
    /// face fixed, and `options` as its `options` field (absent when `None`).
    fn load_case(name: &str, options: Option<Value>) -> Value {
        let mut fields = vec![
            ("name", Value::String(name.to_string())),
            (
                "loads",
                Value::List(vec![point_load(
                    scalar(1.0, DimensionVector::FORCE),
                    down(),
                )]),
            ),
            (
                "supports",
                Value::List(vec![fixed_support(named_target("z_min"))]),
            ),
        ];
        fields.extend(options.map(|options| ("options", options)));
        structure("LoadCase", fields)
    }

    /// `BucklingOptions()` evaluated from the `.ri` with the tiny column's
    /// solve knobs (one mode, the eigensolve limits of
    /// `buckling_option_unsupported.rs`), then `overrides`.
    fn tiny_column_options(overrides: &[(&str, Value)]) -> Value {
        let harness = with_fields(
            stdlib_default_instance("BucklingOptions"),
            &[
                ("n_modes", Value::Int(1)),
                ("tol", Value::Real(1e-4)),
                ("max_iters", Value::Int(500)),
            ],
        );
        with_fields(harness, overrides)
    }

    /// The trampoline's outcome for `cases` on the tiny debug-fast column of
    /// `buckling_option_unsupported.rs` (1 × 10 × 10 mm), every case solved
    /// with the shared `buckling_options`.
    fn sweep(cases: Vec<Value>, buckling_options: Value) -> ComputeOutcome {
        let material = hand_built_material(vec![
            ("youngs_modulus", steel_youngs_modulus()),
            ("poisson_ratio", Value::Real(0.29)),
        ]);
        solve_buckling_multi_case_trampoline(
            &[
                material,
                length(0.001),
                length(0.01),
                length(0.01),
                Value::List(cases),
                buckling_options,
            ],
            &[],
            &Value::Undef,
            None,
            &CancellationHandle::new(),
        )
    }

    /// The case names of a Completed sweep, and its diagnostics.
    fn expect_completed(outcome: ComputeOutcome) -> (Vec<String>, Vec<Diagnostic>) {
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        let Value::Map(outer) = &result else {
            panic!("expected a Map result, got {result:?}");
        };
        let Some(Value::Map(cases)) = outer.get(&Value::String("cases".to_string())) else {
            panic!("expected a \"cases\" Map, got {result:?}");
        };
        let names = cases
            .keys()
            .map(|name| match name {
                Value::String(name) => name.clone(),
                other => panic!("case names are strings, got {other:?}"),
            })
            .collect();
        (names, diagnostics)
    }

    fn with_code(diagnostics: &[Diagnostic], code: DiagnosticCode) -> Vec<&Diagnostic> {
        diagnostics
            .iter()
            .filter(|d| d.code == Some(code))
            .collect()
    }

    #[test]
    fn a_case_with_options_completes_with_one_not_applicable_warning() {
        // A default ElasticOptions() still departs from LoadCase.options'
        // declared default `none`.
        let elastic_options =
            Value::Option(Some(Box::new(stdlib_default_instance("ElasticOptions"))));
        let outcome = sweep(
            vec![
                load_case("with", Some(elastic_options)),
                load_case("without", Some(Value::Option(None))),
            ],
            tiny_column_options(&[]),
        );

        let (names, diagnostics) = expect_completed(outcome);
        assert_eq!(names, ["with", "without"]);
        let not_applicable = with_code(&diagnostics, DiagnosticCode::ParamNotApplicable);
        let [warning] = not_applicable.as_slice() else {
            panic!("expected one not-applicable warning, got {diagnostics:?}");
        };
        assert_eq!(warning.severity, Severity::Warning, "{warning:?}");
        for needle in [
            "W_PARAM_NOT_APPLICABLE",
            "LoadCase.options",
            "solver::buckling_multi_case",
            "ElasticOptions",
            "BucklingOptions",
            "(in LoadCase \"with\")",
        ] {
            assert!(
                warning.message.contains(needle),
                "{needle:?}: {:?}",
                warning.message
            );
        }
    }

    #[test]
    fn cases_without_options_are_silent() {
        let outcome = sweep(
            vec![
                load_case("absent", None),
                load_case("none", Some(Value::Option(None))),
            ],
            tiny_column_options(&[]),
        );

        let (names, diagnostics) = expect_completed(outcome);
        assert_eq!(names, ["absent", "none"]);
        let not_applicable = with_code(&diagnostics, DiagnosticCode::ParamNotApplicable);
        assert!(not_applicable.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn the_load_case_declaration_partitions_load_case() {
        assert_partitions_its_structure(&BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET);
    }

    #[test]
    fn an_unhonored_buckling_option_off_its_default_fails_before_any_case_solves() {
        for (param, value, owner) in [
            ("mode", Value::String("dense".to_string()), 7179),
            ("auto_dense", Value::Bool(false), 7179),
        ] {
            let outcome = sweep(
                vec![load_case("a", None), load_case("b", None)],
                tiny_column_options(&[(param, value)]),
            );

            // Exactly one diagnostic: no case solved, or its own diagnostics
            // would be carried too.
            let diagnostic = assert_one_coded_error(
                &outcome,
                DiagnosticCode::ParamNotHonored,
                &format!("BucklingOptions.{param}"),
            );
            for needle in [
                "E_PARAM_NOT_HONORED".to_string(),
                "solver::buckling_multi_case".to_string(),
                format!("#{owner}"),
            ] {
                assert!(
                    diagnostic.message.contains(&needle),
                    "{param}: {needle:?}: {:?}",
                    diagnostic.message
                );
            }
        }
    }

    #[test]
    fn a_non_default_sigma_reaches_every_case() {
        // tiny_column_inputs_at_sigma in buckling.rs: sigma = 800000 lies
        // past this column's first mode, so each solve skips it and warns.
        let outcome = sweep(
            vec![load_case("a", None), load_case("b", None)],
            tiny_column_options(&[("sigma", Value::Real(800000.0))]),
        );

        let (names, diagnostics) = expect_completed(outcome);
        assert_eq!(names, ["a", "b"]);
        let not_honored = with_code(&diagnostics, DiagnosticCode::ParamNotHonored);
        assert!(not_honored.is_empty(), "{diagnostics:?}");
        let windows = with_code(&diagnostics, DiagnosticCode::ShiftSkippedModes);
        assert_eq!(
            windows.len(),
            2,
            "one shift window warning per case: {diagnostics:?}"
        );
        assert!(
            windows.iter().all(|d| d.severity == Severity::Warning),
            "{windows:?}"
        );
    }

    #[test]
    fn a_malformed_buckling_option_is_malformed_not_unhonored() {
        let outcome = sweep(
            vec![load_case("a", None)],
            tiny_column_options(&[("mode", Value::String("bogus".to_string()))]),
        );

        let diagnostic = assert_one_coded_error(
            &outcome,
            DiagnosticCode::ComputeInputMalformed,
            "BucklingOptions.mode",
        );
        assert!(
            diagnostic.message.starts_with(SWEEP.label),
            "the sweep refuses it before any case solves: {:?}",
            diagnostic.message
        );
    }

    #[test]
    fn the_buckling_options_declaration_partitions_buckling_options() {
        assert_partitions_its_structure(&BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET);
    }
}
