//! Tensegrity load analysis: a net of bars and cables under load (Tensegrity
//! T3b).
//!
//! PRD: `docs/prds/v0_6/tensegrity-structures.md` §6 / Tier-3 leaf T3b. This is
//! the entry point behind the dedicated `solver::tensegrity_load` ComputeNode
//! target.
//!
//! A bar/cable load problem is a membrane load problem with no patches, so
//! [`tensegrity_load_analysis`] calls [`membrane_load_analysis`] with none and
//! drops the surface results. [`crate::membrane_load`] documents the method, the
//! tension-only active set and the scope.

use crate::membrane_load::{
    BarMember, MembraneLoadError, MembraneLoadOptions, membrane_load_analysis,
};

/// Tuning knobs for [`tensegrity_load_analysis`].
pub type TensegrityLoadOptions = MembraneLoadOptions;

/// Reason a tensegrity load solve is infeasible. Surfaced by the trampoline as
/// an `E_TensegrityLoadInfeasible` diagnostic (PRD §8.1 contract).
pub type TensegrityLoadError = MembraneLoadError;

/// Result of a tensegrity load solve.
#[derive(Debug, Clone)]
pub struct TensegrityLoadSolve {
    /// Per-node displacement `u` (length = node count), in original node order.
    /// Fixed support nodes are exactly zero.
    pub displacements: Vec<[f64; 3]>,
    /// Per-member total axial force `Nᵢ = prestressᵢ + dNᵢ`, in input member
    /// order. Slack (dropped) cables report `0.0`.
    pub member_forces: Vec<f64>,
    /// Per-member force delta `dNᵢ` from the applied load, in input member
    /// order. Slack (dropped) cables report `−prestressᵢ` (their total force
    /// fell to `0`).
    pub member_force_deltas: Vec<f64>,
    /// Per-member slack mask, in input member order — `true` iff the member is
    /// a cable that the tension-only active set dropped.
    pub slack: Vec<bool>,
    /// Number of tension-only active-set passes performed before the fixed
    /// point (all members active ⇒ `1`).
    pub active_set_iterations: usize,
    /// Whether the solve converged. Always `true` on `Ok`: a capped inner CG
    /// pass is [`TensegrityLoadError::CgCapExhausted`] and an active set that
    /// misses its fixed point is [`TensegrityLoadError::ActiveSetDidNotConverge`].
    pub converged: bool,
}

