//! Tensegrity T2 — `solver::prestress_stability`, the self-stress / mechanism /
//! prestress-stability verdict of a free-standing tensegrity (PRD
//! `docs/prds/v0_6/tensegrity-structures.md` §5 / leaf T2). The trampoline-unit
//! tests come first: crafted `Value` inputs straight into the trampoline, the
//! happy paths fed the same inputs as the kernel goldens in
//! `crates/reify-solver-elastic/tests/tensegrity_t2_stability.rs`. The `.ri`
//! end-to-end tests, which compile and evaluate a source through the engine,
//! follow them.

use crate::failed_diagnostics::{assert_mentions, joined_failure_messages, joined_messages};
use reify_core::{DimensionVector, Severity, ValueCellId};
use reify_eval::{CancellationHandle, CheckResult, ComputeOutcome, RealizationReadHandle};
use reify_ir::{OpaqueState, Satisfaction, Value};
use reify_test_support::tensegrity_fixtures::{
    TRIPLEX_CAPS, canonical_triplex_tensegrity, tensegrity,
};
use reify_test_support::values::point3;
use reify_test_support::{check_faithful, make_simple_engine};

/// Invoke `solve_prestress_stability_trampoline` with the standard
/// no-realization / no-warm-state args.
fn call_prestress_stability(value_inputs: &[Value]) -> ComputeOutcome {
    let no_realization: &[RealizationReadHandle] = &[];
    let no_warm_state: Option<&OpaqueState> = None;
    reify_eval::compute_targets::prestress_stability::solve_prestress_stability_trampoline(
        value_inputs,
        no_realization,
        &Value::Undef,
        no_warm_state,
        &CancellationHandle::new(),
    )
}

/// The canonical triplex's closed-form force densities, in its struts-then-cables
/// member order: struts −√3, the six horizontals 1, the verticals +√3.
fn closed_form_q_values() -> Vec<Value> {
    let s = 3.0_f64.sqrt();
    [-s, -s, -s, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, s, s, s]
        .into_iter()
        .map(Value::Real)
        .collect()
}

fn closed_form_q() -> Value {
    Value::List(closed_form_q_values())
}

/// A planar open square: the four corners of the unit square at z = 0, joined by
/// four edge cables and no strut — the kernel golden's floppy topology.
fn floppy_square() -> Value {
    tensegrity(
        vec![
            point3(0.0, 0.0, 0.0),
            point3(1.0, 0.0, 0.0),
            point3(1.0, 1.0, 0.0),
            point3(0.0, 1.0, 0.0),
        ],
        &[],
        &[[0, 1], [1, 2], [2, 3], [3, 0]],
        None,
    )
}

/// The five `StabilityResult` fields of `v`, in declaration order:
/// `(self_stress_states, mechanisms, maxwell, stable, super_stable)`. Panics,
/// naming the field, on any other shape.
fn crack_stability_result(v: &Value) -> (i64, i64, i64, bool, bool) {
    let data = match v {
        Value::StructureInstance(d) if d.type_name == "StabilityResult" => d,
        other => panic!("expected a StabilityResult StructureInstance, got {other:?}"),
    };
    let int = |name: &str| match data.fields.get(&name.to_string()) {
        Some(Value::Int(n)) => *n,
        other => panic!("StabilityResult.{name} must be an Int, got {other:?}"),
    };
    let boolean = |name: &str| match data.fields.get(&name.to_string()) {
        Some(Value::Bool(b)) => *b,
        other => panic!("StabilityResult.{name} must be a Bool, got {other:?}"),
    };
    (
        int("self_stress_states"),
        int("mechanisms"),
        int("maxwell"),
        boolean("stable"),
        boolean("super_stable"),
    )
}

