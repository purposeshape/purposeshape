//! A `let` that is not `pub` is read only by its own definition's text (PRD
//! D13 item 14): each read of one from another definition's text is one
//! error naming the reader, and a read of a `pub let` is none. Seen through
//! the second output's one entry, `compile_entry`.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::SourceOutput;

mod common;
use common::{accepted, entry_definition};

fn lowered(source: &str) -> SourceOutput {
    accepted(Path::new("private_let.ri"), source)
}

/// Every error in `output`.
fn errors(output: &SourceOutput) -> Vec<&Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// The message of every error in `output`, each a private-let read.
fn error_messages(output: &SourceOutput) -> Vec<String> {
    errors(output)
        .into_iter()
        .map(|d| {
            assert_eq!(
                d.code,
                Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition),
                "every error is a private-let read: {d:#?}"
            );
            d.message.clone()
        })
        .collect()
}

/// The text of `source` that `diagnostic`'s first label marks.
fn marked<'s>(source: &'s str, diagnostic: &Diagnostic) -> &'s str {
    let span = diagnostic
        .labels
        .first()
        .unwrap_or_else(|| panic!("the diagnostic marks a site: {diagnostic:#?}"))
        .span;
    &source[span.start as usize..span.end as usize]
}

/// The names of `Asm`'s members that have a unit.
fn asm_members_with_units(output: &SourceOutput) -> Vec<String> {
    let asm = output
        .definitions
        .get(&entry_definition("Asm"))
        .unwrap_or_else(|| panic!("`Asm` is in the list"));
    asm.members
        .iter()
        .filter(|member| member.unit.is_some())
        .filter_map(|member| member.name.as_ref().map(|name| name.as_str().to_string()))
        .collect()
}

fn private_read(reader: &str) -> String {
    format!("`{reader}` reads `area`, a `let` of `Plate` that is not `pub`")
}

fn function_read(function: &str) -> String {
    format!("the function `{function}` reads `area`, a `let` of `Plate` that is not `pub`")
}

const PLATE: &str = "structure def Plate {\n    \
                         param t : Length = 3mm\n    \
                         let area = t * 40mm\n    \
                         pub let width = 40mm\n\
                     }\n";

#[test]
fn a_read_through_a_sub_or_a_value_is_one_error_each_and_a_pub_let_is_none() {
    let source = format!(
        "{PLATE}\
         structure def Asm {{\n    \
             sub p : Plate\n    \
             let a = self.p.area\n    \
             let c = Plate(t: 2mm)\n    \
             let b = c.area\n    \
             let w = self.p.width\n\
         }}\n"
    );
    let output = lowered(&source);
    assert_eq!(
        error_messages(&output),
        vec![private_read("a"), private_read("b")],
        "`a` reads it through the sub, `b` through a value; `w` reads a `pub let`"
    );
    assert_eq!(
        asm_members_with_units(&output),
        ["a", "c", "b", "w"],
        "a member whose unit reads a private `let` keeps its unit"
    );
}

#[test]
fn a_read_through_a_quantifier_binder_or_a_list_element_is_an_error() {
    let source = format!(
        "{PLATE}\
         structure def Asm {{\n    \
             let plates = [Plate(t: 1mm), Plate(t: 2mm)]\n    \
             let all = forall q in plates: q.area > 1mm * 1mm\n    \
             let first = plates[0].area\n    \
             let wide = forall q in plates: q.width > 1mm\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![private_read("all"), private_read("first")],
        "`all` reads it through a quantifier's binder, `first` through a list's \
         element; `wide` reads a `pub let`"
    );
}

#[test]
fn a_read_through_a_value_made_in_the_expression_is_one_error() {
    let source = format!(
        "{PLATE}\
         structure def Asm {{\n    \
             let made = Plate(t: 1mm).area\n    \
             let wide = Plate(t: 1mm).width\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![private_read("made")],
        "`made` reads it through a value the expression makes; `wide` reads a \
         `pub let`"
    );
}

