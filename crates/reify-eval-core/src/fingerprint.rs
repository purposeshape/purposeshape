//! The fingerprint of a core's state (`Core::state_fingerprint`): a hash
//! of what the core's future behaviour depends on, equal for two histories
//! that reach the same state, for a test that walks a host's moves and
//! skips a state it has already seen.
//!
//! Each struct of the state describes itself beside its fields, through
//! `Fingerprinted`, destructuring itself with no `..`, so a field added to
//! it fails to compile until it is described or excluded by name. What the
//! core already names by content is described by that content: a snapshot
//! by its inputs, store keys, contents, declarations; an outcome by its
//! content, never by a handle it holds. Path ids are kept as they are, the
//! whole path table described in id order, since interning an old path
//! gives its old id. The ids the core numbers in the order it makes them
//! (entry filing order, requests, views, sections, the store's reaches)
//! are renamed by their rank among those the state holds: src keeps no
//! hashed collection, so the core compares such ids only by equality and
//! order, and a new one always exceeds every one held.
//!
//! Which allocation backs a value is described only as "the one stored
//! result N holds", N its ordinal in key order. A state where a pointer to
//! last time's answer, or what a run was handed from it, names a value no
//! stored result holds has no fingerprint. What holds a value outside the
//! state described (the host, a body's variables, a resource thread) is not
//! seen, so nothing follows for a trim or a store budget, which depend on
//! it.

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use imbl::{OrdMap, OrdSet};

use crate::hash::{Encoder, Hash128};

/// The fingerprint of a core's state: equal for two cores whose futures
/// are alike, whatever handles and serials each made on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fingerprint(Hash128);

/// A state, or a part of one, the fingerprint does not describe: such a
/// state has no fingerprint, so a walk never takes it for another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Undescribable;

/// Whether a part of the state was described.
pub(crate) type Described = Result<(), Undescribable>;

/// A part of the core's state that describes itself to `Canon`.
pub(crate) trait Fingerprinted {
    fn describe(&self, canon: &mut Canon) -> Described;
}

/// An id the core numbers in the order it makes it, described by its rank
/// among the ids of its sort that the state holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Serial {
    /// An index entry's place in the order answers are filed.
    Filed(u64),
    Request(u64),
    View(u64),
    Section(u64),
    /// A stored result's latest reach, by the store's count of reaches.
    Reached(u64),
}

impl Serial {
    fn sort(self) -> u8 {
        match self {
            Serial::Filed(_) => 0,
            Serial::Request(_) => 1,
            Serial::View(_) => 2,
            Serial::Section(_) => 3,
            Serial::Reached(_) => 4,
        }
    }
}

/// The allocations the store's results hold as values, each with the
/// ordinal, in key order, of the first result that holds it.
#[derive(Default)]
pub(crate) struct StoredValues(BTreeMap<usize, u64>);

impl StoredValues {
    /// Notes that the stored result of ordinal `ordinal` holds `value`.
    pub fn hold<T: ?Sized>(&mut self, value: &Arc<T>, ordinal: u64) {
        self.0.entry(address(Arc::as_ptr(value))).or_insert(ordinal);
    }
}

/// The address of the allocation `value` points into, which no other
/// allocation has while it is held.
fn address<T: ?Sized>(value: *const T) -> usize {
    value.cast::<()>().addr()
}

/// What the serials are, in one of the two passes over the state: the
/// first collects the serials held, the second writes each by its rank.
enum Serials {
    Collecting(BTreeSet<Serial>),
    Ranked(BTreeMap<Serial, u64>),
}

impl Serials {
    fn ranked(self) -> Self {
        let Serials::Collecting(held) = self else {
            return self;
        };
        let mut ranks = BTreeMap::new();
        let mut at: Option<(u8, u64)> = None;
        for serial in held {
            let rank = match at {
                Some((sort, rank)) if sort == serial.sort() => rank + 1,
                _ => 0,
            };
            at = Some((serial.sort(), rank));
            ranks.insert(serial, rank);
        }
        Serials::Ranked(ranks)
    }
}

/// The crate's encoder, with each serial renamed by its rank and each
/// stored value by the ordinal of the first stored result holding it.
pub(crate) struct Canon {
    encoder: Encoder,
    serials: Serials,
    stored: StoredValues,
}

impl Canon {
    fn new(serials: Serials, stored: StoredValues) -> Self {
        Self {
            encoder: Encoder::new("core.state"),
            serials,
            stored,
        }
    }

    /// The encoder, for a part that encodes itself as the core hashes it.
    pub fn encoder(&mut self) -> &mut Encoder {
        &mut self.encoder
    }

    pub fn tag(&mut self, tag: &str) -> &mut Self {
        self.encoder.tag(tag);
        self
    }

    pub fn number(&mut self, number: u64) -> &mut Self {
        self.encoder.number(number);
        self
    }

    pub fn count(&mut self, count: usize) -> &mut Self {
        self.number(u64::try_from(count).expect("a count fits u64"))
    }

