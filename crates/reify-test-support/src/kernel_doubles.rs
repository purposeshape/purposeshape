//! Shared `GeometryKernel` test doubles: the building blocks a hand-written,
//! per-test kernel double migrates onto.

use reify_ir::{
    AttributeHistory, ExportError, ExportFormat, ExportOptions, ExportWarning, GeometryError,
    GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, Mesh, OpControl,
    QueryError, TessError, TessellatedBody, Value,
};

/// Generates a `GeometryKernel` impl for `$ty` whose four required methods
/// all refuse with their generic error variant carrying `$msg`: `execute`
/// `OperationFailed`, `query` `QueryFailed`, `export` `FormatError` and
/// `tessellate` `TessellationFailed`. Its `reset` is a no-op, and its flat
/// capability methods keep their trait defaults.
///
/// By default it serves no capability. An optional `capabilities { .. }`
/// block replaces that default `::reify_ir::no_kernel_capabilities!();`: it
/// holds the accessors the double writes by hand (`Some(self)` beside its
/// sub-trait impl) and a `no_kernel_capabilities!(..)` naming the rest.
///
/// An optional `extra { .. }` block, after any `capabilities` block, is
/// spliced into the same `impl`, so a double that adds or overrides other
/// trait methods does not repeat the four refusals. The generated bodies
/// spell every path fully qualified, so an invocation needs no imports; the
/// `capabilities` and `extra` blocks are ordinary code in the caller's scope.
///
/// ```ignore
/// struct NoEdges;
///
/// reify_test_support::impl_all_error_kernel!(NoEdges, "NoEdges refuses", capabilities {
///     fn topology_extraction(&mut self) -> Option<&mut dyn reify_ir::TopologyExtraction> {
///         Some(self)
///     }
///     reify_ir::no_kernel_capabilities!(
///         multi_body, op_history, mesh_ingest, voxelization, shape_release,
///         voxel_surfacing, volume_meshing, brep_probe, batch_query, optioned_export,
///         topology_tessellation, attribute_hook,
///     );
/// });
///
/// impl reify_ir::TopologyExtraction for NoEdges {
///     fn extract_edges(
///         &mut self,
///         _handle: reify_ir::GeometryHandleId,
///     ) -> Result<Vec<reify_ir::GeometryHandleId>, reify_ir::QueryError> {
///         Ok(Vec::new())
///     }
///     // extract_faces and extract_vertices likewise.
/// }
/// ```
#[macro_export]
macro_rules! impl_all_error_kernel {
    ($ty:ty, $msg:expr, capabilities { $($capabilities:tt)* } $(, extra { $($extra:tt)* })?) => {
        impl ::reify_ir::GeometryKernel for $ty {
            fn execute(
                &mut self,
                _op: &::reify_ir::GeometryOp,
            ) -> ::std::result::Result<::reify_ir::GeometryHandle, ::reify_ir::GeometryError> {
                ::std::result::Result::Err(::reify_ir::GeometryError::OperationFailed(
                    ($msg).into(),
                ))
            }

            fn query(
                &self,
                _query: &::reify_ir::GeometryQuery,
            ) -> ::std::result::Result<::reify_ir::Value, ::reify_ir::QueryError> {
                ::std::result::Result::Err(::reify_ir::QueryError::QueryFailed(($msg).into()))
            }

            fn export(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _format: ::reify_ir::ExportFormat,
                _writer: &mut dyn ::std::io::Write,
            ) -> ::std::result::Result<(), ::reify_ir::ExportError> {
                ::std::result::Result::Err(::reify_ir::ExportError::FormatError(($msg).into()))
            }

            fn tessellate(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _tolerance: f64,
            ) -> ::std::result::Result<::reify_ir::Mesh, ::reify_ir::TessError> {
                ::std::result::Result::Err(::reify_ir::TessError::TessellationFailed(
                    ($msg).into(),
                ))
            }

            fn reset(&mut self) {}

            $($capabilities)*

            $($($extra)*)?
        }
    };
    ($ty:ty, $msg:expr $(, extra { $($extra:tt)* })?) => {
        $crate::impl_all_error_kernel!(
            $ty,
            $msg,
            capabilities { ::reify_ir::no_kernel_capabilities!(); }
            $(, extra { $($extra)* })?
        );
    };
}

