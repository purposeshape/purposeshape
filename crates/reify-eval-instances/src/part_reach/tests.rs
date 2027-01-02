//! The one composition of the relation for a part (PRD 5.3, leaf γ₂
//! #11837), at the owner and one level below, over problems the host
//! answers from source alone.

use std::collections::BTreeMap;

use reify_core::{PathElement, PathKey, PathName, PathStep};
use reify_eval_core::Step;

use super::{Affects, DirectReach, PartReach, held, reach_at};
use crate::affect::{
    Affectors, Input, ObjectiveRelation, Place, PlaceRelation, ProblemRelation, Reach,
    TermRelation, UnknownAffects,
};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::relation_index::RelationIndex;
use crate::relation_steps::{assert_costs_what_is_listed, taken_by};
use crate::step_map;
use crate::test_support::{Wide, relation_in, wide_group};

/// gap-cause-followed-through-let's LetForm and BracketLet, an `Asm`
/// giving two Beams each its own unknown by a call-form argument, and a
/// `Holder` with two instances its `let`s make and a sub.
const MODELS: &str = "structure def Vent { param w : Length = 2mm }\n\
     structure def LetForm { param p : Length   param n : Int = auto   sub xs : List<Vent>   \
     constraint n >= 1   constraint n <= 4   constraint xs.count == n   let y = xs[3].w + p   \
     constraint y > 0mm }\n\
     structure def BracketLet { param load : Force   param t : Length = auto   \
     constraint t == 5mm   let stress = load / (t * 20mm)   constraint stress <= 200MPa }\n\
     structure def Beam { param len : Length   param k : Length = auto   \
     constraint k >= len / 2   constraint k <= len }\n\
     structure def Asm { param u : Length = auto   param v : Length = auto   \
     sub b = Beam(len: u)   sub c = Beam(len: v) }\n\
     structure def Plate { param t : Length = 3mm   constraint t >= 3mm }\n\
     structure def Holder { param w : Length = 2mm   let d = Plate(t: w)   \
     let e = Plate(t: 4mm)   sub b = Beam(len: 1mm) }\n";

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The relation the host answers with the problem at `path` of [`MODELS`].
fn relation(root: &str, path: &str) -> ProblemRelation {
    relation_in(MODELS, root, path)
}

fn unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

fn constraint(k: u64) -> ConstraintName {
    ConstraintName::below_owner(vec![step_map::constraint(k)])
}

fn member(text: &str) -> Place {
    Place::Member(name(text))
}

/// At the owner, BracketLet's part {t} counts both constraints and can
/// affect `stress`, not `load`; the empty part counts nothing and affects
/// nothing.
#[test]
fn at_the_owner_a_part_counts_what_its_unknowns_reach() {
    let relation = relation("BracketLet", "BracketLet/problem");
    let part = PartReach::of_part(&[unknown("t")]);
    assert_eq!(part.counting(&relation), [constraint(0), constraint(1)]);
    assert_eq!(part.affects(&relation, &member("stress")), Affects::Yes);
    assert_eq!(part.affects(&relation, &member("load")), Affects::No);

    let none = PartReach::of_part(&[]);
    assert!(none.counting(&relation).is_empty());
    for listed in &relation.places {
        assert_eq!(
            none.affects(&relation, &listed.place),
            Affects::No,
            "{listed:?}"
        );
    }
}

/// One level below: the part {u} reaches `b` through its input `len`, not
/// `c`; at `b`, narrowed to `len`, both of Beam's constraints count and
/// `k`, whose solve is given `len`, is affected. So a gap at `b.k` can be
/// affected by `u`, and one at `c.k` cannot.
#[test]
fn below_the_owner_a_part_reaches_through_inputs() {
    let owner = relation("Asm", "Asm/problem");
    let part = PartReach::of_part(&[unknown("u")]);
    let below = part.below(&RelationIndex::of(&owner));
    let named: Vec<&Vec<PathStep>> = below.iter().map(|(steps, _)| steps).collect();
    assert_eq!(named, [&vec![PathStep::Member(name("b"))]], "{below:#?}");
    let at_b = reach_at(&part, &below, &[PathStep::Member(name("b"))])
        .unwrap_or_else(|| panic!("the part reaches `b`: {below:#?}"));
    let PartReach::Moving { unknowns, inputs } = &at_b else {
        panic!("`b` is reached through its inputs: {at_b:?}");
    };
    assert!(unknowns.is_empty(), "{at_b:?}");
    assert!(inputs.contains(&Input::Parameter(name("len"))), "{at_b:?}");
    assert_eq!(
        reach_at(&part, &below, &[PathStep::Member(name("c"))]),
        None
    );

    let b = relation("Asm", "Asm.b/problem");
    assert_eq!(at_b.counting(&b), [constraint(0), constraint(1)]);
    assert_eq!(at_b.affects(&b, &member("k")), Affects::Yes);
}

