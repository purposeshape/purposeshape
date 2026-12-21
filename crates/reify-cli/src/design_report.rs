//! The design-health manifest `reify eval --report json` prints (task 5390).
//!
//! One JSON document, schema id [`SCHEMA_ID`]; its keys, units, ordering rules
//! and documented limits are in `docs/design-health-report.md`. Two runs over
//! the same design print byte-identical output because every section is put in
//! order where it is rendered to JSON ([`DesignReport::to_json`] and the
//! `*_json` projections it calls), never by the code that produces it.

use std::collections::BTreeMap;

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::ConstraintCheckEntry;
use reify_ir::{IndeterminateReason, Satisfaction, UndefCause};
use serde_json::{Value as Json, json};

use crate::body_census::BodyCensus;
use crate::check_verdict::{is_constraint_verdict, strip_diagnostics_reproduced_by};
use crate::constraint_report::format_undef_cause;

/// The schema id every report carries under `schema`.
pub(crate) const SCHEMA_ID: &str = "reify-design-health/v1";

/// The design-health manifest of one evaluated design.
pub(crate) struct DesignReport {
    /// The entry module's declared path, dotted (`main`, `a.b`).
    pub(crate) entry_module: String,
    /// Whether the design was realized on a kernel-backed engine (a module
    /// with geometry); `false` means a pure evaluation with no bodies.
    pub(crate) realized: bool,
    /// Whether the engine has a default geometry kernel registered. Only
    /// presence: the engine files its kernel under a synthetic registration
    /// name, so it cannot say which kernel it is.
    pub(crate) kernel_registered: bool,
    /// The diagnostics `reify eval` printed to stderr, counted.
    pub(crate) diagnostic_counts: DiagnosticCounts,
    /// The undef cells `reify eval` explains, in any order;
    /// [`to_json`](Self::to_json) renders them sorted by cell.
    pub(crate) undef_cells: Vec<UndefCell>,
    /// The constraint graph re-checked against the evaluated (and, for a
    /// geometry module, realized) values, in any order;
    /// [`to_json`](Self::to_json) renders them in [`sort_constraints`] order.
    pub(crate) constraints: Vec<ConstraintCheckEntry>,
    /// The bodies a tessellating realization pass surfaced, and their count
    /// per `(module, template)`; empty when the design was not realized.
    pub(crate) body_census: BodyCensus,
    /// The Error messages that tessellating pass adds ([`surfacing_errors`]):
    /// none the front end already reported and no constraint verdict, in any
    /// order; [`to_json`](Self::to_json) renders them sorted. The pass's
    /// diagnostics are not counted: `diagnostic_counts` mirrors plain eval.
    pub(crate) surfacing_errors: Vec<String>,
}

impl DesignReport {
    /// The report as one JSON object, every section sorted here or in the
    /// projection it is rendered by, whatever order the fields hold.
    pub(crate) fn to_json(&self) -> Json {
        let mut undef_cells: Vec<&UndefCell> = self.undef_cells.iter().collect();
        undef_cells.sort_by_cached_key(|undef| undef.cell.to_string());
        let undef_cells: Vec<Json> = undef_cells.into_iter().map(UndefCell::to_json).collect();
        let mut constraints = self.constraints.clone();
        sort_constraints(&mut constraints);
        let constraints: Vec<Json> = constraints.iter().map(constraint_json).collect();
        let mut surfacing_errors = self.surfacing_errors.clone();
        surfacing_errors.sort();
        json!({
            "schema": SCHEMA_ID,
            "entry_module": self.entry_module,
            "realized": self.realized,
            "kernel_registered": self.kernel_registered,
            "bodies": self.body_census.bodies_json(),
            "census": self.body_census.census_json(),
            "surfacing_errors": surfacing_errors,
            "undef_cells": undef_cells,
            "constraints": constraints,
            "diagnostic_counts": self.diagnostic_counts.to_json(),
        })
    }
}

