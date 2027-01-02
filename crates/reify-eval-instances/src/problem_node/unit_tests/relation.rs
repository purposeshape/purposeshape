//! The relation a problem carries for its actual arguments and braces (PRD
//! solve-on-the-core 5.3, leaf γ₁ #11836): for each unknown it lists and
//! each input it is given, the constraints that count, own and one level
//! below, and each instance below it reaches; each objective's terms and
//! what reads it directly; and what each written argument reads of
//! unknowns. Built from source alone, as the rest of the problem is.

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, InstancePath, PathName, PathStep,
};
use reify_eval_source::{HandedPath, WriterRead};

use super::models::{GAP_MODELS, SOURCE, answered_relation, frames, name, problem, root_problem};
use crate::affect::{
    Affectors, ArgumentRead, Input, ObjectiveRelation, Place, ProblemRelation, Reach, Reached,
};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::given_arguments::GivenArguments;
use crate::part_reach::{PartReach, reach_at};
use crate::relation_index::RelationIndex;
use crate::relation_steps::{assert_costs_what_is_listed, taken_by};
use crate::step_map;
use crate::test_support::{
    Wide, compiled, in_entry, length, opened_with, problem_in, written_problem,
};
use crate::{Host, HostAnswer, MemberKinds, Settings};

/// owner-constraint-reads-child-member-the-unknown-cannot-affect, its sub
/// form and its value form, and instance-made-behind-named-function's
/// named function, with the value form's constraint on `d.w` beside it.
const OWNERS: &str = "structure def Plate { param t : Length   param w : Length = 1mm   \
                      constraint w >= 2mm }\n\
     fn mk(v : Length) -> Plate { Plate(t: v) }\n\
     structure def AsmS { let u : Length = auto   constraint u == 20mm   sub d : Plate { t = u \
     }   constraint self.d.t <= 30mm   constraint self.d.w >= 2mm }\n\
     structure def AsmV { let u : Length = auto   constraint u == 20mm   let d = Plate(t: u)   \
     constraint d.t <= 30mm   constraint d.w >= 2mm }\n\
     structure def AsmN { let u : Length = auto   constraint u == 20mm   let d = mk(u)   \
     constraint d.t <= 30mm   constraint d.w >= 2mm }\n";

/// The typed steps of `text`, written as a path's steps after its root:
/// `/constraint[0]`, `.d/made[0]/constraint[0]`.
fn at(text: &str) -> Vec<PathStep> {
    format!("Root{text}")
        .parse::<InstancePath>()
        .unwrap_or_else(|error| panic!("{text} is a path's steps: {error}"))
        .steps()
        .to_vec()
}

fn member_unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

/// What the named unknown `member` of `relation` reaches.
fn reach_of<'r>(relation: &'r ProblemRelation, member: &str) -> &'r Reach {
    relation
        .of_unknown(&member_unknown(member))
        .unwrap_or_else(|| panic!("the relation lists `{member}`: {relation:#?}"))
}

/// The typed steps of each constraint `reach` counts, in its order.
fn counted(reach: &Reach) -> Vec<Vec<PathStep>> {
    reach
        .constraints
        .iter()
        .map(ConstraintName::typed)
        .collect()
}

/// Each instance below `reach` reaches, with the inputs it reaches there,
/// or `None` where it is reached whole.
fn below(reach: &Reach) -> Vec<(Vec<PathStep>, Option<Vec<Input>>)> {
    reach
        .below
        .iter()
        .map(|below| {
            let inputs = match &below.reached {
                Reached::Whole => None,
                Reached::Inputs(inputs) => Some(inputs.clone()),
            };
            (below.steps.clone(), inputs)
        })
        .collect()
}

/// The input the parameter `parameter` is.
fn param(parameter: &str) -> Input {
    Input::Parameter(name(parameter))
}

/// The input a value handed into the instance by `path` (`leaf.t`) is.
fn handed(path: &str) -> Input {
    let mut names: Vec<PathName> = path.split('.').map(name).collect();
    let parameter = names.pop().expect("a path names its parameter last");
    Input::Handed(HandedPath::new(names, parameter).expect("a handed path passes through a sub"))
}

fn made(chain: &[u64]) -> PathStep {
    PathStep::Made(CallChain::new(chain.to_vec()).expect("a chain of one link or more"))
}