/// An unknown that sets a list collection's count reaches it whole: every
/// element below is reached whole, and at an instance reached whole every
/// constraint counts and every place is affected.
#[test]
fn a_count_reaches_every_element_whole() {
    let owner = relation("LetForm", "LetForm/problem");
    let part = PartReach::of_part(&[unknown("n")]);
    let below = part.below(&RelationIndex::of(&owner));
    let element = [
        PathStep::Member(name("xs")),
        PathStep::Element(PathElement::Index(3)),
    ];
    assert_eq!(
        reach_at(&part, &below, &element),
        Some(PartReach::Whole),
        "{below:#?}"
    );
    assert_eq!(
        part.affects(&owner, &Place::Element(name("xs"))),
        Affects::Yes
    );

    let beam = relation("Asm", "Asm.b/problem");
    assert_eq!(
        PartReach::Whole.counting(&beam),
        [constraint(0), constraint(1)]
    );
    for listed in &beam.places {
        assert_eq!(
            PartReach::Whole.affects(&beam, &listed.place),
            Affects::Yes,
            "{listed:?}"
        );
    }
    assert_eq!(
        reach_at(&PartReach::Whole, &[], &[PathStep::Member(name("b"))]),
        Some(PartReach::Whole)
    );
}

/// The steps of the verdict of `block` on the entry `key`.
fn on(block: &Step, key: &str) -> Vec<Step> {
    let entry = step_map::element(&PathElement::Key(PathKey::new(key)));
    vec![block.clone(), entry]
}

/// A relation in which the unknown `u` reaches the verdict of `block`, over a
/// keyed collection, on the entry "a", and nothing reaches the one on "b".
fn reaching_one_entry(block: &Step) -> ProblemRelation {
    let place = |steps: Vec<Step>, by: &[&str]| PlaceRelation {
        place: Place::Constraint(ConstraintName::below_owner(steps)),
        affected_by: Affectors {
            unknowns: by.iter().map(|text| unknown(text)).collect(),
            inputs: Vec::new(),
        },
    };
    ProblemRelation {
        unknowns: vec![UnknownAffects {
            unknown: unknown("u"),
            reach: Reach {
                constraints: vec![ConstraintName::below_owner(on(block, "a"))],
                below: Vec::new(),
            },
            directly: Vec::new(),
        }],
        places: vec![
            place(vec![block.clone()], &[]),
            place(on(block, "a"), &["u"]),
            place(on(block, "b"), &[]),
        ],
        ..ProblemRelation::default()
    }
}

/// A block's verdict on one entry counts for the unknown that reaches that
/// entry, and its verdict on another does not; something of the block counts,
/// so a reader that goes by constraint takes the block. Reached whole, every
/// verdict of it counts. A block listed by its own name counts at every
/// element.
#[test]
fn one_entry_s_verdict_counts_without_the_others() {
    for block in [step_map::constraint(0), step_map::braces_constraint(0)] {
        let relation = reaching_one_entry(&block);
        let [whole, on_a, on_b] = [vec![block.clone()], on(&block, "a"), on(&block, "b")]
            .map(ConstraintName::below_owner);
        let part = PartReach::of_part(&[unknown("u")]);
        assert_eq!(part.counting(&relation), std::slice::from_ref(&on_a));
        let counted = part.counted(&relation);
        assert!(counted.any_of(&whole), "something of {block:?} counts");
        assert!(counted.verdict(&on_a) && !counted.verdict(&on_b));
        assert!(!counted.any_of(&constraint(1)));
        let counted = PartReach::Whole.counted(&relation);
        assert!(counted.any_of(&whole) && counted.verdict(&on_a) && counted.verdict(&on_b));

        let mut listed_whole = relation;
        listed_whole.unknowns[0].reach.constraints = vec![whole.clone()];
        let counted = part.counted(&listed_whole);
        assert!(counted.any_of(&whole) && counted.verdict(&on_a) && counted.verdict(&on_b));
    }
}

