//! The geometry error types and their conversions.

use std::fmt;

use super::boundary_topology::TopologyBuildError;
use super::mesh::{MeshContractViolation, MeshInvariant, MeshViolationCounts, MeshWitness};
use crate::geometry_id::GeometryHandleId;

/// Errors from geometry operations.
#[derive(Debug, Clone)]
pub enum GeometryError {
    /// Reference to a handle that doesn't exist.
    InvalidReference(GeometryHandleId),
    /// Operation failed (e.g., zero-dimension primitive).
    OperationFailed(String),
    /// Kernel initialization error.
    InitFailed(String),
    /// A kernel-emitted [`Mesh`] failed [`Mesh::check_mesh_contract`]'s producer
    /// obligations (INV-GEO-1). Kernel-aware wiring sites obtain this from
    /// the kernel-agnostic [`MeshContractViolation`] via
    /// [`GeometryError::from_mesh_violation`].
    ///
    /// [`Mesh`]: crate::geometry::Mesh
    /// [`Mesh::check_mesh_contract`]: crate::geometry::Mesh::check_mesh_contract
    MeshContractViolation {
        /// Name of the kernel that produced the offending mesh (e.g.
        /// `"occt"`, `"manifold"`).
        kernel: &'static str,
        /// The first obligation that failed.
        invariant: MeshInvariant,
        /// Per-category offender counts.
        counts: MeshViolationCounts,
        /// One concrete offender illustrating `invariant`.
        witness: MeshWitness,
    },
    /// A kernel could not build a valid
    /// [`TessellatedBody`]: its
    /// triangulations could not be welded, or the welded value violated the
    /// topology side-channel contract. `reify-ir` cannot know which kernel
    /// built the value, so the kernel-aware wiring site attaches the kernel
    /// name.
    ///
    /// [`TessellatedBody`]: crate::geometry::boundary_topology::TessellatedBody
    TopologyBuildFailed {
        /// Name of the kernel that built the offending body (e.g. `"occt"`).
        kernel: &'static str,
        /// What failed, naming the offending ordinals.
        error: TopologyBuildError,
    },
    /// A resident handle whose stored shape is null or wraps empty topology.
    /// Unlike [`InvalidReference`](GeometryError::InvalidReference), the
    /// handle is known. `ShapeStore::get` returns this once #9306 lands.
    CorruptHandle(GeometryHandleId),
    /// A geometry-kernel contract was violated, in either direction: the
    /// kernel refused its input, or it returned a value outside its contract
    /// (e.g. an unrecognised shape kind). The FFI fault decoder produces this
    /// for an `FfiFault` of kind `Contract` once #9304 lands. Not to be
    /// confused with
    /// [`MeshContractViolation`](GeometryError::MeshContractViolation), where
    /// a kernel-emitted mesh breaks reify's own mesh contract.
    ContractViolation {
        /// What was violated, as user text.
        detail: String,
    },
    /// A kernel operation failed natively. The FFI fault decoder (#9304) and
    /// the kernel actor (#9306) produce this once they land.
    KernelFailure {
        /// The kernel-side operation name (e.g. the OCCT FFI symbol), decoded
        /// at runtime. Kept for debugging only: Display never shows it, and
        /// DSL-op attribution is #5895's.
        op: String,
        /// What failed, as user text.
        detail: String,
    },
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeometryError::InvalidReference(id) => {
                write!(f, "invalid geometry handle: {:?}", id)
            }
            GeometryError::OperationFailed(msg) => {
                write!(f, "geometry operation failed: {}", msg)
            }
            GeometryError::InitFailed(msg) => {
                write!(f, "geometry kernel init failed: {}", msg)
            }
            GeometryError::MeshContractViolation {
                kernel,
                invariant,
                counts,
                witness,
            } => {
                write!(
                    f,
                    "kernel '{kernel}' emitted a mesh violating the mesh contract: \
                     {invariant:?} ({counts:?}, witness: {witness:?})"
                )
            }
            GeometryError::TopologyBuildFailed { kernel, error } => write!(
                f,
                "kernel '{kernel}' could not build a tessellated body satisfying the \
                 topology side-channel contract: {error}"
            ),
            GeometryError::CorruptHandle(id) => write_corrupt_handle(f, "", *id),
            GeometryError::ContractViolation { detail } => write_contract_violation(f, "", detail),
            GeometryError::KernelFailure { op: _, detail } => write_kernel_failure(f, "", detail),
        }
    }
}