/// The capability accessors of a double that serves only
/// [`reify_ir::TopologyExtraction`], which it implements itself:
/// `topology_extraction` answers `Some(self)` and every other accessor
/// answers `None`. Invoke it inside the double's `impl GeometryKernel`, or as
/// the `capabilities { .. }` block of [`impl_all_error_kernel!`].
///
/// It is the one place that lists the other accessors for such a double, so
/// a new capability is added here rather than at each double. The generated
/// code spells every path fully qualified, so an invocation needs no imports.
///
/// ```ignore
/// struct EdgesOnly;
///
/// reify_test_support::impl_all_error_kernel!(EdgesOnly, "EdgesOnly refuses", capabilities {
///     reify_test_support::serves_topology_extraction_only!();
/// });
///
/// impl reify_ir::TopologyExtraction for EdgesOnly {
///     // extract_edges, extract_faces and extract_vertices.
/// }
/// ```
#[macro_export]
macro_rules! serves_topology_extraction_only {
    () => {
        fn topology_extraction(
            &mut self,
        ) -> ::std::option::Option<&mut dyn ::reify_ir::TopologyExtraction> {
            ::std::option::Option::Some(self)
        }

        ::reify_ir::no_kernel_capabilities!(
            multi_body,
            op_history,
            mesh_ingest,
            voxelization,
            shape_release,
            voxel_surfacing,
            volume_meshing,
            brep_probe,
            batch_query,
            optioned_export,
            topology_tessellation,
            attribute_hook
        );
    };
}

/// The message every [`AllErrorKernel`] refusal carries.
pub const ALL_ERROR_KERNEL_MESSAGE: &str = "AllErrorKernel refuses every operation (test double)";

/// A kernel that refuses every operation, each refusal naming
/// `AllErrorKernel` ([`ALL_ERROR_KERNEL_MESSAGE`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllErrorKernel;

crate::impl_all_error_kernel!(AllErrorKernel, ALL_ERROR_KERNEL_MESSAGE);

type ExecuteHook<K> =
    Box<dyn Fn(&K, &GeometryOp, Result<&GeometryHandle, &GeometryError>) + Send + Sync>;
type ExportHook<K> =
    Box<dyn Fn(&K, GeometryHandleId, ExportFormat, Result<(), &ExportError>) + Send + Sync>;
type TessellateHook<K> =
    Box<dyn Fn(&K, GeometryHandleId, f64, Result<&Mesh, &TessError>) + Send + Sync>;

/// A kernel decorator that forwards every `GeometryKernel` method to the
/// kernel it owns, and runs up to three observer hooks, one per method family
/// (execute, export, tessellate).
///
/// A hook runs after the inner call, with a reference to the inner kernel,
/// the call's arguments and the inner kernel's result; the result is then
/// returned unchanged. A hook observes and never substitutes.
///
/// It boxes the inner kernel, so it wraps a factory-built
/// `Box<dyn GeometryKernel>` as `ObservingKernel<dyn GeometryKernel>`, while
/// a concrete `K` keeps the inner kernel's type visible to the hooks.
///
/// The capability accessors hand out the inner kernel's own view, so a call
/// made through one goes straight to the inner kernel and is not observed.
pub struct ObservingKernel<K: ?Sized> {
    on_execute: Option<ExecuteHook<K>>,
    on_export: Option<ExportHook<K>>,
    on_tessellate: Option<TessellateHook<K>>,
    inner: Box<K>,
}

impl<K: GeometryKernel + ?Sized> ObservingKernel<K> {
    /// Wrap `inner`, with no hooks set.
    pub fn new(inner: Box<K>) -> Self {
        Self {
            on_execute: None,
            on_export: None,
            on_tessellate: None,
            inner,
        }
    }

