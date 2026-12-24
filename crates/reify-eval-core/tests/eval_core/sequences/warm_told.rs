//! Check 1 for warm results (PRD 5.5 check 1, leaf π): the result of a
//! warm node or a warm-started solve is not deterministic once its run was
//! given last time's answer (contract 5.7), so the reference cannot work it
//! out alone. The session hands each snapshot's reference the warm answers
//! the core told there, each once, before it compares any answer of the
//! same batch of events; the reference takes one only within the node's
//! tolerance. An answer whose reads reach a warm node or a warm-started
//! solve with nothing handed in its snapshot (its request ended or left
//! unfinished before the core told the node) is not compared; check 3
//! still applies to it, and check 2 and the order check do unless it is
//! worked out from an answer no store can carry (`filed_nowhere`). The
//! session asks the core for each such solve a demanded path is worked out
//! from (`filed_nowhere::unstored_solves_worked_out_into`), so check 1
//! compares the answers worked out from it, and the gate holds
//! at zero the count of answers no check compares (Leo's ruling of
//! 2026-12-17 on esc-11997-3).

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Answer, Erased, Outcome};

use super::design::{ModelPath, Part, Start, ToyKind};
use super::expected::{Expect, Out};
use super::inherited_shapes::places_reached;
use super::reach::{Reach, Shape};
use super::reference::Reference;
use super::seen::Seen;
use crate::toy;

/// The warm answers handed so far, and what each path was told.
#[derive(Default)]
pub struct WarmTold {
    /// Each snapshot and warm path whose told answer was handed.
    handed: BTreeSet<(usize, ModelPath)>,
    /// The cold value and the answer last handed at each warm path, in the
    /// order told.
    last: BTreeMap<ModelPath, (Expect, Expect)>,
    /// The answer handed at each warm-started solve on each snapshot.
    solves: BTreeMap<(usize, ModelPath), Expect>,
}

/// Where a snapshot's edit moved back what the edit before it moved: the
/// snapshot that edit started from, and the one between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reverted {
    pub before: usize,
    pub between: usize,
}

/// A told warm answer outside its node's tolerance of the cold value.
pub struct OutsideTolerance {
    pub cold: Box<Seen>,
    pub told: Box<Seen>,
}

/// Which handed and unhanded warm nodes and warm-started solves an
/// answer's reads reach.
pub struct WarmReads {
    /// A warm node or a warm-started solve worked out with nothing handed:
    /// the answer is not compared.
    pub unhanded: bool,
    /// A warm node handed what the core told.
    pub handed: bool,
    /// A warm-started solve handed what the core told.
    pub handed_solve: bool,
}

