//! Which reads of a trial its edited snapshot speaks for: catalogue
//! C14's side conditions, decided per read over the trial's trace as the
//! reference interpreter recorded it (`dependence::Trace`). A read the
//! opener made through the view, at place q, is compared unless q, or a
//! node q's work reached, is one of these:
//!
//! - a view-opener: the trial's own, which under the view a read reaches
//!   as a ring and which the edited snapshot answers; a probe or a solve
//!   the trial answered, a view inside the view; or one the trial deferred
//!   to the snapshot. The last two are out of scope (esc-10944-1);
//! - a place whose declaration the in-place edit replaced although the
//!   trial did not suppose it: a sibling instance of a supposed place, in a
//!   members input another node reads too;
//! - a node that read an edited members input as data, whose value the edit
//!   changed, or a node that read such a node;
//! - a node whose passed binding was read through a replaced declaration.
//!
//! The comparison is sound for the reads it keeps, by induction over the
//! trace: every node a kept read reaches has the same declaration in the
//! edited snapshot, since a parent's value differs there at most at a
//! replaced step, and reads the same values, since nothing it reads was
//! excluded; so it works out the same, and each supposed place answers the
//! constant of the outcome the trial supposed there. The trace records
//! what each node reached, not the view rule's verdict, so the decision
//! shares no rule with the core.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Kind, Step};

use super::dependence::{Seeds, Trace, declaration_depended, depended};
use super::design::{Key, ModelPath, PartType, Start, ToyKind};
use super::edited_snapshot::EditedSnapshot;
use super::expected::Expect;
use super::reach::Shape;
use super::reference::{Reference, Trial};
use crate::probe::Probe;
use crate::slow;
use crate::toy;
use crate::warm;

/// A read the opener made through the view: which constraint, and the
/// place it named.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub constraint: usize,
    pub place: ModelPath,
}

/// The reads of a trial its edited snapshot speaks for, in order, and the
/// census shapes they reached, the not-depended one aside, which only the
/// probe's log tells.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared {
    pub reads: Vec<Read>,
    pub shapes: BTreeSet<Shape>,
}

/// The reads of `trial`, which the view-opener at `opener` ran, that
/// `edited`, its edited snapshot, speaks for.
pub fn compared(trial: &Trial, opener: &ModelPath, edited: &EditedSnapshot) -> Compared {
    let excluded = excluded(trial, opener, edited);
    let named = trial.read_places().iter().enumerate();
    let reads: Vec<Read> = named
        .filter_map(|(constraint, place)| {
            let place = place.as_ref().filter(|place| !excluded.contains(*place))?;
            Some(Read {
                constraint,
                place: place.clone(),
            })
        })
        .collect();
    let shapes = shapes(trial, reads.iter().map(|read| &read.place));
    Compared { reads, shapes }
}

/// Every path of `trial` a compared read must not be, nor reach.
fn excluded(trial: &Trial, opener: &ModelPath, edited: &EditedSnapshot) -> BTreeSet<ModelPath> {
    let trace = trial.reference();
    let supposed: BTreeSet<ModelPath> = trial.supposed().cloned().collect();
    let artifacts = edit_artifacts(trace, &supposed, edited.replaced());
    let mut seeds = openers(trial, opener);
    seeds.extend(artifacts.readers);
    seeds.extend(artifacts.unsupposed);
    let mut excluded = depended(
        trace,
        &Seeds {
            supposed: BTreeSet::new(),
            openers: seeds.clone(),
        },
    );
    excluded.extend(seeds);
    excluded.extend(artifacts.read_edited);
    excluded
}

/// What an in-place edit changes in a trace beyond the places it holds,
/// none of which a compared read may reach.
pub(crate) struct EditArtifacts {
    /// Each node that read an edited members input as data. The children
    /// its answer declares keep their declarations, the replaced aside.
    pub read_edited: BTreeSet<ModelPath>,
    /// Each node at a replaced step of such a node that the edit does not
    /// hold: a sibling instance of a held place.
    pub unsupposed: BTreeSet<ModelPath>,
    /// Each node whose work reached such a node, or that read a passed
    /// binding through a replaced declaration.
    pub readers: BTreeSet<ModelPath>,
}

