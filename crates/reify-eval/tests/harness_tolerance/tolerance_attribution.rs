//! Which `RepresentationWithin` bound sets a structure's tessellation
//! deflection (task 6189).
//!
//! A bound drives structure T's realization budget only when T declares it
//! about ITSELF (`RepresentationWithin(self, B)`, or any subject typed T). A
//! bound about another structure is an assertion only: it must leave T meshed
//! at its `#precision`. The rule is recorded in
//! `docs/prds/v0_2/per-purpose-tolerance.md` ("Resolved design decisions").
//!
//! Cases A–C and E read the deflection the engine asks the kernel for,
//! through the public `tessellate_realizations` seam, so they need no
//! geometry backend. Case D measures the user-visible consequence on a real
//! OCCT mesh.

use reify_test_support::{MockConstraintChecker, MockGeometryKernel, bootstrap_parse_and_compile};

const SPHERE_REALIZATION: &str = "Sphere#realization[0]";

/// What one `tessellate_realizations` call against a mock kernel did.
struct Tessellation {
    /// Every deflection requested from the kernel.
    deflections: Vec<f64>,
    /// The entity path of every surface the call returned.
    surfaced: Vec<String>,
    /// The engine afterwards, for cache inspection.
    engine: reify_eval::Engine,
}

/// Tessellates `compiled` against a recording mock kernel. The mock meshes
/// every call, so each returned surface must account for exactly one
/// requested deflection; a realization that surfaced was therefore requested.
fn tessellate_with_mock(compiled: &reify_compiler::CompiledModule) -> Tessellation {
    let kernel = MockGeometryKernel::new();
    let recorder = kernel.tessellate_tolerances_ref();
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        Some(Box::new(kernel)),
    );
    let _ = engine.eval(compiled);
    let result = engine.tessellate_realizations(compiled);
    let deflections = recorder.lock().unwrap().clone();
    let surfaced: Vec<String> = result
        .meshes
        .iter()
        .map(|surface| surface.entity_path.clone())
        .collect();
    assert!(
        !deflections.is_empty(),
        "the module owns geometry, so at least one realization must be tessellated"
    );
    assert_eq!(
        deflections.len(),
        surfaced.len(),
        "each surfaced realization must have been requested from the kernel exactly once; \
         surfaced {surfaced:?}, requested {deflections:?}"
    );
    Tessellation {
        deflections,
        surfaced,
        engine,
    }
}

fn assert_sphere_surfaced(tessellation: &Tessellation) {
    assert!(
        tessellation
            .surfaced
            .iter()
            .any(|path| path == SPHERE_REALIZATION),
        "Sphere's own realization must be tessellated, or the deflection checks are \
         vacuous for it; surfaced: {:?}",
        tessellation.surfaced
    );
}

fn pragma_deflection(compiled: &reify_compiler::CompiledModule) -> f64 {
    compiled
        .default_tolerance
        .expect("the fixture declares #precision, so the module carries a default tolerance")
}

#[test]
fn a_bound_about_another_structure_does_not_override_the_declaring_structures_precision() {
    let compiled = bootstrap_parse_and_compile(
        r#"
#precision(0.3mm)
structure Peer {
    let r = sphere(10mm)
}
structure Sphere {
    param o : Peer = Peer()
    constraint RepresentationWithin(o, 1mm)
    let r = sphere(10mm)
}
"#,
    );
    let precision = pragma_deflection(&compiled);
    let tessellation = tessellate_with_mock(&compiled);
    assert_sphere_surfaced(&tessellation);
    let recorded = &tessellation.deflections;
    assert!(
        recorded.iter().all(|&tol| tol == precision),
        "Sphere's bound is about Peer, so no realization may be meshed at anything \
         but the module's #precision ({precision:e} m); requested: {recorded:?}"
    );
}

