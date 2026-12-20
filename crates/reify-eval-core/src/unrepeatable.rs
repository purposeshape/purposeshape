//! The contents no run can give again (contract 5.2, 5.5; PRD 13.2 point
//! 16). A result not hashed by value whose run minted a nonce has a
//! content unique to that run; so has one made of a key that holds such a
//! content, and one returned again with such a content. A stored result
//! whose key holds such a content is found only while a stored result has
//! it: once the last leaves, no lookup can reach the key again, so the
//! store removes that result too, whether or not something holds it.

use std::collections::{BTreeMap, BTreeSet};

use crate::content::Content;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::key::Key;

/// Each unrepeatable content a stored result has, with how many have it,
/// and the stored results whose keys hold it.
#[derive(Default)]
pub(crate) struct Unrepeatable {
    holders: BTreeMap<Content, usize>,
    readers: BTreeMap<Content, BTreeSet<Key>>,
}

/// What filing a result told the store of its content (contract 5.2).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Origin {
    /// Its run minted a nonce for its content.
    pub nonce: bool,
    /// Its content is made of its key: its kind does not hash its value.
    pub keyed: bool,
}

/// What a stored result counts for: its content, where it is
/// unrepeatable, and the unrepeatable contents its key holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mark {
    own: Option<Content>,
    holds: Vec<Content>,
}

impl Unrepeatable {
    /// Counts the result filed at `key`, of `content` and `origin`, whose
    /// key holds the contents `read`. Its content is unrepeatable where its
    /// run minted a nonce, where a stored result already has it as an
    /// unrepeatable one (a result returned again), or where it is made of a
    /// key that holds an unrepeatable content.
    pub fn file(
        &mut self,
        key: Key,
        content: Content,
        origin: Origin,
        read: impl IntoIterator<Item = Content>,
    ) -> Mark {
        let holds: BTreeSet<Content> = read
            .into_iter()
            .filter(|read| self.holders.contains_key(read))
            .collect();
        let own = origin.nonce
            || self.holders.contains_key(&content)
            || (origin.keyed && !holds.is_empty());
        let mark = Mark {
            own: own.then_some(content),
            holds: holds.into_iter().collect(),
        };
        self.restore(key, &mark);
        mark
    }

    /// Counts the result at `key` with `mark`, as another store counted it.
    pub fn restore(&mut self, key: Key, mark: &Mark) {
        if let Some(content) = mark.own {
            *self.holders.entry(content).or_default() += 1;
        }
        for read in &mark.holds {
            self.readers.entry(*read).or_default().insert(key);
        }
    }

    /// Stops counting the result at `key`, removed with `mark`, and gives
    /// the keys of the stored results no lookup can reach any more: those
    /// whose keys hold its content, where no stored result now has it.
    pub fn remove(&mut self, key: Key, mark: &Mark) -> Vec<Key> {
        for read in &mark.holds {
            if let Some(readers) = self.readers.get_mut(read) {
                readers.remove(&key);
                if readers.is_empty() {
                    self.readers.remove(read);
                }
            }
        }
        let Some(content) = mark.own else {
            return Vec::new();
        };
        let holders = self
            .holders
            .get_mut(&content)
            .expect("an unrepeatable content a stored result has is counted");
        *holders -= 1;
        if *holders > 0 {
            return Vec::new();
        }
        self.holders.remove(&content);
        let readers = self.readers.remove(&content).unwrap_or_default();
        readers.into_iter().collect()
    }
}

/// What a stored result counts for: whether its content, described with
/// it, is unrepeatable, and the unrepeatable contents its key holds.
impl Fingerprinted for Mark {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Mark { own, holds } = self;
        canon.flag(own.is_some());
        canon.item(holds)
    }
}