impl std::error::Error for GeometryError {}

// The user text of the three kernel-fault classes, shared by `GeometryError`
// and the error types its `From` impls target. `site` names where the fault
// surfaced (e.g. `" during query"`), or is empty. `KernelFailure`'s `op` is
// not a parameter, so no Display can show it.

fn write_corrupt_handle(
    f: &mut fmt::Formatter<'_>,
    site: &str,
    id: GeometryHandleId,
) -> fmt::Result {
    write!(
        f,
        "corrupt geometry handle{site}: {id:?} (null or empty topology)"
    )
}

fn write_contract_violation(f: &mut fmt::Formatter<'_>, site: &str, detail: &str) -> fmt::Result {
    write!(f, "geometry kernel contract violated{site}: {detail}")
}

fn write_kernel_failure(f: &mut fmt::Formatter<'_>, site: &str, detail: &str) -> fmt::Result {
    write!(f, "geometry kernel operation failed{site}: {detail}")
}

impl GeometryError {
    /// Attach the producing kernel's name to a kernel-agnostic
    /// [`MeshContractViolation`], for the kernel-aware wiring sites (e.g. the
    /// OCCT/Manifold ingest paths) that know which kernel produced the
    /// offending mesh.
    pub fn from_mesh_violation(
        kernel: &'static str,
        violation: MeshContractViolation,
    ) -> GeometryError {
        GeometryError::MeshContractViolation {
            kernel,
            invariant: violation.invariant,
            counts: violation.counts,
            witness: violation.witness,
        }
    }
}

/// Errors from export operations.
#[derive(Debug, Clone)]
pub enum ExportError {
    InvalidHandle(GeometryHandleId),
    IoError(String),
    FormatError(String),
    /// See [`GeometryError::CorruptHandle`].
    CorruptHandle(GeometryHandleId),
    /// See [`GeometryError::ContractViolation`].
    ContractViolation {
        detail: String,
    },
    /// See [`GeometryError::KernelFailure`]: Display never shows `op`.
    KernelFailure {
        op: String,
        detail: String,
    },
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SITE: &str = " during export";
        match self {
            ExportError::InvalidHandle(id) => write!(f, "invalid handle for export: {:?}", id),
            ExportError::IoError(msg) => write!(f, "export I/O error: {}", msg),
            ExportError::FormatError(msg) => write!(f, "export format error: {}", msg),
            ExportError::CorruptHandle(id) => write_corrupt_handle(f, SITE, *id),
            ExportError::ContractViolation { detail } => write_contract_violation(f, SITE, detail),
            ExportError::KernelFailure { op: _, detail } => write_kernel_failure(f, SITE, detail),
        }
    }
}

impl std::error::Error for ExportError {}

/// Errors from tessellation.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum TessError {
    InvalidHandle(GeometryHandleId),
    TessellationFailed(String),
    /// See [`GeometryError::CorruptHandle`].
    CorruptHandle(GeometryHandleId),
    /// See [`GeometryError::ContractViolation`].
    ContractViolation {
        detail: String,
    },
    /// See [`GeometryError::KernelFailure`]: Display never shows `op`.
    KernelFailure {
        op: String,
        detail: String,
    },
}

impl fmt::Display for TessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SITE: &str = " during tessellation";
        match self {
            TessError::InvalidHandle(id) => write!(f, "invalid handle for tessellation: {:?}", id),
            TessError::TessellationFailed(msg) => write!(f, "tessellation failed: {}", msg),
            TessError::CorruptHandle(id) => write_corrupt_handle(f, SITE, *id),
            TessError::ContractViolation { detail } => write_contract_violation(f, SITE, detail),
            TessError::KernelFailure { op: _, detail } => write_kernel_failure(f, SITE, detail),
        }
    }
}

