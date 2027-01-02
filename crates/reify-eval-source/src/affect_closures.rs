//! What can affect each thing of each definition a program reaches (the
//! affect pass of leaf γ₁ #11836, PRD 5.3), settled as a monotone fixpoint
//! over the forms ([`crate::definition_forms`]) of the program's definitions and
//! of the standard library's they reach (made instances' included): each
//! form's closures are rebuilt from the closures of all, the sets only
//! grow, and the fixpoint stops when none grows, which a recursive
//! definition reaches too. An [`AffectClosures`] exists only settled, and
//! every reading over it is here: the solve edges, the links, the tie
//! classes and the sources of each objective term.
//!
//! What a form writes for the instances below it is read through
//! [`Forms::written`] alone, which leaves out an argument another replaces,
//! and each instance below is read in the form it takes there. So what a
//! replaced argument reads enters no closure of the form it is replaced in
//! (#13149): every relation here follows, since each is a reading of the
//! closures.
//!
//! A closure here is the set of sources that can affect a thing: a named
//! member's value (a sub's or a collection's: whether it exists, and its
//! count), its presence (its guards and count), and what each instance one
//! level below is given for each of its parameters. A read is followed
//! member by member: into a written sub or keyed entry, a member of the
//! child is what its own definition's closure says of its parameters,
//! lifted onto the arguments written for them; into a structure value, the
//! same through the arguments of the constructor call the value is
//! (`crate::made_reads`), a named function's body included. A forall
//! block over a keyed collection gives a verdict per entry
//! ([`crate::affect_sources::entries_ranged_over`], #13237), and in each its
//! element is that entry, read at the member the block names: so what an
//! entry is given bears on the verdict on that entry alone, and what it is
//! given for another member on none. An instance read as a value (a
//! function's argument) is affected by what its value holds: its parameters,
//! and what it is handed by path; a keyed collection read so, by the value of
//! each entry. Whatever the pass does not see into is read whole: what a
//! structural query is asked of, by everything inside it; a value no
//! constructor call the pass sees makes (rule B). Where it cannot tell, the
//! constraint counts: a constraint with no unit is affected by every source
//! of its table.
//!
//! Each instance one level below is listed with what reaches it
//! ([`AffectClosures::below_instances`]), and with what the source tells of its
//! contents ([`crate::below_contents`], #13325): an instance made on the way,
//! by an argument, by name or by path, or by a line of braces, has no entry,
//! and the one it is inside says so.
//!
//! A line of the braces a definition writes for an instance below is taken
//! in two terms at once (`AffectClosures::braces_lines`). In the
//! instance's, what it reads of the definition through `self` is a source of
//! its own, named by the path of the cell read ([`Source::Writer`],
//! #13156); in the definition's, it is what can affect that cell. Each such
//! read, with what can affect it, is an input of the instance
//! ([`BelowInstance`]), whichever of a constraint and an objective's term
//! makes it. A read whose path comes back to the instance is no read of the
//! definition: it is the instance's own, in its own terms
//! ([`BracesRead::Itself`]), so `self.other.w` in the braces of `other` bears
//! on what the bare `w` does.
//!
//! A value handed into a definition by path ([`Source::Handed`], leaf ψ₄
//! #12087) is an input of it as a parameter is: it feeds what the definition
//! gives the sub the path passes through first, as that sub's parameter
//! where the path ends there and as a path one hop shorter otherwise; an
//! argument a table writes by path feeds that same input of the sub its
//! braces are written on; and a read lifted from below maps a child's
//! handed path through what its owner gives it, as it maps a parameter. So
//! a claim is followed one level at a time, and the solves, links and tie
//! classes treat a handed input as they treat a parameter. Which paths
//! each definition is handed comes from [`crate::handed_paths`], and is the
//! same for each of its forms: a form tells only which of its arguments a
//! path replaces.
//!
//! A link is a constraint that counts, of a forall block each of its
//! verdicts, or one term of an objective (specification 1, "Link"): the table's own, and, one level below, each
//! tie class of an instance's inputs lifted onto what is written for them,
//! each constraint and objective term of the braces written for it, and an
//! instance reached whole. The links' sources fall into groups
//! ([`crate::link_groups`], from which the instance layer's groups come
//! too); an unknown is given the inputs of its group, and inputs in one
//! group are tied. All of it only grows with the closures, so the fixpoint
//! still ends.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use reify_core::{DefinitionName, PathName, PathStep};
use reify_ir::CompiledExpr;

use crate::affect_sources::{
    AutosAt, BracesRead, ConstraintSources, SourceOrder, Sources, VerdictSources, braces_read,
    entries_ranged_over, entry_read, own_sources, placement_source, readable_below,
    unknown_sources, verdicts_holding, writer_reads,
};
use crate::below_contents::Contents;
use crate::definition_forms::{BelowKey, Form, FormKey, Forms, WrittenBelow};
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::handed_paths::path_handed;
use crate::let_frame::LetFrame;
use crate::link_groups::link_groups;
use crate::located_term::{Located, Term, TermUnits};
use crate::made_reads::{made_value, read_steps, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, Member, MemberTable};
use crate::objective_terms;
use crate::reference_table::{Reference, ReferenceRead, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_affects::{HandedPath, Source, VerdictAt, WriterRead};
use crate::table_frame::Frame;
use crate::table_walk::{
    Absorb, Settling, argument_units, named, own_units, parameters, settle, walk,
};
use crate::unit::{Argument, ArgumentScope, PathArgument, Unit};
use crate::unit_id::UnitId;

/// What one form's sources affect, in its own terms.
#[derive(Debug, Clone, Default)]
pub(crate) struct Closures {
    /// What can affect each named member's value; a sub's or a
    /// collection's: whether it exists, and its count.
    members: HashMap<PathName, Sources>,
    /// What can affect whether each named member is present: its guards,
    /// the enclosing groups', and a collection's count.
    presence: HashMap<PathName, Sources>,
    /// What can affect what each instance below is given for each of its
    /// inputs, by the input as a source of that instance's: a parameter
    /// (`Source::Member`), or a path it is handed (`Source::Handed`).
    given: HashMap<BelowKey, HashMap<Source, Sources>>,
    /// Every source: what a read the pass does not see into, or a
    /// constraint with no unit, is affected by.
    everything: Sources,
    /// For each unknown a solve of the instance decides, the sources of
    /// the links of its group: a read from above of the unknown passes
    /// through that solve to these (the pass that follows solves only).
    solved: HashMap<Source, Sources>,
    /// For each input some link inside the instance can be affected by, at
    /// any depth, the inputs that link's group can be affected by: its
    /// parameters and the paths it is handed.
    tied: HashMap<Source, HashSet<Source>>,
    /// For each instance below written with braces, and each of its
    /// unknowns a constraint or an objective of those braces reads, what
    /// else, in this instance's terms, can affect that link: what that
    /// unknown's solve is given from here.
    braces_given: HashMap<BelowKey, HashMap<Source, Sources>>,
}

impl Absorb for Closures {
    fn absorb(&mut self, fresh: Closures) -> bool {
        let mut grew = grow(&mut self.everything, fresh.everything);
        for (name, sources) in fresh.members {
            grew |= grow(self.members.entry(name).or_default(), sources);
        }
        for (name, sources) in fresh.presence {
            grew |= grow(self.presence.entry(name).or_default(), sources);
        }
        for (key, parameters) in fresh.given {
            let held = self.given.entry(key).or_default();
            for (parameter, sources) in parameters {
                grew |= grow(held.entry(parameter).or_default(), sources);
            }
        }
        for (unknown, sources) in fresh.solved {
            grew |= grow(self.solved.entry(unknown).or_default(), sources);
        }
        for (parameter, tied) in fresh.tied {
            let held = self.tied.entry(parameter).or_default();
            let before = held.len();
            held.extend(tied);
            grew |= held.len() > before;
        }
        for (key, unknowns) in fresh.braces_given {
            let held = self.braces_given.entry(key).or_default();
            for (unknown, sources) in unknowns {
                grew |= grow(held.entry(unknown).or_default(), sources);
            }
        }
        grew
    }
}

/// Adds `fresh` to `into`; whether it grew.
fn grow(into: &mut Sources, fresh: Sources) -> bool {
    let before = into.len();
    into.extend(fresh);
    into.len() > before
}

/// How a unit's reads are taken: `autos` names the constructor `auto`s
/// they read; with `lift`, the unit is of the braces written at `lift` and
/// its reads are taken in the writer's terms.
#[derive(Clone, Copy)]
struct How<'a> {
    autos: Option<&'a AutosAt<'a>>,
    lift: Option<&'a BelowKey>,
}

