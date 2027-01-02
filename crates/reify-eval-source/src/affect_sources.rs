//! How the affect pass (leaf γ₁ #11836) names and lists the sources of a
//! form's table ([`crate::definition_forms`]): its unknowns and parameters, the
//! `auto`s anchored at its members and at what it writes one level below,
//! and the `auto`s it writes by path (its claims, leaf ψ₄ #12087) with the
//! guard tests of each hop; and how it names what a table's braces read of
//! the instance that wrote them ([`braces_read`], #13156); the entries a
//! forall block over a keyed collection gives a verdict on
//! ([`entries_ranged_over`]), and how what can affect a constraint is told
//! verdict by verdict ([`ConstraintSources`], #13237). These are the names
//! every layer above reads and records by; nothing here reads a closure.

use std::collections::{BTreeSet, HashSet};
use std::hash::Hash;

use indexmap::IndexSet;
use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, PathElement, PathKey, PathName, PathStep, Type,
};

use crate::constructor_auto::ConstructorAuto;
use crate::definition_forms::{BelowKey, Form, Forms, WrittenBelow};
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::hop_declarations::next_definitions;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::reference_table::Reference;
use crate::sub_placement::At;
use crate::table_affects::{ClaimHops, HopGuards, Source, VerdictAt, WriterRead};
use crate::table_frame::{EntryAt, Frame};
use crate::table_walk::{named, walk};
use crate::unit::{Argument, PathArgument, Unit};

/// The sources that can affect one thing.
pub(crate) type Sources = HashSet<Source>;

/// The sources of one table, each once, in the order its records list them.
pub(crate) type SourceOrder = IndexSet<Source>;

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

/// The entries a forall block over `over`, standing in `frame`, gives a
/// verdict on, each key once, by its text: those of a keyed collection, of
/// every declaration of it. None for a list collection, whose elements are
/// given nothing, nor for a block over values, whose own unit is read: the
/// source names the elements of neither.
pub(crate) fn entries_ranged_over<'d>(frame: Frame<'d>, over: &'d ForallOver) -> Vec<EntryAt<'d>> {
    let ForallOver::Collection { root, steps } = over else {
        return Vec::new();
    };
    let form = match root {
        CollectionRoot::Instance => Some(frame.instance),
        CollectionRoot::Writer => frame.writer,
    };
    let (Some(form), [PathStep::Member(collection)]) = (form, steps.as_slice()) else {
        return Vec::new();
    };
    let mut keys: Vec<&PathKey> = named(&form.definition.members, collection)
        .into_iter()
        .filter_map(|member| match &member.collection {
            Some(CollectionMember::Keyed(entries)) => Some(entries),
            _ => None,
        })
        .flatten()
        .map(|entry| &entry.key)
        .collect();
    keys.sort_by_key(|key| key.as_str());
    keys.dedup();
    keys.into_iter()
        .map(|key| EntryAt {
            root: *root,
            collection,
            key,
        })
        .collect()
}

/// What can affect one constraint of a table.
pub(crate) struct ConstraintSources {
    /// What it reads but for an element: of a constraint that is no forall
    /// block, and of a block whose elements the source does not name, all the
    /// pass reads of it; of every other block, what each of its verdicts reads.
    pub(crate) at_no_element: Sources,
    /// Of a forall block over a keyed collection, each entry with what the
    /// verdict on it reads, [`Self::at_no_element`] included, by key.
    pub(crate) at_entries: Vec<(PathKey, Sources)>,
}

/// A verdict of a table's constraints, and what can affect it.
pub(crate) struct VerdictSources {
    pub(crate) at: VerdictAt,
    pub(crate) sources: Sources,
}

impl ConstraintSources {
    /// Each verdict of the constraint, the one numbered `constraint`,
    /// ascending: one per entry where it is a block over a keyed collection
    /// that has one, else one alone.
    pub(crate) fn verdicts(self, constraint: u64) -> Vec<VerdictSources> {
        let verdict = |(entry, sources)| VerdictSources {
            at: VerdictAt { constraint, entry },
            sources,
        };
        if self.at_entries.is_empty() {
            return vec![verdict((None, self.at_no_element))];
        }
        self.at_entries
            .into_iter()
            .map(|(key, sources)| verdict((Some(key), sources)))
            .collect()
    }
}

