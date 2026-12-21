//! Which reads of a chain of nested trials (`trial_tree`) its edited
//! snapshot (`EditedSnapshot::of_chain`) speaks for: catalogue C14 for
//! views inside views, over designs that obey the requirement on kinds
//! (`requirement::obeys`). A chain with a link that does not obey selects,
//! for its innermost link, what one view does (`single_view_reads`), and
//! nothing below a link that does not obey is selected.
//!
//! Each read of the innermost trial is walked back over the traces the
//! reference interpreter recorded (`dependence::sources`), as far as the
//! edited snapshot does not hold the answer. A place a link supposes stops
//! the walk in that link's trial and in the references inside it; a held
//! opener, one an opener of the chain took in before its view, stops it in
//! the reference that opener ran in and inside it: there the edited
//! snapshot holds what the trace saw. So whether a read "reaches the
//! opener" is judged as the edited snapshot holds places. A read is not
//! compared where its walk meets:
//!
//! - an opener of the chain: in the trial it is a ring, or a halt passed to
//!   an enclosing trial, and the edited snapshot holds no view;
//! - a held place further out than it holds, whose answer the edit
//!   changed for the evaluation that read it, unless that is a loop;
//! - an artifact of the in-place edit (`single_view_reads::edit_artifacts`),
//!   judged in each trace the walk crosses over all the chain's edits;
//! - a deferred opener no enclosing reference worked out.
//!
//! The walk crosses references as the trial's evaluation did. A view-opener
//! that followed a trial reached, besides its work before its view, what
//! the reads of its own trials reached; one deferred reached what its work
//! reached where it was worked out, the nearest reference outward that ran
//! it. Meeting again an opener whose trials it is inside is that opener's
//! own ring, which a fresh core meets alike.
//!
//! A compared read is flagged as on a loop (the contract's ring sentence)
//! where a deferred opener's trials reached, further out than it holds, a
//! place a link supposes, its work before its view did not, and that
//! link's opener did not take it in: the two openers meet each other's
//! unknown only through their views.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::Step;

use super::dependence::{Source, declaration_sources, sources};
use super::design::{ModelPath, ToyKind};
use super::edited_snapshot::EditedSnapshot;
use super::reach::Shape;
use super::reference::Reference;
use super::requirement::obeys;
use super::single_view_reads::{self, EditArtifacts, edit_artifacts};
use super::taken_in::taken_in;
use super::trial_tree::Chain;

/// A read the innermost opener of a chain made through its view: which
/// constraint, the place it named, whether it reached a loop, and how its
/// walk met the nesting.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub constraint: usize,
    pub place: ModelPath,
    pub on_loop: bool,
    pub nesting: BTreeSet<Nesting>,
}

/// How a compared read met views inside views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nesting {
    /// The read is made three views deep or more.
    ThreeViewsDeep,
    /// It reached a view-opener that followed the trial.
    ReachedFollower,
    /// It reached a view-opener deferred to an enclosing trial's
    /// reference, not the snapshot's.
    ReachedDeferredFromTwoViews,
    /// It reached an opener the edited snapshot holds at its answer.
    ReachedHeldOpener,
}

/// The reads of a chain's innermost trial its edited snapshot speaks for,
/// in order, and the on-trial shapes they reached.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared {
    pub reads: Vec<Read>,
    pub shapes: BTreeSet<Shape>,
}

/// The reads of `chain`'s innermost trial that `edited`, the chain's
/// edited snapshot, speaks for; it holds each opener `held` names, with the
/// index of the link whose opener took it in.
pub fn compared<'r>(
    chain: &Chain<'r>,
    edited: &EditedSnapshot,
    held: &BTreeMap<ModelPath, usize>,
) -> Compared {
    let links = chain.links();
    match links
        .iter()
        .position(|link| !obeys(link.trial, link.opener))
    {
        Some(at) if at + 1 == chain.depth() => return one_view(chain, edited),
        Some(_) => {
            return Compared {
                reads: Vec::new(),
                shapes: BTreeSet::new(),
            };
        }
        None => {}
    }
    let mut holds = BTreeMap::new();
    for (path, at) in held {
        holds.insert(path.clone(), key(chain.ran_in(*at)));
    }
    for link in links {
        let within = key(link.trial.reference());
        holds.extend(link.trial.supposed().map(|place| (place.clone(), within)));
    }
    let mut walk = Walk {
        chain,
        holds: &holds,
        held,
        replaced: edited.replaced(),
        artifacts: BTreeMap::new(),
    };
    let innermost = chain.innermost();
    let outward: Vec<&'r Reference> = std::iter::once(innermost.trial.reference())
        .chain((0..chain.depth()).rev().map(|at| chain.ran_in(at)))
        .collect();
    let named = innermost.trial.read_places().iter().enumerate();
    let reads: Vec<Read> = named
        .filter_map(|(constraint, place)| {
            let place = place.as_ref()?;
            let mut visit = Visit::default();
            walk.node(&outward, place, Via::Read, &mut visit);
            let met = visit.met;
            (!met.excluded && met.escaped.is_empty()).then(|| Read {
                constraint,
                place: place.clone(),
                on_loop: met.on_loop,
                nesting: met.nesting(chain.depth()),
            })
        })
        .collect();
    let shapes = single_view_reads::shapes(innermost.trial, reads.iter().map(|read| &read.place));
    Compared { reads, shapes }
}

