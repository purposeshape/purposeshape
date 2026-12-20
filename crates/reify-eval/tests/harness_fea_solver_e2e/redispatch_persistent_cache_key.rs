//! The as-printed redispatch keys each solve by its own content (task #7052):
//! two as-printed solves in one build never share a persistent entry, and an
//! unchanged module is served from that cache in a later session.
//!
//! Gated on `reify_kernel_occt::OCCT_AVAILABLE`, like its as-printed siblings.

use reify_core::ValueCellId;
use reify_ir::{ExportFormat, Value};

/// Two as-printed (Field-material, 6-arg overload) solves that differ only in
/// their load, shaped like the as-printed half of `examples/fdm_bracket.ri`.
const TWO_AS_PRINTED_SOURCE: &str = r#"
import std.fdm
import std.fdm.as_printed
import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic

structure PrintedLight {
    param length : Length = 40mm
    param width  : Length = 40mm
    param height : Length = 10mm
    let body = translate(box(length, width, height), length/2, width/2, height/2)
    let material = as_printed_material(body, FDMProcess())
    let load    = PointLoad(point: vertex(body, "tip"), force: 1000.0N)
    let support = FixedSupport(target: face(body, "root"))
    let r = solve_elastic_static(material, length, width, height, [load], [support])
}

structure PrintedHeavy {
    param length : Length = 40mm
    param width  : Length = 40mm
    param height : Length = 10mm
    let body = translate(box(length, width, height), length/2, width/2, height/2)
    let material = as_printed_material(body, FDMProcess())
    let load    = PointLoad(point: vertex(body, "tip"), force: 2000.0N)
    let support = FixedSupport(target: face(body, "root"))
    let r = solve_elastic_static(material, length, width, height, [load], [support])
}
"#;

const STRUCTURES: [&str; 2] = ["PrintedLight", "PrintedHeavy"];

fn make_occt_engine() -> reify_eval::Engine {
    let checker = reify_constraints::SimpleConstraintChecker;
    let kernel = reify_kernel_occt::OcctKernelHandle::spawn();
    reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(checker),
        Some(Box::new(kernel)),
    )
}

/// The raw displacement samples of `structure.r`, as bit patterns.
fn displacement_bits(engine: &reify_eval::Engine, structure: &str) -> Vec<u64> {
    let state = engine
        .eval_state()
        .expect("eval_state must be Some after build()");
    let cell = ValueCellId::new(structure, "r");
    let (result, _) = state
        .snapshot
        .values
        .get(&cell)
        .unwrap_or_else(|| panic!("{structure}.r not found in the snapshot"));
    let Value::StructureInstance(data) = result else {
        panic!("{structure}.r must be a populated ElasticResult, got {result:?}");
    };
    match data.fields.get("displacement") {
        Some(Value::Field { lambda, .. }) => match lambda.as_ref() {
            Value::SampledField(sf) => sf.data.iter().map(|v| v.to_bits()).collect(),
            other => panic!("{structure}.r.displacement must be sampled, got {other:?}"),
        },
        other => panic!("{structure}.r.displacement must be a Field, got {other:?}"),
    }
}

/// The number of persisted entries (`.bin` files) anywhere under `dir`.
fn count_bin_entries(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                count_bin_entries(&path)
            } else {
                usize::from(path.extension().is_some_and(|ext| ext == "bin"))
            }
        })
        .sum()
}

/// Build the module in a fresh engine on `cache`, returning the engine and
/// each structure's displacement bits.
fn build_session(cache: &std::path::Path) -> (reify_eval::Engine, [Vec<u64>; 2]) {
    let compiled = reify_test_support::bootstrap_parse_and_compile_with_stdlib(TWO_AS_PRINTED_SOURCE);
    let mut engine = make_occt_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine.set_persistent_cache_dir(Some(cache.to_path_buf()));
    engine.build(&compiled, ExportFormat::Step);
    let displacements = STRUCTURES.map(|structure| displacement_bits(&engine, structure));
    (engine, displacements)
}

#[test]
fn as_printed_redispatch_persistent_key_is_per_solve() {
    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!("skipping as_printed_redispatch_persistent_key_is_per_solve: OCCT not available");
        return;
    }
    let cache = tempfile::TempDir::new().unwrap();

    let (_first_engine, [light, heavy]) = build_session(cache.path());
    assert_ne!(
        light, heavy,
        "a 1000 N and a 2000 N solve must not be served one shared entry"
    );
    // Not `persistent_hit_count() == 0`: the as-printed pass runs once per
    // realized template, so the first structure's solve is dispatched again,
    // with identical args, and is correctly served its own entry.
    assert_eq!(
        count_bin_entries(cache.path()),
        2,
        "each as-printed solve must persist under its own key"
    );

    let (second_engine, [light_again, heavy_again]) = build_session(cache.path());
    assert_eq!(light_again, light, "PrintedLight must replay bit for bit");
    assert_eq!(heavy_again, heavy, "PrintedHeavy must replay bit for bit");
    // A completed miss always writes, so an unchanged entry count proves that
    // every session-2 dispatch hit, whatever the template order.
    assert_eq!(
        count_bin_entries(cache.path()),
        2,
        "both unchanged solves must be served from the session-1 entries"
    );
    assert!(
        second_engine.persistent_hit_count() >= 2,
        "the unchanged solves must hit the session-1 entries, got {} hits",
        second_engine.persistent_hit_count()
    );
}