/// A gap that starts at a block's verdict on an entry is at that entry's
/// place, which the part may not affect where it affects another's; one at a
/// list's element or a set's member is at the block's, which names them all.
#[test]
fn a_place_at_a_block_s_entry_is_the_entry_s_and_at_any_other_element_the_block_s() {
    for block in [step_map::constraint(0), step_map::braces_constraint(0)] {
        let relation = reaching_one_entry(&block);
        let part = PartReach::of_part(&[unknown("u")]);
        for (key, affects) in [("a", Affects::Yes), ("b", Affects::No)] {
            let (holder, place) = held(&on(&block, key)).expect("a verdict is held");
            assert!(holder.is_empty(), "{holder:?}");
            assert_eq!(
                place,
                Place::Constraint(ConstraintName::below_owner(on(&block, key)))
            );
            assert_eq!(part.affects(&relation, &place), affects, "{key}");
        }
        let second = step_map::element(&PathElement::Index(1));
        let of_block = Place::Constraint(ConstraintName::below_owner(vec![block.clone()]));
        assert_eq!(held(&[block.clone(), second]), Some((Vec::new(), of_block)));
    }
}

/// A place the relation does not list answers `Unlisted`, never "no":
/// where it cannot tell, an unknown can affect.
#[test]
fn a_place_the_relation_does_not_list_is_unlisted() {
    let relation = relation("BracketLet", "BracketLet/problem");
    let part = PartReach::of_part(&[unknown("t")]);
    assert_eq!(
        part.affects(&relation, &member("nowhere")),
        Affects::Unlisted
    );
    assert_eq!(
        PartReach::of_part(&[]).affects(&relation, &member("nowhere")),
        Affects::Unlisted
    );
}

/// Reproduces defect `review:11837:19d830ff9f60`: below an instance reached
/// whole, every instance one level below is reached whole, a `let`-made
/// one included, whether or not a source reaches it. No source reaches
/// `e`, made with a literal argument.
#[test]
fn below_an_instance_reached_whole_every_instance_one_level_below_is_reached_whole() {
    let holder = relation("Holder", "Holder/problem");
    let below = PartReach::Whole.below(&RelationIndex::of(&holder));
    let made_at = |steps: &[PathStep], at: &str| {
        matches!(
            steps,
            [PathStep::Member(member), PathStep::Made(_)] if member.as_str() == at
        )
    };
    let reached = |what: &str, is: &dyn Fn(&[PathStep]) -> bool| {
        let named: Vec<&PartReach> = below
            .iter()
            .filter(|(steps, _)| is(steps))
            .map(|(_, reach)| reach)
            .collect();
        assert_eq!(
            named,
            [&PartReach::Whole],
            "Whole below Holder names {what} once, whole: {below:#?}"
        );
    };
    reached("[.d, made(_)]", &|steps| made_at(steps, "d"));
    reached("[.e, made(_)]", &|steps| made_at(steps, "e"));
    reached("[.b]", &|steps| steps == [PathStep::Member(name("b"))]);
    let sourced = holder
        .unknowns
        .iter()
        .map(|listed| &listed.reach)
        .chain(holder.inputs.iter().map(|given| &given.reach));
    for reach in sourced {
        assert!(
            !reach.below.iter().any(|at| made_at(&at.steps, "e")),
            "no source reaches `e`: {reach:#?}"
        );
    }
    assert!(
        PartReach::of_part(&[])
            .below(&RelationIndex::of(&holder))
            .is_empty(),
        "the empty part reaches nothing below Holder"
    );
}

/// `minimize len` of a `BeamL` whose `len` its holder gives `auto`; and
/// `minimize k` of a `Beam` whose own unknown `k` its `len` bounds, and of
/// a `BeamW` whose `k` only its parameter `w` bounds, `w` given by its
/// holder (leaf ζ #11842).
const OBJECTIVES: &str = "structure def BeamL { param len : Length   constraint len >= 10mm   \
     constraint len <= 100mm   minimize len }\n\
     structure def Beam { param len : Length   param k : Length = auto   \
     constraint k >= len / 2   constraint k <= len   minimize k }\n\
     structure def AsmY { sub a : BeamL { len = auto }   let y : Length = auto   \
     constraint y <= self.a.len }\n\
     structure def AsmK { sub a : Beam { len = auto } }\n\
     structure def BeamW { param len : Length   param w : Length   \
     param k : Length = auto   constraint k >= w / 2   constraint k <= w   \
     constraint len >= 1mm   minimize k }\n\
     structure def AsmW { sub a : BeamW { len = auto   w = 4mm } }\n";

