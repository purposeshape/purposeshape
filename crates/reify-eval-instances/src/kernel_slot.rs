//! The kernel slot (docs/prds/geometry-on-the-core.md 5.1, 5.5): which kind
//! answers each kernel child a geometry member's description declares,
//! `brep` (realize) and `mesh` (tessellate), and which answers each call a
//! unit asks a child kind to answer (`volume(body)`, a selector's
//! resolution), by the call's name. It is part of the table of member
//! kinds, apart from the rows keyed by `MemberKind` as `solves` is, so it
//! is part of what every result below a root is stored under.
//!
//! This crate fills none of it: a host that supplies no kernel kind leaves
//! it empty, and a kernel child or a call whose kind it does not name
//! answers `no-kind-supplied` naming that child or call. The geometry host
//! fills it: the corpus runner's `geometry_host.rs`, and the program's
//! OCCT from leaf ε (#12298).
//!
//! A call child, the node a unit asks for a call the slot names a kind for
//! (`crate::adapter`'s call child, at `/call[chain]` below the asking
//! node), is bound the called built-in's name ([`CALL_NAME`]) and each of
//! the call's evaluated arguments ([`call_argument`]) as constants, so
//! equal calls at two places are one node's content; it answers a
//! [`CallAnswer`], the value the asking unit reads.

use std::collections::BTreeMap;

use reify_eval_core::{Hash128, KindId};
use reify_ir::Value;

use crate::content::content_of;

/// The name of the binding a kernel child is bound the description it
/// answers for by, a constant: what a kind the slot names reads.
pub(crate) const DESCRIPTION: &str = "description";

/// The name of the binding a call child is bound the called built-in's
/// name by, a constant `String`, so one kind may answer calls of several
/// names and a call of each is its own node's content.
// G-allow: the call kinds leaves ζ₁ (#12299) and θ (#12302) name in the slot read it; this crate's tests do until then
pub const CALL_NAME: &str = "call";

/// The name of the binding a call child is bound the call's evaluated
/// argument at `index` by, a constant `reify_ir::Value`, counted from 0 in
/// the call's order.
// G-allow: the call kinds leaves ζ₁ (#12299) and θ (#12302) name in the slot read it; this crate's tests do until then
pub fn call_argument(index: usize) -> String {
    format!("argument[{index}]")
}

/// What a call child answers: the call's value, which the unit that asked
/// the call reads as the call's result. Geometry leaf ζ₁ (#12299) adds the
/// tolerance the answer is declared to.
#[derive(Debug, Clone, PartialEq)]
pub struct CallAnswer {
    value: Value,
}

impl CallAnswer {
    /// The answer `value`.
    // G-allow: the call kinds leaves ζ₁ (#12299) and θ (#12302) name in the slot build it; this crate's tests do until then
    pub fn new(value: Value) -> Self {
        Self { value }
    }

    /// The call's value.
    pub fn value(&self) -> &Value {
        &self.value
    }

    /// The answer's content, by its value's: what a call kind gives the
    /// core as its result's content.
    // G-allow: the call kinds leaves ζ₁ (#12299) and θ (#12302) name in the slot give it as their content; this crate's tests do until then
    pub fn content(&self) -> Hash128 {
        content_of(&self.value.content_hash())
    }
}

/// Which kind answers each kernel child and each call; none named where
/// the host supplies none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct KernelSlot {
    brep: Option<KindId>,
    mesh: Option<KindId>,
    calls: BTreeMap<String, KindId>,
}

impl KernelSlot {
    /// No kind named.
    // G-allow: the slot a geometry host fills (geometry-on-the-core 5.1): the corpus runner's geometry_host.rs, and leaf ε (#12298)
    pub fn empty() -> Self {
        Self::default()
    }

    /// This slot with `kind` answering every shape member's `brep`.
    // G-allow: leaf ε (#12298) names its realize kind with it; this crate's tests do until then
    pub fn with_brep(mut self, kind: KindId) -> Self {
        self.brep = Some(kind);
        self
    }

