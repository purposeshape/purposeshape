//! The one map between a typed path's steps and the core's steps
//! (docs/prds/instances-on-the-core.md section 15 item 2), both ways. A
//! kind reads a core step back to a typed name here, never by matching its
//! text.
//!
//! Each step constructor below states in its own doc the core space and key
//! it maps its typed step to, and whether a typed step names it at all.
//! Only the steps a kind of this crate declares are mapped. A leaf that
//! declares another kind of step adds its space and its arm of
//! `core_steps` here.

use std::str::FromStr;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
    InstancePath, PathElement, PathKey, PathName, PathStep,
};
use reify_eval_core::{InputKey, Link, Root, Space, Step, StepKey};
use reify_eval_source::{HandedPath, InstanceQuery, ReadPlace};

const MEMBER: Space = Space::Named("member");
const FIXED: Space = Space::Named("fixed");
const DEFINITION: Space = Space::Named("definition");
const CONSTRAINT: Space = Space::Named("constraint");
const GUARD: Space = Space::Named("guard");
const BRACES_MEMBER: Space = Space::Named("braces-member");
const BRACES_CONSTRAINT: Space = Space::Named("braces-constraint");
const BRACES_GUARD: Space = Space::Named("braces-guard");
const ELEMENT: Space = Space::Named("element");
const COUNT: Space = Space::Named("count");
const QUERY: Space = Space::Named("query");
const MADE: Space = Space::Named("made");
const OPEN: Space = Space::Named("open");
const AUTO: Space = Space::Named("auto");
const CONSTRAINED: Space = Space::Named("constrained");
const PURPOSE: Space = Space::Named("purpose");
const AT: Space = Space::Named("at");
const HANDED: Space = Space::Named("handed");
const CONNECT: Space = Space::Named("connect");
const BRACES_CONNECT: Space = Space::Named("braces-connect");
const SOLVE_MEMBER: Space = Space::Named("solve-member");
const REPORT_MEMBER: Space = Space::Named("report-member");
const SOLVE_AUTO: Space = Space::Named("solve-auto");
const REPORT_AUTO: Space = Space::Named("report-auto");
const TERM: Space = Space::Named("term");
const CALL: Space = Space::Named("call");
const UNIT: Space = Space::Named("unit");

/// The fixed child holding the definition table, by the word a typed path
/// prints for it.
const DEFS_WORD: &str = "defs";
/// The fixed child holding an instance's summary.
const SUMMARY_WORD: &str = "summary";
/// The fixed child holding the built-in verdict on an instance's arguments.
const ARGUMENTS_WORD: &str = "arguments";
/// The fixed child holding an instance read as a value.
const AS_VALUE_WORD: &str = "as-value";
/// The fixed child holding what an instance tells a solve.
const PROBLEM_WORD: &str = "problem";
/// The fixed child holding the list of what a node made.
const MADE_LIST_WORD: &str = "made";
/// The fixed child holding the instance a cell opens from its value.
const OPEN_WORD: &str = "open";
/// The fixed child holding the solve of an instance's unknowns.
const SOLVES_WORD: &str = "solves";
/// The fixed child of a constraint holding its measure.
const MEASURE_WORD: &str = "measure";
/// The fixed child of a geometry member holding its realized shape.
const BREP_WORD: &str = "brep";
/// The fixed child of a geometry member holding its tessellation.
const MESH_WORD: &str = "mesh";
/// The fixed child holding an instance's tolerance class.
const TOLERANCE_WORD: &str = "tolerance";
/// The fixed child holding the list of an instance's bodies.
const BODIES_WORD: &str = "bodies";
/// The fixed child holding an instance's display list.
const DISPLAY_WORD: &str = "display";
/// The fixed child holding an instance's export set.
const EXPORT_SET_WORD: &str = "export-set";
/// The structural query listing each sub's and collection's value.
const CHILDREN_WORD: &str = "children";
/// The structural query splicing a collection's elements in.
const MEMBERS_WORD: &str = "members";
/// The structural query listing values below, pre-order.
const DESCENDANTS_WORD: &str = "descendants";

/// The structural queries, in the order an instance declares their lists.
const STRUCTURAL_QUERIES: [InstanceQuery; 3] = [
    InstanceQuery::Children,
    InstanceQuery::Members,
    InstanceQuery::Descendants,
];

/// The member called `name`, in space `member`, keyed by its name.
pub(crate) fn member(name: &PathName) -> Step {
    Step::new(MEMBER, StepKey::Name(name.as_str().into()))
}

