//! A final answer as an index files it, and what it read (contract 4.4):
//! the entry, each place it read with the content it read there, where it
//! stands in the order a confirmation takes inherited entries in, and
//! which of its reads link it as a reader of what it read and which are
//! back reads.

use std::sync::Arc;

use crate::content::Content;
use crate::declaration::Declaration;
use crate::declared_children::{ChildDeclarations, RunDeclarers};
use crate::dependence::Dependence;
use crate::engine::EngineUse;
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::input::InputKey;
use crate::key::Key;
use crate::outcome::{Erased, Outcome};
use crate::path_table::{PathId, PathTable};
use crate::previous::KeptState;
use crate::produced::Claim;
use crate::rested_on::{Read, Site, Trials};
use crate::step::Step;

/// A place an answer read (contract 4.4), as its index entry records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// Its own declaration: read from its parent's answer at its step, or,
    /// for a root, from its snapshot input.
    OwnDeclaration,
    /// A node, the declaration of a declarer a passed binding was read
    /// through (PRD 13.2 point 30), or a snapshot input.
    Read(Read),
}

/// What an answer read, in the order it read it, each place with the
/// content it read there.
pub(crate) type Reads = Arc<[(Place, Content)]>;

/// What an answer that read only its own declaration read: that
/// declaration, of `content`.
pub(crate) fn own_declaration(content: Content) -> Reads {
    Arc::new([(Place::OwnDeclaration, content)])
}

/// Where an entry stands in the order a confirmation takes inherited
/// entries in (contract 4.4): every entry lies after each entry it read, by
/// its height, and the order it was filed in breaks ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Order {
    pub height: u64,
    pub seq: u64,
}

/// Whether the run that produced an answer opened a view, or the lookup
/// that found it checked what a view-opener's trials rested on; and, where
/// it did, what they rested on and what its views read outside them, none
/// where its trials could not be recorded.
#[derive(Clone)]
pub(crate) enum Views {
    NoneOpened,
    Opened(Option<Trials>),
}

/// A path's final answer: its outcome, its content and, when a body
/// produced it, the declaration of the node that body ran for and each
/// child that run declared, with its declaration (contract 7.1); the level
/// of the deepest substitution it depended on, which is never above its
/// state's own; what it read, and what any views it opened read outside
/// them; where it stands in its index; what keeps a new snapshot from
/// inheriting it; which of its ancestors' runs declared the way down
/// to it, which says which of its reads are back reads; and the outside
/// engines of the sections its run asked for or its lookup passed.
#[derive(Clone)]
pub(crate) struct Entry {
    pub outcome: Outcome<Erased>,
    pub declaration: Option<Arc<Declaration>>,
    pub content: Content,
    pub children_declared: ChildDeclarations,
    pub dependence: Dependence,
    pub reads: Reads,
    /// Its place in the order answers are filed in the core's indexes,
    /// given when it is filed.
    pub seq: u64,
    /// One past the greatest height among the entries of its index at the
    /// places it read, an input or a place with no entry counting none;
    /// given when it is filed, and raised as what it read comes to lie
    /// higher.
    pub height: u64,
    /// Whether something that lies above it in the order of keys may change
    /// it, so that its height does not say when it is as it was (contract
    /// 4.4, 7.1). What a child a run declared reads of its declaration is a
    /// back read, which counts for no height, so the child, and whatever
    /// reads it, can lie below the run's node, which may yet declare it
    /// otherwise. The mark says that this entry read, directly or through
    /// others, a node at or under a child that a run declared, other than
    /// its own run or one that declared the way down to it, which
    /// `run_declarers` tells of. Like the height, it is given when the
    /// entry is filed and set as what it read comes to carry it; it stays
    /// until the entry is filed again, which can only make a confirmation
    /// more careful.
    ///
    /// Whoever lets an entry be made dirty, or answered again, by one that
    /// does not lie below it, sets this mark on it where it is filed
    /// (`Index::file`): a confirmation then settles nothing on its strength
    /// while anything else is unsettled, and what reads it, directly or
    /// through others, carries the mark too.
    pub may_change_from_above: bool,
    pub views: Views,
    pub run_declarers: RunDeclarers,
    /// The claim of the result it answers with (contract 5.6), as its run
    /// made it, or as the store holds it where a lookup found it: what the
    /// opener of a view it is under takes in from it. None for an answer
    /// no body produced, which the core works out from what was read (a
    /// supposed value, a cycle, a declaration's failure or absence), and
    /// for one taken from the state its view was opened in, which the
    /// views read outside them.
    pub claim: Option<Claim>,
    /// The state kept beside the result it answers with (contract 5.7):
    /// what its run kept, or what the store holds beside the result. None
    /// for an answer no body produced.
    pub kept: Option<KeptState>,
    /// Whether the run that produced the result it answers with asked for
    /// last time, given something or not (contract 5.6, as ruled,
    /// esc-10573-3): as that run noted it, or as the store holds it where
    /// a lookup found it, and no for an answer no body produced or one
    /// taken from the state its view was opened in, as with `claim`.
    pub asked_last_time: bool,
    /// The key of the stored result it answers with: where the store
    /// keeps its run's result, as the store reports it, or where a lookup
    /// found the result. None for an answer no body produced, for a run
    /// filed nowhere (contract 6), for one whose result the store returned
    /// unfiled, and for one the children setting turned into a failure.
    /// While an entry of an open index has it, the failure or absent
    /// outcome stored there is kept from a trim (contract 5.5).
    pub stored_at: Option<Key>,
    /// The outside engine of each section the run that produced it asked
    /// for, or each section step the lookup that found it passed, in
    /// order, as its core's resources state them: what the record of a
    /// view-opener's trials takes in from it where it depended (contract 6).
    /// None for an answer no body produced.
    pub engines: Arc<[EngineUse]>,
}

