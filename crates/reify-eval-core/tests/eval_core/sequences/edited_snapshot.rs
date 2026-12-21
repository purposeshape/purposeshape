//! The edited snapshot of one trial (catalogue C14): the snapshot the
//! trial's view was opened in, with each place the trial's own view
//! supposes holding its supposed outcome as a constant
//! (`crate::constant`). A fresh core with no view answers it, so what it
//! answers shares no view rule with the core, nor with the reference
//! interpreter, which decides trials by the core's rule.
//!
//! A trial nested inside others is edited as its chain (`trial_tree`): each
//! place any trial of the chain supposes, the innermost trial's outcome
//! where several suppose one place, and each held opener, a view-opener an
//! opener of the chain took in before opening its view, holding the answer
//! it had where that opener ran (the answer that stays, `stayed`).
//!
//! The edit is made in place: a supposed place's declaration is replaced in
//! the members input its parent scope or guard binds, or a root's in its
//! root input; a held opener's likewise. A place whose declaration has
//! another source, as an element of a collection has, declines the edit, as
//! do two places whose parents bind one members input at one step. Whatever
//! else reads an edited members input sees the edit too, so
//! `single_view_reads` decides which reads of the trial the edited snapshot
//! speaks for.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Answer, Core, Declaration, Erased, Input, InputKey, Outcome, Step};

use super::design::{Bind, Decl, Inputs, Key, ModelPath, ToyKind, Val, core_members, to_core};
use super::expected::{Expect, Out};
use super::reference::{Reference, Trial};
use super::trial_tree::Chain;
use crate::constant::{constant_absent, constant_failure, constant_of, with_constants};
use crate::probe::Probe;
use crate::toy;

/// The core inputs of a trial's edited snapshot, and the members inputs
/// the edit replaced declarations in.
pub struct EditedSnapshot {
    inputs: Vec<(InputKey, Input)>,
    replaced: BTreeMap<String, BTreeSet<Step>>,
}

/// One place an edited snapshot holds: the declaration its parent has as a
/// trace worked it out, none where no read declared the parent, and the
/// constant it holds.
struct Edit<'a> {
    place: &'a ModelPath,
    parent: Option<&'a Decl>,
    held: Declaration,
}

impl EditedSnapshot {
    /// The edited snapshot of `trial`, opened in the snapshot of
    /// `snapshot`; none where a place the trial supposes is declared other
    /// than by a members input or a root input, or where two places it
    /// supposes are declared at one step of one members input, as sibling
    /// instances are, since one edit would stand for both. A place whose
    /// parent no read of the trial declared is left as it is, as is a place
    /// its parent's members do not hold: no read of the trial reached a
    /// node there.
    pub fn of(snapshot: &Inputs, trial: &Trial) -> Option<Self> {
        let edits = trial.supposing().map(|(place, outcome)| Edit {
            place,
            parent: parent_in(place, trial.reference()),
            held: holding(outcome),
        });
        Self::in_place(snapshot, edits)
    }

    /// The edited snapshot of the innermost trial of `chain`, opened in the
    /// snapshot of `snapshot`: each place a trial of the chain supposes,
    /// its parent as that trial's reference declared it, the innermost
    /// trial's outcome where several suppose one place; and each opener
    /// `held`, at the declaration given, its parent as the nearest
    /// reference of the chain outward from the innermost trial declared it.
    /// Declines as `of` does.
    pub fn of_chain(
        snapshot: &Inputs,
        chain: &Chain,
        held: &[(ModelPath, Declaration)],
    ) -> Option<Self> {
        let outward: Vec<&Reference> = chain
            .links()
            .iter()
            .rev()
            .map(|link| link.trial.reference())
            .chain([chain.ran_in(0)])
            .collect();
        let mut edits = BTreeMap::new();
        for (opener, answer) in held {
            let parent = outward
                .iter()
                .find_map(|reference| parent_in(opener, reference));
            let edit = Edit {
                place: opener,
                parent,
                held: answer.clone(),
            };
            edits.insert(opener, edit);
        }
        for link in chain.links() {
            for (place, outcome) in link.trial.supposing() {
                let edit = Edit {
                    place,
                    parent: parent_in(place, link.trial.reference()),
                    held: holding(outcome),
                };
                edits.insert(place, edit);
            }
        }
        Self::in_place(snapshot, edits.into_values())
    }

