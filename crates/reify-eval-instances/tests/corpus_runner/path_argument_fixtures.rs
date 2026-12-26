//! Sources the path-argument scenarios (path_argument_scenarios.rs) and the
//! identity comparison's own tests (identity_check.rs) both load. This
//! module holds no test, so neither test file imports from the other.

/// Scenario P1's source (docs/prds/solve-on-the-core.md section 5.1):
/// `Holder`'s `m` has one writer and the same own arguments under `Given`
/// and `Bare`, and differs only by the path argument `Given` writes for it.
pub const P1: &str = "structure def LeafW { param w : Length = 3mm }\n\
                      structure def Mid { sub leaf : LeafW }\n\
                      structure def Holder { sub m : Mid }\n\
                      structure def Given { sub h : Holder { m.leaf.w = 4mm } }\n\
                      structure def Bare { sub h : Holder }\n\
                      structure def Root { sub a : Given  sub b : Given  sub c : Bare }\n";
