//! The one map between a typed path's steps and the core's steps
//! (docs/prds/instances-on-the-core.md section 15 item 2), both ways.
//!
//! The spaces: a member by its name in space `member`; an instance's fixed
//! children by their word in space `fixed`; a definition's member table
//! below `defs` in space `definition`, keyed by the definition's path text;
//! an instance's constraint by its position `k` in space `constraint`; an
//! instance's guard cell by its `k` in space `guard`; what a sub's
//! declarer wrote in its braces: a member by its name in space
//! `braces-member`, a constraint by its position `k` among the braces'
//! constraints in space `braces-constraint`, and a guard cell by its `k`
//! among the braces' guards in space `braces-guard`; an element of a
//! collection, or of a forall block's constraint, in space `element`, a
//! position as an index, a key as a name (a collection is a list or
//! keyed, never both), and a set's member below a forall block over the set
//! as a chain of its one element link, the element standing where the index
//! would (contract 7.5), so no core step key is added for it; and a list
//! collection's count cell, by the collection's name, in space `count`,
//! apart from the members, so a member and a count of one name never
//! collide. An instance's value, `/as-value`,
//! is a fixed child, apart from a member called `as_value`, as is what it
//! tells a solve, `/problem`. An instance's
//! member lists, `children`, `members` and `descendants`, and a
//! collection's `descendants`, are in space `query`, apart from members of
//! those names; no typed step names them, so a host cannot ask for one, and
//! the reader reaches them only through a structural query. An instance a
//! node's unit made, `/made[chain]`, is in space `made`, keyed by its
//! chain, every number a site link and every element of an iteration over
//! a set an element link, by its key ([`links`]); the list
//! of what a node made, `/made`, is a fixed child. The instance a cell opens
//! from the value it holds, `/open`, is a fixed child; one a node's unit
//! opens from a value met in mid-expression, `/open[chain]`, is in space
//! `open`, keyed by its chain as a made instance is. The solve's node,
//! `/solves`, is a fixed child; an unknown with no name of its own,
//! `/auto[site]`, a cell of the instance that wrote it, is in space `auto`,
//! keyed by its site's rule-F text, which reify-core prints and parses back
//! ([`auto`], [`auto_site`]). Below `/solves`, a decision node sits at
//! its unknown's own step; a group's solve and report node sit in spaces of
//! their own, `solve-member` and `report-member` where the group's first
//! unknown is a member, `solve-auto` and `report-auto` where it is at an
//! `/auto` site, keyed by that first unknown's own key, so groups never
//! share a step and a group keeps its steps when another group appears
//! ([`group_solve`], [`group_report`]); no typed step names them, so a
//! host cannot ask for one. Whether a member is constrained,
//! `/constrained[name]`, is in space `constrained`, keyed by the member's name, apart from the
//! member; no typed step names it, so a host cannot ask for one, and the
//! reader reaches it only through a `constrained` state test. A purpose
//! instance an instance applies is in space `purpose`, keyed by its
//! position `k` among the instance's applications, apart from its
//! constraints. A sub's placement cell, `/at[name]`, is in space `at`,
//! keyed by the sub's name, apart from the member. A connector sub is in
//! space `connect`, keyed by its connect's position `k` among the table's
//! connects; one written in a sub's braces in space `braces-connect`.
//! A geometry member's realized shape and tessellation, `/brep` and
//! `/mesh`, are its fixed children, and an instance's tolerance class and
//! list of bodies, `/tolerance` and `/bodies`, are the instance's; a call a
//! node's unit asks a kernel-slot kind to answer, `/call[chain]`, is in
//! space `call`, keyed by its chain as a made instance is (geometry leaf γ,
//! #12296).
//! A constraint's measure, `/measure`, is its fixed child (leaf ε₁ #11838).
//! An objective term's cell, `/term[o,j]`, is in space `term`, keyed by two
//! site links: the objective's position `o` in the problem's order and the
//! term's `j` among its terms. No typed step names either: the host reads
//! them through the constraint's path, and the instance's and positions.
//! There is no `/braces` node: a typed `/braces` and the step after it are one core
//! step, so the typed steps are mapped as a list.
//! So a typed `/defs[Name]` is two core steps, `fixed:defs` then
//! `definition:Name`. A kind reads a core step back to a typed name here,
//! never by matching its text.
//!
//! Only the steps a kind of this crate declares are mapped. A leaf that
//! declares another kind of step adds its space and its arm of
//! `core_steps` here.

use std::str::FromStr;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
    InstancePath, PathElement, PathKey, PathName, PathStep,
};
use reify_eval_core::{Link, Root, Space, Step, StepKey};
use reify_eval_source::InstanceQuery;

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
const CONNECT: Space = Space::Named("connect");
const BRACES_CONNECT: Space = Space::Named("braces-connect");
const SOLVE_MEMBER: Space = Space::Named("solve-member");
const REPORT_MEMBER: Space = Space::Named("report-member");
const SOLVE_AUTO: Space = Space::Named("solve-auto");
const REPORT_AUTO: Space = Space::Named("report-auto");
const TERM: Space = Space::Named("term");
const CALL: Space = Space::Named("call");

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

