//! Check 1 for warm results (PRD 5.5 check 1, leaf π): a warm node's
//! result is not deterministic once its run was given last time's answer
//! (contract 5.7), so the reference cannot work it out alone. The session
//! hands each snapshot's reference the warm answers the core told there,
//! each once, before it compares any answer of the same batch of events;
//! the reference takes one only within the node's tolerance of its cold
//! value. An answer whose reads reach a warm node with nothing handed in
//! its snapshot (its request ended or left unfinished before the core told
//! the node) is not compared; checks 2 and 3 still apply to it.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Answer, Erased, Outcome};

use super::design::{ModelPath, ToyKind};
use super::expected::{Expect, Out};
use super::inherited_shapes::places_reached;
use super::reach::{Reach, Shape};
use super::reference::Reference;
use super::seen::Seen;

/// The warm answers handed so far, and what each path was told last.
#[derive(Default)]
pub struct WarmTold {
    /// Each snapshot and warm path whose told answer was handed.
    handed: BTreeSet<(usize, ModelPath)>,
    /// The cold value and the answer last handed at each warm path, in the
    /// order told.
    last: BTreeMap<ModelPath, (Expect, Expect)>,
}

/// A told warm answer outside its node's tolerance of the cold value.
pub struct OutsideTolerance {
    pub cold: Box<Seen>,
    pub told: Box<Seen>,
}

/// Which handed and unhanded warm nodes an answer's reads reach.
pub struct WarmReads {
    /// A warm node worked out with nothing handed: the answer is not
    /// compared.
    pub unhanded: bool,
    /// A warm node handed what the core told.
    pub handed: bool,
}

impl WarmTold {
    /// Hands `reference`, snapshot `snapshot`'s, `answer`, which the core
    /// told at `path`, where a warm node is declared there, the answer is
    /// final and of the node's type, and nothing was handed there yet;
    /// counts in `reach` a told value that is not the cold one, and one
    /// that is the last told at the path though the cold value moved. An
    /// invalid path or an answer of another type is left to check 1.
    pub fn hand(
        &mut self,
        reference: &mut Reference,
        snapshot: usize,
        path: &ModelPath,
        answer: &Answer<Erased>,
        reach: &mut Reach,
    ) -> Result<(), OutsideTolerance> {
        if self.handed.contains(&(snapshot, path.clone())) {
            return Ok(());
        }
        let is_warm = reference
            .declaration_at(path)
            .is_ok_and(|decl| decl.is_some_and(|decl| decl.kind == ToyKind::Warm));
        let Some(told) = is_warm.then(|| told_int(answer)).flatten() else {
            return Ok(());
        };
        let Ok(handing) = reference.hand(path, told.clone()) else {
            return Ok(());
        };
        let cold = handing.cold;
        if !handing.within {
            return Err(OutsideTolerance {
                cold: Box::new(Seen::of_expected(&cold)),
                told: Box::new(Seen::of_expected(&told)),
            });
        }
        self.handed.insert((snapshot, path.clone()));
        if told != cold {
            reach.reached(Shape::WarmVaried);
        }
        if let Some((last_cold, last_told)) = self.last.get(path)
            && *last_cold != cold
            && *last_told == told
        {
            reach.reached(Shape::WarmReturnedAgain);
        }
        self.last.insert(path.clone(), (cold, told));
        Ok(())
    }
}

/// Which warm nodes other than `path` itself the answer at `path` reaches
/// in `reference`, directly or through what it reads.
pub fn warm_reads(reference: &mut Reference, path: &ModelPath) -> WarmReads {
    let _judged_by_check_1 = reference.answer(path);
    if !reference.any_warm() {
        return WarmReads {
            unhanded: false,
            handed: false,
        };
    }
    let reached = places_reached(reference, std::slice::from_ref(path));
    let others = reached.iter().filter(|place| *place != path);
    let (mut unhanded, mut handed) = (false, false);
    for place in others {
        unhanded |= reference.is_unhanded_warm(place);
        handed |= reference.is_handed(place);
    }
    WarmReads { unhanded, handed }
}

