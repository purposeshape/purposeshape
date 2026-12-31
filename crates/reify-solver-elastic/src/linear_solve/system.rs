//! The validated stiffness matrix every tier of the seam solves against.

use std::fmt;
use std::sync::OnceLock;

use faer::sparse::SparseRowMat;
use reify_core::ContentHash;

use crate::sparse_util::find_in_row;
use crate::vector_kernels::{norm2_squared, spmv_seq};

/// A post-boundary-condition stiffness `K`, both triangles stored, that
/// passed [`SpdSystem::new`]'s structural checks.
pub struct SpdSystem {
    k: SparseRowMat<usize, f64>,
    hashes: OnceLock<SystemHashes>,
}

#[derive(Clone, Copy)]
struct SystemHashes {
    pattern: ContentHash,
    content: ContentHash,
}

/// Why a matrix is not a valid [`SpdSystem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemInvalid {
    NotSquare {
        rows: usize,
        cols: usize,
    },
    /// Some row is stored non-compressed, unsorted, or with a repeated column.
    NonCanonical,
    /// The stored entry at `(row, col)` — the first in row-major order — is
    /// NaN or infinite.
    NonFiniteEntry {
        row: usize,
        col: usize,
    },
    /// Row `dof` (the lowest such row) has no stored diagonal entry `> 0`.
    NonPositiveDiagonal {
        dof: usize,
    },
}

impl SpdSystem {
    /// Validates `k`: square, then canonical CSR (compressed storage, column
    /// indices strictly increasing in every row), then every stored entry
    /// finite, then a stored positive diagonal on every row. The first
    /// failing check is reported.
    pub fn new(k: SparseRowMat<usize, f64>) -> Result<Self, SystemInvalid> {
        let (rows, cols) = (k.nrows(), k.ncols());
        if rows != cols {
            return Err(SystemInvalid::NotSquare { rows, cols });
        }
        let k_ref = k.as_ref();
        let symbolic = k_ref.symbolic();
        let row_ptr = symbolic.row_ptr();
        let col_idx = symbolic.col_idx();
        let row = |i: usize| row_ptr[i]..row_ptr[i + 1];
        let strictly_increasing = |i: usize| col_idx[row(i)].windows(2).all(|w| w[0] < w[1]);
        if symbolic.row_nnz().is_some() || !(0..rows).all(strictly_increasing) {
            return Err(SystemInvalid::NonCanonical);
        }
        let vals = &k_ref.val()[..row_ptr[rows]];
        if let Some(slot) = vals.iter().position(|v| !v.is_finite()) {
            let row = row_ptr.partition_point(|&start| start <= slot) - 1;
            return Err(SystemInvalid::NonFiniteEntry {
                row,
                col: col_idx[slot],
            });
        }
        let positive_diagonal = |i: usize| {
            find_in_row(col_idx, row_ptr[i], row_ptr[i + 1], i).is_some_and(|slot| vals[slot] > 0.0)
        };
        if let Some(dof) = (0..rows).find(|&i| !positive_diagonal(i)) {
            return Err(SystemInvalid::NonPositiveDiagonal { dof });
        }
        Ok(Self {
            k,
            hashes: OnceLock::new(),
        })
    }

    pub fn n_dofs(&self) -> usize {
        self.k.nrows()
    }

    /// The identity of this system: two systems of equal hash store the same
    /// entries with the same value bits, so one factor serves both. It hashes
    /// the arrays in their in-memory form, so it is never persisted.
    pub fn content_hash(&self) -> ContentHash {
        self.hashes().content
    }

    /// The identity of this system's stored positions, whatever their values:
    /// one symbolic analysis serves two systems of equal hash. Like
    /// [`Self::content_hash`], it is never persisted.
    pub fn pattern_hash(&self) -> ContentHash {
        self.hashes().pattern
    }

    /// Both hashes, computed at most once per system.
    fn hashes(&self) -> SystemHashes {
        *self.hashes.get_or_init(|| {
            let k = self.k.as_ref();
            let row_ptr = k.symbolic().row_ptr();
            let stored = ..row_ptr[self.n_dofs()];
            let pattern = ContentHash::combine_all([
                ContentHash::of(bytemuck::cast_slice(row_ptr)),
                ContentHash::of(bytemuck::cast_slice(&k.symbolic().col_idx()[stored])),
            ]);
            let values = ContentHash::of(bytemuck::cast_slice(&k.val()[stored]));
            SystemHashes {
                pattern,
                content: pattern.combine(values),
            }
        })
    }

    pub(crate) fn matrix(&self) -> &SparseRowMat<usize, f64> {
        &self.k
    }

    /// The true relative residual `‖f − K·u‖₂ / ‖f‖₂`, over every stored
    /// entry of `K`. The one home of this figure: every tier reports it.
    pub(crate) fn relative_residual(&self, f: &[f64], u: &[f64]) -> f64 {
        let mut residual = vec![0.0; f.len()];
        spmv_seq(&self.k, u, &mut residual);
        for (r, fi) in residual.iter_mut().zip(f) {
            *r = fi - *r;
        }
        norm2_squared(&residual).sqrt() / norm2_squared(f).sqrt()
    }
}

impl fmt::Display for SystemInvalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSquare { rows, cols } => {
                write!(f, "stiffness matrix must be square, but is {rows}×{cols}")
            }
            Self::NonCanonical => write!(
                f,
                "stiffness matrix must be canonical CSR (compressed, column indices strictly \
                 increasing in every row)"
            ),
            Self::NonFiniteEntry { row, col } => write!(
                f,
                "stiffness matrix entries must be finite, but the entry at ({row}, {col}) is not"
            ),
            Self::NonPositiveDiagonal { dof } => write!(
                f,
                "stiffness matrix must store a positive diagonal on every row, but row {dof} does not"
            ),
        }
    }
}

impl std::error::Error for SystemInvalid {}