/// What one view selects for `chain`'s innermost link.
fn one_view(chain: &Chain, edited: &EditedSnapshot) -> Compared {
    let link = chain.innermost();
    let one = single_view_reads::compared(link.trial, link.opener, edited);
    let reads = one.reads.into_iter().map(|read| Read {
        constraint: read.constraint,
        place: read.place,
        on_loop: false,
        nesting: BTreeSet::new(),
    });
    Compared {
        reads: reads.collect(),
        shapes: one.shapes,
    }
}

/// How the walk came to a node: as a place read, whose answer is data, or
/// as the parent that declared what it came from.
#[derive(Clone, Copy, PartialEq)]
enum Via {
    Read,
    Parent,
}

/// What a walk back from a read met.
#[derive(Default)]
struct Met {
    excluded: bool,
    follower: bool,
    deferred_outward: bool,
    held_opener: bool,
    on_loop: bool,
    /// The held places it stopped at where they hold.
    held: BTreeSet<ModelPath>,
    /// The held places it met further out than they hold.
    escaped: BTreeSet<ModelPath>,
}

impl Met {
    fn absorb(&mut self, other: Met) {
        self.excluded |= other.excluded;
        self.follower |= other.follower;
        self.deferred_outward |= other.deferred_outward;
        self.held_opener |= other.held_opener;
        self.on_loop |= other.on_loop;
        self.held.extend(other.held);
        self.escaped.extend(other.escaped);
    }

    /// The nesting met by a read of a chain `depth` trials deep.
    fn nesting(&self, depth: usize) -> BTreeSet<Nesting> {
        let flags = [
            (depth >= 3, Nesting::ThreeViewsDeep),
            (self.follower, Nesting::ReachedFollower),
            (
                self.deferred_outward && depth >= 2,
                Nesting::ReachedDeferredFromTwoViews,
            ),
            (self.held_opener, Nesting::ReachedHeldOpener),
        ];
        flags
            .into_iter()
            .filter_map(|(met, nesting)| met.then_some(nesting))
            .collect()
    }
}

/// What a walk has visited, by reference, path and how, the openers whose
/// trials it is inside, and what it met.
#[derive(Default)]
struct Visit {
    seen: BTreeSet<(usize, ModelPath, Visited)>,
    inside: Vec<ModelPath>,
    met: Met,
}

