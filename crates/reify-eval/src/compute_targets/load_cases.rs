//! Runs a single-case trampoline over a `List<LoadCase>`, checking each case
//! against the sweep's `LoadCase` declaration (INV-PD-1) before it solves, and
//! gathers the per-case outcomes into one multi-case outcome.
//!
//! `CaseResults::completed` is the one site that builds the
//! `Value::Map{"cases" -> Map}` result; S15 τ (#9291) replaces it there.

use std::collections::BTreeMap;

use reify_core::Diagnostic;
use reify_ir::Value;
use reify_ir::honored_set::HonoredSetDeclaration;

use super::stdlib_inputs::check_honored_set;
use crate::{
    CancellationHandle, ComputeFn, ComputeOutcome, RealizationReadHandle, StructuredComputeDetail,
};

/// What distinguishes one multi-case target: the prefix of its diagnostics,
/// its empty-cases message, the single-case trampoline it sweeps and what it
/// does with each `LoadCase` param.
pub(super) struct LoadCaseSweep {
    pub(super) label: &'static str,
    pub(super) empty_cases_message: &'static str,
    pub(super) solve_case: ComputeFn,
    /// What this sweep's trampoline does with each `LoadCase` param (INV-PD-1
    /// C1).
    pub(super) load_case_honored_set: &'static HonoredSetDeclaration,
}

/// The fields of one `LoadCase` that its single-case inputs are built from.
pub(super) struct LoadCaseParts {
    pub(super) loads: Value,
    pub(super) supports: Value,
    /// `Some(x)` iff the case's `options` field is `Option(Some(x))`.
    pub(super) options_override: Option<Value>,
}

/// Solves every case of `cases_val` with `sweep.solve_case`, in order, each on
/// the inputs `per_case_inputs` builds from it and on the shared
/// `realization_inputs`. Every sub-solve is cold: cross-case warm-state reuse
/// is task 4152.
///
/// Before a case solves, it is checked against
/// `sweep.load_case_honored_set`: a not-applicable param set off its default
/// warns, and an ignored one so set fails the sweep at that case. Either
/// diagnostic names the case it was raised for.
///
/// `pre_sweep_diagnostics` were raised before the sweep; every outcome it
/// reaches carries them first.
///
/// Returns `Completed` with every case's result keyed by its name (a
/// duplicate name keeps the later result and warns), or `Cancelled` as soon as
/// cancellation is observed. Any other outcome is `Failed`, and a `Failed`
/// reached after the first case carries the diagnostics and structured detail
/// of every case checked or solved before it.
pub(super) fn run_load_cases(
    sweep: &LoadCaseSweep,
    cases_val: &Value,
    pre_sweep_diagnostics: Vec<Diagnostic>,
    per_case_inputs: impl Fn(LoadCaseParts) -> Vec<Value>,
    realization_inputs: &[RealizationReadHandle],
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let mut results = CaseResults {
        diagnostics: pre_sweep_diagnostics,
        ..CaseResults::default()
    };
    let cases = match non_empty_cases(sweep, cases_val) {
        Ok(cases) => cases,
        Err(diagnostic) => return results.failed(vec![diagnostic], vec![]),
    };
    for case_val in cases {
        if cancellation.is_cancelled() {
            return ComputeOutcome::Cancelled;
        }
        let (name, parts) = match parse_load_case(sweep.label, case_val) {
            Ok(parsed) => parsed,
            Err(diagnostic) => return results.failed(vec![diagnostic], vec![]),
        };
        match check_honored_set(case_val, sweep.load_case_honored_set) {
            Ok(warnings) => results.warn(in_case(&name, warnings)),
            Err(err) => {
                let diagnostics = in_case(&name, err.to_diagnostic(sweep.label));
                return results.failed(diagnostics, vec![]);
            }
        }
        let inputs = per_case_inputs(parts);
        match (sweep.solve_case)(
            &inputs,
            realization_inputs,
            &Value::Undef,
            None,
            cancellation,
        ) {
            ComputeOutcome::Completed {
                result,
                new_warm_state: _,
                cost_per_byte: _,
                diagnostics,
                structured_detail,
            } => results.record(sweep.label, name, result, diagnostics, structured_detail),
            ComputeOutcome::Cancelled => return ComputeOutcome::Cancelled,
            ComputeOutcome::Failed {
                diagnostics,
                structured_detail,
            } => {
                return results.failed(diagnostics, structured_detail);
            }
        }
    }
    results.completed()
}