/// An instance one level below a definition's own table, as its sources
/// reach it.
pub(crate) struct BelowInstance<'d> {
    pub(crate) steps: Vec<PathStep>,
    /// Which of the declarations writing it this is, by position in table
    /// order, as [`crate::direct_reads::LineBraces::declaration`] counts
    /// them; `None` for one no declaration writes: one a value makes, and a
    /// list's elements.
    pub(crate) declaration: Option<usize>,
    /// Its definition in the form it takes there, where the pass knows it.
    pub(crate) target: Option<Form<'d>>,
    /// What the source tells of what is inside it, or inside each element of a
    /// list. A list may have it and has no `target`: its elements are given
    /// nothing.
    pub(crate) contents: Contents<'d>,
    /// The sources that reach it whole.
    pub(crate) whole: Sources,
    /// Per input given, a parameter or a handed path, as a source of the
    /// instance's: the sources that can affect it, and the verdicts of the
    /// instance's own constraints that input can affect.
    pub(crate) inputs: Vec<(Source, Sources, Vec<VerdictAt>)>,
    /// Each verdict of the constraints its braces write, with the sources, in
    /// the owner's terms, that can affect it: one or more per constraint.
    pub(crate) braces: Vec<VerdictSources>,
    /// Per objective its braces write, in table order, per term of it, the
    /// same, and what decides whether the instance is there, which the term is
    /// under as one of the owner's own body is under its guards.
    pub(crate) braces_terms: Vec<Vec<Sources>>,
    /// Per objective its braces write, in table order: what it reads
    /// ([`AffectClosures::objective_sources`]), in the owner's terms.
    pub(crate) braces_objectives: Vec<Sources>,
    /// Each read a constraint or a term of its braces makes of the owner,
    /// ordered, with the sources, in the owner's terms, that can affect it.
    pub(crate) writer: Vec<(WriterRead, Sources)>,
    /// Those of them a solve of the instance is given
    /// ([`AffectClosures::given_to_solves`]), ordered.
    pub(crate) given_to_solves: Vec<WriterRead>,
}

impl BelowInstance<'_> {
    /// The instance at `steps`, of which the pass sees nothing further: the
    /// sources `whole` reach it whole.
    fn unseen(steps: Vec<PathStep>, whole: Sources) -> Self {
        Self {
            steps,
            declaration: None,
            target: None,
            contents: Contents::Unseen,
            whole,
            inputs: Vec::new(),
            braces: Vec::new(),
            braces_terms: Vec::new(),
            braces_objectives: Vec::new(),
            writer: Vec::new(),
            given_to_solves: Vec::new(),
        }
    }
}

/// What can affect one line of an instance's braces, a verdict of a
/// constraint or a term of an objective.
struct BracesLine {
    /// In the terms of the instance the braces are written for, their reads
    /// of the writer among them.
    own: Sources,
    /// In the writer's terms.
    in_writer: Sources,
}

/// What can affect each line of an instance's braces, in table order.
#[derive(Default)]
struct BracesLines {
    constraints: Vec<(VerdictAt, BracesLine)>,
    /// Per objective, its terms.
    terms: Vec<Vec<BracesLine>>,
}

/// The verdicts of a form's own constraints each of its inputs can affect.
type InputReach = HashMap<Source, Vec<VerdictAt>>;

/// What can affect each thing of each form of each definition a program
/// reaches, settled.
pub(crate) struct AffectClosures<'f, 'd> {
    /// Whether a read of an unknown below passes through the solve that
    /// decides it: the pass of what can affect a thing by any route. The
    /// other pass leaves those edges out, and gives what reads a thing
    /// directly (specification 1, "Reads directly").
    through_solves: bool,
    forms: &'f Forms<'d>,
    /// Each definition's parameters, whatever its form.
    parameters: HashMap<&'d DefinitionName, HashSet<PathName>>,
    /// Each form's own sources, in its table's order.
    own_sources: HashMap<FormKey<'d>, SourceOrder>,
    /// Each form's unknowns, as sources of its own.
    unknowns: HashMap<FormKey<'d>, Sources>,
    closures: HashMap<FormKey<'d>, Closures>,
    /// The closures of a form not yet visited.
    none: Closures,
    /// Each form's [`Self::input_reach`], taken from the
    /// closures as they stood at the start of the latest round. The pass
    /// settles on a round in which nothing grew, so once settled these are
    /// the settled closures' own. A written or made instance reads its
    /// target's from here, so a round builds each target's constraints
    /// once, however many instances it has.
    reaches: HashMap<FormKey<'d>, InputReach>,
}

impl<'f, 'd> AffectClosures<'f, 'd> {
    /// The pass over each of `forms`, iterated until no closure grows;
    /// `through_solves` says whether a read of an unknown below passes
    /// through its solve.
    pub(crate) fn settled(forms: &'f Forms<'d>, through_solves: bool) -> Self {
        let each = forms.each();
        let own_sources: HashMap<_, _> = each
            .iter()
            .map(|&form| (form.key(), own_sources(forms, form)))
            .collect();
        let mut pass = AffectClosures {
            through_solves,
            forms,
            parameters: each
                .iter()
                .map(|form| {
                    let definition = form.definition;
                    let parameters = parameters(definition).into_iter().collect();
                    (&definition.name, parameters)
                })
                .collect(),
            unknowns: each
                .iter()
                .map(|form| {
                    let key = form.key();
                    let unknowns = unknown_sources(form.definition, &own_sources[&key]);
                    (key, unknowns)
                })
                .collect(),
            own_sources,
            closures: HashMap::new(),
            none: Closures::default(),
            reaches: HashMap::new(),
        };
        settle(&mut pass, &each);
        pass
    }

    /// The forms it is settled over.
    pub(crate) fn forms(&self) -> &'f Forms<'d> {
        self.forms
    }

    /// Whether a read of an unknown below passes through the solve that
    /// decides it: false for the closures that give what reads a thing
    /// directly.
    pub(crate) fn follows_solves(&self) -> bool {
        self.through_solves
    }

    fn closures(&self, form: Form<'d>) -> &Closures {
        self.closures.get(&form.key()).unwrap_or(&self.none)
    }

    pub(crate) fn is_parameter(&self, definition: &Definition, name: &PathName) -> bool {
        self.parameters
            .get(&definition.name)
            .is_some_and(|parameters| parameters.contains(name))
    }

