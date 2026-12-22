//! The gate: each family walked at the settings of how many alternative
//! records the store keeps that differ over sessions of two asks, with
//! every count of what the walk reached above zero wherever the family and
//! the setting let a stored result be found; then walked once more with
//! each request left live until the next, every record kept, with
//! something told from what a snapshot inherited. A family about kind
//! versions is walked instead with each session's store handed to a core
//! with the toy cell one version on (`walked_across_a_version_bump`), and
//! makes neither of those walks. The wider walk (`store_validity_wider`)
//! walks the same families further.

use reify_eval_core::{Builder, Core, Kind, Store};

use super::families::{
    a_call_declaring_its_child_only_when_on, a_call_with_too_many_children_under_a_trial,
    a_cell_over_a_slow_node,
    a_constraint_over_a_binding_passed_through_a_child_an_independent_call_declared,
    a_constraint_over_a_call_s_child, a_constraint_over_a_child_an_independent_call_declared,
    a_grandchild_under_a_call_declaring_its_child_only_when_on, a_member_over_a_cell_over_an_input,
    a_solve_over_a_call_s_child_at_two_depths, a_solve_over_a_call_s_grandchild_at_two_depths,
    a_solve_over_its_unknown_through_a_cell_or_directly, a_solve_over_plain_cells,
    a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read,
    an_opaque_view_opener_telling_whether_its_read_depended, cells_behind_a_guard,
    limits_on_a_call_and_its_child_under_a_trial, roots_of_one_source_binding_k,
    sibling_instances_of_one_source, slots_reading_their_arguments,
};
use super::family::{Family, Holds, Kernel};
use super::fresh;
use super::inheriting;
use super::walk::walk;
use crate::probe::{DependedReads, Probe};
use crate::slow::Slow;
use crate::toy;

/// A setting of `Builder::rested_on_alternatives`; none is it left unset.
type Alternatives = Option<usize>;

/// How far a walk goes.
pub struct Extent {
    /// The longest session, in asks.
    longest: u32,
    /// The settings the store walk is made at.
    alternatives: &'static [Alternatives],
}

impl Extent {
    /// The gate's: sessions of two asks, at the settings that differ over
    /// them, every record kept and a second record displacing the first.
    pub const GATE: Extent = Extent {
        longest: 2,
        alternatives: &[None, Some(1)],
    };

    /// The wider walk's: sessions of three asks, at every setting.
    pub const WIDER: Extent = Extent {
        longest: 3,
        alternatives: &[None, Some(0), Some(1), Some(2)],
    };
}

/// The kinds of the cores a store walk compares with the sessions'
/// cores, which hold every toy kind.
#[derive(Clone, Copy)]
enum Compared {
    /// The sessions' kinds.
    SameKinds,
    /// The sessions' kinds but the toy cell one version on, negated, under
    /// the toy cell's id.
    CellOneVersionOn,
}

impl Compared {
    /// How the compared cores register the toy cell's id.
    fn cell(self) -> toy::Register {
        match self {
            Compared::SameKinds => Builder::kind::<toy::Cell>,
            Compared::CellOneVersionOn => Builder::kind::<toy::NegatedCell>,
        }
    }

    /// What a walk's report and failures add to its setting.
    fn setting(self) -> &'static str {
        match self {
            Compared::SameKinds => "",
            Compared::CellOneVersionOn => {
                ", the store handed to a core with the toy cell one version on"
            }
        }
    }
}

/// A core with the kinds `compared` names, the probe and its log's
/// reader, the scope whose run declares a child and slow, on `store`,
/// keeping `alternatives` alternative records, on the toy kernel only
/// where `kernel` says: slow's last step needs it, and a core on it starts
/// a thread of its own and stops and joins it when dropped. No family
/// holds a shape.
fn core_with(compared: Compared, alternatives: Alternatives, kernel: Kernel, store: Store) -> Core {
    let builder = toy::with_every_kind_but(toy::Cell::ID, compared.cell())
        .kind::<Probe>()
        .and_then(|builder| builder.kind::<DependedReads>())
        .and_then(|builder| builder.kind::<toy::ScopeDeclaringByRun>())
        .and_then(|builder| builder.kind::<Slow>())
        .expect("kind ids are distinct")
        .on_store(store);
    let builder = match alternatives {
        Some(count) => builder.rested_on_alternatives(count),
        None => builder,
    };
    match kernel {
        Kernel::Toy => toy::ungated(builder, &toy::Watch::default()),
        Kernel::Absent => builder.build(),
    }
}

/// `core_with` the sessions' kinds.
fn toy_core(alternatives: Alternatives, kernel: Kernel, store: Store) -> Core {
    core_with(Compared::SameKinds, alternatives, kernel, store)
}

