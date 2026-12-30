//! How the affect pass (leaf γ₁ #11836) names and lists the sources of a
//! form's table ([`crate::affect_forms`]): its unknowns and parameters, the
//! `auto`s anchored at its members and at what it writes one level below,
//! and the `auto`s it writes by path (its claims, leaf ψ₄ #12087) with the
//! guard tests of each hop; and how it names what a table's braces read of
//! the instance that wrote them ([`writer_read`], #13156), and the entries a
//! forall block's element stands at ([`element_places`]). These are the
//! names every layer above reads and records by; nothing here reads a
//! closure.

use std::collections::{BTreeSet, HashSet};

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, PathElement, PathKey, PathName, PathStep, Type,
};

use crate::affect_forms::{BelowKey, Form, Forms, WrittenBelow};
use crate::constructor_auto::ConstructorAuto;
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::hop_declarations::next_definitions;
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, Member};
use crate::reference_table::{Reference, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_affects::{ClaimHops, HopGuards, Source, WriterRead};
use crate::table_walk::{Frame, named, walk};
use crate::unit::{Argument, PathArgument, Unit};

/// The sources that can affect one thing.
pub(crate) type Sources = HashSet<Source>;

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

/// The instances `member`, of `form`'s table, writes that a read may go into:
/// a single sub, or each keyed entry. No read names a connector's, which a
/// connect writes and no other member does.
pub(crate) fn readable_below<'f, 'd>(
    forms: &'f Forms<'d>,
    form: Form<'d>,
    member: &'d Member,
) -> &'f [WrittenBelow<'d>] {
    if member.connection.is_some() {
        return &[];
    }
    forms.written(form, member)
}

/// Where the elements the forall block of `frame` ranges over are, each by the
/// root and the steps a reference to it has: the entries of a keyed
/// collection. None for a list collection, whose elements are given nothing,
/// nor for a block over values, whose own unit is read.
pub(crate) fn element_places<'d>(
    forms: &Forms<'d>,
    frame: Frame<'d, Form<'d>>,
) -> Vec<(ReferenceRoot, Vec<PathStep>)> {
    let Some(ForallOver::Collection { root, steps }) = frame.element else {
        return Vec::new();
    };
    let (root, form) = match root {
        CollectionRoot::Instance => (ReferenceRoot::Instance, Some(frame.instance)),
        CollectionRoot::Writer => (ReferenceRoot::Writer, frame.writer),
    };
    let (Some(form), [PathStep::Member(name)]) = (form, steps.as_slice()) else {
        return Vec::new();
    };
    named(&form.definition.members, name)
        .into_iter()
        .flat_map(|member| readable_below(forms, form, member))
        .map(|entry| (root.clone(), entry.key.steps()))
        .collect()
}

/// What braces read of the instance that wrote them, one of `writer`, by the
/// steps `steps` from it, as sources of the braces' table: the member they
/// name, by its path down through the writer's subs ([`member_read_below`]);
/// where that does not tell, what [`writer_members`] gives.
pub(crate) fn writer_read<'d>(forms: &Forms<'d>, writer: Form<'d>, steps: &[PathStep]) -> Sources {
    match member_read_below(forms, writer, steps) {
        Some(read) => Sources::from([Source::Writer(read)]),
        None => writer_members(writer.definition, steps),
    }
}

/// The member a read of `steps` from an instance of `writer` names, down
/// through single subs, and keyed entries it names by their key, to the first
/// member that holds no instance: a parameter, a `let` (a structure value is
/// read whole), a port, or a collection's count. `None` where the steps end
/// at an instance or a collection, or pass what the pass does not see into:
/// an element of no known key, or a sub whose definition it does not know.
///
/// It depends on the definitions the read passes through and never on the
/// form `writer` is, which tells only what arguments decide.
fn member_read_below<'d>(
    forms: &Forms<'d>,
    writer: Form<'d>,
    steps: &[PathStep],
) -> Option<WriterRead> {
    let mut through = Vec::new();
    let mut at = vec![writer];
    let mut rest = steps;
    loop {
        let (name, after) = match rest.split_first()? {
            (PathStep::Member(name), after) => (name, after),
            (PathStep::Count(name), _) => return Some(WriterRead::below(through, name.clone())),
            _ => return None,
        };
        let members: Vec<(Form<'d>, &'d Member)> = at
            .iter()
            .flat_map(|&form| {
                named(&form.definition.members, name)
                    .into_iter()
                    .map(move |member| (form, member))
            })
            .collect();
        let of_kind = |kind| members.iter().any(|(_, member)| member.kind == kind);
        if !of_kind(MemberKind::Sub) && !of_kind(MemberKind::Collection) {
            return Some(WriterRead::below(through, name.clone()));
        }
        let (key, inner) = entry_read(after);
        if inner.is_empty() || (key.is_none() && of_kind(MemberKind::Collection)) {
            return None;
        }
        at = members
            .iter()
            .flat_map(|(form, member)| readable_below(forms, *form, member))
            .filter(|below| below.key.read_by(key))
            .map(|below| below.target)
            .collect::<Option<_>>()?;
        if at.is_empty() {
            return None;
        }
        through.push((name.clone(), key.cloned()));
        rest = inner;
    }
}