/// The member name `step` is the step of; none for a step of another space.
pub(crate) fn member_name(step: &Step) -> Option<PathName> {
    match (step.space(), step.key()) {
        (MEMBER, StepKey::Name(text)) => PathName::new(&**text).ok(),
        _ => None,
    }
}

/// Whether the member called `name` is constrained (D3):
/// `/constrained[name]`, in space `constrained`, keyed by the member's
/// name, apart from the member. No typed step names it, so a host cannot
/// ask for one (what starts at one is named by its instance,
/// [`place_of`]), and the reader reaches it only through a `constrained`
/// state test.
pub(crate) fn constrained(name: &PathName) -> Step {
    Step::new(CONSTRAINED, StepKey::Name(name.as_str().into()))
}

/// Whether what `place` names of an instance is constrained: a member at
/// [`constrained`], and the value handed in by a path in the same space,
/// `/constrained[leaf.t]`, keyed by the path's text as [`handed`] is, which
/// holds a `.` as no name does. No typed step names the second either.
pub(crate) fn constrained_at(place: &ReadPlace) -> Step {
    match place {
        ReadPlace::Member(name) => constrained(name),
        ReadPlace::Handed(path) => Step::new(CONSTRAINED, StepKey::Name(path.text().into())),
    }
}

/// The place `step` is the `constrained` step of; none for a step of
/// another space.
pub(crate) fn constrained_place(step: &Step) -> Option<ReadPlace> {
    let (CONSTRAINED, StepKey::Name(text)) = (step.space(), step.key()) else {
        return None;
    };
    PathName::new(&**text)
        .ok()
        .map(ReadPlace::Member)
        .or_else(|| handed_path_of_text(text).map(ReadPlace::Handed))
}

/// The fixed child holding the definition table, in space `fixed` by its
/// word, as every fixed child is.
pub(crate) fn defs() -> Step {
    Step::new(FIXED, StepKey::Name(DEFS_WORD.into()))
}

/// The fixed child holding an instance's summary.
pub(crate) fn summary() -> Step {
    Step::new(FIXED, StepKey::Name(SUMMARY_WORD.into()))
}

/// The fixed child holding the built-in verdict on an instance's arguments.
pub(crate) fn arguments() -> Step {
    Step::new(FIXED, StepKey::Name(ARGUMENTS_WORD.into()))
}

/// The fixed child holding an instance read as a value, `/as-value`, apart
/// from a member called `as_value`.
pub(crate) fn as_value() -> Step {
    Step::new(FIXED, StepKey::Name(AS_VALUE_WORD.into()))
}

/// The fixed child holding what an instance tells a solve.
pub(crate) fn problem() -> Step {
    Step::new(FIXED, StepKey::Name(PROBLEM_WORD.into()))
}

/// The list of the instances a node's unit made, `/made`, a fixed child.
pub(crate) fn made_list() -> Step {
    Step::new(FIXED, StepKey::Name(MADE_LIST_WORD.into()))
}

/// The instance a node's unit made at the call `chain` names,
/// `/made[chain]`, in space `made`, keyed by its chain, every number a site
/// link and every element of an iteration over a set an element link, by
/// its key ([`links`]).
pub(crate) fn made(chain: &CallChain) -> Step {
    Step::chain(MADE, links(chain))
}

/// The call chain `step` is the made instance of; none for a step of
/// another space.
pub(crate) fn made_chain(step: &Step) -> Option<CallChain> {
    chain_in(MADE, step)
}

/// The call chain `step` is the instance opened at, `/open[chain]`; none
/// for a step of another space.
fn open_chain_of(step: &Step) -> Option<CallChain> {
    chain_in(OPEN, step)
}

/// The call chain `step` is the child answering the call of, `/call[chain]`;
/// none for a step of another space.
fn call_chain_of(step: &Step) -> Option<CallChain> {
    chain_in(CALL, step)
}

/// The call chain of `step`, a step of `space` keyed by its chain; none
/// for a step of another space.
fn chain_in(space: Space, step: &Step) -> Option<CallChain> {
    match (step.space(), step.key()) {
        (at, StepKey::Chain(links)) if at == space => CallChain::of_links(
            links
                .iter()
                .map(|link| match *link {
                    Link::Site(number) => Some(ChainLink::Number(number)),
                    Link::Element(bits) => Some(ChainLink::Element(ElementKey::new(bits))),
                    Link::Iteration(_) => None,
                })
                .collect::<Option<_>>()?,
        )
        .ok(),
        _ => None,
    }
}

/// The instance a cell opens from the value it holds, `/open`, a fixed
/// child.
pub(crate) fn open() -> Step {
    Step::new(FIXED, StepKey::Name(OPEN_WORD.into()))
}