/// The sub form and the value form list the same relation for `u` but for
/// the child's name: `u` counts for its own `u == 20mm` and for the
/// owner's constraint on `d.t`, and reaches the child through `t`; neither
/// the owner's constraint on `d.w` nor the plate's own `w >= 2mm` counts.
#[test]
fn a_sub_and_a_made_value_list_the_same_relation_but_for_the_childs_name() {
    for (definition, child) in [
        ("AsmS", vec![PathStep::Member(name("d"))]),
        ("AsmV", vec![PathStep::Member(name("d")), made(&[0])]),
    ] {
        let problem = root_problem(OWNERS, definition);
        let u = reach_of(&problem.relation, "u");
        assert_eq!(
            counted(u),
            [at("/constraint[0]"), at("/constraint[1]")],
            "{definition}: {u:#?}"
        );
        assert_eq!(below(u), [(child, Some(vec![param("t")]))], "{definition}");
        assert_eq!(problem.relation.unknowns.len(), 1, "{definition}");
        assert!(
            problem.relation.inputs.is_empty(),
            "a root is given nothing: {definition}"
        );
    }
}

/// instance-made-behind-named-function: the pass reads `mk`'s body, so
/// `mk(u)` answers as `Plate(t: u)`, made at the call's site and then the
/// constructor's in the body.
#[test]
fn a_value_made_behind_a_named_function_lists_the_constructor_forms_relation() {
    let named = root_problem(OWNERS, "AsmN");
    let inline = root_problem(OWNERS, "AsmV");
    let u = reach_of(&named.relation, "u");
    assert_eq!(counted(u), counted(reach_of(&inline.relation, "u")));
    assert_eq!(
        below(u),
        [(
            vec![PathStep::Member(name("d")), made(&[0, 0])],
            Some(vec![param("t")])
        )]
    );
}

/// Each argument a table writes records the unknowns it reads: `t = u` of
/// the sub `d` and `t: u` of the made value read the owner's `u`.
#[test]
fn a_written_argument_records_the_unknowns_it_reads() {
    for (definition, child) in [
        ("AsmS", vec![PathStep::Member(name("d"))]),
        ("AsmV", vec![PathStep::Member(name("d")), made(&[0])]),
    ] {
        let problem = root_problem(OWNERS, definition);
        let read = ArgumentRead::Argument {
            steps: child,
            parameter: name("t"),
        };
        let argument = problem
            .relation
            .arguments
            .iter()
            .find(|argument| argument.read == read)
            .unwrap_or_else(|| panic!("{definition} records `t`: {:#?}", problem.relation));
        assert_eq!(argument.own, [member_unknown("u")], "{definition}");
        assert!(argument.below.is_empty(), "{definition}");
    }
}

/// A sub's declarer gives `span` by a writer name and writes a constraint
/// in the braces: seen from the child, `base` and the writer's `s` count
/// for the braces constraint; `span` for `base >= span` and, through what
/// `base`'s own solve is given, for `base <= 100mm` (specification 1,
/// "Counts"); seen from a writer whose `s` is an unknown, `s` reaches the
/// child through `span` and through the read `s` of its braces, and names the
/// braces constraint below.
#[test]
fn the_braces_constraint_is_named_from_the_child_and_from_its_writer() {
    let source = format!(
        "{SOURCE}structure def TopU {{ let s : Length = auto   sub asm : Asm {{ span = self.s   \
         constraint base <= self.s * 2 }} }}\n"
    );
    let definitions = compiled(&source);
    let asm = problem(&definitions, "Asm", Some(("Top", "asm"))).expect("Asm's problem");
    let relation = &asm.relation;
    let base = counted(reach_of(relation, "base"));
    assert!(base.contains(&at("/braces/constraint[0]")), "{relation:#?}");
    assert!(base.contains(&at("/constraint[0]")), "{relation:#?}");
    let writer = relation
        .of_input(&Input::Writer(WriterRead::own(name("s"))))
        .unwrap_or_else(|| panic!("the writer's `s` is an input: {relation:#?}"));
    let through_base = [
        at("/constraint[0]"),
        at("/constraint[2]"),
        at("/braces/constraint[0]"),
    ];
    assert_eq!(counted(writer), through_base);
    let span = relation
        .of_input(&Input::Parameter(name("span")))
        .unwrap_or_else(|| panic!("`span` is an input: {relation:#?}"));
    assert_eq!(counted(span), through_base);

    let top = problem(&definitions, "TopU", None).expect("TopU's problem");
    let s = reach_of(&top.relation, "s");
    let counted_s = counted(s);
    assert!(
        counted_s.contains(&at(".asm/braces/constraint[0]")),
        "{s:#?}"
    );
    assert!(counted_s.contains(&at(".asm/constraint[0]")), "{s:#?}");
    assert_eq!(
        below(s),
        [(
            vec![PathStep::Member(name("asm"))],
            Some(vec![
                param("span"),
                Input::Writer(WriterRead::own(name("s")))
            ])
        )]
    );
}

