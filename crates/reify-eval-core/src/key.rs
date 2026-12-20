//! Where a result is filed (contract 5.1): the recipe's key, then one step
//! per read request, over its items and the contents they read, in order.
//! A request of several items is one step; a child item enters with its
//! step and declaration. A step through a view also covers whether each
//! item depended on that view's own substitution, which its body is told.

use std::sync::Arc;

use crate::content::Content;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::{Encoder, Hash128};
use crate::recipe::Recipe;
use crate::substitution::Substitution;
use crate::wanted::Wanted;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key(Hash128);

impl Key {
    pub fn of_recipe(recipe: Recipe) -> Self {
        Self(recipe.hash())
    }

    /// The key one read request further on: `wanted` read `contents`.
    pub fn then(self, wanted: &[Wanted], contents: &[Content]) -> Self {
        let mut encoder = Encoder::new("key.read");
        encoder.hash(self.0);
        read(&mut encoder, wanted, contents);
        Self(encoder.finish())
    }

    /// The key one read request through a view further on: under
    /// `substitution`, each ref with the content of the outcome supposed
    /// there, `wanted` read `contents`, each item flagged as `depended`
    /// says it depended on that substitution or not.
    pub fn through_view(
        self,
        substitution: &Substitution,
        wanted: &[Wanted],
        contents: &[Content],
        depended: &[bool],
    ) -> Self {
        let mut encoder = Encoder::new("key.read_through_view");
        encoder
            .hash(self.0)
            .sequence(substitution.items(), |encoder, (r, supposed)| {
                r.encode(encoder);
                encoder.hash(Content::of_supposed(supposed).hash());
            });
        read_viewed(&mut encoder, wanted, contents, depended);
        Self(encoder.finish())
    }

    /// The key of the result filed after the record of what a
    /// view-opener's trials rested on, hashed as `rested_on`, at this key.
    pub fn after_rested_on(self, rested_on: Hash128) -> Self {
        let mut encoder = Encoder::new("key.after_rested_on");
        encoder.hash(self.0).hash(rested_on);
        Self(encoder.finish())
    }

    pub fn hash(self) -> Hash128 {
        self.0
    }
}

/// Hashes the items of a read request, each with the content it read.
fn read(encoder: &mut Encoder, wanted: &[Wanted], contents: &[Content]) {
    assert_eq!(
        wanted.len(),
        contents.len(),
        "each item of a read request read one content, or the key would leave some out"
    );
    encoder.sequence(wanted.iter().zip(contents), |encoder, (item, content)| {
        item.encode(encoder);
        encoder.hash(content.hash());
    });
}

/// Hashes the items of a read request through a view, each with the
/// content it read and whether it depended on the view's own substitution.
fn read_viewed(encoder: &mut Encoder, wanted: &[Wanted], contents: &[Content], depended: &[bool]) {
    assert!(
        contents.len() == wanted.len() && depended.len() == wanted.len(),
        "each item of a read request through a view read one content and has one dependence \
         flag, or the key would leave some out: {} items, {} contents, {} flags",
        wanted.len(),
        contents.len(),
        depended.len(),
    );
    let items = wanted.iter().zip(contents).zip(depended);
    encoder.sequence(items, |encoder, ((item, content), depended)| {
        item.encode(encoder);
        encoder.hash(content.hash());
        encoder.tag(if *depended { "depended" } else { "independent" });
    });
}

/// A key a running body passed through, and the read request it made
/// there.
pub(crate) struct Passed {
    pub key: Key,
    pub wanted: Arc<[Wanted]>,
}

/// The keys a running body has passed through, the key it stands at now,
/// the key at which it first read through a view, if it has, and the
/// contents its reads read before that, which the key it is filed at holds.
pub(crate) struct Chain {
    passed: Vec<Passed>,
    key: Key,
    viewed_at: Option<Key>,
    read: Vec<Content>,
}

impl Chain {
    pub fn new(recipe: Recipe) -> Self {
        Self {
            passed: Vec::new(),
            key: Key::of_recipe(recipe),
            viewed_at: None,
            read: Vec::new(),
        }
    }

    /// Records that the body read `contents` for `wanted` where it stands.
    pub fn read(&mut self, wanted: Arc<[Wanted]>, contents: &[Content]) {
        let next = self.key.then(&wanted, contents);
        if self.viewed_at.is_none() {
            self.read.extend_from_slice(contents);
        }
        self.passed.push(Passed {
            key: self.key,
            wanted,
        });
        self.key = next;
    }

    /// Records that the body read `contents` for `wanted` through a view
    /// supposing `substitution`, each item depended on that substitution
    /// or not as `depended` says. No lookup follows such a step, so it is
    /// not among the keys passed through: the key where the first was made
    /// is where the record of what the trials rested on is filed, and the
    /// key the chain ends at is the content of a result not hashed by value
    /// (`finish::filed`).
    pub fn read_through_view(
        &mut self,
        substitution: &Substitution,
        wanted: &[Wanted],
        contents: &[Content],
        depended: &[bool],
    ) {
        self.viewed_at.get_or_insert(self.key);
        self.key = self
            .key
            .through_view(substitution, wanted, contents, depended);
    }

    pub fn key(&self) -> Key {
        self.key
    }

    /// Each key passed through with its request, in order; where the
    /// chain is filed: the key it ends at, or, if it read through a view,
    /// the key of its first such read; and the contents read before it was
    /// filed there.
    pub fn into_parts(self) -> (Vec<Passed>, Key, Vec<Content>) {
        let filed_at = self.filed_at();
        (self.passed, filed_at, self.read)
    }

    /// Where the chain is filed: the key it ends at, or, if it read
    /// through a view, the key of its first such read.
    pub fn filed_at(&self) -> Key {
        self.viewed_at.unwrap_or(self.key)
    }

    /// Whether the body has read through a view.
    pub fn has_read_through_view(&self) -> bool {
        self.viewed_at.is_some()
    }
}

impl Fingerprinted for Key {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.hash(self.0);
        Ok(())
    }
}

/// Where a body stands: the key it ends at hashes its recipe and every
/// request it passed with what each read, so the keys passed, and the
/// contents read before the first read through a view, which that key or
/// `viewed_at` hashes in order, follow.
impl Fingerprinted for Chain {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Chain {
            passed: _,
            key,
            viewed_at,
            read: _,
        } = self;
        canon.item(key)?;
        canon.item(viewed_at)
    }
}
