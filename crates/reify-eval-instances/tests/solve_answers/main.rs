//! The reference solver checked against the specification written a
//! second time (`definition/`), on the real crates through their public
//! interface: part of statement T6 of the model-checking catalogue. For
//! every design of the walk's families, every order of candidates and
//! every order of requests, each answer the reference gives for an unknown
//! must be true of the listed problem, as Parts 1 and 2 of
//! `docs/solve-specification.md` define it.
//!
//! The judge never trusts the solver and is never handed its answer: each
//! verdict comes from a fresh host given the design with a literal for each
//! `auto` (`evidence`), and what is right from the definition. `solver`
//! is the one place that runs the solver under test.

mod case;
mod definition;
#[allow(dead_code)]
#[path = "../counts_pass/design.rs"]
mod design;
mod disputed;
mod duties;
mod evidence;
mod families;
mod gate;
mod orders;
#[allow(dead_code)]
#[path = "../counts_pass/program.rs"]
mod program;
mod reach;
#[allow(dead_code)]
#[path = "../counts_pass/relation.rs"]
mod relation;
mod solver;
mod tolerance;
#[allow(dead_code)]
#[path = "../counts_pass/trials.rs"]
mod trials;
mod walk;
mod wider;
mod words;
