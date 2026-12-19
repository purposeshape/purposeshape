//! Tet-mesh readback out of the process-global gmsh model.
//!
//! A broken mesher's characteristic output is an EMPTY element buffer (see
//! [`crate::init::mesh_generate_with_recovery`]), so all three tet meshers read
//! their tets back through one shared, checked call,
//! [`read_tet_connectivity`], rather than each validating the buffer itself.

use reify_ir::{ElementOrderTag, GeometryError};

use crate::ffi;

/// Read this call's tetrahedra back out of gmsh, rejecting a buffer that
/// cannot be a real mesh: a length that is not a whole number of tets, or an
/// EMPTY buffer.
///
/// The emptiness half is the output-side twin of the empty-INPUT rejection in
/// [`crate::GmshKernel::mesh_to_volume`]: gmsh accepts the degenerate case and
/// yields a zero-tet mesh, which is never a useful caller outcome. Stating it
/// once, here, is what keeps that rejection uniform across the three tet
/// meshers rather than enforced in whichever of them was edited last. This
/// crate's fourth mesher, [`crate::mesh_profile_2d::mesh_plane_2d`], reads
/// back triangles and quads instead of tets, so it cannot share this call; it
/// carries the 2D form of the same rejection at its own readback.
///
/// Since every `mesh_generate` in this crate routes through
/// [`crate::init::mesh_generate_with_recovery`], no path measured today reaches the empty
/// case. It is the backstop for the ones not measured: a future gmsh version,
/// a mesher added later that forgets the recovery wrapper, an HXT that
/// reports `ierr=0` having produced nothing at all.
///
/// `caller` names the entry point in the error message — three of them share
/// this readback, and the buffer says nothing about where it came from. The
/// topological sequence, which answers an empty buffer with its own typed
/// outcome, reads through [`read_tet_connectivity_typed`] instead.
pub(crate) fn read_tet_connectivity(
    caller: &str,
    element_order: ElementOrderTag,
) -> Result<Vec<u64>, GeometryError> {
    read_tet_connectivity_typed(element_order).map_err(|failure| match failure {
        TetReadbackFailure::Ffi(error) => error,
        TetReadbackFailure::Readback(error) => error.into_geometry_error(caller, element_order),
    })
}

/// [`read_tet_connectivity`] with its verdict typed, so a caller can tell an
/// empty buffer from a malformed one or a failed FFI call.
pub(crate) fn read_tet_connectivity_typed(
    element_order: ElementOrderTag,
) -> Result<Vec<u64>, TetReadbackFailure> {
    let (_elem_tags, elem_node_tags) =
        ffi::get_elements_by_type(gmsh_element_codes(element_order).tet)
            .map_err(TetReadbackFailure::Ffi)?;
    verify_tet_readback(&elem_node_tags, element_order).map_err(TetReadbackFailure::Readback)?;
    Ok(elem_node_tags)
}

/// Why [`read_tet_connectivity_typed`] failed: the FFI call itself, or a
/// buffer it returned that cannot be a real mesh.
#[derive(Debug, Clone)]
pub(crate) enum TetReadbackFailure {
    Ffi(GeometryError),
    Readback(TetReadbackError),
}

/// A tet buffer that cannot be a real mesh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TetReadbackError {
    /// The buffer is not a whole number of tets of the order.
    Stride { len: usize, nodes_per_tet: usize },
    /// The buffer holds no tets at all.
    Empty,
}

impl TetReadbackError {
    /// The message the three old producers report, naming `caller`.
    pub(crate) fn into_geometry_error(
        self,
        caller: &str,
        element_order: ElementOrderTag,
    ) -> GeometryError {
        match self {
            Self::Stride { len, nodes_per_tet } => GeometryError::OperationFailed(format!(
                "{caller}: gmsh get_elements_by_type stride mismatch: \
                 elem_node_tags.len()={len} is not a multiple of {nodes_per_tet} \
                 (expected {nodes_per_tet} nodes per {element_order:?} tet)",
            )),
            Self::Empty => GeometryError::OperationFailed(format!(
                "{caller}: gmshModelMeshGenerate reported success but the model holds \
                 no {element_order:?} tetrahedra — returning an empty VolumeMesh would \
                 be a silent wrong answer. Known cause: a mesher left unusable by an \
                 earlier failed mesh_generate in this process"
            )),
        }
    }
}

/// gmsh's element-type codes for one element order, as
/// [`ffi::get_elements_by_type`] takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GmshElementCodes {
    /// The tetrahedron: 4 (4-node) or 11 (10-node).
    pub(crate) tet: i32,
    /// The boundary triangle: 2 (3-node) or 9 (6-node).
    pub(crate) triangle: i32,
    /// Nodes per boundary triangle; its corners come first.
    pub(crate) triangle_nodes: usize,
}