impl Entry {
    /// An answer no body produced: it has no declaration, declared no
    /// children and read nothing. Every other answer is built from it, so
    /// that its place in its index, which only filing gives, is never set
    /// by whoever makes the answer.
    pub fn settled(outcome: Outcome<Erased>, content: Content, dependence: Dependence) -> Self {
        Self {
            outcome,
            declaration: None,
            content,
            children_declared: ChildDeclarations::none(),
            dependence,
            reads: Arc::new([]),
            seq: 0,
            height: 0,
            may_change_from_above: false,
            views: Views::NoneOpened,
            run_declarers: RunDeclarers::default(),
            claim: None,
            kept: None,
            asked_last_time: false,
            stored_at: None,
            engines: Arc::new([]),
        }
    }

    pub fn order(&self) -> Order {
        Order {
            height: self.height,
            seq: self.seq,
        }
    }

    /// Whether something that lies above this entry may change it, other
    /// than the node at `reader`, which read it, and those at `others`: it
    /// carries the mark, or another run declared the way down to it.
    pub fn may_change_beyond(&self, others: &RunDeclarers, reader: PathId) -> bool {
        self.may_change_from_above || self.run_declarers.any_beyond(others, reader)
    }

    /// Whether a new snapshot may inherit it (contract 4.4, 7.1, PRD
    /// 12.2): not if it read nothing, being a fact about paths found on the
    /// waits, a ring's "cycle", which nothing confirms; nor if it opened a
    /// view without a record of what its views read outside them, which a
    /// confirmation reads after its own reads. A node whose run declared
    /// children is inherited, and so is what lies at and under those
    /// children.
    pub fn is_inheritable(&self) -> bool {
        let recorded = match &self.views {
            Views::NoneOpened => true,
            Views::Opened(trials) => trials.is_some(),
        };
        !self.reads.is_empty() && recorded
    }

    /// The step at which `node` lies one step below `at`, where the run or
    /// lookup that produced this entry, the answer at `at`, declared a
    /// child; none otherwise. A read of `node` by this entry is a read of
    /// that child.
    pub fn declared_child<'a>(
        &self,
        at: PathId,
        node: PathId,
        paths: &'a PathTable,
    ) -> Option<&'a Step> {
        let (parent, step) = paths.parent(node)?;
        (parent == at && self.children_declared.contains(step)).then_some(step)
    }

    /// Whether the run that produced it opened a view, or the lookup that
    /// found it checked what a view-opener's trials rested on.
    pub fn opened_view(&self) -> bool {
        matches!(self.views, Views::Opened(_))
    }

    /// What its views read outside them, if it opened any and that was
    /// recorded; nothing otherwise.
    pub fn outside(&self) -> &[(Site, Content)] {
        match &self.views {
            Views::Opened(Some(trials)) => &trials.outside,
            Views::NoneOpened | Views::Opened(None) => &[],
        }
    }

    /// The members of the record of what its trials rested on, each as the
    /// place it names from this answer's path, in the order first read, if
    /// it opened a view and that was recorded; nothing otherwise.
    pub fn rested_on(&self) -> &[Read] {
        match &self.views {
            Views::Opened(Some(trials)) => &trials.members,
            Views::NoneOpened | Views::Opened(None) => &[],
        }
    }

    /// The answer of the node declared `declaration` at a path its view
    /// supposes: the supposed outcome, which depended on the substitution
    /// that supposes it, at that substitution's level.
    pub fn supposed(supposed: &Supposed, level: Dependence, declaration: Arc<Declaration>) -> Self {
        Self {
            declaration: Some(declaration),
            ..Self::settled(supposed.outcome.clone(), supposed.content, level)
        }
    }
}

/// An outcome a view supposes at a path, with its content.
#[derive(Clone)]
pub(crate) struct Supposed {
    pub outcome: Outcome<Erased>,
    pub content: Content,
}

/// The site each read of `entry`, the answer at `path`, names, then each
/// site its views read outside them: its own declaration is a read of its
/// parent's answer, or of a root's snapshot input.
pub(crate) fn read_keys<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    let own = own_read_keys(path, entry, paths).map(Site::Read);
    own.chain(outside_read_keys(entry))
}

/// Each site `entry`'s views read outside them.
fn outside_read_keys(entry: &Entry) -> impl Iterator<Item = Site> + '_ {
    entry.outside().iter().map(|(site, _)| site.clone())
}

