//! The generator's slow feature (leaf σ): at times a scope's members hold
//! a slow node, which reports progress, publishes its estimate as a
//! partial result and does its last step in a section on the toy kernel,
//! with a cell reading it and, at times, a second slow node reading it.
//! They sit at steps of a space of their own, apart from the ordinals of
//! the level's other members, so no other member names them and the
//! level's other draws stay as they were. A slow node's n is an int input
//! or, at times, one of the level's sibling cells. Every draw comes from a
//! stream of its own, so turning the feature on leaves every other
//! feature's draws as they were.
//!
//! Every evaluation, Drive and Replace demands every reader drawn before
//! it, and the slow nodes of about half the draws: a request demanding a
//! reader alone is told the progress of a node it did not demand. Slow
//! nodes stay out of every solve and probe, which read only nodes of their
//! own groups and roots. The kernel's switch of transient faults is armed
//! not here but by the faults feature's Fault events (`generator`), at
//! which slow runs fail outside the inputs.

use reify_eval_core::{Space, Step, StepKey};

use super::case::HostEvent;
use super::design::{Decl, ModelPath, cell, declarer, input, slow};
use super::rng::XorShift64Star;
use super::warm_draws::demanding_also;

/// What the slow stream's seed is the case seed mixed with.
const SLOW_STREAM: u64 = 0x5E0E_5EED_5E0E_5EED;

/// The space of the steps a slow node and its readers are at.
const SLOW_SPACE: Space = Space::Named("toy.slow");

/// The steps of a level's slow node, the cell reading it, and the second
/// slow node reading it.
const NODE: &str = "node";
const READER: &str = "reader";
const SECOND: &str = "second";

/// Whether `at` is the step of a slow node or of its reader.
pub fn is_slow_step(at: &Step) -> bool {
    at.space() == SLOW_SPACE
}

/// The slow step named `name`.
fn slow_step(name: &str) -> Step {
    Step::new(SLOW_SPACE, StepKey::Name(name.into()))
}

/// The draws of the slow feature for one case.
pub struct SlowDraws {
    rng: XorShift64Star,
    /// The paths every evaluation demands, each once, in the order drawn.
    demand: Vec<ModelPath>,
}

impl SlowDraws {
    /// The slow feature's draws for the case `seed` gives.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: XorShift64Star::new(seed ^ SLOW_STREAM),
            demand: Vec::new(),
        }
    }

    /// At times, a slow node and a cell reading it, and at times a second
    /// slow node reading it, as members of the scope at `at`: the node's n
    /// one of the int inputs `ints` or, at times, one of the sibling cells
    /// at `cells`.
    pub fn draw(&mut self, at: &ModelPath, cells: &[Step], ints: &[String]) -> Vec<(Step, Decl)> {
        if !self.rng.chance(1, 2) {
            return Vec::new();
        }
        let n = match !cells.is_empty() && self.rng.chance(1, 3) {
            true => declarer([self.rng.choose(cells).clone()]),
            false => input(self.rng.choose(ints)),
        };
        let (node, reader) = (slow_step(NODE), slow_step(READER));
        let read = || declarer([node.clone()]);
        let mut drawn = vec![(node.clone(), slow(n)), (reader.clone(), cell([read()]))];
        let mut demanded = vec![reader];
        if self.rng.chance(1, 3) {
            let second = slow_step(SECOND);
            drawn.push((second.clone(), slow(read())));
            demanded.push(second);
        }
        if self.rng.chance(1, 2) {
            demanded.push(node);
        }
        for step in demanded {
            let path = at.child(step);
            if !self.demand.contains(&path) {
                self.demand.push(path);
            }
        }
        drawn
    }

    /// `event`, where it opens a request or is a Replace, demanding also
    /// each path of the slow draws so far that it does not already demand
    /// (`demanding_also`).
    pub fn demanding(&self, event: HostEvent) -> HostEvent {
        demanding_also(event, &self.demand)
    }
}