impl std::error::Error for TessError {}

/// Errors from geometry queries.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum QueryError {
    InvalidHandle(GeometryHandleId),
    QueryFailed(String),
    /// A surface-differential query received a non-finite parametric input.
    ///
    /// Emitted by FFI guards (`OcctKernel::surface_normal_at`,
    /// `OcctKernel::curvature_at`) when `u` or `v` is NaN or ±Infinity.
    /// The variant echoes back the bad inputs so callers can surface
    /// structured diagnostics without parsing message strings.
    NonFiniteParameter {
        u: f64,
        v: f64,
    },
    /// See [`GeometryError::CorruptHandle`].
    CorruptHandle(GeometryHandleId),
    /// See [`GeometryError::ContractViolation`].
    ContractViolation {
        detail: String,
    },
    /// See [`GeometryError::KernelFailure`]: Display never shows `op`.
    KernelFailure {
        op: String,
        detail: String,
    },
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SITE: &str = " during query";
        match self {
            QueryError::InvalidHandle(id) => write!(f, "invalid handle for query: {:?}", id),
            QueryError::QueryFailed(msg) => write!(f, "geometry query failed: {}", msg),
            QueryError::NonFiniteParameter { u, v } => write!(
                f,
                "geometry query received non-finite parameter: u={u}, v={v}"
            ),
            QueryError::CorruptHandle(id) => write_corrupt_handle(f, SITE, *id),
            QueryError::ContractViolation { detail } => write_contract_violation(f, SITE, detail),
            QueryError::KernelFailure { op: _, detail } => write_kernel_failure(f, SITE, detail),
        }
    }
}

impl std::error::Error for QueryError {}

// An unknown handle (`InvalidReference`) becomes the target's `InvalidHandle`;
// `CorruptHandle`, `ContractViolation` and `KernelFailure` keep their class in
// the namesake variant; every other `GeometryError` becomes the target's
// failure variant carrying its cause.
impl GeometryError {
    fn into_failure_text(self) -> String {
        match self {
            GeometryError::OperationFailed(msg) => msg,
            other => other.to_string(),
        }
    }
}

impl From<GeometryError> for QueryError {
    fn from(e: GeometryError) -> Self {
        match e {
            GeometryError::InvalidReference(id) => QueryError::InvalidHandle(id),
            GeometryError::CorruptHandle(id) => QueryError::CorruptHandle(id),
            GeometryError::ContractViolation { detail } => QueryError::ContractViolation { detail },
            GeometryError::KernelFailure { op, detail } => QueryError::KernelFailure { op, detail },
            other => QueryError::QueryFailed(other.into_failure_text()),
        }
    }
}

impl From<GeometryError> for ExportError {
    fn from(e: GeometryError) -> Self {
        match e {
            GeometryError::InvalidReference(id) => ExportError::InvalidHandle(id),
            GeometryError::CorruptHandle(id) => ExportError::CorruptHandle(id),
            GeometryError::ContractViolation { detail } => {
                ExportError::ContractViolation { detail }
            }
            GeometryError::KernelFailure { op, detail } => {
                ExportError::KernelFailure { op, detail }
            }
            other => ExportError::FormatError(other.into_failure_text()),
        }
    }
}

impl From<GeometryError> for TessError {
    fn from(e: GeometryError) -> Self {
        match e {
            GeometryError::InvalidReference(id) => TessError::InvalidHandle(id),
            GeometryError::CorruptHandle(id) => TessError::CorruptHandle(id),
            GeometryError::ContractViolation { detail } => TessError::ContractViolation { detail },
            GeometryError::KernelFailure { op, detail } => TessError::KernelFailure { op, detail },
            other => TessError::TessellationFailed(other.into_failure_text()),
        }
    }
}

#[cfg(test)]
mod tests;
