//! How the affect pass (leaf γ₁ #11836) names and lists the sources of a
//! definition's table: its unknowns and parameters, the `auto`s anchored at
//! its members and at what it writes one level below, and the instances its
//! members write there. These are the names every layer above reads and
//! records by; nothing here reads a closure.

use std::collections::HashSet;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, DefinitionName, PathElement, PathKey, PathName, PathStep,
};

use crate::constructor_auto::ConstructorAuto;
use crate::definition_list::Definition;
use crate::member_table::{DeclaredType, Member, MemberTable};
use crate::reference_table::Reference;
use crate::sub_placement::At;
use crate::table_affects::Source;
use crate::table_walk::{Holder, walk, written_instances};
use crate::unit::{Argument, Unit};

/// The sources that can affect one thing.
pub(crate) type Sources = HashSet<Source>;

/// An instance one level below that a member writes: a single sub, a keyed
/// entry, or a typed connect's connector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum BelowKey {
    Written(Holder),
    Connect(u64),
}

impl BelowKey {
    pub(crate) fn steps(&self) -> Vec<PathStep> {
        match self {
            BelowKey::Written(holder) => [PathStep::Member(holder.sub.clone())]
                .into_iter()
                .chain(
                    holder
                        .key
                        .iter()
                        .map(|key| PathStep::Element(PathElement::Key(key.clone()))),
                )
                .collect(),
            BelowKey::Connect(index) => vec![PathStep::Connect(*index)],
        }
    }

    /// Where the unknowns written as its arguments are named (rule F).
    fn anchor(&self) -> AutoAnchor {
        match self {
            BelowKey::Written(holder) => AutoAnchor::Member {
                name: holder.sub.clone(),
                key: holder.key.clone(),
            },
            BelowKey::Connect(index) => AutoAnchor::Connect(*index),
        }
    }
}

/// An instance a member writes, with what is written for it.
pub(crate) struct WrittenBelow<'d> {
    pub(crate) key: BelowKey,
    pub(crate) target: Option<&'d DefinitionName>,
    pub(crate) arguments: &'d [Argument],
    pub(crate) braces: Option<&'d MemberTable>,
}

/// The instances `member` writes one level below its table's instance.
pub(crate) fn written_below(member: &Member) -> Vec<WrittenBelow<'_>> {
    let mut found: Vec<WrittenBelow<'_>> = written_instances(member)
        .into_iter()
        .map(|written| WrittenBelow {
            key: BelowKey::Written(written.holder),
            target: match written.target {
                DeclaredType::Definition(name) => Some(name),
                _ => None,
            },
            arguments: written.arguments,
            braces: written.braces,
        })
        .collect();
    if let Some(connection) = &member.connection
        && let Some(connector) = &connection.connector
    {
        found.push(WrittenBelow {
            key: BelowKey::Connect(connection.index),
            target: Some(&connector.definition),
            arguments: &connector.arguments,
            braces: None,
        });
    }
    found
}

/// The steps `rest` of a read into a member that writes instances, split
/// at the entry they name: a key names that keyed entry, while any other
/// element, or none, names no one entry; then the steps after it.
pub(crate) fn entry_read(rest: &[PathStep]) -> (Option<&PathKey>, &[PathStep]) {
    match rest.split_first() {
        Some((PathStep::Element(PathElement::Key(key)), after)) => (Some(key), after),
        Some((PathStep::Element(_), after)) => (None, after),
        _ => (None, rest),
    }
}

/// The instances `member` writes that a read naming the entry `key` reads:
/// that keyed entry, or every one where `key` names none.
pub(crate) fn written_entries(member: &Member, key: Option<&PathKey>) -> Vec<BelowKey> {
    written_instances(member)
        .into_iter()
        .filter(|written| key.is_none() || written.holder.key.as_ref() == key)
        .map(|written| BelowKey::Written(written.holder))
        .collect()
}

/// Where the constructor `auto`s one unit writes are named, and which of
/// them rule F anchors there.
pub(crate) struct AutosAt<'a> {
    anchor: AutoAnchor,
    argument: Option<PathName>,
    listed: &'a [ConstructorAuto],
}

impl<'a> AutosAt<'a> {
    /// Those of the member `name`'s own expression.
    pub(crate) fn member(name: &PathName, listed: &'a [ConstructorAuto]) -> Self {
        Self {
            anchor: AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            argument: None,
            listed,
        }
    }

    /// Those of the argument `argument`, written for what `key` names.
    pub(crate) fn argument(key: &BelowKey, argument: &'a Argument) -> Self {
        Self {
            anchor: key.anchor(),
            argument: Some(argument.parameter.clone()),
            listed: &argument.constructor_autos,
        }
    }

