//! An error in a function's text is an error of the second output, though
//! the existing compile alone compiles that text, seen through the second
//! output's one entry, `compile_entry`.

use reify_core::{Diagnostic, Severity};
use reify_eval_source::compile_entry;

/// `M` holds an `L` as its sub `leaf`, so a read on through `leaf` from a
/// value of `M` is one the existing compile refuses.
const PARTS: &str = "structure def L { param t : Length = 3mm  pub let body = box(t, t, t) }\n\
                     structure def M { sub leaf : L }\n";

/// The errors of the second output of the program whose entry `main.ri` is
/// `main`, in a fresh directory that holds each `(file name, source)` of
/// `imported` beside it.
fn errors(main: &str, imported: &[(&str, &str)]) -> Vec<Diagnostic> {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (file, source) in imported {
        std::fs::write(dir.path().join(file), source)
            .unwrap_or_else(|e| panic!("{file} written: {e}"));
    }
    compile_entry(&dir.path().join("main.ri"), main)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{main}"))
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect()
}

/// The one error [`errors`] gives.
fn only_error(main: &str, imported: &[(&str, &str)]) -> Diagnostic {
    let mut found = errors(main, imported);
    assert_eq!(found.len(), 1, "one error is wanted of\n{main}\n{found:#?}");
    found.remove(0)
}

/// The text of `source` that `error`'s first label marks.
fn marked<'s>(source: &'s str, error: &Diagnostic) -> &'s str {
    let span = error.labels.first().expect("the error has a label").span;
    source
        .get(span.start as usize..span.end as usize)
        .unwrap_or_else(|| panic!("the label {span:?} lies in\n{source}"))
}

/// Reproduces defect `followup:13200:d02ea43ba28dce67`: the read compiled to
/// an undefined body with no report, so the unit calling the function
/// answered undefined.
#[test]
fn a_read_through_a_nested_sub_of_a_parameter_is_the_error_it_is_outside_a_function() {
    for (returned, member) in [("Length", "t"), ("Solid", "body")] {
        let inside = format!(
            "{PARTS}fn deep(m : M) -> {returned} {{ m.leaf.{member} }}\n\
             structure def Top {{ sub m : M  let x = deep(self.m) }}\n"
        );
        let outside = format!("{PARTS}structure def Top {{ let x = M().leaf.{member} }}\n");
        let error = only_error(&inside, &[]);
        let twin = only_error(&outside, &[]);
        assert_eq!((error.code, &error.message), (twin.code, &twin.message));
        assert_eq!(marked(&inside, &error), format!("m.leaf.{member}"));
    }
}

#[test]
fn an_error_anywhere_in_a_functions_text_is_reported_once() {
    for (place, read, rest) in [
        (
            "a parameter's default",
            "M().leaf.t",
            "fn deep(t : Length = M().leaf.t) -> Length { t }\n\
             structure def Top { let x = deep() }\n",
        ),
        (
            "a `let` of the body",
            "m.leaf.t",
            "fn deep(m : M) -> Length { let t = m.leaf.t; t * 2 }\n\
             structure def Top { sub m : M  let x = deep(self.m) }\n",
        ),
        (
            "a function nothing calls",
            "m.leaf.t",
            "fn deep(m : M) -> Length { m.leaf.t }\n",
        ),
        (
            "a structure's own `fn`",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length }\n\
             structure def Top : D {\n    \
                 sub leaf : L\n    \
                 fn dd(self) -> Length { self.leaf.t }\n    \
                 let x = self.(D::dd)()\n\
             }\n",
        ),
        (
            "a trait's default given to two structures",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length { self.leaf.t } }\n\
             structure def One : D { sub leaf : L  let x = self.(D::dd)() }\n\
             structure def Two : D { sub leaf : L  let x = self.(D::dd)() }\n",
        ),
    ] {
        let main = format!("{PARTS}{rest}");
        let error = only_error(&main, &[]);
        assert_eq!(marked(&main, &error), read, "in {place}");
    }
}

/// The import's own error, not a second copy the importing module's compile
/// holds.
#[test]
fn an_error_in_an_imported_function_is_reported_once() {
    let lib = "module lib\n\
               pub structure def L { param t : Length = 3mm }\n\
               pub structure def M { sub leaf : L }\n\
               pub fn deep(m : M) -> Length { m.leaf.t }\n";
    let main = "module main\n\
                import lib\n\
                structure def Top { sub m : M  let x = deep(self.m) }\n";
    let error = only_error(main, &[("lib.ri", lib)]);
    assert_eq!(marked(lib, &error), "m.leaf.t");
}

/// A span names no file, so two files that differ in nothing but their name
/// raise errors that differ in nothing at all.
#[test]
fn the_same_error_at_the_same_offset_of_two_files_is_two_errors() {
    let library = |module: &str| {
        format!(
            "module {module}\n\
             structure def L {{ param t : Length = 3mm }}\n\
             structure def M {{ sub leaf : L }}\n\
             fn deep(m : M) -> Length {{ m.leaf.t }}\n"
        )
    };
    let main = "module main\nimport a\nimport b\n";
    let found = errors(main, &[("a.ri", &library("a")), ("b.ri", &library("b"))]);
    assert_eq!(
        found.len(),
        2,
        "one error of each file is wanted: {found:#?}"
    );
}
