//! How the affect pass (leaf γ₁ #11836) names and lists the sources of a
//! definition's table: its unknowns and parameters, the `auto`s anchored at
//! its members and at what it writes one level below, the `auto`s it writes
//! by path (its claims, leaf ψ₄ #12087) with the guard tests of each hop,
//! and the instances its members write there. These are the names every
//! layer above reads and records by; nothing here reads a closure.

use std::collections::HashSet;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, DefinitionName, PathElement, PathKey, PathName,
    PathStep, Type,
};

use crate::constructor_auto::ConstructorAuto;
use crate::definition_list::Definition;
use crate::group::BranchCondition;
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, Member, MemberTable, Visibility};
use crate::reference_table::Reference;
use crate::sub_placement::At;
use crate::table_affects::{ClaimHops, HopGuard, HopGuards, Source};
use crate::table_walk::{Holder, walk, written_instances};
use crate::unit::{Argument, PathArgument, Unit};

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

impl BelowKey {
    /// The key of the single sub `sub`, which a handed path passes through.
    pub(crate) fn sub(sub: &PathName) -> Self {
        BelowKey::Written(Holder {
            sub: sub.clone(),
            key: None,
        })
    }
}

/// An instance a member writes, with what is written for it.
pub(crate) struct WrittenBelow<'d> {
    pub(crate) key: BelowKey,
    pub(crate) target: Option<&'d DefinitionName>,
    pub(crate) arguments: &'d [Argument],
    /// The arguments its braces write by path; none for a connector.
    pub(crate) path_arguments: &'d [PathArgument],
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
            path_arguments: written.path_arguments,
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
            path_arguments: &[],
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
    /// The argument segments after the anchor: none for a member's own
    /// expression, the parameter for an argument, the hops then the
    /// parameter for an argument written by path.
    argument: Vec<PathName>,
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
            argument: Vec::new(),
            listed,
        }
    }

    /// Those of the argument `argument`, written for what `key` names.
    pub(crate) fn argument(key: &BelowKey, argument: &'a Argument) -> Self {
        Self {
            anchor: key.anchor(),
            argument: vec![argument.parameter.clone()],
            listed: &argument.constructor_autos,
        }
    }

    /// Those of the argument `path` written by path in the braces of what
    /// `key` names: its whole `auto` is a claim, sited at the anchor, then
    /// one argument segment per hop, then the parameter (leaf ψ₄ #12087).
    pub(crate) fn path(key: &BelowKey, path: &'a PathArgument) -> Self {
        Self {
            anchor: key.anchor(),
            argument: path
                .through
                .iter()
                .chain([&path.argument.parameter])
                .cloned()
                .collect(),
            listed: &path.argument.constructor_autos,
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
/// arguments, by name then by path.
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
            for path in below.path_arguments {
                let autos = AutosAt::path(&below.key, path);
                if path.argument.unknown {
                    push(autos.whole());
                }
                autos.constructor_sources().for_each(&mut push);
            }
        }
    });
    sources
}

/// A claim `definition`'s table writes, with where its hops are declared.
pub(crate) struct Claim<'d> {
    /// Its record, each hop guard's sources still empty.
    pub(crate) record: ClaimHops,
    /// The instance the braces are written on.
    pub(crate) key: BelowKey,
    /// Per hop, the definition declaring it: the first hop's is that
    /// instance's, each other's the previous hop's first declaration's.
    pub(crate) declaring: Vec<&'d Definition>,
}

