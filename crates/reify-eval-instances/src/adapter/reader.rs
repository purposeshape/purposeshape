//! One round's store (PRD 5.5): the answers a unit's reads have so far. An
//! answered reference reads its value, an absent one `Undef`; an unanswered
//! one is not here yet and is recorded missing, once, in first-asked order,
//! with the core ref it reads. An id outside the reference table reads
//! `Undef` (reify-expr's reader contract). A stand-in for a state test
//! ([`super::state_tests`]) reads what its test makes of the reads it needs,
//! its subject's and the `constrained` node of its subject's holder, and is
//! not here yet, with each of those missing, before; one round records both.
//! An `auto` written as a constructor call's argument that rule F anchors
//! reads the unknown's cell at its site below the instance the unit's names
//! are read through ([`Autos`]); any other reads as no kind builds it. The
//! call written with such an `auto` is made at the chain its site names, or
//! the static numbering has drifted from the walk's, and the make panics
//! rather than read another call's unknown.
//! A placed read ([`crate::placed_read`]), missing, is recorded missing
//! with each placement of a sub on its way that the rounds have no answer
//! for, once each, so its member and its placements are asked in one
//! round; the rounds answer it the member's description placed.
//! A node read's core ref is the subject's holder, then
//! `/constrained[name]`. A read no kind builds yet is not here yet, and the
//! first one asked is recorded.
//!
//! A make asked at a chain the rounds have the made value of reads that
//! value, and is recorded answered; any other is recorded missing, once a
//! chain, and is not here yet ([`super::make`]). Inside an iteration over
//! a set the chain holds the element's link where a list's index would
//! stand, and is read as any other. A make through an evaluation no call
//! site numbers is not here yet, and is recorded as a make no kind builds,
//! never missing: the rounds end unsupplied.
//!
//! An open of a value met in mid-expression is read as a make is, by the
//! chain of its member read: answered where the rounds have the member's
//! value there, else recorded missing once a chain ([`super::open`]).
//! Through an evaluation no call site numbers it is not here yet, and is
//! recorded as an open no kind builds, never missing
//! (`Unbuilt::UnnumberedOpen`): the rounds end unsupplied. Each field the value holds undefined is of the
//! class the arguments of a make of the unit that answered an equal value
//! were made with, taken together, else other (D10(h)).
//!
//! A built-in call given a shape, which a child kind answers, is read as a
//! make is, by its chain: answered where the rounds have the call child's
//! answer there, else recorded missing once a chain ([`super::call`]); which
//! kind, if any, answers it is the kernel slot's to say, read once the
//! rounds ask a call. Through an evaluation no call site numbers it is not
//! here yet, and is recorded as a call no kind builds, never missing
//! (`Unbuilt::UnnumberedCall`): the rounds end unsupplied.

use std::cell::RefCell;
use std::collections::HashMap;

use reify_core::{CallChain, PathName, PathStep, ValueCellId};
use reify_eval_core::Ref;
use reify_eval_source::{
    ConstructorAuto, Reference, ReferenceRead, ReferenceRoot, ReferenceTable, Unit,
};
use reify_expr::{
    ArgumentOrigin, CallRequest, CellRead, MadeAt, MakeRequest, OpenRequest, PendingReader,
    UncalledFunction,
};
use reify_ir::Value;

use super::call::Call;
use super::make::{Made, Make};
use super::open::Open;
use super::roots::Roots;
use super::rounds::Placement;
use super::state_tests::{StandIn, StateTests};
use super::unbuilt::names_a_member_of_an_instance;
use crate::auto_sites::AutosAt;
use crate::cause::Class;
use crate::declarations::{ELEMENT, INSTANCE, WRITER};
use crate::failure::Unbuilt;
use crate::step_map;
use crate::subject_bindings;

pub(super) struct Reader<'r> {
    references: &'r ReferenceTable,
    tests: &'r StateTests,
    autos: &'r Autos,
    /// The placements each placed read asks, outermost first.
    placed: &'r HashMap<ValueCellId, Vec<Ref>>,
    answers: Answers<'r>,
    /// The binding names each core ref asked is read through.
    roots: Roots,
    asked: RefCell<Asked>,
}

/// The `auto`s a unit writes as constructor calls' arguments that rule F
/// anchors, by the reference each compiled to: where each is named, and
/// the core ref of its unknown's cell.
#[derive(Default)]
pub(super) struct Autos(HashMap<ValueCellId, AnchoredAuto>);

struct AnchoredAuto {
    auto: ConstructorAuto,
    at: Ref,
}

