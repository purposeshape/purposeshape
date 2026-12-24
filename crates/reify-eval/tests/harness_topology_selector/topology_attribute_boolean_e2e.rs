//! End-to-end tests for v0.2 persistent-naming-v2 attribute auto-population
//! during boolean ops (union / difference / intersection) — task 8 (#2656).
//!
//! Tests the full pipeline: parse → compile → Engine::build, then asserts on
//! `engine.topology_attribute_table()`. All tests are guarded by
//! `reify_kernel_occt::OCCT_AVAILABLE` and are skipped if OCCT is not present.
//!
//! Key signal: a non-empty `mod_history` in any table entry is EXCLUSIVE to
//! Boolean split propagation — primitive seeding always writes
//! `mod_history = Vec::new()`. A test that produces ≥1 entry with non-empty
//! `mod_history` verifies end-to-end that the Boolean wiring actually ran and
//! detected a parent face split.

use reify_core::ModulePath;
use reify_ir::ExportFormat;

/// Run a source string through parse → compile → Engine::build and return
/// the engine. Returns `None` if OCCT is not available.
///
/// Uses `OcctKernelHandle::spawn()` directly (not wrapped in `SingleKernelHolder`)
/// because `SingleKernelHolder` does not forward `extract_faces` / `extract_edges`
/// to the inner kernel — those methods fall back to the default-trait error impl,
/// silently leaving the topology attribute table empty.  Passing the OCCT kernel
/// directly ensures `seed_primitive_attributes_for_handle` can call `extract_faces`
/// and populate the table, matching the `topology_attribute_primitives_e2e.rs` pattern.
fn build_boolean_source(source: &str) -> Option<reify_eval::Engine> {
    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!("skipping: OCCT not available");
        return None;
    }

    // Parse
    let parsed = reify_syntax::parse(source, ModulePath::single("test_bool_attr"));
    assert!(
        parsed.errors.is_empty(),
        "parse errors: {:?}",
        parsed.errors
    );

    // Compile
    let compiled = reify_compiler::compile(&parsed);
    let errors: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.severity == reify_core::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "compile errors: {:?}", errors);

    // Build with real OCCT kernel passed directly so extract_faces/extract_edges
    // are forwarded to OCCT (not the default-trait error stubs).
    let checker = reify_constraints::SimpleConstraintChecker;
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(checker),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    );
    let result = engine.build(&compiled, ExportFormat::Step);

    // No Error diagnostics
    let build_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == reify_core::Severity::Error)
        .collect();
    assert!(build_errors.is_empty(), "build errors: {:?}", build_errors);

    // Geometry output should be present
    let output = result
        .geometry_output
        .expect("build should produce geometry output");
    assert!(!output.is_empty(), "STEP output should be non-empty");

    Some(engine)
}

/// `difference(big_box, partial_slot)` where the slot is narrower than the
/// top face, so the cutter crosses two side faces → the top face of the
/// big box is split into multiple children. Asserts ≥1 table entry has
/// non-empty `mod_history` (the exclusive signal of split propagation).
///
/// Geometry: 20mm³ box minus a 5mm×40mm×15mm box translated 5mm in Z.
/// The cutter's 40mm Y-extent and 15mm Z-extent straddle the top face
/// (Z = +10mm boundary of the 20mm box), carving a rectangular notch whose
/// walls come from the cutter — this forces OCCT to report the top face as
/// Modified with multiple children.
#[test]
fn difference_splitting_a_face_feeds_mod_history() {
    let source = r#"structure S {
    let r = difference(box(20mm, 20mm, 20mm), translate(box(5mm, 40mm, 15mm), 0mm, 0mm, 5mm))
}"#;
    let Some(engine) = build_boolean_source(source) else {
        return;
    };

    let table = engine.topology_attribute_table();
    assert!(
        !table.is_empty(),
        "topology attribute table must be non-empty after difference build"
    );

    // At least one entry must have a non-empty mod_history — the signature of
    // a face that was split by the Boolean operation.
    let has_split = table.iter().any(|(_id, attr)| !attr.mod_history.is_empty());
    assert!(
        has_split,
        "expected ≥1 topology attribute entry with non-empty mod_history \
         (indicating a parent face was split by the difference); \
         table has {} entries, all with empty mod_history",
        table.len()
    );
}

