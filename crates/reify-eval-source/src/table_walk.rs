//! The walk over a member table that the passes recording what a table can
//! read ([`crate::can_read`]) and what its sources can affect
//! ([`crate::can_affect`]) share: a table's members in order, into
//! branches; the instances a member writes; the units of a member's own
//! text; the braces tables a table holds; the definitions a program
//! reaches; and the rounds that iterate a pass to its fixpoint. It imports
//! neither pass.

use std::collections::{HashMap, HashSet};

use reify_core::{DefinitionName, PathKey, PathName};

use crate::definition_list::Definition;
use crate::forall_range::ForallOver;
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::sub_placement::At;
use crate::unit::{Argument, PathArgument, Units};
use crate::unit_id::UnitId;

/// Where an instance's sub, or one entry of its keyed collection, is
/// declared: the instance's arguments for it are keyed by this.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Holder {
    pub(crate) sub: PathName,
    pub(crate) key: Option<PathKey>,
}

/// What a frame's instance and writer are read as: a definition, or, in the
/// affect pass, one of its forms (`crate::affect_forms`).
pub(crate) trait Standing<'d>: Copy {
    fn definition(self) -> &'d Definition;
}

impl<'d> Standing<'d> for &'d Definition {
    fn definition(self) -> &'d Definition {
        self
    }
}

/// Where a table's units stand: the instance their bare names read, the
/// writer `self` reads in braces, the braces whose `let`s they read, and
/// what the forall block one of them is the constraint of ranges over.
#[derive(Clone, Copy)]
pub(crate) struct Frame<'d, I = &'d Definition> {
    pub(crate) instance: I,
    pub(crate) writer: Option<I>,
    /// Where the table's units are: its definition's, or the writer's.
    pub(crate) units: &'d Units,
    pub(crate) braces: Option<&'d MemberTable>,
    /// What an element read stands at an element of.
    pub(crate) element: Option<&'d ForallOver>,
}

impl<'d, I: Standing<'d>> Frame<'d, I> {
    pub(crate) fn own(instance: I) -> Self {
        Self {
            instance,
            writer: None,
            units: &instance.definition().units,
            braces: None,
            element: None,
        }
    }

    /// The frame of the braces `braces`, about an instance of `instance`,
    /// that `writer` writes.
    pub(crate) fn braces(instance: I, writer: I, braces: Option<&'d MemberTable>) -> Self {
        Self {
            instance,
            writer: Some(writer),
            units: &writer.definition().units,
            braces,
            element: None,
        }
    }
}

/// An instance a member writes: a single sub, or one keyed entry.
pub(crate) struct Written<'d> {
    pub(crate) holder: Holder,
    pub(crate) target: &'d DeclaredType,
    pub(crate) arguments: &'d [Argument],
    /// The arguments it is written by path, for an instance below it.
    pub(crate) path_arguments: &'d [PathArgument],
    pub(crate) braces: Option<&'d MemberTable>,
}