/// The member called `name`.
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

/// Whether the member called `name` is constrained (D3).
pub(crate) fn constrained(name: &PathName) -> Step {
    Step::new(CONSTRAINED, StepKey::Name(name.as_str().into()))
}

/// The member name `step` is the `constrained` step of; none for a step of
/// another space.
pub(crate) fn constrained_name(step: &Step) -> Option<PathName> {
    match (step.space(), step.key()) {
        (CONSTRAINED, StepKey::Name(text)) => PathName::new(&**text).ok(),
        _ => None,
    }
}

/// The fixed child holding the definition table.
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

/// The fixed child holding an instance read as a value.
pub(crate) fn as_value() -> Step {
    Step::new(FIXED, StepKey::Name(AS_VALUE_WORD.into()))
}

/// The fixed child holding what an instance tells a solve.
pub(crate) fn problem() -> Step {
    Step::new(FIXED, StepKey::Name(PROBLEM_WORD.into()))
}

/// The list of the instances a node's unit made.
pub(crate) fn made_list() -> Step {
    Step::new(FIXED, StepKey::Name(MADE_LIST_WORD.into()))
}

/// The instance a node's unit made at the call `chain` names.
pub(crate) fn made(chain: &CallChain) -> Step {
    Step::chain(MADE, links(chain))
}

/// The call chain `step` is the made instance of; none for a step of
/// another space.
pub(crate) fn made_chain(step: &Step) -> Option<CallChain> {
    match (step.space(), step.key()) {
        (MADE, StepKey::Chain(links)) => CallChain::of_links(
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

/// The instance a cell opens from the value it holds.
pub(crate) fn open() -> Step {
    Step::new(FIXED, StepKey::Name(OPEN_WORD.into()))
}

/// The instance a node's unit opens, from a value met in mid-expression, at
/// the member read `chain` names.
pub(crate) fn open_chain(chain: &CallChain) -> Step {
    Step::chain(OPEN, links(chain))
}

/// Whether `step` is that of an instance a node made or opened, which no
/// declarer wrote: `/made[c]`, `/open` or `/open[c]`.
pub(crate) fn is_made_or_opened(step: &Step) -> bool {
    matches!(step.space(), MADE | OPEN) || *step == open()
}

/// The core links of `chain`, the one mapping of a made, an opened and an
/// auto site's chain: a number is a site link, an element an element link.
fn links(chain: &CallChain) -> impl Iterator<Item = Link> + '_ {
    chain.links().iter().map(|link| match *link {
        ChainLink::Number(number) => Link::Site(number),
        ChainLink::Element(key) => Link::Element(key.bits()),
    })
}

/// A geometry member's realized shape.
pub(crate) fn brep() -> Step {
    Step::new(FIXED, StepKey::Name(BREP_WORD.into()))
}

/// A geometry member's tessellation.
pub(crate) fn mesh() -> Step {
    Step::new(FIXED, StepKey::Name(MESH_WORD.into()))
}

/// The child a node's unit asks to answer the call `chain` names, a call
/// a kind of the kernel slot answers.
pub(crate) fn call(chain: &CallChain) -> Step {
    Step::chain(CALL, links(chain))
}

/// An instance's tolerance class.
pub(crate) fn tolerance() -> Step {
    Step::new(FIXED, StepKey::Name(TOLERANCE_WORD.into()))
}

/// The list of an instance's members that are bodies.
pub(crate) fn bodies() -> Step {
    Step::new(FIXED, StepKey::Name(BODIES_WORD.into()))
}

/// The solve of an instance's unknowns, which each unknown reads its
/// decision below.
pub(crate) fn solves() -> Step {
    Step::new(FIXED, StepKey::Name(SOLVES_WORD.into()))
}

/// The solve of the group whose first unknown is at `first` below its
/// instance, below the instance's `solves`, keyed by `first`'s own key.
/// Panics on a step no unknown is at.
pub(crate) fn group_solve(first: &Step) -> Step {
    below_solves(first, SOLVE_MEMBER, SOLVE_AUTO)
}

/// The report node of the group whose first unknown is at `first`, as
/// [`group_solve`] keys its solve.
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

/// The measure of a constraint, a child of its node.
pub(crate) fn measure() -> Step {
    Step::new(FIXED, StepKey::Name(MEASURE_WORD.into()))
}

/// The cell of the term at position `term` of the objective at position
/// `objective` among an instance's objectives, in the problem's order.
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
/// instance that wrote it, keyed by the site's rule-F text.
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
/// descendants, of a collection.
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

/// The member table of `definition`, below `defs`.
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

/// The constraint at position `k` among an instance's constraints.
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

/// The purpose instance at position `k` among an instance's applications.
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

/// The placement cell of the sub called `sub`.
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

/// The connector sub of the connect at position `k` among an instance's
/// connects.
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
/// a sub's braces.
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

/// The guard cell `k` of an instance.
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

/// The member called `name` written in a sub's braces.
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

/// The constraint at position `k` among those written in a sub's braces.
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
/// argument's or a member's.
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
/// constraint.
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

/// The count cell of the list collection `collection`.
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
/// with the step after it, as one core step ([`braces_child`]); `/braces`
/// alone names no node.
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
        | PathStep::Bodies => None,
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
        PathStep::Auto(site) => Some(vec![auto(site)]),
        PathStep::Purpose(k) => Some(vec![purpose(*k)]),
        PathStep::At(sub) => Some(vec![at(sub)]),
        PathStep::Connect(k) => Some(vec![connect(*k)]),
        PathStep::Braces => None,
    }
}

