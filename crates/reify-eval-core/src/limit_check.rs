//! The limits a snapshot sets, applied to its paths (contract 7.6). A limit
//! is checked when a path is first answered in a snapshot, against that
//! snapshot's settings, whether or not a result is in the store: what it
//! finds is a fact about the path, so it is given in the snapshot's index
//! only and never filed in the store. When one of these settings changes,
//! the core treats as changed every path whose check now comes out
//! differently: a new snapshot whose settings differ from those of the
//! snapshot it was edited from inherits, and each inherited path whose
//! check may come out otherwise is answered afresh (`changed_by_settings`).
//! A count of a node's children that meets a panic in its kind's `steps`
//! gives a failure of the same sort: a fact about the path in that
//! snapshot, given in its index only (contract 9; Leo's ruling of
//! 2026-12-20, esc-12076-3).

use std::ops::ControlFlow;

use crate::content::Content;
use crate::entry::Entry;
use crate::failure::{BesideBody, Failure, Panicked};
use crate::index::Index;
use crate::kinds::Kinds;
use crate::limits::Limits;
use crate::outcome::Outcome;
use crate::path_table::{PathId, PathTable};

/// The failure of a node `depth` steps below its root, if that is deeper
/// than the depth setting allows. It is asked only of a path that resolves
/// to a declaration: one that resolves to absent, or to its parent's
/// failure, answers that whatever its depth (contract 4.3, 7.4).
pub(crate) fn depth(depth: usize, limits: &Limits) -> Option<Failure> {
    let limit = limits.depth()?;
    let depth = u64::try_from(depth).expect("a path's depth fits in a u64");
    (depth > limit).then_some(Failure::TooDeep { limit })
}

/// `entry`, a node's final answer in a snapshot, or, where it declares more
/// children than the children setting allows, that failure with the node's
/// declaration. Both sorts of child count (contract 7.6): the steps the run
/// that produced it declared, and the steps its value declares, a step
/// declared both ways once; they are counted only up to one past the
/// setting. A failure, an absent answer, or a value no body produced (by
/// its own run, or by the run a lookup found) comes back unchanged. The
/// failure answers with no stored result, so it was answered from no key
/// (`Entry::stored_at`). Where the kind's `steps` panics as they are
/// counted, the node is given the failure that names the panic
/// (`Failure::FunctionPanicked`) in the same way: a fact about the path in
/// that snapshot, given in its index only, as the limit failure is, while
/// the store keeps the value (contract 9; Leo's ruling of 2026-12-20,
/// esc-12076-3).
pub(crate) fn children(entry: Entry, limits: &Limits, kinds: &Kinds) -> Entry {
    let Some(limit) = limits.children_per_node() else {
        return entry;
    };
    let failure = match declares_more_than(&entry, limit, kinds, &mut 0) {
        Ok(false) => return entry,
        Ok(true) => Failure::TooManyChildren { limit },
        Err(panicked) => Failure::from(panicked),
    };
    Entry {
        content: Content::of_failure(&failure),
        outcome: Outcome::Failure(failure),
        stored_at: None,
        ..entry
    }
}

/// The entries `inherited`, a new snapshot's index, took over from the
/// snapshot it was edited from, whose settings were `from`, that may come
/// out otherwise under its own settings (`comes_out_otherwise`), by path;
/// how many entries it looked at; and how many steps of their values'
/// children it counted (`declares_more_than`). With equal settings it
/// looks at none: every check comes out as it did.
pub(crate) fn changed_by_settings(
    inherited: &Index,
    from: &Limits,
    paths: &PathTable,
    kinds: &Kinds,
) -> (Vec<PathId>, u64, u64) {
    let to = inherited.limits();
    if from == to {
        return (Vec::new(), 0, 0);
    }
    let mut looked = 0;
    let mut steps = 0;
    let mut changed = Vec::new();
    for (path, entry) in inherited.unconfirmed_entries() {
        looked += 1;
        if comes_out_otherwise(paths.depth(path), entry, from, to, kinds, &mut steps) {
            changed.push(path);
        }
    }
    (changed, looked, steps)
}

/// Whether `entry`, a node's answer `depth` steps below its root under the
/// settings `from`, may come out otherwise under the settings `to`. A
/// limit failure carries the limit it met, so under another setting the
/// check at its path comes out otherwise; one passed down from a parent is
/// counted too, and is only answered afresh. A declaration the new depth
/// setting makes too deep, and a value that declares more children than
/// the new children setting allows, now fail. A node that opened a view
/// is counted whenever a setting changes: the nodes answered in its views
/// were checked against the settings, which its views read as snapshot
/// inputs (contract 3.1, 4.4, 6). A count that met a panic in the kind's
/// `steps` gave a failure that is a fact about the path under the old
/// setting, as a limit failure is, so a node that answered it, or one
/// passed down from a parent, is answered afresh; a count that meets the
/// panic under the new setting may come out otherwise, and is answered
/// afresh too (contract 9). Each step of the value's children counted is
/// tallied in `steps`.
fn comes_out_otherwise(
    depth_of: usize,
    entry: &Entry,
    from: &Limits,
    to: &Limits,
    kinds: &Kinds,
    steps: &mut u64,
) -> bool {
    let depth_changed = from.depth() != to.depth();
    let children_changed = from.children_per_node() != to.children_per_node();
    let too_deep = || matches!(entry.outcome, Outcome::Failure(Failure::TooDeep { .. }));
    let deep_now = || entry.declaration.is_some() && depth(depth_of, to).is_some();
    let count_failed = || {
        matches!(
            entry.outcome,
            Outcome::Failure(
                Failure::TooManyChildren { .. }
                    | Failure::FunctionPanicked {
                        function: BesideBody::Steps,
                        ..
                    }
            )
        )
    };
    let mut many_now = || {
        to.children_per_node()
            .is_some_and(|limit| declares_more_than(entry, limit, kinds, steps).unwrap_or(true))
    };
    (depth_changed && (too_deep() || deep_now()))
        || (children_changed && (count_failed() || many_now()))
        || ((depth_changed || children_changed) && entry.opened_view())
}

/// Whether `entry`, whose value a body of the entry's kind produced,
/// declares more than `limit` distinct children, by its run or its value.
/// A kind's steps are distinct, so a step of the value's is counted unless
/// the run declared it too. A supposed value not of the kind's `Out`
/// declares none. The panic, where the kind's `steps`, the iterator it
/// gave, or that iterator's drop panicked, before the count was done or as
/// it stopped: it is never counted as a step. Each step the value gives
/// is tallied in `steps`, counted or not.
fn declares_more_than(
    entry: &Entry,
    limit: u64,
    kinds: &Kinds,
    steps: &mut u64,
) -> Result<bool, Panicked> {
    let (Outcome::Value(value), Some(declaration)) = (&entry.outcome, &entry.declaration) else {
        return Ok(false);
    };
    let Ok(first_past) = usize::try_from(limit) else {
        return Ok(false);
    };
    let kind = kinds
        .get(declaration.kind())
        .expect("a node with a declaration has a kind the core was built with");
    if !kind.is_out(&**value) {
        return Ok(false);
    }
    let by_run = &entry.children_declared;
    let Some(past_the_run) = first_past.checked_sub(by_run.len()) else {
        return Ok(true);
    };
    let mut counted = 0;
    let flow = kind.for_each_step(&**value, &mut |step| {
        *steps += 1;
        if by_run.contains(&step) {
            return ControlFlow::Continue(());
        }
        if counted == past_the_run {
            return ControlFlow::Break(());
        }
        counted += 1;
        ControlFlow::Continue(())
    })?;
    Ok(flow.is_break())
}
