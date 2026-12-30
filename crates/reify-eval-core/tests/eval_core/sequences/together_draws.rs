//! The generator's together feature (leaf τ): at times a drawn Evaluate
//! becomes a Together, its request opened beside another before the core
//! takes a turn, so that two live requests want work at the same time
//! (contract 2.5, 7.6, 10). The other is on the Evaluate's snapshot, or
//! first and on the snapshot that one was edited from, so that the
//! Evaluate's request is opened over a source nothing has answered yet. It
//! demands the first path the Evaluate does, and up to two more the design
//! declares, at times within a paths budget; and each path either demands
//! is given a priority.
//!
//! The draws come from a stream of their own and turn on nothing another
//! feature draws, so turning the feature on leaves every other feature's
//! draws as they were, and turning another off leaves these: a path's
//! priority follows from the path, and not from its place in a demand
//! other features add to. A path a feature demands of every request, such
//! as a warm node, is added after, at the lowest priority
//! (`warm_draws::demanding_also`).

use super::case::{HostEvent, Opening};
use super::design::ModelPath;
use super::rng::XorShift64Star;

/// What the together stream's seed is the case seed mixed with.
const TOGETHER_STREAM: u64 = 0x2BE5_5EED_2BE5_5EED;

/// How many priorities a path is given one of.
const PRIORITIES: u32 = 3;

/// The draws of the together feature for one case.
pub struct TogetherDraws {
    rng: XorShift64Star,
    /// Whether a request may be given a budget.
    budgets: bool,
}

impl TogetherDraws {
    /// The together feature's draws for the case `seed` gives, a request
    /// at times given a paths budget where `budgets` is on.
    pub fn new(seed: u64, budgets: bool) -> Self {
        Self {
            rng: XorShift64Star::new(seed ^ TOGETHER_STREAM),
            budgets,
        }
    }

    /// `event`, where it is an Evaluate, at times made one of two requests
    /// opened together. `earlier` are the events before it, and `declared`
    /// the paths the design declares.
    pub fn paired(
        &mut self,
        event: HostEvent,
        earlier: &[HostEvent],
        declared: &[ModelPath],
    ) -> HostEvent {
        let HostEvent::Evaluate {
            on,
            paths,
            budget,
            then,
        } = &event
        else {
            return event;
        };
        if !self.rng.chance(1, 3) {
            return event;
        }
        let edited_from = source(earlier, *on);
        let from = edited_from.filter(|_| self.rng.chance(1, 2));
        let mut beside = vec![paths[0].clone()];
        for _ in 0..self.rng.below(3) {
            beside.push(self.rng.choose(declared).clone());
        }
        let bounded = self.budgets && self.rng.chance(1, 2);
        let beside_budget = bounded.then(|| self.rng.below(8) as u64);
        let mut ranked = |on, paths: &[ModelPath], budget| {
            let shift = self.rng.below(PRIORITIES as usize) as u32;
            let ranked = paths
                .iter()
                .map(|path| (path.clone(), priority(path, shift)));
            Opening {
                on,
                paths: ranked.collect(),
                budget,
            }
        };
        let own = ranked(*on, paths, *budget);
        let other = ranked(from.unwrap_or(*on), &beside, beside_budget);
        let (first, second) = match from {
            Some(_) => (other, own),
            None => (own, other),
        };
        HostEvent::Together {
            first,
            second,
            then: *then,
        }
    }
}

/// The snapshot `on` was edited from by one of `events`, if one made it.
fn source(events: &[HostEvent], on: usize) -> Option<usize> {
    let mut sources = events.iter().filter_map(|event| match event {
        HostEvent::Edit { from, .. } => Some(*from),
        _ => None,
    });
    sources.nth(on.checked_sub(1)?)
}

/// The priority of `path` in a demand drawn `shift`: from the path's own
/// name, moved on by `shift`.
fn priority(path: &ModelPath, shift: u32) -> u32 {
    let name = format!("{path:?}");
    let sum: u32 = name.bytes().map(u32::from).sum();
    (sum + shift) % PRIORITIES
}

#[cfg(test)]
mod tests {
    use super::super::case::{Case, HostEvent};
    use super::super::generator::{Features, GATE_EVENTS, GATE_SEEDS, generate};

    /// `case` with each Together the Evaluate it was drawn as: the request
    /// on the later snapshot, or the first where both are on one.
    fn without_together(mut case: Case) -> Case {
        for event in &mut case.events {
            if let HostEvent::Together {
                first,
                second,
                then,
            } = event
            {
                let own = if second.on == first.on { first } else { second };
                *event = HostEvent::Evaluate {
                    on: own.on,
                    paths: own.demanded(),
                    budget: own.budget,
                    then: *then,
                };
            }
        }
        case
    }

    /// The feature draws from a stream of its own, so a case drawn with it
    /// on, its draws taken out, is the case drawn with it off: turning it
    /// on shifts no other feature's draws.
    #[test]
    fn with_together_on_the_other_features_draw_as_they_do_with_it_off() {
        let together_off = Features {
            together: false,
            ..Features::every()
        };
        for seed in GATE_SEEDS {
            let case = generate(seed, Features::every(), GATE_EVENTS);
            assert_eq!(
                without_together(case),
                generate(seed, together_off, GATE_EVENTS),
                "seed {seed}"
            );
        }
    }
}