/// The instances `member` writes.
pub(crate) fn written_instances(member: &Member) -> Vec<Written<'_>> {
    let Some(sub) = &member.name else {
        return Vec::new();
    };
    match (member.kind, &member.collection) {
        (MemberKind::Sub, _) => vec![Written {
            holder: Holder {
                sub: sub.clone(),
                key: None,
            },
            target: &member.declared_type,
            arguments: &member.arguments,
            path_arguments: &member.path_arguments,
            braces: member.braces.as_ref(),
        }],
        (_, Some(CollectionMember::Keyed(entries))) => entries
            .iter()
            .map(|entry| Written {
                holder: Holder {
                    sub: sub.clone(),
                    key: Some(entry.key.clone()),
                },
                target: &member.declared_type,
                arguments: &entry.arguments,
                path_arguments: &entry.path_arguments,
                braces: entry.braces.as_ref(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The braces tables held in `table`, in the order [`each_braces_mut`]
/// visits them: each member's own, then its keyed entries', then its
/// branches'.
pub(crate) fn braces_tables(table: &MemberTable) -> Vec<(&Member, Written<'_>)> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        for written in written_instances(member) {
            if written.braces.is_some() {
                found.push((member, written));
            }
        }
    });
    found
}

pub(crate) fn each_braces_mut(table: &mut MemberTable, visit: &mut impl FnMut(&mut MemberTable)) {
    for member in table.iter_mut() {
        if member.kind == MemberKind::Sub
            && member.name.is_some()
            && let Some(braces) = &mut member.braces
        {
            visit(braces);
        }
        if member.name.is_some()
            && let Some(CollectionMember::Keyed(entries)) = &mut member.collection
        {
            for braces in entries.iter_mut().filter_map(|entry| entry.braces.as_mut()) {
                visit(braces);
            }
        }
        for branch in &mut member.branches {
            each_braces_mut(branch, visit);
        }
    }
}

/// Visits each member of `table` in table order, into branches, with the
/// guard units of the groups enclosing it.
pub(crate) fn walk<'t>(
    table: &'t MemberTable,
    enclosing: &mut Vec<UnitId>,
    visit: &mut impl FnMut(&'t Member, &[UnitId]),
) {
    for member in table {
        visit(member, enclosing);
        let pushed = member.guard.and_then(|guard| guard.unit);
        enclosing.extend(pushed);
        for branch in &member.branches {
            walk(branch, enclosing, visit);
        }
        if pushed.is_some() {
            enclosing.pop();
        }
    }
}

/// The units of `member`'s own text: its guard's and its expression's.
pub(crate) fn own_units(member: &Member) -> impl Iterator<Item = UnitId> {
    member
        .guard
        .and_then(|guard| guard.unit)
        .into_iter()
        .chain(member.unit)
}

/// The unit of a single sub's placement, where it has one. It is no part of
/// what reading the sub reads: the placement is a cell of the declarer, not
/// of the sub's instance.
pub(crate) fn placement_unit(member: &Member) -> Option<UnitId> {
    match &member.at {
        Some(At::Pose(unit)) => *unit,
        Some(At::Auto(_)) | None => None,
    }
}

/// The units of `argument`: its guard's and its expression's.
pub(crate) fn argument_units(argument: &Argument) -> impl Iterator<Item = UnitId> {
    argument
        .guard
        .and_then(|guard| guard.unit)
        .into_iter()
        .chain(argument.unit)
}

/// The parameters of `definition`'s instances.
pub(crate) fn parameters(definition: &Definition) -> Vec<PathName> {
    let mut found = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.parameter
            && let Some(name) = &member.name
        {
            found.push(name.clone());
        }
    });
    found
}

/// The members of `table` named `name`, its branches' included.
pub(crate) fn named<'t>(table: &'t MemberTable, name: &PathName) -> Vec<&'t Member> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        if member.name.as_ref() == Some(name) {
            found.push(member);
        }
    });
    found
}

/// The definitions of `definitions` that `program`'s reach through their
/// subs, collections and connectors, and through whatever `also` names of
/// each definition reached, `program`'s first, each once.
pub(crate) fn reachable<'d>(
    program: &'d [Definition],
    definitions: &HashMap<&'d DefinitionName, &'d Definition>,
    mut also: impl FnMut(&'d Definition) -> Vec<&'d Definition>,
) -> Vec<&'d Definition> {
    let mut order: Vec<&Definition> = program.iter().collect();
    let mut seen: HashSet<&DefinitionName> = order.iter().map(|d| &d.name).collect();
    let mut next = 0;
    while let Some(definition) = order.get(next).copied() {
        next += 1;
        let mut targets = Vec::new();
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            let connector = member.connector().map(|connector| &connector.definition);
            let declared = match &member.declared_type {
                DeclaredType::Definition(target) => Some(target),
                _ => None,
            };
            targets.extend(
                declared
                    .into_iter()
                    .chain(connector)
                    .filter_map(|target| definitions.get(target).copied()),
            );
        });
        targets.extend(also(definition));
        for found in targets {
            if seen.insert(&found.name) {
                order.push(found);
            }
        }
    }
    order
}

/// Each definition of `program` and `stdlib` by its name.
pub(crate) fn definitions_by_name<'d>(
    program: &'d [Definition],
    stdlib: &'d [Definition],
) -> HashMap<&'d DefinitionName, &'d Definition> {
    program
        .iter()
        .chain(stdlib)
        .map(|definition| (&definition.name, definition))
        .collect()
}

