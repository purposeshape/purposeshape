//! The rows and columns a rank-2 type states, and the type a shape is written as.
//!
//! `Tensor<2, N, Q>` is N×N, so a non-square matrix is a `Matrix<M, N, Q>`. A shape
//! the compiler could not see is `Tensor<2, 0, Q>`.

use reify_core::Type;

/// A rank-2 shape with both extents known, neither of them 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rank2Shape {
    pub(crate) rows: usize,
    pub(crate) cols: usize,
}

impl Rank2Shape {
    /// `rows`×`cols`, or `None` when either is 0, the unknown extent.
    pub(crate) fn known(rows: usize, cols: usize) -> Option<Self> {
        (rows > 0 && cols > 0).then_some(Rank2Shape { rows, cols })
    }

    /// The shape `ty` states: `Matrix<M, N>` is M×N and `Tensor<2, N>` is N×N. `None`
    /// for an unknown shape and for a type that is not rank 2.
    pub(crate) fn of(ty: &Type) -> Option<Self> {
        match *ty {
            Type::Matrix { m, n, .. } => Self::known(m, n),
            Type::Tensor { rank: 2, n, .. } => Self::known(n, n),
            _ => None,
        }
    }
}

/// The rank-2 type of `shape` with cells of `quantity`.
pub(crate) fn rank2_type(shape: Option<Rank2Shape>, quantity: Type) -> Type {
    match shape {
        Some(Rank2Shape { rows, cols }) if rows != cols => Type::matrix(rows, cols, quantity),
        square_or_unknown => Type::tensor(2, square_or_unknown.map_or(0, |s| s.cols), quantity),
    }
}
