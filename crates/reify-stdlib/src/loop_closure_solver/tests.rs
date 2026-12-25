use super::*;
use crate::loop_closure_value::JointValue;

// ── Public type API surface (step-11) ──────────────────────────────

#[test]
fn newton_config_default_values() {
    let cfg = NewtonConfig::default();
    assert_eq!(cfg.tol_pos_m, 1e-6);
    assert_eq!(cfg.tol_rot_rad, 1e-6);
    assert_eq!(cfg.max_iters, 50);
    assert_eq!(cfg.singularity_pivot_eps, 1e-12);
}

// ── newton_solve tests (step-13) ────────────────────────────────────

/// Build a residual+jacobian closure for a 1-D linear residual r(x) = x - target.
/// J column shape: [0,0,0, 1,0,0] (linear in x).
#[allow(clippy::type_complexity)] // test helper; unwrapping into a type alias would reduce clarity
fn linear_1d_closure(target: f64) -> impl FnMut(&[f64]) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    move |x: &[f64]| {
        assert_eq!(x.len(), 1);
        // Linear residual on first linear component.
        let r = vec![0.0, 0.0, 0.0, x[0] - target, 0.0, 0.0];
        // Single column: dr/dx0 = [0,0,0, 1,0,0].
        let j = vec![vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
        Some((r, j))
    }
}

#[test]
fn newton_solve_1d_linear_converges() {
    let cfg = NewtonConfig::default();
    let outcome = newton_solve(vec![0.5], linear_1d_closure(0.3), &cfg);
    match outcome {
        NewtonOutcome::Converged {
            x,
            iters,
            residual_norm,
        } => {
            assert!((x[0] - 0.3).abs() < 1e-9, "expected x≈0.3, got {}", x[0]);
            assert!(iters >= 1, "expected at least 1 iter");
            assert!(
                residual_norm < cfg.tol_pos_m * 2.0,
                "expected residual_norm < tol, got {residual_norm}"
            );
        }
        other => panic!("expected Converged, got {other:?}"),
    }
}

#[test]
fn newton_solve_max_iters_zero_returns_not_converged() {
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 0,
        ..NewtonConfig::default()
    };
    let outcome = newton_solve(vec![0.5], linear_1d_closure(0.3), &cfg);
    match outcome {
        NewtonOutcome::NotConverged { x, residual_norm } => {
            assert!((x[0] - 0.5).abs() < 1e-12);
            assert!(
                (residual_norm - 0.2).abs() < 1e-9,
                "expected residual_norm ≈ 0.2, got {residual_norm}"
            );
        }
        other => panic!("expected NotConverged, got {other:?}"),
    }
}

#[test]
fn newton_solve_2d_diagonal_converges() {
    let cfg = NewtonConfig::default();
    let closure = |x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        assert_eq!(x.len(), 2);
        // Two stacked 6-vector residuals, one per "loop".
        let mut r = vec![0.0; 12];
        r[3] = x[0] - 1.0; // residual loop 0, linear x
        r[9] = x[1] - 2.0; // residual loop 1, linear x
        // Two columns, each 12-element.
        let mut c0 = vec![0.0; 12];
        c0[3] = 1.0;
        let mut c1 = vec![0.0; 12];
        c1[9] = 1.0;
        Some((r, vec![c0, c1]))
    };
    let outcome = newton_solve(vec![0.0, 0.0], closure, &cfg);
    match outcome {
        NewtonOutcome::Converged { x, iters, .. } => {
            assert!((x[0] - 1.0).abs() < 1e-9);
            assert!((x[1] - 2.0).abs() < 1e-9);
            assert!(iters >= 1);
        }
        other => panic!("expected Converged, got {other:?}"),
    }
}

#[test]
fn newton_solve_rank_deficient_jacobian_returns_singular() {
    let cfg = NewtonConfig::default();
    // 2 free vars, but both columns are scaled copies of each other →
    // J^T J is singular (rank 1).
    let closure = |x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        assert_eq!(x.len(), 2);
        let r = vec![0.0, 0.0, 0.0, x[0] + 2.0 * x[1] - 1.0, 0.0, 0.0];
        // c0 = [0,0,0, 1,0,0]; c1 = [0,0,0, 2,0,0] = 2*c0
        let c0 = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let c1 = vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0];
        Some((r, vec![c0, c1]))
    };
    let outcome = newton_solve(vec![0.0, 0.0], closure, &cfg);
    match outcome {
        NewtonOutcome::Singular { x, .. } => {
            // x is whatever we had on the iteration that detected singularity
            assert_eq!(x.len(), 2);
        }
        other => panic!("expected Singular, got {other:?}"),
    }
}

// ── Off-diagonal JᵀJ regression guard (step-3) ─────────────────────

#[test]
fn newton_solve_2d_off_diagonal_jtj_converges() {
    // Construct a 2-free-variable problem where the two Jacobian columns
    // share components, so JᵀJ has a non-zero off-diagonal.
    //
    // Two stacked 12-element residuals (two "loops"):
    //   r[3]  = 2*x[0] + x[1] - 4   (linear-x component of loop 0)
    //   r[9]  = x[0]  + 3*x[1] - 5  (linear-x component of loop 1)
    //
    // Columns of the Jacobian:
    //   c0 = [..., 2, ..., 1, ...]  (dr/dx0)
    //   c1 = [..., 1, ..., 3, ...]  (dr/dx1)
    //
    // JᵀJ = [[c0·c0, c0·c1], [c1·c0, c1·c1]] = [[5, 5], [5, 10]]
    //   → off-diagonal entry of 5, so LDLᵀ correctness is exercised on a
    //     JᵀJ whose lower-triangle-only storage carries a real off-diagonal
    //     entry (rather than the trivial diagonal case).
    //
    // Closed-form root: 2x+y=4, x+3y=5 ⟹ x=1.4, y=1.2.
    let cfg = NewtonConfig::default();
    let closure = |x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        assert_eq!(x.len(), 2);
        let mut r = vec![0.0; 12];
        r[3] = 2.0 * x[0] + x[1] - 4.0;
        r[9] = x[0] + 3.0 * x[1] - 5.0;
        let mut c0 = vec![0.0; 12];
        c0[3] = 2.0;
        c0[9] = 1.0;
        let mut c1 = vec![0.0; 12];
        c1[3] = 1.0;
        c1[9] = 3.0;
        Some((r, vec![c0, c1]))
    };
    let outcome = newton_solve(vec![0.0, 0.0], closure, &cfg);
    match outcome {
        NewtonOutcome::Converged {
            x,
            iters,
            residual_norm,
        } => {
            assert!(
                (x[0] - 1.4).abs() < 1e-9,
                "expected x[0] ≈ 1.4, got {}",
                x[0]
            );
            assert!(
                (x[1] - 1.2).abs() < 1e-9,
                "expected x[1] ≈ 1.2, got {}",
                x[1]
            );
            assert!(iters >= 1, "expected at least 1 Newton iteration");
            assert!(
                residual_norm < 1e-8,
                "expected tight residual at convergence, got {residual_norm}"
            );
        }
        other => panic!("expected Converged, got {other:?}"),
    }
}

// ── position_rotation_norms partial-chunk contract (suggestion 3) ──

