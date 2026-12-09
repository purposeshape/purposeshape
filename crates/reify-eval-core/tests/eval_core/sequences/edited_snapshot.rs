//! The edited snapshot of one trial (catalogue C14): the snapshot the
//! trial's view was opened in, with each place the trial's own view
//! supposes holding its supposed outcome as a constant
//! (`crate::constant`). A fresh core with no view answers it, so what it
//! answers shares no view rule with the core, nor with the reference
//! interpreter, which decides trials by the core's rule.
//!
//! The edit is made in place: a supposed place's declaration is replaced in
//! the members input its parent scope or guard binds, or a root's in its
//! root input. A place whose declaration has another source, as an element
//! of a collection has, declines the edit, as do two supposed places whose
//! parents bind one members input at one step. Whatever else reads an edited
//! members input sees the edit too, so `single_view_reads` decides which
//! reads of the trial the edited snapshot speaks for.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Core, Declaration, Input, InputKey, Step};

use super::design::{Bind, Decl, Inputs, Key, ToyKind, Val, core_members, to_core};
use super::expected::{Expect, Out};
use super::reference::Trial;
use crate::constant::{constant_absent, constant_failure, constant_of, with_constants};
use crate::probe::Probe;
use crate::toy;

/// The core inputs of a trial's edited snapshot, and the members inputs
/// the edit replaced declarations in.
pub struct EditedSnapshot {
    inputs: Vec<(InputKey, Input)>,
    replaced: BTreeMap<String, BTreeSet<Step>>,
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
        let mut roots = BTreeMap::new();
        let mut edits: BTreeMap<&String, BTreeMap<Step, Declaration>> = BTreeMap::new();
        for (place, outcome) in trial.supposing() {
            let held = holding(outcome);
            let Some((parent, step)) = place.parent() else {
                let key = Key::Root(place.root.clone());
                if matches!(snapshot.get(&key), Some(Val::Decl(_))) {
                    roots.insert(key, held);
                }
                continue;
            };
            let Some(parent) = trial.reference().declared(&parent) else {
                continue;
            };
            let name = members_input(parent)?;
            let Some(Val::Members(members)) = snapshot.get(&Key::Named(name.clone())) else {
                continue;
            };
            if !members.contains_key(step) {
                continue;
            }
            let shared = edits.entry(name).or_default().insert(step.clone(), held);
            if shared.is_some() {
                return None;
            }
        }
        let replaced = edits
            .iter()
            .map(|(name, held)| (String::clone(name), held.keys().cloned().collect()))
            .collect();
        let edited = |key: &Key, value: &Val| match (key, value) {
            (Key::Root(_), _) => roots.get(key).cloned().map(toy::input_of),
            (Key::Named(name), Val::Members(members)) => {
                let held = edits.get(name)?;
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
    use super::{EditedSnapshot, fresh_core};
    use crate::toy;

    /// The root scope r over "r.m" holding `held`, beside `others`.
    fn r<'a>(
        held: impl IntoIterator<Item = (&'a str, Decl)>,
        others: impl IntoIterator<Item = (Key, Val)>,
    ) -> Inputs {
        let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
        let mut all = inputs([(root("r"), declaration(scope("r.m"))), (named("r.m"), held)]);
        all.extend(others);
        all
    }

    /// The path `steps` down from r, each step named.
    fn at(steps: &[&str]) -> ModelPath {
        path("r", steps.iter().map(|name| step(name)))
    }

    /// A binding to the place `steps` down from the declarer, each named.
    fn read(steps: &[&str]) -> Bind {
        declarer(steps.iter().map(|name| step(name)))
    }

    /// The probe of the problem at "problem" over `unknowns`, reading
    /// `constraints`.
    fn probe_of(unknowns: &[&[&str]], constraints: &[&[&str]]) -> Decl {
        probe(
            input("problem"),
            unknowns.iter().map(|steps| read(steps)),
            constraints.iter().map(|steps| read(steps)),
        )
    }

    /// The reference of `design` once it has answered the probe r/p.
    fn probed(design: &Inputs) -> Reference {
        let mut reference = Reference::new(design.clone());
        reference.answer(&at(&["p"])).expect("the design is valid");
        reference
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
        let reference = probed(&design);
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
        let reference = probed(&design);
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
        let reference = probed(&design);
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
        let reference = probed(&design);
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
        let reference = probed(&design);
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
        let reference = probed(&design);
        let edited = EditedSnapshot::of(&design, &trials(&reference)[0])
            .expect("nothing is declared at r/none");
        assert!(edited.replaced().is_empty(), "{:?}", edited.replaced());
        let [none, over_n] = answers(&edited, &[at(&["none"]), at(&["over_n"])])
            .try_into()
            .expect("two paths asked");
        assert!(absent(&none), "{none:?}");
        assert_eq!(toy::value_of::<i64>(over_n), 1);
    }
}