/// The result of a `Completed` outcome; panics with the diagnostics otherwise.
fn completed_result(outcome: ComputeOutcome) -> Value {
    match outcome {
        ComputeOutcome::Completed { result, .. } => result,
        ComputeOutcome::Failed { diagnostics, .. } => panic!(
            "expected ComputeOutcome::Completed, got Failed: {}",
            joined_messages(&diagnostics)
        ),
        other => panic!("expected ComputeOutcome::Completed, got {other:?}"),
    }
}

// ── trampoline-unit ──────────────────────────────────────────────────────────

/// (a) The canonical triplex under its closed-form q reports the full verdict
/// of the kernel golden `canonical_triplex_is_super_stable`, whose inputs these
/// are: one self-stress state, one internal mechanism (the prism twist),
/// Maxwell number 12 − 18 = −6, prestress-stable and super-stable.
#[test]
fn canonical_triplex_is_stable_and_super_stable() {
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None), closed_form_q()]);
    let result = completed_result(outcome);
    assert_eq!(
        crack_stability_result(&result),
        (1, 1, -6, true, true),
        "canonical triplex (self_stress_states, mechanisms, maxwell, stable, super_stable)"
    );
}

/// (b) A planar edge-cabled square carries no self-stress, so there is nothing
/// to stiffen its mechanisms: not stable, not super-stable. Mirrors the kernel
/// golden `floppy_planar_square_is_not_stable`, which pins only `mechanisms ≥ 1`.
#[test]
fn floppy_square_is_not_stable() {
    let q = Value::List(vec![Value::Real(1.0); 4]);
    let result = completed_result(call_prestress_stability(&[floppy_square(), q]));
    let (self_stress_states, mechanisms, _maxwell, stable, super_stable) =
        crack_stability_result(&result);
    assert_eq!(
        self_stress_states, 0,
        "a planar edge-cabled square carries no self-stress"
    );
    assert!(
        mechanisms >= 1,
        "the floppy square retains at least one internal mechanism, got {mechanisms}"
    );
    assert!(!stable, "no self-stress ⇒ not prestress-stable");
    assert!(!super_stable, "no self-stress ⇒ not super-stable");
}

/// (c) The kernel models line members only, so a structure carrying membrane
/// surfaces is refused rather than analysed with their stiffness silently
/// dropped.
#[test]
fn surfaces_are_refused() {
    let outcome = call_prestress_stability(&[
        canonical_triplex_tensegrity(Some(&TRIPLEX_CAPS)),
        closed_form_q(),
    ]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(&joined, &["E_PrestressStabilityInfeasible", "surface"], &[]);
}

/// (d) One force density per member: 11 densities for the triplex's 12 members
/// is refused, naming both counts.
#[test]
fn force_density_count_mismatch_is_failed() {
    let mut q = closed_form_q_values();
    q.pop();
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None), Value::List(q)]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(
        &joined,
        &["E_PrestressStabilityInfeasible", "11", "12"],
        &[],
    );
}

/// (e) A strut in tension (q[0] = +√3 on strut 0) breaks the cable/strut sign
/// contract and is refused, locating the offending entry.
#[test]
fn sign_violation_is_failed() {
    let mut q = closed_form_q_values();
    q[0] = Value::Real(3.0_f64.sqrt());
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None), Value::List(q)]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(
        &joined,
        &[
            "E_PrestressStabilityInfeasible",
            "sign violation",
            "force_densities[0]",
        ],
        &[],
    );
}

/// (f) A caller that fails to let-bind an argument shows up as a short input
/// slice; it is refused rather than mis-indexed.
#[test]
fn short_value_inputs_is_failed() {
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None)]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(
        &joined,
        &["E_PrestressStabilityInfeasible", "expects 2 inputs"],
        &[],
    );
}

/// (g) Force densities are nullity-invariant relative ratios, so a dimensioned
/// entry is refused with a located wrong-unit diagnostic rather than having its
/// unit stripped.
#[test]
fn dimensioned_force_density_is_failed_wrong_unit() {
    let mut q = closed_form_q_values();
    q[2] = Value::Scalar {
        si_value: 1.0,
        dimension: DimensionVector::FORCE_DENSITY,
    };
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None), Value::List(q)]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(
        &joined,
        &[
            "E_PrestressStabilityInfeasible",
            "wrong unit",
            "force_densities[2]",
        ],
        &[],
    );
}

