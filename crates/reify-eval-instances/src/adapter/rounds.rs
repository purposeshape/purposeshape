//! A unit evaluated in rounds (PRD 5.5), as a pure state machine: `next`
//! runs a round over the answers so far and gives the reads, the makes and
//! the opens still missing as one need, or the end; `answer` takes the
//! need's answers in need order. `drive` answers each need with one batched
//! read and the made and opened instances' declarations
//! (`core_seam::read_and_make`).
//!
//! A round asks for every cell its walk reaches, every operand and every
//! element of a quantifier included, but no arm of an `if` or a `match`
//! its condition does not take (rule A). A failed answer blocks the unit at
//! the first failed read in need order. Each round has a fresh sink of
//! runtime diagnostics and a fresh sink of the evaluator's undef causes,
//! and only the last round's are kept. The functions written in source the
//! unit reaches are attached to the evaluation; nothing else is: no
//! determinacy map, no selector hook and no compute dispatch. That the
//! rounds end is held by [`super::progress`]: a round asks only while the
//! rounds hold more answers than when one last asked.
//!
//! A constructor call with no pending argument asks a make (design 15.1,
//! rule B): the instance at its chain, with each argument's value and why
//! it is undefined, read from its origin by the class each undefined read
//! was answered ([`super::make`]). The made value is the made instance's
//! own value, read below the unit's node, and a failed one blocks the unit
//! there, unless a read of the same need failed. Inside an iteration over a
//! set the element's link stands where a list's index would (contract
//! 7.1), so each element makes its own instance. A make through an
//! evaluation no call site numbers ends the rounds `no-kind-supplied`,
//! naming it (`Unbuilt::UnnumberedMake`), before anything is made.
//!
//! A member read of a value met in mid-expression that the value does not
//! carry as a field asks an open ([`super::open`]): the member of the
//! instance opened from the value at the read's chain, read below the
//! unit's node. A member with a value, or undefined, is the read's answer,
//! an undefined one of its class with its ref recorded as an undefined
//! read, and a value its cell made with arguments that had no value with
//! its ref recorded as a reference's read of one is (D10(h)); nothing there
//! reads undefined, other; a member whose presence is undetermined reads
//! undefined of the guard's class; a failed one blocks the unit there; a
//! member that is no cell (an instance or a collection) ends the rounds
//! unsupplied, naming `Unbuilt::InstanceAsValue`. An open through an
//! iteration over a set is at a chain through its element, as a make is;
//! an open through an evaluation no call site numbers ends the rounds
//! unsupplied, naming it (`Unbuilt::UnnumberedOpen`), before it is asked.
//!
//! A built-in call given a shape asks a call ([`super::call`]): the answer
//! of the call child at the call's chain, read below the unit's node, of the
//! kind the kernel slot names for it. Its value, or undefined of its class,
//! is the call's; a failed one blocks the unit there, unless a read, a made
//! instance or an opened member of the same need failed first; a call the
//! slot names no kind for ends the rounds `no-kind-supplied`, naming the
//! call, unless one of those failed. A call through an evaluation no call
//! site numbers ends the rounds unsupplied, naming it
//! (`Unbuilt::UnnumberedCall`), before it is asked.
//!
//! A read typed geometry through a sub (a shape, a selector, or a list,
//! set, keyed value or option of them) is placed ([`crate::placed_read`]):
//! its need asks, after every reference's read, the placement of each sub
//! on its way, and the read is the member's value with every shape it
//! holds placed by each placement there is. A placement that reads nothing
//! there (a sub with no `at`) leaves it as it is; an undefined one makes
//! the read undefined of its class, the placement recorded among the
//! undefined reads; a failed one blocks the unit there, unless a
//! reference's read failed first; a value a placement refuses, one holding
//! a selector (`Unbuilt::SelectorOrGeometry`) or any other value that is no
//! shape (`Unbuilt::NotAShapeUnderPlacement`), ends the rounds unsupplied.
//! Each placement read is a ref the unit read.
//!
//! The rounds end in a `UnitEnd`: the value, its diagnostics, the refs
//! read, in need order and each once, and, where the value is undefined,
//! why. The first match of this order decides why: the whole unit is the
//! literal `undef`; the last round's undef-cause sink holds an operation
//! that had no value with every input defined; some read was undefined,
//! each of its class (a read of nothing there, or of a bare undefined
//! value, is other); some read gave a value its cell made with arguments
//! that had no value, of the class of each such read taken together
//! (D10(h)); otherwise an operation had no value. Where the value is
//! exactly one a make of the last round answered, inline or returned
//! through a function, the end also keeps the class of the arguments that
//! make had that had no value, so the unit's cell answers it beside the
//! value.
//!
//! Each reference of a need reads its own value of the one answer at its
//! core ref, by what it reads there. A value read of a node whose presence
//! is undetermined is undefined of the guard's class (D13 item 11: the one
//! failure a reader turns into a value), its cause the ref read, whose
//! failure names the guard; only a value read of a node that is no cell
//! ends the rounds. A `present` read is answered by
//! [`presence`](super::state_tests::presence), and a read of a
//! `constrained` node by [`constrained`](super::state_tests::constrained),
//! an undefined one recorded among the undefined reads with its class.

