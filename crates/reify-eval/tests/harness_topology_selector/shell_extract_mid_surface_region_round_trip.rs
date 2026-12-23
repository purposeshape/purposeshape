//! Shell-extract clause 1 in its converged form: a let-bound mid-surface
//! region resolves to a stable mid-surface face across an engine restart
//! (task 4820).
//!
//! ## Observable signal
//!
//! Under naming-convergence P0 D1/D4/D5
//! (docs/prds/naming-convergence/P0-region-reference-layer-model.md) a
//! mid-surface region is named by a let-bound selector, never by a string key:
//! `let mid = mid_surface(body)` lowers to `LeafQuery::ByRole(MidSurfaceFace)`,
//! and `let region_0 = mid[0]` is mid-surface region 0, because the ByRole arm
//! orders its matches by `(local_index, id)`. The retired
//! `.face("region_0")` chain selects nothing by design.
//!
//! The fixture is the shell route of `examples/fea_shell_flexure.ri`: a
//! 50 × 10 × 1 mm plate auto-classifies the solve as SHELL, so the engine
//! inserts an upstream `shell-extract::extract` node whose fold records
//! `MidSurfaceFace` entries in the build's topology attribute table before
//! selectors resolve.
//!
//! - Engine A (cold) builds the `.ri` source. `mid` is a realized
//!   `Selector(Face, ByRole(MidSurfaceFace))`; `region_0` is a realized
//!   handle the table records as `MidSurfaceFace` with `local_index == 0`;
//!   resolving `mid` selects exactly the table's `MidSurfaceFace` set.
//! - Engine B (fresh, same persistent-cache dir) is served from disk
//!   (`hit >= 1`, `miss == 0`, the clause-2 rehydration of
//!   `shell_extract_persistent_cache_round_trip.rs`), and `region_0`, `mid`'s
//!   content hash and the resolved ids are unchanged.
//!
//! The fixture's `vertex(body, "tip")` / `face(body, "root")` are incidental
//! FEA plumbing that no consumer resolves. ByRole resolution is per-DESIGN
//! (the table is build-global and the target body is unused), so this test
//! pins role-scoped resolution and does not claim the region belongs to
//! `body`.

use reify_constraints::SimpleConstraintChecker;
use reify_core::diagnostics::DiagnosticCode;
use reify_core::identity::ValueCellId;
use reify_core::ty::SelectorKind;
use reify_eval::{BuildResult, Engine, selector_resolve};
use reify_ir::value::{LeafQuery, SelectorNode, SelectorValue};
use reify_ir::{ExportFormat, GeometryHandleId, Role, Value};
use reify_test_support::{MockGeometryKernel, check_faithful};

const MID_SURFACE_REGION_SRC: &str = r#"
import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic

structure MidSurfaceRegion {
    param length : Length = 50mm
    param width  : Length = 10mm
    param height : Length = 1mm

    let material = Steel_AISI_1045()
    let tip_load = PointLoad(point: vertex(body, "tip"), force: 10.0N)
    let mount = FixedSupport(target: face(body, "root"))
    let result = solve_elastic_static(
        material, length, width, height, [tip_load], [mount], ElasticOptions()
    )

    let body = box(length, width, height)

    let mid = mid_surface(body)
    let region_0 = mid[0]
}
"#;

/// The realized `region_0` handle, as its three fields.
type HandleFields = (
    reify_core::identity::RealizationNodeId,
    [u8; 32],
    Option<GeometryHandleId>,
);

/// A kernel-free shell-route engine sharing `cache_dir`.
fn shell_engine(cache_dir: &std::path::Path) -> Engine {
    let mut engine = Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(MockGeometryKernel::new())),
    );
    engine.set_persistent_cache_dir(Some(cache_dir.to_path_buf()));
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    reify_eval::register_shell_extract_compute_fns(&mut engine);
    engine
}

fn cell<'a>(build: &'a BuildResult, member: &str) -> Option<&'a Value> {
    build
        .values
        .get(&ValueCellId::new("MidSurfaceRegion", member))
}

/// `mid` as a `Selector(Face, ByRole(MidSurfaceFace))` (assertion (a)).
fn mid_selector(build: &BuildResult, engine: &str) -> SelectorValue {
    let diags = &build.diagnostics;
    let sv = match cell(build, "mid") {
        Some(Value::Selector(sv)) => sv.clone(),
        other => panic!(
            "{engine}: MidSurfaceRegion.mid must be a realized Value::Selector, \
             got {other:?}; diagnostics: {diags:#?}"
        ),
    };
    assert_eq!(
        sv.kind,
        SelectorKind::Face,
        "{engine}: mid must be a Face selector; diagnostics: {diags:#?}"
    );
    match &sv.node {
        SelectorNode::Leaf { query, .. } => assert_eq!(
            query,
            &LeafQuery::ByRole(Role::MidSurfaceFace),
            "{engine}: mid must lower to ByRole(MidSurfaceFace); diagnostics: {diags:#?}"
        ),
        other => panic!("{engine}: mid must be a Leaf, got {other:?}; diagnostics: {diags:#?}"),
    }
    sv
}

/// `region_0` as its realized handle fields (first half of assertion (b)).
fn region_0_handle(build: &BuildResult, engine: &str) -> HandleFields {
    let diags = &build.diagnostics;
    match cell(build, "region_0") {
        Some(Value::GeometryHandle {
            realization_ref,
            upstream_values_hash,
            kernel_handle: Some(id),
        }) => (realization_ref.clone(), *upstream_values_hash, Some(*id)),
        other => panic!(
            "{engine}: MidSurfaceRegion.region_0 must be a realized \
             Value::GeometryHandle with a kernel handle, got {other:?}; \
             diagnostics: {diags:#?}"
        ),
    }
}