/// A forall block over a keyed collection is named verdict by verdict, each
/// by the steps its entry's verdict has: in the block's own instance and, for
/// a block in its braces, from the instance and from the writer. The relation
/// lists the block's own place and each entry's.
#[test]
fn a_keyed_block_is_named_by_its_verdict_on_each_entry() {
    let source = "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid { param p : Length = 1mm   let x : Length = auto   \
         sub ys : Keyed<Leaf> { \"a\" => { t = p }   \"b\" => { t = x } }   \
         forall e in self.ys: constraint e.t <= 7mm }\n\
         structure def Top { let u : Length = auto   \
         sub m : Mid { p = self.u   forall e in ys: constraint e.t <= 9mm } }\n";
    let definitions = compiled(source);
    let mid = problem(&definitions, "Mid", Some(("Top", "m")))
        .expect("Mid's problem")
        .relation;
    let p = mid
        .of_input(&param("p"))
        .unwrap_or_else(|| panic!("`p` is an input: {mid:#?}"));
    let [on_p, on_x] = ["a", "b"].map(|key| {
        [
            at(&format!("/constraint[0][\"{key}\"]")),
            at(&format!("/braces/constraint[0][\"{key}\"]")),
        ]
    });
    assert_eq!(counted(p), on_p);
    assert_eq!(counted(reach_of(&mid, "x")), on_x);
    let constraints: Vec<Vec<PathStep>> = mid
        .places
        .iter()
        .filter_map(|held| match &held.place {
            Place::Constraint(name) => Some(name.typed()),
            _ => None,
        })
        .collect();
    assert_eq!(
        constraints,
        ["/constraint[0]", "/braces/constraint[0]"]
            .into_iter()
            .flat_map(|block| ["", "[\"a\"]", "[\"b\"]"].map(|on| at(&format!("{block}{on}"))))
            .collect::<Vec<_>>()
    );

    let top = problem(&definitions, "Top", None).expect("Top's problem");
    assert_eq!(
        counted(reach_of(&top.relation, "u")),
        on_p.map(|verdict| [vec![PathStep::Member(name("m"))], verdict].concat())
    );
}

/// An argument its declarer gives unguarded makes no unknown, and its
/// parameter is an input reaching what it reaches; given under a guard, the
/// parameter is both.
#[test]
fn a_given_parameter_is_an_input_and_an_unknown_only_where_given_under_a_guard() {
    let gap = Input::Parameter(name("gap"));
    let given = problem(&compiled(SOURCE), "Asm", Some(("Given", "asm"))).expect("Asm's problem");
    assert!(given.relation.of_unknown(&member_unknown("gap")).is_none());
    let reach = given
        .relation
        .of_input(&gap)
        .unwrap_or_else(|| panic!("`gap` is an input: {:#?}", given.relation));
    assert_eq!(counted(reach), [at("/constraint[1]")]);

    let guarded = problem(&compiled(SOURCE), "Asm", Some(("Top", "asm"))).expect("Asm's problem");
    assert_eq!(
        counted(reach_of(&guarded.relation, "gap")),
        [at("/constraint[1]")]
    );
    assert!(guarded.relation.of_input(&gap).is_some());
}

/// The unknowns that can affect each term of `objective`, by member name.
fn terms(objective: &ObjectiveRelation) -> Vec<Vec<String>> {
    objective
        .terms
        .iter()
        .map(|term| {
            term.affected_by
                .unknowns
                .iter()
                .map(|unknown| match unknown.typed().as_slice() {
                    [PathStep::Member(member)] => member.as_str().to_owned(),
                    other => panic!("a member unknown: {other:?}"),
                })
                .collect()
        })
        .collect()
}

/// objective-term-links-only-what-it-reads: a sum has a term per summand,
/// through a `let` too, each tying the one unknown it reads; two
/// objectives tie nothing between them; a constant factor is distributed
/// over the sum; a product is one term tying both.
#[test]
fn an_objectives_terms_tie_only_the_unknowns_each_reads() {
    let source = frames();
    let terms_of = |definition: &str| -> Vec<Vec<Vec<String>>> {
        root_problem(&source, definition)
            .relation
            .objectives
            .iter()
            .map(terms)
            .collect()
    };
    let rail = || vec!["rail".to_owned()];
    let post = || vec!["post".to_owned()];
    for definition in ["Frame", "FrameLet", "FrameScaled"] {
        assert_eq!(terms_of(definition), [vec![rail(), post()]], "{definition}");
    }
    assert_eq!(terms_of("FrameTwo"), [vec![rail()], vec![post()]]);
    let product = terms_of("FrameProd");
    assert_eq!(product.len(), 1);
    assert_eq!(product[0].len(), 1, "one term: {product:?}");
    let mut both = product[0][0].clone();
    both.sort();
    assert_eq!(both, ["post", "rail"]);
    let direct = &root_problem(&source, "Frame").relation.objectives[0].reads_directly;
    assert_eq!(
        direct.unknowns,
        [member_unknown("rail"), member_unknown("post")]
    );
}