/// Solve the tensegrity load-analysis problem.
///
/// `nodes` are the form-found node coordinates; `members` are the bar/cable
/// members (each carrying its node pair, kind, section, and prestress `N`);
/// `loads` is the per-node external force (length must equal `nodes.len()`);
/// `fixed_nodes` lists the support node indices (each pinned in all three
/// axes); `options` tunes the inner CG solve and the active-set cap.
///
/// # Errors
///
/// Those of [`membrane_load_analysis`], for a problem with no patches.
pub fn tensegrity_load_analysis(
    nodes: &[[f64; 3]],
    members: &[BarMember],
    loads: &[[f64; 3]],
    fixed_nodes: &[usize],
    options: &TensegrityLoadOptions,
) -> Result<TensegrityLoadSolve, TensegrityLoadError> {
    let solve = membrane_load_analysis(nodes, members, &[], loads, fixed_nodes, options)?;
    Ok(TensegrityLoadSolve {
        displacements: solve.displacements,
        member_forces: solve.member_forces,
        member_force_deltas: solve.member_force_deltas,
        slack: solve.member_slack,
        active_set_iterations: solve.active_set_iterations,
        converged: solve.converged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::BarSection;
    use crate::form_find::MemberKind;
    use crate::solver::CgSolverOptions;

    // ---- Validation / active-set guard tests (PRD §11 Q5) -----------------

    /// Build a cable [`BarMember`] joining `j`–`k`. Shared by the guard tests.
    fn cable(j: usize, k: usize, e: f64, a: f64, prestress: f64) -> BarMember {
        BarMember {
            nodes: (j, k),
            kind: MemberKind::Cable,
            section: BarSection { youngs_modulus: e, area: a },
            prestress,
        }
    }

    /// Tight inner-CG guard options with a caller-chosen active-set cap. The
    /// guard problems are tiny (≤ 3 nodes), so CG converges in a few iterations.
    fn guard_options(max_active_set_iters: usize) -> TensegrityLoadOptions {
        TensegrityLoadOptions {
            max_active_set_iters,
            cg: CgSolverOptions { tolerance: 1.0e-12, max_iter: 1000 },
            slack_tol: 0.0,
        }
    }

    // (a) `loads.len()` must equal `nodes.len()`: a short loads vector is a
    //     DimensionMismatch. The kernel must validate up-front rather than
    //     silently dropping the missing per-node forces.
    #[test]
    fn dimension_mismatch_loads_length() {
        let nodes = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
        let members = vec![
            cable(0, 1, 200.0e9, 1.0e-4, 5_000.0),
            cable(1, 2, 200.0e9, 1.0e-4, 5_000.0),
        ];
        let loads = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]]; // 2 ≠ 3 nodes
        let fixed_nodes = vec![0, 2];
        let result =
            tensegrity_load_analysis(&nodes, &members, &loads, &fixed_nodes, &guard_options(64));
        assert!(
            matches!(result, Err(TensegrityLoadError::DimensionMismatch)),
            "loads.len() != nodes.len() must be DimensionMismatch, got {result:?}",
        );
    }

    // (a′) A member referencing a node index outside `0..nodes.len()` is a
    //      DimensionMismatch, caught up-front before any assembly indexing.
    #[test]
    fn dimension_mismatch_member_node_index_out_of_range() {
        let nodes = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let members = vec![cable(0, 5, 200.0e9, 1.0e-4, 5_000.0)]; // node 5 ∉ 0..2
        let loads = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        let fixed_nodes = vec![0];
        let result =
            tensegrity_load_analysis(&nodes, &members, &loads, &fixed_nodes, &guard_options(64));
        assert!(
            matches!(result, Err(TensegrityLoadError::DimensionMismatch)),
            "out-of-range member node index must be DimensionMismatch, got {result:?}",
        );
    }

    // (b) Every node fixed ⇒ no free DOF to solve for ⇒ EmptyFreeSet.
    #[test]
    fn empty_free_set_all_nodes_fixed() {
        let nodes = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let members = vec![cable(0, 1, 200.0e9, 1.0e-4, 5_000.0)];
        let loads = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        let fixed_nodes = vec![0, 1]; // both (all) nodes anchored
        let result =
            tensegrity_load_analysis(&nodes, &members, &loads, &fixed_nodes, &guard_options(64));
        assert!(
            matches!(result, Err(TensegrityLoadError::EmptyFreeSet)),
            "all-fixed problem must be EmptyFreeSet, got {result:?}",
        );
    }

    // (c) The §11 Q5 active-set cap. The slackening collinear-cable problem
    //     needs two passes (drop, then confirm the fixed point); capping at one
    //     pass trips the ActiveSetDidNotConverge{iterations} guard instead of
    //     letting the loop reach its natural fixed point.
    #[test]
    fn active_set_did_not_converge_when_cap_below_natural_count() {
        let l = 2.0_f64;
        let e = 200.0e9_f64;
        let a = 1.0e-4_f64;
        let n0 = 5_000.0_f64;
        let p = 3.0 * n0;
        let nodes = vec![[0.0, 0.0, 0.0], [l, 0.0, 0.0], [2.0 * l, 0.0, 0.0]];
        let members = vec![cable(0, 1, e, a, n0), cable(1, 2, e, a, n0)];
        let loads = vec![[0.0, 0.0, 0.0], [p, 0.0, 0.0], [0.0, 0.0, 0.0]];
        let fixed_nodes = vec![0, 2];
        let result = tensegrity_load_analysis(
            &nodes,
            &members,
            &loads,
            &fixed_nodes,
            &guard_options(1), // natural count is 2 ⇒ a cap of 1 trips the guard
        );
        assert!(
            matches!(
                result,
                Err(TensegrityLoadError::ActiveSetDidNotConverge { iterations: 1 })
            ),
            "cap below natural count must be ActiveSetDidNotConverge{{ iterations: 1 }}, \
             got {result:?}",
        );
    }

    // ---- Disconnected-free-node guards (review: robustness_panic_on_valid_input) ----

    // (d) STATIC disconnected free node. A free node referenced by no member and
    //     absent from `fixed_nodes` has zero incident stiffness: its three DOFs
    //     reach `assemble_stiffness` with no diagonal entry, so the inner
    //     CG's Jacobi preconditioner (`extract_diag_jacobi`) would hit its
    //     unconditional `assert!` and PANIC — a contract violation the trampoline
    //     cannot catch (it runs outside any `catch_unwind`). The kernel must
    //     instead reject the singular / rigid-body tangent system up-front with a
    //     structured `SingularSystem` error. Topology: nodes 0,2 anchors; node 1
    //     free + cabled; node 3 a FREE ORPHAN at (5L, 5L, 0) touched by no member.
    #[test]
    fn singular_system_static_disconnected_free_node() {
        let l = 2.0_f64;
        let e = 200.0e9_f64;
        let a = 1.0e-4_f64;
        let n0 = 5_000.0_f64;
        let nodes = vec![
            [0.0, 0.0, 0.0],         // 0 anchor
            [l, 0.0, 0.0],           // 1 free + cabled
            [2.0 * l, 0.0, 0.0],     // 2 anchor
            [5.0 * l, 5.0 * l, 0.0], // 3 FREE ORPHAN — no member, not fixed
        ];
        let members = vec![cable(0, 1, e, a, n0), cable(1, 2, e, a, n0)];
        let loads = vec![
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0], // node 3 unloaded
        ];
        let fixed_nodes = vec![0, 2]; // node 3 deliberately left free
        let result =
            tensegrity_load_analysis(&nodes, &members, &loads, &fixed_nodes, &guard_options(64));
        assert!(
            matches!(result, Err(TensegrityLoadError::SingularSystem)),
            "a free node with no incident member must be SingularSystem (not a panic), \
             got {result:?}",
        );
    }

    // (e) DYNAMIC disconnected free node — a free node orphaned MID-SOLVE once
    //     the tension-only active set drops its only cable (the review's
    //     "touched by at least one active member" nuance, which the up-front
    //     step-16 guard cannot catch). node 0=(0,0,0) fixed; node 1=(L,0,0)
    //     free; a single cable (0,1) with prestress N0; apply an axial load
    //     (−P,0,0) at node 1 with P = 2·N0 (toward the anchor). Pass 1 is
    //     well-posed — c=(1,0,0), zero transverse load ⇒ u_x[1] = −P·L/(EA), so
    //     dN = (EA/L)·u_x = −P and the cable's total force N0+dN = N0−P = −N0 < 0
    //     ⇒ a guaranteed pass-1 drop. On pass 2 node 1 is touched by NO active
    //     member, and the kernel must return SingularSystem rather than panic.
    //
    //     RED against post-step-16 code: the up-front `touched` check passes
    //     (node 1 is cabled at the start), and pass 2's `solve_active_pass`
    //     grounds only unconnected FIXED nodes — the free orphan node 1 reaches
    //     solve_cg with no diagonal and trips extract_diag_jacobi's assert.
    //     step-18 adds the per-pass free-orphan guard that makes this GREEN.
    #[test]
    fn singular_system_dynamic_orphan_after_cable_drop() {
        let l = 2.0_f64;
        let e = 200.0e9_f64;
        let a = 1.0e-4_f64;
        let n0 = 5_000.0_f64;
        let p = 2.0 * n0; // axial load toward the anchor ⇒ cable slackens on pass 1
        let nodes = vec![[0.0, 0.0, 0.0], [l, 0.0, 0.0]];
        let members = vec![cable(0, 1, e, a, n0)];
        let loads = vec![[0.0, 0.0, 0.0], [-p, 0.0, 0.0]];
        let fixed_nodes = vec![0]; // node 1 free; orphaned once (0,1) drops
        let result =
            tensegrity_load_analysis(&nodes, &members, &loads, &fixed_nodes, &guard_options(64));
        assert!(
            matches!(result, Err(TensegrityLoadError::SingularSystem)),
            "a free node orphaned by a mid-solve cable drop must be SingularSystem \
             (not a panic), got {result:?}",
        );
    }

    // ---- task 12420 (Item 2): a capped inner CG pass is CgCapExhausted ------

    /// A constructed load problem: `(nodes, members, loads, fixed_nodes)`.
    type LoadProblem = (Vec<[f64; 3]>, Vec<BarMember>, Vec<[f64; 3]>, Vec<usize>);

    /// A well-posed prestressed cable chain 0–1–2–3 with anchors 0 and 3 and
    /// off-axis free nodes 1 and 2, coupled through cable (1,2), under an
    /// oblique load: no single CG iteration reaches the solution.
    fn coupled_chain_problem() -> LoadProblem {
        let (e, a, n0) = (200.0e9_f64, 1.0e-4_f64, 5_000.0_f64);
        let nodes = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.3, 0.2],
            [2.0, -0.1, 0.4],
            [3.0, 0.0, 0.0],
        ];
        let members = vec![
            cable(0, 1, e, a, n0),
            cable(1, 2, e, a, n0),
            cable(2, 3, e, a, n0),
        ];
        let mut loads = vec![[0.0, 0.0, 0.0]; nodes.len()];
        loads[1] = [10.0, 20.0, -5.0];
        (nodes, members, loads, vec![0, 3])
    }

    #[test]
    fn a_capped_inner_cg_pass_is_cg_cap_exhausted_not_singular() {
        let (nodes, members, loads, fixed) = coupled_chain_problem();
        let options = TensegrityLoadOptions {
            cg: CgSolverOptions {
                max_iter: 1,
                tolerance: 1e-30,
            },
            ..guard_options(64)
        };
        match tensegrity_load_analysis(&nodes, &members, &loads, &fixed, &options) {
            Err(TensegrityLoadError::CgCapExhausted(cap)) => {
                assert_eq!(cap.max_iter, 1);
                assert_eq!(cap.iterations, 1);
                assert!(
                    cap.relative_residual > cap.tolerance,
                    "a capped pass's residual is above its tolerance, got {cap:?}",
                );
            }
            other => panic!("a one-iteration cap must be CgCapExhausted, got {other:?}"),
        }
    }

    /// Control: the same problem with a working cap solves, so the failure
    /// above is the cap and not an infeasible problem.
    #[test]
    fn the_coupled_chain_solves_under_a_working_cap() {
        let (nodes, members, loads, fixed) = coupled_chain_problem();
        let solve = tensegrity_load_analysis(&nodes, &members, &loads, &fixed, &guard_options(64))
            .expect("the coupled chain is well posed");
        assert!(solve.converged);
    }
}