    fn site(&self, segments: Vec<AutoSiteSegment>) -> Source {
        let segments = self
            .argument
            .iter()
            .cloned()
            .map(AutoSiteSegment::Argument)
            .chain(segments)
            .collect();
        Source::Auto(
            AutoSite::new(self.anchor.clone(), segments)
                .expect("an argument, or a chain then the argument it fills, is a whole site"),
        )
    }

    /// The `auto` written as the whole argument.
    pub(crate) fn whole(&self) -> Source {
        self.site(Vec::new())
    }

    /// Each anchored constructor `auto`.
    pub(crate) fn constructor_sources(&self) -> impl Iterator<Item = Source> + '_ {
        self.listed.iter().map(|auto| self.constructor(auto))
    }

    fn constructor(&self, auto: &ConstructorAuto) -> Source {
        self.site(vec![
            AutoSiteSegment::Chain(auto.chain.clone()),
            AutoSiteSegment::Argument(auto.argument.clone()),
        ])
    }

    /// The anchored constructor `auto` `unit` reads as `reference`.
    pub(crate) fn of_reference(&self, unit: &Unit, reference: &Reference) -> Option<Source> {
        unit.constructor_autos()
            .into_iter()
            .find(|(id, auto)| id == &reference.id && self.listed.contains(auto))
            .map(|(_, auto)| self.constructor(&auto))
    }
}

/// The site of the sub `name`'s placement written `at auto`.
pub(crate) fn placement_source(name: &PathName) -> Source {
    Source::Auto(
        AutoSite::new(
            AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            vec![AutoSiteSegment::Placement],
        )
        .expect("a placement is a whole site"),
    )
}

/// The sources of `definition`'s own table, in the order its walk first
/// meets them: its named unknowns and parameters, the constructor `auto`s
/// rule F anchors at its members, its subs' placements written `at auto`,
/// and the `auto`s written as its subs', keyed entries' and connectors'
/// arguments.
pub(crate) fn own_sources(definition: &Definition) -> Vec<Source> {
    let mut sources: Vec<Source> = Vec::new();
    let mut push = |source: Source| {
        if !sources.contains(&source) {
            sources.push(source);
        }
    };
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(name) = &member.name {
            if member.parameter || member.unknown {
                push(Source::Member(name.clone()));
            }
            AutosAt::member(name, &member.constructor_autos)
                .constructor_sources()
                .for_each(&mut push);
            if let Some(At::Auto(_)) = &member.at {
                push(placement_source(name));
            }
        }
        for below in written_below(member) {
            for argument in below.arguments {
                let autos = AutosAt::argument(&below.key, argument);
                if argument.unknown {
                    push(autos.whole());
                }
                autos.constructor_sources().for_each(&mut push);
            }
        }
    });
    sources
}

/// The unknowns of `definition`'s instances, as sources of its own: its
/// named unknowns, and every `auto` rule F anchors at it.
pub(crate) fn unknown_sources(definition: &Definition) -> Sources {
    let mut names = HashSet::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.unknown
            && let Some(name) = &member.name
        {
            names.insert(name.clone());
        }
    });
    own_sources(definition)
        .into_iter()
        .filter(|source| match source {
            Source::Member(name) => names.contains(name),
            Source::Auto(_) => true,
            Source::Writer(_) => false,
        })
        .collect()
}

/// The named sources of `definition`: its named unknowns and parameters, in
/// walk order, which its braces read bare.
pub(crate) fn named_sources(definition: &Definition) -> Vec<Source> {
    let mut sources: Vec<Source> = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(name) = &member.name
            && (member.parameter || member.unknown)
        {
            let source = Source::Member(name.clone());
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
    });
    sources
}

/// The numbers of the constraints of `constraints` `source` can affect.
pub(crate) fn numbers_holding(constraints: &[Sources], source: &Source) -> Vec<u64> {
    (0u64..)
        .zip(constraints)
        .filter(|(_, read)| read.contains(source))
        .map(|(number, _)| number)
        .collect()
}

/// `set`, in the order of `order`, then whatever `order` does not hold,
/// in the order of [`Source`]s.
pub(crate) fn ordered(set: &Sources, order: &[Source]) -> Vec<Source> {
    let mut listed: Vec<Source> = order
        .iter()
        .filter(|source| set.contains(*source))
        .cloned()
        .collect();
    let mut rest: Vec<&Source> = set
        .iter()
        .filter(|source| !order.contains(source))
        .collect();
    rest.sort();
    listed.extend(rest.into_iter().cloned());
    listed
}
