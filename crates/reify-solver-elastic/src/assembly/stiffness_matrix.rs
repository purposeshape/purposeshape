//! The dense element matrix every element kernel returns.
//!
//! [`ElementStiffness`] has its own module because a private field is visible
//! to the whole module that declares it and to that module's children: declared
//! in `assembly`, the storage would be open to every element kernel there.

/// A dense, square element matrix (`K_e`, `K_g` or `M_e`) of size
/// `n_dofs × n_dofs`.
///
/// The DOF index is `stride · node_idx + component` (node-major,
/// component-minor), where `stride = n_dofs / n_nodes`:
///
/// - 3 for solids, bars and membranes: `(u_x, u_y, u_z)`. A P1 tet (4 nodes)
///   has `n_dofs = 12`, a P2 tet (10 nodes) `n_dofs = 30`.
/// - 6 for MITC3 shells: `(u_x, u_y, u_z, θ_x, θ_y, θ_z)`. A 3-node facet has
///   `n_dofs = 18`.
///
/// The matrix stores `n_dofs` alone.
/// [`AssemblyElement::new`](super::AssemblyElement::new) pairs it with the
/// element's node list and derives the stride from the two.
///
/// # Storage
///
/// Dense **row-major**, always exactly `n_dofs²` entries: both constructors
/// hold that length and nothing changes it afterwards. Entry `(i, j)` is at
/// `i * n_dofs + j` of [`as_row_major`](Self::as_row_major). This is one heap
/// allocation per element (vs `n_dofs + 1` for a nested `Vec<Vec<f64>>`).
///
/// # Symmetry
///
/// `K_e = ∫ BᵀDB dV` is symmetric whenever `D` is symmetric (which the
/// isotropic-elastic D matrix is by construction). We store the full dense
/// matrix anyway — symmetric-only storage saves 50% memory but doubles
/// the index-arithmetic cost on every `get` and breaks the row-major
/// expectation of consumers. For a 30×30 P2 element the difference is
/// 7200 bytes vs 3600 bytes; assembly memory is dominated by the global
/// sparse matrix (task #9), not the per-element dense buffers.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementStiffness {
    /// Number of DOFs (rows = columns).
    n_dofs: usize,
    /// Flat row-major storage of length `n_dofs²`.
    data: Vec<f64>,
}

impl ElementStiffness {
    /// Construct an `n_dofs × n_dofs` zero matrix.
    pub fn zeros(n_dofs: usize) -> Self {
        Self {
            n_dofs,
            data: vec![0.0; n_dofs * n_dofs],
        }
    }

    /// Construct an `n_dofs × n_dofs` matrix from its row-major entries: entry
    /// `(i, j)` is `data[i * n_dofs + j]`.
    ///
    /// # Panics
    ///
    /// If `data` does not hold exactly `n_dofs²` entries. The check runs in
    /// release builds too.
    pub fn from_row_major(n_dofs: usize, data: Vec<f64>) -> Self {
        let required = n_dofs * n_dofs;
        assert!(
            data.len() == required,
            "ElementStiffness::from_row_major: n_dofs = {n_dofs} requires {required} entries \
             (n_dofs²), got {}",
            data.len(),
        );
        Self { n_dofs, data }
    }

    /// Number of DOFs: the matrix has this many rows and as many columns.
    pub fn n_dofs(&self) -> usize {
        self.n_dofs
    }

    /// Every entry in row-major order: entry `(i, j)` is at `i * n_dofs + j`.
    // G-allow: part of ElementStiffness's accessor contract (docs/prds/v0_6/solver-crates-layering.md D8); its callers are test modules, the crate doctest and tests/ files, which this audit excludes
    pub fn as_row_major(&self) -> &[f64] {
        &self.data
    }

    /// Read the `(i, j)` entry.
    pub fn get(&self, i: usize, j: usize) -> f64 {
        self.data[i * self.n_dofs + j]
    }

    /// Replace the `(i, j)` entry with `v`.
    pub(crate) fn set(&mut self, i: usize, j: usize, v: f64) {
        self.data[i * self.n_dofs + j] = v;
    }