/// Documented best-effort behavior on malformed input: the trailing
/// partial chunk is split by index — first 3 entries contribute to
/// `ang2`, remaining (up to 2) to `lin2`.  Exercises the assertion-free
/// `position_rotation_norms_by_index` core directly (rather than the
/// `debug_assert!`-guarded `position_rotation_norms` wrapper) so this
/// coverage is profile-invariant instead of release-only.
#[test]
fn position_rotation_norms_partial_chunk_partitions_by_index() {
    // 8-element residual: full 6-chunk + 2-element partial.  The
    // partial's indices 0..2 are angular, so both go to ang2.
    let r = [3.0_f64, 4.0, 0.0, 0.0, 0.0, 0.0, 5.0, 12.0];
    let (ang, lin) = super::position_rotation_norms_by_index(&r);
    // ang2 = 3² + 4² + 5² + 12² = 9 + 16 + 25 + 144 = 194 → sqrt ≈ 13.9284
    assert!((ang - 194.0_f64.sqrt()).abs() < 1e-12);
    // lin2 = 0 → 0
    assert!(lin.abs() < 1e-12);

    // 10-element residual: full 6-chunk + 4-element partial.  Indices
    // 0..2 angular, index 3 linear.
    let r2 = [0.0_f64; 6]
        .iter()
        .copied()
        .chain([1.0, 2.0, 3.0, 4.0])
        .collect::<Vec<f64>>();
    let (ang2, lin2) = super::position_rotation_norms_by_index(&r2);
    // ang² = 1 + 4 + 9 = 14 → sqrt ≈ 3.7417
    assert!((ang2 - 14.0_f64.sqrt()).abs() < 1e-12);
    // lin² = 16 → 4
    assert!((lin2 - 4.0).abs() < 1e-12);
}

/// Empty residual must collapse to zero norms.
#[test]
fn position_rotation_norms_empty_residual_returns_zero() {
    let (ang, lin) = super::position_rotation_norms(&[]);
    assert_eq!(ang, 0.0);
    assert_eq!(lin, 0.0);
}

/// In dev (debug_assertions on), partial-chunk input must panic
/// loudly — this catches caller bugs at the source.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "not a multiple of 6")]
fn position_rotation_norms_partial_chunk_panics_in_dev() {
    let r = vec![1.0, 2.0, 3.0]; // length 3, not multiple of 6
    let _ = super::position_rotation_norms(&r);
}

// ── Non-linear convergence (suggestion 4) ───────────────────────────

#[test]
fn newton_solve_quadratic_converges_via_multiple_iters() {
    // r(x) = x[0]^2 - 4, J = 2*x[0].  True roots ±2.  Starting from
    // x = 5 the linear case from before would solve in 1 iter; the
    // quadratic requires several Newton steps.  Catches sign-errors
    // and ordering bugs in the Jacobian assembly that the linear
    // tests can't surface.
    let cfg = NewtonConfig {
        tol_pos_m: 1e-9,
        tol_rot_rad: 1e-9,
        max_iters: 50,
        ..NewtonConfig::default()
    };
    let closure = |x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        assert_eq!(x.len(), 1);
        let r = vec![0.0, 0.0, 0.0, x[0] * x[0] - 4.0, 0.0, 0.0];
        let j = vec![vec![0.0, 0.0, 0.0, 2.0 * x[0], 0.0, 0.0]];
        Some((r, j))
    };
    let outcome = newton_solve(vec![5.0], closure, &cfg);
    match outcome {
        NewtonOutcome::Converged {
            x,
            iters,
            residual_norm,
        } => {
            assert!((x[0] - 2.0).abs() < 1e-6, "expected x≈2.0, got {}", x[0]);
            assert!(
                iters >= 2,
                "non-linear case must require multiple Newton iters; got iters={iters}"
            );
            assert!(
                residual_norm < 1e-9,
                "expected residual_norm < 1e-9 at convergence, got {residual_norm}"
            );
        }
        other => panic!("expected Converged on quadratic, got {other:?}"),
    }
}

// ── Residual-consistency invariant (suggestion 1) ───────────────────

#[test]
fn newton_solve_not_converged_residual_matches_returned_x() {
    // Force NotConverged with max_iters > 0 and a residual that the
    // Newton step won't fully resolve at the final iterate (we
    // construct a linear residual whose root is reachable, but cap
    // max_iters before the convergence-check iteration runs).
    //
    // Linear residual r(x) = x[0] - 0.3, J = 1.  From x0 = 0.5:
    //   iter 0:  r(0.5) = 0.2 → step → x = 0.3
    //   iter 1:  r(0.3) = 0.0 → would converge.
    // With max_iters = 1 we exit AFTER stepping at iter 0 without
    // the iter-1 convergence check.  The returned x must be 0.3,
    // and the returned residual_norm must be the norm of r(x=0.3) = 0,
    // NOT the pre-step r(x=0.5) = 0.2.
    let cfg = NewtonConfig {
        tol_pos_m: 1e-12,
        tol_rot_rad: 1e-12,
        max_iters: 1,
        ..NewtonConfig::default()
    };
    let outcome = newton_solve(vec![0.5], linear_1d_closure(0.3), &cfg);
    match outcome {
        NewtonOutcome::NotConverged { x, residual_norm } => {
            assert!((x[0] - 0.3).abs() < 1e-9, "expected x≈0.3, got {}", x[0]);
            // r(0.3) = 0 → residual_norm should be ≈ 0, not 0.2.
            assert!(
                residual_norm < 1e-9,
                "residual_norm should match r(x_final)=0, got {residual_norm}"
            );
        }
        other => panic!("expected NotConverged, got {other:?}"),
    }
}

// ── Divergence guard (suggestion 2) ─────────────────────────────────

#[test]
fn newton_solve_divergence_guard_bails_out_on_monotonic_growth() {
    // Construct a closure whose residual grows monotonically with
    // each iteration, simulating an undamped Gauss-Newton run-away.
    //
    // We track call count via a Cell so the closure is FnMut.  Each
    // call returns a residual whose linear x-component is `2.0 *
    // call_count` and whose Jacobian column is identity (so the
    // Newton step = -residual, but we ignore the geometry — what
    // matters is that the *next* call sees a larger residual).
    let mut iter_counter: usize = 0;
    let closure = move |_x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        iter_counter += 1;
        // Residual grows linearly with iteration.
        let r = vec![0.0, 0.0, 0.0, iter_counter as f64, 0.0, 0.0];
        // Identity-ish J — the algebraic step doesn't matter, the
        // closure's residual ramp drives divergence detection.
        let j = vec![vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
        Some((r, j))
    };
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 50,
        ..NewtonConfig::default()
    };
    let outcome = newton_solve(vec![0.0], closure, &cfg);
    match outcome {
        NewtonOutcome::NotConverged { residual_norm, .. } => {
            // Guard fires after DIVERGENCE_LIMIT (=3) consecutive
            // increases.  We start at iter 0 with norm 1, then 2, 3, 4.
            // First "increase" tracked at iter 1 (1→2), streak=1.
            // Iter 2 (2→3): streak=2.  Iter 3 (3→4): streak=3 → bail.
            // Final norm should be at iter 3's residual = 4.
            assert!(
                residual_norm.is_finite(),
                "expected finite residual_norm at divergence bail-out"
            );
            assert!(
                (residual_norm - 4.0).abs() < 1e-12,
                "expected residual_norm == 4.0 at divergence bail-out (iter 3 ramp = 1→2→3→4), got {residual_norm}"
            );
        }
        other => panic!("expected NotConverged from divergence guard, got {other:?}"),
    }
}

#[test]
fn newton_solve_closure_returning_none_returns_not_converged() {
    let cfg = NewtonConfig::default();
    let closure = |_x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> { None };
    let outcome = newton_solve(vec![0.5], closure, &cfg);
    match outcome {
        NewtonOutcome::NotConverged { x, residual_norm } => {
            assert_eq!(x, vec![0.5]);
            assert!(residual_norm.is_infinite() || residual_norm.is_nan());
        }
        other => panic!("expected NotConverged, got {other:?}"),
    }
}

// ── solve_loop_closure tests (step-15, step-17, step-19) ────────────

use crate::eval_builtin;
use reify_ir::Value;

fn axis_x() -> Value {
    reify_test_support::direction_val(1.0, 0.0, 0.0)
}

fn axis_z() -> Value {
    reify_test_support::direction_val(0.0, 0.0, 1.0)
}

fn length_range(lo: f64, up: f64) -> Value {
    Value::Range {
        lower: Some(Box::new(Value::length(lo))),
        upper: Some(Box::new(Value::length(up))),
        lower_inclusive: true,
        upper_inclusive: true,
    }
}

