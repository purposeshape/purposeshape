//! The sub-shape extraction answers a mock kernel serves through `reify_ir::TopologyExtraction`.

use std::collections::HashMap;

use reify_ir::{BRepKind, GeometryHandleId, QueryError};

use super::handle_ledger::HandleLedger;

/// The extract answer the mock kernel's `with_topology_extractor` builder
/// sets: called with the [`BRepKind`] of the sub-shapes asked for (`Edge`,
/// `Face` or `Vertex`) and the parent handle.
pub(super) type TopologyExtractor =
    dyn Fn(BRepKind, GeometryHandleId) -> Result<Vec<GeometryHandleId>, QueryError> + Send + Sync;

/// The keyed extraction fixtures and the optional extractor that overrides
/// them. The owning kernel hands in its [`HandleLedger`] on each call.
#[derive(Default)]
pub(super) struct TopologyFixtures {
    /// Per-(kind, parent) extraction results; `Ok(vec)` or `Err(e)`.
    keyed: HashMap<(BRepKind, GeometryHandleId), Result<Vec<GeometryHandleId>, QueryError>>,
    /// The answer to every extract call on a live handle; it takes
    /// precedence over the keyed fixtures.
    extractor: Option<Box<TopologyExtractor>>,
}

impl TopologyFixtures {
    /// Record an `extract_*` result of `kind` for `parent`, seeding `parent`
    /// and, on `Ok`, every child it lists.
    pub(super) fn seed(
        &mut self,
        handles: &mut HandleLedger,
        kind: BRepKind,
        parent: GeometryHandleId,
        result: Result<Vec<GeometryHandleId>, QueryError>,
    ) {
        handles.seed(std::iter::once(parent).chain(result.iter().flatten().copied()));
        self.keyed.insert((kind, parent), result);
    }

    /// Answer every later extract call on a live handle with `extractor`.
    pub(super) fn set_extractor(&mut self, extractor: Box<TopologyExtractor>) {
        self.extractor = Some(extractor);
    }

    /// One extract call: the liveness check, then the extractor if one is
    /// set, else the keyed fixture for `kind`.
    pub(super) fn extract(
        &self,
        handles: &HandleLedger,
        kind: BRepKind,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        handles.check(handle)?;
        if let Some(extractor) = &self.extractor {
            return extractor(kind, handle);
        }
        match self.keyed.get(&(kind, handle)) {
            Some(result) => result.clone(),
            None => Err(QueryError::QueryFailed(format!(
                "no topology extraction fixture for {:?}",
                handle
            ))),
        }
    }
}