/// `answer` as the reference's outcome of a warm node: none where it is
/// pending or a value of another type than i64.
fn told_int(answer: &Answer<Erased>) -> Option<Expect> {
    match answer {
        Answer::Pending(_) => None,
        Answer::Final(Outcome::Absent) => Some(Expect::Absent),
        Answer::Final(Outcome::Failure(failure)) => Some(Expect::Failure(failure.clone())),
        Answer::Final(Outcome::Value(value)) => {
            let any: &dyn Any = &**value;
            any.downcast_ref::<i64>()
                .map(|value| Expect::Value(Out::Int(*value)))
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::{Answer, Erased, Failure, Outcome, Ref};

    use super::super::design::{
        Inputs, ModelPath, ToyKind, cell, constant, decl, declaration, declarer, divided, input,
        inputs, int, members, named, path, root, scope, step, warm,
    };
    use super::super::expected::{Expect, Out};
    use super::super::reach::{Reach, Shape};
    use super::super::reference::{Handing, Reference};
    use super::super::warm_draws::warm_step;
    use super::{WarmTold, warm_reads};
    use crate::warm as toy_warm;

    /// Root scope `r` holding a warm node of tolerance 2 at the warm step
    /// "node", whose target is the input "x" set to `x`, and a cell
    /// "reader" reading it.
    fn warm_r(x: i64) -> Inputs {
        let node = warm_step("node");
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (node.clone(), warm(input("x"), 2)),
                    (step("reader"), cell([declarer([node])])),
                ]),
            ),
            (named("x"), int(x)),
        ])
    }

    fn node() -> ModelPath {
        path("r", [warm_step("node")])
    }

    fn reader() -> ModelPath {
        path("r", [step("reader")])
    }

    fn outcome(reference: &mut Reference, at: &ModelPath) -> Expect {
        reference.answer(at).expect("the design is valid").outcome
    }

    fn told(value: i64) -> Answer<Erased> {
        Answer::Final(Outcome::of(value).erase())
    }

    #[test]
    fn a_warm_node_answers_its_target_until_handed_and_then_what_was_told() {
        let mut reference = Reference::new(warm_r(5));
        assert_eq!(outcome(&mut reference, &node()), Expect::Value(Out::Int(5)));
        assert_eq!(
            outcome(&mut reference, &reader()),
            Expect::Value(Out::Int(5))
        );
        let handing = reference.hand(&node(), Expect::Value(Out::Int(7)));
        let cold = Expect::Value(Out::Int(5));
        assert_eq!(handing, Ok(Handing { cold, within: true }));
        assert_eq!(outcome(&mut reference, &node()), Expect::Value(Out::Int(7)));
        assert_eq!(
            outcome(&mut reference, &reader()),
            Expect::Value(Out::Int(7))
        );
    }

    #[test]
    fn a_warm_node_takes_no_told_answer_outside_its_tolerance_or_of_another_class() {
        for outside in [Expect::Value(Out::Int(8)), Expect::Absent] {
            let mut reference = Reference::new(warm_r(5));
            let handing = reference.hand(&node(), outside);
            assert!(handing.is_ok_and(|handing| !handing.within));
            assert_eq!(outcome(&mut reference, &node()), Expect::Value(Out::Int(5)));
        }
    }

    #[test]
    fn a_warm_node_passes_absent_and_is_blocked_by_a_failed_target() {
        let mut absent = warm_r(5);
        absent.remove(&named("x"));
        assert_eq!(
            outcome(&mut Reference::new(absent), &node()),
            Expect::Absent
        );
        let mut failed = warm_r(5);
        let failing = divided(cell([]), constant(int(0)));
        let target = members([
            (warm_step("node"), warm(declarer([step("zero")]), 2)),
            (step("zero"), failing),
        ]);
        failed.insert(named("r.m"), target);
        let blocked = Expect::Failure(Failure::BlockedBy {
            at: Ref::binding("target"),
        });
        assert_eq!(outcome(&mut Reference::new(failed), &node()), blocked);
        let mut negative = warm_r(5);
        let below_zero = decl(
            ToyKind::Warm,
            [("target", input("x")), ("tolerance", constant(int(-1)))],
        );
        negative.insert(named("r.m"), members([(warm_step("node"), below_zero)]));
        let own = Expect::Failure(toy_warm::negative_tolerance());
        assert_eq!(outcome(&mut Reference::new(negative), &node()), own);
    }

    #[test]
    fn an_answer_reading_a_warm_node_with_nothing_handed_is_not_compared() {
        let mut reference = Reference::new(warm_r(5));
        let before = warm_reads(&mut reference, &reader());
        assert!(before.unhanded && !before.handed);
        let mut warm_told = WarmTold::default();
        let mut reach = Reach::default();
        let handed = warm_told.hand(&mut reference, 0, &node(), &told(5), &mut reach);
        assert!(handed.is_ok());
        let after = warm_reads(&mut reference, &reader());
        assert!(!after.unhanded && after.handed);
        let own = warm_reads(&mut reference, &node());
        assert!(!own.unhanded && !own.handed);
    }

    #[test]
    fn a_told_value_off_its_cold_one_and_one_returned_again_are_counted() {
        let mut warm_told = WarmTold::default();
        let mut reach = Reach::default();
        let mut first = Reference::new(warm_r(5));
        let hand = warm_told.hand(&mut first, 0, &node(), &told(6), &mut reach);
        assert!(hand.is_ok());
        assert_eq!(reach.count(Shape::WarmVaried), 1);
        let mut moved = Reference::new(warm_r(7));
        let again = warm_told.hand(&mut moved, 1, &node(), &told(6), &mut reach);
        assert!(again.is_ok());
        assert_eq!(reach.count(Shape::WarmReturnedAgain), 1);
        let mut far = Reference::new(warm_r(20));
        let outside = warm_told.hand(&mut far, 2, &node(), &told(6), &mut reach);
        assert!(outside.is_err());
    }
}