/// One undef cell and every cause the engine's tracer recorded for it. A cell
/// with no recorded cause is still listed, with `"causes": []`.
pub(crate) struct UndefCell {
    pub(crate) cell: ValueCellId,
    pub(crate) causes: Vec<UndefCause>,
}

impl UndefCell {
    fn to_json(&self) -> Json {
        let mut causes: Vec<Json> = self.causes.iter().map(undef_cause_json).collect();
        // By (kind, text), so the order never depends on the tracer's.
        fn key(cause: &Json) -> (Option<&str>, Option<&str>) {
            (cause["kind"].as_str(), cause["text"].as_str())
        }
        causes.sort_by(|a, b| key(a).cmp(&key(b)));
        json!({"cell": self.cell.to_string(), "causes": causes})
    }
}

/// One undef cause as `{kind, cell, text}`: `kind` names the variant, `cell` is
/// the cell the cause blames (null when it blames none), and `text` is the
/// stderr note's wording ([`format_undef_cause`]), so the two cannot drift.
pub(crate) fn undef_cause_json(cause: &UndefCause) -> Json {
    let (kind, cell) = match cause {
        UndefCause::Unbound { param, .. } => ("unbound", Some(param)),
        UndefCause::AwaitingSolve { param } => ("awaiting_solve", Some(param)),
        UndefCause::SolveFailed { .. } => ("solve_failed", None),
        UndefCause::OpContractFailed { .. } => ("op_contract_failed", None),
        UndefCause::UserUndef { .. } => ("user_undef", None),
        UndefCause::AwaitingRealization => ("awaiting_realization", None),
    };
    json!({
        "kind": kind,
        "cell": cell.map(ToString::to_string),
        "text": format_undef_cause(cause),
    })
}

/// Order constraint entries by `(entity, index)`, the index compared as a
/// number, so `#constraint[2]` precedes `#constraint[10]`.
pub(crate) fn sort_constraints(entries: &mut [ConstraintCheckEntry]) {
    entries.sort_by(|a, b| (&a.id.entity, a.id.index).cmp(&(&b.id.entity, b.id.index)));
}

/// One constraint verdict as `{id, label, status, reason, reason_class}`:
/// `reason` is the [`IndeterminateReason`]'s Display (null on a definite
/// verdict) and `reason_class` its `transient` / `structural` variant.
pub(crate) fn constraint_json(entry: &ConstraintCheckEntry) -> Json {
    let status = match entry.satisfaction {
        Satisfaction::Satisfied => "satisfied",
        Satisfaction::Violated => "violated",
        Satisfaction::Indeterminate => "indeterminate",
    };
    let reason_class = entry
        .indeterminate_reason
        .as_ref()
        .map(|reason| match reason {
            IndeterminateReason::Transient(_) => "transient",
            IndeterminateReason::Structural(_) => "structural",
        });
    json!({
        "id": entry.id.to_string(),
        "label": entry.label,
        "status": status,
        "reason": entry.indeterminate_reason.as_ref().map(ToString::to_string),
        "reason_class": reason_class,
    })
}

/// Every [`Severity`]: the keys `diagnostic_counts` always carries. reify_core
/// has no `Severity::ALL`, so [`severity_slot`] and the check below it keep
/// this list whole.
const ALL_SEVERITIES: [Severity; 3] = [Severity::Error, Severity::Warning, Severity::Info];

/// The position of `severity` in [`ALL_SEVERITIES`], which is where
/// [`DiagnosticCounts`] stores its counts. The match has no wildcard arm, so a
/// new `Severity` variant fails to compile here, beside the list it must join,
/// rather than reaching `diagnostic_counts` only when a diagnostic of it
/// occurs.
const fn severity_slot(severity: Severity) -> usize {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    }
}

// Every listed severity sits in its own slot, so the list and the match agree.
const _: () = {
    let mut slot = 0;
    while slot < ALL_SEVERITIES.len() {
        assert!(severity_slot(ALL_SEVERITIES[slot]) == slot);
        slot += 1;
    }
};