fn non_empty_cases<'a>(
    sweep: &LoadCaseSweep,
    cases_val: &'a Value,
) -> Result<&'a [Value], Diagnostic> {
    match cases_val {
        Value::List(cases) if cases.is_empty() => Err(Diagnostic::error(sweep.empty_cases_message)),
        Value::List(cases) => Ok(cases),
        other => Err(Diagnostic::error(format!(
            "{}: cases argument must be Value::List, got {:?}",
            sweep.label,
            std::mem::discriminant(other)
        ))),
    }
}

/// `diagnostics` located in the `LoadCase` named `name`: each keeps its code,
/// severity and wording, and its message gains ` (in LoadCase "<name>")` at
/// the end, so the shared honored-set wording still opens it.
fn in_case(name: &str, diagnostics: impl IntoIterator<Item = Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            diagnostic.message = format!("{} (in LoadCase \"{name}\")", diagnostic.message);
            diagnostic
        })
        .collect()
}

/// The `name` and [`LoadCaseParts`] of one `LoadCase` value.
fn parse_load_case(label: &str, case_val: &Value) -> Result<(String, LoadCaseParts), Diagnostic> {
    let Value::StructureInstance(data) = case_val else {
        return Err(Diagnostic::error(format!(
            "{label}: each case must be a LoadCase Value::StructureInstance, got {:?}",
            std::mem::discriminant(case_val)
        )));
    };
    let field = |field_name: &str| data.fields.get(&field_name.to_string());
    let name = match field("name") {
        Some(Value::String(name)) => name.clone(),
        other => {
            return Err(Diagnostic::error(format!(
                "{label}: LoadCase.name must be Value::String, got {:?}",
                other.map(std::mem::discriminant)
            )));
        }
    };
    let required = |field_name: &str| {
        field(field_name).cloned().ok_or_else(|| {
            Diagnostic::error(format!(
                "{label}: LoadCase \"{name}\" is missing the \"{field_name}\" field"
            ))
        })
    };
    let parts = LoadCaseParts {
        loads: required("loads")?,
        supports: required("supports")?,
        options_override: match field("options") {
            Some(Value::Option(Some(options))) => Some((**options).clone()),
            _ => None,
        },
    };
    Ok((name, parts))
}

/// What the cases solved so far have produced.
#[derive(Default)]
struct CaseResults {
    cases: BTreeMap<Value, Value>,
    diagnostics: Vec<Diagnostic>,
    structured_detail: Vec<StructuredComputeDetail>,
}

impl CaseResults {
    /// Carries `warnings` on whatever outcome the sweep reaches.
    fn warn(&mut self, warnings: Vec<Diagnostic>) {
        self.diagnostics.extend(warnings);
    }

    fn record(
        &mut self,
        label: &str,
        name: String,
        result: Value,
        diagnostics: Vec<Diagnostic>,
        structured_detail: Vec<StructuredComputeDetail>,
    ) {
        self.diagnostics.extend(diagnostics);
        self.structured_detail.extend(structured_detail);
        if self
            .cases
            .insert(Value::String(name.clone()), result)
            .is_some()
        {
            self.diagnostics.push(Diagnostic::warning(format!(
                "{label}: duplicate LoadCase name \"{name}\" — the earlier result for this case \
                 is overwritten; this is almost certainly a user error"
            )));
        }
    }

    fn failed(
        mut self,
        diagnostics: Vec<Diagnostic>,
        structured_detail: Vec<StructuredComputeDetail>,
    ) -> ComputeOutcome {
        self.diagnostics.extend(diagnostics);
        self.structured_detail.extend(structured_detail);
        ComputeOutcome::Failed {
            diagnostics: self.diagnostics,
            structured_detail: self.structured_detail,
        }
    }

