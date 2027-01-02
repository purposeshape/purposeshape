//! What can affect each place where an undetermined verdict's cause can
//! start (PRD 5.3, leaf γ₂ #11837), on the corpus's models.

use std::collections::HashSet;
use std::path::Path;

use reify_core::Severity;

use crate::affects_test_support::{
    accepted, affects, braces_affects, name, on, place_sources, whole, writer, writer_below,
};
use crate::compile_entry;
use crate::table_affects::{GapPlace, Source, TableAffects};

fn member(text: &str) -> GapPlace {
    GapPlace::Member(name(text))
}

fn element(text: &str) -> GapPlace {
    GapPlace::Element(name(text))
}

/// The sources `affects` lists for `place`, as a set; panics, naming the
/// places it does list, where it lists none.
fn sources_of(affects: &TableAffects, place: &GapPlace) -> HashSet<Source> {
    place_sources(affects, place)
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
        sources_of(bracket, &GapPlace::Constraint(whole(1))),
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
        sources_of(form, &GapPlace::Constraint(whole(2))),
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
    assert_eq!(
        sources_of(s, &GapPlace::Constraint(whole(2))),
        named(&["n"])
    );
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
    assert_eq!(
        sources_of(asm, &GapPlace::Constraint(whole(0))),
        named(&["x"])
    );
    assert_eq!(
        sources_of(asm, &GapPlace::Constraint(whole(1))),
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
    expected.insert(Source::Writer(writer("s")));
    assert_eq!(
        sources_of(braces, &GapPlace::Constraint(whole(0))),
        expected
    );
    assert!(
        place_sources(braces, &GapPlace::Constraint(whole(1))).is_none(),
        "the braces write one constraint: {:#?}",
        braces.places
    );
}

/// A forall block over a keyed collection is a place of its own, affected by
/// what the block reads whichever entry it is at, and by nothing that only
/// one entry is given; and so is its verdict on each entry, affected by what
/// that entry is given too. So in an instance's own table, and in a braces
/// table, whose sources are in the braces' terms.
#[test]
fn a_keyed_block_and_each_of_its_verdicts_is_a_place() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Top { param p : Length = 1mm   param q : Length = 1mm   \
         param r : Length = 1mm   param c : Length = 1mm   \
         sub xs : Keyed<Leaf> { \"a\" => { t = p } \"b\" => { t = q } } where c > 0mm   \
         forall e in self.xs: constraint e.t <= r   \
         sub f : Leaf { forall e in self.xs: constraint e.t <= t } }\n",
    );
    let at = |affects, verdict| sources_of(affects, &GapPlace::Constraint(verdict));
    let own = affects(&output, "Top");
    assert_eq!(at(own, whole(0)), named(&["c", "r"]));
    assert_eq!(at(own, on(0, "a")), named(&["c", "r", "p"]));
    assert_eq!(at(own, on(0, "b")), named(&["c", "r", "q"]));
    let braces = braces_affects(&output, "Top", "f");
    let common = [Source::Member(name("t")), Source::Writer(writer("xs"))];
    assert_eq!(at(braces, whole(0)), HashSet::from(common.clone()));
    for key in ["a", "b"] {
        let entry = Source::Writer(writer_below("xs", Some(key), "t"));
        let expected = common.iter().cloned().chain([entry]).collect();
        assert_eq!(at(braces, on(0, key)), expected, "{key}");
    }
}