/// The instance a node's unit opens, from a value met in mid-expression, at
/// the member read `chain` names: `/open[chain]`, in space `open`, keyed by
/// its chain as a made instance is.
pub(crate) fn open_chain(chain: &CallChain) -> Step {
    Step::chain(OPEN, links(chain))
}

/// Whether `step` is that of an instance a node made or opened, which no
/// declarer wrote: `/made[c]`, `/open` or `/open[c]`.
pub(crate) fn is_made_or_opened(step: &Step) -> bool {
    matches!(step.space(), MADE | OPEN) || *step == open()
}

/// Who wrote an instance, as [`writer_of`] finds it from the instance's
/// steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriterOf<'s> {
    /// The instance at these steps.
    Below(&'s [Step]),
    /// An instance above the one the steps are below.
    Outside,
    /// No instance: a node made or opened it. Also the answer for an
    /// element whose collection is not among the steps, so that they do not
    /// say who declares it.
    NoOne,
}

/// The writer of the instance at `instance` below another: its declarer, a
/// collection's element's the collection's declarer; outside for the other
/// instance itself, at no steps; none for a made or an opened instance, and
/// for an element with no collection's step above it. The one home of the
/// rule, for what follows a cause (`cause_follow`) and for what names a
/// solve's failure (`solve_failure`).
pub(crate) fn writer_of(instance: &[Step]) -> WriterOf<'_> {
    let Some((last, declarer)) = instance.split_last() else {
        return WriterOf::Outside;
    };
    if is_made_or_opened(last) {
        return WriterOf::NoOne;
    }
    if element_of(last).is_none() {
        return WriterOf::Below(declarer);
    }
    match declarer.split_last() {
        Some((_, collection_declarer)) => WriterOf::Below(collection_declarer),
        None => WriterOf::NoOne,
    }
}

/// The core links of `chain`, the one mapping of a made, an opened and an
/// auto site's chain: a number is a site link, an element an element link.
fn links(chain: &CallChain) -> impl Iterator<Item = Link> + '_ {
    chain.links().iter().map(|link| match *link {
        ChainLink::Number(number) => Link::Site(number),
        ChainLink::Element(key) => Link::Element(key.bits()),
    })
}

/// A geometry member's realized shape, `/brep`, its fixed child.
pub(crate) fn brep() -> Step {
    Step::new(FIXED, StepKey::Name(BREP_WORD.into()))
}

/// A geometry member's tessellation, `/mesh`, its fixed child.
pub(crate) fn mesh() -> Step {
    Step::new(FIXED, StepKey::Name(MESH_WORD.into()))
}

/// The child a node's unit asks to answer the call `chain` names, a call
/// a kind of the kernel slot answers: `/call[chain]`, in space `call`,
/// keyed by its chain as a made instance is (geometry leaf γ, #12296).
pub(crate) fn call(chain: &CallChain) -> Step {
    Step::chain(CALL, links(chain))
}

/// The child a solve declares to read the unit at `key` (solve-on-the-core
/// κ₁ #11846, [`crate::unit_node`]), in a space of its own that no typed
/// step names.
///
/// # Panics
///
/// Where `key` is not a named input, which no unit's key is
/// ([`crate::unit_key::of`]).
pub(crate) fn unit(key: &InputKey) -> Step {
    let InputKey::Named(name) = key else {
        panic!("a unit's key is a named input, not {key:?}");
    };
    Step::new(UNIT, StepKey::Name(name.clone()))
}

/// An instance's tolerance class, `/tolerance`, its fixed child.
pub(crate) fn tolerance() -> Step {
    Step::new(FIXED, StepKey::Name(TOLERANCE_WORD.into()))
}

/// The list of an instance's members that are bodies, `/bodies`, its
/// fixed child.
pub(crate) fn bodies() -> Step {
    Step::new(FIXED, StepKey::Name(BODIES_WORD.into()))
}

/// An instance's display list: its bodies and its single subs, each with
/// its mark, a sub with its placement. `/display`, its fixed child
/// (geometry leaf ι, #12303).
pub(crate) fn display() -> Step {
    Step::new(FIXED, StepKey::Name(DISPLAY_WORD.into()))
}

/// An instance's export set: the bodies to export below it, placed in its
/// frame. `/export-set`, its fixed child (geometry leaf ι, #12303).
pub(crate) fn export_set() -> Step {
    Step::new(FIXED, StepKey::Name(EXPORT_SET_WORD.into()))
}