/// The host answers the relation with the problem, by path, unchanged.
#[test]
fn the_host_answers_the_relation_with_the_problem() {
    let definitions = compiled(OWNERS);
    let roots = [in_entry("AsmV")];
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &roots,
        &Settings::default(),
    );
    let path: InstancePath = "AsmV/problem"
        .parse()
        .unwrap_or_else(|error| panic!("a path: {error}"));
    let Ok(HostAnswer::Problem(answer)) = host.answer(&loaded, &path) else {
        panic!("AsmV's problem is answered");
    };
    let listed = root_problem(OWNERS, "AsmV");
    assert_eq!(answer.relation, listed.relation);
    assert_eq!(
        counted(reach_of(&answer.relation, "u")),
        [at("/constraint[0]"), at("/constraint[1]")]
    );
}

/// What can affect `place` of `relation`, panicking where it is not listed.
fn place_of<'r>(relation: &'r ProblemRelation, place: &Place) -> &'r Affectors {
    relation.place(place).unwrap_or_else(|| {
        let listed: Vec<_> = relation.places.iter().map(|held| &held.place).collect();
        panic!("the relation lists no place {place:?}; it lists {listed:#?}")
    })
}

fn affected_by(unknowns: &[&str], inputs: &[&str]) -> Affectors {
    Affectors {
        unknowns: unknowns
            .iter()
            .map(|member| member_unknown(member))
            .collect(),
        inputs: inputs
            .iter()
            .map(|parameter| Input::Parameter(name(parameter)))
            .collect(),
    }
}

fn own_constraint(k: u64) -> Place {
    Place::Constraint(ConstraintName::below_owner(vec![step_map::constraint(k)]))
}

/// gap-cause-followed-through-let, at a root given nothing: `stress` and
/// the verdict on it are affected by the unknown `t`, the parameter `load`
/// by nothing the root's solve moves (PRD 5.3, γ₂ #11837).
#[test]
fn a_roots_places_are_affected_by_its_unknowns_alone() {
    let relation = answered_relation(GAP_MODELS, &["BracketLet"], "BracketLet/problem");
    assert_eq!(
        place_of(&relation, &Place::Member(name("stress"))),
        &affected_by(&["t"], &[])
    );
    assert_eq!(
        place_of(&relation, &Place::Member(name("load"))),
        &affected_by(&[], &[])
    );
    assert_eq!(
        place_of(&relation, &own_constraint(1)),
        &affected_by(&["t"], &[])
    );

    let relation = answered_relation(GAP_MODELS, &["LetForm"], "LetForm/problem");
    assert_eq!(
        place_of(&relation, &Place::Element(name("xs"))),
        &affected_by(&["n"], &[])
    );
    assert_eq!(
        place_of(&relation, &Place::Member(name("y"))),
        &affected_by(&["n"], &[])
    );
    assert_eq!(
        place_of(&relation, &Place::Member(name("p"))),
        &affected_by(&[], &[])
    );
}

/// A sub given an argument: in its own problem, `k` is affected by its own
/// unknown and, through what `k`'s solve is given, by the input `len`.
#[test]
fn a_subs_places_list_the_inputs_it_is_given() {
    let relation = answered_relation(GAP_MODELS, &["Asm"], "Asm.b/problem");
    assert_eq!(
        place_of(&relation, &Place::Member(name("k"))),
        &affected_by(&["k"], &["len"])
    );
    assert_eq!(
        place_of(&relation, &Place::Member(name("len"))),
        &affected_by(&[], &["len"])
    );
}

/// A parameter given under a braces guard is both an unknown and an input,
/// and a place it affects lists both.
#[test]
fn a_parameter_given_under_a_guard_affects_a_place_as_both() {
    let guarded = problem(&compiled(SOURCE), "Asm", Some(("Top", "asm"))).expect("Asm's problem");
    let both = Affectors {
        unknowns: vec![member_unknown("gap")],
        inputs: vec![Input::Parameter(name("gap"))],
    };
    assert_eq!(
        place_of(&guarded.relation, &Place::Member(name("gap"))),
        &both
    );
    assert_eq!(place_of(&guarded.relation, &own_constraint(1)), &both);
}