/// The artifacts in `trace` of an edit holding the places `held`, which
/// replaced the steps `replaced` of each members input it names.
pub(crate) fn edit_artifacts(
    trace: &Reference,
    held: &BTreeSet<ModelPath>,
    replaced: &BTreeMap<String, BTreeSet<Step>>,
) -> EditArtifacts {
    let replaced_steps = |node: &ModelPath| {
        let named = trace.inputs_read_by(node).filter_map(|key| match key {
            Key::Named(name) => replaced.get(name),
            _ => None,
        });
        named.flatten().cloned().collect::<Vec<_>>()
    };
    let read_edited: BTreeSet<ModelPath> = trace
        .worked_out()
        .filter(|node| !replaced_steps(node).is_empty())
        .cloned()
        .collect();
    let unsupposed: BTreeSet<ModelPath> = read_edited
        .iter()
        .flat_map(|node| {
            replaced_steps(node)
                .into_iter()
                .map(|step| node.child(step))
        })
        .filter(|place| !held.contains(place))
        .collect();
    let readers = trace
        .worked_out()
        .filter(|node| {
            trace
                .places_reached(node)
                .any(|place| read_edited.contains(place))
                || trace
                    .read_through(node)
                    .any(|declarer| held.contains(declarer) || unsupposed.contains(declarer))
        })
        .cloned()
        .collect();
    EditArtifacts {
        read_edited,
        unsupposed,
        readers,
    }
}

/// `opener`, every probe and solve `trial` answered, and every path it
/// deferred.
fn openers(trial: &Trial, opener: &ModelPath) -> BTreeSet<ModelPath> {
    let answered = trial.answers().filter_map(|(path, expected)| {
        matches!(expected.node, Some(ToyKind::Probe | ToyKind::Solve(_))).then_some(path)
    });
    let deferred = trial.deferrals().iter().map(|deferral| &deferral.path);
    let mut openers: BTreeSet<ModelPath> = answered.chain(deferred).cloned().collect();
    openers.insert(opener.clone());
    openers
}

/// The on-trial shapes the reads of `trial` at `places` reached.
pub(crate) fn shapes<'a>(
    trial: &Trial,
    places: impl IntoIterator<Item = &'a ModelPath>,
) -> BTreeSet<Shape> {
    let trace = trial.reference();
    let own_seeds = trial.own_seeds();
    let own = depended(trace, &own_seeds);
    let reaching: Vec<_> = trial
        .supposing()
        .map(|(place, outcome)| {
            let seeds = Seeds {
                supposed: BTreeSet::from([place.clone()]),
                openers: BTreeSet::new(),
            };
            (place, outcome, depended(trace, &seeds))
        })
        .collect();
    let on_trial = |node: &ModelPath| work_depended(trace, &own, &own_seeds, node);
    let mut shapes = BTreeSet::new();
    for read_place in places {
        for ancestor in ancestors(read_place).filter(on_trial) {
            match trial.answer(&ancestor).and_then(|answered| answered.node) {
                Some(ToyKind::Collection) => shapes.insert(Shape::EditedTrialCountOnTrial),
                Some(ToyKind::Guard) => shapes.insert(Shape::EditedTrialGuardOnTrial),
                _ => false,
            };
        }
        let reached = reaching
            .iter()
            .filter(|(_, _, reached_from)| reached_from.contains(read_place));
        for (place, outcome, _) in reached {
            if below_absent(trial, place) {
                shapes.insert(Shape::EditedTrialSupposedBelowAbsentParent);
            }
            if of_other_type(trial, place, outcome) {
                shapes.insert(Shape::EditedTrialSupposedOtherType);
            }
        }
    }
    shapes
}