    /// Whether `source` is an input of `definition`'s: a parameter, or a
    /// path it is handed.
    pub(crate) fn is_input(&self, definition: &Definition, source: &Source) -> bool {
        match source {
            Source::Member(name) => self.is_parameter(definition, name),
            Source::Handed(path) => self.forms.handed_of(definition).contains(path),
            Source::Auto(_) | Source::Writer(_) => false,
        }
    }
}

impl<'d> Settling for AffectClosures<'_, 'd> {
    type Item = Form<'d>;
    type Closures = Closures;

    /// A round reads its targets' reaches as they stood when it began. The
    /// fixpoint ends on a round in which nothing grew, so the reaches it
    /// read are those of the settled closures.
    fn begin_round(&mut self, order: &[Form<'d>]) {
        self.reaches = self.reaches_of(order);
    }

    /// `form`'s closures, rebuilt from the closures of all. An argument
    /// another replaces is not among what it writes, so what such an
    /// argument reads is in none of them.
    fn closures_of_new(&self, form: Form<'d>) -> Closures {
        let definition = form.definition;
        let frame = Frame::own(form);
        let mut fresh = Closures::default();
        let mut counts: HashMap<PathName, Sources> = HashMap::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(CollectionMember::Count { collection }) = &member.collection {
                    let read = self.units_sources(
                        frame,
                        enclosing.iter().copied().chain(own_units(member)),
                        None,
                        None,
                    );
                    counts.entry(collection.clone()).or_default().extend(read);
                }
            },
        );
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(name) = &member.name {
                    let guards = enclosing
                        .iter()
                        .copied()
                        .chain(member.guard.and_then(|guard| guard.unit));
                    let mut presence = self.units_sources(frame, guards, None, None);
                    presence.extend(counts.get(name).into_iter().flatten().cloned());
                    let mut value = presence.clone();
                    if member.parameter || member.unknown {
                        value.insert(Source::Member(name.clone()));
                    }
                    value.extend(self.units_sources(frame, member.unit, None, None));
                    value.extend(
                        AutosAt::member(name, &member.constructor_autos).constructor_sources(),
                    );
                    if let Some(At::Auto(_)) = &member.at {
                        fresh.everything.insert(placement_source(name));
                    }
                    fresh.members.entry(name.clone()).or_default().extend(value);
                    fresh
                        .presence
                        .entry(name.clone())
                        .or_default()
                        .extend(presence);
                }
                for below in self.forms.written(form, member) {
                    let Some(target) = below.target else {
                        continue;
                    };
                    let braces = Frame::braces(target, form, below.braces);
                    let given = fresh.given.entry(below.key.clone()).or_default();
                    for &argument in &below.arguments {
                        let read = self.argument_sources(frame, braces, &below.key, argument);
                        given
                            .entry(Source::Member(argument.parameter.clone()))
                            .or_default()
                            .extend(read);
                    }
                    for &path in &below.path_arguments {
                        let Some(handed) = path_handed(path) else {
                            continue;
                        };
                        let read = self.path_argument_sources(braces, &below.key, path);
                        given
                            .entry(Source::Handed(handed))
                            .or_default()
                            .extend(read);
                    }
                }
            },
        );
        for path in self.forms.handed_of(definition) {
            let input = match path.below() {
                Some(below) => Source::Handed(below),
                None => Source::Member(path.parameter().clone()),
            };
            fresh
                .given
                .entry(BelowKey::sub(path.first()))
                .or_default()
                .entry(input)
                .or_default()
                .insert(Source::Handed(path.clone()));
        }
        let mut everything = Sources::new();
        for sources in fresh.members.values() {
            everything.extend(sources.iter().cloned());
        }
        for given in fresh.given.values() {
            for sources in given.values() {
                everything.extend(sources.iter().cloned());
            }
        }
        fresh.everything.extend(everything);
        if self.through_solves {
            self.solve_closures(form, &mut fresh);
        }
        fresh
    }

    fn closure_mut(&mut self, form: Form<'d>) -> &mut Closures {
        self.closures.entry(form.key()).or_default()
    }
}

