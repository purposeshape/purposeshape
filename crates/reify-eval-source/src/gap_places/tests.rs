//! What can affect each place where an undetermined verdict's cause can
//! start (PRD 5.3, leaf γ₂ #11837), on the corpus's models.

use std::collections::HashSet;
use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity};

use crate::member_table::MemberTable;
use crate::table_affects::{GapPlace, Source, TableAffects};
use crate::{SourceOutput, compile_entry};

fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("places.ri"), source)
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

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&DefinitionName::new(None, name(definition)))
        .unwrap_or_else(|| panic!("the source defines `{definition}`"))
        .members
}

fn affects<'o>(output: &'o SourceOutput, definition: &str) -> &'o TableAffects {
    &table(output, definition).reads().affects
}

/// The braces table of the sub `sub` of `definition`.
fn braces_affects<'o>(output: &'o SourceOutput, definition: &str, sub: &str) -> &'o TableAffects {
    let sub = name(sub);
    let member = table(output, definition)
        .iter()
        .find(|member| member.name.as_ref() == Some(&sub))
        .unwrap_or_else(|| panic!("`{definition}` declares `{}`", sub.as_str()));
    &member
        .braces
        .as_ref()
        .expect("the sub is written with braces")
        .reads()
        .affects
}

fn member(text: &str) -> GapPlace {
    GapPlace::Member(name(text))
}

fn element(text: &str) -> GapPlace {
    GapPlace::Element(name(text))
}

/// The sources `affects` lists for `place`, as a set; panics, naming the
/// places it does list, where it lists none.
fn sources_of(affects: &TableAffects, place: &GapPlace) -> HashSet<Source> {
    affects
        .place(place)
        .unwrap_or_else(|| {
            let listed: Vec<_> = affects.places.iter().map(|held| &held.place).collect();
            panic!("the table lists no place {place:?}; it lists {listed:#?}")
        })
        .iter()
        .cloned()
        .collect()
}

/// The named sources `list`, as a set.
fn named(list: &[&str]) -> HashSet<Source> {
    list.iter().map(|text| Source::Member(name(text))).collect()
}

const BRACKET_LET: &str = "structure def BracketLet { param load : Force   \
                           param t : Length = auto   constraint t == 5mm   \
                           let stress = load / (t * 20mm)   constraint stress <= 200MPa }\n";

const LET_FORM: &str = "structure def Vent { param w : Length = 2mm }\n\
                        structure def LetForm { param p : Length   param n : Int = auto   \
                        sub xs : List<Vent>   constraint n >= 1   constraint n <= 4   \
                        constraint xs.count == n   let y = xs[3].w + p   \
                        constraint y > 0mm }\n";

const BEAM: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                    constraint k >= len / 2   constraint k <= len }\n";

/// gap-cause-followed-through-let, BracketLet: `stress` reads `t` and
/// `load`, `load` is affected by itself alone, and the verdict on `stress`
/// by both. The unknown `t`'s own place lists what its solve is given too:
/// `load`, which the link `stress <= 200MPa` ties to it.
#[test]
fn a_let_is_affected_by_what_it_reads() {
    let output = accepted(BRACKET_LET);
    let bracket = affects(&output, "BracketLet");
    assert_eq!(
        sources_of(bracket, &member("stress")),
        named(&["t", "load"])
    );
    assert_eq!(sources_of(bracket, &member("load")), named(&["load"]));
    assert_eq!(sources_of(bracket, &member("t")), named(&["t", "load"]));
    assert_eq!(
        sources_of(bracket, &GapPlace::Constraint(1)),
        named(&["t", "load"])
    );
}

/// gap-cause-followed-through-let, LetForm: the element `xs[3]` exists by
/// the count `n` sets, so the element place is affected by `n` (and by
/// `p`, which `n`'s solve is given); `y` reads both, `p` itself alone.
#[test]
fn an_element_read_by_index_is_affected_by_the_count() {
    let output = accepted(LET_FORM);
    let form = affects(&output, "LetForm");
    let element_sources = sources_of(form, &element("xs"));
    assert!(
        element_sources.contains(&Source::Member(name("n"))),
        "the count `n` can affect whether an element exists: {element_sources:?}"
    );
    assert_eq!(element_sources, named(&["n", "p"]));
    assert_eq!(sources_of(form, &member("y")), named(&["n", "p"]));
    assert_eq!(sources_of(form, &member("p")), named(&["p"]));
    assert_eq!(
        sources_of(form, &GapPlace::Constraint(2)),
        named(&["n", "p"]),
        "the verdict on `y > 0mm` is the third constraint, the count giving none"
    );
}

/// candidate-that-makes-the-gap-is-turned-down, S: a division's own
/// operation is a place, affected by what the constraint reads.
#[test]
fn a_constraints_own_operation_is_a_place() {
    let output = accepted(
        "structure def S { param n : Int = auto   constraint n >= 1   constraint n <= 3   \
         constraint 6 / (n - 2) >= 3 }\n",
    );
    let s = affects(&output, "S");
    assert_eq!(sources_of(s, &GapPlace::Constraint(2)), named(&["n"]));
}

/// Specification 2.1: an own unknown's place carries what its solve is
/// given, so a reader above composes through inputs alone.
#[test]
fn an_unknowns_place_carries_what_its_solve_is_given() {
    let output = accepted(BEAM);
    let beam = affects(&output, "Beam");
    assert_eq!(sources_of(beam, &member("k")), named(&["k", "len"]));
    assert_eq!(sources_of(beam, &member("len")), named(&["len"]));
}

/// A constraint with no unit (one not typed `Bool`, which the output keeps
/// in its table with no unit, and reports) gives every source of its table:
/// where the pass cannot tell, an unknown can affect the place.
#[test]
fn a_constraint_with_no_unit_gives_every_source() {
    let source = "structure def Asm { param x : Length = 2mm   param y : Length = 1mm   \
                  param z : Length = 0mm   constraint x >= 1mm   constraint y + 1mm }\n";
    let output = compile_entry(Path::new("places.ri"), source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}"));
    assert!(
        output
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "a constraint not typed `Bool` is reported"
    );
    let asm = affects(&output, "Asm");
    assert_eq!(sources_of(asm, &GapPlace::Constraint(0)), named(&["x"]));
    assert_eq!(
        sources_of(asm, &GapPlace::Constraint(1)),
        named(&["x", "y", "z"])
    );
}

/// A sub's braces table lists its braces constraints' places, numbered
/// among the braces', with sources in the braces' terms: a writer name a
/// braces constraint reads is a source.
#[test]
fn a_braces_table_lists_its_constraints_places() {
    let output = accepted(&format!(
        "{BEAM}structure def Top {{ param s : Length = 3mm   param g : Length = 2mm   \
         sub a : Beam {{ len = g   constraint len <= self.s }} }}\n"
    ));
    let braces = braces_affects(&output, "Top", "a");
    let mut expected = named(&["len"]);
    expected.insert(Source::Writer(name("s")));
    assert_eq!(sources_of(braces, &GapPlace::Constraint(0)), expected);
    assert!(
        braces.place(&GapPlace::Constraint(1)).is_none(),
        "the braces write one constraint: {:#?}",
        braces.places
    );
}