fn angle_range(lo: f64, up: f64) -> Value {
    Value::Range {
        lower: Some(Box::new(Value::angle(lo))),
        upper: Some(Box::new(Value::angle(up))),
        lower_inclusive: true,
        upper_inclusive: true,
    }
}

fn prismatic_x_0_to_1() -> Value {
    eval_builtin("prismatic", &[axis_x(), length_range(0.0, 1.0)])
}

fn revolute_z_0_to_pi() -> Value {
    eval_builtin(
        "revolute",
        &[axis_z(), angle_range(0.0, std::f64::consts::PI)],
    )
}

#[test]
fn solve_loop_closure_midpoint_max_iters_zero_returns_midpoint_in_x() {
    // chain_b's joint is prismatic_x with range 0..1m → midpoint 0.5m.
    // Setting max_iters=0 should return NotConverged with x = [0.5]
    // (the midpoint, before any Newton step).
    let chain_a = vec![prismatic_x_0_to_1()];
    // α-pre bridge: per-joint motion values typed as Vec<JointValue>
    // (all `Scalar` for these scalar-joint chains).  solve_loop_closure
    // still consumes `&[f64]` in α-pre, so the values pass through
    // `flatten_dofs` at the call boundary.  flatten_dofs of a single
    // `Scalar(0.5)` is exactly `vec![0.5]`, so behaviour is preserved.
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    let free_b = vec![0];
    let strategy = StartStrategy::Midpoint;
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 0,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::NotConverged { x, .. } => {
            assert_eq!(x.len(), 1);
            assert!(
                (x[0] - 0.5).abs() < 1e-12,
                "expected midpoint x=[0.5], got {x:?}"
            );
        }
        other => panic!("expected NotConverged with midpoint x, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_midpoint_converges() {
    // Midpoint init at 0.5m, but chain_a's value is also 0.5m so we are
    // at the root immediately — trivially Converged in 0 iterations.
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    let free_b = vec![0];
    let strategy = StartStrategy::Midpoint;
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::Converged { x, .. } => {
            assert!((x[0] - 0.5).abs() < 1e-6);
        }
        other => panic!("expected Converged, got {other:?}"),
    }
}

// ── Tolerance plumbing tests (step-19) ──────────────────────────────

#[test]
fn solve_loop_closure_loose_position_tol_converges_quickly() {
    // chain_a fixed at 0.5m; chain_b's free var starts at 0.499m.
    // Initial residual ~1mm in linear x. With a loose 1e-3 m tolerance,
    // we should converge ~immediately (Newton solves the linear case
    // in 1 iter to machine precision anyway).
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.499)];
    let free_b = vec![0];
    // WarmStart payload is an abstract Newton-state seed (NOT a chain
    // motion-value vector — its length matches `free_b`, not chain_b),
    // so it stays `Vec<f64>` per the α-pre scope.
    let strategy = StartStrategy::WarmStart(vec![0.499]);
    let cfg_loose = NewtonConfig {
        tol_pos_m: 1e-3,
        tol_rot_rad: 1e-3,
        max_iters: 100,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg_loose,
    );
    match outcome {
        NewtonOutcome::Converged { residual_norm, .. } => {
            assert!(
                residual_norm < 1e-3,
                "residual_norm should be below loose tol 1e-3, got {residual_norm}"
            );
        }
        other => panic!("expected Converged with loose tol, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_tight_tol_still_converges() {
    // Same starting point, but tight 1e-9 tolerance. Linear case →
    // Newton finds the root in 1 step regardless of tol.
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.499)];
    let free_b = vec![0];
    let strategy = StartStrategy::WarmStart(vec![0.499]);
    let cfg_tight = NewtonConfig {
        tol_pos_m: 1e-9,
        tol_rot_rad: 1e-9,
        max_iters: 100,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg_tight,
    );
    match outcome {
        NewtonOutcome::Converged { residual_norm, .. } => {
            assert!(
                residual_norm < 1e-9,
                "residual_norm should be below tight tol 1e-9, got {residual_norm}"
            );
        }
        other => panic!("expected Converged with tight tol, got {other:?}"),
    }
}

#[test]
fn newton_solve_split_tolerance_rotational_below_linear_above_not_converged() {
    // Build a contrived residual closure where:
    //   linear residual = 1e-2 (above tol_pos_m = 1e-3)
    //   angular residual = 1e-5 (below tol_rot_rad = 1e-3)
    // Convergence rule MUST require BOTH to be below their respective
    // tolerances — so this should NOT report Converged, even though one
    // sub-norm is below tol.
    // We use max_iters=0 so we cleanly exit with NotConverged at the
    // initial residual (without taking a Newton step that would change
    // the analysis).
    let cfg = NewtonConfig {
        tol_pos_m: 1e-3,
        tol_rot_rad: 1e-3,
        max_iters: 0,
        ..NewtonConfig::default()
    };
    let closure = |_x: &[f64]| -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
        // [ω_x, ω_y, ω_z, v_x, v_y, v_z]
        let r = vec![1e-5, 0.0, 0.0, 1e-2, 0.0, 0.0];
        let j = vec![vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
        Some((r, j))
    };
    let outcome = newton_solve(vec![0.0], closure, &cfg);
    match outcome {
        NewtonOutcome::NotConverged { residual_norm, .. } => {
            // residual_norm = sqrt((1e-5)^2 + (1e-2)^2) ≈ 1e-2
            assert!(
                (residual_norm - 1e-2).abs() < 1e-7,
                "expected residual_norm ≈ 1e-2, got {residual_norm}"
            );
        }
        other => panic!(
            "linear above tol must NOT converge even when angular below tol; got {other:?}"
        ),
    }
}

// ── Non-linear loop closure (suggestion 4) ──────────────────────────

#[test]
fn solve_loop_closure_revolute_then_prismatic_converges_with_rotation() {
    // chain = [revolute_z, prismatic_x] — non-commuting composition:
    // the prismatic translation happens in the rotated frame, so the
    // SE(3) residual is genuinely non-linear in the free vars.
    // chain_a fixed at (θ=π/3, t=0.5) → end-effector at
    //   T = R_z(π/3) · Trans_x(0.5) → translation (0.25, 0.433, 0).
    // chain_b free at (θ, t) starting from (0.0, 0.0).  Solver must
    // recover (π/3, 0.5).  Newton with FD Jacobian should still
    // converge but on a residual whose linear/angular parts are
    // *both* non-trivial — this exercises sign-/ordering-bugs in the
    // Jacobian assembly that single-prismatic tests cannot.
    let chain_a = vec![revolute_z_0_to_pi(), prismatic_x_0_to_1()];
    let theta_a = std::f64::consts::PI / 3.0;
    let vals_a = vec![JointValue::Scalar(theta_a), JointValue::Scalar(0.5)];
    let chain_b = vec![revolute_z_0_to_pi(), prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0), JointValue::Scalar(0.0)];
    let free_b = vec![0, 1];
    let strategy = StartStrategy::WarmStart(vec![0.1, 0.1]);
    // Generous max_iters; tight tol so we exercise convergence rate.
    let cfg = NewtonConfig {
        tol_pos_m: 1e-8,
        tol_rot_rad: 1e-8,
        max_iters: 50,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::Converged {
            x,
            iters: _,
            residual_norm,
        } => {
            assert_eq!(x.len(), 2);
            // Rotation about z must match.
            assert!(
                (x[0] - theta_a).abs() < 1e-5,
                "expected θ ≈ {theta_a}, got {}",
                x[0]
            );
            // Prismatic length must match.
            assert!((x[1] - 0.5).abs() < 1e-5, "expected t ≈ 0.5, got {}", x[1]);
            assert!(
                residual_norm < 1e-6,
                "expected tight residual after convergence, got {residual_norm}"
            );
        }
        other => panic!("expected Converged on revolute+prismatic loop closure, got {other:?}"),
    }
}

// ── InvalidInput contract tests (suggestion 7) ──────────────────────

