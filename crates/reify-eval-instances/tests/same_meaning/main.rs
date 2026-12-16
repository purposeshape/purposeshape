//! What is the same by content answers the same, wherever and however it is
//! written: statement T7 of the model-checking catalogue, checked on the real
//! crates. Each law of `laws` writes one small design in two ways the
//! rulings call equivalent; both are compiled by the second output,
//! evaluated on fresh hosts, and must answer alike at every path the law
//! pairs. `places` puts one definition at several places of one program:
//! each place must answer as the first does, at no body run.
//!
//! The laws of catalogue entries I12 to I16 check that one thing does not
//! change another: something outside an instance, an added purpose, a
//! member under a false guard, a member nobody reads, and a constraint
//! that does not bear. Their right program adds or replaces one thing, and
//! every other answer must stay as it was.
//!
//! `.claude/skills/instances-same-meaning/SKILL.md` says what a pass covers,
//! which broken variants of the crates each law was shown to catch, and how
//! to read a failure.

mod asked;
mod bench;
mod expr;
mod gate;
mod judge;
mod laws;
mod pair;
mod places;
mod program;
mod reached;
mod said;
mod walk;
