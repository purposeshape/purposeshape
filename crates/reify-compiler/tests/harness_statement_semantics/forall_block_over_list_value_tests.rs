//! A statement-form `forall` block over a list value is reported, not dropped
//! (task #11778). A list value is a list neither written in the block nor one
//! of the structure's own list `sub`s: a `let`, a `param`, a call's result.
//! This engine does not elaborate such a block per element yet, so the compile
//! raises one `ForallBlockOverListValueNeedsNewEngine` error for it, naming
//! the block.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Check `source` as `reify check` would, as the file
/// `forall_block_over_list_value.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("forall_block_over_list_value", source)
}

/// A `Root` holding `members`, one per line, with `twice` in scope.
fn root(members: &[&str]) -> String {
    format!(
        "fn twice(a: Length) -> List<Length> = [a, a * 2]\n\
         structure def Root {{\n    {}\n}}\n",
        members.join("\n    ")
    )
}

fn reports_coded(module: &CompiledModule, code: DiagnosticCode) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

fn list_value_reports(module: &CompiledModule) -> Vec<&Diagnostic> {
    reports_coded(
        module,
        DiagnosticCode::ForallBlockOverListValueNeedsNewEngine,
    )
}

/// The one list-value report, asserted to be an Error. `form` names the block
/// under test in a failure.
fn the_one_report<'a>(module: &'a CompiledModule, form: &str) -> &'a Diagnostic {
    let reports = list_value_reports(module);
    assert_eq!(
        reports.len(),
        1,
        "{form}: expected exactly one ForallBlockOverListValueNeedsNewEngine diagnostic, \
         got {reports:?}; all diagnostics: {:?}",
        module.diagnostics
    );
    let report = reports[0];
    assert_eq!(
        report.severity,
        Severity::Error,
        "{form}: the list-value report must be an Error, got {report:?}"
    );
    report
}

fn assert_message_contains(report: &Diagnostic, form: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            report.message.contains(needle),
            "{form}: the report must contain {needle:?}: {:?}",
            report.message
        );
    }
}

/// The labels of `structure`'s per-element `forall` constraints: `forall@v[i]`
/// for a condition body, `Def#<i>[<j>]:forall@v[k]` for an instantiation.
fn forall_labels<'a>(module: &'a CompiledModule, structure: &str) -> Vec<&'a str> {
    module
        .templates
        .iter()
        .find(|t| t.name == structure)
        .unwrap_or_else(|| panic!("template {structure} not found"))
        .constraints
        .iter()
        .filter_map(|c| c.label.as_deref())
        .filter(|label| label.contains("forall@"))
        .collect()
}

#[test]
fn block_over_a_let_bound_list_is_reported_naming_the_block() {
    let form = "a let-bound list";
    let source = root(&[
        "let xs = [1mm, 2mm]",
        "forall x in xs : constraint x > 100mm",
    ]);
    let check = faithful(&source);
    let module = check.entry();
    let report = the_one_report(module, form);

    assert_message_contains(
        report,
        form,
        &["`forall x`", "`Root`", "constraint forall x in"],
    );
    // The language allows the block; only this engine does not evaluate it.
    assert!(
        !report.message.to_lowercase().contains("cannot"),
        "the report must not say a block cannot range over a list value: {:?}",
        report.message
    );

    let at_block = report.labels.iter().any(|label| {
        source
            .get(label.span.start as usize..label.span.end as usize)
            .is_some_and(|slice| slice.starts_with("forall x in xs"))
    });
    assert!(
        at_block,
        "the report must carry a label at the block, got labels {:?}",
        report.labels
    );

    let labels = forall_labels(module, "Root");
    assert!(
        labels.is_empty(),
        "Root must carry no per-element constraint for the block, got {labels:?}"
    );
}

#[test]
fn block_over_each_other_list_value_is_reported_naming_the_block() {
    let forms: [(&str, &[&str]); 4] = [
        (
            "a param",
            &[
                "param xs : List<Length> = [1mm, 2mm]",
                "forall x in xs : constraint x > 100mm",
            ],
        ),
        (
            "a let read through self",
            &[
                "let xs = [1mm, 2mm]",
                "forall x in self.xs : constraint x > 100mm",
            ],
        ),
        (
            "a call's result",
            &["forall x in twice(1mm) : constraint x > 100mm"],
        ),
        (
            "a let, under a where clause",
            &[
                "param on : Bool = true",
                "let xs = [1mm, 2mm]",
                "forall x in xs : constraint x > 100mm where on",
            ],
        ),
    ];
    for (form, members) in forms {
        let check = faithful(&root(members));
        let report = the_one_report(check.entry(), form);
        assert_message_contains(report, form, &["`forall x`", "`Root`"]);
    }
}