#[test]
fn solve_loop_closure_warm_start_length_mismatch_returns_invalid_input() {
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    let free_b = vec![0];
    // WarmStart length 2 ≠ free_b length 1.
    let strategy = StartStrategy::WarmStart(vec![0.0, 0.1]);
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );
    match outcome {
        NewtonOutcome::InvalidInput { reason } => {
            assert!(
                reason.contains("WarmStart length"),
                "expected reason to mention WarmStart length, got {reason:?}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_midpoint_free_b_out_of_range_returns_invalid_input() {
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    // free_b index 5 is out of range for chain_b of length 1.
    let free_b = vec![5];
    let strategy = StartStrategy::Midpoint;
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );
    match outcome {
        NewtonOutcome::InvalidInput { reason } => {
            assert!(
                reason.contains("out of range"),
                "expected reason to mention out-of-range index, got {reason:?}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_warm_start_free_b_out_of_range_returns_invalid_input() {
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    // free_b index 5 is out of range for chain_b of length 1.
    let free_b = vec![5];
    // WarmStart vec has length 1 to match free_b len — so the length-mismatch
    // guard does NOT pre-empt the new chain_b bound check.
    let strategy = StartStrategy::WarmStart(vec![0.0]);
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );
    match outcome {
        NewtonOutcome::InvalidInput { reason } => {
            // Must pin the *chain_b* guard specifically — both new validation
            // messages contain "out of range", so asserting "chain_b" ensures
            // this test exercises the right bound.
            assert!(
                reason.contains("chain_b"),
                "expected reason to mention chain_b, got {reason:?}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_warm_start_free_b_index_exceeds_vals_b_initial_returns_invalid_input() {
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    // chain_b has 2 joints so free_b[0]=1 passes the chain_b bound check.
    let chain_b = vec![prismatic_x_0_to_1(), prismatic_x_0_to_1()];
    // vals_b_initial has only 1 entry — free_b[0]=1 is OOB here.
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    let free_b = vec![1];
    // WarmStart vec length 1 matches free_b len — length-mismatch guard does not fire.
    let strategy = StartStrategy::WarmStart(vec![0.0]);
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );
    match outcome {
        NewtonOutcome::InvalidInput { reason } => {
            assert!(
                reason.contains("vals_b_initial"),
                "expected reason to mention vals_b_initial, got {reason:?}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_midpoint_missing_range_returns_invalid_input() {
    // A revolute Map without a range field — joint_range_midpoint → None.
    // Build a malformed Map directly.
    let mut bad_joint_map = std::collections::BTreeMap::new();
    bad_joint_map.insert(
        Value::String("kind".to_string()),
        Value::String("revolute".to_string()),
    );
    bad_joint_map.insert(
        Value::String("axis".to_string()),
        reify_test_support::direction_val(0.0, 0.0, 1.0),
    );
    // No "range" key.
    let bad_joint = Value::Map(bad_joint_map);
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![bad_joint];
    let vals_b_initial = vec![JointValue::Scalar(0.0)];
    let free_b = vec![0];
    let strategy = StartStrategy::Midpoint;
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );
    match outcome {
        NewtonOutcome::InvalidInput { reason } => {
            assert!(
                reason.contains("joint_range_midpoint"),
                "expected reason to mention joint_range_midpoint, got {reason:?}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_warm_start_converges_single_prismatic() {
    // chain_a fixed at 0.5m; chain_b's free var should converge there.
    let chain_a = vec![prismatic_x_0_to_1()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let chain_b = vec![prismatic_x_0_to_1()];
    let vals_b_initial = vec![JointValue::Scalar(0.0)]; // FREE var
    let free_b = vec![0];
    let strategy = StartStrategy::WarmStart(vec![0.0]);
    let cfg = NewtonConfig::default();

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::Converged { x, .. } => {
            assert_eq!(x.len(), 1);
            assert!(
                (x[0] - 0.5).abs() < 1e-6,
                "expected x[0] ≈ 0.5, got {}",
                x[0]
            );
        }
        other => panic!("expected Converged, got {other:?}"),
    }
}

// ── solve_normal_equations flat-buffer unit tests (step-1) ────────────

#[test]
fn solve_normal_equations_flat_solves_pd_2x2_in_place() {
    // A = [[2, 1], [1, 3]] (row-major: [2.0, 1.0, 1.0, 3.0])
    // b = [4, 5]  →  Ax = b  →  x = [1.4, 1.2]
    // (2x+y=4, x+3y=5 ⟹ x=1.4, y=1.2)
    let mut a = vec![2.0_f64, 1.0, 1.0, 3.0];
    let mut b = vec![4.0_f64, 5.0];
    let result = super::solve_normal_equations(&mut a, &mut b, 2, 1e-12, &[]);
    assert!(result, "expected solve to succeed on PD matrix");
    assert!(
        (b[0] - 1.4).abs() < 1e-9,
        "expected b[0] ≈ 1.4, got {}",
        b[0]
    );
    assert!(
        (b[1] - 1.2).abs() < 1e-9,
        "expected b[1] ≈ 1.2, got {}",
        b[1]
    );
}

#[test]
fn solve_normal_equations_flat_singular_returns_false() {
    // A = [[1, 2], [2, 4]] — rank-1 (singular): D[1,1] = 4 - 2²·1 = 0.
    let mut a = vec![1.0_f64, 2.0, 2.0, 4.0];
    let mut b = vec![1.0_f64, 2.0];
    let result = super::solve_normal_equations(&mut a, &mut b, 2, 1e-12, &[]);
    assert!(!result, "expected solve to fail on singular matrix");
}

#[test]
fn solve_normal_equations_flat_n_zero_returns_true() {
    // n = 0 edge case: empty slices must return true immediately.
    let mut a: Vec<f64> = vec![];
    let mut b: Vec<f64> = vec![];
    let result = super::solve_normal_equations(&mut a, &mut b, 0, 1e-12, &[]);
    assert!(result, "expected solve to succeed on n=0 (trivial case)");
}

// ── mechanism_loop_closure_chains tests (step-7) ─────────────────────

/// `mechanism_loop_closure_chains` on a closed-chain mechanism returns
/// `Some(vec![LoopClosureChain::WellFormed { chain_a, chain_b }])` with
/// the world sentinel stripped from each path and the chains terminating
/// at the closing joint.
///
/// Scenario: parent-conflict via `body(m0, solid_a, j_x, j_a)` then
/// `body(m1, solid_b, j_x, j_b)`. The expected paths are:
///   path_a = [world, j_a, j_x]  (spanning-tree walk, terminating at j_x)
///   path_b = [world, j_b]       (walk to the closing edge's parent j_b)
/// After world-sentinel stripping:
///   chain_a = [j_a, j_x]
///   chain_b = [j_b]
/// j_x appears ZERO times in chain_b (task 7186: the closing joint is
/// composed on chain_a only), which is `> 1` false → WellFormed.
#[test]
fn mechanism_loop_closure_chains_extracts_pairs() {
    use crate::eval_builtin;

    // Build joints (from existing test helpers in this file).
    let j_a = eval_builtin("prismatic", &[axis_x(), length_range(0.0, 1.0)]);
    let j_b = eval_builtin(
        "prismatic",
        &[
            reify_test_support::direction_val(0.0, 1.0, 0.0),
            length_range(0.0, 1.0),
        ],
    );
    let j_x = revolute_z_0_to_pi();
    let solid_a = Value::String("solidA".to_string());
    let solid_b = Value::String("solidB".to_string());

    let m0 = eval_builtin("mechanism", &[]);
    let m1 = eval_builtin("body", &[m0, solid_a, j_x.clone(), j_a.clone()]);
    let m2 = eval_builtin("body", &[m1, solid_b, j_x.clone(), j_b.clone()]);

    let chains = super::mechanism_loop_closure_chains(&m2);
    assert!(
        chains.is_some(),
        "mechanism_loop_closure_chains must return Some for a valid mechanism"
    );
    let pairs = chains.unwrap();
    assert_eq!(pairs.len(), 1, "one loop-closure pair expected");

    let (chain_a, chain_b, cj) = match &pairs[0] {
        super::LoopClosureChain::WellFormed {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!("expected WellFormed, got {:?}", other),
    };
    // chain_a = [j_a, j_x] (world sentinel stripped from [world, j_a, j_x])
    assert_eq!(chain_a.len(), 2, "chain_a should have 2 elements");
    assert_eq!(&chain_a[0], &j_a, "chain_a[0] should be j_a");
    assert_eq!(
        &chain_a[1], &j_x,
        "chain_a[1] should be j_x (closing joint)"
    );
    // chain_b = [j_b] (world sentinel stripped from [world, j_b]).
    // Task 7186 defect A: this used to be [j_b, j_x]; re-composing the
    // closing joint on both sides conjugates the residual rather than
    // cancelling out of it.
    assert_eq!(chain_b.len(), 1, "chain_b should have 1 element");
    assert_eq!(&chain_b[0], &j_b, "chain_b[0] should be j_b");
    assert!(
        !chain_b.contains(&j_x),
        "chain_b must NOT contain the closing joint j_x"
    );
    // closing_joint is propagated from the loop-closure record — the
    // only place a consumer can read it now that chain_b omits it.
    assert_eq!(cj, &j_x, "closing_joint should be j_x");
}

/// `mechanism_loop_closure_chains` on an open-chain mechanism (no loop
/// closures) returns `Some(vec![])` — an empty list of pairs.
#[test]
fn mechanism_loop_closure_chains_open_chain_returns_empty_vec() {
    use crate::eval_builtin;

    let j_a = prismatic_x_0_to_1();
    let solid_a = Value::String("solidA".to_string());

    let m0 = eval_builtin("mechanism", &[]);
    let m1 = eval_builtin("body", &[m0, solid_a, j_a]);

    let chains = super::mechanism_loop_closure_chains(&m1);
    assert_eq!(
        chains,
        Some(vec![]),
        "open-chain mechanism must return Some(empty vec)"
    );
}

/// `mechanism_loop_closure_chains` on a non-Mechanism value returns `None`.
#[test]
fn mechanism_loop_closure_chains_non_mechanism_returns_none() {
    // Non-Map.
    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Int(42)),
        None,
        "Int input must return None"
    );

    // Map with wrong kind.
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("joint".to_string()),
    );
    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Map(m)),
        None,
        "Map with kind='joint' (not 'mechanism') must return None"
    );

    // World sentinel.
    let world = crate::eval_builtin("world", &[]);
    assert_eq!(
        super::mechanism_loop_closure_chains(&world),
        None,
        "world sentinel must return None"
    );
}

/// `mechanism_loop_closure_chains` accumulates ALL loop-closure entries
/// in iteration order. A regression that returned only the first entry
/// (or dropped a later entry) would be caught here.
#[test]
fn mechanism_loop_closure_chains_extracts_multiple_pairs() {
    use std::collections::BTreeMap;

    // Build joint Maps used as path elements.
    let world = crate::eval_builtin("world", &[]);
    let j_a = prismatic_x_0_to_1();
    let j_b = revolute_z_0_to_pi();
    let j_x = Value::Map({
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String("joint".to_string()),
        );
        m.insert(
            Value::String("tag".to_string()),
            Value::String("x".to_string()),
        );
        m
    });
    let j_y = Value::Map({
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String("joint".to_string()),
        );
        m.insert(
            Value::String("tag".to_string()),
            Value::String("y".to_string()),
        );
        m
    });

    // Hand-construct a Mechanism Map with two loop_closure records.
    let mut lc1 = BTreeMap::new();
    lc1.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    lc1.insert(Value::String("body_id".to_string()), Value::Int(1));
    lc1.insert(Value::String("closing_joint".to_string()), j_x.clone());
    lc1.insert(
        Value::String("path_a".to_string()),
        Value::List(vec![world.clone(), j_a.clone(), j_x.clone()]),
    );
    lc1.insert(
        Value::String("path_b".to_string()),
        Value::List(vec![world.clone(), j_b.clone()]),
    );

    let mut lc2 = BTreeMap::new();
    lc2.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    lc2.insert(Value::String("body_id".to_string()), Value::Int(2));
    lc2.insert(Value::String("closing_joint".to_string()), j_y.clone());
    lc2.insert(
        Value::String("path_a".to_string()),
        Value::List(vec![world.clone(), j_a.clone(), j_y.clone()]),
    );
    lc2.insert(
        Value::String("path_b".to_string()),
        Value::List(vec![world.clone(), j_b.clone()]),
    );

    let mut mech = BTreeMap::new();
    mech.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    mech.insert(
        Value::String("loop_closures".to_string()),
        Value::List(vec![Value::Map(lc1), Value::Map(lc2)]),
    );

    let chains = super::mechanism_loop_closure_chains(&Value::Map(mech));
    let pairs = chains.expect("two-entry mechanism must return Some");
    assert_eq!(pairs.len(), 2, "both loop-closure entries must surface");

    // First pair: chain_a = [j_a, j_x], chain_b = [j_b], closing_joint = j_x.
    // j_x appears ZERO times in chain_b → WellFormed.
    let (chain_a0, chain_b0, cj0) = match &pairs[0] {
        super::LoopClosureChain::WellFormed {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!("expected WellFormed for first pair, got {:?}", other),
    };
    assert_eq!(chain_a0, &vec![j_a.clone(), j_x.clone()]);
    assert_eq!(chain_b0, &vec![j_b.clone()]);
    assert_eq!(cj0, &j_x, "first pair closing_joint should be j_x");

    // Second pair: chain_a = [j_a, j_y], chain_b = [j_b], closing_joint = j_y.
    // j_y appears ZERO times in chain_b → WellFormed.
    let (chain_a1, chain_b1, cj1) = match &pairs[1] {
        super::LoopClosureChain::WellFormed {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!("expected WellFormed for second pair, got {:?}", other),
    };
    assert_eq!(chain_a1, &vec![j_a.clone(), j_y.clone()]);
    assert_eq!(chain_b1, &vec![j_b.clone()]);
    assert_eq!(cj1, &j_y, "second pair closing_joint should be j_y");
}

/// **Task 7186 amendment — the ANCESTOR case must classify as `Cycle`.**
///
/// A closing edge can be BOTH a parent conflict AND have its `at` sitting
/// on `parent`'s ancestor walk. `append_body`'s parent-conflict guard runs
/// first, so the record is a parent conflict — but `path_b`, which walks
/// `parent` to the world, passes THROUGH `at` and therefore carries the
/// closing joint once, mid-walk.
///
/// Shape built below (all through the real builder, no hand-written Maps):
///   `body(m0, solidA, j1, world)`  → joint_parents {j1: world}
///   `body(m1, solidB, j2, j1)`     → joint_parents {j1: world, j2: j1}
///   `body(m2, solidC, j1, j2)`     → parent conflict (tree parent of j1 is
///                                    world, not j2)
/// giving `chain_a = [j1]` and `chain_b = [j1, j2]`.
///
/// `WellFormed` would be a LIE about this pair: it promises
/// solver-feedability, but `extract_loop_closure_chains` resolves
/// `chain_a`'s j1 through `resolve_joint_value` while `chain_b`'s j1
/// becomes a `free_b` index — one joint carrying two independent values,
/// the double-value pathology task 7186 removed from the builder. Hence
/// the `≥ 1` rule.
#[test]
fn ancestor_parent_conflict_shape_classifies_as_cycle() {
    let j1 = prismatic_x_0_to_1();
    let j2 = revolute_z_0_to_pi();
    let world = crate::eval_builtin("world", &[]);

    let m0 = crate::eval_builtin("mechanism", &[]);
    let m1 = crate::eval_builtin(
        "body",
        &[
            m0,
            Value::String("solidA".to_string()),
            j1.clone(),
            world.clone(),
        ],
    );
    let m2 = crate::eval_builtin(
        "body",
        &[
            m1,
            Value::String("solidB".to_string()),
            j2.clone(),
            j1.clone(),
        ],
    );
    // Closing edge: at = j1 (tree parent world), parent = j2 (whose
    // ancestor walk passes through j1).
    let m3 = crate::eval_builtin(
        "body",
        &[
            m2,
            Value::String("solidC".to_string()),
            j1.clone(),
            j2.clone(),
        ],
    );

    match &m3 {
        Value::Map(map) => assert!(
            !map.contains_key(&Value::String("error".to_string())),
            "fixture must not produce an errored mechanism, got {:?}",
            map.get(&Value::String("error".to_string()))
        ),
        other => panic!("expected Mechanism Map, got {other:?}"),
    }

    let pairs = super::mechanism_loop_closure_chains(&m3)
        .expect("closed mechanism must yield Some(chains)");
    assert_eq!(pairs.len(), 1, "exactly one loop-closure record expected");

    let (chain_a, chain_b, closing_joint) = match &pairs[0] {
        super::LoopClosureChain::Cycle {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!(
            "ancestor parent-conflict pair must classify as Cycle (chain_b carries \
             the closing joint mid-walk), got {other:?}"
        ),
    };
    assert_eq!(
        closing_joint, &j1,
        "closing joint is the closing edge's `at`"
    );
    assert_eq!(chain_a, &vec![j1.clone()], "chain_a = [j1]");
    assert_eq!(chain_b, &vec![j1.clone(), j2.clone()], "chain_b = [j1, j2]");
    assert_eq!(
        chain_b.iter().filter(|j| *j == closing_joint).count(),
        1,
        "the closing joint occurs EXACTLY once in chain_b — this is the shape \
         the old `> 1` rule mislabelled WellFormed"
    );
    assert_ne!(
        chain_b.last(),
        Some(closing_joint),
        "and it is NOT chain_b's tail — the ancestor case has no trailing marker"
    );
}

/// A malformed second loop-closure entry (e.g. missing `path_a`) makes
/// the whole call fail with `None`. Pins the early-exit-via-`?`
/// contract — we don't leak a partial-accumulation result that
/// includes only the first (well-formed) pair.
#[test]
fn mechanism_loop_closure_chains_malformed_second_entry_returns_none() {
    use std::collections::BTreeMap;

    let world = crate::eval_builtin("world", &[]);
    let j_a = prismatic_x_0_to_1();
    let j_b = revolute_z_0_to_pi();
    let j_x = Value::Map({
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String("joint".to_string()),
        );
        m.insert(
            Value::String("tag".to_string()),
            Value::String("x".to_string()),
        );
        m
    });

    // Well-formed first entry.
    let mut lc1 = BTreeMap::new();
    lc1.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    lc1.insert(Value::String("body_id".to_string()), Value::Int(1));
    lc1.insert(Value::String("closing_joint".to_string()), j_x.clone());
    lc1.insert(
        Value::String("path_a".to_string()),
        Value::List(vec![world.clone(), j_a.clone(), j_x.clone()]),
    );
    lc1.insert(
        Value::String("path_b".to_string()),
        Value::List(vec![world.clone(), j_b.clone(), j_x.clone()]),
    );

    // Second entry: missing `path_a` field.
    let mut lc2 = BTreeMap::new();
    lc2.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    lc2.insert(
        Value::String("path_b".to_string()),
        Value::List(vec![world.clone(), j_b.clone(), j_x.clone()]),
    );

    let mut mech = BTreeMap::new();
    mech.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    mech.insert(
        Value::String("loop_closures".to_string()),
        Value::List(vec![Value::Map(lc1), Value::Map(lc2)]),
    );

    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Map(mech)),
        None,
        "a malformed second entry must fail the whole call"
    );
}

/// Defense-in-depth: a hand-built Mechanism Map that omits the
/// `loop_closures` field is treated as having no loop closures (the
/// v0.2 builder always emits the field, so this only matters for
/// hand-constructed callers). Pins `None => &[]` in the dispatch to
/// guard against a regression that flipped that branch to
/// `None => return None`.
#[test]
fn mechanism_loop_closure_chains_missing_field_returns_empty_vec() {
    use std::collections::BTreeMap;

    let mut mech = BTreeMap::new();
    mech.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    // Intentionally omit `loop_closures` (and other fields not consulted
    // by `mechanism_loop_closure_chains`).

    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Map(mech)),
        Some(vec![]),
        "a Mechanism Map without the loop_closures field must yield Some(empty)"
    );
}

/// Regression pin for the missing-`closing_joint` guard in
/// `mechanism_loop_closure_chains`.
///
/// A loop-closure entry that carries `kind`, `body_id`, `path_a`, `path_b`
/// but intentionally omits `closing_joint` must cause the whole call to
/// return `None`.
///
/// # Warning
/// Do NOT change the guard to `closing_joint = chain_b.last().cloned()`.
/// `chain_b.last()` is a partial function — it would return `None` on an
/// empty chain and silently mis-classify cycles.  The explicit `closing_joint`
/// field is the single source of truth; absence signals a malformed record.
#[test]
fn mechanism_loop_closure_chains_missing_closing_joint_returns_none() {
    use std::collections::BTreeMap;

    let world = crate::eval_builtin("world", &[]);
    let j_a = prismatic_x_0_to_1();
    let j_b = revolute_z_0_to_pi();
    let j_x = Value::Map({
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String("joint".to_string()),
        );
        m.insert(
            Value::String("tag".to_string()),
            Value::String("x".to_string()),
        );
        m
    });

    // Single loop-closure entry: all required fields EXCEPT `closing_joint`.
    // path_a/path_b are well-formed only to reach the closing_joint check;
    // the behavior under test is the explicit-field guard, not path validation.
    let mut lc1 = BTreeMap::new();
    lc1.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    lc1.insert(Value::String("body_id".to_string()), Value::Int(1));
    // NOTE: `closing_joint` is intentionally omitted.
    lc1.insert(
        Value::String("path_a".to_string()),
        Value::List(vec![world.clone(), j_a.clone(), j_x.clone()]),
    );
    lc1.insert(
        Value::String("path_b".to_string()),
        Value::List(vec![world.clone(), j_b.clone(), j_x.clone()]),
    );

    let mut mech = BTreeMap::new();
    mech.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    mech.insert(
        Value::String("loop_closures".to_string()),
        Value::List(vec![Value::Map(lc1)]),
    );

    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Map(mech)),
        None,
        "missing closing_joint field must make the whole call return None (missing-closing_joint guard)"
    );
}