/// Whether the work of the node at `node` read what depended on the trial,
/// `own` being what depended on it from `seeds`: a collection's count, a
/// guard's condition. Its declaration having depended is not enough.
fn work_depended<T: Trace>(
    trace: &T,
    own: &BTreeSet<ModelPath>,
    seeds: &Seeds,
    node: &ModelPath,
) -> bool {
    trace
        .places_reached(node)
        .any(|place| own.contains(place) || seeds.openers.contains(place))
        || trace
            .read_through(node)
            .any(|declarer| declaration_depended(trace, own, seeds, declarer))
}

/// The paths above `path`, its parent first.
fn ancestors(path: &ModelPath) -> impl Iterator<Item = ModelPath> {
    std::iter::successors(path.parent().map(|(parent, _)| parent), |path| {
        path.parent().map(|(parent, _)| parent)
    })
}

/// Whether `trial` answered the parent of `place` absent.
fn below_absent(trial: &Trial, place: &ModelPath) -> bool {
    let parent = place.parent().map(|(parent, _)| parent);
    parent
        .and_then(|parent| trial.answer(&parent))
        .is_some_and(|answered| answered.outcome == Expect::Absent)
}

/// Whether `supposed`, supposed at `place`, is a value of a type other
/// than the one the kind of the node `trial` declared there answers.
fn of_other_type(trial: &Trial, place: &ModelPath, supposed: &Expect) -> bool {
    let kind = trial.answer(place).and_then(|answered| answered.node);
    match (kind, supposed) {
        (Some(kind), Expect::Value(value)) => value.type_name() != out_type_name(kind),
        _ => false,
    }
}

/// The name of the type a node of `kind` answers: its `Kind::Out`.
fn out_type_name(kind: ToyKind) -> &'static str {
    fn out<K: Kind>() -> &'static str {
        type_name::<K::Out>()
    }
    match kind {
        ToyKind::Cell => out::<toy::Cell>(),
        ToyKind::Scope => out::<toy::Scope>(),
        ToyKind::Guard => out::<toy::Guard>(),
        ToyKind::Collection => out::<toy::Collection>(),
        ToyKind::Shape(_) => out::<toy::Shape>(),
        ToyKind::Measure => out::<toy::Measure>(),
        ToyKind::Call => out::<toy::Call>(),
        ToyKind::Solve(Start::Cold) => out::<toy::Solve>(),
        ToyKind::Solve(Start::Warm) => out::<warm::WarmSolve>(),
        ToyKind::Solved(PartType::Int) => out::<toy::Solved<i64>>(),
        ToyKind::Solved(PartType::Flag) => out::<toy::Solved<bool>>(),
        ToyKind::Probe => out::<Probe>(),
        ToyKind::Warm => out::<warm::Warm>(),
        ToyKind::Slow => out::<slow::Slow>(),
    }
}

mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::Step;

    use super::super::design::*;
    use super::super::edited_snapshot::EditedSnapshot;
    use super::super::under_r::{at, probed, r, read};
    use super::{Compared, Shape, compared};

    /// What is compared in each trial of the probe r/p of `design`.
    fn compared_per_trial(design: &Inputs) -> Vec<Compared> {
        let p = at(&["p"]);
        let reference = probed(design, &p);
        let trials = reference.trials(&p);
        assert!(!trials.is_empty(), "the probe ran trials");
        let compare = |trial| {
            let edited = EditedSnapshot::of(design, trial).expect("the edit is made");
            compared(trial, &p, &edited)
        };
        trials.iter().map(compare).collect()
    }

    /// The constraints whose reads are compared, by index.
    fn indices(compared: &Compared) -> Vec<usize> {
        compared.reads.iter().map(|read| read.constraint).collect()
    }

    /// The problem of the candidates `candidates`, with `constraints`
    /// constraints.
    fn trying(candidates: impl IntoIterator<Item = Vec<Part>>, constraints: u64) -> (Key, Val) {
        (named("problem"), problem(candidates, constraints))
    }

    #[test]
    fn a_read_of_the_opener_or_of_a_cell_over_it_is_not_compared() {
        let base = [
            ("n", cell([input("n0")])),
            ("over_input", cell([input("i0")])),
            ("over_p", cell([read(&["p"])])),
        ];
        let others = || {
            [
                (named("n0"), int(1)),
                (named("i0"), int(7)),
                trying([vec![Part::Int(2)]], 2),
            ]
        };
        let over_p = r(
            base.clone().into_iter().chain([(
                "p",
                probe(
                    input("problem"),
                    [read(&["n"])],
                    [read(&["over_input"]), read(&["over_p"])],
                ),
            )]),
            others(),
        );
        let itself = r(
            base.into_iter().chain([(
                "p",
                probe(
                    input("problem"),
                    [read(&["n"])],
                    [read(&["over_input"]), read(&["p"])],
                ),
            )]),
            others(),
        );
        for design in [over_p, itself] {
            for compared in compared_per_trial(&design) {
                assert_eq!(
                    indices(&compared),
                    [0],
                    "under the view the opener is a ring"
                );
            }
        }
    }

    /// Root scope r: n, a cell over "n0" = 1; elems, a collection of n
    /// scopes over "elem.m", each holding the probe q over its own k, a cell
    /// over "k0", reading own, a cell over k; d, a scope over "d.m" holding
    /// the probe dq over its own dk, a cell over "dk0", reading dc, a cell
    /// over dk; over_n, a cell over n; and the probe p over n, trying 1 and
    /// 2, reading elems/[0]/q, d/dq and over_n.
    fn probes_inside_a_probe() -> Inputs {
        let q = probe(input("q.problem"), [read(&["k"])], [read(&["own"])]);
        let dq = probe(input("dq.problem"), [read(&["dk"])], [read(&["dc"])]);
        let elem = members([
            (step("q"), q),
            (step("k"), cell([input("k0")])),
            (step("own"), cell([read(&["k"])])),
        ]);
        let d = members([
            (step("dq"), dq),
            (step("dk"), cell([input("dk0")])),
            (step("dc"), cell([read(&["dk"])])),
        ]);
        let constraints = [
            declarer([step("elems"), index(0), step("q")]),
            read(&["d", "dq"]),
            read(&["over_n"]),
        ];
        r(
            [
                ("n", cell([input("n0")])),
                ("elems", collection(read(&["n"]), input("elem"))),
                ("d", scope("d.m")),
                ("over_n", cell([read(&["n"])])),
                ("p", probe(input("problem"), [read(&["n"])], constraints)),
            ],
            [
                (named("n0"), int(1)),
                (named("k0"), int(0)),
                (named("dk0"), int(0)),
                (named("elem"), declaration(scope("elem.m"))),
                (named("elem.m"), elem),
                (named("d.m"), d),
                (named("q.problem"), problem([vec![Part::Int(10)]], 1)),
                (named("dq.problem"), problem([vec![Part::Int(5)]], 1)),
                trying([1, 2].map(|n| vec![Part::Int(n)]), 3),
            ],
        )
    }

    #[test]
    fn a_read_of_a_probe_that_follows_the_trial_or_one_it_defers_is_not_compared() {
        for compared in compared_per_trial(&probes_inside_a_probe()) {
            assert_eq!(
                indices(&compared),
                [2],
                "elems/[0]/q is a view inside the view and d/dq is deferred to the snapshot"
            );
        }
    }

    /// Root scope r: elems, a collection of two scopes over "elem.m", each
    /// holding `held`; and the probe p over elems/[0]/k, trying 5, reading
    /// `constraints`; beside `others`.
    fn sibling_instances<'a>(
        held: impl IntoIterator<Item = (&'a str, Decl)>,
        constraints: &[&[Step]],
        others: impl IntoIterator<Item = (Key, Val)>,
    ) -> Inputs {
        let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
        let k = declarer([step("elems"), index(0), step("k")]);
        let count = u64::try_from(constraints.len()).expect("a few constraints");
        let constraints = constraints.iter().map(|steps| declarer(steps.to_vec()));
        let mut design = r(
            [
                ("elems", collection(constant(int(2)), input("elem"))),
                ("p", probe(input("problem"), [k], constraints)),
            ],
            [
                (named("elem"), declaration(scope("elem.m"))),
                (named("elem.m"), held),
                trying([vec![Part::Int(5)]], count),
            ],
        );
        design.extend(others);
        design
    }

    /// The steps down from r to `name` in element `at` of elems.
    fn element(at: u64, name: &str) -> Vec<Step> {
        vec![step("elems"), index(at), step(name)]
    }

    #[test]
    fn a_read_of_the_sibling_instance_of_a_supposed_place_is_not_compared() {
        let design = sibling_instances(
            [("k", cell([constant(int(1))])), ("c", cell([read(&["k"])]))],
            &[&element(1, "k"), &element(1, "c"), &element(0, "c")],
            [],
        );
        for compared in compared_per_trial(&design) {
            assert_eq!(
                indices(&compared),
                [2],
                "the edit replaced elems/[1]/k, which the trial did not suppose"
            );
        }
    }

    #[test]
    fn a_read_of_the_scope_whose_members_the_edit_replaced_is_not_compared() {
        let design = r(
            [
                ("s", scope("s.m")),
                (
                    "p",
                    probe(
                        input("problem"),
                        [read(&["s", "k"])],
                        [read(&["s"]), read(&["s", "k"])],
                    ),
                ),
            ],
            [
                (
                    named("s.m"),
                    members([(step("k"), cell([constant(int(1))]))]),
                ),
                trying([vec![Part::Int(5)]], 2),
            ],
        );
        for compared in compared_per_trial(&design) {
            assert_eq!(
                indices(&compared),
                [1],
                "s read the members the edit replaced"
            );
        }
    }

    #[test]
    fn a_cell_whose_passed_binding_walks_through_a_replaced_declaration_is_not_compared() {
        let k = decl(
            ToyKind::Scope,
            [("members", input("k.m")), ("arg", constant(int(4)))],
        );
        let mut c = element(1, "k");
        c.push(step("c"));
        let design = sibling_instances(
            [("k", k)],
            &[&c, &element(0, "k")],
            [(
                named("k.m"),
                members([(step("c"), cell([passed("arg", [])]))]),
            )],
        );
        for compared in compared_per_trial(&design) {
            assert_eq!(
                indices(&compared),
                [1],
                "elems/[1]/k is replaced by a constant, which binds no arg"
            );
        }
    }

    /// Root scope r: n, a cell over "n0" = 1; f, a cell over "f0" = 0;
    /// over_input, a cell over "i0" = 7; over_n, a cell over n; list, a
    /// collection of n cells over the constant 1; g, a guard on f over
    /// "g.m" holding m and x, cells over the constants 3 and 9; w, a cell
    /// over f; and the probe p over n, f and g/x, trying (2, true, 5) and
    /// (2, false, 5), reading over_input, n, over_n, list/[1], g/m, g/x and
    /// w.
    fn on_trial() -> Inputs {
        let constraints = [
            &["over_input"][..],
            &["n"],
            &["over_n"],
            &["g", "m"],
            &["g", "x"],
            &["w"],
        ]
        .map(read);
        let mut constraints = constraints.to_vec();
        constraints.insert(3, declarer([step("list"), index(1)]));
        let unknowns = [read(&["n"]), read(&["f"]), read(&["g", "x"])];
        let g = members([
            (step("m"), cell([constant(int(3))])),
            (step("x"), cell([constant(int(9))])),
        ]);
        let candidates = [true, false].map(|f| vec![Part::Int(2), Part::Flag(f), Part::Int(5)]);
        r(
            [
                ("n", cell([input("n0")])),
                ("f", cell([input("f0")])),
                ("over_input", cell([input("i0")])),
                ("over_n", cell([read(&["n"])])),
                ("list", collection(read(&["n"]), input("elem"))),
                ("g", guard(read(&["f"]), "g.m")),
                ("w", cell([read(&["f"])])),
                ("p", probe(input("problem"), unknowns, constraints)),
            ],
            [
                (named("n0"), int(1)),
                (named("f0"), int(0)),
                (named("i0"), int(7)),
                (named("elem"), declaration(cell([constant(int(1))]))),
                (named("g.m"), g),
                trying(candidates, 7),
            ],
        )
    }

    #[test]
    fn a_read_of_an_input_the_supposed_place_and_a_sibling_over_it_are_compared_at_their_places() {
        for compared in compared_per_trial(&on_trial()) {
            let reads: Vec<(usize, ModelPath)> = compared
                .reads
                .iter()
                .map(|read| (read.constraint, read.place.clone()))
                .collect();
            assert_eq!(
                reads[..3],
                [
                    (0, at(&["over_input"])),
                    (1, at(&["n"])),
                    (2, at(&["over_n"]))
                ]
            );
        }
    }

    #[test]
    fn every_read_of_the_on_trial_design_is_compared_and_reaches_its_shapes() {
        let [present, absent]: [Compared; 2] = compared_per_trial(&on_trial())
            .try_into()
            .unwrap_or_else(|_| panic!("two trials"));
        assert_eq!(indices(&present), (0..7).collect::<Vec<_>>());
        assert_eq!(indices(&absent), (0..7).collect::<Vec<_>>());
        let on_trial = [
            Shape::EditedTrialCountOnTrial,
            Shape::EditedTrialGuardOnTrial,
            Shape::EditedTrialSupposedOtherType,
        ];
        assert_eq!(present.shapes, BTreeSet::from(on_trial));
        let mut below_absent = BTreeSet::from(on_trial);
        below_absent.insert(Shape::EditedTrialSupposedBelowAbsentParent);
        assert_eq!(
            absent.shapes, below_absent,
            "f is supposed false: g/x is supposed below the guard it makes absent"
        );
    }

    #[test]
    fn a_collection_of_a_constant_count_under_a_guard_on_trial_has_no_count_on_trial() {
        let held = members([(step("list"), collection(constant(int(2)), input("elem")))]);
        let element = declarer([step("g"), step("list"), index(0)]);
        let design = r(
            [
                ("f", cell([input("f0")])),
                ("g", guard(read(&["f"]), "g.m")),
                ("p", probe(input("problem"), [read(&["f"])], [element])),
            ],
            [
                (named("f0"), int(0)),
                (named("g.m"), held),
                (named("elem"), declaration(cell([constant(int(1))]))),
                trying([vec![Part::Flag(true)]], 1),
            ],
        );
        let [compared]: [Compared; 1] = compared_per_trial(&design)
            .try_into()
            .unwrap_or_else(|_| panic!("one trial"));
        assert_eq!(indices(&compared), [0]);
        assert_eq!(
            compared.shapes,
            BTreeSet::from([
                Shape::EditedTrialGuardOnTrial,
                Shape::EditedTrialSupposedOtherType
            ]),
            "only the guard's declaration of g/list depended, not its count"
        );
    }

    #[test]
    fn a_read_of_a_supposed_count_or_flag_reaches_only_its_own_shapes() {
        let only = |constraint: Bind| {
            let mut design = on_trial();
            let Some(Val::Members(held)) = design.get_mut(&named("r.m")) else {
                unreachable!("r holds members")
            };
            let p = held.get_mut(&step("p")).expect("r holds the probe");
            p.bindings.retain(|name, _| !name.starts_with('c'));
            p.bindings.insert(String::from("c0"), constraint);
            design.insert(
                named("problem"),
                problem([vec![Part::Int(2), Part::Flag(true), Part::Int(5)]], 1),
            );
            let [compared]: [Compared; 1] = compared_per_trial(&design)
                .try_into()
                .unwrap_or_else(|_| panic!("one trial"));
            compared.shapes
        };
        assert_eq!(
            only(declarer([step("list"), index(1)])),
            BTreeSet::from([Shape::EditedTrialCountOnTrial])
        );
        assert_eq!(
            only(read(&["w"])),
            BTreeSet::from([Shape::EditedTrialSupposedOtherType]),
            "w reads f, an int cell supposed a flag"
        );
        assert_eq!(only(read(&["over_n"])), BTreeSet::new());
    }
}
