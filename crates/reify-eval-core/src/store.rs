//! The store (contract 4.2, 5.1): a decision tree from key to what was
//! read next there, to the records of what a view-opener's trials rested
//! on (contract 6), or to the result filed there. Each entry knows the key
//! it was reached from. It owns its results until they are trimmed (5.5).

use std::collections::{BTreeMap, btree_map};
use std::sync::Arc;

use crate::charge::{Charge, Cost, Freeing};
use crate::content::Content;
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial, StoredValues};
use crate::key::{Chain, Key, Passed};
use crate::kind_id::KindId;
use crate::outcome::{Erased, Outcome};
use crate::previous::KeptState;
use crate::produced::Claim;
use crate::rested_on::RestedOn;
use crate::unrepeatable::{Mark, Origin, Unrepeatable};
use crate::wanted::Wanted;

/// A result as the store holds it: the kind that produced it, its outcome,
/// its content, what its body claimed of it, the state its run kept
/// beside it (contract 5.7), which is not part of its content and goes
/// with it, the bytes its kind states its value costs the store
/// (`Kind::size`; none for a failure or an absent outcome, which
/// `charge` prices), and whether its run asked for last time, which
/// enters neither its key nor its content and goes with it too.
#[derive(Clone)]
pub struct StoredResult {
    pub(crate) kind: KindId,
    pub(crate) outcome: Outcome<Erased>,
    pub(crate) content: Content,
    pub(crate) claim: Claim,
    pub(crate) kept: Option<KeptState>,
    pub(crate) value_bytes: u64,
    pub(crate) asked_last_time: bool,
}

impl StoredResult {
    /// What the result holds that costs the store.
    pub(crate) fn cost(&self) -> Cost {
        Cost::of(&self.outcome, self.value_bytes, self.kept.as_ref())
    }

    /// The id of the kind whose body produced the result.
    pub fn kind(&self) -> KindId {
        self.kind
    }

    /// Whether the result is claimed deterministic (contract 5.6): its
    /// body's claim, except that a view-opener whose trials took a result
    /// that is not deterministic, or one whose run asked for last time, is
    /// not deterministic, whatever its body claims (as ruled, esc-10573-3).
    /// A run that asked for last time and was given nothing keeps its
    /// body's claim; the opener whose trials took its result does not. A
    /// result with no claim is not.
    pub fn deterministic(&self) -> bool {
        self.claim == Claim::Deterministic
    }

    /// The result's value, borrowed for the call that shows it; none for a
    /// failure or an absent outcome, which hold nothing.
    pub fn value(&self) -> Option<&Erased> {
        match &self.outcome {
            Outcome::Value(value) => Some(&**value),
            Outcome::Failure(_) | Outcome::Absent => None,
        }
    }
}

#[derive(Clone)]
pub(crate) enum Stored {
    /// The read request a body made at this key.
    Next(Arc<[Wanted]>),
    /// The records of what the trials of a view-opener that first read
    /// through a view at this key rested on, oldest first; each one's
    /// result is filed at the key after it.
    RestedOn(Vec<Arc<RestedOn>>),
    Result(StoredResult),
}

#[derive(Clone)]
struct Entry {
    /// The key this one is a step on from; none at a recipe's key.
    parent: Option<Key>,
    stored: Stored,
}

/// Results filed under their keys, to build a core on (`Builder::on_store`)
/// and to take from one (`Core::into_store`, `Core::selected_store`).
#[derive(Default)]
pub struct Store {
    tree: BTreeMap<Key, Entry>,
    /// What the results filed cost, in bytes.
    charge: Charge,
    /// What the store notes of each result filed.
    marks: BTreeMap<Key, Marks>,
    /// How many times a result has been reached: the store's own clock.
    reached: u64,
    unrepeatable: Unrepeatable,
}

/// What the store notes of a result it holds: where it has been reached,
/// and what it counts for among the unrepeatable contents.
#[derive(Clone)]
struct Marks {
    reach: Reach,
    unrepeatable: Mark,
}

/// What a run's node answers with once its result has been offered to the
/// store: the result the store keeps at a key, with that key; or the
/// run's own result, which the store did not file. An index entry that
/// answers with a stored result remembers its key
/// (`index::Entry::stored_at`), which is what keeps a failure or an absent
/// result from a trim (contract 5.5).
pub(crate) enum Answering {
    /// The result the store keeps at the key: the first filed there.
    At(Key, StoredResult),
    /// The run's own result, filed nowhere: where its key holds a request
    /// or records, or where the run is not filed at all.
    Unfiled(StoredResult),
}

impl Answering {
    /// The result answered with, and the key the store keeps it at; none
    /// for a result the store did not file.
    pub(crate) fn into_parts(self) -> (StoredResult, Option<Key>) {
        match self {
            Answering::At(key, result) => (result, Some(key)),
            Answering::Unfiled(result) => (result, None),
        }
    }
}