    fn completed(self) -> ComputeOutcome {
        let cases = BTreeMap::from([(Value::String("cases".to_string()), Value::Map(self.cases))]);
        ComputeOutcome::Completed {
            result: Value::Map(cases),
            new_warm_state: None,
            cost_per_byte: None,
            diagnostics: self.diagnostics,
            structured_detail: self.structured_detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use reify_compute_contract::{ElementId, FeaDetail};
    use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan};
    use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam, InapplicableParam};
    use reify_ir::{OpaqueState, PersistentMap, StructureInstanceData, StructureTypeId, Value};

    use super::{LoadCaseParts, LoadCaseSweep, run_load_cases};
    use crate::{
        CancellationHandle, ComputeOutcome, RealizationReadHandle, StructuredComputeDetail,
    };

    /// Completes `Int(n)` loads with one warning and one `ProblemElements [n]`
    /// detail; fails anything else with one error and `ProblemElements [99]`.
    fn stub_solve_case(
        value_inputs: &[Value],
        _realization_inputs: &[RealizationReadHandle],
        _options: &Value,
        _prior_warm_state: Option<&OpaqueState>,
        _cancellation: &CancellationHandle,
    ) -> ComputeOutcome {
        match &value_inputs[0] {
            Value::Int(n) => ComputeOutcome::Completed {
                result: Value::Int(*n),
                new_warm_state: None,
                cost_per_byte: None,
                diagnostics: vec![Diagnostic::warning(format!("case {n}"))],
                structured_detail: vec![problem(
                    u32::try_from(*n).expect("stub load cases are small non-negative ints"),
                )],
            },
            _ => ComputeOutcome::Failed {
                diagnostics: vec![Diagnostic::error("stub failure")],
                structured_detail: vec![problem(99)],
            },
        }
    }