    /// Accumulate `v` into the `(i, j)` entry. Used by the assembly inner
    /// loop to add `(BᵀDB)_{ij} · |det J| · w` contributions per
    /// quadrature point.
    pub(crate) fn add(&mut self, i: usize, j: usize, v: f64) {
        self.data[i * self.n_dofs + j] += v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeros_constructs_n_by_n_dense_with_n_squared_storage() {
        let k = ElementStiffness::zeros(12);
        assert_eq!(k.n_dofs(), 12);
        assert_eq!(k.as_row_major().len(), 144);
        for v in k.as_row_major() {
            assert_eq!(*v, 0.0);
        }
    }

    /// Compared by bits, so the `-0.0` entry must survive the move as `-0.0`.
    #[test]
    fn from_row_major_keeps_the_given_entries_bit_for_bit_and_in_order() {
        let entries = vec![1.5, -0.0, 0.0, -7.25, 1e-300, 1e300, 0.1, -2.0, 3.0];
        let k = ElementStiffness::from_row_major(3, entries.clone());
        assert_eq!(k.n_dofs(), 3);
        let bits = |values: &[f64]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(k.as_row_major()), bits(&entries));
    }

    /// BT5: 12 DOFs need 144 entries; no entries at all is refused.
    #[test]
    #[should_panic(
        expected = "ElementStiffness::from_row_major: n_dofs = 12 requires 144 entries (n_dofs²), got 0"
    )]
    fn from_row_major_refuses_an_empty_buffer() {
        let _ = ElementStiffness::from_row_major(12, vec![]);
    }

    /// BT5: one entry short of `n_dofs²`.
    #[test]
    #[should_panic(
        expected = "ElementStiffness::from_row_major: n_dofs = 12 requires 144 entries (n_dofs²), got 143"
    )]
    fn from_row_major_refuses_one_entry_too_few() {
        let _ = ElementStiffness::from_row_major(12, vec![0.0; 143]);
    }

    /// BT5: one entry past `n_dofs²`.
    #[test]
    #[should_panic(
        expected = "ElementStiffness::from_row_major: n_dofs = 12 requires 144 entries (n_dofs²), got 145"
    )]
    fn from_row_major_refuses_one_entry_too_many() {
        let _ = ElementStiffness::from_row_major(12, vec![0.0; 145]);
    }

    #[test]
    fn get_reads_row_major_entries() {
        // A 4×4 with distinct entries: get(i, j) is entry i*n + j.
        let k = ElementStiffness::from_row_major(4, (0..16).map(f64::from).collect());
        for i in 0..4 {
            for j in 0..4 {
                assert_eq!(k.get(i, j), (i * 4 + j) as f64);
            }
        }
    }

    #[test]
    fn set_replaces_one_entry_and_add_accumulates_onto_it() {
        let mut k = ElementStiffness::zeros(3);
        k.set(1, 2, 5.0);
        k.set(1, 2, 2.0);
        assert_eq!(k.get(1, 2), 2.0, "the second set replaces the first");
        k.add(1, 2, 0.5);
        k.add(1, 2, 0.25);
        assert_eq!(k.get(1, 2), 2.75, "each add accumulates");
        for i in 0..3 {
            for j in 0..3 {
                if (i, j) != (1, 2) {
                    assert_eq!(k.get(i, j), 0.0, "({i},{j}) was not written");
                }
            }
        }
    }

    #[test]
    fn set_then_get_round_trips_p1_size() {
        // n_dofs = 12 (P1: 4 nodes × 3 axes).
        let mut k = ElementStiffness::zeros(12);
        for i in 0..12 {
            for j in 0..12 {
                k.set(i, j, (i * 13 + j) as f64);
            }
        }
        for i in 0..12 {
            for j in 0..12 {
                let expected = (i * 13 + j) as f64;
                assert_eq!(k.get(i, j), expected, "({i},{j})");
            }
        }
    }

    #[test]
    fn set_then_get_round_trips_p2_size() {
        // n_dofs = 30 (P2: 10 nodes × 3 axes).
        let mut k = ElementStiffness::zeros(30);
        assert_eq!(k.as_row_major().len(), 900);
        for i in 0..30 {
            for j in 0..30 {
                k.set(i, j, (i * 31 + j) as f64);
            }
        }
        for i in 0..30 {
            for j in 0..30 {
                let expected = (i * 31 + j) as f64;
                assert_eq!(k.get(i, j), expected, "({i},{j})");
            }
        }
    }
}
