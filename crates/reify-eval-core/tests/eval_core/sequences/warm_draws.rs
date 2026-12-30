//! The generator's warm feature (leaf π): at times a scope's members hold
//! a warm node, which starts from what was there last time (contract 5.7),
//! and a cell reading it, so that answers downstream of a warm result
//! exist. Both sit at steps of a space of their own, apart from the
//! ordinals of the level's other members, so no other member names them and
//! the level's other draws stay as they were. A warm node's target is an
//! int input or, at times, one of the level's sibling cells, and its
//! tolerance is 0, 1 or 2. Every draw comes from a stream of its own, so
//! turning the feature on leaves every other feature's draws as they were.
//!
//! Every evaluation, Drive and Replace demands every warm node and reader
//! drawn before it, so that the core tells each warm answer the session
//! hands the reference (PRD 5.5 check 1). Warm nodes stay out of every
//! solve's problem, unknowns and constraints and out of what a probe reads
//! through its view: those read only nodes of their own groups and roots.
//! A run under a view is handed nothing from last time (contract 5.7,
//! ruled by Leo on 2026-12-13, esc-10572-4), but a trial can still find in
//! the store a warm result a run outside the view filed at the same key,
//! which the reference's cold trial would not match.

use reify_eval_core::{Space, Step, StepKey};

use super::case::HostEvent;
use super::design::{Decl, ModelPath, cell, declarer, input, warm};
use super::rng::XorShift64Star;

/// What the warm stream's seed is the case seed mixed with.
const WARM_STREAM: u64 = 0x3A2E_5EED_3A2E_5EED;

/// The space of the steps a warm node and its reader are at.
const WARM_SPACE: Space = Space::Named("toy.warm");

/// The step of a level's warm node, and of the cell reading it.
const NODE: &str = "node";
const READER: &str = "reader";

/// Whether `at` is the step of a warm node or of its reader.
pub fn is_warm_step(at: &Step) -> bool {
    at.space() == WARM_SPACE
}

/// The warm step named `name`.
pub fn warm_step(name: &str) -> Step {
    Step::new(WARM_SPACE, StepKey::Name(name.into()))
}

/// The draws of the warm feature for one case.
pub struct WarmDraws {
    rng: XorShift64Star,
    /// The paths of every warm node and reader drawn, each once, in the
    /// order drawn.
    demand: Vec<ModelPath>,
}

impl WarmDraws {
    /// The warm feature's draws for the case `seed` gives.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: XorShift64Star::new(seed ^ WARM_STREAM),
            demand: Vec::new(),
        }
    }

    /// At times, a warm node and a cell reading it, as members of the scope
    /// at `at`: the node's target one of the int inputs `ints` or, at
    /// times, one of the sibling cells at `cells`; its tolerance 0, 1 or 2.
    pub fn pair(&mut self, at: &ModelPath, cells: &[Step], ints: &[String]) -> Vec<(Step, Decl)> {
        if !self.rng.chance(1, 2) {
            return Vec::new();
        }
        let target = match !cells.is_empty() && self.rng.chance(1, 3) {
            true => declarer([self.rng.choose(cells).clone()]),
            false => input(self.rng.choose(ints)),
        };
        let tolerance = self.rng.below(3) as i64;
        let (node, reader) = (warm_step(NODE), warm_step(READER));
        for step in [&node, &reader] {
            let path = at.child(step.clone());
            if !self.demand.contains(&path) {
                self.demand.push(path);
            }
        }
        let read = cell([declarer([node.clone()])]);
        vec![(node, warm(target, tolerance)), (reader, read)]
    }

    /// `event`, where it opens a request or is a Replace, demanding also
    /// each warm node and reader drawn so far that it does not already
    /// demand (`demanding_also`).
    pub fn demanding(&self, event: HostEvent) -> HostEvent {
        demanding_also(event, &self.demand)
    }
}

