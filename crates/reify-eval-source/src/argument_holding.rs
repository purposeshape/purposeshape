//! Which of the arguments written for one target holds, a target being a
//! parameter written by name or by path. This is the one home of that rule
//! (docs/prds/solve-on-the-core.md D19 and section 5.3): "the outermost
//! line holds" (Leo, 2026-12-15), and of two unguarded arguments in one
//! braces body the first. The instance layer's cell reads by [`holding`],
//! and its listing of the unknowns arguments write lists only an `auto` that
//! holds ([`own_argument_holds`]); the affect pass lets an argument another
//! holds in place of feed nothing ([`decides_nothing`]). Each takes the
//! arguments a member table holds for one target from [`own_by_name`] and
//! [`own_by_path`], so all three agree on which arguments are for one
//! target.

use reify_core::PathName;

use crate::unit::{Argument, PathArgument};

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

/// The arguments for the parameter `parameter` among `arguments`, those one
/// braces body or call writes by name, in written order.
pub fn own_by_name<'a>(arguments: &'a [Argument], parameter: &PathName) -> Vec<&'a Argument> {
    arguments
        .iter()
        .filter(|argument| argument.parameter == *parameter)
        .collect()
}

/// The arguments for the parameter `parameter` below the subs `through`
/// among `paths`, those one braces body writes by path, in written order: a
/// path is for the target it names hop by hop.
pub fn own_by_path<'a>(
    paths: &'a [PathArgument],
    through: &[PathName],
    parameter: &PathName,
) -> Vec<&'a Argument> {
    paths
        .iter()
        .filter(|path| path.through == through && path.argument.parameter == *parameter)
        .map(|path| &path.argument)
        .collect()
}

/// Whether `argument`, one of `own`, the arguments a declarer wrote for
/// one target in one braces body or call in written order
/// ([`own_by_name`], [`own_by_path`]), holds for that target ([`holding`]),
/// `outer` saying for each writer of it from further out, outermost first,
/// whether it is guarded: only where none is, it is the first of `own`, and
/// that holds.
pub fn own_argument_holds(outer: &[bool], own: &[&Argument], argument: &Argument) -> bool {
    outer.is_empty()
        && own
            .first()
            .is_some_and(|first| std::ptr::eq(*first, argument))
        && held_first(outer, own)
}

/// Whether another argument holds in place of `argument`, one of `own`, so
/// that what `argument` reads decides nothing ("what it replaces decides
/// nothing there"); `outer` and `own` as [`own_argument_holds`] takes them.
/// Where a writer is guarded and there are several, none holds, so none is
/// replaced.
pub(crate) fn decides_nothing(outer: &[bool], own: &[&Argument], argument: &Argument) -> bool {
    held_first(outer, own) && !own_argument_holds(outer, own, argument)
}

/// Whether the first of the writers of one target, `outer`'s then `own`,
/// holds.
fn held_first(outer: &[bool], own: &[&Argument]) -> bool {
    let guarded: Vec<bool> = outer
        .iter()
        .copied()
        .chain(own.iter().map(|written| written.guard.is_some()))
        .collect();
    holding(&guarded) == Some(Holding::First)
}

#[cfg(test)]
mod tests {
    use super::decides_nothing;
    use crate::affects_test_support::{accepted, name, table};
    use crate::unit::Argument;

    /// The arguments `Top`'s sub `sub` writes for `t` in its braces.
    fn arguments_of(sub: &str) -> Vec<Argument> {
        let output = accepted(
            "structure def Leaf { param on : Bool = true  param t : Length = 1mm }\n\
             structure def Top { sub one : Leaf { t = 2mm }  sub two : Leaf { t = 2mm  t = 3mm } \
             sub guarded : Leaf { t = 2mm where on }  sub mixed : Leaf { t = 2mm  t = 3mm where \
             on } }\n",
        );
        table(&output, "Top")
            .iter()
            .find(|member| member.name.as_ref() == Some(&name(sub)))
            .expect("`Top` declares the sub")
            .arguments
            .clone()
    }

    /// Of the arguments of `sub`, with writers from further out guarded as
    /// `outer` says, whether each decides nothing.
    fn replaced(outer: &[bool], sub: &str) -> Vec<bool> {
        let arguments = arguments_of(sub);
        let own: Vec<&Argument> = arguments.iter().collect();
        own.iter()
            .map(|argument| decides_nothing(outer, &own, argument))
            .collect()
    }

    #[test]
    fn an_unguarded_writer_further_out_replaces_every_argument() {
        assert_eq!(replaced(&[false], "one"), [true]);
        assert_eq!(replaced(&[false, false], "two"), [true, true]);
    }

    #[test]
    fn the_second_of_two_unguarded_arguments_is_replaced_by_the_first() {
        assert_eq!(replaced(&[], "two"), [false, true]);
    }

    #[test]
    fn the_only_writer_holds() {
        assert_eq!(replaced(&[], "one"), [false]);
        assert_eq!(replaced(&[], "guarded"), [false]);
    }

    /// None of several arguments holds where any is guarded, so none is
    /// replaced.
    #[test]
    fn no_argument_is_replaced_where_a_writer_is_guarded() {
        assert_eq!(replaced(&[true], "one"), [false]);
        assert_eq!(replaced(&[false], "guarded"), [false]);
        assert_eq!(replaced(&[], "mixed"), [false, false]);
        assert_eq!(replaced(&[false, true], "two"), [false, false]);
    }
}