use std::cell::RefCell;
use std::collections::HashMap;

use reify_core::{CallChain, Diagnostic, ValueCellId};
use reify_eval_core::Ref;
use reify_eval_source::{ReferenceRead, Unit};
use reify_expr::{EvalContext, Evaluated, eval_expr_or_pending};
use reify_ir::{CompiledExpr, CompiledExprKind, Value, ValueMap};

use super::call::{Call, Called};
use super::make::{Made, Make};
use super::open::Open;
use super::progress::Progress;
use super::reader::{Answers, Autos, Reader, walked};
use super::roots::Roots;
use super::state_tests::{StateTests, constrained, presence, rewritten};
use super::unbuilt::census;
use crate::auto_sites::AutosAt;
use crate::cause::{Class, Undefined};
use crate::core_seam::{Answered, Read};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::placed_read::{composed, placements};

pub(crate) struct Rounds<'u> {
    unit: &'u Unit,
    /// The binding names its references are read through.
    roots: Roots,
    tree: CompiledExpr,
    tests: StateTests,
    autos: Autos,
    answers: HashMap<ValueCellId, Value>,
    /// Each reference answered undefined, with its class.
    classes: HashMap<ValueCellId, Class>,
    /// Each instance made.
    made: Made,
    /// The value of each member read of an opened value, by its chain.
    opened: HashMap<CallChain, Value>,
    /// The value of each call a child kind answered, by its chain.
    called: HashMap<CallChain, Value>,
    /// The placements each placed read asks, outermost first.
    placed: HashMap<ValueCellId, Vec<Ref>>,
    /// What each placement asked read.
    placements: HashMap<Ref, Placement>,
    /// Each ref answered, in need order, once.
    read: Vec<Ref>,
    /// Each ref answered undefined, with its class.
    undefined_reads: Vec<(Ref, Class)>,
    /// Each ref answered a value its cell made with arguments that had no
    /// value, with their class.
    made_reads: Vec<(Ref, Class)>,
    need: Vec<Needed>,
    /// The placements of the last need, read after its references'.
    placement_need: Vec<Ref>,
    makes: Vec<Make>,
    opens: Vec<Open>,
    calls: Vec<Call>,
    progress: Progress,
    ended: Option<Next>,
}

/// What a sub's placement read: a transform, nothing there (the sub is
/// written with no `at`), or undefined of a class.
#[derive(Debug, Clone)]
pub(super) enum Placement {
    At(Value),
    Absent,
    Undefined(Class),
}

/// One read of a need: the core ref, and the references it answers.
struct Needed {
    at: Ref,
    references: Vec<ValueCellId>,
}

/// What a unit's rounds ask next, or how they end.
#[derive(Debug, Clone)]
pub(crate) enum Next {
    Need(Need),
    Finished(Box<UnitEnd>),
    Blocked(Ref),
    /// The unit asks something no kind evaluates: what this crate does not
    /// build yet, or a call the kernel slot names no kind for.
    Unsupplied(InstanceFailure),
}

/// What a round still misses: the reads, in first-asked order, each once;
/// and the makes, the opens and the calls, each in first-asked order, each
/// chain once.
#[derive(Debug, Clone)]
pub(crate) struct Need {
    pub(crate) reads: Vec<Ref>,
    pub(crate) makes: Vec<Make>,
    pub(crate) opens: Vec<Open>,
    pub(crate) calls: Vec<Call>,
}

/// What a unit's rounds finished with; each kind decides what its result
/// is.
#[derive(Debug, Clone)]
pub(crate) struct UnitEnd {
    pub(crate) value: Value,
    /// The last round's runtime diagnostics.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Why the value is undefined; present exactly when it is.
    pub(crate) undefined: Option<Undefined>,
    /// Each ref the unit read, in need order, once.
    pub(crate) read: Vec<Ref>,
    /// Where the value is exactly one a make of the last round answered,
    /// the class of the arguments it was made with that had no value.
    pub(crate) made_with: Option<Class>,
}