/// `union(big_box, wall_box)` where the wall's Z-extent straddles the top
/// face of the big box, so the top face appears as Modified with two children
/// in the fuse history. Asserts ≥1 table entry has non-empty `mod_history`.
///
/// Geometry: 20mm³ box fused with a 20mm×5mm×20mm box translated 15mm in Z.
/// The second box starts at Z = 15mm (inside the first box) and ends at
/// Z = 35mm (outside), straddling the first box's top face (Z = +10mm).
#[test]
fn union_splitting_a_face_feeds_mod_history() {
    let source = r#"structure S {
    let r = union(box(20mm, 20mm, 20mm), translate(box(20mm, 5mm, 20mm), 0mm, 0mm, 15mm))
}"#;
    let Some(engine) = build_boolean_source(source) else {
        return;
    };

    let table = engine.topology_attribute_table();
    assert!(
        !table.is_empty(),
        "topology attribute table must be non-empty after union build"
    );

    let has_split = table.iter().any(|(_id, attr)| !attr.mod_history.is_empty());
    assert!(
        has_split,
        "expected ≥1 topology attribute entry with non-empty mod_history \
         (indicating a parent face was split by the union); \
         table has {} entries, all with empty mod_history",
        table.len()
    );
}

/// Guard test: `intersection(box, offset_box)` builds cleanly, produces
/// geometry, and leaves the attribute table non-empty. Uses a partial-overlap
/// setup (second box translated +2mm in X) rather than fully-coincident boxes
/// to avoid OCCT coplanar-face fragility.
///
/// The `!table.is_empty()` assertion is intentionally minimal for this guard:
/// the intersection of two convex boxes cannot split a parent face, so
/// `mod_history` — the stronger signal used by the union/difference tests —
/// is not available here. The primary regression guard is the no-Error +
/// non-empty-geometry assertion inside `build_boolean_source`; those WOULD
/// fail if the intersection engine arm regressed to a build error.
#[test]
fn intersection_build_populates_attributes() {
    // Offset second box +2mm in X for a genuine partial overlap
    // (8mm×10mm×10mm result solid) — avoids OCCT coincident-face fragility.
    let source = r#"structure S {
    let r = intersection(box(10mm, 10mm, 10mm), translate(box(10mm, 10mm, 10mm), 2mm, 0mm, 0mm))
}"#;
    let Some(engine) = build_boolean_source(source) else {
        return;
    };

    let table = engine.topology_attribute_table();
    assert!(
        !table.is_empty(),
        "topology attribute table must be non-empty after intersection build; \
         both input box primitives and the intersection result should have been seeded"
    );
}

