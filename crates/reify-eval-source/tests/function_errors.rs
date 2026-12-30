//! An error in a function's text is an error of the second output, though
//! the existing compile alone compiles that text, seen through the second
//! output's one entry, `compile_entry`.

use std::ops::Range;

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
            "the `fn` of a structure nested in a purpose",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length }\n\
             structure def Top { let x = In().(D::dd)() }\n\
             purpose thin(s : Top) {\n    \
                 structure def In : D { sub leaf : L  fn dd(self) -> Length { self.leaf.t } }\n\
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

/// A trait's default given to a structure of another module is compiled in
/// that structure's module, where the error's own place is an offset of the
/// trait's file.
#[test]
fn an_error_in_another_modules_default_is_reported_at_the_structure_given_it() {
    for body in ["self.leaf.t", "if true then self.leaf.t else undef"] {
        let default = format!("trait D {{ fn dd(self) -> Length {{ {body} }} }}\n");
        let structures = "structure def L { param t : Length = 3mm }\n\
                          structure def Top : D { sub leaf : L  let x = self.(D::dd)() }\n";
        let twin = only_error(&format!("{default}{structures}"), &[]);
        let main = format!("module main\nimport lib\n{structures}");
        let lib = format!("module lib\npub {default}");
        let error = only_error(&main, &[("lib.ri", &lib)]);
        assert_eq!(error.code, twin.code);
        for named in [&twin.message, "`dd`", "`D`", "`Top`"] {
            assert!(
                error.message.contains(named),
                "`{named}` is wanted in the message `{}`",
                error.message
            );
        }
        let at = marked(&main, &error);
        assert!(at.starts_with("structure def Top"), "it marks `{at}`");
    }
}

#[test]
fn an_error_in_another_modules_default_marks_a_structure_nested_in_a_purpose() {
    let lib = "module lib\n\
               pub trait D { fn dd(self) -> Length { self.leaf.t } }\n";
    let main = "module main\n\
                import lib\n\
                structure def L { param t : Length = 3mm }\n\
                purpose thin(s : L) { structure def In : D { sub leaf : L } }\n";
    let error = only_error(main, &[("lib.ri", lib)]);
    assert_eq!(
        marked(main, &error),
        "structure def In : D { sub leaf : L }"
    );
}

/// Which structure's compile raised an error is not known, though its message
/// may name one, so each distinct error is reported once, at every structure.
#[test]
fn each_error_in_another_modules_default_is_reported_once_for_all_structures_given_it() {
    let lib = "module lib\n\
               pub fn doubled(x : Length) -> Length { x * 2 }\n\
               pub trait D { fn dd(self) -> Length { self.leaf.t + doubled(self) } }\n";
    let main = "module main\n\
                import lib\n\
                structure def L { param t : Length = 3mm }\n\
                structure def One : D { sub leaf : L }\n\
                structure def Two : D { sub leaf : L }\n";
    let found = errors(main, &[("lib.ri", lib)]);
    let wanted = [": .t", "doubled(One)", "doubled(Two)"];
    assert_eq!(found.len(), wanted.len(), "{found:#?}");
    for (error, raised) in found.iter().zip(wanted) {
        assert!(error.message.contains(raised), "`{raised}` in {error:#?}");
        let places: Vec<&str> = error
            .labels
            .iter()
            .map(|label| &main[label.span.start as usize..][..17])
            .collect();
        assert_eq!(places, ["structure def One", "structure def Two"]);
    }
}

/// Two defaults of one trait may share a name. The refused one is told by its
/// own text, not by the other's, which writes an `undef`.
#[test]
fn an_error_in_one_of_another_modules_overloaded_defaults_is_reported() {
    let lib = "module lib\n\
               pub trait D {\n    \
                   fn dd(self, a : Length) -> Length { if true then a else undef }\n    \
                   fn dd(self, a : Angle) -> Length { self.leaf.t }\n\
               }\n";
    let main = "module main\n\
                import lib\n\
                structure def L { param t : Length = 3mm }\n\
                structure def Top : D { sub leaf : L  let x = self.(D::dd)(1deg) }\n";
    let error = only_error(main, &[("lib.ri", lib)]);
    let at = marked(main, &error);
    assert!(at.starts_with("structure def Top"), "it marks `{at}`");
}

/// A default with no `self` is compiled in its trait's module, which is the
/// compile a call of it runs, and again for each structure of another module
/// that conforms, which no call runs. So its errors are its own module's.
#[test]
fn an_error_in_another_modules_default_with_no_self_is_reported_once_at_its_own_text() {
    let lib = "module lib\n\
               pub structure def L { param t : Length = 3mm }\n\
               pub structure def M { sub leaf : L }\n\
               pub trait D { fn dd(m : M) -> Length { m.leaf.t } }\n";
    let main = "module main\n\
                import lib\n\
                structure def Top : D { sub m : M  let x = D::dd(self.m) }\n";
    let error = only_error(main, &[("lib.ri", lib)]);
    assert_eq!(marked(lib, &error), "m.leaf.t");
}

/// The compile for each structure knows no unit the source declares, and the
/// trait's module's compile does, so a call of the default answers.
#[test]
fn another_modules_default_with_no_self_may_name_a_unit_its_module_declares() {
    let lib = "module lib\n\
               pub unit thou : Length = 0.0254mm\n\
               pub trait D { fn dd(k : Length) -> Length { k + 3thou } }\n";
    let main = "module main\n\
                import lib\n\
                structure def Top : D { let x = D::dd(1mm) }\n";
    let found = errors(main, &[("lib.ri", lib)]);
    assert!(found.is_empty(), "the default compiles: {found:#?}");
}

/// The existing compile alone refuses the line that applies `thin`, at an
/// offset that lies within the default's text in the library's file.
#[test]
fn an_error_of_the_modules_own_text_is_not_taken_for_one_in_another_modules_default() {
    let main = "module main\n\
                import lib\n\
                purpose thin(s : Top) { constraint s.w > 1mm }\n\
                structure def Top : D {\n    \
                    param w : Length = 2mm\n    \
                    let x = self.(D::dd)()\n    \
                    purpose thin(self)\n\
                }\n";
    let refused = main.find("purpose thin(self)").expect("the line is there");
    for body in ["2mm", "if true then 2mm else undef"] {
        let padding = " ".repeat(2000);
        let lib =
            format!("module lib\npub trait D {{ fn dd(self) -> Length {{ {body}{padding} }} }}\n");
        let text = lib.find("fn dd").expect("the default is there")..lib.rfind("} }").unwrap();
        assert!(text.contains(&refused), "{refused} lies in {text:?}");
        let found = errors(main, &[("lib.ri", &lib)]);
        assert!(
            found.is_empty(),
            "the default `{body}` compiles: {found:#?}"
        );
    }
}

/// Where `text`, which `source` holds once, lies in it.
fn place(source: &str, text: &str) -> Range<usize> {
    let mut found = source.match_indices(text);
    let (start, _) = found
        .next()
        .unwrap_or_else(|| panic!("`{text}` is in\n{source}"));
    assert!(found.next().is_none(), "`{text}` is there once:\n{source}");
    start..start + text.len()
}

/// Asserts that the place of `held` in its source lies within the place of
/// `covering` in the other source, each given as `(source, text)`. A case
/// about a place that either of two files may hold tests nothing otherwise.
fn assert_covers(covering: (&str, &str), held: (&str, &str)) {
    let outer = place(covering.0, covering.1);
    let inner = place(held.0, held.1);
    assert!(
        outer.start <= inner.start && inner.end <= outer.end,
        "{outer:?} holds {inner:?}: `{}` covers `{}`",
        covering.1,
        held.1
    );
}

/// A function of two lines the existing compile takes, which stands in
/// `main.ri` where its text covers the place of an error in `lib.ri`.
const DOUBLED: &str = "fn doubled(x : Length) -> Length {\n    \
                           let twice = x * 2;\n    \
                           twice\n\
                       }\n";

/// A library whose trait gives a `let` that reads a later one. The existing
/// compile refuses it in a structure given it, at `inner * 2`, and the second
/// output, which compiles a member once every member's type is known, does
/// not. `space` stands before the `let`.
fn padded_trait(space: &str) -> String {
    format!(
        "module lib\n\n\
         pub trait Padded {{\n    \
             {space}let outer = inner * 2\n    \
             let inner = 2mm\n\
         }}\n"
    )
}

/// Reproduces defect `review:13205:342ee9871efd`: the error raised in the
/// trait's `let`, at an offset of the library's file, was taken for one of
/// the function that covers that offset of this file, and a program that
/// compiles was refused.
#[test]
fn an_error_in_another_files_text_is_not_taken_for_one_in_a_function_at_its_offset() {
    let reads_a_later_let = padded_trait("");
    let constrains_a_later_let = "module lib\n\n\
                                  pub trait Padded {\n    \
                                      constraint later > 1mm\n\
                                  }\n"
    .to_owned();
    for (lib, refused, member) in [
        (reads_a_later_let, "inner * 2", "let y = doubled(2mm)"),
        (
            constrains_a_later_let,
            "later > 1mm",
            "let later = doubled(2mm)",
        ),
    ] {
        let main = format!(
            "module main\nimport lib\n\n{DOUBLED}\nstructure def Top : Padded {{ {member} }}\n"
        );
        assert_covers((&main, DOUBLED), (&lib, refused));
        let found = errors(&main, &[("lib.ri", &lib)]);
        assert!(found.is_empty(), "`{refused}` compiles: {found:#?}");
    }
}

/// An `undef` the text of an own function writes is no sign that the function
/// was refused, whichever way its compile is paired with that text.
#[test]
fn an_undef_an_own_function_writes_does_not_make_another_files_error_its_own() {
    let lib = padded_trait(&" ".repeat(200));
    let pad = " ".repeat(2000);
    for (form, covering, rest) in [
        (
            "a top-level function",
            format!("fn half(x : Length) -> Length {{ if true then x * 2 else undef{pad} }}"),
            "",
        ),
        (
            "an overload beside one that writes it",
            format!("fn half(x : Length) -> Length {{ x * 2{pad} }}"),
            "fn half(x : Angle) -> Length { if true then 2mm else undef }\n",
        ),
        (
            "an own trait's default given to two structures",
            format!("trait Own {{ fn dd(self) -> Length {{ if true then 2mm else undef{pad} }} }}"),
            "structure def One : Own {}\nstructure def Two : Own {}\n",
        ),
        (
            "a structure's own `fn`",
            format!(
                "structure def One : Own {{ \
                 fn dd(self) -> Length {{ if true then 2mm else undef{pad} }} }}"
            ),
            "trait Own { fn dd(self) -> Length }\n",
        ),
    ] {
        let main =
            format!("module main\nimport lib\n{covering}\n{rest}structure def Top : Padded {{}}\n");
        let function = &covering[covering.find("fn ").expect("a `fn`")..];
        let function = function.strip_suffix(" }").unwrap_or(function);
        assert_covers((&main, function), (&lib, "inner * 2"));
        let found = errors(&main, &[("lib.ri", &lib)]);
        assert!(found.is_empty(), "in {form}: {found:#?}");
    }
}

/// The default's error is reported at the structure given it, and not a
/// second time as an error of the function that covers its offset.
#[test]
fn an_error_in_another_modules_default_is_not_also_one_of_a_function_at_its_offset() {
    let lib = "module lib\n\npub trait D { fn dd(self) -> Length { self.leaf.t } }\n";
    let main = format!(
        "module main\nimport lib\n\n{DOUBLED}\
         structure def L {{ param t : Length = 3mm }}\n\
         structure def Top : D {{ sub leaf : L  let y = doubled(2mm) }}\n"
    );
    assert_covers((&main, DOUBLED), (lib, "self.leaf.t"));
    let error = only_error(&main, &[("lib.ri", lib)]);
    let at = marked(&main, &error);
    assert!(at.starts_with("structure def Top"), "it marks `{at}`");
}

/// A function the existing compile refused is reported where another file's
/// text covers the offset of the refused part too.
#[test]
fn a_refused_function_is_reported_where_another_files_text_covers_its_offset() {
    let wide = format!("let wide = if true then 2mm{} else 1mm", " ".repeat(2000));
    let lib = format!("module lib\npub trait Wide {{ {wide} }}\n");
    for (form, read, rest) in [
        (
            "a top-level function",
            "m.leaf.t",
            "fn deep(m : M) -> Length { m.leaf.t }\n",
        ),
        (
            "an overload after one that writes an `undef`",
            "m.leaf.t",
            "fn deep(m : L) -> Length { undef }\n\
             fn deep(m : M) -> Length { m.leaf.t }\n",
        ),
        (
            "a structure's own `fn`",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length }\n\
             structure def One : D { sub leaf : L  fn dd(self) -> Length { self.leaf.t } }\n",
        ),
        (
            "the `fn` of a structure nested in a purpose",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length }\n\
             purpose thin(s : Top) {\n    \
                 structure def In : D { sub leaf : L  fn dd(self) -> Length { self.leaf.t } }\n\
             }\n",
        ),
        (
            "an own trait's default",
            "self.leaf.t",
            "trait D { fn dd(self) -> Length { self.leaf.t } }\n\
             structure def One : D { sub leaf : L }\n",
        ),
    ] {
        let main = format!("module main\nimport lib\n{PARTS}structure def Top : Wide {{}}\n{rest}");
        assert_covers((&lib, &wide), (&main, read));
        let error = only_error(&main, &[("lib.ri", &lib)]);
        assert_eq!(marked(&main, &error), read, "in {form}");
    }
}