impl<'u> Rounds<'u> {
    /// The rounds of `unit`, the constructor `auto`s it writes named at
    /// `autos_at`, where it writes any; with none, each reads as unbuilt.
    #[cfg(test)]
    pub(crate) fn new(unit: &'u Unit, autos_at: Option<&AutosAt>) -> Self {
        Self::rooted(unit, autos_at, Roots::OWN)
    }

    /// The rounds of `unit`, as [`Rounds::new`] gives them, its references
    /// read through `roots`.
    pub(crate) fn rooted(unit: &'u Unit, autos_at: Option<&AutosAt>, roots: Roots) -> Self {
        let (tree, tests) = rewritten(&unit.tree);
        Self {
            unit,
            roots,
            tree,
            tests,
            autos: autos_at.map_or_else(Autos::default, |at| Autos::of(unit, at)),
            answers: HashMap::new(),
            classes: HashMap::new(),
            made: Made::default(),
            opened: HashMap::new(),
            called: HashMap::new(),
            placed: placements(unit, walked)
                .into_iter()
                .map(|(id, placements)| {
                    let placements = placements
                        .into_iter()
                        .map(|placement| roots.rebased(placement))
                        .collect();
                    (id, placements)
                })
                .collect(),
            placements: HashMap::new(),
            read: Vec::new(),
            undefined_reads: Vec::new(),
            made_reads: Vec::new(),
            need: Vec::new(),
            placement_need: Vec::new(),
            makes: Vec::new(),
            opens: Vec::new(),
            calls: Vec::new(),
            progress: Progress::default(),
            ended: census(unit).map(|unbuilt| Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt))),
        }
    }

    pub(crate) fn next(&mut self) -> Next {
        assert!(
            self.need.is_empty()
                && self.makes.is_empty()
                && self.opens.is_empty()
                && self.calls.is_empty(),
            "a need is answered before the next round"
        );
        if let Some(ended) = &self.ended {
            return ended.clone();
        }
        self.progress.begin();
        let sink = RefCell::new(Vec::new());
        let causes = RefCell::new(Vec::new());
        let values = ValueMap::new();
        let context = EvalContext::new(&values, &self.unit.functions)
            .with_runtime_diagnostics(&sink)
            .with_undef_cause_sink(&causes);
        let answers = Answers {
            reads: &self.answers,
            made: &self.made,
            opened: &self.opened,
            called: &self.called,
            placements: &self.placements,
            classes: &self.classes,
        };
        let reader = Reader::new(
            &self.unit.references,
            &self.tests,
            &self.autos,
            &self.placed,
            answers,
            self.roots,
        );
        let evaluated = eval_expr_or_pending(&self.tree, &context, &reader);
        let asked = reader.asked();
        if let Some(unbuilt) = asked.unbuilt {
            return Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt));
        }
        match evaluated {
            Evaluated::Value(value) => {
                let undefined = value
                    .is_undef()
                    .then(|| self.undefined(!causes.into_inner().is_empty()));
                let made_with = self.made.class_of(&value, &asked.answered_makes);
                Next::Finished(Box::new(UnitEnd {
                    value,
                    diagnostics: sink.into_inner(),
                    undefined,
                    read: self.read.clone(),
                    made_with,
                }))
            }
            Evaluated::Pending => {
                assert!(
                    !asked.missing.is_empty()
                        || !asked.makes.is_empty()
                        || !asked.opens.is_empty()
                        || !asked.calls.is_empty(),
                    "a round of the unit {:?} is pending with no read, make, open or call missing",
                    self.unit.content
                );
                let held = self.held();
                self.progress.ask(&self.unit.content, held);
                self.need = needed(asked.missing);
                self.placement_need = asked.placements;
                self.makes = asked.makes;
                self.opens = asked.opens;
                self.calls = asked.calls;
                let placements = self.placement_need.iter().cloned();
                Next::Need(Need {
                    reads: self
                        .need
                        .iter()
                        .map(|needed| needed.at.clone())
                        .chain(placements)
                        .collect(),
                    makes: self.makes.clone(),
                    opens: self.opens.clone(),
                    calls: self.calls.clone(),
                })
            }
        }
    }

    /// How many answers the rounds hold.
    fn held(&self) -> usize {
        self.answers.len()
            + self.placements.len()
            + self.made.chains().count()
            + self.opened.len()
            + self.called.len()
    }

    /// Why the finished value is undefined, by the module's order;
    /// `operation_failed` where the last round's undef-cause sink holds an
    /// operation that had no value.
    fn undefined(&self, operation_failed: bool) -> Undefined {
        if matches!(self.unit.tree.kind, CompiledExprKind::Literal(Value::Undef)) {
            return Undefined::literal();
        }
        if operation_failed {
            return Undefined::operation();
        }
        if let Some(read) = Undefined::read(self.undefined_reads.clone()) {
            return read;
        }
        Class::of_all(self.made_reads.iter().map(|(_, class)| *class))
            .map_or_else(Undefined::operation, Undefined::argument)
    }

    /// Takes the answers to the last need: its reads', then, in `children`,
    /// its made instances' values and its opened instances' members, then,
    /// in `calls`, what each call gave, each in need order. The first answer
    /// that is no value ends the rounds, so a failed read before any failed
    /// made instance, that before any failed opened member, and that before
    /// any failed call or call the kernel slot names no kind for; a made,
    /// opened or called one's at the ref it is read at.
    pub(crate) fn answer(
        &mut self,
        mut answers: Vec<Answered>,
        mut children: Vec<Answered>,
        calls: Vec<Called>,
    ) {
        assert_eq!(
            answers.len(),
            self.need.len() + self.placement_need.len(),
            "a need is answered read for read"
        );
        let placement_answers = answers.split_off(self.need.len());
        let mut placed = Vec::new();
        assert_eq!(
            children.len(),
            self.makes.len() + self.opens.len(),
            "a need is answered make for make, then open for open"
        );
        assert_eq!(
            calls.len(),
            self.calls.len(),
            "a need is answered call for call"
        );
        let opened = children.split_off(self.makes.len());
        let made = children;
        for (needed, answered) in std::mem::take(&mut self.need).into_iter().zip(answers) {
            if !self.read.contains(&needed.at) {
                self.read.push(needed.at.clone());
            }
            for reference in needed.references {
                let presence_read = self
                    .unit
                    .references
                    .get(&reference)
                    .is_some_and(|read| read.read == ReferenceRead::Presence);
                let node_read = self.tests.node_subject(&reference).is_some();
                let reading = if node_read {
                    constrained(&answered).ok_or(NoValue::Blocked)
                } else if presence_read {
                    presence(&answered).ok_or(NoValue::Blocked)
                } else {
                    if let Answered::Value(_, Some(class)) = answered
                        && !self.made_reads.iter().any(|(at, _)| *at == needed.at)
                    {
                        self.made_reads.push((needed.at.clone(), class));
                    }
                    value_read(&answered)
                };
                let (value, undefined) = match reading {
                    Ok(reading) => reading,
                    Err(NoValue::Blocked) => {
                        self.ended.get_or_insert(Next::Blocked(needed.at.clone()));
                        continue;
                    }
                    Err(NoValue::Unsupplied(unbuilt)) => {
                        self.ended
                            .get_or_insert(Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt)));
                        continue;
                    }
                };
                if undefined.is_none() && self.placed.contains_key(&reference) {
                    placed.push((reference, value));
                } else {
                    self.take(
                        reference,
                        value,
                        undefined.map(|class| (needed.at.clone(), class)),
                    );
                }
            }
        }
        for (at, answered) in std::mem::take(&mut self.placement_need)
            .into_iter()
            .zip(placement_answers)
        {
            if !self.read.contains(&at) {
                self.read.push(at.clone());
            }
            let placement = match value_read(&answered) {
                _ if answered == Answered::Absent => Placement::Absent,
                Ok((value, None)) => Placement::At(value),
                Ok((_, Some(class))) => Placement::Undefined(class),
                Err(NoValue::Blocked) => {
                    self.ended.get_or_insert(Next::Blocked(at));
                    continue;
                }
                Err(NoValue::Unsupplied(unbuilt)) => {
                    self.ended
                        .get_or_insert(Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt)));
                    continue;
                }
            };
            self.placements.insert(at, placement);
        }
        for (reference, member) in placed {
            self.take_placed(reference, &member);
        }
        for (make, answered) in std::mem::take(&mut self.makes).into_iter().zip(made) {
            match answered {
                Answered::Value(value, _) => self.made.insert(make, value),
                Answered::Failed | Answered::Absent => {
                    self.ended.get_or_insert(Next::Blocked(make.value_at()));
                }
                other => {
                    panic!("a made instance's value is a value or blocks its maker, not {other:?}")
                }
            }
        }
        for (open, answered) in std::mem::take(&mut self.opens).into_iter().zip(opened) {
            if let Answered::Value(_, Some(class)) = answered {
                self.made_reads.push((open.value_at(), class));
            }
            match value_read(&answered) {
                Ok((value, undefined)) => {
                    if let Some(class) = undefined {
                        self.undefined_reads.push((open.value_at(), class));
                    }
                    self.opened.insert(open.chain, value);
                }
                Err(NoValue::Blocked) => {
                    self.ended.get_or_insert(Next::Blocked(open.value_at()));
                }
                Err(NoValue::Unsupplied(unbuilt)) => {
                    self.ended
                        .get_or_insert(Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt)));
                }
            }
        }
        for (call, called) in std::mem::take(&mut self.calls).into_iter().zip(calls) {
            let (value, undefined) = match called {
                Called::NoKind => {
                    self.ended
                        .get_or_insert(Next::Unsupplied(call.unsupplied()));
                    continue;
                }
                Called::Answered(Read::Value(answer)) => {
                    let value = answer.value().clone();
                    let undefined = value.is_undef().then_some(Class::Other);
                    (value, undefined)
                }
                Called::Answered(Read::Absent) => (Value::Undef, Some(Class::Other)),
                Called::Answered(Read::PresenceUndetermined(class)) => (Value::Undef, Some(class)),
                Called::Answered(Read::Failed) => {
                    self.ended.get_or_insert(Next::Blocked(call.value_at()));
                    continue;
                }
            };
            if let Some(class) = undefined {
                self.undefined_reads.push((call.value_at(), class));
            }
            self.called.insert(call.chain, value);
        }
    }
}