/// One thing braces read by a path from the instance that wrote them.
pub(crate) enum BracesRead {
    /// A cell of the writer, or of an instance below it.
    Writer(WriterRead),
    /// The path comes back to the instance the braces are written for, which
    /// it reads by these steps from it: `self.other.w` in the braces of
    /// `other` is its `w`.
    Itself(Vec<PathStep>),
}

/// What the braces `braces` read of the instance that wrote them, one of
/// `writer`, by the steps `steps` from it: each cell the read takes in, named
/// by its path from the writer. With `whole`, everything inside what the
/// steps reach, a structural query's, by the cells it all follows from
/// ([`sources_inside`]).
///
/// A path ends at the first member that holds no instance (a parameter, a
/// `let`, a port), at an instance read as a value, and at a sub whose
/// definition the pass does not know. The steps left after a structure value
/// are kept with the read: its one cell is what the line reads, and what can
/// affect the read is what can affect the member they name. A keyed collection read as a
/// value is the value of each of its entries, and which entries it has.
///
/// It depends on the definitions the read passes through and never on the
/// form `writer` is, which tells only what arguments decide.
pub(crate) fn braces_read<'d>(
    forms: &Forms<'d>,
    writer: Form<'d>,
    braces: Option<&'d MemberTable>,
    steps: &[PathStep],
    whole: bool,
) -> Vec<BracesRead> {
    let mut read = FromWriter {
        forms,
        braces,
        whole,
        found: Vec::new(),
    };
    read.follow(&[], writer, steps);
    read.found
}

/// The subs a read of the writer has passed through, each with the key of
/// the entry it named.
type Hops = [(PathName, Option<PathKey>)];

/// The walk of one read down from the writer.
struct FromWriter<'f, 'd> {
    forms: &'f Forms<'d>,
    /// The braces the read is written in.
    braces: Option<&'d MemberTable>,
    whole: bool,
    found: Vec<BracesRead>,
}

impl<'d> FromWriter<'_, 'd> {
    /// Follows `steps` from the instance of `form` that `through` reaches.
    fn follow(&mut self, through: &Hops, form: Form<'d>, steps: &[PathStep]) {
        let (name, after) = match steps.split_first() {
            Some((PathStep::Member(name), after)) => (name, after),
            Some((PathStep::Count(name), _)) => return self.member(through, name),
            Some((PathStep::AsValue, _)) => {
                return self.read(WriterRead::as_value(through.to_vec()));
            }
            _ => {
                for steps in sources_inside(self.forms, form) {
                    self.follow(through, form, &steps);
                }
                return;
            }
        };
        let (key, inner) = entry_read(after);
        // Whether the read goes on in one instance alone, whose cells say
        // whether it is there; a collection's own cell says which it has.
        let mut entered = false;
        let mut holds_instances = false;
        if !inner.is_empty() || self.whole {
            for member in named(&form.definition.members, name) {
                for below in readable_below(self.forms, form, member) {
                    holds_instances = true;
                    if !below.key.read_by(key) {
                        continue;
                    }
                    let (BelowKey::Written(holder), Some(target)) = (&below.key, below.target)
                    else {
                        continue;
                    };
                    if through.is_empty() && self.is_of_these_braces(below) {
                        self.found.push(BracesRead::Itself(inner.to_vec()));
                    } else {
                        let mut through = through.to_vec();
                        through.push((name.clone(), holder.key.clone()));
                        self.follow(&through, target, inner);
                    }
                    entered |= key.is_some() || holder.key.is_none();
                }
            }
        }
        if entered {
            return;
        }
        let cell = WriterRead::below(through.to_vec(), name.clone());
        // A structure value is one cell, inside which the read goes on.
        let goes_on = !holds_instances && !self.whole;
        self.read(if goes_on { cell.going_on(after) } else { cell });
    }

    fn member(&mut self, through: &Hops, name: &PathName) {
        self.read(WriterRead::below(through.to_vec(), name.clone()));
    }

    fn read(&mut self, read: WriterRead) {
        self.found.push(BracesRead::Writer(read));
    }

    /// Whether `below`, one level below the writer, is the instance the braces
    /// are written for. A braces table is written for one instance alone, and
    /// both hold the same reference to it, so the same table is the same
    /// instance.
    fn is_of_these_braces(&self, below: &WrittenBelow<'d>) -> bool {
        match (self.braces, below.braces) {
            (Some(these), Some(of_below)) => std::ptr::eq(these, of_below),
            _ => false,
        }
    }
}

