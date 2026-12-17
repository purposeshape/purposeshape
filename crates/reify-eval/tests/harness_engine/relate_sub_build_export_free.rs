//! The relate-solve sub-build realizes its operand structures WITHOUT the
//! Phase-B product export (task #5206).
//!
//! `relate_solve::realize_structures` reads only the sub-build's value map, so a
//! STEP serialization there is pure waste: a `/tmp/reify_step_*` write-and-read-
//! back plus OCCT's STEP-writer banner on stdout, paid by every eval, check and
//! build of a module with a `relate {}` block.
//!
//! Kernel-free: a `MockGeometryKernel` wrapped in an `ObservingKernel` whose
//! `on_export` hook records the format of every export the engine performs
//! (both `export` and `export_with_options`). Over the §1 worked example
//! `bolt_plate.ri`:
//!
//!   * `realize_for_check` must export NOTHING: it skips the product export,
//!     so any export recorded comes from the relate sub-build;
//!   * `build(.., Step)` must export exactly ONCE: the product export alone.

use std::sync::{Arc, Mutex};

use reify_compiler::CompiledModule;
use reify_eval::{Engine, SolverPosture};
use reify_ir::ExportFormat;
use reify_test_support::MockConstraintChecker;
use reify_test_support::kernel_doubles::ObservingKernel;
use reify_test_support::mocks::MockGeometryKernel;

type ExportLog = Arc<Mutex<Vec<ExportFormat>>>;

/// The §1 worked example: a module whose top-level structure carries a
/// `relate {}` block, so every build runs the relate-solve sub-build.
fn bolt_plate_module() -> CompiledModule {
    let path = reify_test_support::examples_corpus::examples_dir()
        .join("geometric_relations/bolt_plate.ri");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read §1 example {}: {e}", path.display()));
    reify_test_support::parse_and_compile_with_stdlib(&source)
}

/// A fresh solver-free engine over a mock kernel whose every export is logged.
fn observed_engine() -> (Engine, ExportLog) {
    let log: ExportLog = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    let kernel = ObservingKernel::new(Box::new(MockGeometryKernel::new())).on_export(
        move |_inner, _handle, format, _result| {
            sink.lock().expect("export log poisoned").push(format);
        },
    );
    let engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        Some(Box::new(kernel)),
    );
    (engine, log)
}

fn exports(log: &ExportLog) -> Vec<ExportFormat> {
    log.lock().expect("export log poisoned").clone()
}

#[test]
fn realize_for_check_of_a_relate_module_exports_nothing() {
    let module = bolt_plate_module();
    let (mut engine, log) = observed_engine();

    let _ = engine.realize_for_check(&module);

    let recorded = exports(&log);
    assert!(
        recorded.is_empty(),
        "realize_for_check skips the Phase-B product export, so every export \
         recorded here came from the relate-solve sub-build \
         (relate_solve::realize_structures), which reads only the value map and \
         must realize without serializing; recorded exports: {recorded:?}"
    );
}

#[test]
fn build_of_a_relate_module_exports_exactly_once() {
    let module = bolt_plate_module();
    let (mut engine, log) = observed_engine();

    let _ = engine.build(&module, ExportFormat::Step);

    let recorded = exports(&log);
    assert_eq!(
        recorded,
        vec![ExportFormat::Step],
        "build(.., Step) must export exactly once (the product export); any \
         extra export comes from the relate-solve sub-build \
         (relate_solve::realize_structures), which reads only the value map"
    );
}
