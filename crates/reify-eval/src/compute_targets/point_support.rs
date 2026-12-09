//! Coordinate-addressed support targets (task 7189): the decoded
//! `PointSupport` and its resolution to FE nodes on whichever mesh drives a
//! static or modal solve. Pure and kernel-less, so both solve paths share one
//! definition. Semantics and limits: docs/notes/fea-point-supports.md.

use reify_core::SourceSpan;

/// One decoded `PointSupport` (coordinate-target-fea C2): the SI point `at`,
/// the SI patch `radius` (finite, non-negative), and the construction-site
/// span its diagnostics point at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PointTarget {
    pub at: [f64; 3],
    pub radius: f64,
    pub span: Option<SourceSpan>,
}