/// `place` finds a listed place, and gives none for one not listed.
#[test]
fn a_place_not_listed_is_none() {
    let relation = answered_relation(GAP_MODELS, &["BracketLet"], "BracketLet/problem");
    assert!(relation.place(&Place::Member(name("stress"))).is_some());
    assert_eq!(relation.place(&Place::Member(name("nowhere"))), None);
    assert_eq!(relation.place(&Place::Element(name("stress"))), None);
}

/// solve-claims/claim-by-path-lets-a-container-decide-at-any-depth: `Top`
/// claims `Leaf`'s `t` through `Mid` (leaf ψ₄ #12087).
const CLAIM_BY_PATH: &str = include_str!(
    "../../../tests/corpus/solve-claims/claim-by-path-lets-a-container-decide-at-any-depth.ri"
);

/// The claim `auto[m.leaf.t]` its writer lists.
fn claim_unknown() -> UnknownName {
    let site = AutoSite::new(
        AutoAnchor::Member {
            name: name("m"),
            key: None,
        },
        vec![
            AutoSiteSegment::Argument(name("leaf")),
            AutoSiteSegment::Argument(name("t")),
        ],
    )
    .expect("a claim's site has a segment per hop and its parameter");
    UnknownName::below_owner(vec![step_map::auto(&site)])
}

/// The relations of the problems of `root`, `root.m` and `root.m.leaf`,
/// over the claim entry's source.
fn claim_relations(root: &str) -> [ProblemRelation; 3] {
    ["", ".m", ".m.leaf"]
        .map(|below| answered_relation(CLAIM_BY_PATH, &[root], &format!("{root}{below}/problem")))
}

/// A claim is followed one level at a time: the writer lists it as an
/// unknown reaching `m` through the handed input `leaf.t`; `Mid` lists
/// that handed input as an input, not an unknown, reaching `leaf` through
/// `t` and so the leaf's two constraints; and the leaf lists `t` as an
/// input reaching them.
#[test]
fn a_claim_is_followed_one_level_at_a_time_through_handed_inputs() {
    let [top, mid, leaf] = claim_relations("Top");
    let claim = top
        .of_unknown(&claim_unknown())
        .unwrap_or_else(|| panic!("`Top` lists its claim: {top:#?}"));
    assert!(counted(claim).is_empty(), "{claim:#?}");
    assert_eq!(
        below(claim),
        [(
            vec![PathStep::Member(name("m"))],
            Some(vec![handed("leaf.t")])
        )]
    );

    assert!(
        mid.unknowns.is_empty(),
        "`Mid` decides nothing for a claim passing through it: {mid:#?}"
    );
    let given: Vec<&Input> = mid.inputs.iter().map(|given| &given.input).collect();
    assert_eq!(given, [&handed("leaf.t")]);
    let passing = mid
        .of_input(&handed("leaf.t"))
        .unwrap_or_else(|| panic!("`Mid` is handed `leaf.t`: {mid:#?}"));
    assert_eq!(
        below(passing),
        [(vec![PathStep::Member(name("leaf"))], Some(vec![param("t")]))]
    );
    assert_eq!(
        counted(passing),
        [at(".leaf/constraint[0]"), at(".leaf/constraint[1]")]
    );

    assert!(leaf.unknowns.is_empty(), "{leaf:#?}");
    let t = leaf
        .of_input(&param("t"))
        .unwrap_or_else(|| panic!("the leaf is given `t`: {leaf:#?}"));
    assert_eq!(counted(t), [at("/constraint[0]"), at("/constraint[1]")]);
}

/// What `reach` at the instance whose relation is `relation` reaches of the
/// instance one level below at `steps`.
fn down(reach: &PartReach, relation: &ProblemRelation, steps: &[PathStep]) -> PartReach {
    let below = reach.below(&RelationIndex::of(relation));
    reach_at(reach, &below, steps)
        .unwrap_or_else(|| panic!("{reach:?} reaches {steps:?}: it reaches {below:#?}"))
}

fn constraint_named(k: u64) -> ConstraintName {
    ConstraintName::below_owner(vec![step_map::constraint(k)])
}