impl Visit {
    /// A visit of its own inside the openers this one is inside.
    fn apart(&self) -> Visit {
        Visit {
            inside: self.inside.clone(),
            ..Visit::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Visited {
    Node,
    Declaration,
    Deferred,
}

/// The walks back from the reads of one chain: each place its edited
/// snapshot holds, with the reference it holds in and inside, the openers
/// among them, the steps it replaced, and the edit's artifacts in each
/// trace met so far.
struct Walk<'c, 'r> {
    chain: &'c Chain<'r>,
    holds: &'c BTreeMap<ModelPath, usize>,
    held: &'c BTreeMap<ModelPath, usize>,
    replaced: &'c BTreeMap<String, BTreeSet<Step>>,
    artifacts: BTreeMap<usize, EditArtifacts>,
}

/// A key for `reference` in a walk's records.
fn key(reference: &Reference) -> usize {
    std::ptr::from_ref(reference) as usize
}

impl<'r> Walk<'_, 'r> {
    /// Walks back from the node at `path` of `stack[0]`, the references
    /// outward from it following.
    fn node(&mut self, stack: &[&'r Reference], path: &ModelPath, via: Via, visit: &mut Visit) {
        if visit.met.excluded {
            return;
        }
        if let Some(within) = self.holds.get(path) {
            if stack.iter().any(|reference| key(reference) == *within) {
                visit.met.held.insert(path.clone());
                visit.met.held_opener |= self.held.contains_key(path);
            } else {
                visit.met.escaped.insert(path.clone());
            }
            return;
        }
        let here = stack[0];
        let artifacts = self.artifacts_in(here);
        let changed = artifacts.readers.contains(path)
            || artifacts.unsupposed.contains(path)
            || (via == Via::Read && artifacts.read_edited.contains(path));
        if changed {
            visit.met.excluded = true;
            return;
        }
        if !visit.seen.insert((key(here), path.clone(), Visited::Node)) {
            return;
        }
        let kind = here.declared(path).map(|decl| decl.kind);
        if !matches!(kind, Some(ToyKind::Solve(_) | ToyKind::Probe)) {
            return self.sources(stack, sources(here, path), visit);
        }
        if self.chain.links().iter().any(|link| link.opener == path) {
            visit.met.excluded = true;
        } else if !visit.inside.contains(path) {
            if here.trials(path).is_empty() {
                self.deferred(stack, path, visit);
            } else {
                visit.met.follower = true;
                self.sources(stack, sources(here, path), visit);
                self.trials(stack, path, visit);
            }
        }
    }

    /// Walks back from each of `sources`, met in `stack[0]`.
    fn sources(
        &mut self,
        stack: &[&'r Reference],
        sources: impl IntoIterator<Item = Source<'r>>,
        visit: &mut Visit,
    ) {
        for source in sources {
            match source {
                Source::Read(place) => self.node(stack, place, Via::Read, visit),
                Source::Parent(parent) => self.node(stack, &parent, Via::Parent, visit),
                Source::Declaration(path) => self.declaration(stack, path, visit),
            }
        }
    }

    /// Walks back from the declaration alone of the node at `path`: one the
    /// edit replaced, or a sibling instance of one, is not the trial's.
    fn declaration(&mut self, stack: &[&'r Reference], path: &ModelPath, visit: &mut Visit) {
        let here = stack[0];
        if self.holds.contains_key(path) || self.artifacts_in(here).unsupposed.contains(path) {
            visit.met.excluded = true;
            return;
        }
        if visit
            .seen
            .insert((key(here), path.clone(), Visited::Declaration))
        {
            self.sources(stack, declaration_sources(here, path), visit);
        }
    }

    /// Walks back from the reads of each trial the opener at `opener` ran
    /// in `stack[0]`.
    fn trials(&mut self, stack: &[&'r Reference], opener: &ModelPath, visit: &mut Visit) {
        visit.inside.push(opener.clone());
        for trial in stack[0].trials(opener) {
            let mut inner = vec![trial.reference()];
            inner.extend_from_slice(stack);
            for place in trial.read_places().iter().flatten() {
                self.node(&inner, place, Via::Read, visit);
            }
        }
        visit.inside.pop();
    }

    /// Walks back over the opener at `opener`, which `stack[0]` deferred,
    /// where it was worked out: the nearest reference outward that its
    /// work reached a place in or that ran its trials.
    fn deferred(&mut self, stack: &[&'r Reference], opener: &ModelPath, visit: &mut Visit) {
        let worked_out = stack.iter().enumerate().skip(1).find(|(_, reference)| {
            !reference.reached_by(opener).is_empty() || !reference.trials(opener).is_empty()
        });
        let Some((at, worked)) = worked_out else {
            visit.met.excluded = true;
            return;
        };
        visit.met.deferred_outward |= at + 1 < stack.len();
        if !visit
            .seen
            .insert((key(worked), opener.clone(), Visited::Deferred))
        {
            return;
        }
        let outer = &stack[at..];
        let mut before = visit.apart();
        self.sources(outer, sources(*worked, opener), &mut before);
        let mut through = visit.apart();
        self.trials(outer, opener, &mut through);
        let looped: BTreeSet<ModelPath> = through
            .met
            .escaped
            .iter()
            .filter(|place| self.loops_through(opener, place, &before.met))
            .cloned()
            .collect();
        through.met.escaped.retain(|place| !looped.contains(place));
        visit.met.on_loop |= !looped.is_empty();
        visit.met.absorb(before.met);
        visit.met.absorb(through.met);
    }

    /// Whether the deferred opener at `deferred`, whose trials met `place`
    /// further out than it holds and whose work before its view met
    /// `before`, is on a loop with the opener of a link supposing `place`.
    fn loops_through(&self, deferred: &ModelPath, place: &ModelPath, before: &Met) -> bool {
        if before.held.contains(place) || before.escaped.contains(place) {
            return false;
        }
        self.chain.links().iter().enumerate().any(|(at, link)| {
            link.trial.supposed().any(|supposed| supposed == place)
                && !taken_in(self.chain.ran_in(at), link.opener).contains(deferred)
        })
    }

    /// The edit's artifacts in `reference`.
    fn artifacts_in(&mut self, reference: &Reference) -> &EditArtifacts {
        self.artifacts.entry(key(reference)).or_insert_with(|| {
            let held = self.holds.keys().cloned().collect();
            edit_artifacts(reference, &held, self.replaced)
        })
    }
}

mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::super::design::*;
    use super::super::edited_snapshot::EditedSnapshot;
    use super::super::reference::Reference;
    use super::super::single_view_reads;
    use super::super::trial_tree::{Chain, chains};
    use super::super::under_probe::{defer, follow, in_pair, k, m, n2, p, q, s2, s3, three_views};
    use super::super::under_r::{at, probed, r, read};
    use super::{Compared, Nesting, compared};
    use crate::constant::constant_of;
    use crate::toy;

    /// The chains under the probe r/p whose openers are `openers`,
    /// outermost first.
    fn chains_of<'r>(reference: &'r Reference, openers: &[ModelPath]) -> Vec<Chain<'r>> {
        chains(reference, &p())
            .into_iter()
            .filter(|chain| chain.links().iter().map(|link| link.opener).eq(openers))
            .collect()
    }

    /// What `chain`'s edited snapshot speaks for, with S2 held at the
    /// solution n2 = 3 where `hold_s2`, as taken in by the chain's second
    /// opener, S3.
    fn compared_on(design: &Inputs, chain: &Chain, hold_s2: bool) -> Compared {
        let held_at = [(s2(), constant_of(toy::Solution(vec![toy::Part::Int(3)])))];
        let held = if hold_s2 { &held_at[..] } else { &[] };
        let edited =
            EditedSnapshot::of_chain(design, chain, held).expect("the chain's places are members");
        let taken_in_by_s3 = held.iter().map(|(path, _)| (path.clone(), 1));
        compared(chain, &edited, &taken_in_by_s3.collect())
    }

    /// The places of `compared`'s reads, in order.
    fn places(compared: &Compared) -> Vec<ModelPath> {
        compared
            .reads
            .iter()
            .map(|read| read.place.clone())
            .collect()
    }

    /// The nesting shapes of the read of `place` in `compared`.
    fn nesting_of(compared: &Compared, place: &ModelPath) -> BTreeSet<Nesting> {
        let read = compared.reads.iter().find(|read| read.place == *place);
        read.unwrap_or_else(|| panic!("{place:?} is compared: {compared:?}"))
            .nesting
            .clone()
    }

    #[test]
    fn at_depth_one_reads_reaching_openers_that_followed_the_trial_are_compared() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let [chain] = chains_of(&reference, &[p()])
            .try_into()
            .unwrap_or_else(|_| panic!("the probe tries n = 1 only"));
        let compared = compared_on(&design, &chain, false);
        assert_eq!(places(&compared), [n2(), m(), k()]);
        for place in [n2(), m()] {
            assert_eq!(
                nesting_of(&compared, &place),
                BTreeSet::from([Nesting::ReachedFollower]),
                "{place:?}"
            );
        }
        assert!(compared.reads.iter().all(|read| !read.on_loop));
    }

    #[test]
    fn at_depth_two_a_read_reaching_a_solve_deferred_to_the_probe_trial_is_compared() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s2 = chains_of(&reference, &[p(), s2()]);
        let chain = under_s2.last().expect("S2's last trial, n2 = 1, holds");
        let compared = compared_on(&design, chain, false);
        assert_eq!(places(&compared), [follow(), defer()]);
        assert_eq!(
            nesting_of(&compared, &follow()),
            BTreeSet::from([Nesting::ReachedFollower]),
            "follow reaches S3, which opens its view inside two views"
        );
        assert_eq!(
            nesting_of(&compared, &defer()),
            BTreeSet::from([Nesting::ReachedDeferredFromTwoViews]),
            "defer reaches d's solve, deferred from S2's trial to the probe trial's"
        );
    }

    #[test]
    fn at_depth_three_q_is_compared_its_walk_stopping_at_n2_which_the_chain_holds() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let deepest = chains_of(&reference, &[p(), s2(), s3()]);
        assert_eq!(deepest.len(), 9);
        for chain in &deepest {
            let compared = compared_on(&design, chain, false);
            assert_eq!(places(&compared), [q()]);
            assert_eq!(
                nesting_of(&compared, &q()),
                BTreeSet::from([Nesting::ThreeViewsDeep])
            );
        }
    }

    /// The design of `three_views(false)` with S2's first constraint,
    /// follow, replaced by `follow`.
    fn with_follow(follow: Decl) -> Inputs {
        let mut design = three_views(false);
        let Some(Val::Members(group)) = design.get_mut(&named("group.m")) else {
            panic!("the group's members are an input");
        };
        group.insert(step("follow"), follow);
        design
    }

    /// The design of `three_views(false)` with follow a cell over the
    /// probe's path, passed down from r through elems and its element.
    fn follow_over_the_probe() -> Inputs {
        let mut design = with_follow(cell([passed("probe", [])]));
        let Some(Val::Members(held)) = design.get_mut(&named("r.m")) else {
            panic!("r's members are an input");
        };
        let elems = held.get_mut(&step("elems")).expect("r holds elems");
        elems.bindings.insert(String::from("probe"), read(&["p"]));
        let Some(Val::Decl(group)) = design.get_mut(&named("group")) else {
            panic!("the group's declaration is an input");
        };
        group
            .bindings
            .insert(String::from("probe"), passed("probe", []));
        design
    }

    #[test]
    fn a_read_reaching_an_opener_of_the_chain_is_not_compared() {
        let over_s2 = with_follow(cell([read(&["solve"])]));
        for design in [over_s2, follow_over_the_probe()] {
            let reference = probed(&design, &p());
            let under_s2 = chains_of(&reference, &[p(), s2()]);
            assert!(!under_s2.is_empty(), "S2 ran a trial under the probe's");
            for chain in &under_s2 {
                let compared = compared_on(&design, chain, false);
                assert!(
                    !places(&compared).contains(&follow()),
                    "follow reaches S2 or the probe: {compared:?}"
                );
            }
        }
    }

    #[test]
    fn with_s2_held_q_under_the_probe_s_trial_is_compared_as_reaching_a_held_opener() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s3 = chains_of(&reference, &[p(), s3()]);
        assert_eq!(under_s3.len(), 4);
        for chain in &under_s3 {
            let held = compared_on(&design, chain, true);
            assert_eq!(places(&held), [q()]);
            assert_eq!(
                nesting_of(&held, &q()),
                BTreeSet::from([Nesting::ReachedHeldOpener])
            );
            let unheld = compared_on(&design, chain, false);
            assert!(
                places(&unheld).is_empty(),
                "without S2 held, q reaches S2, whose trials read m, which the chain holds \
                 at S3's candidate but S2's trials saw S3 choose: {unheld:?}"
            );
        }
    }