    /// `snapshot` with each of `edits` made in place, one place each.
    fn in_place<'a>(snapshot: &Inputs, edits: impl IntoIterator<Item = Edit<'a>>) -> Option<Self> {
        let mut roots = BTreeMap::new();
        let mut steps: BTreeMap<&String, BTreeMap<Step, Declaration>> = BTreeMap::new();
        for Edit {
            place,
            parent,
            held,
        } in edits
        {
            let Some((_, step)) = place.parent() else {
                let key = Key::Root(place.root.clone());
                if matches!(snapshot.get(&key), Some(Val::Decl(_))) {
                    roots.insert(key, held);
                }
                continue;
            };
            let Some(parent) = parent else {
                continue;
            };
            let name = members_input(parent)?;
            let Some(Val::Members(members)) = snapshot.get(&Key::Named(name.clone())) else {
                continue;
            };
            if !members.contains_key(step) {
                continue;
            }
            let shared = steps.entry(name).or_default().insert(step.clone(), held);
            if shared.is_some() {
                return None;
            }
        }
        let replaced = steps
            .iter()
            .map(|(name, held)| (String::clone(name), held.keys().cloned().collect()))
            .collect();
        let edited = |key: &Key, value: &Val| match (key, value) {
            (Key::Root(_), _) => roots.get(key).cloned().map(toy::input_of),
            (Key::Named(name), Val::Members(members)) => {
                let held = steps.get(name)?;
                let mut members = core_members(members);
                members.extend(held.iter().map(|(step, held)| (step.clone(), held.clone())));
                Some(toy::input_of(toy::Members(members)))
            }
            _ => None,
        };
        let inputs = snapshot
            .iter()
            .zip(to_core(snapshot))
            .map(|((key, value), (core_key, input))| {
                (core_key, edited(key, value).unwrap_or(input))
            })
            .collect();
        Some(Self { inputs, replaced })
    }

    /// The core inputs of the edited snapshot.
    pub fn inputs(&self) -> &[(InputKey, Input)] {
        &self.inputs
    }

    /// Each members input the edit replaced declarations in, with the steps
    /// replaced.
    pub fn replaced(&self) -> &BTreeMap<String, BTreeSet<Step>> {
        &self.replaced
    }
}

/// The declaration of the parent of `place`, as `reference` worked it out;
/// none for a root, or where no read there declared a node at the parent.
fn parent_in<'a>(place: &ModelPath, reference: &'a Reference) -> Option<&'a Decl> {
    let (parent, _) = place.parent()?;
    reference.declared(&parent)
}

/// What an edited snapshot holds of a view-opener's `answer` where an
/// enclosing opener took it in: a solution, absent or a failure, as a
/// constant. None for any other value: a probe's log stays nowhere, since
/// no generated design takes one in; and none for an answer that is not
/// final.
pub fn stayed(answer: Answer<Erased>) -> Option<Declaration> {
    match answer {
        Answer::Final(Outcome::Value(value)) => {
            let value: &dyn Any = &*value;
            value
                .downcast_ref::<toy::Solution>()
                .cloned()
                .map(constant_of)
        }
        Answer::Final(Outcome::Absent) => Some(constant_absent()),
        Answer::Final(Outcome::Failure(failure)) => Some(constant_failure(failure)),
        Answer::Intermediate(_) | Answer::Pending { .. } => None,
    }
}

/// The constant declaration holding `outcome`.
///
/// # Panics
///
/// On a value other than an int or a flag: a toy view supposes only the
/// parts of a candidate.
fn holding(outcome: &Expect) -> Declaration {
    match outcome {
        Expect::Value(Out::Int(value)) => constant_of(*value),
        Expect::Value(Out::Bool(value)) => constant_of(*value),
        Expect::Absent => constant_absent(),
        Expect::Failure(failure) => constant_failure(failure.clone()),
        Expect::Value(other) => panic!("a toy view supposes only parts, not {other:?}"),
    }
}

