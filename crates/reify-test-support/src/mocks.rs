//! Test doubles for the constraint-checking, constraint-solving, geometry-kernel and
//! containment-query seams, plus the `run_with_deadlock_timeout` concurrency-test helper. Each
//! lives in a private child module and is re-exported here by name.

mod checker_doubles;
// `reify-expr` is an optional dependency enabled by `containment-doubles`
// (which `eval-helpers` includes); see the rationale on its entry in
// Cargo.toml. Only the ContainmentQuery double needs it, so its `mod` line
// and its re-export carry the gate.
#[cfg(feature = "containment-doubles")]
mod containment;
mod counting_kernel;
mod deadlock_timeout;
mod failing_kernel;
mod geometry_kernel;
mod solver_doubles;

pub use checker_doubles::{BrokenCountOptimizedImpl, MockConstraintChecker, MockOptimizedImpl};
#[cfg(feature = "containment-doubles")]
pub use containment::MockContainmentQuery;
pub use counting_kernel::{CountingMockKernel, QueryCounts};
pub use deadlock_timeout::run_with_deadlock_timeout;
pub use failing_kernel::FailingMockGeometryKernel;
pub use geometry_kernel::{GeometryOpRecord, MockGeometryKernel, minimal_valid_mesh};
pub use solver_doubles::{
    MockConstraintSolver, MultiCallSpyConstraintSolver, SequencedMockConstraintSolver,
    SpyConstraintSolver, empty_problem, single_auto_param,
};
