//! A structure body never declares one member name twice in one context
//! (`DiagnosticCode::OneNameDeclaredTwiceInOneContext`; the language spec's
//! same-name guarded declarations paragraph). Each source is compiled exactly
//! as `reify check` does, through
//! `reify_test_support::check_faithful::check_source_as`.

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Check `source` as `reify check` would, as the file `member_name_declared_twice.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("member_name_declared_twice", source)
}

/// The errors of `check` that report one name declared twice in one context.
fn twice(check: &FaithfulCheck) -> Vec<&Diagnostic> {
    check
        .errors()
        .into_iter()
        .filter(|d| d.code == Some(DiagnosticCode::OneNameDeclaredTwiceInOneContext))
        .collect()
}

/// Assert that `diagnostic` is an Error naming `name`, labelled first at the
/// later declaration (`later` bytes into `source`) and then at the earlier one.
#[track_caller]
fn assert_reported(diagnostic: &Diagnostic, name: &str, later: usize, earlier: usize) {
    assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
    assert!(
        diagnostic.message.contains(&format!("`{name}`")),
        "the message should name `{name}`; got: {}",
        diagnostic.message
    );
    let starts: Vec<usize> = diagnostic
        .labels
        .iter()
        .map(|label| label.span.start as usize)
        .collect();
    assert_eq!(
        starts,
        vec![later, earlier],
        "labels should sit at the later then the earlier declaration; got: {:?}",
        diagnostic.labels
    );
}

/// Assert that `check` reports exactly `count` names declared twice, and
/// return those reports.
#[track_caller]
fn expect_twice(check: &FaithfulCheck, count: usize) -> Vec<&Diagnostic> {
    let reports = twice(check);
    assert_eq!(
        reports.len(),
        count,
        "expected {count} OneNameDeclaredTwiceInOneContext error(s); all diagnostics: {:?}",
        check.diagnostics
    );
    reports
}

/// The byte offset of the first occurrence of `needle` in `source`.
#[track_caller]
fn first(source: &str, needle: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in the source"))
}

/// The byte offset of the last occurrence of `needle` in `source`.
#[track_caller]
fn last(source: &str, needle: &str) -> usize {
    source
        .rfind(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in the source"))
}

/// Two top-level `let a`, with another let between them.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn two_lets_of_one_name_at_top_level_are_reported() {
    let source = r#"
structure def S {
    let a = 1mm
    let b = a * 2
    let a = 5mm
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "a",
        first(source, "let a = 5mm"),
        first(source, "let a = 1mm"),
    );
}

/// Two top-level `param p`, the name then read by a constraint.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn two_params_of_one_name_at_top_level_are_reported() {
    let source = r#"
structure def S {
    param p : Length = 1mm
    param p : Length = 9mm
    constraint p > 5mm
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "p",
        first(source, "param p : Length = 9mm"),
        first(source, "param p : Length = 1mm"),
    );
}

/// A top-level `param p` and a top-level `let p`. Other errors the repeated
/// declaration causes are not asserted either way.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn a_param_and_a_let_of_one_name_at_top_level_are_reported() {
    let source = r#"
structure def S {
    param p : Length = 1mm
    let p = 7mm
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "p",
        first(source, "let p = 7mm"),
        first(source, "param p : Length = 1mm"),
    );
}

/// Two top-level `sub q`.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn two_subs_of_one_name_at_top_level_are_reported() {
    let source = r#"
structure def Plate {
    param t : Length = 3mm
}
structure def Asm {
    sub q : Plate
    sub q : Plate
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "q",
        last(source, "sub q : Plate"),
        first(source, "sub q : Plate"),
    );
}

/// A top-level `port mount` and a top-level `let mount`.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn a_port_and_a_let_of_one_name_at_top_level_are_reported() {
    let source = r#"
trait MechPort { param d : Length }

structure def S {
    port mount : MechPort {
        param d : Length = 5mm
    }
    let mount = 1mm
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "mount",
        first(source, "let mount = 1mm"),
        first(source, "port mount"),
    );
}

/// Three top-level `let k`: each later one is reported against the first.
///
/// Reproduces finding:fk-cc0c02b0896b.
#[test]
fn three_lets_of_one_name_are_each_reported_against_the_first() {
    let source = r#"
structure def S {
    let k = 1mm
    let k = 2mm
    let k = 3mm
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 2);
    let earliest = first(source, "let k = 1mm");
    assert_reported(reports[0], "k", first(source, "let k = 2mm"), earliest);
    assert_reported(reports[1], "k", first(source, "let k = 3mm"), earliest);
}

/// Two ports of one name stay with the existing "duplicate port name" error,
/// so the pair is not reported twice.
#[test]
fn two_ports_of_one_name_are_left_to_the_duplicate_port_error() {
    let source = r#"
trait MechPort { param d : Length }
trait RotaryPort { param r : Length }

structure def S {
    port mount : MechPort {
        param d : Length = 5mm
    }
    port mount : RotaryPort {
        param r : Length = 3mm
    }
}
"#;
    let check = faithful(source);
    expect_twice(&check, 0);
    assert!(
        check
            .errors()
            .iter()
            .any(|d| d.message.contains("duplicate port name")),
        "expected the duplicate port name error; all diagnostics: {:?}",
        check.diagnostics
    );
}

/// Two `let k` under guards of opposite conditions are in different contexts.
#[test]
fn two_lets_under_opposite_trailing_guards_are_not_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    let k = 1mm where g
    let k = 2mm where not g
}
"#;
    expect_twice(&faithful(source), 0);
}

/// An unguarded `let k` beside a guarded one is not the same context.
#[test]
fn an_unguarded_let_beside_a_guarded_one_is_not_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    let k = 1mm
    let k = 2mm where g
}
"#;
    expect_twice(&faithful(source), 0);
}

/// A name declared once and read by another member is not reported.
#[test]
fn a_name_declared_once_is_not_reported() {
    let source = r#"
structure def S {
    param p : Length = 1mm
    let q = p
}
"#;
    expect_twice(&faithful(source), 0);
}

/// Two `let k` in one guarded block are in one context.
#[test]
fn two_lets_of_one_name_in_one_guarded_block_are_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    where g {
        let k = 1mm
        let k = 2mm
    }
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "k",
        first(source, "let k = 2mm"),
        first(source, "let k = 1mm"),
    );
}

/// Two `let k` in one else-branch are in one context; the then-branch's `k`
/// takes no part.
#[test]
fn two_lets_of_one_name_in_one_else_branch_are_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    where g {
        let k = 1mm
    } else {
        let k = 2mm
        let k = 3mm
    }
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "k",
        first(source, "let k = 3mm"),
        first(source, "let k = 2mm"),
    );
}

/// Two `param q` in one block nested in another are in one context.
#[test]
fn two_params_of_one_name_in_one_nested_block_are_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    param h : Bool = true
    where g {
        where h {
            param q : Length = 1mm
            param q : Length = 2mm
        }
    }
}
"#;
    let check = faithful(source);
    let reports = expect_twice(&check, 1);
    assert_reported(
        reports[0],
        "q",
        first(source, "param q : Length = 2mm"),
        first(source, "param q : Length = 1mm"),
    );
}

/// A then-branch and its else-branch are different contexts.
#[test]
fn a_let_in_a_then_branch_and_one_in_its_else_branch_are_not_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    where g {
        let k = 1mm
    } else {
        let k = 2mm
    }
}
"#;
    expect_twice(&faithful(source), 0);
}

/// An unguarded `let k` beside one in a guarded block is not the same context.
#[test]
fn an_unguarded_let_beside_one_in_a_guarded_block_is_not_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    let k = 1mm
    where g {
        let k = 2mm
    }
}
"#;
    expect_twice(&faithful(source), 0);
}

/// A block member with a trailing guard of its own is in a context of its own.
#[test]
fn a_block_member_with_a_trailing_guard_of_its_own_is_not_reported() {
    let source = r#"
structure def S {
    param g : Bool = true
    param h : Bool = true
    where g {
        let k = 1mm
        let k = 2mm where h
    }
}
"#;
    expect_twice(&faithful(source), 0);
}