impl WarmTold {
    /// Hands `reference`, snapshot `snapshot`'s, `answer`, which the core
    /// told at `path`, where a warm node or a warm-started solve is
    /// declared there, the answer is final and of the node's type, and
    /// nothing was handed there yet. Counts in `reach` a told value that is
    /// not the cold one; at a warm node, one that is the last told at the
    /// path though the cold value moved; at a warm-started solve on a
    /// snapshot `reverted` says moved back what the edit before moved, one
    /// equal to what the snapshot before both was told, where the one
    /// between was told too. An invalid path or an answer of another type
    /// is left to check 1.
    pub fn hand(
        &mut self,
        reference: &mut Reference,
        (snapshot, reverted): (usize, Option<Reverted>),
        path: &ModelPath,
        answer: &Answer<Erased>,
        reach: &mut Reach,
    ) -> Result<(), OutsideTolerance> {
        if self.handed.contains(&(snapshot, path.clone())) {
            return Ok(());
        }
        let kind = reference
            .declaration_at(path)
            .ok()
            .flatten()
            .map(|decl| decl.kind);
        let told = match kind {
            Some(ToyKind::Warm) => told_int(answer),
            Some(ToyKind::Solve(Start::Warm)) => told_solution(answer),
            _ => None,
        };
        let Some(told) = told else {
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
        match kind {
            Some(ToyKind::Warm) => self.warm_counted(path, cold, told, reach),
            _ => self.solve_counted((snapshot, reverted), path, cold, told, reach),
        }
        Ok(())
    }

    /// Counts the handed answer `told` at the warm node at `path`, whose
    /// cold value is `cold`.
    fn warm_counted(&mut self, path: &ModelPath, cold: Expect, told: Expect, reach: &mut Reach) {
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
    }

    /// Counts the handed answer `told` at the warm-started solve at `path`
    /// on `snapshot`, which `reverted` describes, whose cold answer is
    /// `cold`.
    fn solve_counted(
        &mut self,
        (snapshot, reverted): (usize, Option<Reverted>),
        path: &ModelPath,
        cold: Expect,
        told: Expect,
        reach: &mut Reach,
    ) {
        if told != cold {
            reach.reached(Shape::WarmSolveVaried);
        }
        if let Some(Reverted { before, between }) = reverted
            && self.solves.contains_key(&(between, path.clone()))
            && self.solves.get(&(before, path.clone())) == Some(&told)
        {
            reach.reached(Shape::WarmSolveFoundAgain);
        }
        self.solves.insert((snapshot, path.clone()), told);
    }
}

/// Which warm nodes and warm-started solves other than `path` itself the
/// answer at `path` reaches in `reference`, directly or through what it
/// reads.
pub fn warm_reads(reference: &mut Reference, path: &ModelPath) -> WarmReads {
    let _judged_by_check_1 = reference.answer(path);
    let mut reads = WarmReads {
        unhanded: false,
        handed: false,
        handed_solve: false,
    };
    if !reference.any_warm() {
        return reads;
    }
    let reached = places_reached(reference, std::slice::from_ref(path));
    let others = reached.iter().filter(|place| *place != path);
    for place in others {
        reads.unhanded |= reference.is_unhanded_warm(place);
        if reference.is_handed(place) {
            let kind = reference.declaration_at(place).ok().flatten();
            match kind.map(|decl| decl.kind) {
                Some(ToyKind::Warm) => reads.handed = true,
                _ => reads.handed_solve = true,
            }
        }
    }
    reads
}

/// `answer` as the reference's outcome of a warm node: none where it is
/// pending or a value of another type than i64.
fn told_int(answer: &Answer<Erased>) -> Option<Expect> {
    told(answer, |any| {
        any.downcast_ref::<i64>()
            .map(|value| Expect::Value(Out::Int(*value)))
    })
}

/// `answer` as the reference's outcome of a warm-started solve: none where
/// it is pending or a value of another type than a solution.
fn told_solution(answer: &Answer<Erased>) -> Option<Expect> {
    told(answer, |any| {
        let solution = any.downcast_ref::<toy::Solution>()?;
        let parts = solution.0.iter().map(|part| match part {
            toy::Part::Int(value) => Part::Int(*value),
            toy::Part::Flag(value) => Part::Flag(*value),
            toy::Part::Absent => Part::Absent,
            toy::Part::Unassigned => Part::Unassigned,
        });
        Some(Expect::Value(Out::Solution(parts.collect())))
    })
}

/// `answer` as the reference's outcome, its value as `value` reads it: none
/// where it is not final or `value` reads nothing.
fn told(answer: &Answer<Erased>, value: impl Fn(&dyn Any) -> Option<Expect>) -> Option<Expect> {
    match answer {
        Answer::Pending { .. } | Answer::Intermediate(_) => None,
        Answer::Final(Outcome::Absent) => Some(Expect::Absent),
        Answer::Final(Outcome::Failure(failure)) => Some(Expect::Failure(failure.clone())),
        Answer::Final(Outcome::Value(held)) => value(&**held),
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::{Answer, Erased, Failure, Kind, Outcome, Ref};

    use super::super::design::{
        Inputs, ModelPath, Part, ToyKind, cell, constant, decl, declaration, declarer, divided,
        input, inputs, int, members, named, path, problem, root, scope, solved_int, step, warm,
        warm_solve,
    };
    use super::super::expected::{Expect, Out};
    use super::super::reach::{Reach, Shape};
    use super::super::reference::{Handing, Reference};
    use super::super::warm_draws::warm_step;
    use super::{Reverted, WarmTold, warm_reads};
    use crate::toy;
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
        let handed = warm_told.hand(&mut reference, (0, None), &node(), &told(5), &mut reach);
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
        let hand = warm_told.hand(&mut first, (0, None), &node(), &told(6), &mut reach);
        assert!(hand.is_ok());
        assert_eq!(reach.count(Shape::WarmVaried), 1);
        let mut moved = Reference::new(warm_r(7));
        let again = warm_told.hand(&mut moved, (1, None), &node(), &told(6), &mut reach);
        assert!(again.is_ok());
        assert_eq!(reach.count(Shape::WarmReturnedAgain), 1);
        let mut far = Reference::new(warm_r(20));
        let outside = warm_told.hand(&mut far, (2, None), &node(), &told(6), &mut reach);
        assert!(outside.is_err());
    }

    /// Root scope `r` holding a warm-started solve of the int unknown n
    /// from the candidates 0, 1 and 2, the solved part n, and the one
    /// constraint k, n plus the input "off" set to `off`, which holds from
    /// n = -off on.
    fn warm_solve_r(off: i64) -> Inputs {
        let (solved, n, k) = (step("solve"), step("n"), step("k"));
        let read = |at: &reify_eval_core::Step| declarer([at.clone()]);
        let held = members([
            (
                solved.clone(),
                warm_solve(input("p"), [read(&n)], [read(&k)]),
            ),
            (n.clone(), solved_int(read(&solved), 0)),
            (k, cell([read(&n), input("off")])),
        ]);
        let candidates = (0..3).map(|value| vec![Part::Int(value)]);
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (named("r.m"), held),
            (named("p"), problem(candidates, 1)),
            (named("off"), int(off)),
        ])
    }

    fn solve_at() -> ModelPath {
        path("r", [step("solve")])
    }

    fn solution(value: i64) -> Expect {
        Expect::Value(Out::Solution(vec![Part::Int(value)]))
    }

    fn told_solution(value: i64) -> Answer<Erased> {
        let found = toy::Solution(vec![toy::Part::Int(value)]);
        Answer::Final(Outcome::of(found).erase())
    }

    fn no_candidate() -> Expect {
        Expect::Failure(Failure::OfKind {
            kind: toy_warm::WarmSolve::ID,
            code: toy::NO_CANDIDATE_HOLDS,
        })
    }

    #[test]
    fn a_warm_started_solve_takes_a_told_candidate_that_holds_and_its_part_reads_it() {
        let mut reference = Reference::new(warm_solve_r(-1));
        let n = path("r", [step("n")]);
        assert_eq!(outcome(&mut reference, &solve_at()), solution(1));
        let handing = reference.hand(&solve_at(), solution(2));
        let cold = solution(1);
        assert_eq!(handing, Ok(Handing { cold, within: true }));
        assert_eq!(outcome(&mut reference, &solve_at()), solution(2));
        assert_eq!(outcome(&mut reference, &n), Expect::Value(Out::Int(2)));
        let warm = warm_reads(&mut reference, &n);
        assert!(!warm.unhanded && !warm.handed && warm.handed_solve);
    }

    #[test]
    fn a_warm_started_solve_takes_no_told_candidate_that_fails_nor_another_class() {
        for outside in [solution(0), solution(7), no_candidate()] {
            let mut reference = Reference::new(warm_solve_r(-1));
            let handing = reference.hand(&solve_at(), outside);
            assert!(handing.is_ok_and(|handing| !handing.within));
            assert_eq!(outcome(&mut reference, &solve_at()), solution(1));
            let unhanded = warm_reads(&mut reference, &path("r", [step("n")]));
            assert!(unhanded.unhanded);
        }
        let mut none_holds = Reference::new(warm_solve_r(-5));
        assert_eq!(outcome(&mut none_holds, &solve_at()), no_candidate());
        let handing = none_holds.hand(&solve_at(), no_candidate());
        assert!(handing.is_ok_and(|handing| handing.within));
    }

    #[test]
    fn a_warm_solve_told_off_its_cold_answer_and_one_found_again_after_a_revert_are_counted() {
        let mut warm_told = WarmTold::default();
        let mut reach = Reach::default();
        let mut told_at = |snapshot, reverted, off, value| {
            let mut reference = Reference::new(warm_solve_r(off));
            let at = (snapshot, reverted);
            let hand = warm_told.hand(
                &mut reference,
                at,
                &solve_at(),
                &told_solution(value),
                &mut reach,
            );
            assert!(hand.is_ok());
        };
        told_at(0, None, -1, 1);
        told_at(1, None, 0, 1);
        let reverted = Reverted {
            before: 0,
            between: 1,
        };
        told_at(2, Some(reverted), -1, 1);
        told_at(3, None, -2, 2);
        assert_eq!(reach.count(Shape::WarmSolveVaried), 1);
        assert_eq!(reach.count(Shape::WarmSolveFoundAgain), 1);
    }
}