    #[test]
    fn with_the_pair_ka_in_a_s_trial_reaches_a_loop() {
        let design = three_views(true);
        let reference = probed(&design, &p());
        let under_a = chains_of(&reference, &[p(), in_pair("a")]);
        assert!(!under_a.is_empty(), "a ran a trial under the probe's");
        for chain in &under_a {
            let compared = compared_on(&design, chain, false);
            let ka = compared
                .reads
                .iter()
                .find(|read| read.place == in_pair("ka"))
                .unwrap_or_else(|| panic!("ka is compared: {compared:?}"));
            assert!(
                ka.on_loop,
                "b, deferred, reads au, which a's trial holds, and neither took the other in"
            );
        }
    }

    #[test]
    fn a_chain_with_a_what_if_link_selects_what_one_view_does() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"]), constant(int(10))])),
                (
                    "p",
                    probe(
                        input("problem"),
                        [read(&["n"])],
                        [read(&["over_n"]), read(&["n"])],
                    ),
                ),
            ],
            [
                (named("n0"), int(1)),
                (named("problem"), problem([vec![Part::Int(2)]], 2)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let all = chains(&reference, &at(&["p"]));
        let [chain] = &all[..] else {
            panic!("the probe tries one candidate and nothing opens inside it");
        };
        let edited = EditedSnapshot::of_chain(&design, chain, &[]).expect("n is a member");
        let by_chain = compared(chain, &edited, &BTreeMap::new());
        let one_view = single_view_reads::compared(chain.innermost().trial, &p(), &edited);
        let by_chain_reads: Vec<(usize, ModelPath)> = by_chain
            .reads
            .iter()
            .map(|read| (read.constraint, read.place.clone()))
            .collect();
        let one_view_reads: Vec<(usize, ModelPath)> = one_view
            .reads
            .iter()
            .map(|read| (read.constraint, read.place.clone()))
            .collect();
        assert!(!one_view_reads.is_empty(), "over_n is compared");
        assert_eq!(by_chain_reads, one_view_reads);
        assert_eq!(by_chain.shapes, one_view.shapes);
        let plain = |read: &super::Read| !read.on_loop && read.nesting.is_empty();
        assert!(by_chain.reads.iter().all(plain));
    }
}
