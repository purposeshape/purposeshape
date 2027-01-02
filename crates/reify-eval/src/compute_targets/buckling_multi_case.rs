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
use reify_ir::honored_set::{HonoredSetDeclaration, InapplicableParam};
use reify_ir::{OpaqueState, Value};

use super::buckling::solve_buckling_trampoline;
use super::load_cases::{LoadCaseSweep, run_load_cases};
use super::stdlib_inputs::{
    BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET, BucklingOptions, DecodeStdlibInput, LoadCaseParts,
    check_honored_set,
};
use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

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
        cancellation,
        // A case's options override is not applicable here: the sweep's
        // LoadCase declaration warns for it, and every case gets the shared
        // BucklingOptions.
        |_case_name,
         LoadCaseParts {
             loads,
             supports,
             options_override: _,
         }| {
            let mut inputs = material_and_dims.to_vec();
            inputs.extend([loads, supports, shared_options.clone()]);
            // Every case solves cold: no warm state passes between cases.
            solve_buckling_trampoline(
                &inputs,
                realization_inputs,
                &Value::Undef,
                None,
                cancellation,
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, DimensionVector, Severity};
    use reify_ir::Value;
    use reify_test_support::stdlib_defaults::{
        stdlib_default_instance, stdlib_instance, with_fields,
    };

    use super::{
        BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET, BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET, SWEEP,
        solve_buckling_multi_case_trampoline,
    };
    use crate::compute_targets::stdlib_inputs::test_support::{
        assert_one_coded_error, assert_partitions_its_structure, down, fixed_support,
        hand_built_material, named_target, point_force, point_load, steel_youngs_modulus,
    };
    use crate::compute_targets::{length, scalar, structure};
    use crate::{CancellationHandle, ComputeOutcome};

    /// The tiny column's loads: one 1 N downward point load.
    fn tiny_column_loads() -> Value {
        Value::List(vec![point_load(
            scalar(1.0, DimensionVector::FORCE),
            down(),
        )])
    }

    /// The tiny column's supports: the `z_min` face fixed.
    fn tiny_column_supports() -> Value {
        Value::List(vec![fixed_support(named_target("z_min"))])
    }

    /// The tiny column's material: steel's elastic constants.
    fn tiny_column_material() -> Value {
        hand_built_material(vec![
            ("youngs_modulus", steel_youngs_modulus()),
            ("poisson_ratio", Value::Real(0.29)),
        ])
    }

    /// A `LoadCase` named `name` with the tiny column's loads and supports,
    /// and `options` as its `options` field (absent when `None`).
    fn load_case(name: &str, options: Option<Value>) -> Value {
        let mut fields = vec![
            ("name", Value::String(name.to_string())),
            ("loads", tiny_column_loads()),
            ("supports", tiny_column_supports()),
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
        solve_buckling_multi_case_trampoline(
            &[
                tiny_column_material(),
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

    /// A kind the buckling column does not honour fails the sweep as it fails
    /// `solve_buckling`, naming the live owner.
    #[test]
    fn a_case_holding_a_point_force_fails_naming_its_owner() {
        let case = structure(
            "LoadCase",
            vec![
                ("name", Value::String("a".to_string())),
                (
                    "loads",
                    Value::List(vec![point_force(
                        [0.0005, 0.005, 0.01],
                        [0.0, 0.0, -1.0],
                        0.0,
                    )]),
                ),
                ("supports", tiny_column_supports()),
            ],
        );
        let outcome = sweep(vec![case], tiny_column_options(&[]));
        let diagnostic = assert_one_coded_error(
            &outcome,
            DiagnosticCode::FeaLoadKindUnsupported,
            "unsupported kind 'PointForce'",
        );
        assert!(
            diagnostic.message.contains("#7081"),
            "the message cites the owner: {:?}",
            diagnostic.message
        );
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

    /// A `.ri` spelling of a value off its declared default for each
    /// `BucklingOptions` param, each one a value the tiny column solves at.
    fn off_default_spelling(param: &str) -> &'static str {
        match param {
            "n_modes" => "1",
            "tol" => "0.0001",
            "max_iters" => "500",
            "element_order" => "ElementOrder.P2",
            // Past the tiny column's first mode: see a_non_default_sigma_reaches_every_case.
            "sigma" => "800000.0",
            "mode" => "\"dense\"",
            "auto_dense" => "false",
            other => panic!(
                "BucklingOptions.{other} is declared but has no off-default spelling here: add one"
            ),
        }
    }

    /// `param`'s value in `BucklingOptions(<param>: <spelling>)`, evaluated
    /// from the `.ri`, checked to depart from its declared default.
    fn off_default_value(param: &str) -> Value {
        let field = |instance: &Value| {
            let Value::StructureInstance(data) = instance else {
                panic!("BucklingOptions evaluates to a structure, got {instance:?}");
            };
            data.fields.get(&param.to_string()).cloned()
        };
        let spelling = off_default_spelling(param);
        let value = field(&stdlib_instance(&format!(
            "BucklingOptions({param}: {spelling})"
        )))
        .unwrap_or_else(|| panic!("BucklingOptions({param}: {spelling}) has no {param}"));
        assert_ne!(
            Some(&value),
            field(&stdlib_default_instance("BucklingOptions")).as_ref(),
            "{param}: {spelling} is its declared default"
        );
        value
    }

    /// The `W_BucklingOptionUnsupported` warnings of one `solve_buckling`
    /// (the trampoline every case runs) on the tiny column with `param` set
    /// off its default.
    fn solve_buckling_unsupported_warnings(param: &str) -> Vec<Diagnostic> {
        let outcome = crate::compute_targets::buckling::solve_buckling_trampoline(
            &[
                tiny_column_material(),
                length(0.001),
                length(0.01),
                length(0.01),
                tiny_column_loads(),
                tiny_column_supports(),
                tiny_column_options(&[(param, off_default_value(param))]),
            ],
            &[],
            &Value::Undef,
            None,
            &CancellationHandle::new(),
        );
        let ComputeOutcome::Completed { diagnostics, .. } = outcome else {
            panic!("solve_buckling with {param} off its default must complete, got {outcome:?}");
        };
        diagnostics
            .into_iter()
            .filter(|d| d.code == Some(DiagnosticCode::BucklingOptionUnsupported))
            .collect()
    }

    /// Every case forwards the shared `BucklingOptions` verbatim to
    /// `solve_buckling`, so this sweep's declaration must say what that
    /// trampoline does: each ignored param, set off its default, draws a
    /// `W_BucklingOptionUnsupported` naming it there, and no honored one
    /// draws any. A change that honors an ignored param in `solve_buckling`
    /// fails this test until the declaration moves the param to `honored`.
    #[test]
    fn the_buckling_options_declaration_matches_what_solve_buckling_honors() {
        let decl = &BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET;
        assert!(decl.not_applicable.is_empty(), "{:?}", decl.not_applicable);
        for ignored in decl.ignored {
            let param = ignored.param;
            let warnings = solve_buckling_unsupported_warnings(param);
            let [warning] = warnings.as_slice() else {
                panic!(
                    "{param} is declared ignored: solve_buckling must warn once that it is \
                     unsupported, got {warnings:?}"
                );
            };
            let path = format!("BucklingOptions.{param}");
            assert!(
                warning.message.contains(&path),
                "{path}: {:?}",
                warning.message
            );
        }
        for &param in decl.honored {
            let warnings = solve_buckling_unsupported_warnings(param);
            assert!(
                warnings.is_empty(),
                "{param} is declared honored, but solve_buckling warns it is unsupported: \
                 {warnings:?}"
            );
        }
    }
}