/// Resolve `mid` against the engine's table (assertion (c)).
fn resolve_mid(sv: &SelectorValue, engine: &Engine, build: &BuildResult) -> Vec<GeometryHandleId> {
    let mut diags = Vec::new();
    selector_resolve::resolve_with_attributes(
        sv,
        &mut MockGeometryKernel::new(),
        engine.topology_attribute_table(),
        &mut diags,
    )
    .unwrap_or_else(|e| {
        panic!(
            "resolving mid must succeed, got {e:?}; resolve diagnostics: {diags:#?}; \
             build diagnostics: {:#?}",
            build.diagnostics
        )
    })
}

#[test]
fn let_bound_mid_surface_region_resolves_to_a_stable_mid_surface_face_across_engine_restart() {
    let tmp = tempfile::TempDir::new().expect("tmp dir creation must succeed");
    let check = check_faithful::check_source_as("mid_surface_region", MID_SURFACE_REGION_SRC);
    assert!(
        check.errors().is_empty(),
        "the fixture must compile cleanly under `reify check`'s front end, got: {:#?}",
        check.errors()
    );
    let compiled = check.entry();

    // ── Engine A: cold build ────────────────────────────────────────────────
    let mut engine_a = shell_engine(tmp.path());
    let build_a = engine_a.build(compiled, ExportFormat::Step);
    let diags_a = &build_a.diagnostics;

    // (a) The let-bound `mid` is a realized ByRole(MidSurfaceFace) selector.
    let mid_a = mid_selector(&build_a, "Engine A");

    // (b) `region_0` is a handle the table records as MidSurfaceFace, local_index 0.
    let region_a = region_0_handle(&build_a, "Engine A");
    let id_a = region_a.2.expect("region_0_handle returns Some");
    let attr = engine_a
        .topology_attribute_table()
        .iter()
        .find(|(kh, _)| kh.id == id_a)
        .map(|(_, attr)| attr.clone())
        .unwrap_or_else(|| {
            panic!(
                "Engine A: region_0's kernel handle {id_a:?} must be recorded in the \
                 topology attribute table; diagnostics: {diags_a:#?}"
            )
        });
    assert_eq!(
        attr.role,
        Role::MidSurfaceFace,
        "Engine A: region_0 must be a MidSurfaceFace; diagnostics: {diags_a:#?}"
    );
    assert_eq!(
        attr.local_index, 0,
        "Engine A: region_0 must be mid-surface region 0; diagnostics: {diags_a:#?}"
    );

    // (c) Resolving `mid` selects exactly the table's MidSurfaceFace set, region 0 first.
    let ids_a = resolve_mid(&mid_a, &engine_a, &build_a);
    let mut resolved: Vec<GeometryHandleId> = ids_a.clone();
    resolved.sort();
    let mut expected: Vec<GeometryHandleId> = engine_a
        .topology_attribute_table()
        .iter()
        .filter(|(_, attr)| attr.role == Role::MidSurfaceFace)
        .map(|(kh, _)| kh.id)
        .collect();
    expected.sort();
    assert!(
        !ids_a.is_empty(),
        "Engine A: mid must resolve to at least one face; diagnostics: {diags_a:#?}"
    );
    assert_eq!(
        resolved, expected,
        "Engine A: mid must select exactly the table's MidSurfaceFace set; \
         diagnostics: {diags_a:#?}"
    );
    assert_eq!(
        ids_a[0], id_a,
        "Engine A: mid[0] must be the first resolved face; diagnostics: {diags_a:#?}"
    );

    // (d) The BRepOnly repr gate did not refuse the ByRole query.
    assert!(
        !diags_a
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::QueryNotSupportedOnRepr)),
        "Engine A: no QueryNotSupportedOnRepr diagnostic expected; diagnostics: {diags_a:#?}"
    );

    // ── Engine B: restart on the same cache dir ─────────────────────────────
    let mut engine_b = shell_engine(tmp.path());
    let build_b = engine_b.build(compiled, ExportFormat::Step);
    let diags_b = &build_b.diagnostics;

    // (e) Every persistable dispatch, the shell-extract included, came from disk.
    assert!(
        engine_b.persistent_hit_count() >= 1,
        "Engine B: expected >= 1 persistent-cache hit, got {}; diagnostics: {diags_b:#?}",
        engine_b.persistent_hit_count()
    );
    assert_eq!(
        engine_b.persistent_miss_count(),
        0,
        "Engine B: no persistable dispatch may miss the cache; diagnostics: {diags_b:#?}"
    );

    // (f) `region_0` is the same handle, field by field (GeometryHandleRef's
    // equality excludes the kernel handle, so compare it explicitly).
    let region_b = region_0_handle(&build_b, "Engine B");
    assert_eq!(
        region_b.0, region_a.0,
        "region_0.realization_ref must survive the restart; diagnostics: {diags_b:#?}"
    );
    assert_eq!(
        region_b.1, region_a.1,
        "region_0.upstream_values_hash must survive the restart; diagnostics: {diags_b:#?}"
    );
    assert_eq!(
        region_b.2, region_a.2,
        "region_0.kernel_handle must survive the restart; diagnostics: {diags_b:#?}"
    );

    // (g) `mid`'s content hash and its resolved ids are unchanged.
    let mid_b = mid_selector(&build_b, "Engine B");
    assert_eq!(
        mid_b.content_hash(),
        mid_a.content_hash(),
        "mid's content hash must survive the restart; diagnostics: {diags_b:#?}"
    );
    let ids_b = resolve_mid(&mid_b, &engine_b, &build_b);
    assert_eq!(
        ids_b, ids_a,
        "mid must resolve to the same faces after the restart; diagnostics: {diags_b:#?}"
    );
}
