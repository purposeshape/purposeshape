// See `reify-types::value::SampledField` for the rationale behind this allow:
// `Value::SampledField` carries an `AtomicBool` (excluded from
// `PartialEq`/`Ord`/`Hash`/`content_hash`) that nonetheless triggers
// `mutable_key_type` on every `BTreeMap<Value, _>` site.
#![allow(clippy::mutable_key_type)]

pub mod adoption_ratchet;
pub mod bare_scalar;
pub mod bin_run;
pub mod builders;
// The check-faithful rung needs the real SimpleConstraintChecker.
#[cfg(feature = "check-faithful")]
pub mod check_faithful;
mod compile;
mod compiled_problem;
pub mod ctor_conformance;
pub mod ctor_conformance_debt;
pub mod declaration_diagnostics;
pub mod design_files;
mod diagnostics;
#[cfg(feature = "eval-helpers")]
mod eval_helpers;
pub mod examples_corpus;
// reify-expr's evaluator over the check-faithful program; not an engine.
#[cfg(feature = "expr-value")]
pub mod expr_value;
pub mod field_honesty;
pub mod finite_difference;
pub mod fixtures;
// The quiet aliases kept for the files held by #10510 (see the module doc).
mod held_core_compat;
pub mod ignore_hygiene;
pub mod kernel_assertions;
pub mod kernel_capabilities;
pub mod kernel_doubles;
pub mod lsp_fixtures;
pub mod mesh_fixtures;
pub mod mocks;
mod module_lookup;
pub mod orphan_audit;
pub mod panic_capture;
pub mod prd_gate_probe_set;
pub mod ptodo_cite_marker;
pub mod quantities;
pub mod result_parity;
pub mod rung_ratchet;
pub mod rust_fixture_scan;
pub mod sampled_field_fixtures;
pub mod selector_fixtures;
pub mod skip_sets;
pub mod specialization_fixtures;
// Evaluates through a real Engine, so it needs `eval-helpers` throughout.
#[cfg(feature = "eval-helpers")]
pub mod stdlib_defaults;
pub mod stdlib_prelude;
pub mod stl_bytes;
pub mod strict_compile;
pub mod temp_dirs;
pub mod tensegrity_fixtures;
pub mod test_package;
pub mod tolerance_fixtures;
pub mod tracing_hygiene;
pub mod tracing_support;
pub mod value_decompose;
pub mod values;
pub mod volume_mesh_producer;
pub mod workspace_root;
pub mod workspace_sweep;

// Not every module is glob-exported below. These are held back
// deliberately: their item names are generic enough that hoisting them into a
// crate root which many test files glob-import (`use reify_test_support::*;`)
// would turn a future same-named item in any other glob-exported module into an
// E0659 ambiguity at every such use site. Their readers spell the module path.
// - `adoption_ratchet`
// - `bin_run`
// - `check_faithful`
// - `ctor_conformance_debt`
// - `design_files`
// - `examples_corpus`
// - `expr_value`
// - `kernel_capabilities`
// - `kernel_doubles`
// - `mesh_fixtures`, all but `mesh_aabb` and `validated`, which are re-exported by name below
// - `quantities`
// - `result_parity`
// - `rung_ratchet`
// - `rust_fixture_scan`
// - `selector_fixtures`
// - `stdlib_defaults`
// - `stdlib_prelude`
// - `stl_bytes`
// - `strict_compile`
// - `test_package`
// - `workspace_root`
pub use builders::*;
pub use compile::*;
pub use compiled_problem::*;
pub use ctor_conformance::*;
pub use declaration_diagnostics::*;
pub use diagnostics::*;
#[cfg(feature = "eval-helpers")]
pub use eval_helpers::*;
pub use fixtures::*;
pub use held_core_compat::*;
pub use lsp_fixtures::*;
pub use mesh_fixtures::{mesh_aabb, validated};
pub use mocks::*;
pub use module_lookup::*;
pub use orphan_audit::*;
pub use panic_capture::*;
pub use skip_sets::*;
pub use temp_dirs::*;
pub use tolerance_fixtures::*;
pub use tracing_support::*;
pub use value_decompose::*;
pub use values::*;
pub use volume_mesh_producer::*;
