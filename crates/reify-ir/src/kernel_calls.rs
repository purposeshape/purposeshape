//! Free functions that call a capability of a [`GeometryKernel`](crate::GeometryKernel)
//! through its accessor and own the one error each call returns when the
//! kernel does not serve that capability (PRD
//! `docs/prds/v0_6/kernel-interface-typed-seam.md`, L2).

#[cfg(test)]
mod tests;