/// The place each read of `entry`, the answer at `path`, names, as
/// `read_keys` gives it, but for what its views read outside them.
fn own_read_keys<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Read> + 'a {
    let places = entry.reads.iter();
    places.map(move |(place, _)| own_read_key(path, place, paths))
}

/// The place a read at `place` by the answer at `path` names, as
/// `own_read_keys` gives it.
fn own_read_key(path: PathId, place: &Place, paths: &PathTable) -> Read {
    match place {
        Place::OwnDeclaration => match paths.parent(path) {
            Some((parent, _)) => Read::Node(parent),
            None => {
                let root = paths
                    .as_root(path)
                    .expect("a path with no parent is a root");
                Read::Input(InputKey::Root(root.clone()))
            }
        },
        Place::Read(read) => read.clone(),
    }
}

/// Each read of `entry`, the answer at `path`, as `read_keys` names it,
/// with whether it is a back read: its own declaration where its parent's
/// run declared its step, or the declaration of an ancestor whose run
/// declared the next step down toward it. A run reads the child it
/// declares, so a back read is the one way a read can lead back to a
/// reader of the entry; it keeps nothing and links the entry as no reader.
/// What its views read outside them is a back read where it is such an
/// ancestor or its declaration.
pub(crate) fn classified_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = (Site, bool)> + 'a {
    (0..).map_while(move |at| classified_read(path, entry, paths, at))
}

/// How many reads `classified_reads` gives for `entry`: one for each of
/// its own reads, and one for each site its views read outside them.
pub(crate) fn classified_count(entry: &Entry) -> usize {
    entry.reads.len() + entry.outside().len()
}

/// The read at place `at` of those `classified_reads` gives for `entry`,
/// the answer at `path`, with whether it is a back read; none past the
/// last. Each is worked out alone, so that a loop can take an entry's
/// reads one step at a time.
pub(crate) fn classified_read(
    path: PathId,
    entry: &Entry,
    paths: &PathTable,
    at: usize,
) -> Option<(Site, bool)> {
    let declarers = &entry.run_declarers;
    let Some((place, _)) = entry.reads.get(at) else {
        let (site, _) = entry.outside().get(at - entry.reads.len())?;
        let back = kept_path(site).is_some_and(|node| declarers.contains(node));
        return Some((site.clone(), back));
    };
    let read = own_read_key(path, place, paths);
    let back = match (place, &read) {
        (Place::OwnDeclaration, _) => paths
            .parent(path)
            .is_some_and(|(parent, _)| declarers.contains(parent)),
        (Place::Read(_), Read::Declaration(declarer)) => declarers.contains(*declarer),
        (Place::Read(_), Read::Node(_) | Read::Input(_)) => false,
    };
    Some((Site::Read(read), back))
}

/// The reads of `entry`, the answer at `path`, that link it: every one but
/// its back reads.
pub(crate) fn linked_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    classified_reads(path, entry, paths).filter_map(|(read, back)| (!back).then_some(read))
}

/// The back reads of `entry`, the answer at `path`.
pub(crate) fn back_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    classified_reads(path, entry, paths).filter_map(|(read, back)| back.then_some(read))
}

/// The path a read of `site` keeps: the node read, the declarer whose
/// declaration was read, or the node whose run's children were read; a
/// snapshot input is no path.
pub(crate) fn kept_path(site: &Site) -> Option<PathId> {
    match site {
        Site::Read(Read::Node(path) | Read::Declaration(path)) | Site::Children(path) => {
            Some(*path)
        }
        Site::Read(Read::Input(_)) => None,
    }
}

impl Fingerprinted for Place {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Place::OwnDeclaration => {
                canon.tag("own declaration");
                Ok(())
            }
            Place::Read(read) => canon.tag("read").item(read),
        }
    }
}

impl Fingerprinted for Views {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Views::NoneOpened => {
                canon.tag("no view");
                Ok(())
            }
            Views::Opened(trials) => canon.tag("views").item(trials),
        }
    }
}

/// An entry, its outcome named by its content; an entry with state kept
/// beside it is never described.
impl Fingerprinted for Entry {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Entry {
            outcome: _,
            declaration,
            content,
            children_declared,
            dependence,
            reads,
            seq,
            height,
            may_change_from_above,
            views,
            run_declarers,
            claim,
            kept,
            asked_last_time,
            stored_at,
            engines,
        } = self;
        canon.quiet(kept.is_none())?;
        canon.item(declaration)?;
        canon.item(content)?;
        canon.item(children_declared)?;
        canon.item(dependence)?;
        canon.item(reads)?;
        canon.serial(Serial::Filed(*seq)).number(*height);
        canon.flag(*may_change_from_above);
        canon.item(views)?;
        canon.item(run_declarers)?;
        canon.item(claim)?;
        canon.flag(*asked_last_time);
        canon.item(stored_at)?;
        canon.item(engines)
    }
}

impl Fingerprinted for Order {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Order { height, seq } = self;
        canon.number(*height).serial(Serial::Filed(*seq));
        Ok(())
    }
}