/// Composed from the writer down, problem by problem, a part made of the
/// claim counts the leaf's constraints and its writer's own on the leaf,
/// and uses the leaf's own objective (`TopFollows`: `LeafMin`'s `minimize
/// t`, used as a constraint inside is counted).
#[test]
fn a_part_made_of_a_claim_reaches_the_leaf_through_each_problem_on_the_way() {
    let m = [PathStep::Member(name("m"))];
    let leaf_steps = [PathStep::Member(name("leaf"))];
    for (root, own) in [("Top", vec![]), ("TopFollows", vec![constraint_named(0)])] {
        let [top, mid, leaf] = claim_relations(root);
        let part = PartReach::of_part(&[claim_unknown()]);
        assert_eq!(part.counting(&top), own, "{root}");
        let at_m = down(&part, &top, &m);
        assert!(at_m.counting(&mid).is_empty(), "{root}: {at_m:?}");
        let at_leaf = down(&at_m, &mid, &leaf_steps);
        assert_eq!(
            at_leaf.counting(&leaf),
            [constraint_named(0), constraint_named(1)],
            "{root}: {at_leaf:?}"
        );
        if root == "TopFollows" {
            assert_eq!(
                at_leaf.uses(&RelationIndex::of(&leaf)),
                [(0, 0)],
                "{root}: {leaf:#?}"
            );
        }
    }
}

/// Definitions over which an argument is written at INNER and replaced by a
/// path from further out (#13149): the leaf's constraint reads both its
/// parameters, `Mid` reads `t` back, and the unknowns `a` and `b` are its
/// own.
const REPLACED: &str = "structure def Leaf { param t : Length = 1mm   param s : Length = 1mm   \
                        constraint t + s <= 9mm }\n\
                        structure def Mid { param on : Bool = true   param a : Length = auto   \
                        constraint a >= 4mm   param b : Length = auto   constraint b >= 4mm   \
                        constraint self.leaf.t <= 5mm   sub leaf : Leaf INNER }\n";

/// What `Mid` writes for its leaf from `a` and `b`.
const T_AND_S: &str = "{ t = self.a   s = self.b }";

/// Asserts that over [`REPLACED`] and `rest` the problem at each of `paths`
/// of a root `Top` has one relation, whether `inner` is written at each
/// INNER or nothing is.
fn assert_related_as_unwritten(rest: &str, inner: &str, paths: &[&str]) {
    let source = |inner: &str| format!("{REPLACED}{rest}").replace("INNER", inner);
    for path in paths {
        let related =
            |inner| answered_relation(&source(inner), &["Top"], &format!("{path}/problem"));
        assert_eq!(related(inner), related(""), "{path} of {}", source(inner));
    }
}

/// What a replaced argument reads is related to nothing below, in the
/// problem of the instance that wrote it: the relation is that of the same
/// instance with the argument not written, whatever is written further out,
/// a length or `auto`, and from however far.
#[test]
fn an_argument_a_path_replaces_relates_what_it_reads_to_nothing() {
    for given in [
        "leaf.t = 1mm   leaf.s = 1mm",
        "leaf.t = auto   leaf.s = auto",
    ] {
        assert_related_as_unwritten(
            &format!("structure def Top {{ sub m : Mid {{ {given} }} }}\n"),
            T_AND_S,
            &["Top", "Top.m", "Top.m.leaf"],
        );
    }
    assert_related_as_unwritten(
        "structure def Holder { sub m : Mid }\n\
         structure def Top { sub h : Holder { m.leaf.t = 1mm   m.leaf.s = 1mm } }\n",
        T_AND_S,
        &["Top", "Top.h", "Top.h.m"],
    );
}

/// The same of an argument written by path, in the problem of the instance
/// that wrote it and in that of the instance it hands the path.
#[test]
fn an_argument_by_path_a_longer_path_replaces_relates_what_it_reads_to_nothing() {
    let rest = "structure def Bare { sub leaf : Leaf }\n\
                structure def Holder { param x : Length = auto   constraint x >= 4mm   sub m : \
                Bare HELD }\n\
                structure def Top { sub h : Holder { m.leaf.t = 1mm } }\n";
    let related = |held: &str, path: &str| {
        let source = format!("{REPLACED}{rest}")
            .replace("INNER", "")
            .replace("HELD", held);
        answered_relation(&source, &["Top"], &format!("{path}/problem"))
    };
    for path in ["Top", "Top.h", "Top.h.m"] {
        assert_eq!(
            related("{ leaf.t = self.x }", path),
            related("", path),
            "{path}"
        );
    }
}

