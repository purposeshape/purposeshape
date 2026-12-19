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
    /// See [`KernelFault::CorruptHandle`].
    CorruptHandle(GeometryHandleId),
    /// See [`KernelFault::ContractViolation`].
    ContractViolation { detail: String },
    /// See [`KernelFault::KernelFailure`]: Display never shows `op`.
    KernelFailure { op: String, detail: String },
    /// The operation was cancelled through its
    /// [`OpControl`](crate::OpControl). Not a failure: callers must not cache
    /// it or report it as a diagnostic.
    Cancelled,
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
            GeometryError::Cancelled => write!(f, "geometry operation cancelled"),
        }
    }
}

impl std::error::Error for GeometryError {}

// `KernelFault`'s user text, shared with `GeometryError`'s namesake flat
// arms. `site` names where the fault surfaced (e.g. `" during query"`), or is
// empty. `KernelFailure`'s `op` is not a parameter, so no Display can show it.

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

/// The kernel-fault class: a fault the geometry kernel itself raised, as
/// opposed to a reify-side failure. `GeometryError` keeps these three as flat
/// namesake variants (see its `From<KernelFault>` and
/// `KernelFault::try_from`); the query, export and tessellation errors carry
/// one as their `Kernel` variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelFault {
    /// A resident handle whose stored shape is null or wraps empty topology.
    /// Unlike [`InvalidReference`](GeometryError::InvalidReference), the
    /// handle is known. The OCCT kernel's `ShapeStore::get` returns this.
    CorruptHandle(GeometryHandleId),
    /// A geometry-kernel contract was violated, in either direction: the
    /// kernel refused its input, or it returned a value outside its contract
    /// (e.g. an unrecognised shape kind). The OCCT kernel's `From<FfiFault>`
    /// maps a fault of kind `Contract` here, and its Rust-side line-segment and
    /// NURBS input guards raise it directly. Not to be confused with
    /// [`MeshContractViolation`](GeometryError::MeshContractViolation), where
    /// a kernel-emitted mesh breaks reify's own mesh contract.
    ContractViolation {
        /// What was violated, as user text.
        detail: String,
    },
    /// A kernel operation failed natively. The OCCT kernel's `From<FfiFault>`
    /// and its kernel actor produce this.
    KernelFailure {
        /// The kernel-side operation name (e.g. the OCCT FFI symbol), decoded
        /// at runtime. Kept for debugging only: Display never shows it, and
        /// DSL-op attribution is #5895's.
        op: String,
        /// What failed, as user text.
        detail: String,
    },
}

impl From<KernelFault> for GeometryError {
    fn from(fault: KernelFault) -> Self {
        match fault {
            KernelFault::CorruptHandle(id) => GeometryError::CorruptHandle(id),
            KernelFault::ContractViolation { detail } => {
                GeometryError::ContractViolation { detail }
            }
            KernelFault::KernelFailure { op, detail } => {
                GeometryError::KernelFailure { op, detail }
            }
        }
    }
}

/// The one mapping of a refused `ApplyTransform` rotation, so every kernel
/// reports the same text: the fault's own `Display`.
impl From<reify_core::vecmath::NonUnitQuaternion> for GeometryError {
    fn from(fault: reify_core::vecmath::NonUnitQuaternion) -> Self {
        GeometryError::OperationFailed(fault.to_string())
    }
}

/// Splits the kernel-fault class off a `GeometryError`; any other error is
/// handed back unchanged.
impl TryFrom<GeometryError> for KernelFault {
    type Error = GeometryError;

    fn try_from(e: GeometryError) -> Result<Self, GeometryError> {
        match e {
            GeometryError::CorruptHandle(id) => Ok(KernelFault::CorruptHandle(id)),
            GeometryError::ContractViolation { detail } => {
                Ok(KernelFault::ContractViolation { detail })
            }
            GeometryError::KernelFailure { op, detail } => {
                Ok(KernelFault::KernelFailure { op, detail })
            }
            other @ (GeometryError::InvalidReference(_)
            | GeometryError::OperationFailed(_)
            | GeometryError::InitFailed(_)
            | GeometryError::MeshContractViolation { .. }
            | GeometryError::TopologyBuildFailed { .. }
            | GeometryError::Cancelled) => Err(other),
        }
    }
}

impl KernelFault {
    fn fmt_at(&self, f: &mut fmt::Formatter<'_>, site: &str) -> fmt::Result {
        match self {
            KernelFault::CorruptHandle(id) => write_corrupt_handle(f, site, *id),
            KernelFault::ContractViolation { detail } => write_contract_violation(f, site, detail),
            KernelFault::KernelFailure { op: _, detail } => write_kernel_failure(f, site, detail),
        }
    }
}