#[test]
fn a_bound_about_the_declaring_structure_itself_still_drives_its_deflection() {
    let compiled = bootstrap_parse_and_compile(
        r#"
#precision(0.3mm)
structure Sphere {
    constraint RepresentationWithin(self, 1mm)
    let r = sphere(10mm)
}
"#,
    );
    let tessellation = tessellate_with_mock(&compiled);
    assert_sphere_surfaced(&tessellation);
    let recorded = &tessellation.deflections;
    assert!(
        recorded.iter().all(|&tol| tol == 1e-3),
        "a bound Sphere declares about itself sets its deflection to the bound (1e-3 m); \
         requested: {recorded:?}"
    );
    assert!(
        !tessellation.engine.realization_cache().is_empty(),
        "a self bound is a tolerance contract, so the terminal realization is cached"
    );
}

#[test]
fn a_sibling_checkers_bound_does_not_drive_its_subjects_deflection() {
    let compiled = bootstrap_parse_and_compile(
        r#"
#precision(0.3mm)
structure Sphere {
    let r = sphere(10mm)
}
structure SphereCheck {
    param subject : Sphere = Sphere()
    constraint RepresentationWithin(subject, 1mm)
}
"#,
    );
    let precision = pragma_deflection(&compiled);
    let tessellation = tessellate_with_mock(&compiled);
    assert_sphere_surfaced(&tessellation);
    let recorded = &tessellation.deflections;
    assert!(
        recorded.iter().all(|&tol| tol == precision),
        "a checker's bound is an assertion about its subject, not a mesh demand: Sphere \
         stays at #precision ({precision:e} m); requested: {recorded:?}"
    );
}

/// The subject filter runs before the min-fold: a structure that declares a
/// bound about itself AND a tighter one about another structure is meshed at
/// its own bound, never at the tighter one meant for the other structure.
#[test]
fn a_self_bound_does_not_pull_in_a_tighter_bound_about_another_structure() {
    let compiled = bootstrap_parse_and_compile(
        r#"
#precision(0.3mm)
structure Peer {
    let r = sphere(10mm)
}
structure Sphere {
    param o : Peer = Peer()
    constraint RepresentationWithin(self, 1mm)
    constraint RepresentationWithin(o, 0.01mm)
    let r = sphere(10mm)
}
"#,
    );
    let precision = pragma_deflection(&compiled);
    let self_bound = 1e-3;
    let tessellation = tessellate_with_mock(&compiled);
    assert_sphere_surfaced(&tessellation);
    let recorded = &tessellation.deflections;
    assert!(
        recorded.contains(&self_bound),
        "Sphere is meshed at the bound it declares about itself ({self_bound:e} m); \
         requested: {recorded:?}"
    );
    assert!(
        recorded.contains(&precision),
        "Peer declares no bound, so it is meshed at #precision ({precision:e} m); \
         requested: {recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .all(|&tol| tol == self_bound || tol == precision),
        "Sphere's 0.01 mm bound is about Peer, so no realization may be meshed at it; \
         requested: {recorded:?}"
    );
}

/// `SphereProbe`'s loose bound makes `Sphere` a bound subject, so it stays
/// measured even if measurement is later limited to bounded subjects; at
/// 1000 mm the bound is Satisfied and demands no refinement.
#[test]
fn the_measured_repro_meshes_the_declaring_structure_like_its_identical_peer() {
    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!(
            "skipping the_measured_repro_meshes_the_declaring_structure_like_its_identical_peer: \
             OCCT not available"
        );
        return;
    }
    let compiled = bootstrap_parse_and_compile(
        r#"
#precision(0.1mm)
structure Peer {
    let r = sphere(10mm)
}
structure Sphere {
    param o : Peer = Peer()
    constraint RepresentationWithin(o, 1mm)
    let r = sphere(10mm)
}
structure SphereProbe {
    param subject : Sphere = Sphere()
    constraint RepresentationWithin(subject, 1000mm)
}
"#,
    );
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    );
    engine.set_capture_repr_tol(true);
    let _ = engine.tessellate_realizations(&compiled);

    let sphere = engine
        .achieved_repr_tol("Sphere#realization[0]")
        .expect("Sphere's realization must be measured");
    let peer = engine
        .achieved_repr_tol("Peer#realization[0]")
        .expect("Peer's realization must be measured");
    assert_eq!(
        sphere, peer,
        "Sphere and Peer are the same 10 mm sphere under the same #precision, so they \
         must mesh identically; Sphere's bound about Peer must not coarsen Sphere's own mesh"
    );
}
