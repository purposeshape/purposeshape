//! The toy kinds that start from what was there last time (contract 5.7):
//! `Warm`, which iterates from the state it kept, and `WarmSolve`, the toy
//! solve that tries last time's solution first. Each returns a result that
//! is not deterministic once `previous` gave it something, and each states
//! its tolerance: what any of its results may be, given what it read.
//! Beside them, the host-side helpers the tests of what was there last
//! time share: `told`, the answers to a request, and `not_deterministic`,
//! how many results of a kind are not claimed deterministic.

use std::sync::Arc;

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Failure, Hash128, Kind, KindId, Outcome, Path,
    Previous, Produced, Ref, Snapshot,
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
