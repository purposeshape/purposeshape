//! The outside engine each resource states (proposed contract 5.3, 5.5):
//! the code a section on the resource calls that is not the kind's own,
//! by its name and version. A section a body asks for on a resource is a
//! step of the body's key that holds the engine the resource states
//! (proposed contract 5.1), so a stored result is found only on a core
//! whose resource of that type states the same engine.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::Encoder;

/// An outside engine's name and version, as a resource's make states it
/// (`Core::add_resource`). The make runs on the resource's own thread, so
/// it reads the version from the library actually loaded, or a worker's
/// handshake, where that can tell it; otherwise the host gives it through
/// the closure. The name is the resource author's and holds across
/// builds: never derive it from a type name or a `TypeId`, which do not.
/// A resource that calls no outside engine states `OutsideEngine::none()`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutsideEngine {
    name: Arc<str>,
    version: Arc<str>,
}

impl OutsideEngine {
    /// The engine `name` at `version`.
    pub fn new(name: impl Into<Arc<str>>, version: impl Into<Arc<str>>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
        }
    }

    /// What every resource that calls no outside engine states, a worker
    /// thread for one: one engine, so a section on such a resource still
    /// takes a step, and one that never changes.
    pub fn none() -> Self {
        Self::new("(no outside engine)", "")
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// Hashes the engine: its name, then its version, as text.
    pub(crate) fn encode(&self, encoder: &mut Encoder) {
        encoder.text(&self.name).text(&self.version);
    }
}

/// A section's resource, by its type, and the engine that resource
/// stated: what a run or a lookup passed at a section step.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EngineUse {
    pub resource: TypeId,
    pub engine: OutsideEngine,
}

/// The engine each resource of a core states, by the resource's type: set
/// once, when the resource is added, and never changed.
#[derive(Default)]
pub(crate) struct Engines(BTreeMap<TypeId, OutsideEngine>);

impl Engines {
    /// The engine the resource of type `resource` states; none where the
    /// core has no such resource, or its make panicked.
    pub fn get(&self, resource: TypeId) -> Option<&OutsideEngine> {
        self.0.get(&resource)
    }

    pub fn insert(&mut self, resource: TypeId, engine: OutsideEngine) {
        self.0.insert(resource, engine);
    }

    /// Whether the resource of `used`'s type states `used`'s engine here:
    /// the one check of an engine a record's frame holds (proposed
    /// contract 6).
    pub fn states(&self, used: &EngineUse) -> bool {
        self.0.get(&used.resource) == Some(&used.engine)
    }
}

impl Fingerprinted for OutsideEngine {
    fn describe(&self, canon: &mut Canon) -> Described {
        let OutsideEngine { name, version } = self;
        canon.text(name).text(version);
        Ok(())
    }
}

impl Fingerprinted for EngineUse {
    fn describe(&self, canon: &mut Canon) -> Described {
        let EngineUse { resource, engine } = self;
        canon.type_id(*resource).item(engine)
    }
}

impl Fingerprinted for Engines {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Engines(engines) = self;
        canon.sequence(engines.iter(), |canon, (resource, engine)| {
            canon.type_id(*resource).item(engine)
        })
    }
}
