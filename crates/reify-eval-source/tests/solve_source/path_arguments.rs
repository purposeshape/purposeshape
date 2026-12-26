//! A path argument's path is resolved hop by hop once every table exists
//! (docs/prds/solve-on-the-core.md D18, leaf ψ₃ #12085): every hop is a
//! single sub, public, of the definition the previous hop reaches, and the
//! last name is a parameter. Each failure is one error of its own code,
//! labelled at the failing hop, naming the hop and the definition it was
//! looked for in.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::SourceOutput;

use crate::common::accepted;

fn compiled(source: &str) -> (SourceOutput, &str) {
    (accepted(Path::new("path_arguments.ri"), source), source)
}

/// Every error in `output`.
fn errors(output: &SourceOutput) -> Vec<&Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect()
}

fn assert_no_error(source: &str) {
    let (output, _) = compiled(source);
    let errors = errors(&output);
    assert!(
        errors.is_empty(),
        "the path is accepted: {errors:#?}\n{source}"
    );
}

/// The one error of `source`, asserted to be of `code`, labelled at the hop
/// `hop`, and to name each of `named` in its message.
fn assert_one_error(source: &str, code: DiagnosticCode, hop: &str, named: &[&str]) -> String {
    let (output, source) = compiled(source);
    let errors = errors(&output);
    assert_eq!(errors.len(), 1, "one error: {errors:#?}\n{source}");
    let error = errors[0];
    assert_eq!(error.code, Some(code), "{error:#?}");
    let label = error
        .labels
        .first()
        .unwrap_or_else(|| panic!("the error is labelled: {error:?}"));
    assert_eq!(
        &source[label.span.start as usize..label.span.end as usize],
        hop,
        "labelled at the failing hop: {error:#?}"
    );
    for needle in named {
        assert!(
            error.message.contains(needle),
            "the message names {needle:?}: {}",
            error.message
        );
    }
    error.message.clone()
}

const LEAF: &str = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                    constraint t <= 9mm   pub let mass = t * 2 }\n";

#[test]
fn a_hop_that_names_no_member_is_an_error_naming_it_and_its_definition() {
    assert_one_error(
        "structure def LeafW { param w : Length = 3mm }\n\
         structure def MidW  { sub leaf : LeafW }\n\
         structure def Outer { sub mid : MidW }\n\
         structure def BadHop { sub s : Outer { mid.bogus.w = 7mm } }\n",
        DiagnosticCode::PathHopNamesNoMember,
        "bogus",
        &["`bogus`", "`MidW`"],
    );
}

#[test]
fn a_hop_that_is_a_let_is_not_a_single_sub() {
    let source = format!(
        "{LEAF}structure def MidL  {{ pub let leaf = Leaf() }}\n\
         structure def TopV3Plain {{ sub m : MidL {{ leaf.t = 5mm }} }}\n"
    );
    assert_one_error(
        &source,
        DiagnosticCode::PathHopNotASingleSub,
        "leaf",
        &["`leaf`", "`MidL`", "a `let`"],
    );
}

#[test]
fn a_hop_that_is_a_parameter_holding_a_structure_value_is_not_a_single_sub() {
    assert_one_error(
        "structure def LeafQ { param t : Length = 3mm }\n\
         structure def MidP { param leaf : LeafQ = LeafQ() }\n\
         structure def TopP { sub m : MidP { leaf.t = 5mm } }\n",
        DiagnosticCode::PathHopNotASingleSub,
        "leaf",
        &["`leaf`", "`MidP`", "a parameter"],
    );
}

#[test]
fn a_hop_that_is_a_port_is_not_a_single_sub() {
    assert_one_error(
        "trait Signal {}\n\
         structure def MidPort { port leaf : out Signal { param t : Length = 1mm } }\n\
         structure def TopPort { sub m : MidPort { leaf.t = 5mm } }\n",
        DiagnosticCode::PathHopNotASingleSub,
        "leaf",
        &["`leaf`", "`MidPort`", "a port"],
    );
}

#[test]
fn a_last_name_that_is_a_let_cannot_be_set_from_outside() {
    assert_one_error(
        "structure def LeafX { let x : Length = auto   constraint x >= 3mm   \
         constraint x <= 9mm   pub let mass = x * 2 }\n\
         structure def MidX  { sub leaf : LeafX }\n\
         structure def TopXPlain { sub m : MidX { leaf.x = 5mm } }\n",
        DiagnosticCode::PathLastNameIsLet,
        "x",
        &["`x`", "`LeafX`"],
    );
}

