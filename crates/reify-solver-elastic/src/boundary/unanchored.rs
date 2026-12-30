//! Finds the element-connected parts of a mesh that no boundary condition
//! holds, so a floating part is reported before the solve it would make
//! singular.
//!
//! The check is connectivity only. It cannot see a mechanism inside an
//! anchored part — say, two blocks sharing one node or one edge — whose
//! singular stiffness surfaces from the solve itself (PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C1).

/// A part of the mesh whose nodes are linked by elements to each other and to
/// no constrained node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnanchoredComponent {
    /// The part's lowest node index.
    pub node: usize,
    pub node_count: usize,
}

/// The element-connected components of the mesh that contain no node of
/// `constrained_nodes`, ordered by [`UnanchoredComponent::node`].
///
/// Two nodes are connected when some element names both. A node no element
/// names belongs to no component and is not reported.
///
/// # Panics
/// If an element or `constrained_nodes` names a node `>= n_nodes`.
pub fn unanchored_components<C: AsRef<[usize]>>(
    n_nodes: usize,
    connectivity: &[C],
    constrained_nodes: &[usize],
) -> Vec<UnanchoredComponent> {
    let mut components = NodeComponents::new(n_nodes);
    let mut referenced = vec![false; n_nodes];
    for (element, nodes) in connectivity.iter().enumerate() {
        let nodes = nodes.as_ref();
        for &node in nodes {
            assert!(
                node < n_nodes,
                "unanchored_components: element {element} names node {node}, but the mesh has \
                 {n_nodes} nodes"
            );
            referenced[node] = true;
            components.join(nodes[0], node);
        }
    }

    let mut anchored = vec![false; n_nodes];
    for &node in constrained_nodes {
        assert!(
            node < n_nodes,
            "unanchored_components: constrained node {node} is out of range: the mesh has \
             {n_nodes} nodes"
        );
        anchored[components.lowest(node)] = true;
    }

    let mut node_counts = vec![0; n_nodes];
    for node in (0..n_nodes).filter(|&node| referenced[node]) {
        node_counts[components.lowest(node)] += 1;
    }
    (0..n_nodes)
        .filter(|&node| node_counts[node] > 0 && !anchored[node])
        .map(|node| UnanchoredComponent {
            node,
            node_count: node_counts[node],
        })
        .collect()
}

/// Disjoint sets of nodes, each represented by its lowest node.
struct NodeComponents {
    /// A node no greater than this one in the same set; itself at the root.
    parent: Vec<usize>,
}

impl NodeComponents {
    fn new(n_nodes: usize) -> Self {
        Self {
            parent: (0..n_nodes).collect(),
        }
    }

    fn lowest(&mut self, mut node: usize) -> usize {
        while self.parent[node] != node {
            self.parent[node] = self.parent[self.parent[node]];
            node = self.parent[node];
        }
        node
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.lowest(a), self.lowest(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two tets sharing the face `[1, 2, 3]`: one component of 5 nodes.
    const TWO_TETS: [[usize; 4]; 2] = [[0, 1, 2, 3], [1, 2, 3, 4]];

    #[test]
    fn a_connected_mesh_with_one_constrained_node_has_no_unanchored_component() {
        assert_eq!(unanchored_components(5, &TWO_TETS, &[4]), vec![]);
    }

    #[test]
    fn a_disjoint_free_tet_is_reported_by_its_lowest_node_and_node_count() {
        let tets = [TWO_TETS[0], TWO_TETS[1], [8, 6, 7, 5]];
        assert_eq!(
            unanchored_components(9, &tets, &[0, 1]),
            vec![UnanchoredComponent {
                node: 5,
                node_count: 4
            }]
        );
    }

    #[test]
    fn unanchored_components_are_ordered_by_representative_node() {
        // The free part listed first holds the higher nodes.
        let tets = [[11, 10, 9, 8], [0, 1, 2, 3], [7, 6, 5, 4]];
        assert_eq!(
            unanchored_components(12, &tets, &[2]),
            vec![
                UnanchoredComponent {
                    node: 4,
                    node_count: 4
                },
                UnanchoredComponent {
                    node: 8,
                    node_count: 4
                },
            ]
        );
    }

    #[test]
    fn a_node_no_element_references_is_not_a_component() {
        let tets = [[0, 1, 2, 3]];
        assert_eq!(unanchored_components(6, &tets, &[0]), vec![]);
        // Constraining only the unreferenced node anchors nothing.
        assert_eq!(
            unanchored_components(6, &tets, &[5]),
            vec![UnanchoredComponent {
                node: 0,
                node_count: 4
            }]
        );
    }

    #[test]
    fn one_constrained_node_anchors_its_whole_component() {
        // A chain of tets linked through single shared nodes, joined late.
        let tets = [[0, 1, 2, 3], [6, 7, 8, 9], [3, 4, 5, 6]];
        assert_eq!(unanchored_components(10, &tets, &[9]), vec![]);
        assert_eq!(
            unanchored_components(10, &tets, &[]),
            vec![UnanchoredComponent {
                node: 0,
                node_count: 10
            }]
        );
    }

    #[test]
    fn the_result_is_the_same_on_every_call() {
        let tets = [[11, 10, 9, 8], [0, 1, 2, 3], [7, 6, 5, 4]];
        assert_eq!(
            unanchored_components(12, &tets, &[]),
            unanchored_components(12, &tets, &[])
        );
    }

    #[test]
    #[should_panic(expected = "element 1 names node 7, but the mesh has 5 nodes")]
    fn an_out_of_range_element_node_panics() {
        unanchored_components(5, &[[0, 1, 2, 3], [1, 2, 3, 7]], &[0]);
    }

    #[test]
    #[should_panic(expected = "constrained node 5 is out of range: the mesh has 5 nodes")]
    fn an_out_of_range_constrained_node_panics() {
        unanchored_components(5, &TWO_TETS, &[5]);
    }
}