/// What filing a result tells the store beside it: whether the filing
/// run's state is outside every view, and what its content is made of.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Filing {
    pub outside_views: bool,
    pub origin: Origin,
}

/// Where a stored result has been reached, by the run that filed it or by
/// a lookup that took it (contract 5.5, 6): whether ever outside every
/// view, and when last, by the store's count of reaches. Ordered as the
/// store trims: never reached outside views first (contract 5.5), then,
/// by the store's own choice, least recently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Reach {
    outside_views: bool,
    last: u64,
}

impl Store {
    /// What the results filed cost the store, in bytes (contract 7.6):
    /// each allocation they hold once.
    pub(crate) fn size(&self) -> u64 {
        self.charge.total()
    }

    /// What removing filed results one after another would free, worked
    /// out before any is removed.
    pub(crate) fn freeing(&self) -> Freeing<'_> {
        self.charge.freeing()
    }

    /// Charges every result filed afresh, as `charge` prices it.
    pub(crate) fn recount(&mut self) {
        let mut charge = Charge::default();
        for (_, result, _) in self.results() {
            charge.add(&result.cost());
        }
        self.charge = charge;
    }

    pub(crate) fn probe(&self, key: Key) -> Option<&Stored> {
        self.tree.get(&key).map(|entry| &entry.stored)
    }

    /// Files `result` at the end of `chain`, with each request on the way,
    /// and returns the result kept there, with its key (contract 5.6, at
    /// most one result per key is live). What is already filed at a key
    /// stays: the first result filed there wins, and is returned; where
    /// what is filed there is no result, `result` is returned unfiled.
    pub(crate) fn file(&mut self, chain: Chain, result: StoredResult, filing: Filing) -> Answering {
        let (passed, end, read) = chain.into_parts();
        let parent = self.file_passed(passed);
        self.file_result(end, parent, result, filing, read)
    }

    /// Files `result`, which a view-opener's run produced, after `rested_on`,
    /// the record of what its trials rested on: each request of `chain`
    /// before its first read through a view, the record at the key of that
    /// read, and the result at the key after the record. A record is added
    /// after those already at the key unless an equal one is there, whose
    /// result stays; past `alternatives` records the oldest leave, each
    /// with its result. Returns the result kept after the record, with its
    /// key, as `file` does; `result` unfiled where nothing is filed, with
    /// no record kept or where the key of the first read through a view
    /// holds no records.
    pub(crate) fn file_rested_on(
        &mut self,
        chain: Chain,
        rested_on: RestedOn,
        result: StoredResult,
        alternatives: Option<usize>,
        filing: Filing,
    ) -> Answering {
        if alternatives == Some(0) {
            return Answering::Unfiled(result);
        }
        let (passed, viewed_at, mut read) = chain.into_parts();
        read.extend(rested_on.members().iter().map(|(_, content)| *content));
        let parent = self.file_passed(passed);
        let after = rested_on.key_after(viewed_at);
        let entry = self.tree.entry(viewed_at).or_insert(Entry {
            parent,
            stored: Stored::RestedOn(Vec::new()),
        });
        let Stored::RestedOn(records) = &mut entry.stored else {
            return Answering::Unfiled(result);
        };
        let mut displaced = Vec::new();
        if !records
            .iter()
            .any(|record| record.key_after(viewed_at) == after)
        {
            records.push(Arc::new(rested_on));
            let past = alternatives.map_or(0, |kept| records.len().saturating_sub(kept));
            displaced = records.drain(..past).collect();
        }
        let mut unreachable = Vec::new();
        for record in displaced {
            if let Some((_, gone)) = self.remove_result(record.key_after(viewed_at)) {
                unreachable.extend(gone);
            }
        }
        let answering = self.file_result(after, Some(viewed_at), result, filing, read);
        self.remove_results(unreachable);
        answering
    }

    /// Files `result` at `key` unless something is filed there, and
    /// returns the result kept there, at `key`: the first filed; or
    /// `result` unfiled, where what is filed there is no result. The result
    /// kept is reached by the filing run, outside views or not as `filing`
    /// says. A result filed is counted among the unrepeatable contents by
    /// its origin and `read`, the contents its key holds.
    fn file_result(
        &mut self,
        key: Key,
        parent: Option<Key>,
        result: StoredResult,
        filing: Filing,
        read: Vec<Content>,
    ) -> Answering {
        let kept = match self.tree.entry(key) {
            btree_map::Entry::Vacant(vacant) => {
                self.charge.add(&result.cost());
                let unrepeatable = self
                    .unrepeatable
                    .file(key, result.content, filing.origin, read);
                let reach = Reach {
                    outside_views: false,
                    last: 0,
                };
                self.marks.insert(
                    key,
                    Marks {
                        reach,
                        unrepeatable,
                    },
                );
                vacant.insert(Entry {
                    parent,
                    stored: Stored::Result(result.clone()),
                });
                result
            }
            btree_map::Entry::Occupied(filed) => match &filed.get().stored {
                Stored::Result(kept) => kept.clone(),
                Stored::Next(_) | Stored::RestedOn(_) => return Answering::Unfiled(result),
            },
        };
        self.mark_reached(key, filing.outside_views);
        Answering::At(key, kept)
    }

    /// Notes that a lookup took the result at `key`, outside views or not
    /// as `outside_views` says.
    pub(crate) fn reached(&mut self, key: Key, outside_views: bool) {
        if let Some(Stored::Result(_)) = self.probe(key) {
            self.mark_reached(key, outside_views);
        }
    }

    fn mark_reached(&mut self, key: Key, outside_views: bool) {
        self.reached += 1;
        let reach = &mut self
            .marks
            .get_mut(&key)
            .expect("a result filed has its marks")
            .reach;
        reach.outside_views |= outside_views;
        reach.last = self.reached;
    }

    /// Removes the result at `key`, if one is filed there, and gives its
    /// entry's parent, with the keys of the stored results no lookup can
    /// reach once it is gone (`Unrepeatable::remove`); what leads to it
    /// stays.
    fn remove_result(&mut self, key: Key) -> Option<(Option<Key>, Vec<Key>)> {
        let Some(Entry {
            parent,
            stored: Stored::Result(result),
        }) = self.tree.remove(&key)
        else {
            return None;
        };
        self.charge.remove(&result.cost());
        let marks = self
            .marks
            .remove(&key)
            .expect("a result filed has its marks");
        let unreachable = self.unrepeatable.remove(key, &marks.unrepeatable);
        Some((parent, unreachable))
    }

    /// Files each request of `passed` at its key, in order, returning the
    /// last key.
    fn file_passed(&mut self, passed: Vec<Passed>) -> Option<Key> {
        let mut parent = None;
        for Passed { key, wanted } in passed {
            self.insert(key, parent, Stored::Next(wanted));
            parent = Some(key);
        }
        parent
    }

    pub(crate) fn clear(&mut self) {
        self.tree.clear();
        self.charge = Charge::default();
        self.marks.clear();
        self.unrepeatable = Unrepeatable::default();
    }

    /// Each result filed, with its key and where it has been reached, in
    /// key order.
    pub(crate) fn results(&self) -> impl Iterator<Item = (Key, &StoredResult, Reach)> {
        self.tree
            .iter()
            .filter_map(|(key, entry)| match &entry.stored {
                Stored::Result(result) => Some((*key, result, self.marks[key].reach)),
                Stored::Next(_) | Stored::RestedOn(_) => None,
            })
    }

    /// Removes the result at each of `keys` where one is filed, with each
    /// entry on the way up to it that then leads to nothing: a request no
    /// other entry is filed after, the record of what a view-opener's
    /// trials rested on that the result was filed after, and the records'
    /// entry once it holds none. With it goes, in turn, each stored result
    /// no lookup can reach once it is gone (`Unrepeatable::remove`),
    /// whatever holds it. Returns how many results it removed. Given no
    /// keys, it returns at once, without counting what each entry leads
    /// to: every view-opener's filing calls it, mostly with none.
    pub(crate) fn remove_results(&mut self, keys: impl IntoIterator<Item = Key>) -> u64 {
        let mut queue: Vec<Key> = keys.into_iter().collect();
        if queue.is_empty() {
            return 0;
        }
        let mut leads_to = self.children();
        let mut removed = 0;
        while let Some(key) = queue.pop() {
            let Some((parent, unreachable)) = self.remove_result(key) else {
                continue;
            };
            removed += 1;
            self.let_go_upward(key, parent, &mut leads_to);
            queue.extend(unreachable);
        }
        removed
    }

    /// How many entries are filed a step on from each key that has any.
    fn children(&self) -> BTreeMap<Key, usize> {
        let mut children = BTreeMap::new();
        for parent in self.tree.values().filter_map(|entry| entry.parent) {
            *children.entry(parent).or_default() += 1;
        }
        children
    }

    /// Takes `gone`, just removed, out of what `parent` and each key above
    /// it lead to, as `children` counts it, removing each that then leads
    /// to nothing; a record `gone` was filed after leaves its entry.
    fn let_go_upward(
        &mut self,
        mut gone: Key,
        mut parent: Option<Key>,
        children: &mut BTreeMap<Key, usize>,
    ) {
        while let Some(at) = parent {
            let count = children
                .get_mut(&at)
                .expect("an entry's parent counts it among its children");
            *count -= 1;
            let entry = self
                .tree
                .get_mut(&at)
                .expect("what an entry is filed after stays while it leads to the entry");
            if let Stored::RestedOn(records) = &mut entry.stored {
                records.retain(|record| record.key_after(at) != gone);
            }
            if *count > 0 {
                return;
            }
            children.remove(&at);
            parent = entry.parent;
            self.tree.remove(&at);
            gone = at;
        }
    }

    /// A new store of each result `keep` accepts, in key order, with every
    /// request on the chain that leads to it, found by following parent
    /// keys up to its recipe's key. Outcomes are shared, not copied.
    pub(crate) fn selected(&self, mut keep: impl FnMut(&StoredResult) -> bool) -> Store {
        let mut selected = Store {
            reached: self.reached,
            ..Store::default()
        };
        for (key, entry) in &self.tree {
            let Stored::Result(result) = &entry.stored else {
                continue;
            };
            if !keep(result) {
                continue;
            }
            selected.charge.add(&result.cost());
            let marks = &self.marks[key];
            selected.unrepeatable.restore(*key, &marks.unrepeatable);
            selected.marks.insert(*key, marks.clone());
            selected.tree.insert(*key, entry.clone());
            let mut parent = entry.parent;
            while let Some(at) = parent.filter(|at| !selected.tree.contains_key(at)) {
                let above = &self.tree[&at];
                selected.tree.insert(at, above.clone());
                parent = above.parent;
            }
        }
        selected
    }

    fn insert(&mut self, key: Key, parent: Option<Key>, stored: Stored) {
        self.tree.entry(key).or_insert(Entry { parent, stored });
    }

    /// The values its results hold, each by the ordinal, in key order, of
    /// the first result that holds it, as a fingerprint names them.
    pub(crate) fn stored_values(&self) -> StoredValues {
        let mut stored = StoredValues::default();
        for (ordinal, (_, result, _)) in (0..).zip(self.results()) {
            if let Outcome::Value(value) = &result.outcome {
                stored.hold(value, ordinal);
            }
        }
        stored
    }
}