#[test]
fn a_function_body_that_reads_a_private_let_is_one_error_naming_the_function() {
    let source = format!(
        "{PLATE}\
         fn f(p : Plate) -> Area {{ p.area }}\n\
         fn g(p : Plate) -> Length {{ p.width }}\n\
         structure def Asm {{\n    \
             let x = f(Plate(t: 1mm))\n    \
             let y = f(Plate(t: 2mm))\n    \
             let w = g(Plate(t: 1mm))\n\
         }}\n"
    );
    let output = lowered(&source);
    assert_eq!(
        error_messages(&output),
        vec![function_read("f")],
        "`f` reads it once in its text, however many units reach it; `g` reads a \
         `pub let`"
    );
    assert_eq!(
        errors(&output)
            .iter()
            .map(|d| marked(&source, d))
            .collect::<Vec<_>>(),
        ["f(Plate(t: 1mm))"],
        "the read is reported at `x`'s expression, the first unit that reaches `f`"
    );
    assert_eq!(
        asm_members_with_units(&output),
        ["x", "y", "w"],
        "a member whose unit reaches a function reading a private `let` keeps its unit"
    );
}

#[test]
fn a_read_in_a_function_bodys_let_is_one_error_naming_the_function() {
    let source = format!(
        "{PLATE}\
         fn f(p : Plate) -> Area {{ let a = p.area; a }}\n\
         structure def Asm {{\n    \
             let x = f(Plate(t: 1mm))\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("f")],
        "`f`'s `let` is its text"
    );
}

#[test]
fn a_read_in_a_function_parameters_default_is_one_error_naming_the_function() {
    let source = format!(
        "{PLATE}\
         fn f(a : Area = Plate(t: 1mm).area) -> Area {{ a }}\n\
         structure def Asm {{\n    \
             let x = f(1mm * 1mm)\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("f")],
        "`f`'s parameter's default is its text, walked though the call passes the argument"
    );
}

#[test]
fn a_specialisations_read_and_a_read_in_a_function_it_reaches_at_one_site_are_two_errors() {
    let source = format!(
        "{PLATE}\
         fn f(p : Plate) -> Area {{ p.area }}\n\
         trait Seal {{}}\n\
         structure def GasketSeal : Seal {{ param thickness : Real = 2.0 }}\n\
         structure def Gen<S: Seal> {{\n    \
             param s : S\n    \
             let x = f(Plate(t: 1mm)) + Plate(t: 2mm).area\n\
         }}\n\
         structure def Asm {{\n    \
             sub g : Gen<GasketSeal>\n\
         }}\n"
    );
    let output = lowered(&source);
    assert_eq!(
        error_messages(&output),
        vec![private_read("x"), function_read("f")],
        "`x` reads it through a value and `f` in its text; a specialisation's reports \
         are kept once per site, and `f`'s is not `x`'s"
    );
    assert_eq!(
        errors(&output)
            .iter()
            .map(|d| marked(&source, d))
            .collect::<Vec<_>>(),
        ["f(Plate(t: 1mm)) + Plate(t: 2mm).area"; 2],
        "both are reported at `x`'s expression"
    );
}

#[test]
fn a_read_in_a_function_reached_through_another_names_the_function_that_reads() {
    let source = format!(
        "{PLATE}\
         fn inner(p : Plate) -> Area {{ p.area }}\n\
         fn outer(p : Plate) -> Area {{ inner(p) }}\n\
         structure def Asm {{\n    \
             let x = outer(Plate(t: 1mm))\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("inner")],
        "`inner` reads it; `outer` only calls `inner`"
    );
}