impl Rounds<'_> {
    /// Takes `value` as the answer to `reference`, undefined of a class
    /// where `undefined` gives the ref read and its class.
    fn take(&mut self, reference: ValueCellId, value: Value, undefined: Option<(Ref, Class)>) {
        if let Some((at, class)) = undefined {
            self.classes.insert(reference.clone(), class);
            if !self.undefined_reads.iter().any(|(read, _)| *read == at) {
                self.undefined_reads.push((at, class));
            }
        }
        self.answers.insert(reference, value);
    }

    /// Takes the placed read `reference`, whose member read the defined
    /// `member`: placed by each placement there is; undefined of the class
    /// of the outermost undefined one; none where one failed, which has
    /// ended the rounds; unsupplied where a placement refuses it.
    fn take_placed(&mut self, reference: ValueCellId, member: &Value) {
        let mut placements = Vec::new();
        for at in &self.placed[&reference] {
            match self.placements.get(at) {
                Some(Placement::At(value)) => placements.push(Some(value)),
                Some(Placement::Absent) => placements.push(None),
                Some(Placement::Undefined(class)) => {
                    let undefined = Some((at.clone(), *class));
                    self.take(reference, Value::Undef, undefined);
                    return;
                }
                None => return,
            }
        }
        match composed(member, &placements) {
            Ok(value) => self.take(reference, value, None),
            Err(unbuilt) => {
                self.ended
                    .get_or_insert(Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt)));
            }
        }
    }
}