/// The counts of solves: all of them, and the one that needs two places.
const ANOTHER_PLACE: &str = "stored solves found at another place";
const OF_SOLVES: [&str; 4] = [
    "stored solves found",
    "stored solves found on another snapshot",
    ANOTHER_PLACE,
    "solves run past a stored one",
];

/// Whether `unreached`, the counts a walk left at zero, are those a walk
/// of a family that `holds` must leave there when the store keeps
/// `alternatives` alternative records. With a solve filed, every count is
/// reached but that of another place where the family has one place. With
/// no solve, or none filed, the counts of solves are zero; and with none
/// filed nothing is claimed of the others, since every path of a family
/// may then need a solve run.
fn is_as_expected(unreached: &[&str], holds: Holds, alternatives: Alternatives) -> bool {
    match (holds, alternatives) {
        (Holds::NoSolve | Holds::ASolveNeverFiled, _) => unreached == OF_SOLVES,
        (_, Some(0)) => OF_SOLVES.iter().all(|count| unreached.contains(count)),
        (Holds::ASolve, _) => unreached == [ANOTHER_PLACE],
        (Holds::ASolveAtEachOfTwoPlaces, _) => unreached.is_empty(),
    }
}

/// Walks `family` as far as `extent` says, at each of its settings, and
/// then with each request left live until the next, failing on a mismatch
/// or on a count the walk should have reached and did not.
pub fn walked(family: &Family, extent: &Extent) {
    walked_on_store(family, extent, Compared::SameKinds);
    walked_inheriting(family, extent.longest);
}

/// Walks `family` as far as `extent` says, at each of its settings, each
/// session on cores with the toy cell and its store handed to a core with
/// the toy cell one version on, negated, as is the core on an empty store
/// it is held against; failing on a mismatch or on a count the walk should
/// have reached and did not. It makes no inheriting walk: one core holds
/// one version of a kind.
pub fn walked_across_a_version_bump(family: &Family, extent: &Extent) {
    walked_on_store(family, extent, Compared::CellOneVersionOn);
}

/// Fails if `family` declares the toy kernel though it needs none: a core
/// without the kernel, on an empty store, answers no compared path of any
/// of its states pending for want of a resource. Every core of a walk on
/// the kernel starts a thread of its own and stops and joins it when
/// dropped, which is what once made the wider walk overrun its ceiling;
/// the oracle (`fresh.rs`) refuses the other way round.
fn refuse_a_needless_kernel(family: &Family) {
    let without_the_kernel = |store| toy_core(None, Kernel::Absent, store);
    if family.kernel == Kernel::Toy && !fresh::needs_a_resource(family, &without_the_kernel) {
        panic!(
            "{}: declares the toy kernel (Family::kernel: Kernel::Toy), but a core without it \
             answers no compared path of any state pending for want of a resource; the family \
             needs no toy kernel (Family::kernel: Kernel::Absent)",
            family.name
        );
    }
}

/// The store walk of `walked`, at each of `extent`'s settings, with each
/// session on cores with every toy kind, and the cores compared with them
/// holding the kinds `compared` names.
fn walked_on_store(family: &Family, extent: &Extent, compared: Compared) {
    refuse_a_needless_kernel(family);
    let alternatives = match family.holds {
        Holds::NoSolve => &[None],
        _ => extent.alternatives,
    };
    for alternatives in alternatives {
        let make_session_core = |store| toy_core(*alternatives, family.kernel, store);
        let make_core = |store| core_with(compared, *alternatives, family.kernel, store);
        let setting = format!(
            "rested-on alternatives {alternatives:?}{}",
            compared.setting()
        );
        let reached = walk(family, &make_session_core, &make_core, extent.longest)
            .unwrap_or_else(|mismatch| panic!("with {setting}: {mismatch}"));
        println!("{}, {setting}: {reached}", family.name);
        let unreached = reached.unreached();
        assert!(
            is_as_expected(&unreached, family.holds, *alternatives),
            "{}, {setting}: the walk left these counts at zero: {unreached:?}",
            family.name
        );
    }
}

