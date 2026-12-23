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
//! #12296). An instance's display list and export set, `/display` and
//! `/export-set`, are its fixed children too (geometry leaf ι, #12303).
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

/// An instance's display list: its bodies and its single subs, each with
/// its mark, a sub with its placement.
pub(crate) fn display() -> Step {
    Step::new(FIXED, StepKey::Name(DISPLAY_WORD.into()))
}

/// An instance's export set: the bodies to export below it, placed in its
/// frame.
pub(crate) fn export_set() -> Step {
    Step::new(FIXED, StepKey::Name(EXPORT_SET_WORD.into()))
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
mod tests;
