//! Which `RepresentationWithin` bound sets a structure's tessellation
//! deflection (task 6189).
//!
//! A bound drives structure T's realization budget only when T declares it
//! about ITSELF (`RepresentationWithin(self, B)`, or any subject typed T). A
//! bound about another structure is an assertion only: it must leave T meshed
//! at its `#precision`. The rule is recorded in
//! `docs/prds/v0_2/per-purpose-tolerance.md` ("Resolved design decisions").
//!
//! Cases A–C read the deflection the engine asks the kernel for, through the
//! public `tessellate_realizations` seam, so they need no geometry backend.
//! Case D measures the user-visible consequence on a real OCCT mesh.

use reify_test_support::{MockConstraintChecker, MockGeometryKernel, parse_and_compile};

/// Every deflection `tessellate_realizations` requested from a mock kernel,
/// plus the engine afterwards (for cache inspection).
fn requested_deflections(
    compiled: &reify_compiler::CompiledModule,
) -> (Vec<f64>, reify_eval::Engine) {
    let kernel = MockGeometryKernel::new();
    let recorder = kernel.tessellate_tolerances_ref();
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        Some(Box::new(kernel)),
    );
    let _ = engine.eval(compiled);
    let _ = engine.tessellate_realizations(compiled);
    let recorded = recorder.lock().unwrap().clone();
    assert!(
        !recorded.is_empty(),
        "the module owns geometry, so at least one realization must be tessellated"
    );
    (recorded, engine)
}

fn pragma_deflection(compiled: &reify_compiler::CompiledModule) -> f64 {
    compiled
        .default_tolerance
        .expect("the fixture declares #precision, so the module carries a default tolerance")
}

#[test]
fn a_bound_about_another_structure_does_not_override_the_declaring_structures_precision() {
    let compiled = parse_and_compile(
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
    let (recorded, _) = requested_deflections(&compiled);
    assert!(
        recorded.iter().all(|&tol| tol == precision),
        "Sphere's bound is about Peer, so no realization may be meshed at anything \
         but the module's #precision ({precision:e} m); requested: {recorded:?}"
    );
}

#[test]
fn a_bound_about_the_declaring_structure_itself_still_drives_its_deflection() {
    let compiled = parse_and_compile(
        r#"
#precision(0.3mm)
structure Sphere {
    constraint RepresentationWithin(self, 1mm)
    let r = sphere(10mm)
}
"#,
    );
    let (recorded, engine) = requested_deflections(&compiled);
    assert!(
        recorded.iter().all(|&tol| tol == 1e-3),
        "a bound Sphere declares about itself sets its deflection to the bound (1e-3 m); \
         requested: {recorded:?}"
    );
    assert!(
        !engine.realization_cache().is_empty(),
        "a self bound is a tolerance contract, so the terminal realization is cached"
    );
}

#[test]
fn a_sibling_checkers_bound_does_not_drive_its_subjects_deflection() {
    let compiled = parse_and_compile(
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
    let (recorded, _) = requested_deflections(&compiled);
    assert!(
        recorded.iter().all(|&tol| tol == precision),
        "a checker's bound is an assertion about its subject, not a mesh demand: Sphere \
         stays at #precision ({precision:e} m); requested: {recorded:?}"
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
    let compiled = parse_and_compile(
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