/// The expression form does not evaluate an instantiation (it reads
/// `MinThick(x: p)` as an unresolved function), so the hint names the def whose
/// conditions are to be written out instead.
#[test]
fn instantiation_block_over_a_list_value_is_reported_naming_the_def_to_write_out() {
    let form = "an instantiation body";
    let source = format!(
        "constraint def MinThick {{\n    param x : Length\n    x > 1mm\n}}\n{}",
        root(&[
            "let xs = [1mm, 2mm]",
            "forall p in xs : constraint MinThick(x: p)",
        ])
    );
    let check = faithful(&source);
    let module = check.entry();
    let report = the_one_report(module, form);
    let errors = reify_test_support::errors_only(module);
    assert_eq!(
        errors.len(),
        1,
        "the list-value report must be the only Error, got {errors:?}"
    );

    assert_message_contains(
        report,
        form,
        &["`forall p`", "`Root`", "condition of `MinThick`"],
    );
    assert!(
        !report.message.contains("MinThick("),
        "the hint must not offer the instantiation inside the expression form: {:?}",
        report.message
    );

    let labels = forall_labels(module, "Root");
    assert!(
        labels.is_empty(),
        "Root must carry no per-element constraint for the block, got {labels:?}"
    );
}

#[test]
fn connect_block_over_a_list_value_is_reported_without_the_expression_form() {
    let form = "a connect body";
    let source = r#"
trait T { param d : Length }
structure def Vent {
    port inlet : out T { param d : Length = 1mm }
}
structure def Duct {
    sub a : Vent
    port hub : in T { param d : Length = 1mm }
    let ns = [1, 2]
    forall n in ns : connect a.inlet -> hub
}
"#;
    let check = faithful(source);
    let report = the_one_report(check.entry(), form);

    assert_message_contains(report, form, &["`forall n`", "`Duct`"]);
    assert!(
        !report.message.contains("constraint forall"),
        "a connect block's report offers no expression form: {:?}",
        report.message
    );
}

#[test]
fn block_over_a_let_bound_set_keeps_the_set_report() {
    let check = faithful(&root(&[
        "let s = set{1mm, 2mm}",
        "forall p in s : constraint p > 100mm",
    ]));
    let module = check.entry();

    let set_reports = reports_coded(module, DiagnosticCode::ForallBlockOverSetNeedsNewEngine);
    assert_eq!(
        set_reports.len(),
        1,
        "a block over a set gets the one set report; all diagnostics: {:?}",
        module.diagnostics
    );
    assert!(
        list_value_reports(module).is_empty(),
        "a block over a set must not get the list-value report: {:?}",
        module.diagnostics
    );
}

/// A `Root` holding `members` after a sub collection `vents`, whose block
/// `forall v in <collection>` bears on each vent's `w`.
fn root_with_vents(members: &[&str], collection: &str) -> String {
    let block = format!("forall v in {collection} : constraint v.w > 5mm");
    let members = [members, &[block.as_str()]].concat();
    format!(
        "structure def Vent {{ param w : Length = 2mm }}\n{}",
        root(&members)
    )
}

/// The two ways to write the structure's own collection `vents`: `self.x`
/// equals a bare `x` (spec §8.6), so a block is elaborated alike over either.
const OWN_VENTS: [&str; 2] = ["vents", "self.vents"];

#[test]
fn block_over_a_sub_collection_written_through_self_is_elaborated_per_element() {
    let subs: [(&str, &[&str]); 2] = [
        (
            "a list sub",
            &["sub vents : List<Vent>", "constraint vents.count == 2"],
        ),
        (
            "a keyed sub",
            &["sub vents : Keyed<Vent> { \"a\" => { w = 1mm } \"b\" => { w = 2mm } }"],
        ),
    ];
    for (sub, members) in subs {
        for collection in OWN_VENTS {
            let form = format!("{sub}, written `{collection}`");
            let check = faithful(&root_with_vents(members, collection));
            let module = check.entry();
            let errors = reify_test_support::errors_only(module);
            assert!(
                errors.is_empty(),
                "{form}: must compile with no Error, got {errors:?}"
            );
            assert_eq!(
                forall_labels(module, "Root"),
                ["forall@v[0]", "forall@v[1]"],
                "{form}: one constraint per element"
            );
        }
    }
}

#[test]
fn block_over_a_deferred_count_sub_written_through_self_is_captured() {
    for collection in OWN_VENTS {
        let members = [
            "param n : Int",
            "sub vents : List<Vent>",
            "constraint vents.count == n",
        ];
        let check = faithful(&root_with_vents(&members, collection));
        let module = check.entry();
        assert!(
            list_value_reports(module).is_empty(),
            "`{collection}`: a list sub must not get the list-value report: {:?}",
            module.diagnostics
        );
        let root = module
            .templates
            .iter()
            .find(|t| t.name == "Root")
            .expect("template Root not found");
        let captured: Vec<_> = root
            .forall_templates
            .iter()
            .map(|t| t.collection_sub_name.as_str())
            .collect();
        assert_eq!(
            captured,
            ["vents"],
            "`{collection}`: the block is captured for when the count is known"
        );
    }
}
