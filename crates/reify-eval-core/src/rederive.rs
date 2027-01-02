//! The debug mode's check (contract 4.4, PRD 5.5 check 3): a final answer
//! told is re-derived from its snapshot's index. Its own declaration is
//! worked out again, as the path is resolved; one that is not a node's is
//! the answer. Otherwise the store is followed from the node's recipe,
//! each stored request served against the index, where every item must
//! already be answered, to the result filed at the chain's end. A section
//! step stored on the chain is followed with the outside engine this
//! core's resource of that type states (contract 5.1), as a lookup follows
//! it; where this core states none for it, the chain reaches no result.
//! Where the result a chain ends at is claimed deterministic, each child
//! the chain declared must be declared so in the snapshot too, since what
//! the chain read of it is the snapshot's answer there (contract 7.1).
//! Facts about paths that are never stored, and answers a view-opener's
//! records give, get no verdict.

use std::sync::Arc;

use crate::content::Content;
use crate::declaration::Declaration;
use crate::declared_children::{ChildDeclarations, DeclaredChildren};
use crate::engine::Engines;
use crate::entry::Entry;
use crate::event::Rederived;
use crate::failure::Failure;
use crate::index::{Index, NodeKey};
use crate::key::{Key, Next};
use crate::kinds::Kinds;
use crate::limit_check;
use crate::outcome::{Erased, Outcome};
use crate::path_table::{PathId, PathTable};
use crate::produced::Claim;
use crate::resolve::{DeclaredBelow, declared_below, root_declaration};
use crate::serve;
use crate::step::Step;
use crate::store::{Store, Stored};

/// What re-deriving an answer found.
pub(crate) enum Verdict {
    Agrees,
    Disagrees(Rederived),
    /// The answer is not one re-derivation can check: a fact about paths,
    /// never stored (a ring's "cycle", a failure of the depth setting), or
    /// an answer a view-opener's run or records give.
    Unchecked,
}

/// Re-derives `entry`, the final answer told at `key`, from `index`, its
/// state's, following `store` without counting a lookup, each section
/// step with the engine `engines` gives for its resource.
pub(crate) fn rederive(
    key: NodeKey,
    entry: &Entry,
    kinds: &Kinds,
    store: &Store,
    engines: &Engines,
    index: &Index,
    paths: &mut PathTable,
) -> Verdict {
    let too_deep = matches!(entry.outcome, Outcome::Failure(Failure::TooDeep { .. }));
    if entry.reads.is_empty() || entry.opened_view() || too_deep {
        return Verdict::Unchecked;
    }
    let Some(declared) = declared(key, kinds, index, paths) else {
        return Verdict::Unchecked;
    };
    let declaration = match declared {
        Outcome::Value(declaration) => declaration,
        Outcome::Failure(failure) => {
            let content = Content::of_failure(&failure);
            return compare(entry, Outcome::Failure(failure), content);
        }
        Outcome::Absent => return compare(entry, Outcome::Absent, Content::absent()),
    };
    if limit_check::depth(paths.depth(key.path), index.limits()).is_some() {
        return Verdict::Unchecked;
    }
    let through = Through { store, engines };
    follow(key, entry, declaration, kinds, through, index, paths)
}

/// What a chain is followed through: the store, which gives each step,
/// and the engine each resource of this core states, which answers a
/// section step.
struct Through<'a> {
    store: &'a Store,
    engines: &'a Engines,
}

/// What the node at `key` is declared as: a root by its snapshot input,
/// any other path as `declared_below` gives it. None where that gives
/// none.
fn declared(
    key: NodeKey,
    kinds: &Kinds,
    index: &Index,
    paths: &PathTable,
) -> Option<Outcome<Declaration>> {
    let Some((parent, step)) = paths.parent(key.path) else {
        let root = paths
            .as_root(key.path)
            .expect("a path with no parent is a root");
        return Some(root_declaration(root, index));
    };
    let declaration = match declared_below(key.path, parent, step, index, kinds)? {
        DeclaredBelow::ByRun(declared) => Outcome::Value(declared.declaration),
        DeclaredBelow::ByParent(declared) => declared.declaration,
    };
    Some(declaration)
}