    /// This slot with `kind` answering every shape member's `mesh`.
    // G-allow: leaf ε (#12298) names its tessellate kind with it; this crate's tests do until then
    pub fn with_mesh(mut self, kind: KindId) -> Self {
        self.mesh = Some(kind);
        self
    }

    /// This slot with `kind` answering every call of the function `name`.
    // G-allow: leaves ζ₁ (#12299) and θ (#12302) name their query and select kinds with it; this crate's tests do until then
    pub fn with_call(mut self, name: &str, kind: KindId) -> Self {
        self.calls.insert(name.to_string(), kind);
        self
    }

    /// The kind of a shape member's `brep`, where one is named.
    // G-allow: a lookup of the slot a geometry host fills, public beside its builders (geometry-on-the-core 5.1) for the runner and leaf ε (#12298)
    pub fn brep(&self) -> Option<KindId> {
        self.brep
    }

    /// The kind of a shape member's `mesh`, where one is named.
    // G-allow: a lookup of the slot a geometry host fills, public beside its builders (geometry-on-the-core 5.1) for the runner and leaf ε (#12298)
    pub fn mesh(&self) -> Option<KindId> {
        self.mesh
    }

    /// The kind that answers a call of the function `name`, where one is
    /// named.
    // G-allow: a lookup of the slot a geometry host fills, public beside its builders (geometry-on-the-core 5.1); the adapter's call child reads it, and leaf ζ₁ (#12299)
    pub fn call(&self, name: &str) -> Option<KindId> {
        self.calls.get(name).copied()
    }

    /// What of the slot a geometry member reads: the kinds of its kernel
    /// children.
    pub(crate) fn member_children(&self) -> KernelChildren {
        KernelChildren {
            brep: self.brep,
            mesh: self.mesh,
        }
    }

    /// The slot's content, a part of its table's.
    #[cfg(test)]
    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// The kinds of a geometry member's kernel children, `brep` and `mesh`, as
/// the slot names them: what the member's declaration binds as a constant
/// and its result keeps, so the result declares them
/// ([`crate::geometry_member`]). Only this part of the slot is bound, so a
/// call's kind named or changed leaves every member's binding as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct KernelChildren {
    pub(crate) brep: Option<KindId>,
    pub(crate) mesh: Option<KindId>,
}

impl KernelChildren {
    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::KindId;

    use super::KernelSlot;

    const REALIZE: KindId = KindId("instances.test.realize");
    const TESSELLATE: KindId = KindId("instances.test.tessellate");
    const VOLUME: KindId = KindId("instances.test.volume");

    /// An empty slot names no kind for a member's `brep` or `mesh`, nor
    /// for any call.
    #[test]
    fn an_empty_slot_names_no_kind() {
        let slot = KernelSlot::empty();
        assert_eq!(slot.brep(), None);
        assert_eq!(slot.mesh(), None);
        assert_eq!(slot.call("volume"), None);
        assert_eq!(slot.call("distance"), None);
    }

    /// Each builder names its kind, and only that one.
    #[test]
    fn each_builder_names_its_kind() {
        let slot = KernelSlot::empty()
            .with_brep(REALIZE)
            .with_mesh(TESSELLATE)
            .with_call("volume", VOLUME);
        assert_eq!(slot.brep(), Some(REALIZE));
        assert_eq!(slot.mesh(), Some(TESSELLATE));
        assert_eq!(slot.call("volume"), Some(VOLUME));
        assert_eq!(slot.call("distance"), None);
    }

    /// Two slots that differ in one id differ in content, so a table of
    /// member kinds holding either is a different input.
    #[test]
    fn slots_differing_in_one_id_differ_in_content() {
        let with = |kind| {
            KernelSlot::empty()
                .with_brep(REALIZE)
                .with_call("volume", kind)
        };
        assert_ne!(with(VOLUME).content(), with(TESSELLATE).content());
        assert_ne!(
            KernelSlot::empty().with_brep(REALIZE).content(),
            KernelSlot::empty().with_mesh(REALIZE).content()
        );
        assert_eq!(with(VOLUME).content(), with(VOLUME).content());
    }
}