/// Regression pin for the wrong-type guard in `mechanism_loop_closure_chains`
/// (the `_ => return None` arm of the `loop_closures` match).
///
/// This is the read-side counterpart of the write-side test
/// `append_body_wrong_typed_loop_closures_returns_undef` in `mechanism.rs`.
/// Both use `Value::Int(0)` as the wrong-type sentinel to keep the symmetric
/// guard pair visually aligned.
///
/// A Mechanism Map where `loop_closures` is present but has a non-`List`
/// type must return `None`, not `Some([])` (which would silently swallow
/// the corrupt record).
#[test]
fn mechanism_loop_closure_chains_wrong_typed_loop_closures_returns_none() {
    use std::collections::BTreeMap;

    let mut mech = BTreeMap::new();
    mech.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    // `loop_closures` present but wrong type — mirrors mechanism.rs:1547.
    mech.insert(Value::String("loop_closures".to_string()), Value::Int(0));

    assert_eq!(
        super::mechanism_loop_closure_chains(&Value::Map(mech)),
        None,
        "loop_closures present but non-List must return None (wrong-typed loop_closures guard)"
    );
}

/// Pins that `mechanism_loop_closure_chains` correctly classifies and
/// extracts the cycle case as `LoopClosureChain::Cycle { chain_a, chain_b }`,
/// where `chain_b` contains the closing joint twice.  Specifically:
///
/// - `chain_a == [j_b]`            (path_a = [world, j_b] stripped)
/// - `chain_b == [j_b, j_a, j_b]`  (path_b = [world, j_b, j_a, j_b] stripped)
/// - j_b (the closing joint = chain_b.last()) appears twice in chain_b → Cycle
///
/// Both paths have length ≥ 2, so `strip_world_sentinel` accepts them.
/// Regression-proofs the cycle path's length≥2 invariant against any
/// future change to `strip_world_sentinel` or the cycle branch of
/// `append_body`, and pins the duplicated-closing-joint shape that
/// triggers `LoopClosureChain::Cycle` classification.
#[test]
fn mechanism_loop_closure_chains_extracts_cycle_pair() {
    use crate::eval_builtin;

    // Build joints using the existing test helpers.
    let j_a = prismatic_x_0_to_1();
    let j_b = revolute_z_0_to_pi();
    let solid_a = Value::String("solidA".to_string());
    let solid_b = Value::String("solidB".to_string());

    // Two-body cycle: body(m0, solid_a, j_a, j_b) then body(m1, solid_b, j_b, j_a).
    // After body-1: joint_parents = {j_a: j_b}.
    // body-2 triggers cycle_introduced → records loop closure with:
    //   path_a = [world, j_b]            (at=j_b, walk_to_world(jp, j_b)=[j_b])
    //   path_b = [world, j_b, j_a, j_b]  (walk_to_world(jp, j_a)=[j_b,j_a], j_b appended)
    let m0 = eval_builtin("mechanism", &[]);
    let m1 = eval_builtin("body", &[m0, solid_a, j_a.clone(), j_b.clone()]);
    let m2 = eval_builtin("body", &[m1, solid_b, j_b.clone(), j_a.clone()]);

    let chains = super::mechanism_loop_closure_chains(&m2);
    assert!(
        chains.is_some(),
        "mechanism_loop_closure_chains must return Some for a cycle mechanism"
    );
    let pairs = chains.unwrap();
    assert_eq!(pairs.len(), 1, "one loop-closure pair expected");

    let (chain_a, chain_b, cj) = match &pairs[0] {
        super::LoopClosureChain::Cycle {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!("expected Cycle, got {:?}", other),
    };
    // chain_a = [j_b]  (world sentinel stripped from [world, j_b])
    assert_eq!(chain_a, &vec![j_b.clone()], "chain_a should be [j_b]");
    // chain_b = [j_b, j_a, j_b]  (world sentinel stripped from [world, j_b, j_a, j_b])
    // j_b appears at index 0 and index 2 → closing joint count > 1 → Cycle.
    assert_eq!(
        chain_b,
        &vec![j_b.clone(), j_a.clone(), j_b.clone()],
        "chain_b should be [j_b, j_a, j_b] (closing joint duplicated)"
    );
    // Both chains end with j_b (the closing joint).
    assert_eq!(
        chain_a.last(),
        Some(&j_b),
        "chain_a must terminate at j_b (the closing joint)"
    );
    assert_eq!(
        chain_b.last(),
        Some(&j_b),
        "chain_b must terminate at j_b (the closing joint)"
    );
    // closing_joint is propagated directly from the record.
    assert_eq!(cj, &j_b, "closing_joint should be j_b");
}

/// Pins that a self-loop mechanism (same joint passed as both `at` and
/// `parent` to `body()`) produces a `LoopClosureChain::Cycle` entry with:
///
/// - `chain_a == [j]`    (path_a = [world, j] stripped)
/// - `chain_b == [j, j]` (path_b = [world, j, j] stripped)
///
/// j (the closing joint = chain_b.last()) appears twice in chain_b → Cycle.
///
/// Complements the raw-record test in `mechanism.rs::self_loop_records_loop_closure_constraint`
/// by exercising the full round-trip through the public extractor.  That
/// test verifies the stored `path_b = [world, j, j]` shape; this test
/// verifies that `mechanism_loop_closure_chains` classifies the stripped
/// chain correctly as `Cycle` rather than silently passing it as WellFormed
/// (which would be wrong physics — the solver cannot use a chain that
/// applies the same joint twice).
#[test]
fn mechanism_loop_closure_chains_extracts_self_loop_pair() {
    use crate::eval_builtin;

    let j = prismatic_x_0_to_1();
    let solid = Value::String("solid".to_string());

    // Self-loop: pass j as both `at` (args[2]) and `parent` (args[3]).
    let m0 = eval_builtin("mechanism", &[]);
    let m1 = eval_builtin("body", &[m0, solid, j.clone(), j.clone()]);

    let chains = super::mechanism_loop_closure_chains(&m1);
    assert!(
        chains.is_some(),
        "mechanism_loop_closure_chains must return Some for a self-loop mechanism"
    );
    let pairs = chains.unwrap();
    assert_eq!(
        pairs.len(),
        1,
        "one loop-closure pair expected for self-loop"
    );

    let (chain_a, chain_b, cj) = match &pairs[0] {
        super::LoopClosureChain::Cycle {
            chain_a,
            chain_b,
            closing_joint,
        } => (chain_a, chain_b, closing_joint),
        other => panic!("expected Cycle for self-loop, got {:?}", other),
    };
    // chain_a = [j]    (world sentinel stripped from [world, j])
    assert_eq!(chain_a, &vec![j.clone()], "chain_a should be [j]");
    // chain_b = [j, j] (world sentinel stripped from [world, j, j])
    // j appears at index 0 and index 1 → closing joint count > 1 → Cycle.
    assert_eq!(
        chain_b,
        &vec![j.clone(), j.clone()],
        "chain_b should be [j, j] (closing joint is at=parent, duplicated)"
    );
    assert_eq!(
        chain_a.last(),
        Some(&j),
        "chain_a must terminate at j (the closing joint)"
    );
    assert_eq!(
        chain_b.last(),
        Some(&j),
        "chain_b must terminate at j (the closing joint)"
    );
    // closing_joint is propagated directly from the record.
    assert_eq!(cj, &j, "closing_joint should be j");
}

/// `strip_world_sentinel` rejects a single-element `[world]` path.
/// The function's contract requires returned chains to terminate at
/// the closing joint, which an empty chain violates.
#[test]
fn strip_world_sentinel_rejects_world_only_path() {
    let world = crate::eval_builtin("world", &[]);
    let path = vec![world];
    assert_eq!(
        super::strip_world_sentinel(&path),
        None,
        "[world] alone must be rejected (would yield empty chain)"
    );
}

// ── KCC-γ step-11: widened solver — multi-DOF chain participation ──
//
// These tests pass `&vals_a` / `&vals_b_initial` as `&[JointValue]`
// directly to the widened `solve_loop_closure` /
// `solve_loop_closure_with_diagnostics`.  They will fail to compile
// until step-12 widens the solver signatures.

fn axis_y() -> Value {
    reify_test_support::direction_val(0.0, 1.0, 0.0)
}

fn planar_xy_joint_wide() -> Value {
    // Planar joint with ranges wide enough to admit the expected
    // converged config (0.25, 0.433, 0) → wrap the same range_x /
    // range_y / range_theta layout `make_planar` validates.
    eval_builtin(
        "planar",
        &[
            axis_x(),
            axis_y(),
            length_range(-1.0, 1.0),
            length_range(-1.0, 1.0),
            angle_range(-std::f64::consts::PI, std::f64::consts::PI),
        ],
    )
}

fn spherical_swing_joint() -> Value {
    // Axis-isotropic 3-DOF spherical joint with swing magnitude up to π.
    eval_builtin(
        "spherical",
        &[angle_range(0.0, std::f64::consts::PI)],
    )
}

#[test]
fn solve_loop_closure_planar_chain_converges() {
    // chain_a = [revolute_z @ π/3, prismatic_x @ 0.5m] →
    //   end-effector at R_z(π/3) · Trans_x(0.5) →
    //   translation ≈ (0.25, 0.433, 0), rotation R_z(π/3).
    // chain_b = [planar_xy] with planar slot free; WarmStart from the
    // zero planar config.  Convergence requires finding the planar
    // (x, y, θ) that closes the chain at the chain_a target — namely
    // (0.25, 0.433, π/3).  This is the canonical multi-DOF closed-chain
    // participation case the KCC-γ widening enables.
    let chain_a = vec![revolute_z_0_to_pi(), prismatic_x_0_to_1()];
    let theta_a = std::f64::consts::PI / 3.0;
    let vals_a = vec![JointValue::Scalar(theta_a), JointValue::Scalar(0.5)];
    let chain_b = vec![planar_xy_joint_wide()];
    let vals_b_initial = vec![JointValue::Planar([0.0, 0.0, 0.0])];
    let free_b = vec![0];
    // WarmStart payload is the flat Newton state (length = sum of
    // free-joint `storage_width` widths).  Planar has storage_width=3, so the
    // warm-start vector has 3 components.
    let strategy = StartStrategy::WarmStart(vec![0.0, 0.0, 0.0]);
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 50,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::Converged {
            x,
            iters,
            residual_norm,
        } => {
            assert!(
                iters < 50,
                "expected convergence in <50 iters, got {iters} (residual_norm={residual_norm})"
            );
            assert!(
                residual_norm < cfg.tol_pos_m + cfg.tol_rot_rad,
                "expected residual_norm below combined tol, got {residual_norm}"
            );
            assert_eq!(x.len(), 3, "planar has storage_width=3 free components");
            // x = [tx, ty, theta] of the planar joint; check the
            // converged solution matches the chain_a target.
            assert!(
                (x[0] - 0.25).abs() < 1e-4,
                "expected x_tx ≈ 0.25, got {}",
                x[0]
            );
            let target_ty = 0.5 * (std::f64::consts::PI / 3.0).sin();
            assert!(
                (x[1] - target_ty).abs() < 1e-4,
                "expected x_ty ≈ {target_ty}, got {}",
                x[1]
            );
            assert!(
                (x[2] - theta_a).abs() < 1e-4,
                "expected x_theta ≈ π/3, got {}",
                x[2]
            );
        }
        other => panic!("expected Converged on planar-only chain_b, got {other:?}"),
    }
}