/// One function's refusal is no sign that another was refused.
#[test]
fn a_refused_function_does_not_make_another_files_error_one_of_its_neighbour() {
    let lib = padded_trait("");
    let main = format!(
        "module main\nimport lib\n\n{DOUBLED}{PARTS}\
         fn deep(m : M) -> Length {{ m.leaf.t }}\n\
         structure def Top : Padded {{ let y = doubled(2mm) }}\n"
    );
    assert_covers((&main, DOUBLED), (&lib, "inner * 2"));
    let error = only_error(&main, &[("lib.ri", &lib)]);
    assert_eq!(marked(&main, &error), "m.leaf.t");
}

/// A sum of two dimensions leaves no `undef` in the function's compile. No
/// other file's text reaches its offset, so the place alone tells whose error
/// it is.
#[test]
fn a_refusal_that_leaves_no_undef_is_reported_where_no_other_files_text_lies() {
    let lib = "module lib\npub trait Short { let s = 1mm }\n";
    let main = "module main\n\
                import lib\n\
                structure def Top : Short {}\n\
                fn sum() -> Length { 1mm + 1kg }\n";
    assert!(place(main, "1mm + 1kg").start > lib.len());
    let error = only_error(main, &[("lib.ri", lib)]);
    assert_eq!(marked(main, &error), "1mm + 1kg");
}

