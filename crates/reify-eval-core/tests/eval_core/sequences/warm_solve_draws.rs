//! The generator's warm-solve feature (leaf π; PRD 12.2, "`solve` gains a
//! start from `previous`"): each solve met inside no other solve's or
//! probe's trials, the solve group's, the sibling instances' and the
//! nested group's outer one, is drawn cold or warm-started
//! (`warm::WarmSolve`). A solve met inside a trial stays cold: a
//! warm-started result under a trial is one the host never sees (question
//! Q-C13 is open on `previous` under a view). Every draw comes from a
//! stream of its own, so turning the feature on leaves every other
//! feature's draws as they were.
//!
//! Every Evaluate demands every warm-started solve drawn before it, so that
//! the core tells each answer the session hands the reference (PRD 5.5
//! check 1); a Drive or a Replace demands none it did not draw, which keeps
//! the cases, and the shrinker's candidates of them, small. After every
//! other event, the revert
//! tail evaluates the latest snapshot, edits an input a warm-started
//! solve's trials read (or its problem) and evaluates again, then edits it
//! back, setting beside it an input nothing reads so that the snapshot is a
//! new one, which starts empty, and evaluates once more: the solve's stored
//! results there include one a warm run filed beside the earlier one, and
//! the earlier is found again (contract 6, 5.6; PRD 13.1 point 7).

use super::case::{Case, HostEvent, Then};
use super::design::{Inputs, ModelPath, Start, Val, int, named};
use super::rng::XorShift64Star;
use super::warm_draws::demanding_also;

/// What the warm-solve stream's seed is the case seed mixed with.
const WARM_SOLVE_STREAM: u64 = 0x5A2E_5017_E5EE_D5A2;

/// The input the revert tail sets beside the input it moves back, which
/// nothing reads.
pub const REVERT_MARK: &str = "warm_solve.revert";

/// How many host events the revert tail adds, where it adds any.
pub const REVERT_EVENTS: usize = 5;

/// `case` without its revert tail, if it holds one: the tail is its last
/// events, and only the tail's edits set `REVERT_MARK`.
pub fn without_revert_tail(mut case: Case) -> Case {
    let marks = |event: &HostEvent| match event {
        HostEvent::Edit { changes, .. } => {
            changes.iter().any(|(key, _)| *key == named(REVERT_MARK))
        }
        _ => false,
    };
    if case.events.iter().any(marks) {
        let kept = case.events.len() - REVERT_EVENTS;
        case.events.truncate(kept);
    }
    case
}

/// The draws of the warm-solve feature for one case.
pub struct Starts {
    /// The stream; none with the feature off, which draws every solve cold.
    rng: Option<XorShift64Star>,
    /// The path of every warm-started solve drawn, in the order drawn.
    warm: Vec<ModelPath>,
    /// The inputs a warm-started solve reads that the revert tail may move.
    revertible: Vec<String>,
}

impl Starts {
    /// The warm-solve feature's draws for the case `seed` gives, which draw
    /// only if `on`.
    pub fn new(seed: u64, on: bool) -> Self {
        Self {
            rng: on.then(|| XorShift64Star::new(seed ^ WARM_SOLVE_STREAM)),
            warm: Vec::new(),
            revertible: Vec::new(),
        }
    }

    /// The start of a solve met inside no trial whose declaration sits at
    /// `solves`: warm half the time with the feature on, its paths then
    /// demanded from here on and the inputs `revertible`, which it reads
    /// (an int, a flag or its problem), offered to the revert tail.
    pub fn draw(
        &mut self,
        solves: impl IntoIterator<Item = ModelPath>,
        revertible: impl IntoIterator<Item = String>,
    ) -> Start {
        let Some(rng) = self.rng.as_mut() else {
            return Start::Cold;
        };
        if !rng.chance(1, 2) {
            return Start::Cold;
        }
        self.warm.extend(solves);
        self.revertible.extend(revertible);
        Start::Warm
    }

    /// `event`, where it is an Evaluate or a Together, demanding also each
    /// warm-started solve drawn so far.
    pub fn demanding(&self, event: HostEvent) -> HostEvent {
        match event {
            HostEvent::Evaluate { .. } | HostEvent::Together { .. } => {
                demanding_also(event, &self.warm)
            }
            other => other,
        }
    }

    /// The revert tail on the latest snapshot `latest`, of `inputs`: where
    /// a revertible input is held there, an evaluation of `latest`, an edit
    /// moving one such input and an evaluation of the snapshot it makes,
    /// then an edit moving the input back and setting `REVERT_MARK`, and an
    /// evaluation of that. Each evaluation demands only what every one
    /// does and ends its request, so the last snapshot inherits nothing.
    /// None otherwise.
    pub fn revert_tail(&mut self, latest: usize, inputs: &Inputs) -> Vec<HostEvent> {
        let Some(rng) = self.rng.as_mut() else {
            return Vec::new();
        };
        let held: Vec<&String> = (self.revertible.iter())
            .filter(|name| inputs.contains_key(&named(name)))
            .collect();
        if held.is_empty() {
            return Vec::new();
        }
        let key = named(rng.choose(&held));
        let before = inputs[&key].clone();
        let Some(moved) = moved(&before, rng) else {
            return Vec::new();
        };
        let evaluate = |on| HostEvent::Evaluate {
            on,
            paths: Vec::new(),
            budget: None,
            then: Then::End,
        };
        let mark = i64::try_from(latest).expect("a snapshot index fits an i64");
        vec![
            evaluate(latest),
            HostEvent::Edit {
                from: latest,
                changes: vec![(key.clone(), Some(moved))],
            },
            evaluate(latest + 1),
            HostEvent::Edit {
                from: latest + 1,
                changes: vec![(key, Some(before)), (named(REVERT_MARK), Some(int(mark)))],
            },
            evaluate(latest + 2),
        ]
    }
}