/// A result, its outcome named by its content, and a value, besides, as the
/// stored result that first holds its allocation, which shows which results
/// share one. A result with state kept beside it is never described.
impl Fingerprinted for StoredResult {
    fn describe(&self, canon: &mut Canon) -> Described {
        let StoredResult {
            kind,
            outcome,
            content,
            claim,
            kept,
            value_bytes,
            asked_last_time,
        } = self;
        canon.quiet(kept.is_none())?;
        canon.text(kind.0).item(content)?;
        canon.item(claim)?;
        canon.number(*value_bytes).flag(*asked_last_time);
        match outcome {
            Outcome::Value(value) => canon.stored_value(Arc::as_ptr(value)),
            Outcome::Failure(_) | Outcome::Absent => Ok(()),
        }
    }
}

/// Where a result has been reached: its latest reach by its rank among
/// those the store holds.
impl Fingerprinted for Reach {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Reach {
            outside_views,
            last,
        } = self;
        canon.flag(*outside_views).serial(Serial::Reached(*last));
        Ok(())
    }
}

impl Fingerprinted for Marks {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Marks {
            reach,
            unrepeatable,
        } = self;
        canon.item(reach)?;
        canon.item(unrepeatable)
    }
}

impl Fingerprinted for Stored {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Stored::Next(wanted) => canon.tag("next").item(wanted),
            Stored::RestedOn(records) => canon.tag("rested on").item(records),
            Stored::Result(result) => canon.tag("result").item(result),
        }
    }
}

impl Fingerprinted for Entry {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Entry { parent, stored } = self;
        canon.item(parent)?;
        canon.item(stored)
    }
}

/// What the results cost, summed, then each entry by its key, a result with
/// its marks and, for a value, the bytes charged for its allocation: the
/// first holder's statement, which history decides and not content. The
/// count of reaches only stamps the next, which exceeds every stamp held,
/// and the unrepeatable contents are rebuilt from the marks, as `selected`
/// rebuilds them.
impl Fingerprinted for Store {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Store {
            tree,
            charge,
            marks,
            reached: _,
            unrepeatable: _,
        } = self;
        canon.number(charge.total());
        canon.sequence(tree.iter(), |canon, (key, entry)| {
            canon.item(key)?;
            canon.item(entry)?;
            let Stored::Result(result) = &entry.stored else {
                return Ok(());
            };
            canon.item(&marks[key])?;
            if let Outcome::Value(value) = &result.outcome {
                let bytes = charge
                    .value_bytes(value)
                    .expect("a stored value's allocation is charged");
                canon.number(bytes);
            }
            Ok(())
        })
    }
}