    pub fn hash(&mut self, hash: Hash128) -> &mut Self {
        self.encoder.hash(hash);
        self
    }

    pub fn flag(&mut self, flag: bool) -> &mut Self {
        self.tag(if flag { "yes" } else { "no" })
    }

    pub fn text(&mut self, text: &str) -> &mut Self {
        self.encoder.text(text);
        self
    }

    /// A type, by its identity in this process.
    pub fn type_id(&mut self, id: TypeId) -> &mut Self {
        self.encoder.type_of(id, "");
        self
    }

    /// `serial`, by its rank among the serials of its sort the state holds.
    pub fn serial(&mut self, serial: Serial) -> &mut Self {
        match &mut self.serials {
            Serials::Collecting(held) => {
                held.insert(serial);
            }
            Serials::Ranked(ranks) => {
                let rank = ranks[&serial];
                self.encoder.tag("serial").number(rank);
            }
        }
        self
    }

    /// The value at `value` as the stored result that first holds its
    /// allocation, by that result's ordinal; undescribable where no stored
    /// result holds it.
    pub fn stored_value<T: ?Sized>(&mut self, value: *const T) -> Described {
        let ordinal = *self.stored.0.get(&address(value)).ok_or(Undescribable)?;
        self.encoder.tag("stored").number(ordinal);
        Ok(())
    }

    pub fn item<T: Fingerprinted + ?Sized>(&mut self, item: &T) -> Described {
        item.describe(self)
    }

    /// The count of `items`, then each described by `describe`.
    pub fn sequence<T>(
        &mut self,
        items: impl ExactSizeIterator<Item = T>,
        describe: impl FnMut(&mut Self, T) -> Described,
    ) -> Described {
        self.counted(items.len(), items, describe)
    }

    /// `count`, the number of `items`, then each described by `describe`.
    fn counted<T>(
        &mut self,
        count: usize,
        items: impl IntoIterator<Item = T>,
        mut describe: impl FnMut(&mut Self, T) -> Described,
    ) -> Described {
        self.count(count);
        items.into_iter().try_for_each(|item| describe(self, item))
    }

    /// Nothing, where `quiet`; otherwise the state is undescribable: work
    /// the fingerprint does not describe is in progress there.
    pub fn quiet(&mut self, quiet: bool) -> Described {
        if quiet { Ok(()) } else { Err(Undescribable) }
    }
}

/// The fingerprint of the state `describe` describes, whose store holds
/// `stored`; none where a part of it is undescribable.
pub(crate) fn of(
    stored: StoredValues,
    describe: impl Fn(&mut Canon) -> Described,
) -> Option<Fingerprint> {
    let mut collecting = Canon::new(Serials::Collecting(BTreeSet::new()), stored);
    describe(&mut collecting).ok()?;
    let mut ranked = Canon::new(collecting.serials.ranked(), collecting.stored);
    describe(&mut ranked).ok()?;
    Some(Fingerprint(ranked.encoder.finish()))
}

impl<T: Fingerprinted + ?Sized> Fingerprinted for Arc<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        (**self).describe(canon)
    }
}

impl<T: Fingerprinted> Fingerprinted for Option<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Some(item) => canon.tag("some").item(item),
            None => {
                canon.tag("none");
                Ok(())
            }
        }
    }
}

impl<T: Fingerprinted> Fingerprinted for [T] {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.sequence(self.iter(), |canon, item| canon.item(item))
    }
}

impl<T: Fingerprinted> Fingerprinted for Vec<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.item(self.as_slice())
    }
}

impl<T: Fingerprinted> Fingerprinted for VecDeque<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.sequence(self.iter(), |canon, item| canon.item(item))
    }
}

impl<T: Fingerprinted> Fingerprinted for BTreeSet<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.sequence(self.iter(), |canon, item| canon.item(item))
    }
}

impl<K: Fingerprinted, V: Fingerprinted> Fingerprinted for BTreeMap<K, V> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.sequence(self.iter(), |canon, (key, value)| {
            canon.item(key)?;
            canon.item(value)
        })
    }
}

impl<T: Fingerprinted + Ord + Clone> Fingerprinted for OrdSet<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.counted(self.len(), self.iter(), |canon, item| canon.item(item))
    }
}

impl<K: Fingerprinted + Ord + Clone, V: Fingerprinted + Clone> Fingerprinted for OrdMap<K, V> {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.counted(self.len(), self.iter(), |canon, (key, value)| {
            canon.item(key)?;
            canon.item(value)
        })
    }
}

impl<A: Fingerprinted, B: Fingerprinted> Fingerprinted for (A, B) {
    fn describe(&self, canon: &mut Canon) -> Described {
        let (first, second) = self;
        canon.item(first)?;
        canon.item(second)
    }
}

impl Fingerprinted for usize {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.count(*self);
        Ok(())
    }
}

impl Fingerprinted for Hash128 {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.hash(*self);
        Ok(())
    }
}

impl Fingerprinted for Serial {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.serial(*self);
        Ok(())
    }
}