/// `event`, where it is an Evaluate, a Drive or a Replace, demanding also
/// each of `more` that it does not already demand, in order; where it is a
/// Together, so each of its two requests, at the lowest priority.
pub fn demanding_also(mut event: HostEvent, more: &[ModelPath]) -> HostEvent {
    let paths = match &mut event {
        HostEvent::Together { first, second, .. } => {
            for opening in [first, second] {
                let demanded = opening.demanded();
                let more = more.iter().filter(|path| !demanded.contains(*path));
                opening.paths.extend(more.map(|path| (path.clone(), 0)));
            }
            return event;
        }
        HostEvent::Evaluate { paths, .. }
        | HostEvent::Drive { paths, .. }
        | HostEvent::Replace { paths, .. } => paths,
        HostEvent::Edit { .. } | HostEvent::Trim | HostEvent::Fault { .. } => return event,
    };
    for path in more {
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    event
}

#[cfg(test)]
mod tests {
    use super::super::case::{Case, HostEvent};
    use super::super::design::{ModelPath, Val};
    use super::super::generator::{Features, GATE_EVENTS, GATE_SEEDS, generate};
    use super::is_warm_step;

    /// `value` without a warm pair among its members, if it holds members.
    fn without_pairs(value: Val) -> Val {
        match value {
            Val::Members(mut members) => {
                members.retain(|at, _| !is_warm_step(at));
                Val::Members(members)
            }
            other => other,
        }
    }

    /// Whether `path` is that of a warm node or a reader, or below one.
    fn is_warm_path(path: &ModelPath) -> bool {
        path.steps.iter().any(is_warm_step)
    }

    /// `paths` without the paths of warm nodes and readers.
    fn without_warm_paths(mut paths: Vec<ModelPath>) -> Vec<ModelPath> {
        paths.retain(|path| !is_warm_path(path));
        paths
    }

    /// `case` with what the feature drew taken out: every warm pair among
    /// the members its inputs and edits hold, and every warm path demanded.
    fn without_warm(case: &Case) -> Case {
        let inputs = case.inputs.clone().into_iter();
        let events = case.events.iter().map(|event| match event.clone() {
            HostEvent::Edit { from, changes } => HostEvent::Edit {
                from,
                changes: changes
                    .into_iter()
                    .map(|(key, value)| (key, value.map(without_pairs)))
                    .collect(),
            },
            HostEvent::Evaluate {
                on,
                paths,
                budget,
                then,
            } => HostEvent::Evaluate {
                on,
                paths: without_warm_paths(paths),
                budget,
                then,
            },
            HostEvent::Together {
                first,
                second,
                then,
            } => HostEvent::Together {
                first: first.keeping(|path| !is_warm_path(path)),
                second: second.keeping(|path| !is_warm_path(path)),
                then,
            },
            HostEvent::Drive {
                on,
                paths,
                turns,
                then,
            } => HostEvent::Drive {
                on,
                paths: without_warm_paths(paths),
                turns,
                then,
            },
            HostEvent::Replace { of, paths } => HostEvent::Replace {
                of,
                paths: without_warm_paths(paths),
            },
            HostEvent::Trim => HostEvent::Trim,
            HostEvent::Fault { runs } => HostEvent::Fault { runs },
        });
        Case {
            inputs: inputs
                .map(|(key, value)| (key, without_pairs(value)))
                .collect(),
            events: events.collect(),
        }
    }

    /// The feature draws from a stream of its own at steps apart from the
    /// ordinals, so a case drawn with it on, its draws taken out, is the
    /// case drawn with it off: turning it on shifts no other feature's
    /// draws.
    #[test]
    fn with_warm_on_the_other_features_draw_as_they_do_with_it_off() {
        let warm_off = Features {
            warm: false,
            ..Features::every()
        };
        for seed in GATE_SEEDS {
            let case = generate(seed, Features::every(), GATE_EVENTS);
            assert_eq!(
                without_warm(&case),
                generate(seed, warm_off, GATE_EVENTS),
                "seed {seed}"
            );
        }
    }
}
