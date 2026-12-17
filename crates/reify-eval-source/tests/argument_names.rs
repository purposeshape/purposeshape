//! An argument a sub or a keyed entry writes, in a sub's call form or in the
//! braces, names a parameter of the instance's definition (PRD 5.7, the row
//! `name = expr`): each that does not is one error, `SubArgumentNamesNoParameter`.
//! Seen through the second output's one entry, `compile_entry`.

use std::path::Path;

use reify_core::{DiagnosticCode, Severity};
use reify_eval_source::SourceOutput;

mod common;
#[path = "common/imports.rs"]
mod imports;
use common::{accepted, entry_definition};
use imports::accepted_with_imports;

fn lowered(source: &str) -> SourceOutput {
    accepted(Path::new("argument_names.ri"), source)
}

/// The message of every error of the code `SubArgumentNamesNoParameter` in
/// `output`, in order. An error of another code is not this rule's.
fn argument_errors(output: &SourceOutput) -> Vec<String> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| d.code == Some(DiagnosticCode::SubArgumentNamesNoParameter))
        .map(|d| d.message.clone())
        .collect()
}

fn no_parameter(sub: &str, name: &str, definition: &str) -> String {
    format!(
        "the sub `{sub}` gives an argument to `{name}`, which is not a parameter of `{definition}`"
    )
}

const PLATE: &str = "structure def Inner { param k : Length = 1mm }\n\
     trait Weighted { param mass : Mass = 1kg }\n\
     structure def Plate : Weighted {\n    \
         param thick : Bool = false\n    \
         param t : Length = 3mm\n    \
         where thick { param g : Length = 1mm }\n    \
         param z : Length = 6mm where thick\n    \
         param u : Length = auto\n    \
         constraint u >= 1mm\n    \
         constraint u <= 9mm\n    \
         let w = t * 2\n    \
         let s : Length = auto\n    \
         constraint s >= 1mm\n    \
         constraint s <= 9mm\n    \
         sub inner : Inner\n\
     }\n";

#[test]
fn an_argument_naming_no_parameter_is_one_error_each_in_braces_entries_and_the_call_form() {
    let source = format!(
        "{PLATE}\
         structure def Asm {{\n    \
             param on : Bool = true\n    \
             sub a : Plate {{ q = 1mm }}\n    \
             sub b : Plate {{ inner = 1mm }}\n    \
             sub c : Plate {{ w = 1mm }}\n    \
             sub f : Plate {{ s = 2mm }}\n    \
             sub d = Plate(q: 1mm)\n    \
             sub e : Plate {{ q = 1mm where on }}\n    \
             sub ks : Keyed<Plate> {{\n        \
                 \"x\" => {{ q = 1mm }}\n        \
                 \"y\" => {{ t = 4mm }}\n    \
             }}\n    \
             sub ok : Plate {{\n        \
                 t = 4mm\n        \
                 z = 7mm\n        \
                 g = 2mm\n        \
                 u = 5mm\n        \
                 mass = 2kg\n    \
             }}\n    \
             sub ok_call = Plate(t: 4mm, mass: 2kg)\n\
         }}\n"
    );
    let output = lowered(&source);
    assert_eq!(
        argument_errors(&output),
        vec![
            no_parameter("a", "q", "Plate"),
            no_parameter("b", "inner", "Plate"),
            no_parameter("c", "w", "Plate"),
            no_parameter("f", "s", "Plate"),
            no_parameter("d", "q", "Plate"),
            no_parameter("e", "q", "Plate"),
            no_parameter("ks", "q", "Plate"),
        ],
        "one error per argument to a name that is no parameter: undeclared, a sub, a `let`, \
         a typed `let` written `auto`, in the call form, under a guard and in a keyed entry; \
         none for an argument to a parameter, guarded, `auto` or a trait's"
    );

    let asm = output
        .definitions
        .get(&entry_definition("Asm"))
        .unwrap_or_else(|| panic!("`Asm` is in the list"));
    let a = asm
        .members
        .iter()
        .find(|member| {
            member
                .name
                .as_ref()
                .is_some_and(|name| name.as_str() == "a")
        })
        .unwrap_or_else(|| panic!("`Asm` has the member `a`"));
    let parameters: Vec<&str> = a
        .arguments
        .iter()
        .map(|argument| argument.parameter.as_str())
        .collect();
    assert_eq!(
        parameters,
        ["q"],
        "the defective argument stays in the table"
    );
}

#[test]
fn a_trait_subs_bad_argument_is_reported_once_however_many_definitions_conform() {
    let output = lowered(
        "structure def Plate { param t : Length = 3mm }\n\
         trait Holds {\n    \
             sub p : Plate { q = 1mm }\n\
         }\n\
         structure def A : Holds {}\n\
         structure def B : Holds {}\n",
    );
    assert_eq!(
        argument_errors(&output),
        vec![no_parameter("p", "q", "Plate")],
        "each conformer lowers the trait's sub from the same text: the error at that site is \
         reported once"
    );
}

#[test]
fn a_generic_definitions_bad_argument_is_reported_once_and_an_imported_definition_is_judged_by_its_table()
 {
    let generic = lowered(
        "trait Seal {}\n\
         structure def Gasket : Seal {}\n\
         structure def Plate {\n    \
             param t : Length = 3mm\n    \
             let w = t * 2\n\
         }\n\
         structure def Holder<T: Seal> {\n    \
             sub p : Plate { w = 1mm }\n\
         }\n\
         structure def Asm {\n    \
             sub h : Holder<Gasket>\n\
         }\n",
    );
    assert_eq!(
        argument_errors(&generic),
        vec![no_parameter("p", "w", "Plate")],
        "the generic and its specialisation lower the same text: the error at that site is \
         reported once"
    );

    let imported = accepted_with_imports(
        "module main\n\
         import lib\n\
         structure def Asm {\n    \
             sub a : Plate { t = 4mm }\n    \
             sub b : Plate { w = 1mm }\n\
         }\n",
        &[(
            "lib.ri",
            "module lib\n\
             pub structure def Plate {\n    \
                 param t : Length = 3mm\n    \
                 pub let w = t * 2\n\
             }\n",
        )],
    );
    assert_eq!(
        argument_errors(&imported),
        vec![no_parameter("b", "w", "Plate")],
        "an imported definition is judged by its own table: `t` is its parameter, `w` a `pub let`"
    );
}