/// The solve of an instance's unknowns, `/solves`, a fixed child. Each
/// unknown reads its decision below it, at the unknown's own step.
pub(crate) fn solves() -> Step {
    Step::new(FIXED, StepKey::Name(SOLVES_WORD.into()))
}

/// The solve of the group whose first unknown is at `first` below its
/// instance, below the instance's `solves`, keyed by `first`'s own key: in
/// space `solve-member` where that unknown is a member, `solve-auto` where
/// it is at an `/auto` site ([`below_solves`]). So groups never share a
/// step, and a group keeps its steps when another group appears. No typed
/// step names it, so a host cannot ask for one.
/// Panics on a step no unknown is at.
pub(crate) fn group_solve(first: &Step) -> Step {
    below_solves(first, SOLVE_MEMBER, SOLVE_AUTO)
}

/// The report node of the group whose first unknown is at `first`, as
/// [`group_solve`] keys its solve, in space `report-member` or
/// `report-auto`. No typed step names it either.
pub(crate) fn group_report(first: &Step) -> Step {
    below_solves(first, REPORT_MEMBER, REPORT_AUTO)
}

/// `first`'s key in `of_member` where it is a member, in `of_auto` where
/// it is an unknown with no name of its own.
fn below_solves(first: &Step, of_member: Space, of_auto: Space) -> Step {
    let space = match first.space() {
        MEMBER => of_member,
        AUTO => of_auto,
        _ => panic!("an unknown is at a member or an `/auto` site, not {first:?}"),
    };
    Step::new(space, first.key().clone())
}

/// The measure of a constraint, `/measure`, its fixed child (leaf ε₁
/// #11838). No typed step names it: the host reads it through the
/// constraint's path.
pub(crate) fn measure() -> Step {
    Step::new(FIXED, StepKey::Name(MEASURE_WORD.into()))
}

/// The cell of the term at position `term` of the objective at position
/// `objective` among an instance's objectives, in the problem's order:
/// `/term[o,j]`, in space `term`, keyed by those two positions as site
/// links. No typed step names it: the host reads it through the
/// instance's path and the positions.
pub(crate) fn term(objective: usize, term: usize) -> Step {
    let link = |position: usize| {
        Link::Site(u64::try_from(position).expect("a position is fewer than u64::MAX"))
    };
    Step::chain(TERM, [link(objective), link(term)])
}

/// The objective's and the term's positions `step` is the term cell of;
/// none for a step of another space.
pub(crate) fn term_of(step: &Step) -> Option<(usize, usize)> {
    match (step.space(), step.key()) {
        (TERM, StepKey::Chain(links)) => match **links {
            [Link::Site(objective), Link::Site(term)] => Some((
                usize::try_from(objective).ok()?,
                usize::try_from(term).ok()?,
            )),
            _ => None,
        },
        _ => None,
    }
}

/// The unknown with no name of its own written at `site`, a cell of the
/// instance that wrote it: `/auto[site]`, in space `auto`, keyed by the
/// site's rule-F text, which reify-core prints and parses back
/// ([`auto_site`]).
pub(crate) fn auto(site: &AutoSite) -> Step {
    Step::new(AUTO, StepKey::Name(site_text(site).into()))
}

/// The steps, below the instance that declares the unknown at `site`, of
/// the instance the constructor call holding that unknown makes: the
/// anchor's member, and its element where the anchor is a keyed entry; the
/// argument the call is written in, where it is one; then the call's
/// chain. None for an `auto` written as a whole argument, which no call
/// holds, or anchored at a `connect`.
pub(crate) fn made_by(site: &AutoSite) -> Option<Vec<Step>> {
    let AutoAnchor::Member { name, key } = site.anchor() else {
        return None;
    };
    let (argument, chain) = match site.segments() {
        [AutoSiteSegment::Chain(chain), AutoSiteSegment::Argument(_)] => (None, chain),
        [
            AutoSiteSegment::Argument(argument),
            AutoSiteSegment::Chain(chain),
            AutoSiteSegment::Argument(_),
        ] => (Some(argument), chain),
        _ => return None,
    };
    let anchor = key
        .iter()
        .map(|key| element(&PathElement::Key(key.clone())));
    Some(
        [member(name)]
            .into_iter()
            .chain(anchor)
            .chain(argument.map(member))
            .chain([made(chain)])
            .collect(),
    )
}

/// The site the unknown `step` is the step of; none for a step of another
/// space.
pub(crate) fn auto_site(step: &Step) -> Option<AutoSite> {
    match (step.space(), step.key()) {
        (AUTO, StepKey::Name(text)) => site_of_text(text),
        _ => None,
    }
}