/// One level up, and for the constraints of the braces the path is written
/// in: `Top`'s `a` is given to a parameter only the replaced argument reads.
#[test]
fn a_writer_s_unknown_a_replaced_argument_alone_reads_reaches_nothing_below() {
    let source = |inner: &str| {
        format!(
            "structure def Leaf {{ param t : Length = 1mm   constraint t <= 9mm }}\n\
             structure def Mid {{ param p : Length = 1mm   sub leaf : Leaf {inner} }}\n\
             structure def Top {{ param a : Length = auto   param b : Length = auto   sub m : Mid \
             {{ p = self.a   leaf.t = self.b   constraint leaf.t <= 5mm }} }}\n"
        )
    };
    let written = compiled(&source("{ t = self.p }"));
    let unwritten = compiled(&source(""));
    assert_eq!(
        problem(&written, "Top", None).map(|problem| problem.relation),
        problem(&unwritten, "Top", None).map(|problem| problem.relation),
        "the writer's own problem"
    );
    let below = written_problem(&written, "Mid", "Top", "m").relation;
    assert_eq!(
        below,
        written_problem(&unwritten, "Mid", "Top", "m").relation
    );
    let p = below
        .of_input(&param("p"))
        .unwrap_or_else(|| panic!("`m` is given `p`: {below:#?}"));
    assert!(counted(p).is_empty(), "{p:#?}");
}

/// A line under a guard replaces nothing (no argument holds), so what the
/// argument further in reads keeps the reach it has where no line is
/// written.
#[test]
fn a_line_under_a_guard_keeps_the_reach_of_the_argument_further_in() {
    let source = format!(
        "{REPLACED}structure def Top {{ sub m : Mid {{ leaf.t = 1mm where on }}   sub free : Mid }}\n"
    )
    .replace("INNER", T_AND_S);
    let under_guard = answered_relation(&source, &["Top"], "Top.m/problem");
    let free = answered_relation(&source, &["Top"], "Top.free/problem");
    let a = reach_of(&under_guard, "a");
    assert_eq!(a, reach_of(&free, "a"));
    assert!(counted(a).contains(&at(".leaf/constraint[0]")), "{a:#?}");
}

/// An instance opened from a value reads the record for the paths its value
/// carries, as the instance handed those paths does: `Mid` made with values
/// for both paths `Top` hands `m` relates what its replaced arguments read
/// to nothing (introduced by #13178).
#[test]
fn an_instance_made_with_values_by_path_relates_what_they_replace_to_nothing() {
    let source = |inner: &str| {
        format!("{REPLACED}structure def Top {{ sub m : Mid {{ leaf.t = 1mm   leaf.s = 1mm }} }}\n")
            .replace("INNER", inner)
    };
    let given = opened_with(&[("leaf.t", length(1.0)), ("leaf.s", length(1.0))]);
    let related = |inner: &str| {
        let given = GivenArguments::Made(&given);
        problem_in(&compiled(&source(inner)), "Mid", Some(given), None).relation
    };
    let written = related(T_AND_S);
    assert_eq!(written, related(""));
    let of_the_sub = answered_relation(&source(T_AND_S), &["Top"], "Top.m/problem");
    assert_eq!(written, of_the_sub, "the sub the value would be read from");
}

/// What is known of an instance below is named as the relation names
/// everything (#13325): `x`, which decides whether `o` is there, and `p`,
/// which its objective reads, are the affectors of it; and of its term, where
/// `o`'s braces write it. At a root, where `p` is given nothing, `p` drops out.
#[test]
fn an_instance_below_names_what_an_objective_inside_it_reads() {
    let x_and_p = Affectors {
        unknowns: vec![member_unknown("x")],
        inputs: vec![param("p")],
    };
    let x_alone = Affectors {
        unknowns: vec![member_unknown("x")],
        inputs: Vec::new(),
    };
    for (sub, in_braces) in [
        ("sub o : Goal { t = self.p }", false),
        ("sub o : Plain { maximize self.p }", true),
    ] {
        let definitions = compiled(&format!(
            "structure def Plain {{ param t : Length = 1mm }}\n\
             structure def Goal {{ param t : Length = 1mm   maximize t }}\n\
             structure def Mid {{ param p : Length = 1mm   param x : Length = auto   \
             where x > 6mm {{ {sub} }} }}\n\
             structure def Top {{ sub m : Mid {{ p = 2mm }} }}\n"
        ));
        for (mid, expected) in [
            (written_problem(&definitions, "Mid", "Top", "m"), &x_and_p),
            (problem_in(&definitions, "Mid", None, None), &x_alone),
        ] {
            let [below] = mid.relation.instances_below.as_slice() else {
                panic!("`o` alone is below `Mid`: {:#?}", mid.relation);
            };
            assert_eq!(below.steps, [PathStep::Member(name("o"))]);
            assert!(!below.may_hold_constraint, "{sub}");
            assert_eq!(&below.objectives_read_directly_by, expected, "{sub}");
            let terms: &[Affectors] = match in_braces {
                true => std::slice::from_ref(expected),
                false => &[],
            };
            assert_eq!(below.braces_terms, terms, "{sub}");
        }
    }
}