impl<'d> AffectClosures<'_, 'd> {
    /// What can affect the argument `argument`, written by `own`'s instance
    /// for the instance `key` names, in `own`'s terms: a call-form
    /// argument's units stand in `own`, a braces one's in `braces`, each
    /// read of them taken in `own`'s terms; and the `auto`s written in it.
    fn argument_sources(
        &self,
        own: Frame<'d>,
        braces: Frame<'d>,
        key: &BelowKey,
        argument: &Argument,
    ) -> Sources {
        let mut sources = self.argument_units_sources(own, braces, key, argument);
        let autos = AutosAt::argument(key, argument);
        sources.extend(autos.constructor_sources());
        if argument.unknown {
            sources.insert(autos.whole());
        }
        sources
    }

    /// What can affect the argument `path`, written by path in the braces of
    /// the instance `key` names, in the writer's terms: its units, standing
    /// in `braces`, and the `auto`s written in it, the whole one a claim at
    /// its path site.
    fn path_argument_sources(
        &self,
        braces: Frame<'d>,
        key: &BelowKey,
        path: &PathArgument,
    ) -> Sources {
        let mut sources =
            self.units_sources(braces, argument_units(&path.argument), None, Some(key));
        let autos = AutosAt::path(key, path);
        sources.extend(autos.constructor_sources());
        if path.argument.unknown {
            sources.insert(autos.whole());
        }
        sources
    }

    /// What can affect what the units of `argument` read, in `own`'s terms.
    fn argument_units_sources(
        &self,
        own: Frame<'d>,
        braces: Frame<'d>,
        key: &BelowKey,
        argument: &Argument,
    ) -> Sources {
        match argument.written {
            ArgumentScope::Call => self.units_sources(own, argument_units(argument), None, None),
            ArgumentScope::Braces => {
                self.units_sources(braces, argument_units(argument), None, Some(key))
            }
        }
    }

    /// `read`, in the terms of an instance of `target` that `owner` writes
    /// at `key`, and of `owner` as the writer of its braces, in `owner`'s
    /// terms: a read of the writer is what affects what it reads
    /// ([`Self::writer_sources`]), and an input of `target`, a parameter or a
    /// handed path, what affects what is given for it. An
    /// unknown of `target` is followed through the solve that decides it,
    /// in the pass that follows solves: to its group's inputs, and to what
    /// the braces written at `key` give that solve. The sources of
    /// `target`'s own are its own, and are dropped.
    pub(crate) fn lifted(
        &self,
        owner: Form<'d>,
        target: Form<'d>,
        key: &BelowKey,
        read: &Sources,
    ) -> Sources {
        let read = self.through_solves(target, read);
        let closures = self.closures(owner);
        let given = closures.given.get(key);
        let braces_given = closures
            .braces_given
            .get(key)
            .filter(|_| self.through_solves);
        let mut lifted = Sources::new();
        for source in &read {
            match source {
                Source::Writer(read) => lifted.extend(self.writer_sources(owner, read)),
                _ if self.is_input(target.definition, source) => {
                    lifted.extend(
                        given
                            .and_then(|given| given.get(source))
                            .into_iter()
                            .flatten()
                            .cloned(),
                    );
                }
                Source::Member(_) | Source::Auto(_) | Source::Handed(_) => {}
            }
            if let Some(found) = braces_given.and_then(|given| given.get(source)) {
                lifted.extend(found.iter().cloned());
            }
        }
        lifted
    }

    /// What can affect what braces that an instance of `writer` writes read
    /// of it as `read`, in its terms: what can affect the cell it reads, or,
    /// of a structure value, the member it takes of it. It is what the line
    /// itself reads in the writer's terms ([`BracesLine::in_writer`]): were it
    /// more, an unknown would reach the line through the instance's inputs and
    /// not be tied by it, and two solves would each wait on the other.
    pub(crate) fn writer_sources(&self, writer: Form<'d>, read: &WriterRead) -> Sources {
        self.classified(writer, &read.steps(), false)
    }

    /// What can affect the named member `name` of `form`: its value
    /// and whether it is present; a sub's or a collection's, whether it
    /// exists and its count.
    ///
    /// # Panics
    ///
    /// If the settled closures hold no value closure for `name`: every
    /// named member of a definition the pass settled has one, since
    /// `closures_of_new` walks the same table, so its absence is a defect
    /// of the pass, and an empty set would answer that nothing can affect
    /// the member. An absent presence closure is an unguarded, uncounted
    /// member, which nothing but its value can make absent.
    pub(crate) fn member_sources(&self, form: Form<'d>, name: &PathName) -> Sources {
        let closures = self.closures(form);
        let mut sources = closures.members.get(name).cloned().unwrap_or_else(|| {
            panic!(
                "the settled closures of `{:?}` hold no closure for its member `{}`: every \
                 named member of a settled definition has one",
                form.definition.name,
                name.as_str()
            )
        });
        sources.extend(closures.presence.get(name).into_iter().flatten().cloned());
        sources
    }

    /// What can affect whether an element of the list collection `name` of
    /// `form` exists, whichever index is read: the collection's
    /// presence and its count.
    pub(crate) fn element_sources(&self, form: Form<'d>, name: &PathName) -> Sources {
        self.closures(form)
            .presence
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    /// `read`, in `target`'s terms, with each unknown of `target` it holds
    /// followed through the solve that decides it, in the pass that follows
    /// solves.
    pub(crate) fn through_solves(&self, target: Form<'d>, read: &Sources) -> Sources {
        let mut expanded = read.clone();
        if self.through_solves {
            let solved = &self.closures(target).solved;
            for source in read {
                expanded.extend(solved.get(source).into_iter().flatten().cloned());
            }
        }
        expanded
    }

    /// `verdict`, of `target`'s own constraints, with what can affect it
    /// followed as [`Self::through_solves`] follows it.
    pub(crate) fn verdict_through_solves(
        &self,
        target: Form<'d>,
        verdict: &VerdictSources,
    ) -> VerdictSources {
        VerdictSources {
            at: verdict.at.clone(),
            sources: self.through_solves(target, &verdict.sources),
        }
    }

    /// What can affect the units `units`, standing in `frame`; `autos` names
    /// the constructor `auto`s they read. With `lift`, the units are a
    /// braces' written at `lift` and the sources are in the writer's terms.
    pub(crate) fn units_sources(
        &self,
        frame: Frame<'d>,
        units: impl IntoIterator<Item = UnitId>,
        autos: Option<&AutosAt<'_>>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let mut sources = Sources::new();
        let mut lets = HashSet::new();
        for unit in units {
            sources.extend(self.unit_sources(frame, unit, autos, &mut lets, lift));
        }
        sources
    }

    /// What can affect the unit `unit`, standing in `frame`. `lets` holds
    /// the braces `let`s already read, so a ring of them ends.
    fn unit_sources(
        &self,
        frame: Frame<'d>,
        unit: UnitId,
        autos: Option<&AutosAt<'_>>,
        lets: &mut HashSet<PathName>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let unit = frame.units.get(unit);
        let mut sources = Sources::new();
        for reference in unit
            .references
            .iter()
            .filter(|reference| unit.reads(&reference.id))
        {
            sources.extend(self.reference_sources(
                frame,
                unit,
                &unit.tree,
                reference,
                How { autos, lift },
                lets,
            ));
        }
        sources
    }

    /// What can affect the part `tree` of `unit`'s tree, standing in
    /// `frame`.
    pub(crate) fn tree_sources(
        &self,
        frame: Frame<'d>,
        unit: &Unit,
        tree: &CompiledExpr,
        autos: Option<&AutosAt<'_>>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let mut sources = Sources::new();
        let mut lets = HashSet::new();
        for id in references_in(tree) {
            if let Some(reference) = unit.references.get(id)
                && unit.reads(id)
            {
                sources.extend(self.reference_sources(
                    frame,
                    unit,
                    tree,
                    reference,
                    How { autos, lift },
                    &mut lets,
                ));
            }
        }
        sources
    }

    /// What can affect what `unit`, standing in `frame`, reads as
    /// `reference` in `tree`, its tree or a part of it: a structure value
    /// read only through member reads is read at those members. With
    /// `lift`, in the writer's terms: a read of the writer is taken there
    /// whole path and all, and a read of the instance is lifted.
    fn reference_sources(
        &self,
        frame: Frame<'d>,
        unit: &Unit,
        tree: &CompiledExpr,
        reference: &Reference,
        how: How<'_>,
        lets: &mut HashSet<PathName>,
    ) -> Sources {
        let How { autos, lift } = how;
        let whole = matches!(reference.read, ReferenceRead::Query(_));
        match (
            &reference.read,
            &reference.root,
            reference.steps.split_first(),
        ) {
            (ReferenceRead::ArgumentUnknown { .. }, _, _) => autos
                .and_then(|autos| autos.of_reference(unit, reference))
                .into_iter()
                .collect(),
            (_, ReferenceRoot::Instance, Some((PathStep::Braces, rest))) => {
                self.braces_let_sources(frame, rest, lets, lift)
            }
            (_, ReferenceRoot::Instance, _) => {
                let read = self.instance_sources(frame.instance, tree, reference, whole);
                self.in_terms(frame, lift, &read)
            }
            (_, ReferenceRoot::Writer, _) => match (frame.writer, lift) {
                (Some(writer), Some(_)) => self.instance_sources(writer, tree, reference, whole),
                (Some(writer), None) => read_steps(tree, reference)
                    .iter()
                    .flat_map(|steps| self.read_of_writer(frame, writer, steps, whole))
                    .collect(),
                (None, _) => Sources::new(),
            },
            (_, ReferenceRoot::Element, _) => match frame.element {
                Some(entry) => {
                    let of_entry = Reference {
                        root: match entry.root {
                            CollectionRoot::Instance => ReferenceRoot::Instance,
                            CollectionRoot::Writer => ReferenceRoot::Writer,
                        },
                        steps: entry
                            .steps()
                            .into_iter()
                            .chain(reference.steps.iter().cloned())
                            .collect(),
                        ..reference.clone()
                    };
                    self.reference_sources(frame, unit, tree, &of_entry, how, lets)
                }
                None => Sources::new(),
            },
            (_, ReferenceRoot::Subject(_), _) => Sources::new(),
        }
    }

    /// What can affect what `reference`, of `tree`, reads of an instance of
    /// `form` by the reference's steps, in its terms.
    fn instance_sources(
        &self,
        form: Form<'d>,
        tree: &CompiledExpr,
        reference: &Reference,
        whole: bool,
    ) -> Sources {
        if whole {
            return self.classified(form, &reference.steps, true);
        }
        read_steps(tree, reference)
            .iter()
            .flat_map(|steps| self.classified(form, steps, false))
            .collect()
    }

    /// `read`, in the terms of `frame`'s instance, in the writer's terms
    /// where `lift` names the braces' place.
    fn in_terms(&self, frame: Frame<'d>, lift: Option<&BelowKey>, read: &Sources) -> Sources {
        match (lift, frame.writer) {
            (Some(key), Some(writer)) => self.lifted(writer, frame.instance, key, read),
            _ => read.clone(),
        }
    }

    /// What can affect the `let` the steps `steps` name, of the braces of
    /// `frame`.
    fn braces_let_sources(
        &self,
        frame: Frame<'d>,
        steps: &[PathStep],
        lets: &mut HashSet<PathName>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let (Some(PathStep::Member(name)), Some(braces)) = (steps.first(), frame.braces) else {
            return Sources::new();
        };
        if !lets.insert(name.clone()) {
            return Sources::new();
        }
        let mut sources = Sources::new();
        for member in named(braces, name) {
            for unit in own_units(member) {
                sources.extend(self.unit_sources(frame, unit, None, lets, lift));
            }
        }
        sources
    }

    /// What can affect the cell the steps `steps` reach from an instance of
    /// `form`, in its terms: a sub's or a collection's own, whether it exists
    /// and its count; at `/as-value`, what the value of the instance, or of
    /// each entry of the collection, holds. With `whole`, everything inside
    /// what they reach, a structural query's; a structure value is then taken
    /// whole.
    pub(crate) fn classified(&self, form: Form<'d>, steps: &[PathStep], whole: bool) -> Sources {
        let closures = self.closures(form);
        let (name, rest) = match steps.split_first() {
            Some((PathStep::Member(name) | PathStep::Count(name), rest)) => (name, rest),
            Some((PathStep::AsValue, _)) => {
                return self.value_sources(form, self.forms.handed_of(form.definition));
            }
            _ => return closures.everything.clone(),
        };
        let Some(value) = closures.members.get(name) else {
            return closures.everything.clone();
        };
        let counted = !matches!(steps.first(), Some(PathStep::Member(_)));
        if counted || (rest.is_empty() && !whole) {
            return value.clone();
        }
        let mut sources = if rest.is_empty() {
            value.clone()
        } else {
            closures.presence.get(name).cloned().unwrap_or_default()
        };
        for member in named(&form.definition.members, name) {
            match self.member_read(form, member, rest, whole) {
                Some(read) => sources.extend(read),
                None => sources.extend(value.iter().cloned()),
            }
        }
        sources
    }

    /// What can affect the steps `rest` into what the member `member` of
    /// `form` holds, in `form`'s terms: into the instances it writes, each
    /// in the form it takes, or into the structure value it is, member by
    /// member; `None` where the pass cannot see into it, whose reader then
    /// reads the member whole.
    fn member_read(
        &self,
        form: Form<'d>,
        member: &'d Member,
        rest: &[PathStep],
        whole: bool,
    ) -> Option<Sources> {
        let written = readable_below(self.forms, form, member);
        if let Some(first) = written.first() {
            // Every entry is of the member's one definition.
            first.target?;
            let (key, rest) = entry_read(rest);
            let mut inner: HashMap<FormKey<'d>, Sources> = HashMap::new();
            let mut sources = Sources::new();
            if rest.is_empty() && !whole {
                return Some(sources);
            }
            for below in written.iter().filter(|below| below.key.read_by(key)) {
                let target = below.target?;
                let value;
                let read = if let [PathStep::AsValue] = rest {
                    value = self.value_sources(target, self.handed_to(form, &below.key));
                    &value
                } else {
                    inner
                        .entry(target.key())
                        .or_insert_with(|| self.classified(target, rest, whole))
                };
                sources.extend(self.lifted(form, target, &below.key, read));
            }
            return Some(sources);
        }
        if member.kind == MemberKind::Collection {
            return Some(Sources::new());
        }
        if member.parameter || whole || !matches!(rest.first(), Some(PathStep::Member(_))) {
            return None;
        }
        let name = member.name.as_ref()?;
        let unit = form.definition.units.get(member.unit?);
        let made = made_value(unit)?;
        let target = self.forms.made(&made.definition)?;
        let inner = self.through_solves(target, &self.classified(target, rest, false));
        let autos = AutosAt::member(name, &member.constructor_autos);
        let frame = Frame::own(form);
        let mut sources = Sources::new();
        for (parameter, given) in &made.arguments {
            if self.is_parameter(target.definition, parameter)
                && inner.contains(&Source::Member(parameter.clone()))
            {
                for tree in given {
                    sources.extend(self.tree_sources(frame, unit, tree, Some(&autos), None));
                }
            }
        }
        Some(sources)
    }

    /// What can affect an instance of `form` that is handed the paths
    /// `handed`, read as a value, in its terms: what can affect each of its
    /// parameters and what it is handed, which the value carries (`as-value`,
    /// docs/prds/instances-on-the-core.md 5.4), and nothing else of it. The
    /// value carries what is handed only where the subs on the path are there,
    /// so what can affect whether they are counts too.
    fn value_sources<'p>(
        &self,
        form: Form<'d>,
        handed: impl IntoIterator<Item = &'p HandedPath>,
    ) -> Sources {
        let members = &self.closures(form).members;
        let parameters = self.parameters.get(&form.definition.name);
        let mut sources: Sources = parameters
            .into_iter()
            .flatten()
            .filter_map(|parameter| members.get(parameter))
            .flatten()
            .cloned()
            .collect();
        for path in handed {
            let through: Vec<PathStep> = path
                .through()
                .iter()
                .cloned()
                .map(PathStep::Member)
                .collect();
            sources.extend(self.classified(form, &through, false));
            sources.insert(Source::Handed(path.clone()));
        }
        sources
    }

    /// The paths the instance `form` writes at `key` is handed: those written
    /// for it there, and those that go on into it of what `form` may itself be
    /// handed, which no form tells of one instance.
    fn handed_to(&self, form: Form<'d>, key: &BelowKey) -> impl Iterator<Item = &HandedPath> {
        let given = self.closures(form).given.get(key);
        given
            .into_iter()
            .flat_map(HashMap::keys)
            .filter_map(|input| match input {
                Source::Handed(path) => Some(path),
                _ => None,
            })
    }

    /// Each input of `definition`, as a source of its own: its parameters
    /// and the paths it is handed.
    fn every_input(&self, definition: &Definition) -> Sources {
        self.parameters
            .get(&definition.name)
            .into_iter()
            .flatten()
            .map(|parameter| Source::Member(parameter.clone()))
            .chain(
                self.forms
                    .handed_of(definition)
                    .iter()
                    .cloned()
                    .map(Source::Handed),
            )
            .collect()
    }

    /// What can affect each constraint of `table`, in `frame`, in the
    /// instance's numbering; with `lift`, in the writer's terms.
    pub(crate) fn table_constraints(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        lift: Option<&BelowKey>,
    ) -> Vec<ConstraintSources> {
        let mut constraints = Vec::new();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.kind.gives_verdict() {
                constraints.push(self.constraint_sources(frame, member, enclosing, lift));
            }
        });
        constraints
    }

    /// What can affect each verdict of the constraints of `table`, in `frame`,
    /// ascending; with `lift`, in the writer's terms.
    pub(crate) fn table_verdicts(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        lift: Option<&BelowKey>,
    ) -> Vec<VerdictSources> {
        (0u64..)
            .zip(self.table_constraints(frame, table, lift))
            .flat_map(|(number, constraint)| constraint.verdicts(number))
            .collect()
    }

    /// What can affect each term of each objective of `table`, in `frame`,
    /// by objective in table order, its expressions looked through `let`s in `term_frame`;
    /// with `lift`, in the writer's terms.
    pub(crate) fn table_terms(
        &self,
        frame: Frame<'d>,
        term_frame: LetFrame<'d>,
        table: &'d MemberTable,
        lift: Option<&BelowKey>,
    ) -> Vec<Vec<Sources>> {
        let mut found = Vec::new();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.objective.is_some() {
                let terms = self.objective_terms(frame, term_frame, member, enclosing, lift);
                found.push(terms.into_iter().map(|(_, sources)| sources).collect());
            }
        });
        found
    }

    /// What each objective of `table`, in `frame`, reads
    /// ([`Self::objective_sources`]), in table order.
    pub(crate) fn table_objectives(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        lift: Option<&BelowKey>,
    ) -> Vec<Sources> {
        let mut found = Vec::new();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.objective.is_some() {
                found.push(self.objective_sources(frame, member, enclosing, lift));
            }
        });
        found
    }

    /// What the objective `member`, written in `frame` under the guards
    /// `enclosing`, reads, whole: its guards and its expression; every source
    /// of the table where it has no unit. Over the closures that leave out the
    /// edges through a solve, these are the sources it reads directly. With
    /// `lift`, in the writer's terms.
    pub(crate) fn objective_sources(
        &self,
        frame: Frame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&BelowKey>,
    ) -> Sources {
        let units = enclosing.iter().copied().chain(own_units(member));
        let mut read = self.units_sources(frame, units, None, lift);
        if member.unit.is_none() {
            read.extend(self.everything(frame, lift));
        }
        read
    }

    /// What can affect each line of the braces `form` writes for `below`;
    /// none where it writes no braces, or the pass does not know the
    /// definition of the instance.
    fn braces_lines(&self, form: Form<'d>, below: &WrittenBelow<'d>) -> BracesLines {
        let (Some(target), Some(table)) = (below.target, below.braces) else {
            return BracesLines::default();
        };
        let frame = Frame::braces(target, form, Some(table));
        let term_frame = LetFrame::braces(target.definition, table, form.definition);
        let in_both = |(own, in_writer)| BracesLine { own, in_writer };
        let lift = Some(&below.key);
        let verdicts = |lift| self.table_verdicts(frame, table, lift);
        let terms = |lift| self.table_terms(frame, term_frame, table, lift);
        BracesLines {
            // The same verdicts in the same order in either's terms.
            constraints: verdicts(None)
                .into_iter()
                .zip(verdicts(lift))
                .map(|(own, in_writer)| (own.at, in_both((own.sources, in_writer.sources))))
                .collect(),
            terms: terms(None)
                .into_iter()
                .zip(terms(lift))
                .map(|(own, in_writer)| own.into_iter().zip(in_writer).map(in_both).collect())
                .collect(),
        }
    }

    /// Each read of `form` a constraint or an objective of the braces it writes
    /// for `below` makes, ordered, with what can affect it in `form`'s terms. A
    /// read that comes back to that instance is not among them.
    pub(crate) fn braces_reads(
        &self,
        form: Form<'d>,
        below: &WrittenBelow<'d>,
    ) -> Vec<(WriterRead, Sources)> {
        self.reads_of(form, &self.braces_lines(form, below))
    }

    /// [`Self::braces_reads`] of the braces whose lines are `lines`.
    fn reads_of(&self, form: Form<'d>, lines: &BracesLines) -> Vec<(WriterRead, Sources)> {
        let constraints = lines.constraints.iter().map(|(_, line)| line);
        writer_reads(
            constraints
                .chain(lines.terms.iter().flatten())
                .map(|line| &line.own),
        )
        .into_iter()
        .map(|read| {
            let sources = self.writer_sources(form, &read);
            (read, sources)
        })
        .collect()
    }

    /// What can affect the constraint `member`, written in `frame` under the
    /// guards `enclosing`: its guards, its expression, an applied
    /// definition's arguments, and what a forall block ranges over; every
    /// source of the table where it has no unit; and, of a block over a keyed
    /// collection, what its expression reads at each entry too. With `lift`,
    /// in the writer's terms.
    fn constraint_sources(
        &self,
        frame: Frame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&BelowKey>,
    ) -> ConstraintSources {
        let over = match &member.collection {
            Some(CollectionMember::Forall { over }) => over.as_ref(),
            _ => None,
        };
        let units = || own_units(member).chain(member.arguments.iter().flat_map(argument_units));
        let all_units = enclosing.iter().copied().chain(units());
        let mut sources = self.units_sources(frame, all_units, None, lift);
        match over {
            Some(ForallOver::Values(unit)) => {
                sources.extend(self.units_sources(frame, [*unit], None, lift));
            }
            Some(ForallOver::Collection { root, steps }) => match (root, frame.writer) {
                (CollectionRoot::Instance, _) => {
                    let read = self.classified(frame.instance, steps, false);
                    sources.extend(self.in_terms(frame, lift, &read));
                }
                (CollectionRoot::Writer, Some(writer)) => {
                    sources.extend(match lift {
                        Some(_) => self.classified(writer, steps, false),
                        None => self.read_of_writer(frame, writer, steps, false),
                    });
                }
                (CollectionRoot::Writer, None) => {}
            },
            None => {}
        }
        if member.kind == MemberKind::Constraint && member.unit.is_none() && !member.rejected {
            sources.extend(self.everything(frame, lift));
        }
        let at_entries = over
            .into_iter()
            .flat_map(|over| entries_ranged_over(frame, over))
            .map(|entry| {
                let at_entry = Frame {
                    element: Some(entry),
                    ..frame
                };
                let mut read = self.units_sources(at_entry, units(), None, lift);
                read.extend(sources.iter().cloned());
                (entry.key.clone(), read)
            })
            .collect();
        ConstraintSources {
            at_no_element: sources,
            at_entries,
        }
    }

    /// What braces, standing in `frame`, read of `writer`, which wrote them, by
    /// the steps `steps`, or, with `whole`, everything inside what they reach,
    /// as sources of the braces' table ([`braces_read`]): a read that comes
    /// back to the instance they are written for is what affects that
    /// instance's own member.
    fn read_of_writer(
        &self,
        frame: Frame<'d>,
        writer: Form<'d>,
        steps: &[PathStep],
        whole: bool,
    ) -> Sources {
        braces_read(self.forms, writer, frame.braces, steps, whole)
            .into_iter()
            .flat_map(|read| match read {
                BracesRead::Writer(read) => Sources::from([Source::Writer(read)]),
                BracesRead::Itself(steps) => self.classified(frame.instance, &steps, whole),
            })
            .collect()
    }

    /// [`Self::input_reach`] of each of `order`.
    fn reaches_of(&self, order: &[Form<'d>]) -> HashMap<FormKey<'d>, InputReach> {
        order
            .iter()
            .map(|&form| (form.key(), self.input_reach(form)))
            .collect()
    }

    /// [`Self::input_reach`] of `form`, as last refreshed; built afresh for a
    /// form the pass did not reach.
    fn reach_of(&self, form: Form<'d>) -> Cow<'_, InputReach> {
        match self.reaches.get(&form.key()) {
            Some(reach) => Cow::Borrowed(reach),
            None => Cow::Owned(self.input_reach(form)),
        }
    }

    /// The verdicts of `form`'s own constraints each of its inputs, a parameter
    /// or a handed path, can affect: by reading it, or, in the pass that follows
    /// solves, by reading an unknown of the instance whose solve it is
    /// given.
    fn input_reach(&self, form: Form<'d>) -> InputReach {
        let verdicts: Vec<VerdictSources> = self
            .table_verdicts(Frame::own(form), &form.definition.members, None)
            .into_iter()
            .map(|verdict| self.verdict_through_solves(form, &verdict))
            .collect();
        self.every_input(form.definition)
            .into_iter()
            .map(|input| {
                let reach = verdicts_holding(&verdicts, &input);
                (input, reach)
            })
            .collect()
    }

    /// The instances one level below `form`'s own table, in table order, as
    /// its sources reach them.
    pub(crate) fn below_instances(&self, form: Form<'d>) -> Vec<BelowInstance<'d>> {
        let frame = Frame::own(form);
        let closures = self.closures(form);
        let mut found = Vec::new();
        let mut declared: HashMap<&BelowKey, usize> = HashMap::new();
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                let presence = match member.name.as_ref() {
                    Some(name) => closures.presence.get(name).cloned().unwrap_or_default(),
                    None => {
                        let guards = enclosing
                            .iter()
                            .copied()
                            .chain(member.guard.and_then(|guard| guard.unit));
                        self.units_sources(frame, guards, None, None)
                    }
                };
                for below in self.forms.written(form, member) {
                    let before = declared.entry(&below.key).or_default();
                    found.push(BelowInstance {
                        declaration: Some(*before),
                        ..self.written_instance(form, below, &presence)
                    });
                    *before += 1;
                }
                if let (Some(name), Some(unit)) = (&member.name, member.unit)
                    && !member.kind.gives_verdict()
                {
                    found.extend(self.made_instances(form, member, name, unit, &presence));
                }
                if let (Some(CollectionMember::List), Some(name)) =
                    (&member.collection, &member.name)
                {
                    let element = self.forms.written_definition(&member.declared_type);
                    found.push(BelowInstance {
                        contents: Contents::listed(
                            element.map(|definition| self.forms.plain(definition)),
                        ),
                        ..BelowInstance::unseen(
                            vec![PathStep::Member(name.clone())],
                            closures.members.get(name).cloned().unwrap_or_default(),
                        )
                    });
                }
            },
        );
        found
    }

    /// The instance `below` of `form`'s, present under `presence`, whichever
    /// of its declarations it is.
    fn written_instance(
        &self,
        form: Form<'d>,
        below: &WrittenBelow<'d>,
        presence: &Sources,
    ) -> BelowInstance<'d> {
        let given = self.closures(form).given.get(&below.key);
        let steps = below.key.steps();
        let Some(target) = below.target else {
            let mut whole = presence.clone();
            for sources in given.into_iter().flat_map(HashMap::values) {
                whole.extend(sources.iter().cloned());
            }
            return BelowInstance::unseen(steps, whole);
        };
        let reach = self.reach_of(target);
        let inputs = given
            .into_iter()
            .flatten()
            .map(|(input, sources)| {
                let constraints = reach.get(input).cloned().unwrap_or_default();
                (input.clone(), sources.clone(), constraints)
            })
            .collect();
        let braces_objectives = below.braces.map_or_else(Vec::new, |table| {
            let frame = Frame::braces(target, form, Some(table));
            self.table_objectives(frame, table, Some(&below.key))
        });
        let lines = self.braces_lines(form, below);
        let writer = self.reads_of(form, &lines);
        let given_to_solves = self.given_to_solves(target, &lines);
        let BracesLines { constraints, terms } = lines;
        // As a term of the table's own is under its guards.
        let present = |term: BracesLine| {
            let mut term = term.in_writer;
            term.extend(presence.iter().cloned());
            term
        };
        BelowInstance {
            steps,
            declaration: None,
            target: Some(target),
            contents: Contents::written(self.forms, form, below),
            whole: presence.clone(),
            inputs,
            braces: constraints
                .into_iter()
                .map(|(at, line)| VerdictSources {
                    at,
                    sources: line.in_writer,
                })
                .collect(),
            braces_terms: terms
                .into_iter()
                .map(|terms| terms.into_iter().map(present).collect())
                .collect(),
            braces_objectives,
            writer,
            given_to_solves,
        }
    }

    /// What the solves of an instance of `target` are given of the instance
    /// that wrote its braces, whose lines are `lines`: each read a constraint
    /// makes, which counts for an unknown of the instance or, counting for
    /// none, is given to each of its solves; and each read a term of an
    /// objective makes that reads an unknown of it too. None where it has no
    /// unknown, and so no solve.
    fn given_to_solves(&self, target: Form<'d>, lines: &BracesLines) -> Vec<WriterRead> {
        let unknowns = self.unknowns_of(target);
        if unknowns.is_empty() {
            return Vec::new();
        }
        let terms = lines
            .terms
            .iter()
            .flatten()
            .filter(|line| !line.own.is_disjoint(unknowns));
        let constraints = lines.constraints.iter().map(|(_, line)| line);
        writer_reads(constraints.chain(terms).map(|line| &line.own))
    }

    /// The instances the unit `unit` of `form`'s member `member`,
    /// called `name`, makes: the one it is, member by member, where the pass
    /// sees the constructor call; each other site whole; and where it sees
    /// none, every instance at or below the member whole.
    fn made_instances(
        &self,
        form: Form<'d>,
        member: &'d Member,
        name: &PathName,
        unit: UnitId,
        presence: &Sources,
    ) -> Vec<BelowInstance<'d>> {
        let frame = Frame::own(form);
        let unit = form.definition.units.get(unit);
        let made = (!member.parameter)
            .then(|| made_value(unit))
            .flatten()
            .and_then(|made| Some((self.forms.made(&made.definition)?, made)));
        let autos = AutosAt::member(name, &member.constructor_autos);
        let Some((target, made)) = made else {
            if !unit.may_make_instances() {
                return Vec::new();
            }
            let mut whole = presence.clone();
            whole.extend(self.unit_sources(
                frame,
                unit_id(member),
                Some(&autos),
                &mut HashSet::new(),
                None,
            ));
            let steps = vec![PathStep::Member(name.clone())];
            return vec![BelowInstance {
                contents: Contents::of_unseen_value(unit),
                ..BelowInstance::unseen(steps, whole)
            }];
        };
        let reach = self.reach_of(target);
        let inputs = made
            .arguments
            .iter()
            .map(|(parameter, given)| {
                let mut sources = Sources::new();
                for tree in given {
                    sources.extend(self.tree_sources(frame, unit, tree, Some(&autos), None));
                }
                let input = Source::Member(parameter.clone());
                let constraints = reach.get(&input).cloned().unwrap_or_default();
                (input, sources, constraints)
            })
            .collect();
        let mut found = vec![BelowInstance {
            steps: vec![
                PathStep::Member(name.clone()),
                PathStep::Made(made.chain.clone()),
            ],
            declaration: None,
            target: Some(target),
            contents: Contents::made(target, unit),
            whole: presence.clone(),
            inputs,
            braces: Vec::new(),
            braces_terms: Vec::new(),
            braces_objectives: Vec::new(),
            writer: Vec::new(),
            given_to_solves: Vec::new(),
        }];
        let others: Vec<_> = unit
            .sites
            .iter()
            .filter_map(|site| site.chain.clone())
            .filter(|chain| chain != &made.chain)
            .collect();
        if !others.is_empty() {
            let mut whole = presence.clone();
            whole.extend(self.unit_sources(
                frame,
                unit_id(member),
                Some(&autos),
                &mut HashSet::new(),
                None,
            ));
            found.extend(others.into_iter().map(|chain| {
                let steps = vec![PathStep::Member(name.clone()), PathStep::Made(chain)];
                BelowInstance::unseen(steps, whole.clone())
            }));
        }
        found
    }

    /// Adds to `fresh` what the links of `form` say of its unknowns' solves
    /// and its inputs' ties, and what the braces it writes give the solves of
    /// the instances below them.
    fn solve_closures(&self, form: Form<'d>, fresh: &mut Closures) {
        let unknowns = self.unknowns_of(form);
        for group in link_groups(self.links(form)) {
            for source in group.iter().filter(|source| unknowns.contains(*source)) {
                fresh
                    .solved
                    .entry(source.clone())
                    .or_default()
                    .extend(group.iter().cloned());
            }
            let inputs: HashSet<Source> = group
                .iter()
                .filter(|source| self.is_input(form.definition, source))
                .cloned()
                .collect();
            for input in &inputs {
                fresh
                    .tied
                    .entry(input.clone())
                    .or_default()
                    .extend(inputs.iter().cloned());
            }
        }
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, _| {
                for below in self.forms.written(form, member) {
                    let (Some(target), Some(_)) = (below.target, below.braces) else {
                        continue;
                    };
                    let unknowns = self.unknowns_of(target);
                    let given = fresh.braces_given.entry(below.key.clone()).or_default();
                    let BracesLines { constraints, terms } = self.braces_lines(form, below);
                    let constraints = constraints.into_iter().map(|(_, line)| line);
                    for line in constraints.chain(terms.into_iter().flatten()) {
                        for unknown in line.own.iter().filter(|source| unknowns.contains(*source)) {
                            given
                                .entry(unknown.clone())
                                .or_default()
                                .extend(line.in_writer.iter().cloned());
                        }
                    }
                }
            },
        );
    }

    /// `form`'s own sources, in its table's order: [`own_sources`], built
    /// once.
    ///
    /// # Panics
    ///
    /// If `form` is not one the pass settles.
    pub(crate) fn own_sources_of(&self, form: Form<'d>) -> &SourceOrder {
        self.own_sources.get(&form.key()).unwrap_or_else(|| {
            panic!(
                "the pass holds no own sources for `{:?}`: every form it settles has them listed",
                form.key()
            )
        })
    }

    /// `form`'s unknowns.
    ///
    /// # Panics
    ///
    /// If `form` is not one the pass settles.
    pub(crate) fn unknowns_of(&self, form: Form<'d>) -> &Sources {
        self.unknowns.get(&form.key()).unwrap_or_else(|| {
            panic!(
                "the pass holds no unknowns for `{:?}`: every form it settles has them listed",
                form.key()
            )
        })
    }

    /// The source sets of `form`'s links, in its terms: each verdict of its own
    /// constraints, its objective terms, and each link one level below.
    fn links(&self, form: Form<'d>) -> Vec<Sources> {
        let definition = form.definition;
        let frame = Frame::own(form);
        let verdicts = self.table_verdicts(frame, &definition.members, None);
        let mut links: Vec<Sources> = verdicts.into_iter().map(|own| own.sources).collect();
        let terms = self.table_terms(frame, LetFrame::own(definition), &definition.members, None);
        links.extend(terms.into_iter().flatten());
        for below in self.below_instances(form) {
            let Some(target) = below.target else {
                let mut whole = below.whole;
                for (_, sources, _) in below.inputs {
                    whole.extend(sources);
                }
                for verdict in below.braces {
                    whole.extend(verdict.sources);
                }
                links.push(whole);
                continue;
            };
            links.push(below.whole.clone());
            for class in self.classes(target) {
                let mut link = below.whole.clone();
                for (input, sources, _) in &below.inputs {
                    if class.contains(input) {
                        link.extend(sources.iter().cloned());
                    }
                }
                links.push(link);
            }
            for verdict in below.braces {
                let mut link = verdict.sources;
                link.extend(below.whole.iter().cloned());
                links.push(link);
            }
            links.extend(below.braces_terms.into_iter().flatten());
        }
        links
    }

    /// The tie classes of `form`'s inputs, one-member classes
    /// included: each input, a parameter or a handed path, some link inside
    /// can be affected by, with those it shares a group with.
    pub(crate) fn classes(&self, form: Form<'d>) -> Vec<HashSet<Source>> {
        link_groups(self.closures(form).tied.values().cloned())
    }

    /// The terms of the objective `member`, written in `frame` under the
    /// guards `enclosing`, each with what can affect it: its place, its
    /// constant factors, and the guards it is under. A factor is constant
    /// when no unknown of the frame's instance can affect it, judged on the
    /// plain forms, so that every form of a definition has the same terms:
    /// a search builds a unit for each and matches them by their position
    /// (`crate::search_units`). A split made coarser so only ties more. With
    /// `lift`, the sources are in the writer's terms.
    pub(crate) fn objective_terms(
        &self,
        frame: Frame<'d>,
        term_frame: LetFrame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&BelowKey>,
    ) -> Vec<(Term, Sources)> {
        let Some(unit) = member.unit else {
            return Vec::new();
        };
        let guards = self.units_sources(
            frame,
            enclosing
                .iter()
                .copied()
                .chain(member.guard.and_then(|guard| guard.unit)),
            None,
            lift,
        );
        let plain = Frame {
            instance: self.forms.plain(frame.instance.definition),
            writer: frame
                .writer
                .map(|writer| self.forms.plain(writer.definition)),
            ..frame
        };
        let unknowns = self.unknowns_of(plain.instance);
        let constant = |at: &Located| {
            self.located_sources(plain, term_frame, at, None)
                .is_disjoint(unknowns)
        };
        objective_terms::terms(unit, term_frame, &constant)
            .into_iter()
            .map(|term| {
                let mut sources = guards.clone();
                sources.extend(self.located_sources(frame, term_frame, &term.at, lift));
                for factor in &term.factors {
                    sources.extend(self.located_sources(frame, term_frame, &factor.at, lift));
                }
                (term, sources)
            })
            .collect()
    }

    /// What can affect the subexpression `at`, located in `term_frame`,
    /// in the terms of `frame`, or of its writer with `lift`.
    fn located_sources(
        &self,
        frame: Frame<'d>,
        term_frame: LetFrame<'d>,
        at: &Located,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let unit = at.unit(term_frame);
        let tree = at.expr(term_frame);
        match (at.units, frame.writer) {
            (TermUnits::Writer, _) | (TermUnits::Instance, None) => {
                self.tree_sources(frame, unit, tree, None, lift)
            }
            (TermUnits::Instance, Some(_)) => {
                let read = self.tree_sources(Frame::own(frame.instance), unit, tree, None, None);
                self.in_terms(frame, lift, &read)
            }
        }
    }

    /// Every source of `frame`'s table: what a thing the pass cannot see
    /// into is affected by. With `lift`, in the writer's terms.
    pub(crate) fn everything(&self, frame: Frame<'d>, lift: Option<&BelowKey>) -> Sources {
        let own = &self.closures(frame.instance).everything;
        let mut everything = self.in_terms(frame, lift, own);
        if let Some(writer) = frame.writer {
            everything.extend(match lift {
                Some(_) => self.closures(writer).everything.clone(),
                None => self.read_of_writer(frame, writer, &[], true),
            });
        }
        everything
    }
}

/// The unit of `member`'s own expression.
fn unit_id(member: &Member) -> UnitId {
    member
        .unit
        .expect("a member whose unit makes instances has a unit")
}