#[test]
fn solve_loop_closure_sphere_slot_renormalizes_after_step() {
    // chain_a = [spherical] held at identity quaternion → end-effector
    // is identity transform.  chain_b = [spherical] free, seeded from a
    // *non-unit-norm* quaternion (‖q‖ ≈ 1.58).  Without the per-step
    // renormalization wired in step-12's solver, `transform_at("spherical",
    // non_unit_q)` would emit Value::Undef and the closure would
    // short-circuit to NotConverged.  With renormalization, the solver
    // converges to a unit quaternion that aligns chain_b with chain_a's
    // identity end-effector.
    let chain_a = vec![spherical_swing_joint()];
    let vals_a = vec![JointValue::Sphere([1.0, 0.0, 0.0, 0.0])];
    let chain_b = vec![spherical_swing_joint()];
    // Non-unit-norm initial quaternion: ‖[1.5, 0.5, 0, 0]‖ = √2.5 ≈ 1.58.
    let vals_b_initial = vec![JointValue::Sphere([1.5, 0.5, 0.0, 0.0])];
    let free_b = vec![0];
    // WarmStart payload = the flat Newton state (4 components for the
    // sphere's storage width).
    let strategy = StartStrategy::WarmStart(vec![1.5, 0.5, 0.0, 0.0]);
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 50,
        ..NewtonConfig::default()
    };

    let outcome = solve_loop_closure(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    match outcome {
        NewtonOutcome::Converged { x, .. } => {
            assert_eq!(x.len(), 4, "sphere has storage_width=4 stored components");
            // After convergence the Newton-state quaternion should be
            // (approximately) unit-norm; the per-step renormalization
            // projects the iterate back to S³ each closure evaluation.
            let norm_sq = x[0] * x[0] + x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
            let norm = norm_sq.sqrt();
            assert!(
                (norm - 1.0).abs() < 1e-3,
                "converged sphere quaternion should be ≈ unit-norm (proves \
                 renormalization fired), got ‖q‖ = {norm}"
            );
        }
        other => panic!(
            "expected Converged from non-unit-norm sphere seed (renormalization \
             should fire to keep the quaternion on S³), got {other:?}"
        ),
    }
}

