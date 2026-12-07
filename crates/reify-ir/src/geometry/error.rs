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
    /// A kernel-emitted [`Mesh`] failed [`Mesh::validate`]'s producer
    /// obligations (INV-GEO-1). Kernel-aware wiring sites obtain this from
    /// the kernel-agnostic [`MeshContractViolation`] via
    /// [`GeometryError::from_mesh_violation`].
    ///
    /// [`Mesh`]: crate::geometry::Mesh
    /// [`Mesh::validate`]: crate::geometry::Mesh::validate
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
    /// handle is known. Produced by `ShapeStore::get` (S11 λ2 #9306).
    CorruptHandle(GeometryHandleId),
    /// The kernel rejected its input: a kernel-side contract was violated.
    ContractViolation {
        /// What was violated, as user text.
        detail: String,
    },
    /// A kernel operation failed natively. Produced by the FFI fault decoder
    /// and the kernel actor (S11 λ1 #9304, λ2 #9306).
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
            GeometryError::CorruptHandle(id) => {
                write!(
                    f,
                    "corrupt geometry handle: {id:?} (null or empty topology)"
                )
            }
            GeometryError::ContractViolation { detail } => {
                write!(f, "geometry kernel rejected its input: {detail}")
            }
            GeometryError::KernelFailure { op: _, detail } => {
                write!(f, "geometry kernel operation failed: {detail}")
            }
        }
    }
}

impl std::error::Error for GeometryError {}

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
        match self {
            ExportError::InvalidHandle(id) => write!(f, "invalid handle for export: {:?}", id),
            ExportError::IoError(msg) => write!(f, "export I/O error: {}", msg),
            ExportError::FormatError(msg) => write!(f, "export format error: {}", msg),
            ExportError::CorruptHandle(id) => write!(
                f,
                "corrupt handle for export: {id:?} (null or empty topology)"
            ),
            ExportError::ContractViolation { detail } => {
                write!(f, "geometry kernel rejected its input for export: {detail}")
            }
            ExportError::KernelFailure { op: _, detail } => {
                write!(f, "geometry kernel failed during export: {detail}")
            }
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
        match self {
            TessError::InvalidHandle(id) => write!(f, "invalid handle for tessellation: {:?}", id),
            TessError::TessellationFailed(msg) => write!(f, "tessellation failed: {}", msg),
            TessError::CorruptHandle(id) => write!(
                f,
                "corrupt handle for tessellation: {id:?} (null or empty topology)"
            ),
            TessError::ContractViolation { detail } => write!(
                f,
                "geometry kernel rejected its input for tessellation: {detail}"
            ),
            TessError::KernelFailure { op: _, detail } => {
                write!(f, "geometry kernel failed during tessellation: {detail}")
            }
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
        match self {
            QueryError::InvalidHandle(id) => write!(f, "invalid handle for query: {:?}", id),
            QueryError::QueryFailed(msg) => write!(f, "geometry query failed: {}", msg),
            QueryError::NonFiniteParameter { u, v } => write!(
                f,
                "geometry query received non-finite parameter: u={u}, v={v}"
            ),
            QueryError::CorruptHandle(id) => write!(
                f,
                "corrupt handle for query: {id:?} (null or empty topology)"
            ),
            QueryError::ContractViolation { detail } => {
                write!(f, "geometry kernel rejected its input for query: {detail}")
            }
            QueryError::KernelFailure { op: _, detail } => {
                write!(f, "geometry kernel failed during query: {detail}")
            }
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
