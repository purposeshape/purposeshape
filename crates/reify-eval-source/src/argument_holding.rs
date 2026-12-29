//! Which of the arguments written for one target holds, a target being a
//! parameter written by name or by path. This is the one home of that rule
//! (docs/prds/solve-on-the-core.md D19 and section 5.3): "the outermost
//! line holds" (Leo, 2026-12-15), and of two unguarded arguments in one
//! braces body the first. The instance layer's cell reads by [`holding`],
//! and its listing of the unknowns arguments write lists only an `auto` that
//! holds ([`own_argument_holds`]).

use crate::unit::Argument;

/// What holds among the writers of one target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    /// The first, outermost first, then in written order.
    First,
    /// None: there are several, and one or more is guarded, which no rule
    /// yet chooses among. The instance layer answers that the parameter is
    /// not built.
    SeveralGuarded,
}

/// What holds among the writers of one target, a parameter by name or by
/// path, `guarded` saying for each, outermost first and then in written
/// order, whether it is written under a braces guard: the first ("the
/// outermost line holds", ruled 2026-12-15; of two unguarded arguments in
/// one braces body the first, decision D19 of docs/prds/solve-on-the-core.md,
/// specification 4.9), unless there are several and any is guarded; none
/// where nothing is written.
pub fn holding(guarded: &[bool]) -> Option<Holding> {
    match guarded {
        [] => None,
        [_] => Some(Holding::First),
        several if several.iter().any(|guarded| *guarded) => Some(Holding::SeveralGuarded),
        _ => Some(Holding::First),
    }
}

/// Whether `argument`, one of `own`, the arguments a declarer wrote for
/// one target in one braces body or call in written order, holds for that
/// target ([`holding`]), `outer` saying for each writer of it from further
/// out, outermost first, whether it is guarded: only where none is, it is
/// the first of `own`, and that holds.
pub fn own_argument_holds(outer: &[bool], own: &[&Argument], argument: &Argument) -> bool {
    let guarded: Vec<bool> = outer
        .iter()
        .copied()
        .chain(own.iter().map(|written| written.guard.is_some()))
        .collect();
    outer.is_empty()
        && own
            .first()
            .is_some_and(|first| std::ptr::eq(*first, argument))
        && holding(&guarded) == Some(Holding::First)
}
