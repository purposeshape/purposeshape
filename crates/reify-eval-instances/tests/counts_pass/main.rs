//! The compiler pass that says which constraints an unknown can affect
//! (docs/prds/solve-on-the-core.md 5.3, leaves γ₁ #11836 and γ₂ #11837),
//! checked against trials on the real crates: part of statement T6 of the
//! model-checking catalogue.
//!
//! `.claude/skills/counts-pass-against-trials/SKILL.md` says what a pass
//! covers, which broken variants of the pass each family was shown to
//! catch, and how to read a failure.

mod design;
mod families;
mod gate;
mod judge;
mod program;
mod relation;
mod same;
mod trials;
mod wider;