/// The host-named members input a scope or a guard declared `decl` binds;
/// none for any other source of its children.
fn members_input(decl: &Decl) -> Option<&String> {
    match (decl.kind, decl.bindings.get("members")) {
        (ToyKind::Scope | ToyKind::Guard, Some(Bind::Input(name))) => Some(name),
        _ => None,
    }
}

/// A core that answers an edited snapshot with no view: every toy kind,
/// the probe and the constant kinds, on an ungated toy kernel and an empty
/// store.
pub fn fresh_core() -> Core {
    let with_probe = toy::with_every_kind().kind::<Probe>();
    let builder = with_probe.expect("the probe's id is not a toy kind's");
    toy::ungated(with_constants(builder), &toy::Watch::default())
}

mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use reify_eval_core::{Answer, Erased, Outcome, Path, Step};

    use super::super::design::*;
    use super::super::reference::{Reference, Trial};
    use super::super::trial_tree::{Chain, chains};
    use super::super::under_probe::{m, n2, p, s2, s3, three_views};
    use super::super::under_r::{at, probed, r, read};
    use super::{EditedSnapshot, fresh_core, stayed};
    use crate::constant::{constant_absent, constant_failure, constant_of};
    use crate::toy;

    /// The probe of the problem at "problem" over `unknowns`, reading
    /// `constraints`.
    fn probe_of(unknowns: &[&[&str]], constraints: &[&[&str]]) -> Decl {
        probe(
            input("problem"),
            unknowns.iter().map(|steps| read(steps)),
            constraints.iter().map(|steps| read(steps)),
        )
    }

    /// The trials of the probe r/p.
    fn trials(reference: &Reference) -> &[Trial] {
        reference.trials(&at(&["p"]))
    }

    /// What a fresh core answers at each of `paths` on `edited`.
    fn answers(edited: &EditedSnapshot, paths: &[ModelPath]) -> Vec<Answer<Erased>> {
        let mut core = fresh_core();
        let snapshot = core.snapshot(edited.inputs().to_vec());
        let paths: Vec<Path> = paths.iter().map(ModelPath::to_core).collect();
        let demanded: Vec<&Path> = paths.iter().collect();
        toy::answers_to(&mut core, &snapshot, &demanded)
    }

    fn absent(answer: &Answer<Erased>) -> bool {
        matches!(answer, Answer::Final(Outcome::Absent))
    }

    /// The members inputs edited, each with the steps replaced.
    fn replaced<const N: usize>(edits: [(&str, &[&str]); N]) -> BTreeMap<String, BTreeSet<Step>> {
        edits
            .into_iter()
            .map(|(input, steps)| (input.to_owned(), steps.iter().map(|s| step(s)).collect()))
            .collect()
    }

    #[test]
    fn a_supposed_member_holds_its_outcome_and_a_sibling_over_it_reads_it() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"]), constant(int(10))])),
                ("p", probe_of(&[&["n"]], &[&["over_n"]])),
            ],
            [
                (named("n0"), int(1)),
                (named("problem"), problem([vec![Part::Int(2)]], 1)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let edited = EditedSnapshot::of(&design, &trials(&reference)[0])
            .expect("n is a member of the scope r");
        let [n, over_n] = answers(&edited, &[at(&["n"]), at(&["over_n"])])
            .try_into()
            .expect("two paths asked");
        assert_eq!(toy::value_of::<i64>(n), 2);
        assert_eq!(toy::value_of::<i64>(over_n), 12);
        assert_eq!(*edited.replaced(), replaced([("r.m", &["n"])]));
    }

    /// Root scope r: f, a cell over "f0" = 0, and the guard g on f over
    /// "g.m", whose member x is a cell over the constant 9; the probe p
    /// over f and g/x, trying (false, 3) and (true, 3), reads g/x.
    fn guard_on_f() -> Inputs {
        let candidates = [false, true].map(|f| vec![Part::Flag(f), Part::Int(3)]);
        r(
            [
                ("f", cell([input("f0")])),
                ("g", guard(read(&["f"]), "g.m")),
                ("p", probe_of(&[&["f"], &["g", "x"]], &[&["g", "x"]])),
            ],
            [
                (named("f0"), int(0)),
                (
                    named("g.m"),
                    members([(step("x"), cell([constant(int(9))]))]),
                ),
                (named("problem"), problem(candidates, 1)),
            ],
        )
    }

    #[test]
    fn two_supposed_places_in_two_members_inputs_are_both_edited() {
        let design = guard_on_f();
        let reference = probed(&design, &at(&["p"]));
        let edits = trials(&reference)
            .iter()
            .map(|trial| EditedSnapshot::of(&design, trial).expect("f and g/x are members"));
        let paths = [at(&["f"]), at(&["g", "x"])];
        for (edited, holds) in edits.zip([false, true]) {
            assert_eq!(
                *edited.replaced(),
                replaced([("g.m", &["x"]), ("r.m", &["f"])])
            );
            let [f, x] = answers(&edited, &paths)
                .try_into()
                .expect("two paths asked");
            assert_eq!(toy::value_of::<bool>(f), holds);
            if holds {
                assert_eq!(toy::value_of::<i64>(x), 3);
            } else {
                assert!(absent(&x), "below the guard f makes absent: {x:?}");
            }
        }
    }

    #[test]
    fn a_supposed_place_whose_parent_the_trial_never_declared_is_left_as_it_is() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"])])),
                ("h", scope("h.m")),
                ("p", probe_of(&[&["n"], &["h", "y"]], &[&["over_n"]])),
            ],
            [
                (named("n0"), int(1)),
                (
                    named("h.m"),
                    members([(step("y"), cell([constant(int(4))]))]),
                ),
                (
                    named("problem"),
                    problem([vec![Part::Int(2), Part::Int(5)]], 1),
                ),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let edited = EditedSnapshot::of(&design, &trials(&reference)[0])
            .expect("a place no read reached needs no edit");
        assert_eq!(*edited.replaced(), replaced([("r.m", &["n"])]));
        let [y] = answers(&edited, &[at(&["h", "y"])])
            .try_into()
            .expect("one path asked");
        assert_eq!(toy::value_of::<i64>(y), 4, "h/y as the snapshot has it");
    }

    #[test]
    fn a_supposed_element_of_a_collection_declines_the_edit() {
        let element = [step("list"), index(0)];
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("list", collection(read(&["n"]), input("elem"))),
                (
                    "p",
                    probe(
                        input("problem"),
                        [declarer(element.clone())],
                        [declarer(element)],
                    ),
                ),
            ],
            [
                (named("n0"), int(2)),
                (named("elem"), declaration(cell([constant(int(1))]))),
                (named("problem"), problem([vec![Part::Int(5)]], 1)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        assert!(
            EditedSnapshot::of(&design, &trials(&reference)[0]).is_none(),
            "an element's declaration is the collection's, shared by every element"
        );
    }

    #[test]
    fn two_sibling_instances_supposed_apart_decline_the_edit() {
        let k = |at| declarer([step("elems"), index(at), step("k")]);
        let design = r(
            [
                ("elems", collection(constant(int(2)), input("elem"))),
                ("p", probe(input("problem"), [k(0), k(1)], [k(0), k(1)])),
            ],
            [
                (named("elem"), declaration(scope("elem.m"))),
                (
                    named("elem.m"),
                    members([(step("k"), cell([constant(int(1))]))]),
                ),
                (
                    named("problem"),
                    problem([vec![Part::Int(5), Part::Int(7)]], 2),
                ),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        assert!(
            EditedSnapshot::of(&design, &trials(&reference)[0]).is_none(),
            "elems/[0]/k and elems/[1]/k share the declaration at \"elem.m\" k, which one \
             edit cannot hold as both 5 and 7"
        );
    }

    #[test]
    fn a_supposed_step_its_scope_does_not_hold_needs_no_edit() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"])])),
                ("p", probe_of(&[&["none"]], &[&["none"], &["over_n"]])),
            ],
            [
                (named("n0"), int(1)),
                (named("problem"), problem([vec![Part::Int(5)]], 2)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let edited = EditedSnapshot::of(&design, &trials(&reference)[0])
            .expect("nothing is declared at r/none");
        assert!(edited.replaced().is_empty(), "{:?}", edited.replaced());
        let [none, over_n] = answers(&edited, &[at(&["none"]), at(&["over_n"])])
            .try_into()
            .expect("two paths asked");
        assert!(absent(&none), "{none:?}");
        assert_eq!(toy::value_of::<i64>(over_n), 1);
    }

    /// The chains under the probe r/p whose openers are `openers`,
    /// outermost first.
    fn chains_of<'r>(reference: &'r Reference, openers: &[ModelPath]) -> Vec<Chain<'r>> {
        chains(reference, &at(&["p"]))
            .into_iter()
            .filter(|chain| chain.links().iter().map(|link| link.opener).eq(openers))
            .collect()
    }

    #[test]
    fn a_chain_of_two_holds_what_each_of_its_trials_supposes() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s2 = chains_of(&reference, &[p(), s2()]);
        assert_eq!(under_s2.len(), 3, "S2 tries n2 = 3, 2, 1");
        for (chain, n2_supposed) in under_s2.iter().zip([3, 2, 1]) {
            let edited = EditedSnapshot::of_chain(&design, chain, &[])
                .expect("n and elems/[0]/n are members of scopes");
            assert_eq!(
                *edited.replaced(),
                replaced([("group.m", &["n"]), ("r.m", &["n"])])
            );
            let [n, n2] = answers(&edited, &[at(&["n"]), n2()])
                .try_into()
                .expect("two paths asked");
            assert_eq!(
                toy::value_of::<i64>(n),
                1,
                "the probe's trial supposes n = 1"
            );
            assert_eq!(toy::value_of::<i64>(n2), n2_supposed);
        }
    }

    /// Root scope r: f, a cell over "f0" = 0, and the guard g on f over
    /// "g.m", whose members are y, a cell over the constant 9, the solve s
    /// over y trying 1 then 3, and c = y - 2, its constraint; the probe p
    /// over f and g/y, trying (true, 7), reads g/s, whose trials open
    /// inside the probe's since the guard reads f.
    fn solve_in_guard() -> Inputs {
        r(
            [
                ("f", cell([input("f0")])),
                ("g", guard(read(&["f"]), "g.m")),
                ("p", probe_of(&[&["f"], &["g", "y"]], &[&["g", "s"]])),
            ],
            [
                (named("f0"), int(0)),
                (
                    named("g.m"),
                    members([
                        (step("y"), cell([constant(int(9))])),
                        (
                            step("s"),
                            solve(input("s.problem"), [read(&["y"])], [read(&["c"])]),
                        ),
                        (step("c"), cell([read(&["y"]), constant(int(-2))])),
                    ]),
                ),
                (
                    named("problem"),
                    problem([vec![Part::Flag(true), Part::Int(7)]], 1),
                ),
                (
                    named("s.problem"),
                    problem([vec![Part::Int(1)], vec![Part::Int(3)]], 1),
                ),
            ],
        )
    }

    #[test]
    fn where_two_links_suppose_one_place_the_inner_link_s_outcome_is_held() {
        let design = solve_in_guard();
        let reference = probed(&design, &at(&["p"]));
        let under_s = chains_of(&reference, &[at(&["p"]), at(&["g", "s"])]);
        assert_eq!(under_s.len(), 2, "s tries y = 1, then 3, which holds");
        for (chain, y_supposed) in under_s.iter().zip([1, 3]) {
            let edited =
                EditedSnapshot::of_chain(&design, chain, &[]).expect("f and g/y are members");
            assert_eq!(
                *edited.replaced(),
                replaced([("g.m", &["y"]), ("r.m", &["f"])])
            );
            let [y] = answers(&edited, &[at(&["g", "y"])])
                .try_into()
                .expect("one path asked");
            assert_eq!(
                toy::value_of::<i64>(y),
                y_supposed,
                "s's trial supposes g/y inside the probe's, which supposes 7"
            );
        }
    }

    #[test]
    fn a_held_opener_holds_its_answer_and_its_solved_part_takes_its_part() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s3 = chains_of(&reference, &[p(), s3()]);
        assert_eq!(under_s3.len(), 4, "S3, counting 1, tries m = 0 to 3");
        let solution = toy::Solution(vec![toy::Part::Int(3)]);
        let held = [(s2(), constant_of(solution.clone()))];
        for (chain, m_supposed) in under_s3.iter().zip(0..) {
            let edited =
                EditedSnapshot::of_chain(&design, chain, &held).expect("S2 is a member of group");
            assert_eq!(
                *edited.replaced(),
                replaced([
                    ("group.m", &["solve"]),
                    ("inner.m", &["m"]),
                    ("r.m", &["n"])
                ])
            );
            let [s2, n2, m] = answers(&edited, &[s2(), n2(), m()])
                .try_into()
                .expect("three paths asked");
            assert_eq!(toy::value_of::<toy::Solution>(s2), solution);
            assert_eq!(toy::value_of::<i64>(n2), 3, "n2 takes S2's held part");
            assert_eq!(toy::value_of::<i64>(m), m_supposed);
        }
    }

    #[test]
    fn a_held_opener_whose_parent_is_a_collection_declines_the_edit() {
        let element = [step("list"), index(0)];
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("list", collection(read(&["n"]), input("elem"))),
                (
                    "p",
                    probe(input("problem"), [read(&["n"])], [declarer(element)]),
                ),
            ],
            [
                (named("n0"), int(2)),
                (named("elem"), declaration(cell([constant(int(1))]))),
                (named("problem"), problem([vec![Part::Int(5)]], 1)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let [chain] = chains_of(&reference, &[at(&["p"])])
            .try_into()
            .unwrap_or_else(|_| panic!("the probe tries one candidate"));
        let held = [(at(&["list"]).child(index(0)), constant_of(9_i64))];
        assert!(
            EditedSnapshot::of_chain(&design, &chain, &held).is_none(),
            "an element's declaration is the collection's, shared by every element"
        );
    }

    #[test]
    fn a_chain_of_one_with_nothing_held_is_the_edited_snapshot_of_its_trial() {
        for (design, probe) in [
            (guard_on_f(), at(&["p"])),
            (three_views(false), p()),
            (three_views(true), p()),
        ] {
            let reference = probed(&design, &probe);
            let depth_one = chains(&reference, &probe)
                .into_iter()
                .filter(|chain| chain.depth() == 1);
            let mut seen = 0;
            for chain in depth_one {
                seen += 1;
                let by_chain = EditedSnapshot::of_chain(&design, &chain, &[]);
                let by_trial = EditedSnapshot::of(&design, chain.innermost().trial);
                let (by_chain, by_trial) = (
                    by_chain.expect("the trial's places are members"),
                    by_trial.expect("the trial's places are members"),
                );
                assert_eq!(by_chain.inputs(), by_trial.inputs());
                assert_eq!(by_chain.replaced(), by_trial.replaced());
            }
            assert_eq!(seen, reference.trials(&probe).len());
        }
    }

    #[test]
    fn what_stays_of_an_answer_is_a_solution_absent_or_a_failure_held_as_a_constant() {
        let design = r(
            [
                (
                    "s",
                    solve(input("s.problem"), [read(&["x"])], [read(&["c"])]),
                ),
                ("x", solved_int(read(&["s"]), 0)),
                ("c", cell([read(&["x"]), constant(int(-2))])),
                (
                    "none_holds",
                    solve(input("t.problem"), [read(&["y"])], [read(&["y"])]),
                ),
                ("y", solved_int(read(&["none_holds"]), 0)),
            ],
            [
                (
                    named("s.problem"),
                    problem([vec![Part::Int(1)], vec![Part::Int(2)]], 1),
                ),
                (named("t.problem"), problem([vec![Part::Int(-1)]], 1)),
            ],
        );
        let mut core = fresh_core();
        let snapshot = core.snapshot(to_core(&design));
        let paths = ["s", "none", "none_holds", "c"].map(|name| at(&[name]).to_core());
        let demanded: Vec<&Path> = paths.iter().collect();
        let [solution, none, failure, int] = toy::answers_to(&mut core, &snapshot, &demanded)
            .try_into()
            .expect("four paths asked");
        let held = toy::Solution(vec![toy::Part::Int(2)]);
        assert_eq!(stayed(solution), Some(constant_of(held)));
        assert_eq!(stayed(none), Some(constant_absent()));
        let failed = toy::failed(failure.clone());
        assert_eq!(stayed(failure), Some(constant_failure(failed)));
        assert_eq!(stayed(int), None, "only a view-opener's answer stays");
    }
}