/// The definition an auto site's text is printed and parsed under, since
/// reify-core prints a site only as a step of a path.
fn site_host() -> InstancePath {
    InstancePath::new(DefinitionName::new(
        None,
        PathName::new("Site").expect("an identifier"),
    ))
}

/// What reify-core prints before a site's text and after it, as the one
/// step of a path below [`site_host`].
const SITE_OPEN: &str = "/auto[";
const SITE_CLOSE: &str = "]";

/// `site`'s rule-F text, as reify-core prints it in a path.
fn site_text(site: &AutoSite) -> String {
    let host = site_host();
    let printed = host
        .then(PathStep::Auto(site.clone()))
        .expect("an auto step follows a definition")
        .to_string();
    printed
        .strip_prefix(&host.to_string())
        .and_then(|step| step.strip_prefix(SITE_OPEN))
        .and_then(|step| step.strip_suffix(SITE_CLOSE))
        .unwrap_or_else(|| panic!("reify-core prints an auto step as `/auto[site]`: {printed}"))
        .to_owned()
}

/// The site whose rule-F text is `text`, parsed by reify-core; none where
/// `text` is no site's.
fn site_of_text(text: &str) -> Option<AutoSite> {
    let path =
        InstancePath::from_str(&format!("{}{SITE_OPEN}{text}{SITE_CLOSE}", site_host())).ok()?;
    match path.steps() {
        [PathStep::Auto(site)] => Some(site.clone()),
        _ => None,
    }
}

/// The list a structural query `query` reads of an instance, or, for
/// descendants, of a collection: `children`, `members` or `descendants`,
/// in space `query`, apart from members of those names. No typed step
/// names one, so a host cannot ask for one (what starts at one is named by
/// what holds it, [`place_of`]), and the reader reaches it only through a
/// structural query.
pub(crate) fn structural_query(query: InstanceQuery) -> Step {
    Step::new(QUERY, StepKey::Name(query_word(query).into()))
}

/// The word a structural query's list is spelled by.
fn query_word(query: InstanceQuery) -> &'static str {
    match query {
        InstanceQuery::Children => CHILDREN_WORD,
        InstanceQuery::Members => MEMBERS_WORD,
        InstanceQuery::Descendants => DESCENDANTS_WORD,
    }
}

/// The structural query, among those an instance declares, whose list
/// `step` is; none for a step of another space.
pub(crate) fn structural_query_of(step: &Step) -> Option<InstanceQuery> {
    match (step.space(), step.key()) {
        (QUERY, StepKey::Name(word)) => STRUCTURAL_QUERIES
            .into_iter()
            .find(|query| query_word(*query) == &**word),
        _ => None,
    }
}

/// The lists of the structural queries, in the order an instance declares
/// them.
pub(crate) fn structural_query_steps() -> [Step; 3] {
    STRUCTURAL_QUERIES.map(structural_query)
}

/// The member table of `definition`, below `defs`, in space `definition`,
/// keyed by the definition's path text ([`definition_text`]). So a typed
/// `/defs[Name]` is two core steps, `fixed:defs` then `definition:Name`.
pub(crate) fn definition(definition: &DefinitionName) -> Step {
    Step::new(
        DEFINITION,
        StepKey::Name(definition_text(definition).into()),
    )
}

/// The definition `step` is the step of; none for a step of another space.
pub(crate) fn definition_name(step: &Step) -> Option<DefinitionName> {
    match (step.space(), step.key()) {
        (DEFINITION, StepKey::Name(text)) => definition_of_text(text),
        _ => None,
    }
}

/// The definition whose path text is `text`; none where `text` is not the
/// path text of a definition alone.
pub(crate) fn definition_of_text(text: &str) -> Option<DefinitionName> {
    InstancePath::from_str(text)
        .ok()
        .filter(|path| path.steps().is_empty())
        .map(|path| path.root().clone())
}

/// A definition's text: the path text of the definition alone, which
/// `definition_name` parses back.
pub(crate) fn definition_text(definition: &DefinitionName) -> String {
    InstancePath::new(definition.clone()).to_string()
}

/// The constraint at position `k` among an instance's constraints, in
/// space `constraint`.
pub(crate) fn constraint(k: u64) -> Step {
    Step::new(CONSTRAINT, StepKey::Index(k))
}