#[test]
fn solve_loop_closure_with_diagnostics_planar_chain_converges() {
    // Same physical scenario as
    // solve_loop_closure_planar_chain_converges, routed through the
    // diagnostic-emitting wrapper.  A 3-DOF planar free joint against
    // a 6-component loop residual is under-constrained (3 < 6), so
    // the wrapper emits a single KinematicUnderconstrained warning
    // and still delegates to the inner solver.  Convergence is
    // expected via the WarmStart seed that lands near the root.
    let chain_a = vec![revolute_z_0_to_pi(), prismatic_x_0_to_1()];
    let theta_a = std::f64::consts::PI / 3.0;
    let vals_a = vec![JointValue::Scalar(theta_a), JointValue::Scalar(0.5)];
    let chain_b = vec![planar_xy_joint_wide()];
    let vals_b_initial = vec![JointValue::Planar([0.0, 0.0, 0.0])];
    let free_b = vec![0];
    let strategy = StartStrategy::WarmStart(vec![0.0, 0.0, 0.0]);
    let cfg = NewtonConfig {
        tol_pos_m: 1e-6,
        tol_rot_rad: 1e-6,
        max_iters: 50,
        ..NewtonConfig::default()
    };

    let report = solve_loop_closure_with_diagnostics(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b_initial,
        &free_b,
        &strategy,
        &cfg,
    );

    // The diagnostic wrapper does not report singularity for a
    // well-conditioned planar root; only the under-constrained warning
    // (if any) is expected.
    assert!(
        !report.is_singular(),
        "planar chain converges without singularity, got {:?}",
        report.outcome
    );
    match report.outcome {
        NewtonOutcome::Converged {
            x, residual_norm, ..
        } => {
            assert_eq!(x.len(), 3);
            assert!(residual_norm < cfg.tol_pos_m + cfg.tol_rot_rad);
        }
        other => panic!(
            "expected Converged from solve_loop_closure_with_diagnostics, got {other:?}"
        ),
    }
}