/// The typed steps of `step`, one of the steps a problem holds below its
/// instance: a member, a constraint, a guard cell, a count cell, an
/// element, an unknown with no name of its own, a placement cell, a
/// connector sub, a made instance, or a braces member, constraint, guard
/// cell or connector sub, which is two.
/// Panics on any other, which no problem holds.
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
    } else {
        panic!("a problem holds no step of {step:?}'s space")
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::{Link, Space, Step, StepKey};
    use reify_eval_source::InstanceQuery;

    use reify_core::{
        AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
        InstancePath, ModuleName, PathElement, PathKey, PathName, PathStep,
    };

    use super::{
        arguments, as_value, at, at_name, auto, auto_site, bodies, braces_connect,
        braces_connect_index, braces_constraint, braces_constraint_index, braces_guard,
        braces_guard_index, braces_member, braces_member_name, brep, call, connect, connect_index,
        constrained, constrained_name, constraint, constraint_index, core_steps, count, count_name,
        definition, definition_name, defs, element, element_of, guard, guard_index,
        is_made_or_opened, made, made_by, made_list, member, member_name, mesh, open, open_chain,
        problem, purpose, purpose_index, root, solves, structural_query, structural_query_of,
        structural_query_steps, summary, tolerance, typed,
    };

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is an identifier")
    }

    fn in_entry(text: &str) -> DefinitionName {
        DefinitionName::new(None, name(text))
    }

    fn qualified() -> DefinitionName {
        let module =
            ModuleName::new(vec![name("std"), name("units")]).expect("a module of two segments");
        DefinitionName::new(Some(module), name("Plate"))
    }

    /// Member names, including those that read like a fixed child's word.
    fn member_names() -> Vec<PathName> {
        [
            "t",
            "body",
            "summary",
            "arguments",
            "defs",
            "as_value",
            "_x9",
        ]
        .into_iter()
        .map(name)
        .collect()
    }

    fn definitions() -> Vec<DefinitionName> {
        let specialised = in_entry("Bearing").with_type_arguments(vec![in_entry("GraphiteSeal")]);
        vec![in_entry("Plate"), qualified(), specialised]
    }

    const POSITIONS: [u64; 3] = [0, 1, 7];

    /// Elements by position and by key, keys that read like path text and
    /// the empty key included.
    fn elements() -> Vec<PathElement> {
        let keys = ["intake", "a.b/c]", "", "0"]
            .into_iter()
            .map(|key| PathElement::Key(PathKey::new(key)));
        POSITIONS
            .into_iter()
            .map(PathElement::Index)
            .chain(keys)
            .collect()
    }

    #[test]
    fn an_element_step_reads_back_as_its_element() {
        for e in elements() {
            assert_eq!(element_of(&element(&e)), Some(e.clone()), "{e:?}");
        }
        assert_ne!(
            element(&PathElement::Index(0)),
            element(&PathElement::Key(PathKey::new("0")))
        );
    }

    #[test]
    fn a_count_step_reads_back_as_its_collection() {
        for n in member_names() {
            assert_eq!(count_name(&count(&n)), Some(n.clone()), "{n:?}");
        }
    }

    #[test]
    fn a_member_step_reads_back_as_its_name() {
        for n in member_names() {
            assert_eq!(member_name(&member(&n)), Some(n.clone()), "{n:?}");
        }
    }

    #[test]
    fn a_constrained_step_reads_back_as_its_name_in_a_space_of_its_own() {
        for n in member_names() {
            let step = constrained(&n);
            assert_eq!(constrained_name(&step), Some(n.clone()), "{n:?}");
            assert_ne!(step, member(&n), "{n:?}");
            assert_ne!(step, braces_member(&n), "{n:?}");
            assert_eq!(member_name(&step), None, "{n:?}");
            assert_eq!(braces_member_name(&step), None, "{n:?}");
            assert_eq!(count_name(&step), None, "{n:?}");
            assert_eq!(constrained_name(&member(&n)), None, "{n:?}");
            assert_eq!(constrained_name(&count(&n)), None, "{n:?}");
        }
    }

    #[test]
    fn a_structural_query_step_reads_back_as_its_query_in_a_space_of_its_own() {
        use InstanceQuery::{Children, Descendants, Members};
        for step in structural_query_steps() {
            let q = structural_query_of(&step).expect("a declared query step reads back");
            assert_eq!(structural_query(q), step, "{q:?}");
        }
        assert_eq!(
            structural_query_steps().map(|step| structural_query_of(&step)),
            [Some(Children), Some(Members), Some(Descendants)]
        );
        assert_eq!(
            structural_query_steps(),
            [
                structural_query(Children),
                structural_query(Members),
                structural_query(Descendants)
            ]
        );
        for n in ["children", "members", "descendants"].map(name) {
            for step in [member(&n), braces_member(&n), constrained(&n), count(&n)] {
                assert_eq!(structural_query_of(&step), None, "{step:?}");
            }
        }
        for step in [defs(), summary(), as_value(), problem(), solves()] {
            assert_eq!(structural_query_of(&step), None, "{step:?}");
        }
    }

    #[test]
    fn a_definition_step_reads_back_as_its_definition() {
        for d in definitions() {
            assert_eq!(definition_name(&definition(&d)), Some(d.clone()), "{d:?}");
        }
    }

    #[test]
    fn a_braces_member_step_reads_back_as_its_name() {
        for n in member_names() {
            assert_eq!(
                braces_member_name(&braces_member(&n)),
                Some(n.clone()),
                "{n:?}"
            );
        }
    }

    #[test]
    fn a_constraint_step_reads_back_as_its_position() {
        for k in POSITIONS {
            assert_eq!(constraint_index(&constraint(k)), Some(k));
            assert_eq!(braces_constraint_index(&braces_constraint(k)), Some(k));
        }
    }

    #[test]
    fn a_guard_step_reads_back_as_its_k() {
        for k in POSITIONS {
            assert_eq!(guard_index(&guard(k)), Some(k));
            assert_eq!(braces_guard_index(&braces_guard(k)), Some(k));
            assert_eq!(guard_index(&braces_guard(k)), None);
            assert_eq!(braces_guard_index(&guard(k)), None);
        }
    }

    #[test]
    fn the_spaces_are_disjoint() {
        for n in member_names() {
            assert_eq!(definition_name(&member(&n)), None, "{n:?}");
            assert_eq!(constraint_index(&member(&n)), None, "{n:?}");
        }
        for d in definitions() {
            assert_eq!(member_name(&definition(&d)), None, "{d:?}");
            assert_eq!(constraint_index(&definition(&d)), None, "{d:?}");
        }
        for k in POSITIONS {
            assert_eq!(member_name(&constraint(k)), None, "{k}");
            assert_eq!(definition_name(&constraint(k)), None, "{k}");
            assert_eq!(guard_index(&constraint(k)), None, "{k}");
            assert_eq!(constraint_index(&guard(k)), None, "{k}");
            assert_eq!(member_name(&guard(k)), None, "{k}");
        }
        for n in member_names() {
            let step = braces_member(&n);
            assert_eq!(member_name(&step), None, "{n:?}");
            assert_eq!(constraint_index(&step), None, "{n:?}");
            assert_eq!(guard_index(&step), None, "{n:?}");
            assert_eq!(braces_guard_index(&step), None, "{n:?}");
            assert_eq!(braces_constraint_index(&step), None, "{n:?}");
            assert_eq!(braces_member_name(&member(&n)), None, "{n:?}");
            assert_ne!(step, member(&n), "{n:?}");
        }
        for k in POSITIONS {
            let step = braces_constraint(k);
            assert_eq!(member_name(&step), None, "{k}");
            assert_eq!(constraint_index(&step), None, "{k}");
            assert_eq!(guard_index(&step), None, "{k}");
            assert_eq!(braces_guard_index(&step), None, "{k}");
            assert_eq!(braces_member_name(&step), None, "{k}");
            for other in [constraint(k), guard(k), braces_guard(k)] {
                assert_eq!(braces_constraint_index(&other), None, "{other:?}");
                assert_eq!(braces_member_name(&other), None, "{other:?}");
            }
        }
        for fixed in [defs(), summary(), arguments(), as_value()] {
            assert_eq!(member_name(&fixed), None, "{fixed:?}");
            assert_eq!(definition_name(&fixed), None, "{fixed:?}");
            assert_eq!(constraint_index(&fixed), None, "{fixed:?}");
            for n in member_names() {
                assert_ne!(member(&n), fixed, "{n:?}");
            }
        }
        assert_ne!(summary(), arguments());
        assert_ne!(as_value(), summary());
        assert_ne!(as_value(), arguments());
        let mut others = vec![defs(), summary(), arguments(), as_value()];
        others.extend(member_names().iter().map(member));
        others.extend(member_names().iter().map(braces_member));
        others.extend(definitions().iter().map(definition));
        for k in POSITIONS {
            others.extend([
                constraint(k),
                guard(k),
                braces_constraint(k),
                braces_guard(k),
            ]);
        }
        for other in &others {
            assert_eq!(element_of(other), None, "{other:?}");
            assert_eq!(count_name(other), None, "{other:?}");
        }
        for e in elements() {
            assert_eq!(member_name(&element(&e)), None, "{e:?}");
            assert_eq!(count_name(&element(&e)), None, "{e:?}");
            assert_eq!(constraint_index(&element(&e)), None, "{e:?}");
            assert_eq!(guard_index(&element(&e)), None, "{e:?}");
        }
        for n in member_names() {
            assert_ne!(count(&n), member(&n), "{n:?}");
            assert_eq!(member_name(&count(&n)), None, "{n:?}");
            assert_eq!(element_of(&count(&n)), None, "{n:?}");
        }
    }

    #[test]
    fn a_typed_step_maps_to_the_core_steps_its_kinds_declare() {
        for n in member_names() {
            assert_eq!(
                core_steps(&[PathStep::Member(n.clone())]),
                Ok(vec![member(&n)])
            );
        }
        for d in definitions() {
            assert_eq!(
                core_steps(&[PathStep::Defs(d.clone())]),
                Ok(vec![defs(), definition(&d)])
            );
        }
        for k in POSITIONS {
            assert_eq!(
                core_steps(&[PathStep::Constraint(k)]),
                Ok(vec![constraint(k)])
            );
            assert_eq!(core_steps(&[PathStep::Guard(k)]), Ok(vec![guard(k)]));
        }
        assert_eq!(core_steps(&[PathStep::Summary]), Ok(vec![summary()]));
        assert_eq!(core_steps(&[PathStep::Arguments]), Ok(vec![arguments()]));
        assert_eq!(core_steps(&[PathStep::AsValue]), Ok(vec![as_value()]));
        assert_ne!(as_value(), member(&name("as_value")));

        let vents = name("vents");
        assert_eq!(
            core_steps(&[PathStep::Count(vents.clone())]),
            Ok(vec![count(&vents)])
        );
        let second = PathElement::Index(2);
        assert_eq!(
            core_steps(&[
                PathStep::Member(vents.clone()),
                PathStep::Element(second.clone())
            ]),
            Ok(vec![member(&vents), element(&second)])
        );
        let intake = PathElement::Key(PathKey::new("intake"));
        assert_eq!(
            core_steps(&[PathStep::Constraint(0), PathStep::Element(intake.clone())]),
            Ok(vec![constraint(0), element(&intake)])
        );
    }

    #[test]
    fn braces_and_the_step_after_are_one_core_step_and_braces_otherwise_no_node() {
        let t = name("t");
        for n in member_names() {
            assert_eq!(
                core_steps(&[
                    PathStep::Member(t.clone()),
                    PathStep::Braces,
                    PathStep::Member(n.clone())
                ]),
                Ok(vec![member(&t), braces_member(&n)]),
                "{n:?}"
            );
        }
        for k in POSITIONS {
            assert_eq!(
                core_steps(&[PathStep::Braces, PathStep::Constraint(k)]),
                Ok(vec![braces_constraint(k)])
            );
            assert_eq!(
                core_steps(&[PathStep::Braces, PathStep::Guard(k)]),
                Ok(vec![braces_guard(k)])
            );
        }
        assert_eq!(core_steps(&[PathStep::Braces]), Err(&PathStep::Braces));
        for after in [
            PathStep::Summary,
            PathStep::Arguments,
            PathStep::Braces,
            PathStep::Element(PathElement::Index(0)),
        ] {
            assert_eq!(
                core_steps(&[PathStep::Braces, after.clone()]),
                Err(&PathStep::Braces),
                "{after:?}"
            );
        }
        assert_eq!(
            core_steps(&[PathStep::Braces, PathStep::Purpose(0)]),
            Err(&PathStep::Braces)
        );
        assert_eq!(
            core_steps(&[PathStep::Braces, PathStep::At(t.clone())]),
            Err(&PathStep::Braces)
        );
        assert_eq!(
            core_steps(&[PathStep::At(t.clone()), PathStep::Member(t.clone())]),
            Ok(vec![at(&t), member(&t)])
        );
    }

    /// A sub's placement cell is in a space of its own, keyed by the sub's
    /// name, so `/at[b]` is no member, count or constrained step of `b`.
    #[test]
    fn an_at_step_reads_back_as_its_sub_in_a_space_of_its_own() {
        for n in member_names() {
            let step = at(&n);
            assert_eq!(step.space(), Space::Named("at"), "{n:?}");
            assert_eq!(at_name(&step), Some(n.clone()), "{n:?}");
            assert_eq!(
                core_steps(&[PathStep::At(n.clone())]),
                Ok(vec![step.clone()])
            );
            assert_eq!(typed(&step), [PathStep::At(n.clone())], "{n:?}");
            for other in [member(&n), count(&n), constrained(&n), braces_member(&n)] {
                assert_ne!(other, step, "{other:?}");
                assert_eq!(at_name(&other), None, "{other:?}");
            }
            assert_eq!(member_name(&step), None, "{n:?}");
            assert_eq!(count_name(&step), None, "{n:?}");
        }
    }

    /// A connector sub is in a space of its own, keyed by its connect's
    /// `k`; written in braces, `/braces` and `/connect[k]` are one core
    /// step, as a braces constraint is.
    #[test]
    fn a_connect_step_reads_back_as_its_k_in_a_space_of_its_own() {
        for k in POSITIONS {
            let step = connect(k);
            assert_eq!(step.space(), Space::Named("connect"), "{k}");
            assert_eq!(connect_index(&step), Some(k));
            assert_eq!(core_steps(&[PathStep::Connect(k)]), Ok(vec![step.clone()]));
            assert_eq!(typed(&step), [PathStep::Connect(k)], "{k}");
            let in_braces = braces_connect(k);
            assert_eq!(braces_connect_index(&in_braces), Some(k));
            assert_eq!(
                core_steps(&[PathStep::Braces, PathStep::Connect(k)]),
                Ok(vec![in_braces.clone()])
            );
            assert_eq!(
                typed(&in_braces),
                [PathStep::Braces, PathStep::Connect(k)],
                "{k}"
            );
            assert_ne!(in_braces, step, "{k}");
            assert_eq!(connect_index(&in_braces), None, "{k}");
            assert_eq!(braces_connect_index(&step), None, "{k}");
            for other in [
                constraint(k),
                guard(k),
                purpose(k),
                braces_constraint(k),
                braces_guard(k),
                element(&PathElement::Index(k)),
            ] {
                assert_ne!(other, step, "{other:?}");
                assert_ne!(other, in_braces, "{other:?}");
                assert_eq!(connect_index(&other), None, "{other:?}");
                assert_eq!(braces_connect_index(&other), None, "{other:?}");
            }
        }
        assert_eq!(
            core_steps(&[PathStep::Connect(0), PathStep::Member(name("len"))]),
            Ok(vec![connect(0), member(&name("len"))])
        );
    }

    #[test]
    fn at_connect_purpose_and_a_member_are_four_distinct_core_steps() {
        let b = name("b");
        let steps = [at(&b), connect(0), purpose(0), member(&b)];
        for (i, one) in steps.iter().enumerate() {
            for other in &steps[i + 1..] {
                assert_ne!(one, other);
            }
        }
    }

    /// A purpose instance is in a space of its own, keyed by its `k`, so
    /// `/purpose[0]` is no constraint, guard or element of position 0.
    #[test]
    fn a_purpose_step_reads_back_as_its_k_in_a_space_of_its_own() {
        for k in POSITIONS {
            let step = purpose(k);
            assert_eq!(step.space(), Space::Named("purpose"), "{k}");
            assert_eq!(purpose_index(&step), Some(k));
            assert_eq!(core_steps(&[PathStep::Purpose(k)]), Ok(vec![step.clone()]));
            for other in [
                constraint(k),
                guard(k),
                braces_constraint(k),
                braces_guard(k),
                element(&PathElement::Index(k)),
            ] {
                assert_ne!(other, step, "{other:?}");
                assert_eq!(purpose_index(&other), None, "{other:?}");
            }
            assert_eq!(constraint_index(&step), None, "{k}");
            assert_eq!(guard_index(&step), None, "{k}");
            assert_eq!(element_of(&step), None, "{k}");
        }
        for n in member_names() {
            assert_eq!(purpose_index(&member(&n)), None, "{n:?}");
        }
        assert_eq!(
            core_steps(&[PathStep::Purpose(0), PathStep::Constraint(0)]),
            Ok(vec![purpose(0), constraint(0)])
        );
    }

    fn call_chain(indices: &[u64]) -> CallChain {
        CallChain::new(indices.to_vec()).expect("a chain of one index or more")
    }

    /// The key of the element in [`through_an_element`].
    const ELEMENT_BITS: u128 = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;

    /// The chain of a call inside an iteration over a set: the
    /// quantifier's site, the element, the call's site.
    fn through_an_element() -> CallChain {
        CallChain::of_links(vec![
            ChainLink::Number(0),
            ChainLink::Element(ElementKey::new(ELEMENT_BITS)),
            ChainLink::Number(1),
        ])
        .expect("three links")
    }

    #[test]
    fn a_made_step_is_its_chain_of_sites_and_the_made_list_is_apart() {
        for chain in [vec![0], vec![0, 0], vec![3, 1, 7]] {
            let sites: Vec<Link> = chain.iter().map(|&index| Link::Site(index)).collect();
            let typed = call_chain(&chain);
            assert_eq!(
                made(&typed).key(),
                &StepKey::Chain(sites.into()),
                "{chain:?}"
            );
            assert_eq!(
                core_steps(&[PathStep::Member(name("c")), PathStep::Made(typed.clone())]),
                Ok(vec![member(&name("c")), made(&typed)])
            );
        }
        assert_ne!(made(&call_chain(&[0])), made(&call_chain(&[0, 0])));
        assert_eq!(core_steps(&[PathStep::MadeList]), Ok(vec![made_list()]));
        for other in [
            made_list(),
            as_value(),
            member(&name("made")),
            constraint(0),
        ] {
            assert_ne!(other, made(&call_chain(&[0])), "{other:?}");
        }
        assert_ne!(made_list(), member(&name("made")));
    }

    /// An element link is the core's element link, in a made step and an
    /// open step alike, and never a site of the same number.
    #[test]
    fn an_element_link_maps_to_a_core_element_link() {
        let chain = through_an_element();
        let links: Vec<Link> = vec![Link::Site(0), Link::Element(ELEMENT_BITS), Link::Site(1)];
        assert_eq!(made(&chain).key(), &StepKey::Chain(links.clone().into()));
        assert_eq!(open_chain(&chain).key(), &StepKey::Chain(links.into()));
        assert_eq!(
            core_steps(&[PathStep::Made(chain.clone())]),
            Ok(vec![made(&chain)])
        );
        assert_eq!(
            core_steps(&[PathStep::Open(Some(chain.clone()))]),
            Ok(vec![open_chain(&chain)])
        );
        assert_ne!(made(&chain), open_chain(&chain));
        let element_seven =
            CallChain::of_links(vec![ChainLink::Element(ElementKey::new(7))]).expect("one link");
        assert_ne!(made(&element_seven), made(&call_chain(&[7])));
    }

    /// A set's member below a forall block over the set is an element
    /// step whose key is a chain of its one element link: the element
    /// stands where the index would, apart from an index of the same number
    /// and from a made or opened instance at a chain of the same link.
    #[test]
    fn a_set_member_is_an_element_step_holding_its_key_as_one_element_link() {
        let key = ElementKey::new(ELEMENT_BITS);
        let member = PathElement::SetMember(key);
        let step = element(&member);
        let element_space = element(&PathElement::Index(0)).space();
        assert_eq!(step.space(), element_space);
        assert_eq!(
            step.key(),
            &StepKey::Chain([Link::Element(ELEMENT_BITS)].into())
        );
        assert_eq!(element_of(&step), Some(member.clone()));

        let number = u64::try_from(ELEMENT_BITS & u128::from(u64::MAX)).expect("the low bits");
        assert_ne!(step, element(&PathElement::Index(number)));
        let one_link =
            CallChain::of_links(vec![ChainLink::Element(key)]).expect("a chain of one link");
        for other in [made(&one_link), open_chain(&one_link)] {
            assert_ne!(step, other, "{other:?}");
            assert_eq!(element_of(&other), None, "{other:?}");
        }
        for links in [
            vec![Link::Element(ELEMENT_BITS), Link::Element(ELEMENT_BITS)],
            vec![Link::Site(0)],
            vec![Link::Element(ELEMENT_BITS), Link::Site(0)],
        ] {
            let other = Step::chain(element_space, links.clone());
            assert_eq!(element_of(&other), None, "{links:?}");
        }

        assert_eq!(
            core_steps(&[PathStep::Constraint(0), PathStep::Element(member.clone())]),
            Ok(vec![constraint(0), element(&member)])
        );
        assert_eq!(typed(&step), vec![PathStep::Element(member)]);
    }

    #[test]
    fn an_open_step_is_a_fixed_child_or_a_chain_of_sites_apart_from_made() {
        assert_eq!(
            core_steps(&[PathStep::Member(name("c")), PathStep::Open(None)]),
            Ok(vec![member(&name("c")), open()])
        );
        for chain in [vec![0], vec![2, 1]] {
            let sites: Vec<Link> = chain.iter().map(|&index| Link::Site(index)).collect();
            let typed = call_chain(&chain);
            assert_eq!(
                open_chain(&typed).key(),
                &StepKey::Chain(sites.into()),
                "{chain:?}"
            );
            assert_eq!(
                core_steps(&[PathStep::Open(Some(typed.clone()))]),
                Ok(vec![open_chain(&typed)])
            );
            assert_ne!(open_chain(&typed), made(&typed));
        }
        for other in [
            made_list(),
            as_value(),
            member(&name("open")),
            open_chain(&call_chain(&[0])),
        ] {
            assert_ne!(other, open(), "{other:?}");
        }
    }

    /// Sites anchored at a sub, plain, at a keyed entry, and at a keyed
    /// entry whose key holds a quote and a bracket, each filling `len`; and
    /// one filling `t` of a call inside an iteration over a set.
    fn sites() -> Vec<AutoSite> {
        let anchored = |key: Option<&str>| {
            AutoSite::new(
                AutoAnchor::Member {
                    name: name("a"),
                    key: key.map(PathKey::new),
                },
                vec![AutoSiteSegment::Argument(name("len"))],
            )
            .expect("one segment")
        };
        let in_a_set_iteration = AutoSite::new(
            AutoAnchor::Member {
                name: name("a"),
                key: None,
            },
            vec![
                AutoSiteSegment::Chain(through_an_element()),
                AutoSiteSegment::Argument(name("t")),
            ],
        )
        .expect("a chain and its argument");
        vec![
            anchored(None),
            anchored(Some("k")),
            anchored(Some("say \"hi\"]")),
            in_a_set_iteration,
        ]
    }

    #[test]
    fn an_auto_step_reads_back_as_its_site_and_maps_both_ways() {
        for site in sites() {
            let step = auto(&site);
            assert_eq!(auto_site(&step), Some(site.clone()), "{site:?}");
            assert_eq!(
                core_steps(&[PathStep::Auto(site.clone())]),
                Ok(vec![step.clone()])
            );
            assert_eq!(typed(&step), [PathStep::Auto(site.clone())]);
            assert_eq!(member_name(&step), None, "{site:?}");
            assert_eq!(element_of(&step), None, "{site:?}");
        }
        let [plain, keyed, quoted, in_a_set_iteration] = &sites()[..] else {
            panic!("four sites");
        };
        assert_ne!(auto(plain), auto(keyed));
        assert_ne!(auto(keyed), auto(quoted));
        assert_ne!(auto(plain), auto(in_a_set_iteration));
        assert_eq!(
            made_by(in_a_set_iteration),
            Some(vec![member(&name("a")), made(&through_an_element())])
        );
        assert_eq!(auto_site(&member(&name("a"))), None);
    }

    /// The site of an `auto` anchored at the member `member`, with its key
    /// where it is a keyed entry, then `segments`.
    fn constructor_site(
        member: &str,
        key: Option<&str>,
        segments: Vec<AutoSiteSegment>,
    ) -> AutoSite {
        AutoSite::new(
            AutoAnchor::Member {
                name: name(member),
                key: key.map(PathKey::new),
            },
            segments,
        )
        .expect("a whole site")
    }

    fn chain(indices: &[u64]) -> AutoSiteSegment {
        AutoSiteSegment::Chain(CallChain::new(indices.to_vec()).expect("an index or more"))
    }

    fn argument(text: &str) -> AutoSiteSegment {
        AutoSiteSegment::Argument(name(text))
    }

    /// The instance made by the call holding a constructor `auto` is the
    /// one the anchor's cell, or the cell of the argument written for it,
    /// made at the site's chain; an `auto` written as a whole argument is
    /// held by no call.
    #[test]
    fn the_instance_a_constructor_autos_call_makes_is_below_its_anchor() {
        assert_eq!(
            made_by(&constructor_site(
                "d",
                None,
                vec![chain(&[0]), argument("t")]
            )),
            Some(vec![member(&name("d")), made(&call_chain(&[0]))])
        );
        assert_eq!(
            made_by(&constructor_site(
                "d",
                None,
                vec![argument("p"), chain(&[0]), argument("t")]
            )),
            Some(vec![
                member(&name("d")),
                member(&name("p")),
                made(&call_chain(&[0]))
            ])
        );
        assert_eq!(
            made_by(&constructor_site(
                "both",
                None,
                vec![chain(&[1]), argument("t")]
            )),
            Some(vec![member(&name("both")), made(&call_chain(&[1]))])
        );
        assert_eq!(
            made_by(&constructor_site(
                "vents",
                Some("k"),
                vec![argument("len"), chain(&[0]), argument("t")]
            )),
            Some(vec![
                member(&name("vents")),
                element(&PathElement::Key(PathKey::new("k"))),
                member(&name("len")),
                made(&call_chain(&[0])),
            ])
        );
        assert_eq!(
            made_by(&constructor_site("a", None, vec![argument("len")])),
            None
        );
    }

    #[test]
    fn solves_is_a_fixed_child_apart_from_a_member_of_that_name() {
        assert_eq!(core_steps(&[PathStep::Solves]), Ok(vec![solves()]));
        for other in [
            member(&name("solves")),
            problem(),
            summary(),
            as_value(),
            made_list(),
        ] {
            assert_ne!(other, solves(), "{other:?}");
        }
        assert_eq!(member_name(&solves()), None);
    }

    #[test]
    fn the_geometry_children_are_fixed_children_and_a_call_is_keyed_by_its_chain() {
        let c = call_chain(&[1, 0]);
        assert_eq!(core_steps(&[PathStep::Brep]), Ok(vec![brep()]));
        assert_eq!(core_steps(&[PathStep::Mesh]), Ok(vec![mesh()]));
        assert_eq!(core_steps(&[PathStep::Tolerance]), Ok(vec![tolerance()]));
        assert_eq!(core_steps(&[PathStep::Bodies]), Ok(vec![bodies()]));
        assert_eq!(core_steps(&[PathStep::Call(c.clone())]), Ok(vec![call(&c)]));
        let fixed = [brep(), mesh(), tolerance(), bodies()];
        for (position, step) in fixed.iter().enumerate() {
            assert_eq!(member_name(step), None, "{step:?}");
            for other in [
                summary(),
                problem(),
                as_value(),
                made_list(),
                open(),
                solves(),
            ] {
                assert_ne!(*step, other, "{step:?}");
            }
            for later in &fixed[position + 1..] {
                assert_ne!(step, later);
            }
        }
        for (word, step) in [
            ("brep", brep()),
            ("mesh", mesh()),
            ("tolerance", tolerance()),
            ("bodies", bodies()),
            ("call", call(&c)),
        ] {
            assert_ne!(member(&name(word)), step, "{word}");
        }
        assert_ne!(call(&c), made(&c));
        assert_ne!(call(&c), open_chain(&c));
        assert_ne!(call(&c), call(&call_chain(&[0, 1])));
        assert!(!is_made_or_opened(&call(&c)));
    }

    #[test]
    fn a_root_is_named_by_its_definitions_path_text() {
        for d in definitions() {
            assert_eq!(
                root(&d).name(),
                InstancePath::new(d.clone()).to_string(),
                "{d:?}"
            );
        }
    }

    #[test]
    fn a_term_step_reads_back_as_its_two_positions_and_no_other_step_does() {
        for (objective, term) in [(0, 0), (0, 1), (1, 0), (7, 3)] {
            assert_eq!(
                super::term_of(&super::term(objective, term)),
                Some((objective, term))
            );
        }
        assert_ne!(super::term(0, 1), super::term(1, 0));
        assert_eq!(super::term_of(&constraint(0)), None);
        assert_eq!(super::term_of(&super::measure()), None);
        assert_ne!(super::measure(), summary());
    }
}