/// Each `auto` `definition`'s own table writes by path whose path resolves,
/// in the order of its sources, with each hop's guard tests; `target`
/// answers a definition by its name. A path that does not resolve, a
/// compile error of [`crate::path_arguments`], records no claim.
pub(crate) fn claims<'d>(
    definition: &'d Definition,
    target: impl Fn(&DefinitionName) -> Option<&'d Definition>,
) -> Vec<Claim<'d>> {
    let mut found: Vec<Claim<'d>> = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        for below in written_below(member) {
            for path in below
                .path_arguments
                .iter()
                .filter(|path| path.argument.unknown)
            {
                let Source::Auto(site) = AutosAt::path(&below.key, path).whole() else {
                    unreachable!("a whole argument's `auto` is sited");
                };
                if found.iter().any(|claim| claim.record.site == site) {
                    continue;
                }
                let first = below.target.and_then(&target);
                if let Some(resolved) = path_hops(below.key.steps(), first, path, &target) {
                    found.push(Claim {
                        record: ClaimHops {
                            site,
                            hops: resolved.hops,
                            value_type: resolved.value_type,
                        },
                        key: below.key.clone(),
                        declaring: resolved.declaring,
                    });
                }
            }
        }
    });
    found
}

/// Where a path leads.
struct ResolvedPath<'d> {
    /// Its hops, each with where it is declared and its declarations' guard
    /// tests.
    hops: Vec<HopGuards>,
    /// The definition declaring each hop.
    declaring: Vec<&'d Definition>,
    /// The declared type of the parameter it ends at.
    value_type: Option<Type>,
}

/// Where `path`, written on the instance at `steps` of `definition`, leads;
/// `None` where a hop is no single sub, not `priv`, of a definition with a
/// table, or the last name no parameter.
fn path_hops<'d>(
    mut steps: Vec<PathStep>,
    mut definition: Option<&'d Definition>,
    path: &PathArgument,
    target: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
) -> Option<ResolvedPath<'d>> {
    let mut hops = Vec::new();
    let mut declaring = Vec::new();
    for hop in &path.through {
        let declarer = definition?;
        declaring.push(declarer);
        let declared = declarations(&declarer.members, hop);
        let mut next = None;
        for (member, _) in &declared {
            let DeclaredType::Definition(name) = &member.declared_type else {
                return None;
            };
            if member.kind != MemberKind::Sub || member.visibility == Visibility::Private {
                return None;
            }
            next = next.or_else(|| target(name));
        }
        if declared.is_empty() {
            return None;
        }
        hops.push(HopGuards {
            name: hop.clone(),
            steps: steps.clone(),
            declarations: declared.into_iter().map(|(_, tests)| tests).collect(),
        });
        steps.push(PathStep::Member(hop.clone()));
        definition = next;
    }
    let parameter = definition?
        .members
        .parameter(path.argument.parameter.as_str())?;
    let value_type = match &parameter.declared_type {
        DeclaredType::Value(ty) if *ty != Type::Error => Some(ty.clone()),
        _ => None,
    };
    Some(ResolvedPath {
        hops,
        declaring,
        value_type,
    })
}

/// Each member of `table` named `name`, in table order into branches, with
/// the guard tests it is under: the enclosing groups' guards read as each
/// branch's condition, outermost first, then its own guard holding.
fn declarations<'t>(table: &'t MemberTable, name: &PathName) -> Vec<(&'t Member, Vec<HopGuard>)> {
    fn visit<'t>(
        table: &'t MemberTable,
        name: &PathName,
        under: &mut Vec<HopGuard>,
        found: &mut Vec<(&'t Member, Vec<HopGuard>)>,
    ) {
        for member in table {
            if member.name.as_ref() == Some(name) {
                let own = member.guard.map(|guard| HopGuard {
                    index: guard.index,
                    condition: BranchCondition::GuardTrue,
                    sources: Vec::new(),
                });
                found.push((member, under.iter().cloned().chain(own).collect()));
            }
            for (at, branch) in member.branches.iter().enumerate() {
                let guard = member.guard.expect(
                    "every group has a guard: a where block's condition or a match's discriminant",
                );
                under.push(HopGuard {
                    index: guard.index,
                    condition: member.branch_condition(at),
                    sources: Vec::new(),
                });
                visit(branch, name, under, found);
                under.pop();
            }
        }
    }
    let mut found = Vec::new();
    visit(table, name, &mut Vec::new(), &mut found);
    found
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
            Source::Handed(_) | Source::Writer(_) => false,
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
