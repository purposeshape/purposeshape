//! The table of member kinds (PRD 5.4): which kind evaluates a member of
//! each `MemberKind`. It is a snapshot input the root binds and passes down,
//! so it is part of what every result below a root is stored under.
//!
//! `built()` holds the rows this crate builds: `sub`, to the instance kind,
//! so one kind makes every instance, a root or a sub; an applied purpose,
//! to the instance kind too, which makes the purpose instance over the
//! purpose's table; `cell`, to the cell kind; `constraint`, an applied
//! constraint definition, whose unit is its definition's predicates with
//! its arguments substituted, and a `connect`, whose unit is the `Bool`
//! literal of its ends' direction compatibility, to the constraint kind;
//! `collection`, to the collection kind; a forall block, to the
//! forall-block kind (the instance declares a block over a range or a list
//! of values with the forall-values kind instead); a count constraint,
//! to the cell kind, since it gives its collection's count cell; a
//! `port`, to the port kind, a group of the cells its body writes; and a
//! geometry member, to the geometry member kind, which evaluates its unit
//! as a cell does (docs/prds/geometry-on-the-core.md 5.5): the row is
//! always filled, and a test of a member whose row is empty empties it in
//! its own setup with `without_row` (that plan's 5.1, D26).
//! Every other row is empty, `chain` and a forall-connect included, and a
//! member whose row is empty answers `no-kind-supplied`.
//!
//! The `solves` row is apart from the rows keyed by `MemberKind`, since
//! `solves` is no member: it is the kind of every instance's `/solves`, the
//! solve its unknowns read their decisions from. It is empty in `built()`,
//! so `/solves` answers no-kind-supplied naming the solve, whose kind the
//! crate reify-eval-solve supplies (its solve introduced by #11840) by
//! `with_solves`.
//!
//! The kernel slot is apart from the rows too ([`KernelSlot`]): which kind
//! answers each kernel child a geometry member's description declares, and
//! each call a unit asks a child kind to answer. It is empty in `built()`,
//! so those answer `no-kind-supplied` naming the child or the call, and a
//! geometry host fills it by `with_kernel`.

use reify_eval_core::{Hash128, KindId};
use reify_eval_source::MemberKind;

use crate::content::content_of;
use crate::kernel_slot::KernelSlot;
use crate::kind_ids;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberKinds {
    rows: Vec<(MemberKind, KindId)>,
    solves: Option<KindId>,
    kernel: KernelSlot,
}

/// The rows this crate builds.
const BUILT: [(MemberKind, KindId); 11] = [
    (MemberKind::Sub, kind_ids::INSTANCE),
    (MemberKind::AppliedPurpose, kind_ids::INSTANCE),
    (MemberKind::Cell, kind_ids::CELL),
    (MemberKind::Constraint, kind_ids::CONSTRAINT),
    (
        MemberKind::AppliedConstraintDefinition,
        kind_ids::CONSTRAINT,
    ),
    (MemberKind::Connect, kind_ids::CONSTRAINT),
    (MemberKind::Collection, kind_ids::COLLECTION),
    (MemberKind::ForallConstraint, kind_ids::FORALL_BLOCK),
    (MemberKind::CountConstraint, kind_ids::CELL),
    (MemberKind::Port, kind_ids::PORT),
    (MemberKind::GeometryMember, kind_ids::GEOMETRY_MEMBER),
];

impl MemberKinds {
    /// The rows this crate builds.
    // G-allow: the table Host::load is given; the session layer (#10551) loads it in production, and the corpus runner does until then
    pub fn built() -> Self {
        Self {
            rows: BUILT.to_vec(),
            solves: None,
            kernel: KernelSlot::empty(),
        }
    }

    /// Whether `kind` is one a row of [`MemberKinds::built`] names, a kind
    /// of this crate's; any other a row names is supplied from outside it.
    pub(crate) fn builds(kind: KindId) -> bool {
        BUILT.iter().any(|(_, built)| *built == kind)
    }

    /// No row filled: no member is evaluated.
    // G-allow: the table's other public value beside built(), with no row filled; the corpus runner loads it to show the table is an input
    pub fn empty() -> Self {
        Self {
            rows: Vec::new(),
            solves: None,
            kernel: KernelSlot::empty(),
        }
    }

