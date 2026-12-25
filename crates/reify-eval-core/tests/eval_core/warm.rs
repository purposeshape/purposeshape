//! The toy kinds that start from what was there last time (contract 5.7):
//! `Warm`, which iterates from the state it kept, and `WarmSolve`, the toy
//! solve that tries last time's solution first. Each returns a result that
//! is not deterministic once `previous` gave it something, and each states
//! its tolerance: what any of its results may be, given what it read. Each
//! states it to the debug mode's check as well (`Kind::within_tolerance`),
//! as far as two results and what its run read can show it.
//! Beside them, the drifting kinds of Q-C12 (`Drift`), which return a
//! result again within a tolerance of the target kept beside it, the one
//! keeping its duty under contract 5.6 and the other breaking it; the
//! tests of that ruling and of the debug mode's tolerance check share them.
//! And the host-side helpers the tests of what was there last time share:
//! `told`, the answers to a request, and `not_deterministic`, how many
//! results of a kind are not claimed deterministic.

use std::sync::Arc;

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Failure, Hash128, Kind, KindId, Outcome, Path,
    Previous, Produced, ReadAnswers, Ref, Snapshot, Wanted,
};

use crate::toy::{self, Contented, Got, Problem, Solution};

/// The code of the warm kind's failure when its tolerance is negative.
pub const NEGATIVE_TOLERANCE: &str = "negative tolerance";

/// The bytes a toy kind that keeps an i64 beside its result states that
/// state costs the store (`Cx::keep`): the warm kind's, and those of the
/// tests of what was there last time.
pub const KEPT_I64_BYTES: u64 = 8;

/// Reads the i64 at "target", x: absent is its answer, and a failure makes
/// it blocked by the ref. Then the i64 at "tolerance", t: absent counts 0,
/// and a negative t is its own failure `NEGATIVE_TOLERANCE`. Its tolerance:
/// any y with |y - x| <= t; its cold value is x. Given no last value at its
/// path it answers x, claimed deterministic. Given a last value within t of
/// x, it returns that result again. Otherwise it starts from the state it
/// kept, or else from the last value, s, and answers the one point of s's
/// class modulo 2t + 1 within [x - t, x + t]. It keeps its answer each
/// time. What it reads never depends on what it was given.
pub struct Warm;

