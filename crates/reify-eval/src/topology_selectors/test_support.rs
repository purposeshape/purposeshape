//! Test doubles shared by the `topology_selectors` unit tests and the
//! `selector_resolve` unit tests (selector-resolution-factoring α, task 8747).
//!
//! Moved, never copied: the `bespoke-kernel-double-eval` adoption-ratchet row
//! counts every hand-written `GeometryKernel` impl in reify-eval, so a second
//! copy of `CountingKernel` would raise it above its ceiling.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel,
    GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value,
};

/// In-test `GeometryKernel` that records `query` and `query_many`
/// invocation counts so we can prove the migrated selectors batch
/// their kernel reads via `query_many` (one call) instead of looping
/// over per-element `query` (N calls).
///
/// Configure with:
///   * `edges` / `faces`: handle ids returned by `extract_edges` /
///     `extract_faces`.
///   * `responses`: map from sub-shape handle id to the `Value` the
///     kernel should reply with for any query against that id
///     (regardless of query variant — every selector uses exactly
///     one `GeometryQuery` kind, so a single `Value` per id is
///     unambiguous).
///
/// `query_many`'s override looks up `Value`s directly from
/// `responses` rather than calling `self.query()` per element —
/// this lets each test assert `query_calls == 0` after a successful
/// batched selector run, which would be impossible if the override
/// fell back to per-element `query`.
pub(crate) struct CountingKernel {
    query_calls: AtomicUsize,
    query_many_calls: AtomicUsize,
    edges: Vec<GeometryHandleId>,
    faces: Vec<GeometryHandleId>,
    /// Vertex handles returned by `extract_vertices` (task 4368).
    vertices: Vec<GeometryHandleId>,
    responses: HashMap<GeometryHandleId, Value>,
    /// Mesh returned by `tessellate`. Defaults to an empty mesh
    /// (no vertices, no indices, no normals) so existing per-face tests
    /// are unaffected — the curved conservative-bound fold is a no-op
    /// when `normals` is `None` or the mesh is empty.
    mesh: Mesh,
    /// When `true`, `tessellate` returns `Err(TessellationFailed)` instead
    /// of `Ok(mesh)`. Use in tests that verify the tessellate-error-is-no-op
    /// path.
    fail_tessellate: bool,
    /// Invocation counters for the bulk sub-shape extractors (task 4536).
    /// A `ByRole` leaf resolves purely from the `TopologyAttributeTable`,
    /// so its resolve test asserts both stay zero (no kernel extraction).
    extract_faces_calls: AtomicUsize,
    extract_edges_calls: AtomicUsize,
    /// Invocation counter for `extract_vertices` (task 4368).
    extract_vertices_calls: AtomicUsize,
}

impl CountingKernel {
    pub(crate) fn new() -> Self {
        CountingKernel {
            query_calls: AtomicUsize::new(0),
            query_many_calls: AtomicUsize::new(0),
            edges: Vec::new(),
            faces: Vec::new(),
            vertices: Vec::new(),
            responses: HashMap::new(),
            mesh: Mesh {
                vertices: vec![],
                indices: vec![],
                normals: None,
            },
            fail_tessellate: false,
            extract_faces_calls: AtomicUsize::new(0),
            extract_edges_calls: AtomicUsize::new(0),
            extract_vertices_calls: AtomicUsize::new(0),
        }
    }

    pub(crate) fn with_edges(mut self, edges: Vec<GeometryHandleId>) -> Self {
        self.edges = edges;
        self
    }

    pub(crate) fn with_faces(mut self, faces: Vec<GeometryHandleId>) -> Self {
        self.faces = faces;
        self
    }

    pub(crate) fn with_vertices(mut self, vertices: Vec<GeometryHandleId>) -> Self {
        self.vertices = vertices;
        self
    }

    pub(crate) fn with_response(mut self, id: GeometryHandleId, value: Value) -> Self {
        self.responses.insert(id, value);
        self
    }

    /// Stage a `Mesh` to be returned by `tessellate`. Use in
    /// curved-conservative-bound tests (step-5, step-7) to inject vertex
    /// normals without touching the BRep-face response map.
    pub(crate) fn with_mesh(mut self, mesh: Mesh) -> Self {
        self.mesh = mesh;
        self
    }