/// Diagnostics counted per severity: by wire code, plus the uncoded ones.
pub(crate) struct DiagnosticCounts {
    /// Indexed by [`severity_slot`], so every severity is present and a count
    /// moving off zero is a value change, never a new key.
    by_severity: [SeverityCounts; ALL_SEVERITIES.len()],
}

#[derive(Default)]
struct SeverityCounts {
    /// Keyed by the code's serde (PascalCase) wire name.
    by_code: BTreeMap<String, usize>,
    uncoded: usize,
}

impl DiagnosticCounts {
    pub(crate) fn of(diagnostics: &[Diagnostic]) -> Self {
        let mut by_severity: [SeverityCounts; ALL_SEVERITIES.len()] =
            std::array::from_fn(|_| SeverityCounts::default());
        for diagnostic in diagnostics {
            let counts = &mut by_severity[severity_slot(diagnostic.severity)];
            match diagnostic.code {
                Some(code) => *counts.by_code.entry(code_wire_name(code)).or_default() += 1,
                None => counts.uncoded += 1,
            }
        }
        Self { by_severity }
    }

    /// `{<severity wire name>: {"by_code": {...}, "uncoded": n}}`, the
    /// severities in wire-name order.
    pub(crate) fn to_json(&self) -> Json {
        let by_severity: BTreeMap<&'static str, Json> = ALL_SEVERITIES
            .iter()
            .zip(&self.by_severity)
            .map(|(severity, counts)| {
                let by_code: serde_json::Map<String, Json> = counts
                    .by_code
                    .iter()
                    .map(|(code, n)| (code.clone(), json!(n)))
                    .collect();
                let counts = json!({"by_code": by_code, "uncoded": counts.uncoded});
                (severity.as_wire_str(), counts)
            })
            .collect();
        json!(by_severity)
    }
}

/// The Error messages the tessellating pass ADDS, in that pass's order (the
/// report sorts them at render). `surfacing_pass` is that pass's diagnostics,
/// and `front_end` is what the front end reported.
///
/// An entry the front end reproduces (same severity, code and message, per
/// [`strip_diagnostics_reproduced_by`]) is dropped: it is already on stderr and
/// in `diagnostic_counts`. A constraint verdict ([`is_constraint_verdict`]) is
/// dropped too, because the `constraints` table carries it. What is left is a
/// failure of the second pass itself, such as a body that did not surface.
pub(crate) fn surfacing_errors(
    surfacing_pass: &[Diagnostic],
    front_end: &[Diagnostic],
) -> Vec<String> {
    strip_diagnostics_reproduced_by(surfacing_pass, front_end)
        .into_iter()
        .filter(|d| d.severity == Severity::Error && !is_constraint_verdict(d))
        .map(|d| d.message)
        .collect()
}

