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
//!
//! Both pins are vacuous unless the relate-solve sub-build actually RAN. If the
//! example lost its relate block, or the solve pass were skipped over the mock
//! kernel, the export log would be the same as in a correct run. So each test
//! also calls [`assert_relate_solve_ran`] on the same run. The same kernel's
//! `on_execute` hook counts every op the engine executes. That count must
//! exceed the count for the same module with its relate block removed, and the
//! solve's `at auto` writeback must be present.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use reify_compiler::CompiledModule;
use reify_eval::relate_solve::{auto_pose_cell, module_declares_relations};
use reify_eval::{BuildResult, Engine, SolverPosture};
use reify_ir::{ExportFormat, Value};
use reify_test_support::MockConstraintChecker;
use reify_test_support::kernel_doubles::ObservingKernel;
use reify_test_support::mocks::MockGeometryKernel;

/// The §1 worked example: a module whose top-level structure carries a
/// `relate {}` block, so every build runs the relate-solve sub-build.
/// The loader asserts it compiles with no Error diagnostic.
fn bolt_plate_module() -> CompiledModule {
    let path = reify_test_support::examples_corpus::examples_dir()
        .join("geometric_relations/bolt_plate.ri");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read §1 example {}: {e}", path.display()));
    reify_test_support::bootstrap_parse_and_compile_with_stdlib(&source)
}

/// One engine surface under test: its name for messages, and how to drive it.
struct Surface {
    name: &'static str,
    run: fn(&mut Engine, &CompiledModule) -> BuildResult,
}

const REALIZE_FOR_CHECK: Surface = Surface {
    name: "realize_for_check",
    run: |engine, module| engine.realize_for_check(module),
};

const BUILD_STEP: Surface = Surface {
    name: "build(.., Step)",
    run: |engine, module| engine.build(module, ExportFormat::Step),
};

/// What one run of a surface did to its kernel, and what it returned.
struct Observation {
    result: BuildResult,
    /// The format of every export, in call order.
    exports: Vec<ExportFormat>,
    /// How many ops the engine executed on the kernel.
    executes: usize,
}

/// Run `surface` over `module` on a fresh solver-free engine whose mock kernel
/// logs every export and counts every executed op.
fn observe(module: &CompiledModule, surface: &Surface) -> Observation {
    let exports = Arc::new(Mutex::new(Vec::new()));
    let executes = Arc::new(AtomicUsize::new(0));
    let export_sink = Arc::clone(&exports);
    let execute_sink = Arc::clone(&executes);
    let kernel = ObservingKernel::new(Box::new(MockGeometryKernel::new()))
        .on_export(move |_inner, _handle, format, _result| {
            export_sink
                .lock()
                .expect("export log poisoned")
                .push(format);
        })
        .on_execute(move |_inner, _op, _result| {
            execute_sink.fetch_add(1, Ordering::Relaxed);
        });
    let mut engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        Some(Box::new(kernel)),
    );
    let result = (surface.run)(&mut engine, module);
    let exports = exports.lock().expect("export log poisoned").clone();
    Observation {
        result,
        exports,
        executes: executes.load(Ordering::Relaxed),
    }
}

/// Non-vacuity witness: on `surface`, the relate-solve pass ran over `module`
/// and its sub-build realized the operand structures.
///
/// Without it the export pins below would stay green in two cases that test
/// nothing. One is `bolt_plate.ri` losing its relate block. The other is
/// `build_with_geometry_output` no longer reaching `solve_scopes`, for example
/// behind a capability gate on its `kernel_available` arm. Both leave the same
/// export log as a correct run. Three checks rule them out:
///
///   1. the module still declares relations;
///   2. `observed` carries the bolt's `at auto` Frame under
///      `auto_pose_cell("BoltPlate", "bolt")`. Only the relate-solve's
///      writeback produces that cell, so this proves `solve_scopes` ran and
///      returned a pose;
///   3. the kernel executed MORE ops than the same surface needs for the same
///      module with every template's relations cleared. With no relations,
///      `solve_scopes` returns before its sub-build. So the surplus is the
///      sub-build's own realization of the operand structures. Measured over
///      the mock kernel on 2026-12-17: 10 executes with the relate block, 5
///      without, on both surfaces.
///
/// The mock kernel cannot project feature datums. Both variants of the module
/// raise the same four `FeatureDatumAmbiguous` errors from the main check, and
/// the solve places the bolt at identity. So this witness does not assert an
/// error-free result or a particular placement. The real-OCCT placement is
/// pinned in `tests/relate_solve_e2e.rs`.
fn assert_relate_solve_ran(module: &CompiledModule, surface: &Surface, observed: &Observation) {
    let name = surface.name;
    assert!(
        module_declares_relations(module),
        "bolt_plate.ri no longer declares a relate block, so no relate-solve \
         sub-build runs and the export pins in this file test nothing"
    );

    let bolt_cell = auto_pose_cell("BoltPlate", "bolt");
    let bolt_pose = observed.result.values.get(&bolt_cell);
    assert!(
        matches!(bolt_pose, Some(Value::Frame { .. })),
        "{name} must carry the relate-solve's `at auto` bolt Frame under \
         {bolt_cell:?}, the proof that solve_scopes ran and wrote its pose \
         back; got {bolt_pose:?}"
    );

    let mut without_relate = module.clone();
    for template in &mut without_relate.templates {
        template.relations.clear();
    }
    assert!(
        !module_declares_relations(&without_relate),
        "clearing every template's relations must leave no relate scope"
    );
    let baseline = observe(&without_relate, surface).executes;
    assert!(
        observed.executes > baseline,
        "{name} of bolt_plate.ri executed {} kernel ops, no more than the {baseline} \
         the same module needs with its relate block removed. So the relate-solve \
         sub-build (relate_solve::realize_structures) realized nothing, and the \
         export pin cannot tell an export-free sub-build from a skipped one",
        observed.executes
    );
}

#[test]
fn realize_for_check_of_a_relate_module_exports_nothing() {
    let module = bolt_plate_module();

    let observed = observe(&module, &REALIZE_FOR_CHECK);
    assert_relate_solve_ran(&module, &REALIZE_FOR_CHECK, &observed);

    let recorded = &observed.exports;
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

    let observed = observe(&module, &BUILD_STEP);
    assert_relate_solve_ran(&module, &BUILD_STEP, &observed);

    assert_eq!(
        observed.exports,
        vec![ExportFormat::Step],
        "build(.., Step) must export exactly once (the product export); any \
         extra export comes from the relate-solve sub-build \
         (relate_solve::realize_structures), which reads only the value map"
    );
}