    /// The stub's `LoadCase` declaration: `options` has no effect on it.
    #[rustfmt::skip]
    const STUB_LOAD_CASE: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "test::load_cases_stub",
        structure: "LoadCase",
        honored: &[
            "name",
            "loads",
            "supports",
        ],
        ignored: &[],
        not_applicable: &[
            InapplicableParam { param: "options", reason: "test reason" },
        ],
    };

    const SWEEP: LoadCaseSweep = LoadCaseSweep {
        label: "test_fn (solver::test)",
        empty_cases_message: "test_fn needs at least one LoadCase.",
        solve_case: stub_solve_case,
        load_case_honored_set: &STUB_LOAD_CASE,
    };

    /// The stub's `LoadCase` declaration with `options` ignored instead,
    /// honoring it owned by a made-up task.
    #[rustfmt::skip]
    const STUB_LOAD_CASE_IGNORING_OPTIONS: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "test::load_cases_stub",
        structure: "LoadCase",
        honored: &[
            "name",
            "loads",
            "supports",
        ],
        ignored: &[
            IgnoredParam { param: "options", owner: 1234 },
        ],
        not_applicable: &[],
    };

    const SWEEP_IGNORING_OPTIONS: LoadCaseSweep = LoadCaseSweep {
        load_case_honored_set: &STUB_LOAD_CASE_IGNORING_OPTIONS,
        ..SWEEP
    };

    fn problem(id: u32) -> StructuredComputeDetail {
        StructuredComputeDetail::Fea(FeaDetail::ProblemElements {
            ids: vec![ElementId(id)],
        })
    }

    /// A `LoadCase` whose `name` field is `name`, with empty supports,
    /// built at `span` when one is given.
    fn load_case_value(
        name: Value,
        loads: Option<Value>,
        options: Option<Value>,
        span: Option<SourceSpan>,
    ) -> Value {
        let mut fields: PersistentMap<String, Value> = [
            ("name".to_string(), name),
            ("supports".to_string(), Value::List(vec![])),
        ]
        .into_iter()
        .collect();
        if let Some(loads) = loads {
            fields.insert("loads".to_string(), loads);
        }
        if let Some(options) = options {
            fields.insert("options".to_string(), options);
        }
        let data = StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "LoadCase".to_string(),
            version: 1,
            fields,
        };
        Value::StructureInstance(Box::new(data.with_source_span(span)))
    }

    fn load_case_with(name: &str, loads: Option<Value>, options: Option<Value>) -> Value {
        load_case_value(Value::String(name.to_string()), loads, options, None)
    }

    fn load_case(name: &str, loads: Option<Value>) -> Value {
        load_case_with(name, loads, None)
    }

    fn run(cases: &Value) -> ComputeOutcome {
        run_load_cases(
            &SWEEP,
            cases,
            Vec::new(),
            |parts: LoadCaseParts| vec![parts.loads, parts.supports],
            &[],
            &CancellationHandle::new(),
        )
    }

    fn summary(diagnostics: &[Diagnostic]) -> Vec<(Severity, String)> {
        diagnostics
            .iter()
            .map(|d| (d.severity, d.message.clone()))
            .collect()
    }

    fn warning(message: &str) -> (Severity, String) {
        (Severity::Warning, message.to_string())
    }

    fn error(message: &str) -> (Severity, String) {
        (Severity::Error, message.to_string())
    }

    fn cases_map(entries: &[(&str, Value)]) -> Value {
        let inner: BTreeMap<Value, Value> = entries
            .iter()
            .map(|(name, value)| (Value::String(name.to_string()), value.clone()))
            .collect();
        Value::Map(
            [(Value::String("cases".to_string()), Value::Map(inner))]
                .into_iter()
                .collect(),
        )
    }

    fn expect_completed(
        outcome: ComputeOutcome,
    ) -> (Value, Vec<Diagnostic>, Vec<StructuredComputeDetail>) {
        match outcome {
            ComputeOutcome::Completed {
                result,
                diagnostics,
                structured_detail,
                ..
            } => (result, diagnostics, structured_detail),
            other => panic!("expected Completed, got {other:?}"),
        }
    }

    fn expect_failed(outcome: ComputeOutcome) -> (Vec<Diagnostic>, Vec<StructuredComputeDetail>) {
        match outcome {
            ComputeOutcome::Failed {
                diagnostics,
                structured_detail,
            } => (diagnostics, structured_detail),
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    #[test]
    fn completed_carries_every_case_detail_in_case_order() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case("b", Some(Value::Int(2))),
        ]);

        let (result, diagnostics, structured_detail) = expect_completed(run(&cases));

        assert_eq!(
            summary(&diagnostics),
            vec![warning("case 1"), warning("case 2")]
        );
        assert_eq!(structured_detail, vec![problem(1), problem(2)]);
        assert_eq!(
            result,
            cases_map(&[("a", Value::Int(1)), ("b", Value::Int(2))])
        );
    }

    #[test]
    fn failing_case_carries_the_earlier_case_detail_and_its_own() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case("b", Some(Value::Real(0.0))),
        ]);

        let (diagnostics, structured_detail) = expect_failed(run(&cases));

        assert_eq!(
            summary(&diagnostics),
            vec![warning("case 1"), error("stub failure")]
        );
        assert_eq!(structured_detail, vec![problem(1), problem(99)]);
    }

    #[test]
    fn malformed_case_after_a_completed_case_keeps_what_was_accumulated() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case("b", None),
        ]);

        let (diagnostics, structured_detail) = expect_failed(run(&cases));

        let [case_a, missing] = diagnostics.as_slice() else {
            panic!("expected case a's warning then one error, got {diagnostics:?}");
        };
        assert_eq!(
            summary(std::slice::from_ref(case_a)),
            vec![warning("case 1")]
        );
        assert_one_malformed_input_error(std::slice::from_ref(missing));
        assert!(
            missing.message.contains("LoadCase.loads"),
            "{:?}",
            missing.message
        );
        assert!(
            missing.message.ends_with("(in LoadCase \"b\")"),
            "names case b: {:?}",
            missing.message
        );
        assert_eq!(structured_detail, vec![problem(1)]);
    }

    /// `diagnostics` is one Error coded `ComputeInputMalformed`, opened by
    /// the sweep's label, whose message renders no `std::mem::discriminant`.
    fn assert_one_malformed_input_error(diagnostics: &[Diagnostic]) {
        let [error] = diagnostics else {
            panic!("expected one error, got {diagnostics:?}");
        };
        assert_eq!(error.severity, Severity::Error, "{error:?}");
        assert_eq!(
            error.code,
            Some(DiagnosticCode::ComputeInputMalformed),
            "{error:?}"
        );
        assert!(
            error.message.starts_with("test_fn (solver::test): "),
            "{:?}",
            error.message
        );
        assert!(
            !error.message.contains("Discriminant"),
            "{:?}",
            error.message
        );
    }

    #[test]
    fn an_unresolved_cases_list_fails_quietly() {
        let (diagnostics, structured_detail) = expect_failed(run(&Value::Undef));

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(structured_detail.is_empty(), "{structured_detail:?}");
    }

    #[test]
    fn an_unresolved_case_fails_quietly_keeping_what_was_accumulated() {
        let cases = Value::List(vec![load_case("a", Some(Value::Int(1))), Value::Undef]);

        let (diagnostics, structured_detail) = expect_failed(run(&cases));

        assert_eq!(summary(&diagnostics), vec![warning("case 1")]);
        assert_eq!(structured_detail, vec![problem(1)]);
    }

    #[test]
    fn an_unresolved_case_name_fails_quietly_keeping_what_was_accumulated() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case_value(Value::Undef, Some(Value::Int(2)), None, None),
        ]);

        let (diagnostics, structured_detail) = expect_failed(run(&cases));

        assert_eq!(summary(&diagnostics), vec![warning("case 1")]);
        assert_eq!(structured_detail, vec![problem(1)]);
    }

    #[test]
    fn a_case_that_is_not_a_structure_is_one_malformed_input_error() {
        let (diagnostics, structured_detail) =
            expect_failed(run(&Value::List(vec![Value::Int(3)])));

        assert_one_malformed_input_error(&diagnostics);
        assert!(structured_detail.is_empty(), "{structured_detail:?}");
    }

    #[test]
    fn a_case_name_that_is_not_a_string_is_one_malformed_input_error() {
        let cases = Value::List(vec![load_case_value(
            Value::Int(1),
            Some(Value::Int(1)),
            None,
            None,
        )]);

        let (diagnostics, structured_detail) = expect_failed(run(&cases));

        assert_one_malformed_input_error(&diagnostics);
        assert!(structured_detail.is_empty(), "{structured_detail:?}");
    }

    #[test]
    fn duplicate_name_keeps_the_later_result_and_both_details() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case("a", Some(Value::Int(2))),
        ]);

        let (result, diagnostics, structured_detail) = expect_completed(run(&cases));

        assert_eq!(
            summary(&diagnostics),
            vec![
                warning("case 1"),
                warning("case 2"),
                warning(
                    "test_fn (solver::test): duplicate LoadCase name \"a\" — the earlier \
                     result for this case is overwritten; this is almost certainly a user error"
                ),
            ]
        );
        assert_eq!(structured_detail, vec![problem(1), problem(2)]);
        assert_eq!(result, cases_map(&[("a", Value::Int(2))]));
    }

    #[test]
    fn cancelled_before_a_case_returns_cancelled() {
        let cancellation = CancellationHandle::new();
        cancellation.cancel();
        let cases = Value::List(vec![load_case("a", Some(Value::Int(1)))]);

        let outcome = run_load_cases(
            &SWEEP,
            &cases,
            Vec::new(),
            |parts: LoadCaseParts| vec![parts.loads, parts.supports],
            &[],
            &cancellation,
        );

        assert!(
            matches!(outcome, ComputeOutcome::Cancelled),
            "got {outcome:?}"
        );
    }

    #[test]
    fn non_list_and_empty_cases_fail_without_detail() {
        let (diagnostics, structured_detail) = expect_failed(run(&Value::Int(0)));
        assert_one_malformed_input_error(&diagnostics);
        assert!(structured_detail.is_empty());

        let (diagnostics, structured_detail) = expect_failed(run(&Value::List(vec![])));
        assert_eq!(
            summary(&diagnostics),
            vec![error(SWEEP.empty_cases_message)]
        );
        assert_eq!(
            diagnostics[0].code,
            Some(DiagnosticCode::MultiLoadEmptyCases),
            "{:?}",
            diagnostics[0]
        );
        assert!(structured_detail.is_empty());
    }

    #[test]
    fn options_override_is_the_inner_value_of_a_some_options_field_only() {
        let cases = Value::List(vec![
            load_case_with(
                "some",
                Some(Value::Int(1)),
                Some(Value::Option(Some(Box::new(Value::Int(7))))),
            ),
            load_case_with("none", Some(Value::Int(2)), Some(Value::Option(None))),
            load_case_with("absent", Some(Value::Int(3)), None),
        ]);
        let seen: RefCell<Vec<Option<Value>>> = RefCell::new(Vec::new());

        let outcome = run_load_cases(
            &SWEEP,
            &cases,
            Vec::new(),
            |parts: LoadCaseParts| {
                seen.borrow_mut().push(parts.options_override.clone());
                vec![parts.loads, parts.supports]
            },
            &[],
            &CancellationHandle::new(),
        );

        expect_completed(outcome);
        assert_eq!(seen.into_inner(), vec![Some(Value::Int(7)), None, None]);
    }

    /// `Some(x)` options, as a set `LoadCase.options` field holds them.
    fn some_options() -> Option<Value> {
        Some(Value::Option(Some(Box::new(Value::Int(7)))))
    }

    /// `diagnostic` is the stub declaration's not-applicable warning for
    /// `LoadCase.options`, raised for the case named `case`: its message
    /// opens with the shared honored-set wording and ends naming the case.
    fn assert_options_not_applicable(diagnostic: &Diagnostic, case: &str) {
        assert_eq!(diagnostic.severity, Severity::Warning, "{diagnostic:?}");
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::ParamNotApplicable),
            "{diagnostic:?}"
        );
        assert!(
            diagnostic.message.starts_with("W_PARAM_NOT_APPLICABLE: "),
            "{:?}",
            diagnostic.message
        );
        for needle in ["LoadCase.options", "test reason"] {
            assert!(
                diagnostic.message.contains(needle),
                "{needle:?}: {:?}",
                diagnostic.message
            );
        }
        assert!(
            diagnostic
                .message
                .ends_with(&format!("(in LoadCase \"{case}\")")),
            "names case {case:?}: {:?}",
            diagnostic.message
        );
    }

    #[test]
    fn a_not_applicable_option_warns_before_that_case_solves() {
        let cases = Value::List(vec![
            load_case_with("a", Some(Value::Int(1)), some_options()),
            load_case("b", Some(Value::Int(2))),
        ]);

        let (result, diagnostics, _) = expect_completed(run(&cases));

        let [not_applicable, rest @ ..] = diagnostics.as_slice() else {
            panic!("expected diagnostics, got none");
        };
        assert_options_not_applicable(not_applicable, "a");
        assert_eq!(summary(rest), vec![warning("case 1"), warning("case 2")]);
        assert_eq!(
            result,
            cases_map(&[("a", Value::Int(1)), ("b", Value::Int(2))])
        );
    }

    #[test]
    fn a_spanned_case_labels_its_diagnostics_at_that_case() {
        let span = SourceSpan::new(10, 42);
        let cases = Value::List(vec![
            load_case_value(
                Value::String("a".to_string()),
                Some(Value::Int(1)),
                some_options(),
                Some(span),
            ),
            load_case_with("b", Some(Value::Int(2)), some_options()),
        ]);

        let (_, diagnostics, _) = expect_completed(run(&cases));

        let [spanned, _case_1, unspanned, _case_2] = diagnostics.as_slice() else {
            panic!("expected two warnings per case, got {diagnostics:?}");
        };
        assert_options_not_applicable(spanned, "a");
        let [label] = spanned.labels.as_slice() else {
            panic!("expected one label, got {:?}", spanned.labels);
        };
        assert_eq!(label.span, span, "{label:?}");
        assert_eq!(label.message, "in LoadCase \"a\"", "{label:?}");
        assert_options_not_applicable(unspanned, "b");
        assert!(unspanned.labels.is_empty(), "{:?}", unspanned.labels);
    }

    #[test]
    fn a_not_applicable_warning_is_carried_on_a_later_failure() {
        let cases = Value::List(vec![
            load_case_with("a", Some(Value::Int(1)), some_options()),
            load_case("b", Some(Value::Real(0.0))),
        ]);

        let (diagnostics, _) = expect_failed(run(&cases));

        let [not_applicable, rest @ ..] = diagnostics.as_slice() else {
            panic!("expected diagnostics, got none");
        };
        assert_options_not_applicable(not_applicable, "a");
        assert_eq!(
            summary(rest),
            vec![warning("case 1"), error("stub failure")]
        );
    }

    #[test]
    fn an_ignored_load_case_param_off_its_default_fails_the_sweep_at_that_case() {
        let cases = Value::List(vec![
            load_case("a", Some(Value::Int(1))),
            load_case_with("b", Some(Value::Int(2)), some_options()),
        ]);
        let solved: RefCell<Vec<Value>> = RefCell::new(Vec::new());

        let outcome = run_load_cases(
            &SWEEP_IGNORING_OPTIONS,
            &cases,
            Vec::new(),
            |parts: LoadCaseParts| {
                solved.borrow_mut().push(parts.loads.clone());
                vec![parts.loads, parts.supports]
            },
            &[],
            &CancellationHandle::new(),
        );

        let (diagnostics, _) = expect_failed(outcome);
        let [case_a, not_honored] = diagnostics.as_slice() else {
            panic!("expected case a's warning then one error, got {diagnostics:?}");
        };
        assert_eq!(
            summary(std::slice::from_ref(case_a)),
            vec![warning("case 1")]
        );
        assert_eq!(not_honored.severity, Severity::Error, "{not_honored:?}");
        assert_eq!(
            not_honored.code,
            Some(DiagnosticCode::ParamNotHonored),
            "{not_honored:?}"
        );
        assert!(
            not_honored.message.starts_with("E_PARAM_NOT_HONORED: "),
            "{:?}",
            not_honored.message
        );
        for needle in ["LoadCase.options", "#1234"] {
            assert!(
                not_honored.message.contains(needle),
                "{needle:?}: {:?}",
                not_honored.message
            );
        }
        assert!(
            not_honored.message.ends_with("(in LoadCase \"b\")"),
            "names case b: {:?}",
            not_honored.message
        );
        assert_eq!(
            solved.into_inner(),
            vec![Value::Int(1)],
            "case b must not reach its solve"
        );
    }

    #[test]
    fn pre_sweep_diagnostics_lead_every_outcome() {
        let sentinel = || vec![Diagnostic::warning("pre-sweep sentinel")];
        let run_with_sentinel = |cases: &Value| {
            run_load_cases(
                &SWEEP,
                cases,
                sentinel(),
                |parts: LoadCaseParts| vec![parts.loads, parts.supports],
                &[],
                &CancellationHandle::new(),
            )
        };

        let completed = Value::List(vec![load_case("a", Some(Value::Int(1)))]);
        let (_, diagnostics, _) = expect_completed(run_with_sentinel(&completed));
        assert_eq!(
            summary(&diagnostics),
            vec![warning("pre-sweep sentinel"), warning("case 1")]
        );

        let failing = Value::List(vec![load_case("a", Some(Value::Real(0.0)))]);
        let (diagnostics, _) = expect_failed(run_with_sentinel(&failing));
        assert_eq!(
            summary(&diagnostics),
            vec![warning("pre-sweep sentinel"), error("stub failure")]
        );

        let (diagnostics, _) = expect_failed(run_with_sentinel(&Value::List(vec![])));
        assert_eq!(
            summary(&diagnostics),
            vec![
                warning("pre-sweep sentinel"),
                error(SWEEP.empty_cases_message)
            ]
        );
    }
}
