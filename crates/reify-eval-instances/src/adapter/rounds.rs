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
//! determinacy map, no selector hook and no compute dispatch.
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
//! A geometry read through a sub is placed ([`crate::placed_read`]): its
//! need asks, after every reference's read, the placement of each sub on
//! its way, and the read is the member's description placed by each
//! placement there is. A placement that reads nothing there (a sub with no
//! `at`) leaves it as it is; an undefined one makes the read undefined of
//! its class, the placement recorded among the undefined reads; a failed
//! one blocks the unit there, unless a reference's read failed first; a
//! selector read through a placed sub ends the rounds unsupplied
//! (`Unbuilt::SelectorOrGeometry`). Each placement read is a ref the unit
//! read.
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
use super::reader::{Answers, Autos, Reader, walked};
use super::state_tests::{StateTests, constrained, presence, rewritten};
use super::unbuilt::census;
use crate::auto_sites::AutosAt;
use crate::cause::{Class, Undefined};
use crate::core_seam::{Answered, Read};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::placed_read::{composed, placements};

pub(crate) struct Rounds<'u> {
    unit: &'u Unit,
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
    pub(crate) fn new(unit: &'u Unit, autos_at: Option<&AutosAt>) -> Self {
        let (tree, tests) = rewritten(&unit.tree);
        Self {
            unit,
            tree,
            tests,
            autos: autos_at.map_or_else(Autos::default, |at| Autos::of(unit, at)),
            answers: HashMap::new(),
            classes: HashMap::new(),
            made: Made::default(),
            opened: HashMap::new(),
            called: HashMap::new(),
            placed: placements(unit, walked),
            placements: HashMap::new(),
            read: Vec::new(),
            undefined_reads: Vec::new(),
            made_reads: Vec::new(),
            need: Vec::new(),
            placement_need: Vec::new(),
            makes: Vec::new(),
            opens: Vec::new(),
            calls: Vec::new(),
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
    /// ended the rounds; unsupplied where a selector is placed.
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
        let a_selector =
            matches!(member, Value::Geometry(description) if description.selector_kind().is_some());
        if a_selector && placements.iter().any(Option::is_some) {
            self.ended
                .get_or_insert(Next::Unsupplied(InstanceFailure::NotBuilt(
                    Unbuilt::SelectorOrGeometry,
                )));
            return;
        }
        let value = composed(member, &placements);
        self.take(reference, value, None);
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
mod tests {
    use std::collections::BTreeSet;

    use reify_core::{
        AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DimensionVector, PathElement,
        PathName,
    };
    use reify_eval_core::Ref;
    use reify_eval_source::{InstanceQuery, Unit};
    use reify_ir::{CompiledExprKind, Value};

    use super::{Next, Rounds};
    use crate::auto_sites::AutosAt;
    use crate::cause::{Class, Undefined};
    use crate::core_seam::Answered;
    use crate::declarations::{ELEMENT, INSTANCE, PLACE, WRITER};
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::step_map;
    use crate::structure_value::StructureValue;
    use crate::test_support::{
        argument_unit, compiled, forall_unit, in_entry, member_step, member_unit,
    };

    /// The core ref of a read rooted at `binding`, through members `steps`.
    fn through(binding: &str, steps: &[&str]) -> Ref {
        steps
            .iter()
            .fold(Ref::binding(binding), |at, step| at.step(member_step(step)))
    }

    fn own(steps: &[&str]) -> Ref {
        through(INSTANCE, steps)
    }

    fn writer(steps: &[&str]) -> Ref {
        through(WRITER, steps)
    }

    /// Steps `unit` to its end, answering each need with `answer`, and
    /// gives the end and every need in order.
    fn driven(unit: &Unit, answer: impl FnMut(&Ref) -> Answered) -> (Next, Vec<Vec<Ref>>) {
        driven_from(Rounds::new(unit, None), answer)
    }

    fn driven_from(
        mut rounds: Rounds<'_>,
        mut answer: impl FnMut(&Ref) -> Answered,
    ) -> (Next, Vec<Vec<Ref>>) {
        let mut needs = Vec::new();
        loop {
            match rounds.next() {
                Next::Need(need) => {
                    assert!(need.makes.is_empty(), "these units make nothing");
                    assert!(!need.reads.is_empty(), "a need asks for something");
                    let answers = need.reads.iter().map(&mut answer).collect();
                    needs.push(need.reads);
                    rounds.answer(answers, Vec::new(), Vec::new());
                }
                end => return (end, needs),
            }
            assert!(needs.len() < 10, "the rounds end: {needs:?}");
        }
    }

    fn finished(end: Next) -> Value {
        match end {
            Next::Finished(result) => result.value,
            other => panic!("the rounds finish with a value, not {other:?}"),
        }
    }

    /// The chain of these numbers.
    fn chain(numbers: &[u64]) -> CallChain {
        CallChain::new(numbers.to_vec()).expect("a non-empty chain")
    }

    fn length(millimetres: f64) -> Value {
        Value::Scalar {
            si_value: millimetres / 1000.0,
            dimension: DimensionVector::LENGTH,
        }
    }

    const P: &str = "structure def P { param use : Bool = true  param other : Bool = false  \
                     pub let v = use or other }\n";

    /// The links of `chain` that are elements of an iteration over a set.
    fn element_links(chain: &CallChain) -> usize {
        chain
            .links()
            .iter()
            .filter(|link| matches!(link, ChainLink::Element(_)))
            .count()
    }

    /// A plate of thickness `millimetres`.
    fn plate(millimetres: f64) -> Value {
        let t = PathName::new("t").expect("an identifier");
        StructureValue::new(in_entry("Plate"))
            .with_field(t, length(millimetres))
            .into_value()
    }

    /// The chain of the call or member read numbered `own` in the predicate
    /// of the quantifier numbered 0, at the set's element `element`.
    fn at_element(element: &Value, own: u64) -> CallChain {
        CallChain::of_links(vec![
            ChainLink::Number(0),
            ChainLink::Element(element.element_key()),
            ChainLink::Number(own),
        ])
        .expect("three links")
    }

    /// An instance made in an iteration over a set is named by its element
    /// (contract 7.1): two calls in the predicate, over two elements, are
    /// four makes in one need, each at a chain through its element, so the
    /// two calls `Plate(t: 1mm)` made with equal arguments are two makes.
    /// Each make is answered with the plate its own call makes, and the
    /// predicate holds for both elements only if each answer reaches the
    /// call it was made for.
    #[test]
    fn a_make_in_an_iteration_over_a_set_is_named_by_its_element() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def S { let m = forall e in set{1, 2}: \
             Plate(t: e * 1mm).t > e * Plate(t: 1mm).t - 0.5mm }\n",
        );
        // The quantifier is site 0 and its predicate's two calls sites 1
        // and 2.
        let made_at: Vec<(CallChain, Value)> = [1, 2]
            .into_iter()
            .flat_map(|e| {
                let element = Value::Int(e);
                [
                    (at_element(&element, 1), plate(e as f64)),
                    (at_element(&element, 2), plate(1.0)),
                ]
            })
            .collect();
        let mut rounds = Rounds::new(member_unit(&definitions, "S", "m"), None);
        let Next::Need(need) = rounds.next() else {
            panic!("the rounds ask for the makes");
        };
        assert!(need.reads.is_empty() && need.opens.is_empty());
        let chains: Vec<&CallChain> = need.makes.iter().map(|make| &make.chain).collect();
        let asked: BTreeSet<&CallChain> = chains.iter().copied().collect();
        let expected: BTreeSet<&CallChain> = made_at.iter().map(|(at, _)| at).collect();
        assert_eq!(
            asked, expected,
            "each make at its own chain through its element: {chains:?}"
        );
        assert_eq!(chains.len(), 4, "four makes, none asked twice: {chains:?}");
        let made = need
            .makes
            .iter()
            .map(|make| {
                let (_, value) = made_at
                    .iter()
                    .find(|(at, _)| *at == make.chain)
                    .unwrap_or_else(|| panic!("a make at {:?}", make.chain));
                Answered::Value(value.clone(), None)
            })
            .collect();
        rounds.answer(Vec::new(), made, Vec::new());
        assert_eq!(finished(rounds.next()), Value::Bool(true));
    }

    /// A constructor reached through an evaluation no call site numbers (a
    /// field's lambda, applied by `sample`) would make an instance with no
    /// name (contract 7.1), so the rounds end unsupplied naming it, before
    /// anything is made.
    #[test]
    fn a_make_through_an_unnumbered_application_ends_the_rounds_unsupplied() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def A { let s = \
             sample(fn_field(|p : Real| Plate(t: p * 1mm) == Plate(t: 2mm)), 2.0) }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "A", "s"), |_| Answered::Absent);
        let made = step_map::made(&chain(&[0])).space();
        assert!(
            needs
                .iter()
                .flatten()
                .all(|at| at.steps().iter().all(|step| step.space() != made)),
            "no make is asked of the core: {needs:?}"
        );
        assert_eq!(unsupplied(end), Unbuilt::UnnumberedMake);
    }

    /// A member read that opens a value in an iteration over a set opens it
    /// at a chain through its element: one open per element, each read
    /// below its own instance.
    #[test]
    fn an_open_in_an_iteration_over_a_set_is_named_by_its_element() {
        let definitions = compiled(
            "structure def Plate { param t : Length  pub let w = t * 2 }\n\
             structure def S { let m = exists p in set{Plate(t: 1mm), Plate(t: 2mm)}: \
             p.w > 1mm }\n",
        );
        // The quantifier is site 0, the set's two calls sites 1 and 2, and
        // `p.w` the tree's member read 0.
        let made_at = [(chain(&[1]), plate(1.0)), (chain(&[2]), plate(2.0))];
        let opened_at = [(plate(1.0), length(2.0)), (plate(2.0), length(4.0))]
            .map(|(p, w)| (at_element(&p, 0), w));
        let mut rounds = Rounds::new(member_unit(&definitions, "S", "m"), None);
        let mut opens = Vec::new();
        let end = loop {
            match rounds.next() {
                Next::Need(need) => {
                    assert!(need.reads.is_empty(), "the unit reads no cell");
                    let made = need.makes.iter().map(|make| {
                        let (_, value) = made_at
                            .iter()
                            .find(|(at, _)| *at == make.chain)
                            .unwrap_or_else(|| panic!("a make at {:?}", make.chain));
                        Answered::Value(value.clone(), None)
                    });
                    let opened = need.opens.iter().map(|open| {
                        let (_, w) = opened_at
                            .iter()
                            .find(|(at, _)| *at == open.chain)
                            .unwrap_or_else(|| panic!("an open at {:?}", open.chain));
                        Answered::Value(w.clone(), None)
                    });
                    let answered = made.chain(opened).collect();
                    opens.extend(need.opens.iter().map(|open| open.chain.clone()));
                    rounds.answer(Vec::new(), answered, Vec::new());
                }
                end => break end,
            }
            assert!(opens.len() <= 2, "{opens:?}");
        };
        assert_eq!(opens.len(), 2, "one open per element: {opens:?}");
        assert_ne!(opens[0], opens[1]);
        assert!(opens.iter().all(|at| element_links(at) == 1), "{opens:?}");
        assert_eq!(finished(end), Value::Bool(true));
    }

    /// A constructor's `auto` argument in a quantifier's predicate has no
    /// anchor, over a set as over a list (no call there has a static
    /// chain), so it answers no kind supplied in both.
    #[test]
    fn an_auto_in_a_quantifier_over_a_set_answers_as_over_a_list() {
        let end_over = |collection: &str| {
            let definitions = compiled(&format!(
                "structure def Plate {{ param t : Length }}\n\
                 structure def S {{ let m = exists e in {collection}: \
                 Plate(t: auto).t > e * 1mm }}\n"
            ));
            let (end, _) = driven(member_unit(&definitions, "S", "m"), |_| Answered::Absent);
            unsupplied(end)
        };
        assert_eq!(end_over("[1, 2]"), Unbuilt::Unknown);
        assert_eq!(end_over("set{1, 2}"), Unbuilt::Unknown);
    }

    /// A member read that opens a value through an evaluation no call site
    /// numbers ends the rounds unsupplied, naming an unnumbered open.
    #[test]
    fn an_open_through_an_unnumbered_application_ends_the_rounds_unsupplied() {
        let definitions = compiled(
            "structure def Plate { param t : Length  pub let w = t * 2 }\n\
             structure def A { param qs : List<Plate>  let s = \
             sample(fn_field(|p : Real| qs[0].w * p), 2.0) }\n",
        );
        let t = PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t, length(1.0))
            .into_value();
        let plates = Value::List(vec![plate]);
        let (end, _) = driven(member_unit(&definitions, "A", "s"), |_| {
            Answered::Value(plates.clone(), None)
        });
        assert_eq!(unsupplied(end), Unbuilt::UnnumberedOpen);
    }

    /// A lambda made by one cell and applied by another calls a function
    /// only the first cell's unit reaches: the rounds end unsupplied naming
    /// it, not a defined list of undefined elements.
    #[test]
    fn a_lambda_calling_a_function_its_applying_unit_does_not_reach_ends_unsupplied() {
        let definitions = compiled(
            "fn helper(i : Int) -> Length { i * 1mm }\n\
             structure def A { let f = |i : Int| helper(i)  let ps = generate(2, f) }\n",
        );
        let lambda = match Rounds::new(member_unit(&definitions, "A", "f"), None).next() {
            Next::Finished(result) => result.value,
            other => panic!("`f` has no reads and finishes at once, not {other:?}"),
        };
        let (end, _) = driven(member_unit(&definitions, "A", "ps"), |_| {
            Answered::Value(lambda.clone(), None)
        });
        assert_eq!(unsupplied(end), Unbuilt::UnreachedFunction);
    }

    /// A call relying on a parameter default of `undef` names a function
    /// the unit reaches, but its filled-in literal is typed `Error`, which no
    /// overload takes: the rounds end unsupplied naming that, not an
    /// unreached function.
    #[test]
    fn a_call_no_overload_of_a_reached_function_takes_ends_unsupplied() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             fn mk(t : Length = undef) -> Plate { Plate(t: t) }\n\
             structure def A { let e = mk() }\n",
        );
        let (end, _) = driven(member_unit(&definitions, "A", "e"), |_| Answered::Absent);
        assert_eq!(unsupplied(end), Unbuilt::NoMatchingOverload);
    }

    #[test]
    fn both_operands_of_or_are_needed_in_one_batch() {
        let definitions = compiled(P);
        let (end, needs) = driven(member_unit(&definitions, "P", "v"), |_| {
            Answered::Value(Value::Bool(true), None)
        });
        assert_eq!(needs, [vec![own(&["use"]), own(&["other"])]]);
        assert_eq!(finished(end), Value::Bool(true));
    }

    const RING: &str = "structure def Node { param inp : Bool = false   pub let out : Bool = inp }\n\
                        structure def S {\n\
                        sub a : Node { inp = false and self.b.out }\n\
                        sub b : Node { inp = not self.a.out }\n\
                        let z = if determined(self.a.out) then 1 else 2\n\
                        }\n";

    #[test]
    fn a_decided_and_still_needs_its_right_operand_through_the_writer() {
        let definitions = compiled(RING);
        let (end, needs) = driven(argument_unit(&definitions, "S", "a", "inp"), |_| {
            Answered::Value(Value::Bool(true), None)
        });
        assert_eq!(needs, [vec![writer(&["b", "out"])]]);
        assert_eq!(finished(end), Value::Bool(false));
    }

    #[test]
    fn every_element_of_a_quantifier_is_read() {
        let definitions = compiled(
            "structure def Q { param other : Bool = false  \
             pub let v = forall i in [0, 1]: if i == 0 then false else other }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "Q", "v"), |_| {
            Answered::Value(Value::Bool(true), None)
        });
        assert_eq!(needs, [vec![own(&["other"])]]);
        assert_eq!(finished(end), Value::Bool(false));
    }

    #[test]
    fn an_untaken_arm_is_never_needed() {
        let definitions = compiled(
            "structure def X { param x : Length = 1mm }\n\
             structure def T { param flag : Bool = true  sub s : X  \
             let r = if flag then self.s.x else 0mm }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "T", "r"), |_| {
            Answered::Value(Value::Bool(false), None)
        });
        assert_eq!(needs, [vec![own(&["flag"])]]);
        assert_eq!(finished(end), length(0.0));
    }

    /// `S.z`, answered `a.out` as `answer` gives.
    fn determined_of(answer: Answered) -> (Next, Vec<Vec<Ref>>) {
        let definitions = compiled(RING);
        let unit = member_unit(&definitions, "S", "z").clone();
        driven(&unit, |_| answer.clone())
    }

    #[test]
    fn determined_needs_its_cell_and_reads_whether_it_is_defined() {
        let (end, needs) = determined_of(Answered::Value(Value::Undef, None));
        assert_eq!(needs, [vec![own(&["a", "out"])]]);
        assert_eq!(finished(end), Value::Int(2));

        let (end, _) = determined_of(Answered::Value(Value::Bool(false), None));
        assert_eq!(finished(end), Value::Int(1));

        let (end, _) = determined_of(Answered::Absent);
        assert_eq!(finished(end), Value::Int(2));
    }

    #[test]
    fn determined_of_a_failure_is_blocked() {
        let (end, _) = determined_of(Answered::Failed);
        match end {
            Next::Blocked(at) => assert_eq!(at, own(&["a", "out"])),
            other => panic!("determined of a failure is blocked, not {other:?}"),
        }
    }

    /// State tests of a member: `constrained` of a sub's member and of an
    /// own one, `partially_determined` and `undetermined` of an own one, and
    /// `constrained` in an arm its condition does not take.
    const STATE_TESTS: &str = "structure def Plate { param t : Length = 1mm }\n\
                               structure def A { param t : Length = 1mm  param on : Bool = true  \
                               sub s : Plate  let c = constrained(self.s.t)  \
                               let ct = constrained(t)  let pd = partially_determined(t)  \
                               let ud = undetermined(t)  \
                               let arm = if on then true else constrained(t) }\n";

    /// The ref of the `constrained` node of the member `name` of the
    /// instance at `holder`, below the unit's own instance.
    fn node(holder: &[&str], name: &str) -> Ref {
        own(holder).step(step_map::constrained(
            &PathName::new(name).expect("an identifier"),
        ))
    }

    fn state_test(member: &str, answer: impl FnMut(&Ref) -> Answered) -> (Next, Vec<Vec<Ref>>) {
        let definitions = compiled(STATE_TESTS);
        let unit = member_unit(&definitions, "A", member).clone();
        driven(&unit, answer)
    }

    /// `constrained` reads its subject's node, never the subject: true or
    /// false as the node answers; false where the holder is absent;
    /// undefined of the class of a holder whose presence is undetermined,
    /// caused by the node's ref; blocked where the node failed.
    #[test]
    fn constrained_reads_the_node_of_its_subject_s_holder() {
        let at = node(&["s"], "t");
        let (end, needs) = state_test("c", |_| Answered::Value(Value::Bool(true), None));
        assert_eq!(needs, [vec![at.clone()]]);
        assert_eq!(finished(end), Value::Bool(true));

        let (end, _) = state_test("c", |_| Answered::Absent);
        assert_eq!(finished(end), Value::Bool(false));

        let (end, _) = state_test("c", |_| Answered::PresenceUndetermined(Class::Partial));
        match end {
            Next::Finished(end) => {
                assert_eq!(end.value, Value::Undef);
                assert_eq!(
                    end.undefined,
                    Undefined::read(vec![(at.clone(), Class::Partial)])
                );
            }
            other => panic!("the unit finishes undefined, not {other:?}"),
        }

        let (end, _) = state_test("c", |_| Answered::Failed);
        assert!(
            matches!(&end, Next::Blocked(blocked) if *blocked == at),
            "{end:?}"
        );

        let (_, needs) = state_test("ct", |_| Answered::Value(Value::Bool(false), None));
        assert_eq!(needs, [vec![node(&[], "t")]]);
    }

    /// The node's answer and the subject's, `t` given as `subject` gives and
    /// the node as `constrained` gives.
    fn both(member: &str, constrained: &Answered, subject: &Answered) -> Value {
        let at = node(&[], "t");
        let (end, needs) = state_test(member, |read| {
            if *read == at {
                constrained.clone()
            } else {
                subject.clone()
            }
        });
        assert_eq!(needs, [vec![own(&["t"]), at.clone()]], "one need asks both");
        finished(end)
    }

    #[test]
    fn partially_determined_is_constrained_and_not_determined() {
        let yes = Answered::Value(Value::Bool(true), None);
        let no = Answered::Value(Value::Bool(false), None);
        let unknown = Answered::PresenceUndetermined(Class::Partial);
        let undefined = Answered::Undefined(Undefined::literal());
        let defined = Answered::Value(length(1.0), None);
        assert_eq!(both("pd", &yes, &undefined), Value::Bool(true));
        assert_eq!(both("pd", &yes, &defined), Value::Bool(false));
        assert_eq!(both("pd", &no, &undefined), Value::Bool(false));
        assert_eq!(both("pd", &unknown, &undefined), Value::Undef);
        assert_eq!(both("pd", &unknown, &defined), Value::Bool(false));
    }

    #[test]
    fn undetermined_is_neither_determined_nor_constrained() {
        let yes = Answered::Value(Value::Bool(true), None);
        let no = Answered::Value(Value::Bool(false), None);
        let unknown = Answered::PresenceUndetermined(Class::Partial);
        let undefined = Answered::Undefined(Undefined::literal());
        let defined = Answered::Value(length(1.0), None);
        assert_eq!(both("ud", &no, &undefined), Value::Bool(true));
        assert_eq!(both("ud", &yes, &undefined), Value::Bool(false));
        assert_eq!(both("ud", &no, &defined), Value::Bool(false));
        assert_eq!(both("ud", &unknown, &undefined), Value::Undef);
    }

    #[test]
    fn a_state_test_in_an_untaken_arm_asks_nothing() {
        let (end, needs) = state_test("arm", |_| Answered::Value(Value::Bool(true), None));
        assert_eq!(needs, [vec![own(&["on"])]]);
        assert_eq!(finished(end), Value::Bool(true));
    }

    #[test]
    fn two_failures_block_at_the_first_in_need_order() {
        let definitions = compiled(
            "structure def A { param a : Length = 1mm  param b : Length = 2mm  let z = b + a }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "A", "z"), |_| Answered::Failed);
        assert_eq!(needs, [vec![own(&["b"]), own(&["a"])]]);
        match end {
            Next::Blocked(at) => assert_eq!(at, own(&["b"])),
            other => panic!("two failures block, not {other:?}"),
        }
    }

    #[test]
    fn a_failed_read_blocks_before_a_failed_make_of_the_same_need() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def A { param w : Length = 2mm  \
             let d = [Plate(t: 1mm), Plate(t: w)] }\n",
        );
        let mut rounds = Rounds::new(member_unit(&definitions, "A", "d"), None);
        let Next::Need(need) = rounds.next() else {
            panic!("the first round needs a read and a make");
        };
        assert_eq!(need.reads, [own(&["w"])]);
        assert_eq!(need.makes.len(), 1, "the literal-argument call makes");
        rounds.answer(vec![Answered::Failed], vec![Answered::Failed], Vec::new());
        match rounds.next() {
            Next::Blocked(at) => assert_eq!(at, own(&["w"])),
            other => panic!("the failed read blocks, not {other:?}"),
        }
    }

    #[test]
    fn a_read_is_its_root_binding_then_one_member_step_per_path_step() {
        let definitions = compiled(RING);
        let (_, own_needs) = driven(member_unit(&definitions, "S", "z"), |_| Answered::Absent);
        assert_eq!(
            own_needs[0],
            [Ref::binding(INSTANCE)
                .step(member_step("a"))
                .step(member_step("out"))]
        );
        let (_, writer_needs) = driven(argument_unit(&definitions, "S", "b", "inp"), |_| {
            Answered::Absent
        });
        assert_eq!(
            writer_needs[0],
            [Ref::binding(WRITER)
                .step(member_step("a"))
                .step(member_step("out"))]
        );
    }

    const PLACED: &str = "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n\
                          structure def Pair { \
                          sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))  \
                          let ub = self.b.body  let uw = self.b.w }\n";

    /// A geometry read through a sub asks its member and the sub's
    /// placement in one round (rule A), so the placement costs no round.
    #[test]
    fn a_placed_read_asks_its_member_and_its_placement_in_one_round() {
        let definitions = compiled(PLACED);
        let b = PathName::new("b").expect("an identifier");
        let (_, needs) = driven(member_unit(&definitions, "Pair", "ub"), |_| {
            Answered::Value(Value::Undef, None)
        });
        assert_eq!(
            needs,
            [vec![
                own(&["b", "body"]),
                Ref::binding(INSTANCE).step(step_map::at(&b))
            ]]
        );
    }

    /// A read through a sub that is no geometry reads no placement, so it
    /// does not re-run when the sub moves.
    #[test]
    fn a_read_through_a_sub_that_is_no_geometry_reads_no_placement() {
        let definitions = compiled(PLACED);
        let (end, needs) = driven(member_unit(&definitions, "Pair", "uw"), |_| {
            Answered::Value(length(10.0), None)
        });
        assert_eq!(needs, [vec![own(&["b", "w"])]]);
        let Next::Finished(end) = end else {
            panic!("`Pair.uw` finishes: {end:?}");
        };
        assert_eq!(end.read, [own(&["b", "w"])]);
    }

    /// The core ref of `Pair`'s placement of `b`.
    fn at_b() -> Ref {
        let b = PathName::new("b").expect("an identifier");
        Ref::binding(INSTANCE).step(step_map::at(&b))
    }

    /// `Pair.ub` driven with `b`'s body a box and `b`'s placement answered
    /// `placement`.
    fn placed_with(placement: Answered) -> Next {
        let definitions = compiled(PLACED);
        let side = length(10.0);
        let body =
            reify_ir::GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
                .expect("`box` of three lengths is a description");
        driven(member_unit(&definitions, "Pair", "ub"), |at| {
            if *at == at_b() {
                placement.clone()
            } else {
                Answered::Value(Value::Geometry(body.clone()), None)
            }
        })
        .0
    }

    /// An undefined placement makes the placed read undefined of its
    /// class, the placement among the undefined reads and the refs read.
    #[test]
    fn an_undefined_placement_makes_the_placed_read_undefined_of_its_class() {
        match placed_with(Answered::PresenceUndetermined(Class::Partial)) {
            Next::Finished(end) => {
                assert_eq!(end.value, Value::Undef);
                assert_eq!(
                    end.undefined,
                    Undefined::read(vec![(at_b(), Class::Partial)])
                );
                assert_eq!(end.read, [own(&["b", "body"]), at_b()]);
            }
            other => panic!("the unit finishes undefined, not {other:?}"),
        }
    }

    /// A failed placement blocks the placed read at the placement.
    #[test]
    fn a_failed_placement_blocks_the_placed_read_there() {
        let end = placed_with(Answered::Failed);
        assert!(
            matches!(&end, Next::Blocked(at) if *at == at_b()),
            "{end:?}"
        );
    }

    #[test]
    fn a_unit_with_no_reads_finishes_at_once() {
        let definitions = compiled("structure def A { let k = 2mm * 3 }\n");
        let mut rounds = Rounds::new(member_unit(&definitions, "A", "k"), None);
        match rounds.next() {
            Next::Finished(result) => {
                assert_eq!(result.value, length(6.0));
                assert!(result.diagnostics.is_empty());
            }
            other => panic!("a unit with no reads finishes at once, not {other:?}"),
        }
    }

    const READS: &str = "structure def Fan { param d : Length = 40mm }\n\
                         structure def Vent { param area : Length = 10mm }\n\
                         structure def R { param flag : Bool = false  sub s : Fan  \
                         sub vents : List<Vent>  \
                         let p = present(self.s)  \
                         let n = self.children.count  \
                         let a0 = vents[0].area  \
                         let untaken = if flag then present(self.s) else false }\n";

    fn unsupplied(end: Next) -> Unbuilt {
        match end {
            Next::Unsupplied(InstanceFailure::NotBuilt(unbuilt)) => unbuilt,
            other => panic!("the rounds end unsupplied, not {other:?}"),
        }
    }

    #[test]
    fn presence_of_an_instance_is_read_as_its_own_value() {
        let definitions = compiled(READS);
        let (end, needs) = driven(member_unit(&definitions, "R", "p"), |_| Answered::NotACell);
        assert_eq!(needs, [vec![own(&["s"])]]);
        assert_eq!(finished(end), Value::Bool(true));
    }

    #[test]
    fn a_structural_query_reads_its_list_as_a_cell() {
        let definitions = compiled(READS);
        let children = Value::List(vec![Value::Bool(true); 3]);
        let (end, needs) = driven(member_unit(&definitions, "R", "n"), |_| {
            Answered::Value(children.clone(), None)
        });
        assert_eq!(
            needs,
            [vec![Ref::binding(INSTANCE).step(
                step_map::structural_query(InstanceQuery::Children)
            )]]
        );
        assert_eq!(finished(end), Value::Int(3));
    }

    const ELEMENTS: &str = "structure def Vent { param w : Length = 2mm }\n\
                            structure def E { sub vents : List<Vent>  \
                            constraint vents.count == 3  \
                            let a2 = vents[2].w  \
                            let c = vents.count  \
                            forall v in vents : constraint v.w > 5mm }\n";

    /// The refs the first round of `unit` needs.
    fn first_needs(unit: &Unit) -> Vec<Ref> {
        let (_, needs) = driven(unit, |_| Answered::Absent);
        needs.into_iter().next().unwrap_or_default()
    }

    #[test]
    fn an_element_a_count_and_a_forall_blocks_element_are_refs() {
        let definitions = compiled(ELEMENTS);
        let vents = PathName::new("vents").expect("an identifier");
        assert_eq!(
            first_needs(member_unit(&definitions, "E", "a2")),
            [Ref::binding(INSTANCE)
                .step(member_step("vents"))
                .step(step_map::element(&PathElement::Index(2)))
                .step(member_step("w"))]
        );
        assert_eq!(
            first_needs(member_unit(&definitions, "E", "c")),
            [Ref::binding(INSTANCE).step(step_map::count(&vents))]
        );
        assert_eq!(
            first_needs(forall_unit(&definitions, "E")),
            [Ref::binding(ELEMENT).step(member_step("w"))]
        );
    }

    #[test]
    fn a_parameter_of_a_structure_valued_parameter_is_read_from_its_value() {
        let definitions = compiled(
            "structure def Plate { param t : Length = 1mm }\n\
             structure def A { param p : Plate  let q = p.t }\n",
        );
        let t = PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t, length(2.0))
            .into_value();
        let (end, needs) = driven(member_unit(&definitions, "A", "q"), |_| {
            Answered::Value(plate.clone(), None)
        });
        assert_eq!(needs, [vec![own(&["p"])]]);
        assert_eq!(finished(end), length(2.0));
    }

    #[test]
    fn an_unbuilt_read_in_an_untaken_arm_is_never_asked() {
        let definitions = compiled(READS);
        let (end, needs) = driven(member_unit(&definitions, "R", "untaken"), |_| {
            Answered::Value(Value::Bool(false), None)
        });
        assert_eq!(needs, [vec![own(&["flag"])]]);
        assert_eq!(finished(end), Value::Bool(false));
    }

    #[test]
    fn an_instance_read_as_a_value_is_not_built() {
        let definitions = compiled(P);
        let (end, _) = driven(member_unit(&definitions, "P", "v"), |_| Answered::NotACell);
        assert_eq!(unsupplied(end), Unbuilt::InstanceAsValue);
    }

    #[test]
    fn a_form_not_built_ends_the_rounds_before_any_read() {
        let definitions = compiled(
            "fn d(x : Length) -> Bool { determined(x) }\n\
             structure def A { param t : Length = 1mm  \
             let c = if t > 0mm then d(t) else false }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "A", "c"), |_| Answered::Absent);
        assert!(needs.is_empty(), "nothing is read: {needs:?}");
        assert_eq!(unsupplied(end), Unbuilt::StateTest);
    }

    /// D10(h) as ruled: an undefined parameter read back out of a value is
    /// partial when the reading's cell made that value, and other when the
    /// value flowed through another cell. A read of a cell carries, beside a
    /// value the cell made, the class of the undefined parameters it was
    /// made with. The field is read in a function the unit calls, so the
    /// class crosses a call.
    #[test]
    fn a_value_read_beside_the_class_it_was_made_with_gives_that_class() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             fn thick(p : Plate) -> Length { p.t }\n\
             structure def A { param d : Plate  let r = thick(d) <= 8mm }\n",
        );
        let t = PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t, Value::Undef)
            .into_value();
        let class_of = |made_with: Option<Class>| {
            let unit = member_unit(&definitions, "A", "r");
            let (end, needs) = driven(unit, |_| Answered::Value(plate.clone(), made_with));
            assert_eq!(needs, [vec![own(&["d"])]]);
            match end {
                Next::Finished(end) if end.value == Value::Undef => end
                    .undefined
                    .expect("an undefined end has its cause")
                    .class(),
                other => panic!("the unit finishes undefined, not {other:?}"),
            }
        };
        assert_eq!(class_of(Some(Class::Partial)), Class::Partial);
        assert_eq!(class_of(Some(Class::Other)), Class::Other);
        assert_eq!(class_of(None), Class::Other);
    }

    /// Steps `unit` to its end, answering each read with `answer` and each
    /// make with `made`, and gives the class its end keeps beside its value.
    fn made_with_of(unit: &Unit, answer: impl Fn(&Ref) -> Answered, made: &Value) -> Option<Class> {
        let mut rounds = Rounds::new(unit, None);
        for _ in 0..10 {
            match rounds.next() {
                Next::Need(need) => {
                    let reads = need.reads.iter().map(&answer).collect();
                    let values = need
                        .makes
                        .iter()
                        .map(|_| Answered::Value(made.clone(), None))
                        .collect();
                    rounds.answer(reads, values, Vec::new());
                }
                Next::Finished(end) => return end.made_with,
                other => panic!("the rounds finish, not {other:?}"),
            }
        }
        panic!("the rounds end")
    }

    /// A value that is exactly one the last round made, inline or returned
    /// through a function, keeps the class of the arguments it was made
    /// with that had no value; a value read from another cell, one made
    /// with every argument defined, and one that only holds a made value
    /// keep none.
    #[test]
    fn a_value_the_unit_made_keeps_the_class_of_its_undefined_arguments() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             fn mk(t : Length) -> Plate { Plate(t: t) }\n\
             structure def A { param u : Length  param w : Length = 1mm  \
             let d = Plate(t: u)  let f = mk(u)  let g = Plate(t: w)  \
             let h = [Plate(t: u)]  let e = d }\n",
        );
        let t = PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t, Value::Undef)
            .into_value();
        let answer = |at: &Ref| {
            if *at == own(&["u"]) {
                Answered::Undefined(Undefined::no_value_given(true))
            } else if *at == own(&["w"]) {
                Answered::Value(length(1.0), None)
            } else {
                Answered::Value(plate.clone(), Some(Class::Partial))
            }
        };
        let of = |member| made_with_of(member_unit(&definitions, "A", member), answer, &plate);
        assert_eq!(of("d"), Some(Class::Partial));
        assert_eq!(of("f"), Some(Class::Partial));
        assert_eq!(of("g"), None);
        assert_eq!(of("h"), None);
        assert_eq!(of("e"), None);
    }

    /// Steps `unit` to its end, answering each make with `made` and each
    /// open with `opened`, and gives the end and the step of each open.
    fn opened_with(unit: &Unit, made: &Value, opened: &Answered) -> (Next, Vec<Ref>) {
        let mut rounds = Rounds::new(unit, None);
        let mut opens = Vec::new();
        for _ in 0..10 {
            match rounds.next() {
                Next::Need(need) => {
                    assert!(need.reads.is_empty(), "the unit reads no cell");
                    let makes = need
                        .makes
                        .iter()
                        .map(|_| Answered::Value(made.clone(), None));
                    let open = need.opens.iter().map(|_| opened.clone());
                    opens.extend(need.opens.iter().map(|open| open.value_at()));
                    rounds.answer(Vec::new(), makes.chain(open).collect(), Vec::new());
                }
                end => return (end, opens),
            }
        }
        panic!("the rounds end")
    }

    /// A member read the made value does not carry opens it at the read's
    /// chain, below the unit's own place, and reads the member there: a
    /// value is the answer; nothing there is undefined, other; a member
    /// whose presence is undetermined is undefined of its class; a failed
    /// one blocks the unit there; an instance ends the rounds unsupplied. A
    /// field the value carries opens nothing.
    #[test]
    fn a_member_read_of_a_made_value_opens_it_and_reads_the_member() {
        let definitions = compiled(
            "structure def Plate { param t : Length  pub let area = t * 40mm }\n\
             structure def A { let a = Plate(t: 1mm).area  let t = Plate(t: 1mm).t }\n",
        );
        let t = PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t, length(1.0))
            .into_value();
        let unit = member_unit(&definitions, "A", "a");
        let area = Ref::binding(PLACE)
            .step(step_map::open_chain(&chain(&[0])))
            .step(member_step("area"));

        let (end, opens) = opened_with(unit, &plate, &Answered::Value(length(40.0), None));
        assert_eq!(opens, std::slice::from_ref(&area));
        assert_eq!(finished(end), length(40.0));

        let undefined_of = |answered: Answered| match opened_with(unit, &plate, &answered).0 {
            Next::Finished(end) if end.value == Value::Undef => end.undefined,
            other => panic!("the unit finishes undefined, not {other:?}"),
        };
        let read = |class| Undefined::read(vec![(area.clone(), class)]);
        assert_eq!(undefined_of(Answered::Absent), read(Class::Other));
        assert_eq!(
            undefined_of(Answered::PresenceUndetermined(Class::Partial)),
            read(Class::Partial)
        );

        let (end, _) = opened_with(unit, &plate, &Answered::Failed);
        assert!(matches!(&end, Next::Blocked(at) if *at == area), "{end:?}");
        let (end, _) = opened_with(unit, &plate, &Answered::NotACell);
        assert_eq!(unsupplied(end), Unbuilt::InstanceAsValue);

        let field = member_unit(&definitions, "A", "t");
        let (end, opens) = opened_with(field, &plate, &Answered::Failed);
        assert!(opens.is_empty(), "a field opens nothing: {opens:?}");
        assert_eq!(finished(end), length(1.0));
    }

    /// An opened member that is a value its cell made with arguments that
    /// had no value is read as a reference to such a value is (D10(h)): a
    /// field undefined in it gives the unit that class, as an argument's.
    #[test]
    fn an_opened_member_made_with_undefined_arguments_gives_their_class() {
        let definitions = compiled(
            "structure def Inner { param t : Length }\n\
             structure def Plate { param t : Length  pub let inner = Inner(t: t) }\n\
             structure def A { let i = Plate(t: 1mm).inner.t }\n",
        );
        let t = || PathName::new("t").expect("an identifier");
        let plate = StructureValue::new(in_entry("Plate"))
            .with_field(t(), length(1.0))
            .into_value();
        let inner = StructureValue::new(in_entry("Inner"))
            .with_field(t(), Value::Undef)
            .into_value();
        let unit = member_unit(&definitions, "A", "i");
        let opened = Answered::Value(inner, Some(Class::Partial));
        match opened_with(unit, &plate, &opened).0 {
            Next::Finished(end) if end.value == Value::Undef => {
                assert_eq!(end.undefined, Some(Undefined::argument(Class::Partial)));
            }
            other => panic!("the unit finishes undefined, not {other:?}"),
        }
    }

    #[test]
    fn only_the_last_rounds_diagnostics_are_kept() {
        let definitions = compiled(
            "structure def A { param x = 1.0  let pair = [dir(0, 0, 0), dir(x, 0, 0)] }\n",
        );
        let (end, needs) = driven(member_unit(&definitions, "A", "pair"), |_| {
            Answered::Value(Value::Real(1.0), None)
        });
        assert_eq!(needs, [vec![own(&["x"])]]);
        let Next::Finished(result) = end else {
            panic!("the pair finishes, not {end:?}");
        };
        assert_eq!(
            result.diagnostics.len(),
            1,
            "the zero direction's diagnostic, once: {:?}",
            result.diagnostics
        );
    }

    /// Steps `unit`, the constructor `auto`s it writes named at the member
    /// `member`, to its end, answering each read 2 mm and each make a
    /// plate, and gives the end, every read and the chain of every make.
    fn with_autos_of(unit: &Unit, member: &str) -> (Next, Vec<Ref>, Vec<CallChain>) {
        let name = PathName::new(member).expect("an identifier");
        let mut rounds = Rounds::new(unit, Some(&AutosAt::of_member(&name)));
        let plate = StructureValue::new(in_entry("Plate")).into_value();
        let (mut reads, mut makes) = (Vec::new(), Vec::new());
        for _ in 0..10 {
            match rounds.next() {
                Next::Need(need) => {
                    let answers = need
                        .reads
                        .iter()
                        .map(|_| Answered::Value(length(2.0), None))
                        .collect();
                    let made = need
                        .makes
                        .iter()
                        .map(|_| Answered::Value(plate.clone(), None))
                        .collect();
                    reads.extend(need.reads);
                    makes.extend(need.makes.into_iter().map(|make| make.chain));
                    rounds.answer(answers, made, Vec::new());
                }
                end => return (end, reads, makes),
            }
        }
        panic!("the rounds end")
    }

    /// The core ref of the unknown of the `auto` written as the argument
    /// `argument` of the call at `chain` in the member `member`.
    fn constructor_auto(member: &str, numbers: &[u64], argument: &str) -> Ref {
        let site = AutoSite::new(
            AutoAnchor::Member {
                name: PathName::new(member).expect("an identifier"),
                key: None,
            },
            vec![
                AutoSiteSegment::Chain(chain(numbers)),
                AutoSiteSegment::Argument(PathName::new(argument).expect("an identifier")),
            ],
        )
        .expect("a chain then an argument is a whole site");
        Ref::binding(INSTANCE).step(step_map::auto(&site))
    }

    /// An `auto` written as a constructor call's argument that rule F
    /// anchors reads its unknown's cell, below the instance the unit's
    /// names are read through, and the call is made at the chain its site
    /// names. A call around it, its argument holding that call and so
    /// having read that `auto` alone, is made too, before it in pre-order.
    #[test]
    fn a_constructor_auto_reads_its_unknown_and_a_call_around_its_call_is_made() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def Widget { param p : Plate }\n\
             structure def A { let d = Widget(p: Plate(t: auto)) }\n",
        );
        let (end, reads, makes) = with_autos_of(member_unit(&definitions, "A", "d"), "d");
        assert!(matches!(end, Next::Finished(_)), "{end:?}");
        assert_eq!(reads, [constructor_auto("d", &[1], "t")]);
        assert_eq!(makes, [chain(&[1]), chain(&[0])]);
    }

    /// `unit` with the two elements of the list its tree is swapped: the
    /// walk then numbers the two calls the other way round from the static
    /// chains the unit holds.
    fn swapped(unit: &Unit) -> Unit {
        let mut swapped = unit.clone();
        let CompiledExprKind::ListLiteral(elements) = &mut swapped.tree.kind else {
            panic!("the unit's tree is a list, not {:?}", swapped.tree.kind);
        };
        elements.swap(0, 1);
        swapped
    }

    /// A static chain drifted from the walk's, so the call made at the chain
    /// an `auto`'s site names is not the one given it, panics at the make
    /// rather than read another call's unknown.
    #[test]
    #[should_panic(expected = "made at the chain its site names")]
    fn a_call_made_at_an_autos_site_but_not_given_it_panics() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def A { let d = [Plate(t: 1mm), Plate(t: auto)] }\n",
        );
        with_autos_of(&swapped(member_unit(&definitions, "A", "d")), "d");
    }

    /// A static chain drifted from the walk's, so the call given an `auto`
    /// is made after the chain its site names in pre-order, where no call
    /// around it can be, panics at the make.
    #[test]
    #[should_panic(expected = "made at the chain its site names")]
    fn a_call_given_an_auto_after_its_site_panics() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             fn f(x : Length) -> Length { x }\n\
             structure def A { let d = [Plate(t: auto), f(1mm)] }\n",
        );
        with_autos_of(&swapped(member_unit(&definitions, "A", "d")), "d");
    }
}
