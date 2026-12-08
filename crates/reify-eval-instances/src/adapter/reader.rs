//! One round's store (PRD 5.5): the answers a unit's reads have so far. An
//! answered reference reads its value, an absent one `Undef`; an unanswered
//! one is not here yet and is recorded missing, once, in first-asked order,
//! with the core ref it reads. An id outside the reference table reads
//! `Undef` (reify-expr's reader contract). A stand-in for `determined(x)`
//! reads whether `x` is defined once `x` is answered, and is not here yet,
//! with `x` missing, before. A read no kind builds yet is not here yet, and
//! the first one asked is recorded.
//!
//! A make asked at a chain the rounds have the made value of reads that
//! value, and is recorded answered; any other is recorded missing, once a
//! chain, and is not here yet ([`super::make`]). A make through an
//! iteration over a set is not here yet, and is recorded, never missing:
//! the rounds end refused (Q-I11). A make through an evaluation no call
//! site numbers is not here yet, and is recorded as a make no kind builds,
//! never missing: the rounds end unsupplied.

use std::cell::RefCell;
use std::collections::HashMap;

use reify_core::{PathStep, ValueCellId};
use reify_eval_core::Ref;
use reify_eval_source::{Reference, ReferenceRead, ReferenceRoot, ReferenceTable};
use reify_expr::{CellRead, MadeAt, MakeRequest, OpenRequest, PendingReader, UncalledFunction};
use reify_ir::Value;

use super::make::Make;
use super::state_tests::DeterminedReads;
use crate::cause::Class;
use crate::declarations::{ELEMENT, INSTANCE, WRITER};
use crate::failure::Unbuilt;
use crate::step_map;

pub(super) struct Reader<'r> {
    references: &'r ReferenceTable,
    determined: &'r DeterminedReads,
    answers: &'r HashMap<ValueCellId, Value>,
    made: &'r HashMap<Vec<u64>, Value>,
    /// The class of each reference answered undefined.
    classes: &'r HashMap<ValueCellId, Class>,
    asked: RefCell<Asked>,
}

/// What a round's reader reads from the rounds so far.
pub(super) struct Answers<'r> {
    pub(super) reads: &'r HashMap<ValueCellId, Value>,
    pub(super) made: &'r HashMap<Vec<u64>, Value>,
    pub(super) classes: &'r HashMap<ValueCellId, Class>,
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
    pub(super) answered_makes: Vec<Vec<u64>>,
    /// Whether a make was asked through an iteration over a set.
    pub(super) made_in_set_iteration: bool,
}

impl<'r> Reader<'r> {
    pub(super) fn new(
        references: &'r ReferenceTable,
        determined: &'r DeterminedReads,
        answers: Answers<'r>,
    ) -> Self {
        Self {
            references,
            determined,
            answers: answers.reads,
            made: answers.made,
            classes: answers.classes,
            asked: RefCell::default(),
        }
    }

    pub(super) fn asked(self) -> Asked {
        self.asked.into_inner()
    }

    fn not_here_yet(&self, reference: &Reference) -> CellRead {
        let mut asked = self.asked.borrow_mut();
        match core_ref(reference) {
            Ok(at) => {
                if !asked.missing.iter().any(|(id, _)| *id == reference.id) {
                    asked.missing.push((reference.id.clone(), at));
                }
            }
            Err(unbuilt) => {
                asked.unbuilt.get_or_insert(unbuilt);
            }
        }
        CellRead::NotHereYet
    }
}

impl PendingReader for Reader<'_> {
    fn read(&self, id: &ValueCellId) -> CellRead {
        let read = self.determined.cell_of(id).unwrap_or(id);
        let Some(reference) = self.references.get(read) else {
            return CellRead::Here(Value::Undef);
        };
        let Some(value) = self.answers.get(read) else {
            return self.not_here_yet(reference);
        };
        if read == id {
            CellRead::Here(value.clone())
        } else {
            CellRead::Here(Value::Bool(!value.is_undef()))
        }
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        let mut asked = self.asked.borrow_mut();
        let chain = match request.at {
            MadeAt::InASetIteration => {
                asked.made_in_set_iteration = true;
                return CellRead::NotHereYet;
            }
            MadeAt::Unnumbered => {
                asked.unbuilt.get_or_insert(Unbuilt::UnnumberedMake);
                return CellRead::NotHereYet;
            }
            MadeAt::Chain(chain) => chain,
        };
        if let Some(value) = self.made.get(chain) {
            asked.answered_makes.push(chain.clone());
            return CellRead::Here(value.clone());
        }
        if !asked.makes.iter().any(|make| make.chain == *chain) {
            asked
                .makes
                .push(Make::of_request(chain, request, self.classes));
        }
        CellRead::NotHereYet
    }

    /// Opening a value met in mid-expression is not built yet.
    fn open(&self, _request: &OpenRequest) -> CellRead {
        self.asked
            .borrow_mut()
            .unbuilt
            .get_or_insert(Unbuilt::OpeningAValue);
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
fn core_ref(reference: &Reference) -> Result<Ref, Unbuilt> {
    let query = match &reference.read {
        ReferenceRead::Value | ReferenceRead::Presence => None,
        ReferenceRead::Query(query) => Some(*query),
        ReferenceRead::ArgumentUnknown { .. } => return Err(Unbuilt::Unknown),
    };
    let binding = match reference.root {
        ReferenceRoot::Instance => INSTANCE,
        ReferenceRoot::Writer => WRITER,
        ReferenceRoot::Element => ELEMENT,
    };
    let mut at = Ref::binding(binding);
    let mut rest = reference.steps.as_slice();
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
            | PathStep::Auto(_)
            | PathStep::MadeList
            | PathStep::Made(_)
            | PathStep::Problem
            | PathStep::Solves => panic!(
                "a unit's reference holds only member, element, count, open, braces and \
                 as-value steps, not {step:?}"
            ),
        });
    }
    Ok(match query {
        Some(query) => at.step(step_map::structural_query(query)),
        None => at,
    })
}