/// A code's serde wire name (`DiagnosticCode` renames to PascalCase).
fn code_wire_name(code: DiagnosticCode) -> String {
    match serde_json::to_value(code) {
        Ok(Json::String(name)) => name,
        other => unreachable!("DiagnosticCode is unit-only, so serde renders a string: {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use reify_core::{ConstraintNodeId, Diagnostic, DiagnosticCode, SourceSpan, ValueCellId};
    use reify_eval::ConstraintCheckEntry;
    use reify_ir::{IndeterminateReason, Satisfaction, TransientReason, UndefCause, ValueMap};
    use serde_json::{Value as Json, json};

    use super::{
        DesignReport, DiagnosticCounts, UndefCell, constraint_json, sort_constraints,
        surfacing_errors, undef_cause_json,
    };
    use crate::body_census::BodyCensus;

    #[test]
    fn diagnostic_counts_group_each_severity_by_wire_code_with_uncoded_apart() {
        let diagnostics = [
            Diagnostic::warning("w1").with_code(DiagnosticCode::UnresolvedTrait),
            Diagnostic::warning("w2").with_code(DiagnosticCode::UnresolvedTrait),
            Diagnostic::warning("w3").with_code(DiagnosticCode::TraitNotImplemented),
            Diagnostic::warning("w4"),
            Diagnostic::error("e1").with_code(DiagnosticCode::MissingRequiredMember),
            Diagnostic::info("i1"),
        ];
        let counts = DiagnosticCounts::of(&diagnostics).to_json();
        assert_eq!(
            counts,
            json!({
                "Error": {"by_code": {"MissingRequiredMember": 1}, "uncoded": 0},
                "Warning": {
                    "by_code": {"TraitNotImplemented": 1, "UnresolvedTrait": 2},
                    "uncoded": 1
                },
                "Info": {"by_code": {}, "uncoded": 1},
            })
        );
        // First seen `UnresolvedTrait`, yet the keys render sorted.
        let keys: Vec<&str> = counts["Warning"]["by_code"]
            .as_object()
            .expect("by_code is an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["TraitNotImplemented", "UnresolvedTrait"]);
    }

    #[test]
    fn diagnostic_counts_of_no_diagnostics_keep_all_three_severities_at_zero() {
        let zero = json!({"by_code": {}, "uncoded": 0});
        assert_eq!(
            DiagnosticCounts::of(&[]).to_json(),
            json!({"Error": zero, "Warning": zero, "Info": zero})
        );
    }

    #[test]
    fn undef_causes_project_to_kind_cell_and_the_note_text() {
        let clearance = ValueCellId::new("Printer", "clearance");
        let span = SourceSpan::new(0, 9);
        let cases = [
            (
                UndefCause::Unbound {
                    param: clearance.clone(),
                    span,
                },
                json!({"kind": "unbound", "cell": "Printer.clearance", "text": "Printer.clearance unbound"}),
            ),
            (
                UndefCause::AwaitingSolve { param: clearance },
                json!({"kind": "awaiting_solve", "cell": "Printer.clearance", "text": "Printer.clearance awaiting solve"}),
            ),
            (
                UndefCause::SolveFailed {
                    detail: "infeasible".to_string(),
                },
                json!({"kind": "solve_failed", "cell": null, "text": "solve failed: infeasible"}),
            ),
            (
                UndefCause::UserUndef { span },
                json!({"kind": "user_undef", "cell": null, "text": "explicit undef"}),
            ),
            (
                UndefCause::AwaitingRealization,
                json!({"kind": "awaiting_realization", "cell": null, "text": "awaiting realization"}),
            ),
        ];
        for (cause, expected) in cases {
            assert_eq!(undef_cause_json(&cause), expected, "{cause:?}");
        }
    }

    #[test]
    fn an_op_contract_failure_is_its_own_kind_with_the_note_text() {
        let cause = UndefCause::OpContractFailed {
            code: DiagnosticCode::UnresolvedTrait,
            span: SourceSpan::new(0, 1),
        };
        let projected = undef_cause_json(&cause);
        assert_eq!(projected["kind"], "op_contract_failed");
        assert_eq!(projected["cell"], json!(null));
        assert_eq!(
            projected["text"],
            crate::constraint_report::format_undef_cause(&cause)
        );
    }

    #[test]
    fn constraint_entries_project_id_label_status_and_reason() {
        let satisfied = ConstraintCheckEntry::new(
            ConstraintNodeId::new("Printer", 2),
            Some("fits".to_string()),
            Satisfaction::Satisfied,
            None,
        );
        assert_eq!(
            constraint_json(&satisfied),
            json!({
                "id": "Printer#constraint[2]",
                "label": "fits",
                "status": "satisfied",
                "reason": null,
                "reason_class": null,
            })
        );

        let violated = ConstraintCheckEntry::new(
            ConstraintNodeId::new("Printer", 0),
            None,
            Satisfaction::Violated,
            None,
        );
        assert_eq!(
            constraint_json(&violated),
            json!({
                "id": "Printer#constraint[0]",
                "label": null,
                "status": "violated",
                "reason": null,
                "reason_class": null,
            })
        );

        let reason = IndeterminateReason::Transient(TransientReason::UndefInputs {
            cells: vec![ValueCellId::new("Printer", "gap")],
        });
        let indeterminate = ConstraintCheckEntry::new(
            ConstraintNodeId::new("Printer", 1),
            None,
            Satisfaction::Indeterminate,
            Some(reason.clone()),
        );
        assert_eq!(
            constraint_json(&indeterminate),
            json!({
                "id": "Printer#constraint[1]",
                "label": null,
                "status": "indeterminate",
                "reason": reason.to_string(),
                "reason_class": "transient",
            })
        );
    }

    #[test]
    fn constraints_sort_by_entity_then_numeric_index() {
        let entry = |entity: &str, index: u32| {
            ConstraintCheckEntry::new(
                ConstraintNodeId::new(entity, index),
                None,
                Satisfaction::Satisfied,
                None,
            )
        };
        let mut entries = vec![entry("B", 0), entry("A", 10), entry("A", 2)];
        sort_constraints(&mut entries);
        let ids: Vec<String> = entries.iter().map(|e| e.id.to_string()).collect();
        assert_eq!(
            ids,
            ["A#constraint[2]", "A#constraint[10]", "B#constraint[0]"]
        );
    }

    #[test]
    fn surfacing_errors_keep_only_the_errors_the_tessellating_pass_adds() {
        let unknown_sub = "sub-component \"b\" references unknown structure";
        let violated = |index: u32| {
            Diagnostic::error(format!("constraint P#constraint[{index}] violated"))
                .with_code(DiagnosticCode::ConstraintViolated)
        };
        let front_end = [
            Diagnostic::error(unknown_sub),
            violated(0),
            Diagnostic::warning("front-end note"),
        ];
        let surfacing_pass = [
            // (1) and (2): the front end already reported these.
            Diagnostic::error(unknown_sub),
            violated(0),
            // (3): a verdict that differs between the passes.
            violated(2),
            // (4) and (5): not Errors.
            Diagnostic::warning("constraint P#constraint[1] indeterminate: undefined inputs: P.x")
                .with_code(DiagnosticCode::ConstraintIndeterminate),
            Diagnostic::warning("tessellation note"),
            // (6) and (7): what the pass adds.
            Diagnostic::error("failed to tessellate P#realization[0]"),
            Diagnostic::error("missing required member P.width")
                .with_code(DiagnosticCode::MissingRequiredMember),
        ];
        assert_eq!(
            surfacing_errors(&surfacing_pass, &front_end),
            [
                "failed to tessellate P#realization[0]",
                "missing required member P.width",
            ]
        );
    }

    #[test]
    fn to_json_renders_every_section_sorted_whatever_order_the_fields_hold() {
        let undef = |member: &str| UndefCell {
            cell: ValueCellId::new("P", member),
            causes: Vec::new(),
        };
        let constraint = |index: u32| {
            ConstraintCheckEntry::new(
                ConstraintNodeId::new("P", index),
                None,
                Satisfaction::Satisfied,
                None,
            )
        };
        let report = DesignReport {
            entry_module: "main".to_string(),
            realized: true,
            kernel_registered: true,
            diagnostic_counts: DiagnosticCounts::of(&[]),
            undef_cells: vec![undef("z"), undef("a")],
            constraints: vec![constraint(10), constraint(2)],
            body_census: BodyCensus::of(&[], &BTreeMap::new(), &ValueMap::new()),
            surfacing_errors: vec!["z failed".to_string(), "a failed".to_string()],
        }
        .to_json();

        let field = |section: &str, key: &str| -> Vec<Json> {
            let items = report[section].as_array().expect("an array section");
            items.iter().map(|item| item[key].clone()).collect()
        };
        assert_eq!(field("undef_cells", "cell"), [json!("P.a"), json!("P.z")]);
        assert_eq!(
            field("constraints", "id"),
            [json!("P#constraint[2]"), json!("P#constraint[10]")]
        );
        assert_eq!(report["surfacing_errors"], json!(["a failed", "z failed"]));
        assert_eq!(report["bodies"], json!([]));
        assert_eq!(report["census"], json!([]));
        assert_eq!(report["kernel_registered"], true);
    }
}