/// The relation the host answers with the problem at `path` of
/// [`OBJECTIVES`].
fn objectives_relation(root: &str, path: &str) -> ProblemRelation {
    relation_in(OBJECTIVES, root, path)
}

/// A part reaching an instance through an argument reads directly an
/// objective of it that reads that argument's parameter, and not one that
/// reaches the parameter only through the instance's own solve, which it
/// still uses (specification 1, "Reads directly").
#[test]
fn a_part_reaching_an_instance_through_an_argument_reads_directly_only_what_reads_it() {
    let through_len = PartReach::Moving {
        unknowns: Vec::new(),
        inputs: vec![Input::Parameter(name("len"))],
    };
    let beam_l = objectives_relation("AsmY", "AsmY.a/problem");
    assert_eq!(through_len.uses(&RelationIndex::of(&beam_l)), [(0, 0)]);
    assert!(through_len.meets(&beam_l.objectives[0].reads_directly));
    let beam = objectives_relation("AsmK", "AsmK.a/problem");
    assert_eq!(
        through_len.uses(&RelationIndex::of(&beam)),
        [(0, 0)],
        "`minimize k` is used for `len`"
    );
    assert!(
        !through_len.meets(&beam.objectives[0].reads_directly),
        "`minimize k` reaches `len` only through Beam's own solve"
    );
    assert!(PartReach::Whole.meets(&beam.objectives[0].reads_directly));
    assert!(!PartReach::of_part(&[]).meets(&beam_l.objectives[0].reads_directly));
}

/// The negative of `minimize k` used for `len`: `BeamW`'s own unknown `k`
/// is bounded only by its parameter `w`, which a part moving `len` does not
/// move, so the relation's place for `k` names no input the part moves and
/// the term is not used. Used, it would add a writer, shifting every rank's
/// number, and an undefined `k` could leave the rank undetermined.
#[test]
fn an_unknown_whose_answer_no_input_the_part_moves_can_affect_uses_no_term() {
    let through_len = PartReach::Moving {
        unknowns: Vec::new(),
        inputs: vec![Input::Parameter(name("len"))],
    };
    let beam_w = objectives_relation("AsmW", "AsmW.a/problem");
    assert_eq!(
        through_len.uses(&RelationIndex::of(&beam_w)),
        [],
        "`minimize k` is not used where only `w` bounds `k`"
    );
    let through_w = PartReach::Moving {
        unknowns: Vec::new(),
        inputs: vec![Input::Parameter(name("w"))],
    };
    assert_eq!(
        through_w.uses(&RelationIndex::of(&beam_w)),
        [(0, 0)],
        "a part moving `w` uses it"
    );
}

/// An unknown a term names that an instance below holds (`b.k`, as a
/// claim followed down a path names one, #12087) is one whose place this
/// relation does not list: the relation's own place `k`, which names no
/// input the part moves, is not it. So the pass cannot tell from here what
/// can affect its answer, and it counts: a part moving `p` uses the term.
/// Over-using a term is the safe side of "where it cannot tell, it counts".
/// A part of another unknown, which moves no input, does not use it: what is
/// not told is whether an input it moves can affect the answer.
#[test]
fn an_unknown_held_deeper_counts_for_where_it_cannot_tell_it_counts() {
    let held_by_b = UnknownName::below_owner(vec![
        step_map::member(&name("b")),
        step_map::member(&name("k")),
    ]);
    let names = |unknowns: Vec<UnknownName>| Affectors {
        unknowns,
        inputs: Vec::new(),
    };
    let relation = ProblemRelation {
        objectives: vec![ObjectiveRelation {
            terms: vec![TermRelation {
                affected_by: names(vec![held_by_b]),
            }],
            reads_directly: Affectors::default(),
        }],
        places: vec![PlaceRelation {
            place: member("k"),
            affected_by: names(vec![unknown("k")]),
        }],
        ..ProblemRelation::default()
    };
    let through_p = PartReach::Moving {
        unknowns: Vec::new(),
        inputs: vec![Input::Parameter(name("p"))],
    };
    assert_eq!(through_p.uses(&RelationIndex::of(&relation)), [(0, 0)]);
    let of_another = PartReach::of_part(&[unknown("q")]);
    assert_eq!(
        of_another.uses(&RelationIndex::of(&relation)),
        [],
        "a part that moves no input uses no term through an answer"
    );
    let own_k = ProblemRelation {
        objectives: vec![ObjectiveRelation {
            terms: vec![TermRelation {
                affected_by: names(vec![unknown("k")]),
            }],
            reads_directly: Affectors::default(),
        }],
        ..relation
    };
    assert_eq!(
        through_p.uses(&RelationIndex::of(&own_k)),
        [],
        "the relation's own `k`, whose place names no input the part moves, is not used"
    );
}

