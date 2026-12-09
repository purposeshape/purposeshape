//! The INV-GEO-4 `GeometryKernel` contract core, instantiated against `GmshKernel`.
//! Meshing-service ε #8288 deletes this file together with gmsh's `GeometryKernel` impl (PRD L17).

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_gmsh::GmshKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);

reify_test_support::assert_kernel_contract!(unsupported("Gmsh"); reify_kernel_gmsh::GmshKernel::new);