impl Autos {
    /// Those `unit` writes, named at `autos_at`, below the instance its
    /// names are read through.
    pub(super) fn of(unit: &Unit, autos_at: &AutosAt) -> Self {
        Self(
            unit.constructor_autos()
                .into_iter()
                .map(|(reference, auto)| {
                    let at = Ref::binding(INSTANCE).step(step_map::auto(&autos_at.site(&auto)));
                    (reference, AnchoredAuto { auto, at })
                })
                .collect(),
        )
    }

    /// Asserts that the call written with each anchored `auto` is made at
    /// the chain its site names. The call made there is given that `auto`,
    /// read alone, for the argument the site names; a call given it so
    /// anywhere else is one around it, whose argument holds that call, and
    /// is numbered before it in pre-order.
    ///
    /// # Panics
    ///
    /// Where either fails: the static chain reify-expr's `call_chains` gave
    /// has drifted from the chain the walk makes at, and the unknown read
    /// would be another call's.
    fn assert_made_at_their_sites(&self, request: &MakeRequest) {
        let MadeAt::Chain(at) = request.at else {
            return;
        };
        for (read, anchored) in &self.0 {
            let named = anchored.auto.chain.links();
            let given = given_alone(request, &anchored.auto.argument, read);
            let drifted = if at.links() == named {
                !given
            } else {
                given && at.links() > named
            };
            assert!(
                !drifted,
                "the call written with the `auto` read as {read:?} is not made at the chain \
                 its site names, {named:?} for `{}`: `{}` is made at {at:?}, {}",
                anchored.auto.argument.as_str(),
                request.definition,
                if given { "given it" } else { "not given it" },
            );
        }
    }
}

/// Whether `request` is given the read of `read` alone for `parameter`.
fn given_alone(request: &MakeRequest, parameter: &PathName, read: &ValueCellId) -> bool {
    request.arguments.iter().any(|argument| {
        argument.parameter == parameter.as_str()
            && matches!(
                &argument.origin,
                ArgumentOrigin::Computed { reads, .. } if reads.as_slice() == std::slice::from_ref(read)
            )
    })
}

/// What a round's reader reads from the rounds so far.
pub(super) struct Answers<'r> {
    pub(super) reads: &'r HashMap<ValueCellId, Value>,
    /// Each instance made.
    pub(super) made: &'r Made,
    /// The value of each member read of an opened value, by its chain.
    pub(super) opened: &'r HashMap<CallChain, Value>,
    /// The value of each call a child kind answered, by its chain.
    pub(super) called: &'r HashMap<CallChain, Value>,
    /// Each placement of a sub a placed read passes through, answered.
    pub(super) placements: &'r HashMap<Ref, Placement>,
    /// The class of each reference answered undefined.
    pub(super) classes: &'r HashMap<ValueCellId, Class>,
}

/// What asks for a child at a chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asking {
    Make,
    Open,
    Call,
}

/// What a round asked and found no answer to.
#[derive(Default)]
pub(super) struct Asked {
    /// Each reference missing, with the core ref it reads, in first-asked
    /// order.
    pub(super) missing: Vec<(ValueCellId, Ref)>,
    /// The first read asked that no kind builds yet.
    pub(super) unbuilt: Option<Unbuilt>,
    /// Each make missing, in first-asked order, once a chain.
    pub(super) makes: Vec<Make>,
    /// The chain of each make answered, in asked order.
    pub(super) answered_makes: Vec<CallChain>,
    /// Each open missing, in first-asked order, once a chain.
    pub(super) opens: Vec<Open>,
    /// Each call missing, in first-asked order, once a chain.
    pub(super) calls: Vec<Call>,
    /// Each placement a missing placed read asks and the rounds have no
    /// answer for, in first-asked order, once each.
    pub(super) placements: Vec<Ref>,
}

impl Asked {
    /// The chain `at` names, for `asking`; none, recorded, where it names
    /// none.
    fn chain<'a>(&mut self, at: &'a MadeAt, asking: Asking) -> Option<&'a CallChain> {
        let unbuilt = match (at, asking) {
            (MadeAt::Chain(chain), _) => return Some(chain),
            (MadeAt::Unnumbered, Asking::Make) => Unbuilt::UnnumberedMake,
            (MadeAt::Unnumbered, Asking::Open) => Unbuilt::UnnumberedOpen,
            (MadeAt::Unnumbered, Asking::Call) => Unbuilt::UnnumberedCall,
        };
        self.unbuilt.get_or_insert(unbuilt);
        None
    }
}