/// Where M unknowns are joined, each place, constraint and term of the
/// relation lists all M, so building the relation costs what it lists, M
/// squared, and no scan of the M for each unknown of each of them.
#[test]
fn listing_what_a_wide_problem_s_unknowns_affect_costs_what_the_relation_lists() {
    for shape in Wide::ALL {
        assert_costs_what_is_listed(&format!("the problem of {shape:?}"), |m| {
            taken_by(|| shape.problem(m)).1
        });
    }
}

/// Where M unknowns are decided apart, each tied by a line of the braces to
/// an argument of its own, the relation lists as much for each of them
/// however many the others are, and a `let` that reads them all lists each
/// once. So building it costs M times what one costs: to look through what
/// every group is given, or through every constraint of the instance, for
/// each input would cost the square.
#[test]
fn listing_what_solves_apart_from_each_other_are_given_costs_what_each_lists() {
    let steps = |m: usize| {
        let each = |line: &dyn Fn(usize) -> String| (0..m).map(line).collect::<String>();
        let all: Vec<String> = (0..m).map(|i| format!("w{i}")).collect();
        let definitions = compiled(&format!(
            "structure def Leaf {{\n{}  let all = {}\n}}\nstructure def Top {{ sub c : Leaf {{\n{}}} }}\n",
            each(&|i| format!(
                "  param a{i} : Int = 0\n  param w{i} : Int = auto\n  constraint w{i} < 9\n"
            )),
            all.join(" + "),
            each(&|i| format!("  a{i} = 1\n  constraint w{i} > a{i}\n")),
        ));
        let (problem, steps) = taken_by(|| written_problem(&definitions, "Leaf", "Top", "c"));
        assert_eq!(problem.relation.groups.len(), m, "each is decided apart");
        steps
    };
    let [small, middle, large] = [8, 16, 32].map(steps);
    assert!(
        small > 0 && large <= 5 * small,
        "the problem takes {small}, {middle} and {large} steps for 8, 16 and 32 unknowns"
    );
}

/// `Beam` decides `k` and, apart from it, `v`. What the braces of `a`, `b`
/// and `c` tie to `k`, an argument or a name of the writer, by a constraint or
/// by an objective's term, can affect `k`'s own bound and nothing of `v`'s.
const TIED: &str = "structure def Beam { param len : Length = 1mm   param k : Length = auto   \
                    constraint k <= 50mm   let twice = k * 2   param v : Length = auto   \
                    constraint v <= 9mm   minimize k   minimize v }\n\
     structure def Asm { param s : Length = 4mm   param far : Length = 4mm   \
     sub a : Beam { len = 2mm   constraint k >= len }   \
     sub b : Beam { constraint k >= self.s   constraint self.far >= 1mm }   \
     sub c : Beam { minimize abs(k - self.s) } }\n";

#[test]
fn what_braces_tie_to_an_unknown_affects_what_its_answer_affects() {
    let definitions = compiled(TIED);
    let own = |k: u64| at(&format!("/constraint[{k}]"));
    let braces = |k: u64| at(&format!("/braces/constraint[{k}]"));
    let s = Input::Writer(WriterRead::own(name("s")));
    for (sub, input, constraints) in [
        ("a", param("len"), vec![own(0), braces(0)]),
        ("b", s.clone(), vec![own(0), braces(0)]),
        ("c", s.clone(), vec![own(0)]),
    ] {
        let relation = written_problem(&definitions, "Beam", "Asm", sub).relation;
        let reach = relation.of_input(&input).expect("given");
        assert_eq!(counted(reach), constraints, "{sub}: {relation:#?}");
        for (place, affected) in [("k", true), ("twice", true), ("v", false)] {
            assert_eq!(
                place_of(&relation, &Place::Member(name(place))).inputs,
                if affected { vec![input.clone()] } else { Vec::new() },
                "{sub}: {place}"
            );
        }
    }
    let b = written_problem(&definitions, "Beam", "Asm", "b").relation;
    let far = Input::Writer(WriterRead::own(name("far")));
    assert_eq!(counted(b.of_input(&far).expect("given")), [braces(1)]);
}