/// An imported constraint definition's predicates are compiled in the module
/// that applies it, so what a program's errors are must not turn on whether
/// an unrelated function covers their offsets.
#[test]
fn where_a_function_stands_does_not_change_the_errors_of_an_applied_constraint() {
    const Z: &str = "structure def Z { param t : Length = 2mm }\n";
    for (name, applied) in [
        (
            "later",
            "structure def Top { constraint Thin(w: 2mm)\n let later = 1mm }\n",
        ),
        (
            "lim",
            "structure def Top { constraint Thin(w: 2mm)\n let later = 1mm }\n",
        ),
        (
            "later",
            "purpose thin(s : Z) {\n    \
                 structure def In { constraint Thin(w: 2mm)\n let later = 1mm }\n\
             }\n",
        ),
        (
            "lim",
            "structure def Top {\n    \
                 sub zs : List<Z>\n    \
                 constraint zs.count == 2\n    \
                 forall z in zs : constraint Thin(w: z.t)\n\
             }\n",
        ),
    ] {
        let lib =
            format!("module lib\npub constraint def Thin {{ param w : Length\n w > {name} }}\n");
        let predicate = format!("w > {name}");
        let above = format!("module main\nimport lib\n{DOUBLED}{Z}{applied}");
        let below = format!("module main\nimport lib\n{Z}{applied}{DOUBLED}");
        assert_covers((&above, DOUBLED), (&lib, &predicate));
        assert!(place(&below, DOUBLED).start > lib.len(), "{below}");
        let [with_it_above, with_it_below] = [&above, &below].map(|main| {
            errors(main, &[("lib.ri", &lib)])
                .into_iter()
                .map(|error| (error.code, error.message))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            with_it_above, with_it_below,
            "of a predicate that reads `{name}`, applied in\n{applied}"
        );
        // Nothing declares `lim`, and the structures declare `later`.
        if name == "later" {
            assert!(with_it_below.is_empty(), "{with_it_below:#?}");
        }
    }
}