impl Kind for Warm {
    type Out = i64;
    const ID: KindId = KindId("toy.warm");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let tolerance = match toy::read_int(cx, "tolerance").await {
            Ok(Some(tolerance)) if tolerance >= 0 => tolerance,
            Ok(Some(_)) => return Produced::Deterministic(Outcome::Failure(negative_tolerance())),
            Ok(None) => 0,
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        warmed(cx, target, tolerance)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    /// A value returned again within t of the cold value, x, where t is
    /// what its run read at "tolerance", absent counting 0 as its body
    /// counts it. It returns again only a value, so a cold failure or
    /// absent is beyond it. It cannot say where that read failed, or was
    /// not made.
    fn within_tolerance(again: &i64, cold: &Outcome<i64>, read: &ReadAnswers<'_>) -> Option<bool> {
        let Outcome::Value(cold) = cold else {
            return Some(false);
        };
        let tolerance = match read.outcome::<i64>(&Wanted::from(Ref::binding("tolerance")))? {
            Outcome::Value(tolerance) => *tolerance,
            Outcome::Absent => 0,
            Outcome::Failure(_) => return None,
        };
        Some(within(*again, **cold, tolerance))
    }
}

/// The warm kind's own failure when its tolerance is negative.
pub fn negative_tolerance() -> Failure {
    Failure::OfKind {
        kind: Warm::ID,
        code: NEGATIVE_TOLERANCE,
    }
}

/// The warm kind's answer for target `x` and tolerance `t`, from what
/// `previous` gives it.
fn warmed(cx: &Cx, x: i64, t: i64) -> Produced<i64> {
    let Some(Previous {
        outcome: Outcome::Value(last),
        state,
    }) = cx.previous::<i64, i64>()
    else {
        cx.keep(x, KEPT_I64_BYTES);
        return Produced::Deterministic(Outcome::of(x));
    };
    if within(*last, x, t) {
        cx.keep(*last, KEPT_I64_BYTES);
        return Produced::NotDeterministic(Outcome::Value(last));
    }
    let start = state.map_or(*last, |kept| *kept);
    let y = nearest_of_class(start, x, t);
    cx.keep(y, KEPT_I64_BYTES);
    Produced::NotDeterministic(Outcome::of(y))
}

/// Whether `y` is within the warm kind's tolerance `t` of target `x`.
pub fn within(y: i64, x: i64, t: i64) -> bool {
    y.abs_diff(x) <= t.unsigned_abs()
}

/// The one point of `start`'s class modulo 2t + 1 within [x - t, x + t].
fn nearest_of_class(start: i64, x: i64, t: i64) -> i64 {
    let low = x - t;
    low + (start - low).rem_euclid(2 * t + 1)
}

/// A warm node whose target is what `target` names, with the constant
/// tolerance `tolerance`.
pub fn warm(target: Binding, tolerance: i64) -> Declaration {
    Declaration::new(Warm::ID)
        .bind("target", target)
        .bind("tolerance", toy::constant(tolerance))
}

/// The toy solve, started from last time's solution: reads the problem at
/// "problem" as the toy solve does. Where `previous` gives a solution that
/// is one of the problem's candidates, it tries that candidate first, then
/// the rest in the problem's order; otherwise the problem's order. Each
/// trial is the toy solve's (`toy::holds`). It answers the first candidate
/// that holds, returning last time's result again where it is that one, or
/// else its own failure `NO_CANDIDATE_HOLDS`. Whether it succeeds
/// never depends on where it starts: every candidate that holds is found.
/// Its tolerance: any candidate whose constraints all hold. Its result is
/// claimed deterministic only where `previous` gave nothing.
pub struct WarmSolve;

impl Kind for WarmSolve {
    type Out = Solution;
    const ID: KindId = KindId("toy.solve.warm");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let Some(previous) = cx.previous::<Solution, ()>() else {
            return Produced::Deterministic(solved(cx, &problem, None).await);
        };
        let last = match previous.outcome {
            Outcome::Value(last) => Some(last),
            Outcome::Failure(_) | Outcome::Absent => None,
        };
        Produced::NotDeterministic(solved(cx, &problem, last).await)
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    /// A solution returned again equal to the cold one is within its
    /// tolerance. A cold run tries every candidate, so where a candidate
    /// returned again holds, a cold run finds one: a cold failure or absent
    /// is beyond it. Otherwise it cannot say: its tolerance, any candidate
    /// whose constraints all hold, is not decided by two solutions and the
    /// plain reads.
    fn within_tolerance(
        again: &Solution,
        cold: &Outcome<Solution>,
        _read: &ReadAnswers<'_>,
    ) -> Option<bool> {
        match cold {
            Outcome::Value(cold) => (**cold == *again).then_some(true),
            Outcome::Failure(_) | Outcome::Absent => Some(false),
        }
    }
}

/// The first candidate of `problem` that holds, `last` tried first where it
/// is one of them, and returned itself where it holds.
async fn solved(cx: &Cx, problem: &Problem, last: Option<Arc<Solution>>) -> Outcome<Solution> {
    let last = last.filter(|last| problem.candidates.contains(&last.0));
    if let Some(last) = &last
        && toy::holds(cx, &last.0, problem.constraints).await
    {
        return Outcome::Value(Arc::clone(last));
    }
    let tried = last.as_ref().map(|last| &last.0);
    for candidate in &problem.candidates {
        if Some(candidate) != tried && toy::holds(cx, candidate, problem.constraints).await {
            return Outcome::of(Solution(candidate.clone()));
        }
    }
    Outcome::Failure(Failure::OfKind {
        kind: WarmSolve::ID,
        code: toy::NO_CANDIDATE_HOLDS,
    })
}

/// A warm-started toy solve of the problem `problem` names, bound as the
/// toy solve is.
pub fn warm_solve(
    problem: Binding,
    unknowns: impl IntoIterator<Item = Binding>,
    constraints: impl IntoIterator<Item = Binding>,
) -> Declaration {
    toy::solve_shaped(WarmSolve::ID, problem, unknowns, constraints)
}

/// How far the target of a `Drift` may move from the target kept beside
/// last time's result before it answers anew.
pub const DRIFT_TOLERANCE: u64 = 15;

/// Reads the i64 at "target", x, below 1000, and the flag at "report"
/// (absent reads false); asks `previous` and whether its read of "target"
/// changed. Not reporting, and given last time's value with a kept target
/// within `DRIFT_TOLERANCE` of x, it returns that result again (contract
/// 5.6), keeping x where `REKEEPS` is false (contract 5.7 as written: the
/// state kept beside a result returned again is the returning run's) and
/// the state it was given where it is true (so it compares with the target
/// the result was first computed for). Otherwise, not reporting, it
/// answers x and keeps x; reporting, it answers what it was given
/// (`Report`). Its result is hashed by value, and claimed deterministic
/// only where `previous` gave nothing. It states its tolerance to the
/// debug mode's check (`Kind::within_tolerance`): a value returned again
/// within `DRIFT_TOLERANCE` of the cold value, which `Drift<false>` breaks
/// once a chain of small edits carries it further (Q-C12).
pub struct Drift<const REKEEPS: bool>;

impl<const REKEEPS: bool> Kind for Drift<REKEEPS> {
    type Out = i64;
    const ID: KindId = match REKEEPS {
        false => KindId("test.question.drift"),
        true => KindId("test.question.drift.rekeeps"),
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let reporting = match cx.read::<bool>(&Ref::binding("report")).await {
            Outcome::Value(reporting) => *reporting,
            Outcome::Absent | Outcome::Failure(_) => false,
        };
        let given = cx.previous::<i64, i64>();
        let changed = cx.changed(&Wanted::from(Ref::binding("target")));
        let Some(Previous { outcome, state }) = given else {
            cx.keep(target, KEPT_I64_BYTES);
            return Produced::Deterministic(Outcome::of(target));
        };
        if reporting {
            let report = Report::of_given(&outcome, state.as_deref(), changed);
            return Produced::NotDeterministic(Outcome::of(report.packed()));
        }
        match (outcome, state) {
            (Outcome::Value(last), Some(kept)) if target.abs_diff(*kept) <= DRIFT_TOLERANCE => {
                cx.keep(if REKEEPS { *kept } else { target }, KEPT_I64_BYTES);
                Produced::NotDeterministic(Outcome::Value(last))
            }
            _ => {
                cx.keep(target, KEPT_I64_BYTES);
                Produced::NotDeterministic(Outcome::of(target))
            }
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    fn within_tolerance(again: &i64, cold: &Outcome<i64>, _read: &ReadAnswers<'_>) -> Option<bool> {
        Some(match cold {
            Outcome::Value(cold) => again.abs_diff(**cold) <= DRIFT_TOLERANCE,
            Outcome::Failure(_) | Outcome::Absent => false,
        })
    }
}

/// What a reporting `Drift` run was given: last time's value (0 for none),
/// the state kept beside it (0 for none) and what `changed` reported of its
/// read of "target", packed into one i64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub last: i64,
    pub kept: i64,
    pub changed: Option<bool>,
}

impl Report {
    fn of_given(outcome: &Outcome<i64>, kept: Option<&i64>, changed: Option<bool>) -> Self {
        let last = match outcome {
            Outcome::Value(last) => **last,
            Outcome::Absent | Outcome::Failure(_) => 0,
        };
        Report {
            last,
            kept: kept.copied().unwrap_or(0),
            changed,
        }
    }