/// What a pass keeps of one item and grows round by round.
pub(crate) trait Absorb: Default {
    /// Adds `fresh`; whether anything grew.
    fn absorb(&mut self, fresh: Self) -> bool;
}

/// A pass [`settle`] iterates to its fixpoint: each round rebuilds every
/// item's closures from the closures of all as they stand, and adds them to
/// what the item has.
pub(crate) trait Settling {
    type Item: Copy;
    type Closures: Absorb;

    /// Called as each round begins, with the items in the order the round
    /// visits them.
    fn begin_round(&mut self, _order: &[Self::Item]) {}

    /// `item`'s closures, rebuilt from the closures of all.
    fn closures_of_new(&self, item: Self::Item) -> Self::Closures;

    /// The closures `item` has, empty where it has none yet.
    fn closure_mut(&mut self, item: Self::Item) -> &mut Self::Closures;
}

/// Runs rounds of `pass` over `order` until a round in which no item's
/// closures grew.
pub(crate) fn settle<P: Settling>(pass: &mut P, order: &[P::Item]) {
    loop {
        pass.begin_round(order);
        let mut grew = false;
        for &item in order {
            let fresh = pass.closures_of_new(item);
            grew |= pass.closure_mut(item).absorb(fresh);
        }
        if !grew {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Absorb, Settling, settle};

    /// A closure of nodes: grows by union.
    impl Absorb for BTreeSet<usize> {
        fn absorb(&mut self, fresh: Self) -> bool {
            let before = self.len();
            self.extend(fresh);
            self.len() > before
        }
    }

    /// A pass with no definition: each node's closure is every node it
    /// reaches over `successors`. It counts the rounds it is told begin.
    #[derive(Default)]
    struct Reach {
        successors: BTreeMap<usize, Vec<usize>>,
        closures: BTreeMap<usize, BTreeSet<usize>>,
        rounds: usize,
    }

    impl Reach {
        fn over(edges: &[(usize, usize)]) -> Self {
            let mut successors: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for &(from, to) in edges {
                successors.entry(from).or_default().push(to);
                successors.entry(to).or_default();
            }
            Self {
                successors,
                ..Self::default()
            }
        }

        fn closure(&self, node: usize) -> BTreeSet<usize> {
            self.closures.get(&node).cloned().unwrap_or_default()
        }
    }

    impl Settling for Reach {
        type Item = usize;
        type Closures = BTreeSet<usize>;

        fn begin_round(&mut self, _order: &[usize]) {
            self.rounds += 1;
        }

        fn closures_of_new(&self, node: usize) -> BTreeSet<usize> {
            let mut fresh = BTreeSet::new();
            for &next in &self.successors[&node] {
                fresh.insert(next);
                fresh.extend(self.closure(next));
            }
            fresh
        }

        fn closure_mut(&mut self, node: usize) -> &mut BTreeSet<usize> {
            self.closures.entry(node).or_default()
        }
    }

    #[test]
    fn settle_reaches_every_node_of_a_cycle() {
        let mut pass = Reach::over(&[(0, 1), (1, 2), (2, 0)]);
        settle(&mut pass, &[0, 1, 2]);
        for node in 0..3 {
            assert_eq!(pass.closure(node), BTreeSet::from([0, 1, 2]), "{node}");
        }
    }

    #[test]
    fn settle_stops_after_the_first_round_in_which_nothing_grew() {
        let mut pass = Reach::over(&[(0, 1), (1, 2)]);
        settle(&mut pass, &[0, 1, 2]);
        assert_eq!(pass.closure(0), BTreeSet::from([1, 2]));
        assert_eq!(pass.closure(1), BTreeSet::from([2]));
        assert_eq!(pass.closure(2), BTreeSet::new());
        // Round 1: 0 takes {1} (1's closure is still empty), 1 takes {2}.
        // Round 2: 0 takes 1's {2}. Round 3: nothing grows, so it is the
        // last.
        assert_eq!(pass.rounds, 3);
    }

    #[test]
    fn absorb_reports_growth_only_when_something_was_added() {
        let mut closure = BTreeSet::from([1]);
        assert!(closure.absorb(BTreeSet::from([2])));
        assert!(!closure.absorb(BTreeSet::from([1, 2])));
        assert!(!closure.absorb(BTreeSet::new()));
        assert_eq!(closure, BTreeSet::from([1, 2]));
    }
}
