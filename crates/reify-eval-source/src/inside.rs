//! What lies inside each instance one level below a definition's own table,
//! at any depth (docs/prds/solve-on-the-core.md 5.3, introduced by #13325):
//! whether it may hold a constraint, and which sources of the table an
//! objective inside reads directly (docs/solve-specification.md 1, "Reads
//! directly"). A solve asks it of an instance a trial could not enter,
//! because whether the instance is there is undetermined: a constraint that
//! may be inside turns the candidate down, and an objective inside is a term
//! of no value, whose direct reads are still reads of the part's unknowns.
//!
//! It is a fixpoint of its own over the forms of the definitions, settled
//! over the direct closures of [`crate::affect_closures`], so a recursive
//! definition ends. It takes every route into an instance below from
//! [`AffectClosures::below_instances`], and lists none of its own. It is not
//! read off the tie classes, which hold what reaches an objective through
//! another unknown's solve too.
//!
//! It errs to a constraint and to a read where the source cannot tell
//! ([`crate::below_contents`]): an instance made through what the pass does not
//! see into (a function value, a branch between instances) may hold both, and
//! everything that reaches it reads it. So may one in which another may be that
//! no list of the pass names: one that an argument makes, by name or by a path
//! from further out, or that a line of its braces does, or a line of its
//! definition otherwise than as a named member's value (a constraint alone, the
//! last). A list is taken by the definition of its elements.

use std::collections::HashMap;

use reify_core::PathStep;

use crate::affect_closures::{AffectClosures, BelowInstance};
use crate::affect_sources::Sources;
use crate::below_contents::{Contents, own_lines_make_unlisted};
use crate::definition_forms::{Form, FormKey};
use crate::member_table::{MemberTable, PortBody};
use crate::table_frame::Frame;
use crate::table_walk::{Absorb, Settling, settle, walk};

/// What lies inside an instance, its own lines included.
#[derive(Debug, Clone, Default)]
pub(crate) struct Held {
    /// Whether it may hold a constraint: a member that gives a verdict, or one
    /// of an instance no list of the pass names.
    pub(crate) constraint: bool,
    /// Whether it may hold an objective.
    objective: bool,
    /// The sources an objective inside reads directly: the instance's own,
    /// or, for an instance below a table, that table's. Complete only where
    /// there is no constraint: an instance a line of the definition makes
    /// unlisted sets that alone. Nothing asks for these where there is one,
    /// since a solve then turns the candidate down and takes no term of it.
    pub(crate) read: Sources,
}

impl Absorb for Held {
    fn absorb(&mut self, fresh: Self) -> bool {
        let extent = |held: &Self| (held.constraint, held.objective, held.read.len());
        let before = extent(self);
        self.constraint |= fresh.constraint;
        self.objective |= fresh.objective;
        self.read.extend(fresh.read);
        extent(self) != before
    }
}

/// What lies inside an instance of each form of each definition a program
/// reaches, settled.
pub(crate) struct Inside<'d> {
    /// Each form's own lines.
    own: HashMap<FormKey<'d>, Held>,
    /// The instances one level below each form, in table order.
    below: HashMap<FormKey<'d>, Vec<BelowInstance<'d>>>,
    held: HashMap<FormKey<'d>, Held>,
    /// What a form not yet visited holds.
    none: Held,
}

impl<'d> Inside<'d> {
    /// Settled over `direct`, which must be the closures that leave out the
    /// edges through a solve: the others say what a source reaches by any
    /// route.
    pub(crate) fn settled(direct: &AffectClosures<'_, 'd>) -> Self {
        assert!(
            !direct.follows_solves(),
            "what an objective reads directly is read over the direct closures"
        );
        let each = direct.forms().each();
        let mut inside = Inside {
            own: each
                .iter()
                .map(|&form| (form.key(), own_lines(direct, form)))
                .collect(),
            below: each
                .iter()
                .map(|&form| (form.key(), direct.below_instances(form)))
                .collect(),
            held: HashMap::new(),
            none: Held::default(),
        };
        settle(&mut inside, &each);
        inside
    }

    /// Each instance one level below `form`'s own table, in table order, with
    /// what lies inside it, read in the table's own sources. A sub declared
    /// twice is listed twice.
    pub(crate) fn below(&self, form: Form<'d>) -> impl Iterator<Item = (&[PathStep], Held)> {
        self.below[&form.key()]
            .iter()
            .map(|instance| (instance.steps.as_slice(), self.within(instance)))
    }

    /// What lies inside `instance`, in the terms of the table it is below:
    /// what its definition holds, each input of it read there taken to what
    /// is given for it, and the lines of its braces. Whether it is there is
    /// read by each objective inside, as a guard is by one it is over.
    fn within(&self, instance: &BelowInstance<'d>) -> Held {
        let form = match &instance.contents {
            Contents::Nothing => return Held::default(),
            Contents::Of(form) => form,
            Contents::Unseen => {
                let given = instance.inputs.iter().map(|(_, sources, _)| sources);
                let reads = [&instance.whole].into_iter().chain(given);
                return Held {
                    constraint: true,
                    objective: true,
                    read: reads
                        .chain(&instance.braces_objectives)
                        .flatten()
                        .cloned()
                        .collect(),
                };
            }
        };
        let inner = self.held.get(&form.key()).unwrap_or(&self.none);
        let mut held = Held {
            constraint: inner.constraint || !instance.braces.is_empty(),
            objective: inner.objective || !instance.braces_objectives.is_empty(),
            read: instance
                .braces_objectives
                .iter()
                .flatten()
                .cloned()
                .collect(),
        };
        for (input, sources, _) in &instance.inputs {
            if inner.read.contains(input) {
                held.read.extend(sources.iter().cloned());
            }
        }
        if held.objective {
            held.read.extend(instance.whole.iter().cloned());
        }
        held
    }
}

impl<'d> Settling for Inside<'d> {
    type Item = Form<'d>;
    type Closures = Held;

    fn closures_of_new(&self, form: Form<'d>) -> Held {
        let mut held = self.own[&form.key()].clone();
        for (_, below) in self.below(form) {
            held.absorb(below);
        }
        held
    }

    fn closure_mut(&mut self, form: Form<'d>) -> &mut Held {
        self.held.entry(form.key()).or_default()
    }
}

/// What the lines of `form`'s own table are, those of a port's body included.
fn own_lines<'d>(direct: &AffectClosures<'_, 'd>, form: Form<'d>) -> Held {
    let table = &form.definition.members;
    let objectives = direct.table_objectives(Frame::own(form), table, None);
    Held {
        constraint: gives_verdict(table) || own_lines_make_unlisted(form.definition),
        objective: !objectives.is_empty(),
        read: objectives.into_iter().flatten().collect(),
    }
}

/// Whether a member of `table`, into branches, gives a verdict, or one of a
/// port's body does, which is the instance's though no kind evaluates it yet
/// (#11763).
fn gives_verdict(table: &MemberTable) -> bool {
    let mut verdict = false;
    walk(table, &mut Vec::new(), &mut |member, _| {
        let in_port = |port: &PortBody| gives_verdict(&port.cells);
        verdict |= member.kind.gives_verdict() || member.port.as_ref().is_some_and(in_port);
    });
    verdict
}

#[cfg(test)]
mod tests;
