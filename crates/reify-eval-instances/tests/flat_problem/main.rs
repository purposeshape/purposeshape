//! The flat problem of a part (docs/prds/solve-on-the-core.md 5.6, leaf
//! κ₁ #11846) checked against the engine on the real crates: the gate of
//! section 11.1, introduced by #12000. For every small part in the
//! families and every point of a small grid of values for its unknowns:
//!
//! 1. The same measure. Each constraint the flat problem holds, evaluated
//!    at the point by the solver's own arithmetic, gives the measure the
//!    engine gives for that constraint under a trial of that point.
//! 2. Nothing is lost, and nothing is taken wrongly. Each constraint that
//!    counts for the part is in the flat problem or is marked not plain;
//!    one that reaches an unknown through an inner solve, a count, a made
//!    instance or a member that is not an expression is marked not plain.
//! 3. A bound cuts off no candidate that fits. Every grid point that a
//!    trial shows to fit lies inside the range the flat problem's bounds
//!    give each unknown; and where those bounds say that no value fits, no
//!    grid point fits.
//!
//! The harm when it breaks: a design is told "no value fits" when a value
//! fits, or a search never tries the value that fits, and nothing reports
//! it. Clause 3 is checked against grid points: it can refute a bound, it
//! cannot prove one for every real number.
//!
//! A point fits where each constraint the flat problem holds is satisfied
//! there, or is one the trial leaves out as the solve's acceptance does
//! (undetermined, or of undetermined presence, where the part can affect
//! no place its gap starts at: `fitting.rs`); the bounds held are the
//! derived sides, integer ranges and contracted box, and the composed
//! ranges a search is handed, for a point inside the base box
//! (`composed.rs`). Clause 2 counts as varying a constraint whose state or
//! measure moves with an unknown, and every verdict the trial's walk reads.
//!
//! The flat side is a probe at every instance's `solves` (`probe.rs`). The
//! judge never reads a flat problem: the source with a literal in each
//! slot on a fresh host (`literal_form.rs`), and a trial the probe opens at
//! each point of the grid as the reference opens one (`trial_side.rs`); a
//! difference between the two judges is reported under its own heading.
//! The probe stands at every instance's `solves`, so on its host no
//! unknown below the owner is decided, and a place the part cannot affect
//! whose value an inner solve decides reads undefined there; no design
//! relies on reading such a place plainly.
//!
//! `.claude/skills/flat-problem-against-trials/SKILL.md` says what a pass
//! covers, which broken variants of the product each claim was shown to
//! catch, what the walk found on main, and how to read a failure.

#[allow(dead_code)]
#[path = "../counts_pass/design.rs"]
mod design;
#[allow(dead_code)]
#[path = "../counts_pass/program.rs"]
mod program;
#[allow(dead_code)]
#[path = "../counts_pass/trials.rs"]
mod trials;

mod accounted;
mod bounds_hold;
mod case;
mod composed;
mod families;
mod fitting;
mod gate;
mod grid;
mod literal_form;
mod part;
mod probe;
mod reach;
mod same_measure;
mod solver;
mod trial_side;
mod walk;
mod wider;