/// (h) `register_compute_fns` registers the trampoline under
/// `solver::prestress_stability`, so the engine dispatches the target.
#[test]
fn solver_prestress_stability_target_is_registered() {
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);

    let value_inputs = vec![canonical_triplex_tensegrity(None), closed_form_q()];
    let dispatch = engine.dispatch_compute_node(
        "solver::prestress_stability",
        &value_inputs,
        &[],
        &Value::Undef,
        None,
    );

    match dispatch {
        Ok((result, _diags)) => assert_eq!(
            crack_stability_result(&result),
            (1, 1, -6, true, true),
            "dispatched solver::prestress_stability on the canonical triplex"
        ),
        Err(diags) => panic!(
            "solver::prestress_stability must be a registered ComputeNode target, but \
             dispatch failed: {}",
            joined_messages(&diags)
        ),
    }
}

/// (i) A kernel refusal reaches the author as a coded `Failed` outcome. Nodes 1
/// and 2 coincide, so the cable joining them has no direction: the kernel
/// returns `StabilityError::DegenerateMember`, which the trampoline maps to an
/// `E_PrestressStabilityInfeasible` message in its `describe` wording.
#[test]
fn degenerate_member_is_failed() {
    let net = tensegrity(
        vec![
            point3(0.0, 0.0, 0.0),
            point3(1.0, 0.0, 0.0),
            point3(1.0, 0.0, 0.0),
        ],
        &[],
        &[[0, 1], [1, 2]],
        None,
    );
    let q = Value::List(vec![Value::Real(1.0); 2]);
    let joined = joined_failure_messages(call_prestress_stability(&[net, q]));
    assert_mentions(
        &joined,
        &["E_PrestressStabilityInfeasible", "degenerate member"],
        &[],
    );
}

/// (j) The triplex admits a self-stress, but the unsolved seed ratios (struts
/// −1, every cable +1) are not it: its nodes are out of balance under them. The
/// stability verdict is meaningless under a prestress that is not in
/// equilibrium, so the trampoline refuses rather than reporting one.
#[test]
fn non_equilibrium_force_densities_are_failed() {
    let mut q = vec![Value::Real(1.0); 12];
    q[..3].fill(Value::Real(-1.0));
    let outcome = call_prestress_stability(&[canonical_triplex_tensegrity(None), Value::List(q)]);
    let joined = joined_failure_messages(outcome);
    assert_mentions(
        &joined,
        &["E_PrestressStabilityInfeasible", "not a self-stress"],
        &[],
    );
}

/// (k) The equilibrium check tolerates a geometry entered to three significant
/// figures: the example's unsolved prism (`0.866` for √3/2) under the
/// closed-form q is out of balance by about 2e-5 of its largest member force,
/// and still reports the canonical verdict.
#[test]
fn near_equilibrium_force_densities_are_admitted() {
    let prism = tensegrity(
        vec![
            point3(1.0, 0.0, 1.0),
            point3(-0.5, 0.866, 1.0),
            point3(-0.5, -0.866, 1.0),
            point3(0.866, 0.5, 0.0),
            point3(-0.866, 0.5, 0.0),
            point3(0.0, -1.0, 0.0),
        ],
        &[[0, 4], [1, 5], [2, 3]],
        &[
            [0, 1],
            [1, 2],
            [2, 0],
            [3, 4],
            [4, 5],
            [5, 3],
            [0, 3],
            [1, 4],
            [2, 5],
        ],
        None,
    );
    let result = completed_result(call_prestress_stability(&[prism, closed_form_q()]));
    assert_eq!(
        crack_stability_result(&result),
        (1, 1, -6, true, true),
        "three-figure prism (self_stress_states, mechanisms, maxwell, stable, super_stable)"
    );
}

