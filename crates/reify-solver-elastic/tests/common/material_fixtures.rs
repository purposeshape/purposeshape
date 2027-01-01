//! The material shared by this crate's constitutive-law and anisotropic-assembly
//! test binaries.
//!
//! Not a test binary: a consumer includes it with
//! `#[path = "common/material_fixtures.rs"] mod material_fixtures;`.

use reify_solver_elastic::OrthotropicMaterial;

/// CFRP-like orthotropic constants: stiff along axis 1, `E2 = E3`.
pub fn cfrp_orthotropic() -> OrthotropicMaterial {
    OrthotropicMaterial {
        e1: 140e9,
        e2: 10e9,
        e3: 10e9,
        g12: 5e9,
        g13: 5e9,
        g23: 3.5e9,
        nu12: 0.3,
        nu13: 0.3,
        nu23: 0.5,
    }
}