/// The position of the constraint `step` is the step of; none for a step
/// of another space.
pub(crate) fn constraint_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (CONSTRAINT, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The purpose instance at position `k` among an instance's applications,
/// in space `purpose`, apart from its constraints.
pub(crate) fn purpose(k: u64) -> Step {
    Step::new(PURPOSE, StepKey::Index(k))
}

/// The position of the purpose instance `step` is the step of; none for a
/// step of another space.
pub(crate) fn purpose_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (PURPOSE, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The placement cell of the sub called `sub`, `/at[name]`, in space `at`,
/// keyed by the sub's name, apart from the member.
pub(crate) fn at(sub: &PathName) -> Step {
    Step::new(AT, StepKey::Name(sub.as_str().into()))
}

/// The sub whose placement cell `step` is the step of; none for a step of
/// another space.
pub(crate) fn at_name(step: &Step) -> Option<PathName> {
    match (step.space(), step.key()) {
        (AT, StepKey::Name(text)) => PathName::new(&**text).ok(),
        _ => None,
    }
}

/// The cell of the value handed into an instance by `path`, which passes
/// through its subs, `/handed[leaf.t]`, in space `handed`, keyed by the
/// path's text ([`crate::handed_cells`]). No typed step names it, so a host
/// cannot ask for one.
pub(crate) fn handed(path: &HandedPath) -> Step {
    Step::new(HANDED, StepKey::Name(path.text().into()))
}

/// The path whose value's cell `step` is the step of; none for a step of
/// another space.
pub(crate) fn handed_path(step: &Step) -> Option<HandedPath> {
    let (HANDED, StepKey::Name(text)) = (step.space(), step.key()) else {
        return None;
    };
    handed_path_of_text(text)
}

/// The path whose [`HandedPath::text`] is `text`; none where `text` is no
/// path through one sub or more to a parameter.
pub(crate) fn handed_path_of_text(text: &str) -> Option<HandedPath> {
    let mut names = text
        .split('.')
        .map(|name| PathName::new(name).ok())
        .collect::<Option<Vec<PathName>>>()?;
    let parameter = names.pop()?;
    HandedPath::new(names, parameter).ok()
}

/// The connector sub of the connect at position `k` among the connects of
/// an instance's table, in space `connect`.
pub(crate) fn connect(k: u64) -> Step {
    Step::new(CONNECT, StepKey::Index(k))
}

/// The position of the connect whose connector sub `step` is the step of;
/// none for a step of another space.
pub(crate) fn connect_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (CONNECT, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The connector sub of the connect at position `k` among those written in
/// a sub's braces, in space `braces-connect`.
pub(crate) fn braces_connect(k: u64) -> Step {
    Step::new(BRACES_CONNECT, StepKey::Index(k))
}

/// The position of the braces connect whose connector sub `step` is the
/// step of; none for a step of another space.
pub(crate) fn braces_connect_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (BRACES_CONNECT, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The guard cell `k` of an instance, in space `guard`.
pub(crate) fn guard(k: u64) -> Step {
    Step::new(GUARD, StepKey::Index(k))
}

/// The `k` of the guard cell `step` is the step of; none for a step of
/// another space.
pub(crate) fn guard_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (GUARD, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The member called `name` written in a sub's braces, in space
/// `braces-member`.
pub(crate) fn braces_member(name: &PathName) -> Step {
    Step::new(BRACES_MEMBER, StepKey::Name(name.as_str().into()))
}

/// The braces member name `step` is the step of; none for a step of
/// another space.
pub(crate) fn braces_member_name(step: &Step) -> Option<PathName> {
    match (step.space(), step.key()) {
        (BRACES_MEMBER, StepKey::Name(text)) => PathName::new(&**text).ok(),
        _ => None,
    }
}

/// The constraint at position `k` among those written in a sub's braces,
/// in space `braces-constraint`.
pub(crate) fn braces_constraint(k: u64) -> Step {
    Step::new(BRACES_CONSTRAINT, StepKey::Index(k))
}

/// The position of the braces constraint `step` is the step of; none for a
/// step of another space.
pub(crate) fn braces_constraint_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (BRACES_CONSTRAINT, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// Whether `step` is the step of a constraint, an instance's own or one
/// written in a sub's braces.
pub(crate) fn is_constraint(step: &Step) -> bool {
    constraint_index(step).is_some() || braces_constraint_index(step).is_some()
}

/// The guard cell `k` among the guards written in a sub's braces, an
/// argument's or a member's, in space `braces-guard`.
pub(crate) fn braces_guard(k: u64) -> Step {
    Step::new(BRACES_GUARD, StepKey::Index(k))
}

/// The `k` of the braces guard cell `step` is the step of; none for a step
/// of another space.
pub(crate) fn braces_guard_index(step: &Step) -> Option<u64> {
    match (step.space(), step.key()) {
        (BRACES_GUARD, StepKey::Index(k)) => Some(*k),
        _ => None,
    }
}

/// The element `element` of a collection, or of a forall block's
/// constraint, in space `element`: a position as an index, a key as a name
/// (a collection is a list or keyed, never both), and a set's member below
/// a forall block over the set as a chain of its one element link, the
/// element standing where the index would (contract 7.5), so no core step
/// key is added for it.
pub(crate) fn element(element: &PathElement) -> Step {
    let key = match element {
        PathElement::Index(position) => StepKey::Index(*position),
        PathElement::Key(key) => StepKey::Name(key.as_str().into()),
        PathElement::SetMember(key) => StepKey::Chain([Link::Element(key.bits())].into()),
    };
    Step::new(ELEMENT, key)
}

/// The element `step` is the step of; none for a step of another space.
pub(crate) fn element_of(step: &Step) -> Option<PathElement> {
    match (step.space(), step.key()) {
        (ELEMENT, StepKey::Index(position)) => Some(PathElement::Index(*position)),
        (ELEMENT, StepKey::Name(key)) => Some(PathElement::Key(PathKey::new(&**key))),
        (ELEMENT, StepKey::Chain(links)) => match **links {
            [Link::Element(bits)] => Some(PathElement::SetMember(ElementKey::new(bits))),
            _ => None,
        },
        _ => None,
    }
}

/// The count cell of the list collection `collection`, in space `count`,
/// keyed by the collection's name, apart from the members, so a member and
/// a count of one name never collide.
pub(crate) fn count(collection: &PathName) -> Step {
    Step::new(COUNT, StepKey::Name(collection.as_str().into()))
}

/// The collection the count cell `step` is the step of; none for a step of
/// another space.
pub(crate) fn count_name(step: &Step) -> Option<PathName> {
    match (step.space(), step.key()) {
        (COUNT, StepKey::Name(text)) => PathName::new(&**text).ok(),
        _ => None,
    }
}

/// The core root of the instance of `definition`.
pub(crate) fn root(definition: &DefinitionName) -> Root {
    Root::named(definition_text(definition))
}

/// The core steps of a typed path's `steps`, in order; or the first typed
/// step at which no kind of this crate declares a child. `/braces` is read
/// with the step after it, as one core step ([`braces_child`]), so the
/// typed steps are mapped as a list; `/braces` alone names no node, and
/// there is no `/braces` node.
pub(crate) fn core_steps(steps: &[PathStep]) -> Result<Vec<Step>, &PathStep> {
    let mut core = Vec::new();
    let mut rest = steps;
    while let Some((step, after)) = rest.split_first() {
        rest = after;
        if *step == PathStep::Braces {
            let Some((child, after)) = after.split_first() else {
                return Err(step);
            };
            core.push(braces_child(child).ok_or(step)?);
            rest = after;
            continue;
        }
        core.extend(step_steps(step).ok_or(step)?);
    }
    Ok(core)
}

/// The core step of `/braces` followed by `after`: `.name`, a braces
/// member; `/constraint[k]`, a braces constraint; `/guard[k]`, a braces
/// guard cell; `/connect[k]`, a braces connector sub; none after any other
/// step.
pub(crate) fn braces_child(after: &PathStep) -> Option<Step> {
    match after {
        PathStep::Member(name) => Some(braces_member(name)),
        PathStep::Constraint(k) => Some(braces_constraint(*k)),
        PathStep::Guard(k) => Some(braces_guard(*k)),
        PathStep::Connect(k) => Some(braces_connect(*k)),
        PathStep::Element(_)
        | PathStep::AsValue
        | PathStep::Defs(_)
        | PathStep::Summary
        | PathStep::Arguments
        | PathStep::Braces
        | PathStep::Purpose(_)
        | PathStep::Count(_)
        | PathStep::At(_)
        | PathStep::Auto(_)
        | PathStep::MadeList
        | PathStep::Made(_)
        | PathStep::Open(_)
        | PathStep::Problem
        | PathStep::Solves
        | PathStep::Brep
        | PathStep::Mesh
        | PathStep::Call(_)
        | PathStep::Tolerance
        | PathStep::Bodies
        | PathStep::Display
        | PathStep::ExportSet => None,
    }
}

/// The core steps of one typed step read alone; none where no kind of this
/// crate declares a child at such a step.
fn step_steps(step: &PathStep) -> Option<Vec<Step>> {
    match step {
        PathStep::Member(name) => Some(vec![member(name)]),
        PathStep::Defs(d) => Some(vec![defs(), definition(d)]),
        PathStep::Constraint(k) => Some(vec![constraint(*k)]),
        PathStep::Summary => Some(vec![summary()]),
        PathStep::Arguments => Some(vec![arguments()]),
        PathStep::Guard(k) => Some(vec![guard(*k)]),
        PathStep::Element(e) => Some(vec![element(e)]),
        PathStep::Count(collection) => Some(vec![count(collection)]),
        PathStep::AsValue => Some(vec![as_value()]),
        PathStep::Problem => Some(vec![problem()]),
        PathStep::Made(chain) => Some(vec![made(chain)]),
        PathStep::MadeList => Some(vec![made_list()]),
        PathStep::Open(None) => Some(vec![open()]),
        PathStep::Open(Some(chain)) => Some(vec![open_chain(chain)]),
        PathStep::Solves => Some(vec![solves()]),
        PathStep::Brep => Some(vec![brep()]),
        PathStep::Mesh => Some(vec![mesh()]),
        PathStep::Call(chain) => Some(vec![call(chain)]),
        PathStep::Tolerance => Some(vec![tolerance()]),
        PathStep::Bodies => Some(vec![bodies()]),
        PathStep::Display => Some(vec![display()]),
        PathStep::ExportSet => Some(vec![export_set()]),
        PathStep::Auto(site) => Some(vec![auto(site)]),
        PathStep::Purpose(k) => Some(vec![purpose(*k)]),
        PathStep::At(sub) => Some(vec![at(sub)]),
        PathStep::Connect(k) => Some(vec![connect(*k)]),
        PathStep::Braces => None,
    }
}

/// The place the node at `node` is of, named as a relation names a place.
/// An instance's problem, a node's made list, a structural query's list and
/// whether a member or a handed path is constrained are each of what holds
/// them; any other node is its own place. A query's list and a
/// `constrained` node have no typed step ([`typed`]), so a gap or a failure
/// that starts at one is named by its holder.
pub(crate) fn place_of(node: &[Step]) -> &[Step] {
    match node.split_last() {
        Some((last, held))
            if *last == problem()
                || *last == made_list()
                || structural_query_of(last).is_some()
                || constrained_place(last).is_some() =>
        {
            held
        }
        _ => node,
    }
}

/// The typed steps of `step`, one of the steps a problem or a summary
/// holds below its instance, or one of the steps of a place a gap or a
/// failure starts at: a member, a constraint, a guard cell, a count cell,
/// an element, an unknown with no name of its own, a placement cell, a
/// connector sub, a made or an opened instance, the child answering a
/// built-in call, the planning node, a purpose instance, the verdict on
/// arguments, an instance read as a value, or a braces member, constraint,
/// guard cell or connector sub, which is two.
/// Panics on a step no arm names.
pub(crate) fn typed(step: &Step) -> Vec<PathStep> {
    if let Some(name) = member_name(step) {
        vec![PathStep::Member(name)]
    } else if let Some(k) = constraint_index(step) {
        vec![PathStep::Constraint(k)]
    } else if let Some(k) = guard_index(step) {
        vec![PathStep::Guard(k)]
    } else if let Some(collection) = count_name(step) {
        vec![PathStep::Count(collection)]
    } else if let Some(element) = element_of(step) {
        vec![PathStep::Element(element)]
    } else if let Some(site) = auto_site(step) {
        vec![PathStep::Auto(site)]
    } else if let Some(name) = braces_member_name(step) {
        vec![PathStep::Braces, PathStep::Member(name)]
    } else if let Some(k) = braces_constraint_index(step) {
        vec![PathStep::Braces, PathStep::Constraint(k)]
    } else if let Some(k) = braces_guard_index(step) {
        vec![PathStep::Braces, PathStep::Guard(k)]
    } else if let Some(sub) = at_name(step) {
        vec![PathStep::At(sub)]
    } else if let Some(k) = connect_index(step) {
        vec![PathStep::Connect(k)]
    } else if let Some(k) = braces_connect_index(step) {
        vec![PathStep::Braces, PathStep::Connect(k)]
    } else if let Some(chain) = made_chain(step) {
        vec![PathStep::Made(chain)]
    } else if let Some(chain) = open_chain_of(step) {
        vec![PathStep::Open(Some(chain))]
    } else if let Some(chain) = call_chain_of(step) {
        vec![PathStep::Call(chain)]
    } else if *step == open() {
        vec![PathStep::Open(None)]
    } else if *step == solves() {
        vec![PathStep::Solves]
    } else if let Some(k) = purpose_index(step) {
        vec![PathStep::Purpose(k)]
    } else if *step == arguments() {
        vec![PathStep::Arguments]
    } else if *step == as_value() {
        vec![PathStep::AsValue]
    } else {
        panic!("no typed step is given for {step:?}")
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod writer_tests;