/// Whether `unreached`, the counts an inheriting walk left at zero, are
/// those a walk of a family that `holds` must leave there. A view-opener
/// whose trials were not recorded is left out of what a snapshot
/// inherits, so only a family with a filed solve tells anything from an
/// inherited solve; and with none filed, nothing told from what was
/// inherited is claimed either, since every path of a family may then
/// need a solve run. Sessions are made and answers compared in every walk.
fn is_as_inheriting_expects(unreached: &[&str], holds: Holds) -> bool {
    let from_a_solve = inheriting::FROM_AN_INHERITED_SOLVE;
    let from_what = inheriting::FROM_WHAT_WAS_INHERITED;
    match holds {
        Holds::NoSolve => unreached == [from_a_solve],
        Holds::ASolveNeverFiled => {
            unreached.contains(&from_a_solve)
                && unreached
                    .iter()
                    .all(|count| [from_a_solve, from_what].contains(count))
        }
        Holds::ASolve | Holds::ASolveAtEachOfTwoPlaces => unreached.is_empty(),
    }
}

/// Walks `family` with each request left live until the next, every
/// record kept, failing on a mismatch or on a count the walk should have
/// reached and did not.
fn walked_inheriting(family: &Family, longest: u32) {
    let make_core = |store| toy_core(None, family.kernel, store);
    let setting = "each request left live until the next";
    let reached = inheriting::walk(family, &make_core, longest)
        .unwrap_or_else(|mismatch| panic!("with {setting}: {mismatch}"));
    println!("{}, {setting}: {reached}", family.name);
    let unreached = reached.unreached();
    assert!(
        is_as_inheriting_expects(&unreached, family.holds),
        "{}, {setting}: the walk left these counts at zero: {unreached:?}",
        family.name
    );
}

#[test]
fn a_solve_stored_over_a_call_s_child_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_constraint_over_a_call_s_child(), &Extent::GATE);
}

#[test]
fn a_solve_stored_at_an_instance_is_found_only_where_a_fresh_run_gives_it() {
    walked(&sibling_instances_of_one_source(), &Extent::GATE);
}

#[test]
fn a_solve_stored_over_plain_cells_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_plain_cells(), &Extent::GATE);
}

#[test]
fn a_solve_stored_under_limit_settings_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &limits_on_a_call_and_its_child_under_a_trial(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_under_one_children_setting_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_call_with_too_many_children_under_a_trial(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_a_call_s_child_at_two_depths(), &Extent::GATE);
}

#[test]
fn a_solve_over_a_grandchild_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_over_a_call_s_grandchild_at_two_depths(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_over_a_child_an_independent_call_declared_is_never_found_in_the_store() {
    walked(
        &a_constraint_over_a_child_an_independent_call_declared(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_whose_member_reads_an_input_through_a_cell_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_member_over_a_cell_over_an_input(), &Extent::GATE);
}

#[test]
fn a_solve_over_a_binding_passed_through_a_child_an_independent_call_declared_is_never_found_in_the_store()
 {
    walked(
        &a_constraint_over_a_binding_passed_through_a_child_an_independent_call_declared(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read_is_found_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read(),
        &Extent::GATE,
    );
}

#[test]
fn cells_stored_behind_a_guard_are_found_only_where_a_fresh_run_gives_them() {
    walked(&cells_behind_a_guard(), &Extent::GATE);
}

#[test]
fn a_solve_stored_under_roots_declared_alike_is_found_only_where_a_fresh_run_gives_it() {
    walked(&roots_of_one_source_binding_k(), &Extent::GATE);
}

#[test]
fn a_solve_stored_over_its_slot_s_arguments_is_found_only_where_a_fresh_run_gives_it() {
    walked(&slots_reading_their_arguments(), &Extent::GATE);
}

#[test]
fn a_child_inherited_with_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_call_declaring_its_child_only_when_on(), &Extent::GATE);
}

#[test]
fn a_grandchild_inherited_under_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_grandchild_under_a_call_declaring_its_child_only_when_on(),
        &Extent::GATE,
    );
}

#[test]
fn an_opaque_view_opener_s_reader_stored_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &an_opaque_view_opener_telling_whether_its_read_depended(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_under_one_kind_version_is_found_under_another_only_where_a_fresh_run_gives_it() {
    walked_across_a_version_bump(
        &a_solve_over_its_unknown_through_a_cell_or_directly(),
        &Extent::GATE,
    );
}

#[test]
fn a_cell_over_a_slow_node_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_cell_over_a_slow_node(), &Extent::GATE);
}

#[test]
#[should_panic(expected = "needs the toy kernel")]
fn a_family_with_a_slow_node_walked_without_the_toy_kernel_is_refused() {
    walked(
        &Family {
            kernel: Kernel::Absent,
            ..a_cell_over_a_slow_node()
        },
        &Extent::GATE,
    );
}

#[test]
#[should_panic(expected = "needs no toy kernel")]
fn a_family_with_no_slow_node_walked_on_the_toy_kernel_is_refused() {
    walked(
        &Family {
            kernel: Kernel::Toy,
            ..cells_behind_a_guard()
        },
        &Extent::GATE,
    );
}