/// `value` moved: an int one more or one less, a flag flipped, a problem's
/// candidates reversed; none for a value it cannot move.
fn moved(value: &Val, rng: &mut XorShift64Star) -> Option<Val> {
    match value {
        Val::Int(held) => Some(int(held + if rng.chance(1, 2) { 1 } else { -1 })),
        Val::Bool(held) => Some(Val::Bool(!held)),
        Val::Problem(problem) if problem.candidates.len() > 1 => {
            let mut reversed = problem.clone();
            reversed.candidates.reverse();
            (reversed != *problem).then_some(Val::Problem(reversed))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::case::{Case, HostEvent};
    use super::super::design::{Decl, ModelPath, Start, ToyKind, Val, step};
    use super::super::generator::{Features, GATE_EVENTS, GATE_SEEDS, generate};

    /// `value` with every warm-started solve among its members cold.
    fn cold(value: Val) -> Val {
        let cold_decl = |mut decl: Decl| {
            if decl.kind == ToyKind::Solve(Start::Warm) {
                decl.kind = ToyKind::Solve(Start::Cold);
            }
            decl
        };
        match value {
            Val::Members(members) => Val::Members(
                members
                    .into_iter()
                    .map(|(at, decl)| (at, cold_decl(decl)))
                    .collect(),
            ),
            other => other,
        }
    }

    /// `case`, its first `events` events, without a demanded path at the
    /// step "solve", where every solve that may be warm-started sits, and
    /// every warm-started solve cold.
    fn without_warm_solves(case: &Case, events: usize) -> Case {
        let kept = |path: &ModelPath| path.steps.last() != Some(&step("solve"));
        let unwarmed = |mut paths: Vec<ModelPath>| {
            paths.retain(kept);
            paths
        };
        let events = case.events[..events]
            .iter()
            .map(|event| match event.clone() {
                HostEvent::Edit { from, changes } => HostEvent::Edit {
                    from,
                    changes: (changes.into_iter())
                        .map(|(key, value)| (key, value.map(cold)))
                        .collect(),
                },
                HostEvent::Evaluate {
                    on,
                    paths,
                    budget,
                    then,
                } => HostEvent::Evaluate {
                    on,
                    paths: unwarmed(paths),
                    budget,
                    then,
                },
                HostEvent::Together {
                    first,
                    second,
                    then,
                } => HostEvent::Together {
                    first: first.keeping(kept),
                    second: second.keeping(kept),
                    then,
                },
                HostEvent::Drive {
                    on,
                    paths,
                    turns,
                    then,
                } => HostEvent::Drive {
                    on,
                    paths: unwarmed(paths),
                    turns,
                    then,
                },
                HostEvent::Replace { of, paths } => HostEvent::Replace {
                    of,
                    paths: unwarmed(paths),
                },
                HostEvent::Trim => HostEvent::Trim,
                HostEvent::Fault { runs } => HostEvent::Fault { runs },
            });
        Case {
            inputs: (case.inputs.clone().into_iter())
                .map(|(key, value)| (key, cold(value)))
                .collect(),
            events: events.collect(),
        }
    }

    /// How many warm-started solves the members of `case`'s snapshots
    /// declare, counted once per snapshot.
    fn warm_solves_declared(case: &Case) -> usize {
        let snapshots = case.snapshots();
        let declared = snapshots.iter().flat_map(|inputs| inputs.values());
        let members = declared.filter_map(|value| match value {
            Val::Members(members) => Some(members.values()),
            _ => None,
        });
        members
            .flatten()
            .filter(|decl| decl.kind == ToyKind::Solve(Start::Warm))
            .count()
    }

    /// The feature draws from a stream of its own and its tail follows
    /// every other event, so a case drawn with it on, its starts cold, its
    /// tail and its demands taken out, is the case drawn with it off, the
    /// paths those demands name taken out of it too: turning it on shifts
    /// no other feature's draws. The gate's cases draw some solves warm.
    #[test]
    fn with_warm_solve_on_the_other_features_draw_as_they_do_with_it_off() {
        let off = Features {
            warm_solve: false,
            ..Features::every()
        };
        let mut warm_drawn = 0;
        for seed in GATE_SEEDS {
            let with = generate(seed, Features::every(), GATE_EVENTS);
            let without = generate(seed, off, GATE_EVENTS);
            assert!(with.events.len() >= without.events.len(), "seed {seed}");
            let events = without.events.len();
            assert_eq!(
                without_warm_solves(&with, events),
                without_warm_solves(&without, events),
                "seed {seed}"
            );
            warm_drawn += warm_solves_declared(&with);
        }
        assert!(warm_drawn > 0, "no gate case draws a warm-started solve");
    }
}
