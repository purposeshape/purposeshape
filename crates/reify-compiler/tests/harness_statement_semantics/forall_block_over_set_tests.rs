//! A statement-form `forall` block over a set is reported, not dropped
//! (task #11562). This engine does not elaborate such a block per element yet,
//! so the compile raises one `ForallBlockOverSetNeedsNewEngine` error for it,
//! naming the block. A block over a list and the expression form over a set
//! are evaluated and carry no such report.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Check `source` as `reify check` would, as the file `forall_block_over_set.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("forall_block_over_set", source)
}

const PLATE: &str = r#"
structure def Plate {
    param t : Length = 1mm
    pub let area = t * 10mm
}
"#;

/// The `Plate`/`Root` source with `root_member` as `Root`'s one member.
fn plate_root(root_member: &str) -> String {
    format!("{PLATE}structure def Root {{\n    {root_member}\n}}\n")
}

fn over_set_reports(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ForallBlockOverSetNeedsNewEngine))
        .collect()
}

/// The one over-set report, asserted to be an Error.
fn the_one_report(module: &CompiledModule) -> &Diagnostic {
    let reports = over_set_reports(module);
    assert_eq!(
        reports.len(),
        1,
        "expected exactly one ForallBlockOverSetNeedsNewEngine diagnostic, got {reports:?}; \
         all diagnostics: {:?}",
        module.diagnostics
    );
    let report = reports[0];
    assert_eq!(
        report.severity,
        Severity::Error,
        "the over-set report must be an Error, got {report:?}"
    );
    report
}

/// The ruling esc-11459-1: the language allows a block over a set, so the
/// report never says it "cannot"; and it offers no list as an alternative.
fn assert_states_no_rule_and_no_list(report: &Diagnostic) {
    let lower = report.message.to_lowercase();
    assert!(
        !lower.contains("cannot"),
        "the report must not say a block cannot range over a set: {:?}",
        report.message
    );
    assert!(
        !lower.contains("list"),
        "the report must not mention a list: {:?}",
        report.message
    );
}

/// A control must compile with no Error at all, or an empty code-filtered
/// report list would pass vacuously (`FaithfulCheck::entry` panics only on
/// parse errors).
fn assert_compiles_without_error(module: &CompiledModule) {
    let errors = reify_test_support::errors_only(module);
    assert!(
        errors.is_empty(),
        "the control must compile with no Error, got {errors:?}"
    );
}

fn forall_labels<'a>(module: &'a CompiledModule, structure: &str) -> Vec<&'a str> {
    module
        .templates
        .iter()
        .find(|t| t.name == structure)
        .unwrap_or_else(|| panic!("template {structure} not found"))
        .constraints
        .iter()
        .filter_map(|c| c.label.as_deref())
        .filter(|label| label.starts_with("forall@"))
        .collect()
}

#[test]
fn block_over_a_set_literal_is_reported_naming_the_block() {
    let source = r#"
structure def Plate {
    param t : Length = 1mm
    let area = t * 10mm
}
structure def Root {
    forall p in set{Plate(t: 1mm), Plate(t: 2mm)} : constraint p.area > 100mm^2
}
"#;
    let check = faithful(source);
    let module = check.entry();
    let report = the_one_report(module);

    for needle in ["`forall p`", "`Root`", "constraint forall p in"] {
        assert!(
            report.message.contains(needle),
            "the report must contain {needle:?}: {:?}",
            report.message
        );
    }
    assert_states_no_rule_and_no_list(report);

    let at_block = report.labels.iter().any(|label| {
        source
            .get(label.span.start as usize..label.span.end as usize)
            .is_some_and(|slice| slice.starts_with("forall p in set"))
    });
    assert!(
        at_block,
        "the report must carry a label at the block, got labels {:?}",
        report.labels
    );

    let labels = forall_labels(module, "Root");
    assert!(
        labels.iter().all(|label| !label.starts_with("forall@p")),
        "Root must carry no per-element constraint for the block, got {labels:?}"
    );
}