impl<'r> Reader<'r> {
    pub(super) fn new(
        references: &'r ReferenceTable,
        tests: &'r StateTests,
        autos: &'r Autos,
        placed: &'r HashMap<ValueCellId, Vec<Ref>>,
        answers: Answers<'r>,
        roots: Roots,
    ) -> Self {
        Self {
            references,
            tests,
            autos,
            placed,
            answers,
            roots,
            asked: RefCell::default(),
        }
    }

    pub(super) fn asked(self) -> Asked {
        self.asked.into_inner()
    }

    /// The answer to `id`, whose core ref is `at`; none, with `id` recorded
    /// missing once, or the part of it no kind builds recorded, before.
    fn answer(
        &self,
        id: &ValueCellId,
        at: impl FnOnce() -> Result<Ref, Unbuilt>,
    ) -> Option<&Value> {
        let answer = self.answers.reads.get(id);
        if answer.is_none() {
            let mut asked = self.asked.borrow_mut();
            match at() {
                Ok(at) => {
                    let at = self.roots.rebased(at);
                    if !asked.missing.iter().any(|(missing, _)| missing == id) {
                        asked.missing.push((id.clone(), at));
                    }
                    for placement in self.placed.get(id).into_iter().flatten() {
                        if !self.answers.placements.contains_key(placement)
                            && !asked.placements.contains(placement)
                        {
                            asked.placements.push(placement.clone());
                        }
                    }
                }
                Err(unbuilt) => {
                    asked.unbuilt.get_or_insert(unbuilt);
                }
            }
        }
        answer
    }

    /// What the state test `stand_in` reads of its subject `subject` and of
    /// its node, each asked in this round where it is not here.
    fn state_test(&self, stand_in: &StandIn, subject: &Reference) -> CellRead {
        let value = stand_in
            .reads_subject()
            .then(|| self.answer(&subject.id, || core_ref(subject)))
            .flatten();
        let node = stand_in
            .node
            .as_ref()
            .and_then(|node| self.answer(node, || Ok(node_ref(subject))));
        match stand_in.value(value, node) {
            Some(value) => CellRead::Here(value),
            None => CellRead::NotHereYet,
        }
    }
}

impl PendingReader for Reader<'_> {
    fn read(&self, id: &ValueCellId) -> CellRead {
        let stand_in = self.tests.stand_in(id);
        let read = stand_in.map_or(id, |stand_in| &stand_in.subject);
        let Some(reference) = self.references.get(read) else {
            return CellRead::Here(Value::Undef);
        };
        if let Some(stand_in) = stand_in {
            return self.state_test(stand_in, reference);
        }
        let at = || match self.autos.0.get(id) {
            Some(anchored) => Ok(anchored.at.clone()),
            None => core_ref(reference),
        };
        match self.answer(id, at) {
            Some(value) => CellRead::Here(value.clone()),
            None => CellRead::NotHereYet,
        }
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        self.autos.assert_made_at_their_sites(request);
        let mut asked = self.asked.borrow_mut();
        let Some(chain) = asked.chain(request.at, Asking::Make) else {
            return CellRead::NotHereYet;
        };
        if let Some(value) = self.answers.made.value(chain) {
            asked.answered_makes.push(chain.clone());
            return CellRead::Here(value.clone());
        }
        if !asked.makes.iter().any(|make| make.chain == *chain) {
            let make = Make::of_request(chain, request, self.answers.classes);
            asked.makes.push(make);
        }
        CellRead::NotHereYet
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        let mut asked = self.asked.borrow_mut();
        let Some(chain) = asked.chain(request.at, Asking::Open) else {
            return CellRead::NotHereYet;
        };
        if let Some(value) = self.answers.opened.get(chain) {
            return CellRead::Here(value.clone());
        }
        if !asked.opens.iter().any(|open| open.chain == *chain) {
            let made = self.answers.made;
            let undefined_fields = made.class_of(request.value, made.chains());
            let open = Open::of_request(chain, request, undefined_fields.unwrap_or(Class::Other));
            asked.opens.push(open);
        }
        CellRead::NotHereYet
    }

    fn function_not_called(&self, _function: &str, why: UncalledFunction) -> CellRead {
        let unbuilt = match why {
            UncalledFunction::NotInTable => Unbuilt::UnreachedFunction,
            UncalledFunction::NoOverloadMatches => Unbuilt::NoMatchingOverload,
        };
        self.asked.borrow_mut().unbuilt.get_or_insert(unbuilt);
        CellRead::NotHereYet
    }

    /// A built-in call given a shape: the call child's answer at its chain,
    /// where the rounds have it; else not here yet, recorded missing once a
    /// chain.
    fn call(&self, request: &CallRequest) -> CellRead {
        let mut asked = self.asked.borrow_mut();
        let Some(chain) = asked.chain(request.at, Asking::Call) else {
            return CellRead::NotHereYet;
        };
        if let Some(value) = self.answers.called.get(chain) {
            return CellRead::Here(value.clone());
        }
        if !asked.calls.iter().any(|call| call.chain == *chain) {
            asked.calls.push(Call::of_request(chain, request));
        }
        CellRead::NotHereYet
    }
}

