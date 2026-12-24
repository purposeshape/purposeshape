//! Where a result is filed (contract 5.1): the recipe's key, then one step
//! per read request, over its items and the contents they read, in order.
//! A request of several items is one step; a child item enters with its
//! step and declaration. A step through a view also covers whether each
//! item depended on that view's own substitution, which its body is told.
//! A section request is a step too, over the name and version of the
//! outside engine its resource states (proposed contract 5.1, 5.3).

use std::any::TypeId;
use std::sync::Arc;

use crate::content::Content;
use crate::engine::{EngineUse, OutsideEngine};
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

    /// The key one section request further on, on a resource that states
    /// `engine`: the engine's name and version, never the resource's type,
    /// which does not hold across builds.
    pub fn after_section(self, engine: &OutsideEngine) -> Self {
        let mut encoder = Encoder::new("key.section");
        encoder.hash(self.0);
        engine.encode(&mut encoder);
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

/// What a body asked for at a key: a read of these items, or a section on
/// the resource of this type, which a lookup answers with the outside
/// engine its own core's resource of that type states.
#[derive(Clone)]
pub(crate) enum Next {
    Read(Arc<[Wanted]>),
    Section(TypeId),
}

/// A key a running body passed through, and the request it made there.
pub(crate) struct Passed {
    pub key: Key,
    pub next: Next,
}

/// The keys a running body has passed through, the key it stands at now,
/// the key at which it first read through a view, if it has, the contents
/// its reads read before that, which the key it is filed at holds, and the
/// outside engine of each section it asked for, in order.
pub(crate) struct Chain {
    passed: Vec<Passed>,
    key: Key,
    viewed_at: Option<Key>,
    read: Vec<Content>,
    engines: Vec<EngineUse>,
}

impl Chain {
    pub fn new(recipe: Recipe) -> Self {
        Self {
            passed: Vec::new(),
            key: Key::of_recipe(recipe),
            viewed_at: None,
            read: Vec::new(),
            engines: Vec::new(),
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
            next: Next::Read(wanted),
        });
        self.key = next;
    }

    /// Records that the body asked for a section on the resource of type
    /// `resource`, which states `engine`, where it stands. Before its first
    /// read through a view, that is a step lookups follow, and the key the
    /// request was made at is returned. After it, no lookup follows the
    /// step, which only moves on the key the chain ends at, the content of
    /// a result not hashed by value, and none is returned: the engine
    /// enters the record of what the run's trials rested on instead
    /// (proposed contract 6). Either way the engine is among those the
    /// chain passed.
    pub fn section(&mut self, resource: TypeId, engine: &OutsideEngine) -> Option<Key> {
        let at = self.key;
        self.key = at.after_section(engine);
        self.engines.push(EngineUse {
            resource,
            engine: engine.clone(),
        });
        if self.viewed_at.is_some() {
            return None;
        }
        self.passed.push(Passed {
            key: at,
            next: Next::Section(resource),
        });
        Some(at)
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

    /// The outside engine of each section the body asked for, in order,
    /// before its first read through a view and after it.
    pub fn engines(&self) -> &[EngineUse] {
        &self.engines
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
/// `viewed_at` hashes in order, follow. The engines of its sections are
/// described: the key hashes each engine's name and version, not the type
/// of the resource that stated it.
impl Fingerprinted for Chain {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Chain {
            passed: _,
            key,
            viewed_at,
            read: _,
            engines,
        } = self;
        canon.item(key)?;
        canon.item(viewed_at)?;
        canon.item(engines)
    }
}

/// A read request by its items, or a section by its resource's type.
impl Fingerprinted for Next {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Next::Read(wanted) => canon.tag("read").item(wanted),
            Next::Section(resource) => {
                canon.tag("section").type_id(*resource);
                Ok(())
            }
        }
    }
}