#[test]
fn block_over_a_let_bound_set_is_reported_naming_the_block() {
    let source = format!(
        "{PLATE}structure def Root {{\n    \
         let s = set{{Plate(t: 1mm), Plate(t: 2mm)}}\n    \
         forall p in s : constraint p.area > 100mm^2\n}}\n"
    );
    let check = faithful(&source);
    let module = check.entry();
    let report = the_one_report(module);

    for needle in ["`forall p`", "`Root`"] {
        assert!(
            report.message.contains(needle),
            "the report must contain {needle:?}: {:?}",
            report.message
        );
    }
    assert_states_no_rule_and_no_list(report);
}

/// A block whose body instantiates a constraint def gets the report too. The
/// expression form does not evaluate an instantiation (`constraint forall p in
/// <set>: MinThick(x: p)` is an unresolved function, so indeterminate), so the
/// hint names the def whose conditions are to be written out instead.
#[test]
fn instantiation_block_over_a_set_is_reported_naming_the_def_to_write_out() {
    let source = r#"
constraint def MinThick {
    param x : Length
    x > 1mm
}
structure def Root {
    forall p in set{1mm, 2mm} : constraint MinThick(x: p)
}
"#;
    let check = faithful(source);
    let module = check.entry();
    let report = the_one_report(module);
    let errors = reify_test_support::errors_only(module);
    assert_eq!(
        errors.len(),
        1,
        "the over-set report must be the only Error, got {errors:?}"
    );

    for needle in ["`forall p`", "`Root`", "condition of `MinThick`"] {
        assert!(
            report.message.contains(needle),
            "the report must contain {needle:?}: {:?}",
            report.message
        );
    }
    assert!(
        !report.message.contains("MinThick("),
        "the hint must not offer the instantiation inside the expression form: {:?}",
        report.message
    );
    assert_states_no_rule_and_no_list(report);

    // An instantiation's per-element label is `MinThick#<i>[<j>]:forall@p[<k>]`.
    let root = module
        .templates
        .iter()
        .find(|t| t.name == "Root")
        .expect("template Root not found");
    let per_element: Vec<_> = root
        .constraints
        .iter()
        .filter_map(|c| c.label.as_deref())
        .filter(|label| label.contains("forall@p"))
        .collect();
    assert!(
        per_element.is_empty(),
        "Root must carry no per-element constraint for the block, got {per_element:?}"
    );
}

#[test]
fn connect_block_over_a_set_is_reported_without_the_expression_form() {
    let source = r#"
trait T { param d : Length }
structure def Vent {
    port inlet : out T { param d : Length = 1mm }
}
structure def Duct {
    sub a : Vent
    port hub : in T { param d : Length = 1mm }
    forall p in set{1, 2} : connect a.inlet -> hub
}
"#;
    let check = faithful(source);
    let module = check.entry();
    let report = the_one_report(module);

    for needle in ["`forall p`", "`Duct`"] {
        assert!(
            report.message.contains(needle),
            "the report must contain {needle:?}: {:?}",
            report.message
        );
    }
    assert!(
        !report.message.contains("constraint forall"),
        "a connect block's report offers no expression form: {:?}",
        report.message
    );
    assert_states_no_rule_and_no_list(report);
}

#[test]
fn block_over_a_list_is_evaluated_and_not_reported() {
    let source =
        plate_root("forall p in [Plate(t: 1mm), Plate(t: 2mm)] : constraint p.area > 100mm^2");
    let check = faithful(&source);
    let module = check.entry();
    assert_compiles_without_error(module);

    assert!(
        over_set_reports(module).is_empty(),
        "a block over a list must not get the over-set report: {:?}",
        module.diagnostics
    );
    let labels = forall_labels(module, "Root");
    for expected in ["forall@p[0]", "forall@p[1]"] {
        assert!(
            labels.contains(&expected),
            "Root must carry the per-element constraint {expected}, got {labels:?}"
        );
    }
}

#[test]
fn expression_form_over_a_set_is_not_reported() {
    let source =
        plate_root("constraint forall p in set{Plate(t: 1mm), Plate(t: 2mm)} : p.area > 100mm^2");
    let check = faithful(&source);
    let module = check.entry();
    assert_compiles_without_error(module);

    assert!(
        over_set_reports(module).is_empty(),
        "the expression form over a set must not get the over-set report: {:?}",
        module.diagnostics
    );
}