/// gmsh's element-type codes for `element_order`.
///
/// gmsh numbers its element types by shape AND order (4 = 4-node tet, 11 =
/// 10-node tet), so the code and the nodes-per-element stride the readback
/// validates against are one fact: a site that asked gmsh for 10-node tets
/// while validating against a 4-node stride would mis-slice the connectivity
/// into plausible nonsense. [`read_tet_connectivity`] reads both from the same
/// `element_order`, the code here and the stride from
/// [`ElementOrderTag::nodes_per_tet`], so they cannot diverge per call. This
/// is the crate's one gmsh element-type table; `cache_key.rs`'s 0/1 byte is a
/// separate, frozen serialization discriminant.
pub(crate) fn gmsh_element_codes(element_order: ElementOrderTag) -> GmshElementCodes {
    match element_order {
        ElementOrderTag::P1 => GmshElementCodes {
            tet: 4,
            triangle: 2,
            triangle_nodes: 3,
        },
        ElementOrderTag::P2 => GmshElementCodes {
            tet: 11,
            triangle: 9,
            triangle_nodes: 6,
        },
    }
}

/// The half of [`read_tet_connectivity`] that the buffer alone decides — split
/// out so both verdicts are reachable from a unit test with no live gmsh
/// model behind them. The stride is checked first: an empty buffer passes it.
fn verify_tet_readback(
    elem_node_tags: &[u64],
    element_order: ElementOrderTag,
) -> Result<(), TetReadbackError> {
    let nodes_per_tet = element_order.nodes_per_tet();
    if !elem_node_tags.len().is_multiple_of(nodes_per_tet) {
        return Err(TetReadbackError::Stride {
            len: elem_node_tags.len(),
            nodes_per_tet,
        });
    }
    if elem_node_tags.is_empty() {
        return Err(TetReadbackError::Empty);
    }
    Ok(())
}

/// The decisions this module makes with no live gmsh model behind them: both
/// [`verify_tet_readback`] verdicts over both element orders, the messages
/// the old producers still read, and the one element-code table.
///
/// Neither verdict is reachable from a measured production path — the empty
/// buffer for the reason [`read_tet_connectivity`] records. So without these,
/// a guard inverted or deleted outright would ship green.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_that_is_not_a_whole_number_of_tets_is_a_stride_error() {
        assert_eq!(
            verify_tet_readback(&[1, 2, 3], ElementOrderTag::P1),
            Err(TetReadbackError::Stride {
                len: 3,
                nodes_per_tet: 4,
            })
        );
    }

    #[test]
    fn an_empty_buffer_is_empty_once_its_stride_passes() {
        for order in [ElementOrderTag::P1, ElementOrderTag::P2] {
            assert_eq!(
                verify_tet_readback(&[], order),
                Err(TetReadbackError::Empty),
                "{order:?}"
            );
        }
    }

    #[test]
    fn the_stride_is_read_from_the_element_order() {
        assert_eq!(
            verify_tet_readback(&[1, 2, 3, 4], ElementOrderTag::P1),
            Ok(())
        );
        assert_eq!(
            verify_tet_readback(&[1, 2, 3, 4], ElementOrderTag::P2),
            Err(TetReadbackError::Stride {
                len: 4,
                nodes_per_tet: 10,
            })
        );
    }

    #[test]
    fn the_element_code_table_gives_each_orders_tet_and_boundary_triangle() {
        assert_eq!(
            gmsh_element_codes(ElementOrderTag::P1),
            GmshElementCodes {
                tet: 4,
                triangle: 2,
                triangle_nodes: 3,
            }
        );
        assert_eq!(
            gmsh_element_codes(ElementOrderTag::P2),
            GmshElementCodes {
                tet: 11,
                triangle: 9,
                triangle_nodes: 6,
            }
        );
    }

    #[test]
    fn the_old_producers_empty_message_names_the_order_and_the_caller() {
        let err = TetReadbackError::Empty.into_geometry_error("some_mesher", ElementOrderTag::P1);
        let msg = format!("{err:?}");
        assert!(
            msg.contains("no P1 tetrahedra"),
            "the empty case must say the model holds no tets of the requested order; got: {msg}"
        );
        assert!(
            msg.contains("some_mesher"),
            "three meshers share this check, so the message must name which one; got: {msg}"
        );
    }

    #[test]
    fn the_old_producers_stride_message_names_the_stride() {
        let err = TetReadbackError::Stride {
            len: 4,
            nodes_per_tet: 10,
        }
        .into_geometry_error("some_mesher", ElementOrderTag::P2);
        let msg = format!("{err:?}");
        assert!(
            msg.contains("stride mismatch") && msg.contains("multiple of 10"),
            "a partial tet must be reported as a stride mismatch against the order's \
             stride; got: {msg}"
        );
    }
}