// ── .ri end-to-end ───────────────────────────────────────────────────────────

/// Check `source` as the file `<module_name>.ri` through `reify check`'s front
/// end (asserting it compiles error-free), install it with `Engine::load` as
/// production does, and `check` the loaded module on an engine with the
/// production compute targets registered. Asserts no Error diagnostic, a
/// non-empty constraint list with every constraint Satisfied, and that the
/// `prestress_stability` call lowered to a `solver::prestress_stability`
/// ComputeNode rather than inlining its fallback body.
fn check_source(module_name: &str, source: &str) -> CheckResult {
    let check = check_faithful::check_source_as(module_name, source);
    assert!(
        check.errors().is_empty(),
        "{module_name} must compile cleanly, got: {:#?}",
        check.errors()
    );
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let module = engine.load(check.program.expect("the source parsed"));
    let result = engine.check(&module);

    let errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got: {errors:#?}"
    );

    assert!(
        !result.constraint_results.is_empty(),
        "the source declares constraints; check found none"
    );
    for entry in &result.constraint_results {
        assert_eq!(
            entry.satisfaction,
            Satisfaction::Satisfied,
            "constraint {} ({:?}) should be Satisfied, got {:?} ({:?})",
            entry.id,
            entry.label,
            entry.satisfaction,
            entry.indeterminate_reason
        );
    }

    let snapshot = &engine
        .eval_state()
        .expect("eval_state must be Some after check()")
        .snapshot;
    let targets: Vec<&str> = snapshot
        .graph
        .compute_nodes
        .iter()
        .map(|(_, d)| d.target.as_str())
        .collect();
    assert!(
        targets.contains(&"solver::prestress_stability"),
        "expected a ComputeNode with target==\"solver::prestress_stability\"; found {targets:?}"
    );

    result
}

/// The `structure.member` cell of a checked source.
fn cell<'a>(result: &'a CheckResult, structure: &str, member: &str) -> &'a Value {
    result
        .values
        .get(&ValueCellId::new(structure, member))
        .unwrap_or_else(|| panic!("{structure}.{member} cell missing from the check result"))
}

/// (a) The T-prism example form-finds free-standing, rebuilds the net on the
/// solved nodes, and feeds it with the solved force densities to
/// `prestress_stability`. The solved nodes are an equilibrium affine image of the
/// canonical prism (the CLI golden's `TPrism.solved`). The self-stress count,
/// the mechanism count and Connelly super-stability, which implies prestress
/// stability, are all invariant under that map, so the verdict is the
/// canonical prism's.
#[test]
fn e2e_t_prism_form_found_is_prestress_stable() {
    let result = check_source(
        "tensegrity_t_prism",
        include_str!("../../../../examples/tensegrity_t_prism.ri"),
    );
    assert_eq!(
        crack_stability_result(cell(&result, "TPrism", "stability")),
        (1, 1, -6, true, true),
        "form-found T-prism (self_stress_states, mechanisms, maxwell, stable, super_stable)"
    );
}

/// (b) The PRD-evidence floppy square reports no self-stress, at least one
/// mechanism, and is neither stable nor super-stable.
#[test]
fn e2e_floppy_square_reports_not_stable_with_a_mechanism() {
    let result = check_source(
        "tensegrity_t2_floppy_square",
        include_str!("../../../../tests/prd-gate/fixtures/tensegrity_t2_floppy_square.ri"),
    );
    let (self_stress_states, mechanisms, _maxwell, stable, super_stable) =
        crack_stability_result(cell(&result, "FloppySquare", "stability"));
    assert_eq!(
        self_stress_states, 0,
        "the floppy square carries no self-stress"
    );
    assert!(
        mechanisms >= 1,
        "the floppy square retains at least one internal mechanism, got {mechanisms}"
    );
    assert!(!stable, "no self-stress ⇒ not prestress-stable");
    assert!(!super_stable, "no self-stress ⇒ not super-stable");
}
