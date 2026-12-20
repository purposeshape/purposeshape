//! gmsh's element types: the crate's one table of their codes and node counts.
//!
//! gmsh numbers its element types by shape AND order (4 = 4-node tet, 11 =
//! 10-node tet), so a code and the node count a site slices or checks its
//! connectivity by are one fact. A site that asked gmsh for 10-node tets while
//! slicing by a 4-node stride would mis-slice the connectivity into plausible
//! nonsense. Each [`ElementType`] carries both halves, and every site in this
//! crate that hands gmsh a code or checks a buffer against one reads it from
//! here: [`crate::ffi::add_elements`]'s stride check, the per-order pair in
//! `tet_readback::gmsh_element_codes`, and every producer's triangle push and
//! readback.
//!
//! A leaf: it names nothing else in this crate, so [`crate::ffi`] reads it
//! without a module cycle.

/// One gmsh element type: its code and its nodes per element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ElementType {
    /// gmsh's element-type code.
    pub(crate) code: i32,
    /// Nodes per element; for a higher-order type, its corners come first.
    pub(crate) nodes: usize,
}

/// A 1-node point.
pub(crate) const POINT: ElementType = ElementType { code: 15, nodes: 1 };
/// A 2-node line.
pub(crate) const LINE: ElementType = ElementType { code: 1, nodes: 2 };
/// A 3-node triangle: the P1 boundary triangle, and every triangle a body
/// mesh hands gmsh.
pub(crate) const TRIANGLE: ElementType = ElementType { code: 2, nodes: 3 };
/// A 4-node quadrangle.
pub(crate) const QUAD: ElementType = ElementType { code: 3, nodes: 4 };
/// A 4-node tetrahedron.
pub(crate) const TET: ElementType = ElementType { code: 4, nodes: 4 };
/// A 6-node triangle: the P2 boundary triangle.
pub(crate) const TRIANGLE_6: ElementType = ElementType { code: 9, nodes: 6 };
/// A 10-node tetrahedron.
pub(crate) const TET_10: ElementType = ElementType {
    code: 11,
    nodes: 10,
};

/// Every type above.
const ALL: [ElementType; 7] = [POINT, LINE, TRIANGLE, QUAD, TET, TRIANGLE_6, TET_10];

/// The nodes per element of the type `code` names; `None` for a code this
/// table does not hold.
pub(crate) fn nodes_per_element(code: i32) -> Option<usize> {
    ALL.iter()
        .find(|element| element.code == code)
        .map(|element| element.nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_code_answers_its_own_node_count() {
        for element in ALL {
            assert_eq!(
                nodes_per_element(element.code),
                Some(element.nodes),
                "{element:?}"
            );
        }
        assert_eq!(
            nodes_per_element(5),
            None,
            "a hexahedron is not in the table"
        );
    }

    #[test]
    fn no_two_types_share_a_code() {
        let mut codes: Vec<i32> = ALL.iter().map(|element| element.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), ALL.len());
    }
}
