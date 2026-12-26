//! Which tables can reach an argument written by path (leaf ψ₃ #12085,
//! [`TableReads::reaches_path_argument`]). The relations this output
//! records (what a table's constraints can read, what an instance's
//! unknowns can affect) are computed per definition and do not follow a
//! path: an argument written `leaf.t = self.u` in a sub's braces changes
//! what an instance in between, or its writer, ties, and replaces what the
//! receiver's own text would have given. A problem such a path bears on is
//! refused by reify-eval-instances until #12087 teaches the relations to
//! follow a path; this pass records where one can bear.
//!
//! A definition reaches a path argument where its own table writes one, for
//! a single sub or a keyed entry at any depth of its branches, or where a
//! definition it uses does ([`crate::definition_list::Definition::uses`]:
//! what its members name or are typed by, its connectors, and what its units
//! construct), as a monotone fixpoint over every definition, which a
//! recursive definition reaches too. A braces table reaches one where a unit
//! written in it may make an instance (rule B) and its writer reaches one:
//! a finished unit keeps no record of what it constructs, so every
//! definition its writer uses is counted, which may refuse more than a
//! path bears on and never less.
//!
//! [`TableReads::reaches_path_argument`]: crate::table_reads::TableReads::reaches_path_argument

use std::collections::{HashMap, HashSet};

use reify_core::DefinitionName;

use crate::definition_list::Definition;
use crate::member_table::MemberTable;
use crate::table_walk::{own_units, placement_unit, walk, written_instances};

/// The definitions that reach a path argument.
pub(crate) struct PathReach<'d> {
    reaching: HashSet<&'d DefinitionName>,
}

impl<'d> PathReach<'d> {
    /// The definitions of `definitions` that reach a path argument, settled.
    pub(crate) fn settled(definitions: &HashMap<&'d DefinitionName, &'d Definition>) -> Self {
        let mut reaching: HashSet<&'d DefinitionName> = definitions
            .values()
            .filter(|definition| writes_path_argument(&definition.members))
            .map(|definition| &definition.name)
            .collect();
        loop {
            let grown: Vec<&'d DefinitionName> = definitions
                .values()
                .filter(|definition| !reaching.contains(&definition.name))
                .filter(|definition| definition.uses.iter().any(|used| reaching.contains(used)))
                .map(|definition| &definition.name)
                .collect();
            if grown.is_empty() {
                return Self { reaching };
            }
            reaching.extend(grown);
        }
    }

    /// Whether the definition `name` reaches a path argument.
    pub(crate) fn reaches(&self, name: &DefinitionName) -> bool {
        self.reaching.contains(name)
    }

    /// Whether the braces table `braces`, written in `writer`'s text, reaches
    /// a path argument: a unit written in it may make an instance, and its
    /// writer reaches one.
    pub(crate) fn braces_reach(&self, writer: &Definition, braces: &MemberTable) -> bool {
        if !self.reaches(&writer.name) {
            return false;
        }
        let mut makes = false;
        walk(braces, &mut Vec::new(), &mut |member, enclosing| {
            makes |= enclosing
                .iter()
                .copied()
                .chain(own_units(member))
                .chain(placement_unit(member))
                .any(|unit| writer.units.get(unit).may_make_instances());
        });
        makes
    }
}

/// Whether `table` writes an argument by path, for a single sub or a keyed
/// entry, at any depth of its branches.
fn writes_path_argument(table: &MemberTable) -> bool {
    let mut writes = false;
    walk(table, &mut Vec::new(), &mut |member, _| {
        writes |= written_instances(member)
            .iter()
            .any(|written| !written.path_arguments.is_empty());
    });
    writes
}