    /// Observe `execute`, `execute_with_history` and
    /// `execute_with_history_controlled`, with the op and the
    /// inner kernel's handle or error.
    ///
    /// # Panics
    ///
    /// If an `on_execute` hook is already set.
    pub fn on_execute(
        mut self,
        hook: impl Fn(&K, &GeometryOp, Result<&GeometryHandle, &GeometryError>) + Send + Sync + 'static,
    ) -> Self {
        let hook: ExecuteHook<K> = Box::new(hook);
        set_once(&mut self.on_execute, "on_execute", hook);
        self
    }

    /// Observe `export` and `export_with_options`, with the handle, the
    /// format and whether the inner kernel's export succeeded.
    ///
    /// # Panics
    ///
    /// If an `on_export` hook is already set.
    pub fn on_export(
        mut self,
        hook: impl Fn(&K, GeometryHandleId, ExportFormat, Result<(), &ExportError>)
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let hook: ExportHook<K> = Box::new(hook);
        set_once(&mut self.on_export, "on_export", hook);
        self
    }

    /// Observe `tessellate`, with the handle, the tolerance and the inner
    /// kernel's mesh or error.
    ///
    /// # Panics
    ///
    /// If an `on_tessellate` hook is already set.
    pub fn on_tessellate(
        mut self,
        hook: impl Fn(&K, GeometryHandleId, f64, Result<&Mesh, &TessError>) + Send + Sync + 'static,
    ) -> Self {
        let hook: TessellateHook<K> = Box::new(hook);
        set_once(&mut self.on_tessellate, "on_tessellate", hook);
        self
    }

    fn observe_execute(&self, op: &GeometryOp, result: Result<&GeometryHandle, &GeometryError>) {
        if let Some(hook) = &self.on_execute {
            hook(&self.inner, op, result);
        }
    }

    fn observe_export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        result: Result<(), &ExportError>,
    ) {
        if let Some(hook) = &self.on_export {
            hook(&self.inner, handle, format, result);
        }
    }

    fn observe_tessellate(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
        result: Result<&Mesh, &TessError>,
    ) {
        if let Some(hook) = &self.on_tessellate {
            hook(&self.inner, handle, tolerance, result);
        }
    }
}

/// Fill a hook slot, refusing to replace a hook already set: a silently
/// dropped hook would leave a test reading a log nothing writes to.
fn set_once<H>(slot: &mut Option<H>, name: &str, hook: H) {
    assert!(
        slot.is_none(),
        "ObservingKernel: {name} hook is already set"
    );
    *slot = Some(hook);
}

impl<K: GeometryKernel + ?Sized> GeometryKernel for ObservingKernel<K> {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        let result = self.inner.execute(op);
        self.observe_execute(op, result.as_ref());
        result
    }

    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        let result = self.inner.execute_with_history(op);
        self.observe_execute(op, result.as_ref().map(|(handle, _)| handle));
        result
    }

    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        let result = self.inner.execute_with_history_controlled(op, control);
        self.observe_execute(op, result.as_ref().map(|(handle, _)| handle));
        result
    }

    fn reset(&mut self) {
        self.inner.reset()
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        self.inner.release(handle)
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.inner.query(query)
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        self.inner.query_many(queries)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        let result = self.inner.export(handle, format, writer);
        self.observe_export(handle, format, result.as_ref().map(|_| ()));
        result
    }

    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        let result = self
            .inner
            .export_with_options(handle, format, options, writer);
        self.observe_export(handle, format, result.as_ref().map(|_| ()));
        result
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        let result = self.inner.tessellate(handle, tolerance);
        self.observe_tessellate(handle, tolerance, result.as_ref());
        result
    }

    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        self.inner.tessellate_with_topology(handle, tolerance)
    }

    fn measure_mesh_deviation(&self, handle: GeometryHandleId, mesh: &Mesh) -> Option<f64> {
        self.inner.measure_mesh_deviation(handle, mesh)
    }

    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        self.inner.closest_point_on_shape(handle, point)
    }

    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        self.inner.vertex_point(handle)
    }

    reify_ir::forward_kernel_capabilities!(inner);
}