/// Attribute parity across the `difference` peephole (task 5317):
/// `difference(box, union_all(a, b, pocket))` (the batch difference) keeps the
/// box's role attributes on its result exactly as the pairwise
/// `difference(box, union(union(a, b), pocket))` does, so a role-keyword
/// selector over the batch result still resolves.
///
/// `face(_, "side")` names the box's `Side/0` face, its −X face. Interior
/// through-holes leave that face untouched, and an untouched face carries no
/// attribute through a boolean today, so `pocket` bites a blind rectangular
/// recess into the −X face: OCCT then reports it modified into exactly one
/// face, which the selector finds only if the difference kept the box's
/// history.
///
/// Every primitive a realization seeds carries that realization's
/// [`reify_ir::FeatureId`], so the Side entries keyed by each realization's
/// feature are the seeded faces of its two boxes and two hole cylinders plus
/// whatever its difference propagated onto the result faces. The tools'
/// union carries no attributes, so the propagated entries are the box's
/// alone, and the two counts agree iff both differences carry the box's
/// history.
///
/// Compiled through `reify check`'s front end, stdlib included (for
/// `linear_pattern_2d`, `dir`, `face` and `single`), which
/// `build_boolean_source` does not do; and the parity reads the
/// compiled realization ids, the build's values and its diagnostics, none of
/// which that helper returns.
#[test]
fn batch_difference_keeps_the_box_role_attributes_of_the_pairwise_difference() {
    use reify_core::{DiagnosticCode, ValueCellId};
    use reify_ir::{FeatureId, Role, Value};

    let source = r#"
structure def S {
    let a = linear_pattern_2d(
        translate(cylinder(2mm, 12mm), -10mm, -10mm, -6mm),
        dir(1, 0, 0), 3, 10mm,
        dir(0, 1, 0), 3, 10mm
    )
    let b = linear_pattern_2d(
        translate(cylinder(2mm, 12mm), -5mm, -5mm, -6mm),
        dir(1, 0, 0), 2, 10mm,
        dir(0, 1, 0), 2, 10mm
    )
    let pocket = translate(box(4mm, 2mm, 2mm), -20mm, 0mm, 0mm)
    let batch = difference(box(40mm, 40mm, 4mm), union_all(a, b, pocket))
    let pairwise = difference(box(40mm, 40mm, 4mm), union(union(a, b), pocket))
    let s_batch = single(face(batch, "side"))
    let s_pair = single(face(pairwise, "side"))
}
"#;
    let check =
        reify_test_support::check_faithful::check_source_as("batch_difference_parity", source);
    let errors = check.errors();
    assert!(errors.is_empty(), "compile errors: {errors:?}");
    let compiled = check.entry();

    // No OCCT skip guard: a missing OCCT fails the build (introduced by #8935).
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    );
    let result = engine.build(compiled, ExportFormat::Step);
    let build_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == reify_core::Severity::Error)
        .collect();
    assert!(build_errors.is_empty(), "build errors: {build_errors:?}");

    for member in ["s_batch", "s_pair"] {
        match result.values.get(&ValueCellId::new("S", member)) {
            Some(Value::GeometryHandle { kernel_handle, .. }) => assert!(
                kernel_handle.is_some(),
                "S.{member} must carry a realized kernel handle"
            ),
            other => panic!(
                "S.{member} must be a Value::GeometryHandle, got {other:?}; diagnostics: {:#?}",
                result.diagnostics
            ),
        }
    }

    let stale: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d.code,
                Some(DiagnosticCode::TopologyTagStale | DiagnosticCode::TopologyAttributeStale)
            )
        })
        .collect();
    assert!(stale.is_empty(), "both role lookups must resolve uniquely; got {stale:#?}");

    let template = compiled
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("template S");
    let feature_of = |name: &str| {
        let r = template
            .realizations
            .iter()
            .find(|r| r.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no realization `{name}`"));
        FeatureId::from(&r.id)
    };
    let table = engine.topology_attribute_table();
    let side_entries = |feature: &FeatureId| {
        table
            .iter()
            .filter(|(_, attr)| {
                attr.feature_id == *feature && attr.role == Role::Side && attr.local_index < 6
            })
            .count()
    };
    let (batch_sides, pair_sides) = (
        side_entries(&feature_of("batch")),
        side_entries(&feature_of("pairwise")),
    );
    // What `batch` seeds itself: six Side faces per box (plate and pocket) and,
    // per hole cylinder, what grid `a` holds for its one cylinder (`a`'s
    // pattern propagates nothing).
    let seeded = 6 + 6 + 2 * side_entries(&feature_of("a"));
    assert!(
        batch_sides > seeded,
        "the batch result must carry propagated box Side entries beyond the {seeded} \
         its primitives seed; got {batch_sides}"
    );
    assert_eq!(
        batch_sides, pair_sides,
        "the batch difference must carry as many box Side entries as the pairwise one"
    );
}