/// What a thing the pass does not see into can read of the instance of
/// `writer` that wrote the braces it stands in, by the steps `steps`: the
/// first member they name, as a whole; every member, where they name none.
pub(crate) fn writer_members(writer: &Definition, steps: &[PathStep]) -> Sources {
    let own = |name: &PathName| Source::Writer(WriterRead::own(name.clone()));
    if let Some(PathStep::Member(name) | PathStep::Count(name)) = steps.first() {
        return Sources::from([own(name)]);
    }
    let mut members = Sources::new();
    walk(&writer.members, &mut Vec::new(), &mut |member, _| {
        members.extend(member.name.as_ref().map(own));
    });
    members
}

/// The reads of the writer among `read`, each once, in their order.
pub(crate) fn writer_reads<'s>(read: impl IntoIterator<Item = &'s Sources>) -> Vec<WriterRead> {
    let reads: BTreeSet<&WriterRead> = read
        .into_iter()
        .flatten()
        .filter_map(|source| match source {
            Source::Writer(read) => Some(read),
            Source::Member(_) | Source::Auto(_) | Source::Handed(_) => None,
        })
        .collect();
    reads.into_iter().cloned().collect()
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

/// The sources of `form`'s own table, in the order its walk first meets
/// them: its named unknowns and parameters, the constructor `auto`s
/// rule F anchors at its members, its subs' placements written `at auto`,
/// and the `auto`s written as its subs', keyed entries' and connectors'
/// arguments, by name then by path. An argument another replaces writes
/// none ([`Forms::written`]).
pub(crate) fn own_sources<'d>(forms: &Forms<'d>, form: Form<'d>) -> Vec<Source> {
    let definition = form.definition;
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
        for below in forms.written(form, member) {
            for &argument in &below.arguments {
                let autos = AutosAt::argument(&below.key, argument);
                if argument.unknown {
                    push(autos.whole());
                }
                autos.constructor_sources().for_each(&mut push);
            }
            for &path in &below.path_arguments {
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

/// A claim a form's table writes, with where its hops are declared.
pub(crate) struct Claim<'d> {
    /// Its record, each hop guard's sources still empty.
    pub(crate) record: ClaimHops,
    /// The instance the braces are written on.
    pub(crate) key: BelowKey,
    /// Per hop, the form declaring it: the first hop's is that instance's,
    /// each other's the previous hop's first declaration's.
    pub(crate) declaring: Vec<Form<'d>>,
}

/// Each `auto` `form`'s own table writes by path whose path resolves, in the
/// order of its sources, with each hop's guard tests. A path that does not
/// resolve, a compile error of [`crate::path_arguments`], records no claim.
pub(crate) fn claims<'d>(forms: &Forms<'d>, form: Form<'d>) -> Vec<Claim<'d>> {
    let definition = form.definition;
    let mut found: Vec<Claim<'d>> = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        for below in forms.written(form, member) {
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
                let resolved = below
                    .target
                    .and_then(|first| path_hops(forms, below.key.steps(), first, path));
                if let Some(resolved) = resolved {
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
    /// The form declaring each hop.
    declaring: Vec<Form<'d>>,
    /// The declared type of the parameter it ends at.
    value_type: Option<Type>,
}

/// Where `path`, written on the instance of `form` at `steps`, leads: each
/// hop by [`next_definitions`], the path going on through the first
/// declaration of its name, in the form that declaration's instance takes;
/// `None` where it does not resolve so. The claim
/// of a path through a name several members declare is not built, so its
/// record is read for that alone, and one that does not resolve through
/// another of them is a compile error of [`crate::path_arguments`].
fn path_hops<'d>(
    forms: &Forms<'d>,
    mut steps: Vec<PathStep>,
    mut form: Form<'d>,
    path: &PathArgument,
) -> Option<ResolvedPath<'d>> {
    let mut hops = Vec::new();
    let mut declaring = Vec::new();
    for hop in &path.through {
        declaring.push(form);
        let next = next_definitions(form.definition, hop, |name| forms.definition(name))?;
        let declared = *named(&form.definition.members, hop).first()?;
        form = forms.written(form, declared).first()?.target?;
        hops.push(HopGuards {
            name: hop.clone(),
            steps: steps.clone(),
            declarations: next.into_iter().map(|next| next.guards).collect(),
        });
        steps.push(PathStep::Member(hop.clone()));
    }
    let parameter = form
        .definition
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

/// The unknowns of `form`'s instances, as sources of its own: its named
/// unknowns, and every `auto` rule F anchors at it.
pub(crate) fn unknown_sources<'d>(forms: &Forms<'d>, form: Form<'d>) -> Sources {
    let definition = form.definition;
    let mut names = HashSet::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.unknown
            && let Some(name) = &member.name
        {
            names.insert(name.clone());
        }
    });
    own_sources(forms, form)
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