#[test]
fn a_last_name_that_is_a_sub_names_no_parameter() {
    let source = format!(
        "{LEAF}structure def Mid {{ sub leaf : Leaf }}\n\
         structure def Outer {{ sub mid : Mid }}\n\
         structure def Top {{ sub o : Outer {{ mid.leaf = 5mm }} }}\n"
    );
    assert_one_error(
        &source,
        DiagnosticCode::SubArgumentNamesNoParameter,
        "leaf",
        &["`mid.leaf`", "`Mid`"],
    );
}

#[test]
fn a_last_name_that_names_nothing_names_no_parameter() {
    let source = format!(
        "{LEAF}structure def Mid {{ sub leaf : Leaf }}\n\
         structure def Top {{ sub m : Mid {{ leaf.nothing = 5mm }} }}\n"
    );
    assert_one_error(
        &source,
        DiagnosticCode::SubArgumentNamesNoParameter,
        "nothing",
        &["`leaf.nothing`", "`Leaf`"],
    );
}

#[test]
fn a_hop_through_a_private_sub_is_an_error() {
    let source = format!(
        "{LEAF}structure def MidPriv {{ priv sub leaf : Leaf }}\n\
         structure def Top {{ sub m : MidPriv {{ leaf.t = 5mm }} }}\n"
    );
    assert_one_error(
        &source,
        DiagnosticCode::PathHopPrivateSub,
        "leaf",
        &["`leaf`", "`MidPriv`"],
    );
}

#[test]
fn a_hop_through_a_list_collection_is_not_accepted_yet() {
    let message = assert_one_error(
        "structure def Rib  { param t : Length = auto   constraint t >= 2mm   \
         constraint t <= 10mm   pub let mass = t * 2 }\n\
         structure def Deck { sub ribs : List<Rib>   constraint ribs.count == 3 }\n\
         structure def TopRPlain { sub d : Deck { ribs.t = 5mm } }\n",
        DiagnosticCode::PathHopCollectionNotAccepted,
        "ribs",
        &["`ribs`", "`Deck`", "not accepted yet", "name", "#12090"],
    );
    assert!(
        message.contains("sub"),
        "the message says to name the subs: {message}"
    );
}

#[test]
fn a_hop_through_a_keyed_collection_is_not_accepted_yet() {
    assert_one_error(
        "structure def Rib { param t : Length = 3mm }\n\
         structure def DeckK { sub ks : Keyed<Rib> { \"a\" => { t = 4mm } } }\n\
         structure def TopK { sub d : DeckK { ks.t = 5mm } }\n",
        DiagnosticCode::PathHopCollectionNotAccepted,
        "ks",
        &["`ks`", "`DeckK`", "not accepted yet", "#12090"],
    );
}

#[test]
fn a_path_through_single_subs_to_a_parameter_is_accepted() {
    assert_no_error(
        "structure def LeafW { param w : Length = 3mm }\n\
         structure def MidW  { sub leaf : LeafW }\n\
         structure def Outer { sub mid : MidW }\n\
         structure def UsePath { sub s : Outer { mid.leaf.w = 7mm } }\n",
    );
}

#[test]
fn a_path_through_a_guarded_sub_is_accepted() {
    assert_no_error(&format!(
        "{LEAF}structure def MidG  {{ param has_leaf : Bool = true   sub leaf : Leaf where has_leaf }}\n\
         structure def TopP1 {{ sub m : MidG {{ leaf.t = 5mm }} }}\n"
    ));
}

#[test]
fn a_path_through_a_sub_declared_in_a_where_branch_is_accepted() {
    assert_no_error(&format!(
        "{LEAF}structure def MidB {{\n    \
             param on : Bool = true\n    \
             where on {{ sub leaf : Leaf }}\n\
         }}\n\
         structure def TopB {{ sub m : MidB {{ leaf.t = 5mm }} }}\n"
    ));
}

#[test]
fn a_last_name_that_is_a_guarded_or_auto_defaulted_parameter_is_accepted() {
    assert_no_error(
        "structure def LeafG { param on : Bool = true   param t : Length = 3mm where on   \
         param u : Length = auto   constraint u >= 1mm }\n\
         structure def Mid { sub leaf : LeafG }\n\
         structure def Top { sub m : Mid { leaf.t = 5mm   leaf.u = 2mm } }\n",
    );
}

#[test]
fn a_bad_path_in_a_traits_sub_is_reported_once_however_many_definitions_conform() {
    let source = format!(
        "{LEAF}structure def Mid {{ sub leaf : Leaf }}\n\
         trait Holds {{\n    \
             sub m : Mid {{ bogus.t = 1mm }}\n\
         }}\n\
         structure def A : Holds {{}}\n\
         structure def B : Holds {{}}\n"
    );
    assert_one_error(
        &source,
        DiagnosticCode::PathHopNamesNoMember,
        "bogus",
        &["`bogus`", "`Mid`"],
    );
}