#[test]
fn a_structures_own_associated_function_reads_its_private_let_and_another_structures_does_not() {
    let source = "trait Sized {\n    \
                      fn size(self, other : Plate) -> Area\n\
                  }\n\
                  structure def Plate : Sized {\n    \
                      param t : Length = 3mm\n    \
                      let area = t * 40mm\n    \
                      fn size(self, other : Plate) -> Area { self.area }\n\
                  }\n\
                  structure def Sheet : Sized {\n    \
                      param t : Length = 1mm\n    \
                      fn size(self, other : Plate) -> Area { other.area }\n\
                  }\n\
                  structure def Asm {\n    \
                      sub p : Plate\n    \
                      sub q : Sheet\n    \
                      let s = p.(Sized::size)(Plate(t: 1mm))\n    \
                      let r = q.(Sized::size)(Plate(t: 2mm))\n\
                  }\n";
    assert_eq!(
        error_messages(&lowered(source)),
        vec![function_read("Sheet::Sized::size")],
        "`Plate`'s own `size` is `Plate`'s text and may read its `let`; `Sheet`'s `size` \
         is another definition's text"
    );
}

#[test]
fn a_read_in_a_default_a_call_omits_is_one_error_naming_the_function() {
    let source = format!(
        "{PLATE}\
         fn f(a : Area = Plate(t: 1mm).area) -> Area {{ a }}\n\
         structure def Asm {{\n    \
             let x = f()\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("f")],
        "the read is written once, in `f`'s default; `x` writes none"
    );
}

#[test]
fn a_calls_written_argument_is_its_text_and_an_omitted_default_is_the_functions() {
    let source = format!(
        "{PLATE}\
         fn h(a : Area, b : Area = Plate(t: 1mm).area) -> Area {{ a + b }}\n\
         structure def Asm {{\n    \
             let z = h(Plate(t: 2mm).area)\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![private_read("z"), function_read("h")],
        "`z` reads it in the argument it writes, and `h` in the default `z` omits"
    );
}

#[test]
fn a_default_omitted_by_a_call_in_another_functions_body_is_the_called_functions() {
    let source = format!(
        "{PLATE}\
         fn f(a : Area = Plate(t: 1mm).area) -> Area {{ a }}\n\
         fn outer() -> Area {{ f() }}\n\
         structure def Asm {{\n    \
             let x = outer()\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("f")],
        "`f` reads it in its default; `outer` only calls `f`"
    );
}

#[test]
fn a_call_that_writes_the_first_of_two_defaulted_arguments_reads_in_that_one_only() {
    let source = format!(
        "{PLATE}\
         fn g(a : Area = Plate(t: 1mm).area, b : Area = Plate(t: 2mm).area) -> Area {{ a + b }}\n\
         structure def Asm {{\n    \
             let w = g(Plate(t: 3mm).area)\n    \
             let v = g()\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![private_read("w"), function_read("g"), function_read("g")],
        "`w` reads it in the one argument it writes, `v` writes none, and `g` reads it in \
         each of its two defaults"
    );
}

#[test]
fn each_overloads_omitted_default_is_that_overloads_text() {
    let source = format!(
        "{PLATE}\
         fn f(a : Length, b : Area = Plate(t: 1mm).area) -> Area {{ b }}\n\
         fn f(a : Real, b : Area = Plate(t: 2mm).area) -> Area {{ b }}\n\
         structure def Asm {{\n    \
             let x = f(1mm)\n    \
             let y = f(2.0)\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![function_read("f"); 2],
        "each call omits the default of the overload it runs, which that overload reads; \
         neither `x` nor `y` writes a read"
    );
}

#[test]
fn a_written_argument_is_not_the_default_of_an_overload_of_another_arity() {
    let source = format!(
        "{PLATE}\
         fn mk() -> Plate {{ Plate(t: 1mm) }}\n\
         fn n(a : Area = mk().area) -> Area {{ a }}\n\
         fn n(a : Area, b : Area) -> Area {{ a + b }}\n\
         structure def Asm {{\n    \
             let x = n(mk().area, Plate(t: 2mm).area)\n\
         }}\n"
    );
    assert_eq!(
        error_messages(&lowered(&source)),
        vec![private_read("x"), private_read("x"), function_read("n")],
        "`x` runs the two-argument `n` and writes both of its arguments, each a read, \
         though the first is the text of the one-argument `n`'s default, which that `n` reads"
    );
}