impl fmt::Display for KernelFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_at(f, "")
    }
}

impl std::error::Error for KernelFault {}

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
    /// A kernel fault surfaced at this site; see [`KernelFault`].
    Kernel(KernelFault),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SITE: &str = " during export";
        match self {
            ExportError::InvalidHandle(id) => write!(f, "invalid handle for export: {:?}", id),
            ExportError::IoError(msg) => write!(f, "export I/O error: {}", msg),
            ExportError::FormatError(msg) => write!(f, "export format error: {}", msg),
            ExportError::Kernel(fault) => fault.fmt_at(f, SITE),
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
    /// A kernel fault surfaced at this site; see [`KernelFault`].
    Kernel(KernelFault),
}

impl fmt::Display for TessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SITE: &str = " during tessellation";
        match self {
            TessError::InvalidHandle(id) => write!(f, "invalid handle for tessellation: {:?}", id),
            TessError::TessellationFailed(msg) => write!(f, "tessellation failed: {}", msg),
            TessError::Kernel(fault) => fault.fmt_at(f, SITE),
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
    /// A kernel fault surfaced at this site; see [`KernelFault`].
    Kernel(KernelFault),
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
            QueryError::Kernel(fault) => fault.fmt_at(f, SITE),
        }
    }
}

impl std::error::Error for QueryError {}

// A kernel fault (split off by `KernelFault::try_from`) nests as the target's
// `Kernel(fault)`; an unknown handle (`InvalidReference`) becomes the
// target's `InvalidHandle`; every other `GeometryError` becomes the target's
// failure variant carrying its cause. The sibling sources follow the same
// rule: a bare `KernelFault`, a `TessError` (handle and kernel structure kept,
// a tessellation failure carrying its own Display) and an export's
// `std::io::Error` (as `IoError`).
impl GeometryError {
    fn into_failure_text(self) -> String {
        match self {
            GeometryError::OperationFailed(msg) => msg,
            other => other.to_string(),
        }
    }
}

impl From<KernelFault> for QueryError {
    fn from(fault: KernelFault) -> Self {
        QueryError::Kernel(fault)
    }
}

impl From<KernelFault> for ExportError {
    fn from(fault: KernelFault) -> Self {
        ExportError::Kernel(fault)
    }
}

impl From<KernelFault> for TessError {
    fn from(fault: KernelFault) -> Self {
        TessError::Kernel(fault)
    }
}

impl From<GeometryError> for QueryError {
    fn from(e: GeometryError) -> Self {
        match KernelFault::try_from(e) {
            Ok(fault) => fault.into(),
            Err(GeometryError::InvalidReference(id)) => QueryError::InvalidHandle(id),
            Err(other) => QueryError::QueryFailed(other.into_failure_text()),
        }
    }
}

impl From<GeometryError> for ExportError {
    fn from(e: GeometryError) -> Self {
        match KernelFault::try_from(e) {
            Ok(fault) => fault.into(),
            Err(GeometryError::InvalidReference(id)) => ExportError::InvalidHandle(id),
            Err(other) => ExportError::FormatError(other.into_failure_text()),
        }
    }
}

impl From<GeometryError> for TessError {
    fn from(e: GeometryError) -> Self {
        match KernelFault::try_from(e) {
            Ok(fault) => fault.into(),
            Err(GeometryError::InvalidReference(id)) => TessError::InvalidHandle(id),
            Err(other) => TessError::TessellationFailed(other.into_failure_text()),
        }
    }
}

impl From<TessError> for QueryError {
    fn from(e: TessError) -> Self {
        match e {
            TessError::InvalidHandle(id) => QueryError::InvalidHandle(id),
            TessError::Kernel(fault) => fault.into(),
            failed @ TessError::TessellationFailed(_) => {
                QueryError::QueryFailed(failed.to_string())
            }
        }
    }
}

impl From<TessError> for ExportError {
    fn from(e: TessError) -> Self {
        match e {
            TessError::InvalidHandle(id) => ExportError::InvalidHandle(id),
            TessError::Kernel(fault) => fault.into(),
            failed @ TessError::TessellationFailed(_) => {
                ExportError::FormatError(failed.to_string())
            }
        }
    }
}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        ExportError::IoError(e.to_string())
    }
}

#[cfg(test)]
mod tests;