/// The cells of an instance of `form` that everything inside it follows
/// from, by their steps from it: each source of its table, at the member, or
/// the parameter of an instance below, it gives, and each path it is handed.
/// They stand for what a structural query of the instance reads, since the
/// query's own cell cannot be read before a trial: `self.children` lists the
/// very sub the braces are written for. A placement's source is no cell a
/// line reads, so none stands for it.
fn sources_inside<'d>(forms: &Forms<'d>, form: Form<'d>) -> Vec<Vec<PathStep>> {
    let plain = forms.plain(form.definition);
    let handed = forms.handed_of(form.definition).iter().cloned();
    own_sources(forms, plain)
        .into_iter()
        .chain(handed.map(Source::Handed))
        .filter_map(|source| match source {
            Source::Member(name) => Some(vec![PathStep::Member(name)]),
            Source::Handed(path) => Some(
                path.through()
                    .iter()
                    .chain([path.parameter()])
                    .cloned()
                    .map(PathStep::Member)
                    .collect(),
            ),
            Source::Auto(site) => given_at(&site),
            Source::Writer(_) => None,
        })
        .collect()
}

/// The steps of the member the `auto` at `site` is written for: the
/// parameter it is an argument for, or the member whose expression it stands
/// in; none for a placement's or a connector's.
fn given_at(site: &AutoSite) -> Option<Vec<PathStep>> {
    let AutoAnchor::Member { name, key } = site.anchor() else {
        return None;
    };
    if site.segments() == [AutoSiteSegment::Placement] {
        return None;
    }
    let entry = key
        .iter()
        .map(|key| PathStep::Element(PathElement::Key(key.clone())));
    let arguments = site.segments().iter().map_while(|segment| match segment {
        AutoSiteSegment::Argument(name) => Some(PathStep::Member(name.clone())),
        AutoSiteSegment::Chain(_) | AutoSiteSegment::Placement => None,
    });
    Some(
        [PathStep::Member(name.clone())]
            .into_iter()
            .chain(entry)
            .chain(arguments)
            .collect(),
    )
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
pub(crate) fn own_sources<'d>(forms: &Forms<'d>, form: Form<'d>) -> SourceOrder {
    let definition = form.definition;
    let mut sources = SourceOrder::new();
    let mut push = |source: Source| {
        sources.insert(source);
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

/// The unknowns among `own`, the [`own_sources`] of a form of `definition`:
/// its named unknowns, and every `auto` rule F anchors at it.
pub(crate) fn unknown_sources(definition: &Definition, own: &SourceOrder) -> Sources {
    let mut names = HashSet::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.unknown
            && let Some(name) = &member.name
        {
            names.insert(name.clone());
        }
    });
    own.iter()
        .filter(|source| match source {
            Source::Member(name) => names.contains(name),
            Source::Auto(_) => true,
            Source::Handed(_) | Source::Writer(_) => false,
        })
        .cloned()
        .collect()
}

/// The named sources of `definition`: its named unknowns and parameters, in
/// walk order, which its braces read bare.
pub(crate) fn named_sources(definition: &Definition) -> SourceOrder {
    let mut sources = SourceOrder::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(name) = &member.name
            && (member.parameter || member.unknown)
        {
            sources.insert(Source::Member(name.clone()));
        }
    });
    sources
}

/// Those of `verdicts` that `source` can affect, in their order.
pub(crate) fn verdicts_holding(verdicts: &[VerdictSources], source: &Source) -> Vec<VerdictAt> {
    verdicts
        .iter()
        .filter(|verdict| verdict.sources.contains(source))
        .map(|verdict| verdict.at.clone())
        .collect()
}

/// `set`, in the order of `order`, then whatever `order` does not hold,
/// in the items' own order. It looks each item of `set` up and never walks
/// `order`, so a call costs its set.
pub(crate) fn ordered<T: Clone + Eq + Hash + Ord>(set: &HashSet<T>, order: &IndexSet<T>) -> Vec<T> {
    let mut placed: Vec<(usize, &T)> = Vec::new();
    let mut rest: Vec<&T> = Vec::new();
    for item in set {
        match order.get_index_of(item) {
            Some(position) => placed.push((position, item)),
            None => rest.push(item),
        }
    }
    placed.sort_unstable_by_key(|&(position, _)| position);
    rest.sort();
    placed
        .into_iter()
        .map(|(_, item)| item)
        .chain(rest)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