    /// This table with the row of `member` filled by `kind`, in place of
    /// any it had.
    #[cfg(test)]
    pub(crate) fn with_row(mut self, member: MemberKind, kind: KindId) -> Self {
        self.rows.retain(|(filled, _)| *filled != member);
        self.rows.push((member, kind));
        self
    }

    /// This table with the row of `member` empty, so a member of that kind
    /// answers `no-kind-supplied`.
    // G-allow: a test empties a filled row in its own setup with it (geometry-on-the-core 5.1, D26): the corpus runner's emptied-row setting and scenario G1
    pub fn without_row(mut self, member: MemberKind) -> Self {
        self.rows.retain(|(filled, _)| *filled != member);
        self
    }

    /// This table with its `solves` row filled by `kind`, the kind of
    /// every instance's solve, in place of any it had.
    // G-allow: reify-eval-solve names its kind at `solves` with it, and the corpus runner loads with that table
    pub fn with_solves(mut self, kind: KindId) -> Self {
        self.solves = Some(kind);
        self
    }

    /// This table with `kernel` as its kernel slot, in place of any it had.
    // G-allow: a geometry host fills the slot with it (geometry-on-the-core 5.1): the corpus runner's geometry_host.rs, and leaf ε (#12298)
    pub fn with_kernel(mut self, kernel: KernelSlot) -> Self {
        self.kernel = kernel;
        self
    }

    /// The kernel slot: which kind answers each kernel child and each call.
    pub(crate) fn kernel(&self) -> &KernelSlot {
        &self.kernel
    }

    /// The kind that evaluates a member of kind `member`; none where its
    /// row is empty.
    pub(crate) fn recipe(&self, member: MemberKind) -> Option<KindId> {
        self.rows
            .iter()
            .find(|(kind, _)| *kind == member)
            .map(|(_, recipe)| *recipe)
    }

    /// The kind of every instance's solve; none where its row is empty.
    pub(crate) fn solves(&self) -> Option<KindId> {
        self.solves
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table filled `with_solves` names that kind at every instance's
    /// `solves`; the built table names none.
    #[test]
    fn with_solves_names_the_kind_of_every_solve() {
        let kind = KindId("instances.probe.solve");
        assert_eq!(MemberKinds::built().solves(), None);
        assert_eq!(MemberKinds::built().with_solves(kind).solves(), Some(kind));
    }

    /// The geometry member row is filled by this crate's geometry member
    /// kind; a test empties it in its own setup with `without_row`.
    #[test]
    fn built_fills_the_geometry_member_row_and_without_row_empties_it() {
        assert_eq!(
            MemberKinds::built().recipe(MemberKind::GeometryMember),
            Some(kind_ids::GEOMETRY_MEMBER)
        );
        let emptied = MemberKinds::built().without_row(MemberKind::GeometryMember);
        assert_eq!(emptied.recipe(MemberKind::GeometryMember), None);
        assert_eq!(
            emptied.recipe(MemberKind::Cell),
            Some(kind_ids::CELL),
            "only that row is emptied"
        );
    }

    /// The kernel slot is part of the table's content, and the table gives
    /// back the slot it was filled with; the built table's is empty.
    #[test]
    fn with_kernel_changes_the_content_and_kernel_gives_the_slot_back() {
        let slot = KernelSlot::empty().with_brep(KindId("instances.probe.realize"));
        let filled = MemberKinds::built().with_kernel(slot.clone());
        assert_eq!(filled.kernel(), &slot);
        assert_eq!(MemberKinds::built().kernel(), &KernelSlot::empty());
        assert_ne!(filled.content(), MemberKinds::built().content());
    }

    /// An applied constraint definition is one verdict, which the
    /// constraint kind evaluates as it does a constraint written inline.
    #[test]
    fn built_maps_an_applied_constraint_definition_to_the_constraint_kind() {
        assert_eq!(
            MemberKinds::built().recipe(MemberKind::AppliedConstraintDefinition),
            Some(kind_ids::CONSTRAINT)
        );
    }
}