/// Why a read gives the rounds no value, which ends them.
enum NoValue {
    /// What it read failed.
    Blocked,
    /// It asks what no kind builds yet.
    Unsupplied(Unbuilt),
}

/// What a value read reads of `answered`: the value, with the class of why
/// it is undefined where it is.
fn value_read(answered: &Answered) -> Result<(Value, Option<Class>), NoValue> {
    match answered {
        Answered::Value(Value::Undef, _) | Answered::Absent => {
            Ok((Value::Undef, Some(Class::Other)))
        }
        Answered::Value(value, _) => Ok((value.clone(), None)),
        Answered::Undefined(undefined) => Ok((Value::Undef, Some(undefined.class()))),
        Answered::PresenceUndetermined(class) => Ok((Value::Undef, Some(*class))),
        Answered::Failed => Err(NoValue::Blocked),
        Answered::NotACell => Err(NoValue::Unsupplied(Unbuilt::InstanceAsValue)),
    }
}

/// The reads of `missing`, each core ref once.
fn needed(missing: Vec<(ValueCellId, Ref)>) -> Vec<Needed> {
    let mut need: Vec<Needed> = Vec::new();
    for (reference, at) in missing {
        match need.iter_mut().find(|needed| needed.at == at) {
            Some(needed) => needed.references.push(reference),
            None => need.push(Needed {
                at,
                references: vec![reference],
            }),
        }
    }
    need
}

#[cfg(test)]
mod tests;