/// `Beam`, which decides its own `k` from its `len`; objectives that read
/// what they are given, one and two subs down; and an objective that reads
/// both it is given (introduced by #13160).
const BELOW_A_SOLVE: &str = "structure def Beam { param len : Length   \
     param k : Length = auto   constraint k >= 0mm   constraint k <= len   minimize k }\n\
     structure def Flat { param t : Length = 5mm   minimize min(t, 5mm) }\n\
     structure def Mid { sub leaf : Flat }\n\
     structure def Plain { param t : Length = 1mm }\n\
     structure def Both { param s : Length = 1mm   param t : Length = 1mm   minimize s + t }\n";

/// Of the unknowns `part` of `Top`, in [`BELOW_A_SOLVE`] and `written`,
/// those the first objective of the instance `below` names, one sub at a
/// time from `Top`, is read directly by; asserts that the part uses that
/// objective there, so that what is not read directly is used and read only
/// through another solve's answer.
fn read_directly_below(written: &str, part: &[&str], below: &[&str]) -> Vec<UnknownName> {
    let source = format!("{BELOW_A_SOLVE}{written}\n");
    let at = |depth: usize| {
        let instance = [&["Top"], &below[..depth]].concat().join(".");
        relation_in(&source, "Top", &format!("{instance}/problem"))
    };
    let part: Vec<UnknownName> = part.iter().map(|text| unknown(text)).collect();
    let mut reach = PartReach::of_part(&part);
    let mut direct = DirectReach::of_part(&part);
    for (depth, sub) in below.iter().enumerate() {
        let steps = [PathStep::Member(name(sub))];
        let relation = at(depth);
        let found = reach.below(&RelationIndex::of(&relation));
        reach = reach_at(&reach, &found, &steps)
            .unwrap_or_else(|| panic!("the part reaches `{sub}` in {written}: {found:#?}"));
        direct = direct.below(&relation).at(&steps);
    }
    let relation = at(below.len());
    assert_eq!(
        reach.uses(&RelationIndex::of(&relation)).first(),
        Some(&(0, 0)),
        "the part uses the objective of {below:?} in {written}"
    );
    direct.read_directly_by(&relation.objectives[0])
}

/// An objective any number of levels below is read directly only by what
/// reaches it past no solve: by name and by path, through an input of the
/// instance between, and by a name its braces read. Each pair is one
/// objective given the unknown itself and given what a solve decides from
/// it.
#[test]
fn an_objective_below_is_read_directly_only_by_what_reaches_it_past_no_solve() {
    let u = "let u : Length = auto";
    let inner = |rest: &str| {
        format!(
            "structure def Inner {{ param v : Length = 20mm   sub a : Beam {{ len = self.v }}   \
             {rest} }}\nstructure def Top {{ {u}   sub o : Inner {{ v = self.u }} }}"
        )
    };
    let beside = |rest: &str| {
        format!("structure def Top {{ {u}   sub a : Beam {{ len = self.u }}   {rest} }}")
    };
    let braces = |read: &str| {
        format!(
            "let w = self.a.k   sub p : Plain {{ constraint t >= self.{read} - 200mm   \
             minimize min(self.{read}, 5mm) }}"
        )
    };
    for (directly, through_a_solve, below) in [
        (
            inner("sub p : Flat { t = self.v }"),
            inner("sub p : Flat { t = self.a.k }"),
            &["o", "p"][..],
        ),
        (
            beside("sub m : Mid { leaf.t = self.u }"),
            beside("sub m : Mid { leaf.t = self.a.k }"),
            &["m", "leaf"],
        ),
        (
            inner("sub m : Mid { leaf.t = self.v }"),
            inner("sub m : Mid { leaf.t = self.a.k }"),
            &["o", "m", "leaf"],
        ),
        (inner(&braces("v")), inner(&braces("w")), &["o", "p"]),
    ] {
        assert_eq!(
            read_directly_below(&directly, &["u"], below),
            [unknown("u")],
            "{directly}"
        );
        assert_eq!(
            read_directly_below(&through_a_solve, &["u"], below),
            [],
            "{through_a_solve}"
        );
    }
}