/// The core ref `reference` reads: its root's binding, then one core step
/// per path step, a `let` written in a sub's braces being `/braces` and
/// its name; or the part of it no kind builds yet. A `present` read reads
/// the same ref as a value read of its path; a structural query reads the
/// list it names below that ref.
///
/// A unit's reference holds only member, element, count, open and braces
/// steps (reify-eval-source's reference walk), and a braces step only
/// before a member's, and may end in `/as-value`, a value read of an
/// instance or a collection; any other step is a broken table. Its open
/// step is a cell's `/open`, never a chained one: a value met in
/// mid-expression is opened by the evaluator's request, not by a
/// reference.
pub(crate) fn core_ref(reference: &Reference) -> Result<Ref, Unbuilt> {
    let query = match &reference.read {
        ReferenceRead::Value | ReferenceRead::Presence => None,
        ReferenceRead::Query(query) => Some(*query),
        ReferenceRead::ArgumentUnknown { .. } => return Err(Unbuilt::Unknown),
    };
    let at = walked(&reference.root, &reference.steps);
    Ok(match query {
        Some(query) => at.step(step_map::structural_query(query)),
        None => at,
    })
}

/// The core ref of the `constrained` node of `subject`'s last member, below
/// the instance holding it: every step of `subject` but the last.
///
/// # Panics
///
/// Where `subject` is no value read of a member of an instance (it ends in
/// no member's step, or reads a structural query, a presence or an
/// argument's unknown there), which the census refuses.
fn node_ref(subject: &Reference) -> Ref {
    assert!(
        names_a_member_of_an_instance(subject),
        "the census admits a state test of a value read of a member of an instance alone, \
         not of {:?} read as {:?}",
        subject.steps,
        subject.read
    );
    let Some((PathStep::Member(name), holder)) = subject.steps.split_last() else {
        unreachable!("checked by names_a_member_of_an_instance above")
    };
    walked(&subject.root, holder).step(step_map::constrained(name))
}

/// The core ref `steps` reach from `root`'s binding, one core step per path
/// step, a `let` written in a sub's braces being `/braces` and its name.
pub(crate) fn walked(root: &ReferenceRoot, steps: &[PathStep]) -> Ref {
    let mut at = match root {
        ReferenceRoot::Instance => Ref::binding(INSTANCE),
        ReferenceRoot::Writer => Ref::binding(WRITER),
        ReferenceRoot::Element => Ref::binding(ELEMENT),
        ReferenceRoot::Subject(subject) => Ref::binding(subject_bindings::binding(subject)),
    };
    let mut rest = steps;
    while let Some((step, after)) = rest.split_first() {
        rest = after;
        at = at.step(match step {
            PathStep::Member(name) => step_map::member(name),
            PathStep::Element(element) => step_map::element(element),
            PathStep::Count(collection) => step_map::count(collection),
            PathStep::Braces => {
                let Some((PathStep::Member(name), after)) = rest.split_first() else {
                    panic!(
                        "a unit's reference reads `/braces` only before a member's name, \
                         not before {:?}",
                        rest.first()
                    )
                };
                rest = after;
                step_map::braces_member(name)
            }
            PathStep::Open(None) => step_map::open(),
            PathStep::Open(Some(chain)) => panic!(
                "a unit's reference opens a cell's value at `/open`, never at `/open[{chain:?}]`"
            ),
            PathStep::AsValue => step_map::as_value(),
            PathStep::Summary
            | PathStep::Defs(_)
            | PathStep::Constraint(_)
            | PathStep::Purpose(_)
            | PathStep::Arguments
            | PathStep::Guard(_)
            | PathStep::At(_)
            | PathStep::Connect(_)
            | PathStep::Auto(_)
            | PathStep::MadeList
            | PathStep::Made(_)
            | PathStep::Problem
            | PathStep::Solves
            | PathStep::Brep
            | PathStep::Mesh
            | PathStep::Call(_)
            | PathStep::Tolerance
            | PathStep::Bodies
            | PathStep::Display
            | PathStep::ExportSet => panic!(
                "a unit's reference holds only member, element, count, open, braces and \
                 as-value steps, not {step:?}"
            ),
        });
    }
    at
}