/// Follows the store `through` gives from the recipe of the node at
/// `key`, declared `declaration`, to the result filed at the chain's end,
/// and compares it, after the children setting, with `entry`; and, where
/// it is claimed deterministic, compares each child the chain declared with
/// what `index` has it declared as. A section step moves on with the engine
/// `through` gives for its resource; with none, the chain reaches no
/// result.
fn follow(
    key: NodeKey,
    entry: &Entry,
    declaration: Arc<Declaration>,
    kinds: &Kinds,
    through: Through<'_>,
    index: &Index,
    paths: &mut PathTable,
) -> Verdict {
    let Some(kind) = kinds.get(declaration.kind()) else {
        return Verdict::Unchecked;
    };
    let mut at = Key::of_recipe(kind.recipe());
    let mut children = DeclaredChildren::default();
    loop {
        let wanted = match through.store.probe(at) {
            None => return Verdict::Disagrees(Rederived::NothingFiled),
            Some(Stored::RestedOn(_)) => return Verdict::Unchecked,
            Some(Stored::Result(result)) => {
                let children = children.into_record();
                if result.claim == Claim::Deterministic
                    && let Some(step) = declared_otherwise(key.path, &children, index, paths)
                {
                    return Verdict::Disagrees(Rederived::ChildDeclaredOtherwise { step });
                }
                let found = Entry {
                    declaration: Some(declaration),
                    children_declared: children,
                    claim: Some(result.claim),
                    asked_last_time: result.asked_last_time,
                    ..Entry::settled(result.outcome.clone(), result.content, entry.dependence)
                };
                let found = limit_check::children(found, index.limits(), kinds);
                return compare(entry, found.outcome, found.content);
            }
            Some(Stored::Next(Next::Read(wanted))) => Arc::clone(wanted),
            Some(Stored::Next(Next::Section(resource))) => match through.engines.get(*resource) {
                Some(engine) => {
                    at = at.after_section(engine);
                    continue;
                }
                None => return Verdict::Disagrees(Rederived::NothingFiled),
            },
        };
        let served = serve::read::serve(
            key.path,
            key.state,
            &declaration,
            wanted,
            &children,
            paths,
            index,
        );
        let reading = match served {
            Ok(reading) => reading,
            Err(conflict) => {
                let step = conflict.step;
                return Verdict::Disagrees(Rederived::ChildConflict { step });
            }
        };
        if let Some(node) = reading.awaited().first() {
            return Verdict::Disagrees(Rederived::Unanswered(paths.path(*node)));
        }
        let mut answers = reading.reply(index);
        answers.record_children(&mut children);
        at = at.then(answers.wanted(), answers.contents());
    }
}

/// The first step at which the run or lookup that first declared a child of
/// the node at `path` in `index` declared it otherwise than `children` has
/// it. A child no run has declared there is passed by.
fn declared_otherwise(
    path: PathId,
    children: &ChildDeclarations,
    index: &Index,
    paths: &mut PathTable,
) -> Option<Step> {
    let mut declared = children.iter();
    let otherwise = declared.find(|(step, declaration)| {
        let first = index.declared_by_run(paths.child(path, step));
        first.is_some_and(|first| *first.declaration != **declaration)
    });
    otherwise.map(|(step, _)| step.clone())
}

/// Whether `entry` agrees with the answer re-derived, `outcome` of
/// `content`.
fn compare(entry: &Entry, outcome: Outcome<Erased>, content: Content) -> Verdict {
    if content == entry.content {
        Verdict::Agrees
    } else {
        Verdict::Disagrees(Rederived::Outcome(outcome))
    }
}