    pub fn packed(self) -> i64 {
        let changed = match self.changed {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        (self.last * 1000 + self.kept) * 10 + changed
    }
}

/// A drifting node whose target is the input "L" and whose flag is the
/// input "report".
pub fn drift<const REKEEPS: bool>() -> Declaration {
    Declaration::new(Drift::<REKEEPS>::ID)
        .bind("target", toy::input("L"))
        .bind("report", toy::input("report"))
}

/// A builder with every kind `toy::with_solve` has, the warm kind and the
/// warm-started solve.
pub fn with_warm() -> Builder {
    toy::with_solve()
        .kind::<Warm>()
        .and_then(|builder| builder.kind::<WarmSolve>())
        .expect("toy kind ids are distinct")
}

/// The answers at `paths` to a fresh request on `snapshot`, ended once at
/// rest.
pub fn told(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> Vec<Got> {
    let (request, events) = toy::evaluate_to_idle(core, snapshot, paths);
    let told = paths
        .iter()
        .map(|path| toy::got(toy::answer_at(&events, &request, path)))
        .collect();
    core.end(request);
    told
}

/// How many results of `kind` that are not claimed deterministic `core`'s
/// store holds.
pub fn not_deterministic(core: &Core, kind: KindId) -> usize {
    let mut count = 0;
    let _ = core.selected_store(|result| {
        count += usize::from(result.kind() == kind && !result.deterministic());
        false
    });
    count
}
