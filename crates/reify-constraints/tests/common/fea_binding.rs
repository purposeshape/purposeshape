//! The `stress(t) < LIMIT`, `minimize t` FEA-binding fixture and the
//! `CountingDispatch` that resolves its `test::stress` stub, shared by the
//! `solver_integration` and `registry_tests` binaries, each of which includes
//! this file with `#[path = "common/fea_binding.rs"] mod fea_binding;`.
//!
//! It is the integration-binary twin of `src/test_support.rs`'s crate-private
//! fixture. Its `stress` is an `@optimized("test::stress")` stub whose body
//! reduces to `Undef` (mirroring what `solve_elastic_static` does with no
//! dispatcher attached), so the constraint binds at the unique interior `t* = K / LIMIT` when — and
//! only when — the dispatch hook is threaded into the cost loop.

use std::sync::atomic::{AtomicUsize, Ordering};

use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId, hash::ContentHash};
use reify_ir::{
    AutoParam, BinOp, CompiledExpr, CompiledFnBody, CompiledFunction, ComputeDispatch,
    ComputeDispatchOutcome, ObjectiveSense, ObjectiveSet, ResolutionProblem, Value, ValueMap,
};

/// A [`ComputeDispatch`] that resolves exactly `"test::stress"` to `K / t`
/// (reading trial `t` from `args[0]`), counting how many times it was asked to
/// resolve that target. Every other target is `Unregistered`.
pub struct CountingDispatch {
    calls: AtomicUsize,
    k: f64,
}

impl CountingDispatch {
    /// A dispatch resolving `test::stress` to `k / t`, not yet asked anything.
    pub fn new(k: f64) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            k,
        }
    }

    /// How many times it has been asked to resolve `test::stress`.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ComputeDispatch for CountingDispatch {
    fn dispatch(&self, target: &str, args: &[Value]) -> ComputeDispatchOutcome {
        if target != "test::stress" {
            return ComputeDispatchOutcome::Unregistered;
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        let Some(t) = args.first().and_then(Value::as_f64) else {
            return ComputeDispatchOutcome::Unregistered;
        };
        ComputeDispatchOutcome::Resolved(Value::Scalar {
            si_value: self.k / t,
            dimension: DimensionVector::DIMENSIONLESS,
        })
    }
}

/// Builds the shared `stress(t) < LIMIT`, `minimize t` fixture. `K` / `LIMIT` are
/// chosen so the binding point `t* = K / LIMIT = 0.25` sits strictly inside the
/// box `1mm <= t <= 1m` its two box constraints declare (and away from the box's
/// `0.5005` midpoint, the seed, so a pass that actually reaches the optimum is
/// distinguishable from one that merely reports the unmoved initial guess).
pub fn fea_binding_problem() -> (ValueCellId, ResolutionProblem) {
    let params = vec![("t".to_string(), Type::length())];
    let stress_fn = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "stress".to_string(),
        doc: None,
        is_pub: false,
        param_defaults: CompiledFunction::no_defaults_for(&params),
        params,
        return_type: Type::dimensionless_scalar(),
        body: CompiledFnBody {
            let_bindings: vec![],
            result_expr: CompiledExpr::literal(Value::Undef, Type::dimensionless_scalar()),
        },
        content_hash: ContentHash::of(b"step5_fea_binding_stress_stub"),
        annotations: vec![],
        optimized_target: Some("test::stress".to_string()),
        type_params: vec![],
    };

    let t_id = ValueCellId::new("Bracket", "t");
    let t_ref = CompiledExpr::value_ref(t_id.clone(), Type::length());
    let stress_call = CompiledExpr::user_function_call(
        stress_fn.fn_ref(),
        vec![t_ref.clone()],
        Type::dimensionless_scalar(),
    );
    let limit_lit = CompiledExpr::literal(
        Value::Scalar {
            si_value: 4.0, // LIMIT; with K = 1.0 below, t* = K / LIMIT = 0.25
            dimension: DimensionVector::DIMENSIONLESS,
        },
        Type::dimensionless_scalar(),
    );
    let lt_expr = CompiledExpr::binop(BinOp::Lt, stress_call, limit_lit, Type::Bool);
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, t_ref.clone());
    let box_row = |op: BinOp, metres: f64| {
        let bound = CompiledExpr::literal(Value::length(metres), Type::length());
        CompiledExpr::binop(op, t_ref.clone(), bound, Type::Bool)
    };

    let problem = ResolutionProblem {
        auto_params: vec![AutoParam {
            id: t_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![
            (ConstraintNodeId::new("Bracket", 0), lt_expr),
            (
                ConstraintNodeId::new("Bracket", 1),
                box_row(BinOp::Ge, 0.001),
            ),
            (ConstraintNodeId::new("Bracket", 2), box_row(BinOp::Le, 1.0)),
        ],
        current_values: ValueMap::new(),
        objective: Some(objective),
        functions: vec![stress_fn].into(),
        dependent_cells: Vec::new(),
    };
    (t_id, problem)
}
