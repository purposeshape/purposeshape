//! A built unit's own rules: the type of a scaled term is the compiler's
//! type of the product or quotient, and the functions of pieces from
//! different units that cannot be told apart mark the unit.

use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity};
use reify_ir::{BinOp, CompiledExprKind};

use super::scaled_type;
use crate::definition_list::Definition;
use crate::unit::Unit;
use crate::{SourceOutput, compile_entry};

fn accepted(path: &Path, source: &str) -> SourceOutput {
    let output = compile_entry(path, source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

fn definition<'o>(output: &'o SourceOutput, name: &str) -> &'o Definition {
    let name = DefinitionName::new(None, PathName::new(name).expect("an identifier"));
    output
        .definitions
        .get(&name)
        .unwrap_or_else(|| panic!("the source defines {name:?}"))
}

/// The unit of `definition`'s member `member`.
fn member_unit<'d>(definition: &'d Definition, member: &str) -> &'d Unit {
    let unit = definition
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .and_then(|m| m.unit)
        .unwrap_or_else(|| panic!("`{member}` has a unit"));
    definition.units.get(unit)
}

/// Each kind of number a constant factor or a term is: an `Int`, a `Real`,
/// and scalars of two dimensions.
const NUMBERS: [(&str, &str); 4] = [
    ("i", "Int = 2"),
    ("r", "Real = 1.5"),
    ("l", "Length = 3mm"),
    ("m", "Mass = 2kg"),
];

/// `scaled_type` re-derives the compiler's typing of `*` and `/` on numbers
/// (reify-compiler's `operator_typing::infer_mul_div_result`, which that
/// crate does not export), so it is held to the compiler's answer on every
/// pair of kinds a factor and a term are, the `Int / Int` exemption
/// included.
#[test]
fn a_scaled_terms_type_is_the_compilers_type_of_the_product_or_quotient() {
    let mut body = String::new();
    for (name, written) in NUMBERS {
        body.push_str(&format!("param {name} : {written}  "));
    }
    let mut scaled = Vec::new();
    for (factor, _) in NUMBERS {
        for (term, _) in NUMBERS {
            for divides in [false, true] {
                let written = if divides {
                    format!("{term} / {factor}")
                } else {
                    format!("{factor} * {term}")
                };
                let name = format!("s{}", scaled.len());
                body.push_str(&format!("let {name} = {written}  "));
                scaled.push((name, divides, written));
            }
        }
    }
    let source = format!("structure def N {{ {body}}}\n");
    let output = accepted(Path::new("scaled.ri"), &source);
    let n = definition(&output, "N");
    for (name, divides, written) in scaled {
        let tree = &member_unit(n, &name).tree;
        let CompiledExprKind::BinOp { op, left, right } = &tree.kind else {
            panic!(
                "`{written}` compiles to a product or quotient: {:?}",
                tree.kind
            );
        };
        assert_eq!(*op, if divides { BinOp::Div } else { BinOp::Mul });
        let (factor, term) = if divides {
            (right, left)
        } else {
            (left, right)
        };
        assert_eq!(
            scaled_type(divides, &factor.result_type, &term.result_type),
            Some(tree.result_type.clone()),
            "`{written}`"
        );
    }
}

const MAIN: &str = "module main\n\
                    import a\n\
                    import b\n\
                    structure def A {\n    \
                        param t : Length = 1mm\n    \
                        let ok = doubled(t) <= 5mm\n    \
                        constraint ok and tripled(t) >= 1mm\n    \
                        constraint ok and doubled(t) >= 1mm\n\
                    }\n";

const LIB_A: &str = "module a\n\
                     fn helper(x : Length) -> Length { x * 2 }\n\
                     pub fn doubled(x : Length) -> Length { helper(x) }\n";

const LIB_B: &str = "module b\n\
                     fn helper(x : Length) -> Length { x * 3 }\n\
                     pub fn tripled(x : Length) -> Length { helper(x) }\n";

/// The measure unit of the `k`th constraint of `definition`'s own table.
fn measure_unit<'d>(definition: &'d Definition, k: usize) -> &'d Unit {
    let constraint = definition
        .members
        .iter()
        .filter(|member| member.kind.gives_verdict())
        .nth(k)
        .and_then(|member| member.unit)
        .unwrap_or_else(|| panic!("constraint {k} has a unit"));
    let measure = definition
        .members
        .reads()
        .search
        .measure_of(constraint)
        .unwrap_or_else(|| panic!("constraint {k} has a measure"));
    definition.units.get(measure.unit)
}

/// A measure whose sides sit in a `let`'s unit reaching a's `helper` and in
/// the constraint's unit reaching b's, one name and the same parameter
/// types, is marked as a written unit reaching both is, rather than
/// keeping a's `helper` for both; one whose pieces reach the same `helper`
/// is not.
#[test]
fn pieces_reaching_two_functions_one_signature_mark_the_built_unit() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (file, source) in [("main.ri", MAIN), ("a.ri", LIB_A), ("b.ri", LIB_B)] {
        std::fs::write(dir.path().join(file), source)
            .unwrap_or_else(|e| panic!("{file} written: {e}"));
    }
    let output = accepted(&dir.path().join("main.ri"), MAIN);
    let a = definition(&output, "A");
    assert_eq!(member_unit(a, "ok").indistinguishable_functions(), None);
    let mixed = measure_unit(a, 0);
    assert_eq!(
        mixed.indistinguishable_functions(),
        Some("helper"),
        "the measure reaches a's `helper` through `ok` and b's through `tripled`"
    );
    let same = measure_unit(a, 1);
    assert_eq!(
        same.indistinguishable_functions(),
        None,
        "both pieces reach a's `helper`"
    );
    assert_eq!(
        same.functions
            .iter()
            .filter(|function| function.name == "helper")
            .count(),
        1,
        "a's `helper` is held once"
    );
}
