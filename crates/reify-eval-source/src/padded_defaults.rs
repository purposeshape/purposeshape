//! Which arguments of a call of a function written in source the caller
//! wrote, and which are the existing compile's copy of the callee's
//! parameter defaults. A call that omits trailing arguments is padded with a
//! clone of the callee's compiled defaults for them (reify-compiler
//! `try_default_padding`), and the call carries no mark of which they are; a
//! clone keeps its original's content hash, by which the rule finds it.
//!
//! The rule is not exact: it also takes a trailing argument the caller wrote
//! for a copy when it compiles to the same hash as the callee's default at
//! its position. A function call hashes only its name and arguments, so a
//! written `mk().area` matches a default `mk().area` even where `mk` binds to
//! another function in the caller's module. Such an argument is not walked as
//! the caller's text, so a read in it that is private only as the caller's
//! module binds it goes unreported.

use reify_ir::{CompiledExpr, CompiledFunction};

/// The arguments `args` of a call that the caller wrote: all of them but the
/// longest trailing run that is, by content hash, the compiled defaults of
/// one of `callees`, the functions the call can run, that takes as many
/// arguments.
pub(crate) fn written_arguments<'a, 'f>(
    args: &'a [CompiledExpr],
    callees: impl IntoIterator<Item = &'f CompiledFunction>,
) -> &'a [CompiledExpr] {
    let padded = callees
        .into_iter()
        .filter(|callee| callee.param_defaults.len() == args.len())
        .map(|callee| copied_defaults(args, &callee.param_defaults))
        .max()
        .unwrap_or(0);
    &args[..args.len() - padded]
}

/// How many of `args`' last arguments are copies of the `defaults` at their
/// positions.
fn copied_defaults(args: &[CompiledExpr], defaults: &[Option<CompiledExpr>]) -> usize {
    args.iter()
        .zip(defaults)
        .rev()
        .take_while(|(arg, default)| {
            default
                .as_ref()
                .is_some_and(|default| default.content_hash == arg.content_hash)
        })
        .count()
}
