//! The functions written in source a unit reaches
//! (docs/prds/instances-on-the-core.md, the κ₂ as-built section), seen
//! through the second output's one entry, `compile_entry`: when two of them
//! share a name and parameter types, the unit reaching both is marked, and
//! the program's lowering goes on.

use std::path::{Path, PathBuf};

use reify_core::{Diagnostic, Severity};
use reify_eval_source::{SourceOutput, Unit};

mod common;
use common::{accepted, entry_definition};

/// A program of three files in a fresh directory, the entry `main.ri` and the
/// libraries `a.ri` and `b.ri`: the directory that holds them, and the
/// entry's path.
fn three_files(main: &str, a: &str, b: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (file, source) in [("main.ri", main), ("a.ri", a), ("b.ri", b)] {
        std::fs::write(dir.path().join(file), source)
            .unwrap_or_else(|e| panic!("{file} written: {e}"));
    }
    let entry = dir.path().join("main.ri");
    (dir, entry)
}

fn errors(output: &SourceOutput) -> Vec<&Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// The unit of the entry definition `definition`'s member `member`.
fn member_unit<'o>(output: &'o SourceOutput, definition: &str, member: &str) -> &'o Unit {
    let listed = output
        .definitions
        .get(&entry_definition(definition))
        .unwrap_or_else(|| panic!("`{definition}` is in the list"));
    let unit = listed
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .and_then(|m| m.unit)
        .unwrap_or_else(|| panic!("`{definition}.{member}` has a unit"));
    listed.units.get(unit)
}

/// The second output of the program `main` imports `a` and `b` into, once it
/// has accepted it with no Error.
fn lowered(entry: &Path, main: &str) -> SourceOutput {
    let output = accepted(entry, main);
    assert!(
        errors(&output).is_empty(),
        "the program is valid source: {:#?}",
        errors(&output)
    );
    output
}

const MAIN: &str = "module main\n\
                    import a\n\
                    import b\n\
                    structure def A {\n    \
                        param t : Length = 1mm\n    \
                        let both = doubled(t) + tripled(t)\n    \
                        let one = doubled(t)\n    \
                        let other = tripled(t)\n\
                    }\n";

const LIB_A: &str = "module a\n\
                     fn helper(x : Length) -> Length { x * 2 }\n\
                     pub fn doubled(x : Length) -> Length { helper(x) }\n";

/// Reproduces defect `followup:10651:s1-refuse-indistinguishable-panic`: two
/// library modules' private `helper`s, one name and the same parameter types,
/// reached by one unit panicked the whole lowering.
#[test]
fn two_modules_same_named_functions_refuse_only_the_unit_reaching_both() {
    let lib_b = "module b\n\
                 fn helper(x : Length) -> Length { x * 3 }\n\
                 pub fn tripled(x : Length) -> Length { helper(x) }\n";
    let (_dir, entry) = three_files(MAIN, LIB_A, lib_b);
    let output = lowered(&entry, MAIN);
    assert_eq!(
        member_unit(&output, "A", "both").indistinguishable_functions(),
        Some("helper"),
        "`both` reaches a's `helper` and b's, which the evaluator cannot tell apart"
    );
    for member in ["one", "other"] {
        assert_eq!(
            member_unit(&output, "A", member).indistinguishable_functions(),
            None,
            "`{member}` reaches one `helper` only"
        );
    }
}

#[test]
fn same_named_functions_with_other_parameter_types_are_told_apart() {
    let main = "module main\n\
                import a\n\
                import b\n\
                structure def A {\n    \
                    param t : Length = 1mm\n    \
                    let both = if tripled(2.0) > 1.0 then doubled(t) else 0mm\n\
                }\n";
    let lib_b = "module b\n\
                 fn helper(n : Real) -> Real { n * 3 }\n\
                 pub fn tripled(n : Real) -> Real { helper(n) }\n";
    let (_dir, entry) = three_files(main, LIB_A, lib_b);
    let output = lowered(&entry, main);
    let both = member_unit(&output, "A", "both");
    assert_eq!(
        both.functions.iter().filter(|f| f.name == "helper").count(),
        2,
        "`both` reaches a's `helper` and b's"
    );
    assert_eq!(
        both.indistinguishable_functions(),
        None,
        "a's `helper` takes a `Length` and b's a `Real`, so the evaluator tells them apart"
    );
}