#[test]
fn solve_normal_equations_flat_solves_pd_3x3_in_place() {
    // A = [[4,1,1],[1,3,0],[1,0,2]] (row-major: [4,1,1, 1,3,0, 1,0,2])
    // b = [6, 4, 3]  →  Ax = b  →  x = [1, 1, 1]
    // (4+1+1=6, 1+3+0=4, 1+0+2=3)
    //
    // Exercises the inner Σ_{k<j} loop at j=2 (k=0..2) and the back-solve
    // loop at i=0 (k=1..3) — the row-major indexing surface LDLᵀ is most
    // sensitive to.  LDLᵀ factors: D=[4, 11/4, 19/11],
    // L[1,0]=1/4, L[2,0]=1/4, L[2,1]=-1/11.
    let mut a = vec![4.0_f64, 1.0, 1.0, 1.0, 3.0, 0.0, 1.0, 0.0, 2.0];
    let mut b = vec![6.0_f64, 4.0, 3.0];
    let result = super::solve_normal_equations(&mut a, &mut b, 3, 1e-12, &[]);
    assert!(result, "expected solve to succeed on 3×3 PD matrix");
    assert!(
        (b[0] - 1.0).abs() < 1e-9,
        "expected b[0] ≈ 1.0, got {}",
        b[0]
    );
    assert!(
        (b[1] - 1.0).abs() < 1e-9,
        "expected b[1] ≈ 1.0, got {}",
        b[1]
    );
    assert!(
        (b[2] - 1.0).abs() < 1e-9,
        "expected b[2] ≈ 1.0, got {}",
        b[2]
    );
}