/// Two unknowns of one part stay apart where they reach one instance by
/// different inputs: of an objective that reads both inputs, only the one
/// whose value comes in past no solve reads it directly, whichever is
/// listed first.
#[test]
fn each_unknown_of_a_part_reads_directly_by_its_own_route() {
    let written = "structure def Top { let u : Length = auto   let b : Length = auto   \
                   sub a : Beam { len = self.b }   sub p : Both { s = self.u   t = self.a.k } }";
    for part in [["u", "b"], ["b", "u"]] {
        assert_eq!(
            read_directly_below(written, &part, &["p"]),
            [unknown("u")],
            "{part:?}"
        );
    }
    let both = written.replace("self.a.k", "self.a.k + self.b");
    assert_eq!(
        read_directly_below(&both, &["u", "b"], &["p"]),
        [unknown("u"), unknown("b")],
        "by any one direct route, whatever other it has"
    );
}

/// The steps `compose` takes over the relation of `shape` with `m` unknowns
/// in its chain, given that relation and the chain's group.
fn steps_of(shape: Wide, m: usize, compose: fn(&ProblemRelation, &[UnknownName])) -> u64 {
    let relation = shape.problem(m).relation;
    let group = wide_group(&relation);
    taken_by(|| compose(&relation, &group)).1
}

fn each_unknown_below(relation: &ProblemRelation, group: &[UnknownName]) {
    DirectReach::of_part(group).below(relation);
}

fn the_part_below(relation: &ProblemRelation, group: &[UnknownName]) {
    PartReach::of_part(group).below(&RelationIndex::of(relation));
}

fn what_counts_for_the_part(relation: &ProblemRelation, group: &[UnknownName]) {
    PartReach::of_part(group).counting(relation);
}

fn the_terms_the_part_uses(relation: &ProblemRelation, group: &[UnknownName]) {
    PartReach::of_part(group).uses(&RelationIndex::of(relation));
}

fn who_reads_what_the_part_uses(relation: &ProblemRelation, group: &[UnknownName]) {
    let used = PartReach::of_part(group).uses(&RelationIndex::of(relation));
    let readers = DirectReach::of_part(group).readers(relation, &used);
    assert_eq!(readers, BTreeMap::from([(0, group.to_vec())]));
}

/// What M joined unknowns reach one level below, each alone and as one
/// part, and what counts for the part, cost what the relation lists, M
/// squared: no unknown walks what the others are listed at.
#[test]
fn composing_a_wide_part_one_level_down_costs_what_the_relation_lists() {
    for shape in Wide::ALL {
        for (what, compose) in [
            ("each unknown below", each_unknown_below as fn(&_, &_)),
            ("the part below", the_part_below),
            ("what counts for the part", what_counts_for_the_part),
        ] {
            assert_costs_what_is_listed(&format!("{what} in {shape:?}"), |m| {
                steps_of(shape, m, compose)
            });
        }
    }
}

/// The terms a part of M joined unknowns uses, of an objective of M squared
/// terms that reads them all directly, and who reads it so cost what the
/// relation lists too: who reads the objective is not asked for each term.
#[test]
fn the_terms_a_wide_part_uses_cost_what_the_relation_lists() {
    for (what, compose) in [
        (
            "the terms the part uses",
            the_terms_the_part_uses as fn(&_, &_),
        ),
        ("who reads what the part uses", who_reads_what_the_part_uses),
    ] {
        assert_costs_what_is_listed(&format!("{what} in DenseTerms"), |m| {
            steps_of(Wide::DenseTerms, m, compose)
        });
    }
}