    /// Make `tessellate` return `Err(TessellationFailed)`. Use to verify
    /// that a tessellate failure is a no-op for both DFM selectors.
    pub(crate) fn with_fail_tessellate(mut self) -> Self {
        self.fail_tessellate = true;
        self
    }

    pub(crate) fn query_calls(&self) -> usize {
        self.query_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn query_many_calls(&self) -> usize {
        self.query_many_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn extract_faces_calls(&self) -> usize {
        self.extract_faces_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn extract_edges_calls(&self) -> usize {
        self.extract_edges_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn extract_vertices_calls(&self) -> usize {
        self.extract_vertices_calls.load(Ordering::SeqCst)
    }

    /// Look up the staged response for `query`, returning a clone or an
    /// `InvalidHandle` error if no response was staged for the queried
    /// handle id. Centralizes the dispatch shared by `query` and
    /// `query_many`.
    fn lookup(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        let id = match query {
            GeometryQuery::EdgeLength(id)
            | GeometryQuery::EdgeTangent(id)
            | GeometryQuery::FaceNormal(id)
            | GeometryQuery::SurfaceArea(id)
            // Selectors filter on the conservative box (PRD §11 Q7);
            // `BoundingBox` is left unanswered so a selector reading the
            // tight box fails here.
            | GeometryQuery::ConservativeBoundingBox(id)
            // Task 3523: v2 leaf-predicate query variants — Centroid
            // (extremal_by_centroid), FaceSurfaceKind (faces_by_surface_kind),
            // EdgeCurveKind (edges_by_curve_kind). Each carries a single
            // sub-shape id, so they join the existing single-id chain.
            | GeometryQuery::Centroid(id)
            | GeometryQuery::FaceSurfaceKind(id)
            | GeometryQuery::EdgeCurveKind(id) => *id,
            other => {
                return Err(QueryError::QueryFailed(format!(
                    "CountingKernel: unsupported query variant {:?}",
                    other
                )));
            }
        };
        self.responses
            .get(&id)
            .cloned()
            .ok_or(QueryError::InvalidHandle(id))
    }
}

impl GeometryKernel for CountingKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        unimplemented!("CountingKernel does not implement execute") // ptodo:allow exhaustiveness/stub arm - not tracked debt
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.query_calls.fetch_add(1, Ordering::SeqCst);
        self.lookup(query)
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        self.query_many_calls.fetch_add(1, Ordering::SeqCst);
        // Look up directly from the staged responses so per-element
        // `query` is *not* called — the assertion `query_calls == 0`
        // proves the migrated selector relies on the batched path.
        queries.iter().map(|q| self.lookup(q)).collect()
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        unimplemented!("CountingKernel does not implement export") // ptodo:allow exhaustiveness/stub arm - not tracked debt
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        if self.fail_tessellate {
            return Err(TessError::TessellationFailed(
                "CountingKernel: tessellate stubbed to fail".into(),
            ));
        }
        Ok(self.mesh.clone())
    }

    fn reset(&mut self) {}

    reify_test_support::serves_topology_extraction_only!();
}

impl reify_ir::TopologyExtraction for CountingKernel {
    fn extract_edges(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_edges_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.edges.clone())
    }

    fn extract_faces(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_faces_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.faces.clone())
    }

    fn extract_vertices(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_vertices_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.vertices.clone())
    }
}

/// Compile-time witness: `CountingKernel` must satisfy the `Send + Sync`
/// supertrait bound that `GeometryKernel` requires of its impls.
const _: fn() = || {
    fn must_be_send_sync<T: Send + Sync>() {}
    must_be_send_sync::<CountingKernel>();
};

/// Unwrap a `QueryError::QueryFailed` message, failing on any other shape.
pub(crate) fn query_failed_text<T: std::fmt::Debug>(r: Result<T, QueryError>) -> String {
    match r {
        Err(QueryError::QueryFailed(msg)) => msg,
        other => panic!("expected Err(QueryFailed), got {other:?}"),
    }
}
