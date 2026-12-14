//! Read back what `reify_ir::write_stl_binary` wrote.
//!
//! Binary STL is 80 header bytes, a `u32` little-endian triangle count at
//! 80..84, then a 50-byte record per triangle: a 12-byte facet normal, 9 f32
//! vertex coordinates, and a 2-byte attribute count.
//!
//! This module is deliberately NOT glob-exported from `lib.rs` (see the note
//! there); readers write `use reify_test_support::stl_bytes::binary_stl_aabb;`.

/// The per-axis AABB of every vertex in a binary STL payload, plus its
/// triangle count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StlAabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub triangles: usize,
}

impl StlAabb {
    /// `max - min` per axis.
    pub fn extent(&self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

/// Measure a binary STL payload, asserting its byte length agrees with its
/// declared triangle count.
///
/// An extent is the right invariant to measure: it survives everything that
/// legitimately varies — the tessellator's triangle count, facet ordering, and
/// where the body is centred — while remaining a strictly physical quantity.
/// Facet normals are skipped rather than checked: they are dimensionless unit
/// directions, so they carry no size or unit signal.
pub fn binary_stl_aabb(bytes: &[u8]) -> StlAabb {
    let facets = facets(bytes);
    let triangles = facets.len();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in facets.flatten() {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex[axis]);
            max[axis] = max[axis].max(vertex[axis]);
        }
    }
    StlAabb {
        min,
        max,
        triangles,
    }
}

/// The volume a binary STL payload encloses, in the payload's own units cubed
/// (mm³ for `write_stl_binary`), by the divergence theorem: the sum of
/// `v0 · (v1 × v2) / 6` over every facet, accumulated in `f64`.
///
/// Positive for a closed mesh whose facets wind outward. Unlike an extent, it
/// measures the whole surface, so a mesh that dropped faces or flattened a
/// curved wall shows up as a deficit even when its AABB is intact.
pub fn binary_stl_enclosed_volume(bytes: &[u8]) -> f64 {
    let widen = |v: [f32; 3]| v.map(f64::from);
    facets(bytes)
        .map(|[v0, v1, v2]| {
            let (a, b, c) = (widen(v0), widen(v1), widen(v2));
            let b_cross_c = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            (a[0] * b_cross_c[0] + a[1] * b_cross_c[1] + a[2] * b_cross_c[2]) / 6.0
        })
        .sum()
}

/// The three vertices of every facet record, after asserting the payload's
/// byte length agrees with its declared triangle count.
fn facets(bytes: &[u8]) -> impl ExactSizeIterator<Item = [[f32; 3]; 3]> + '_ {
    assert!(
        bytes.len() >= 84,
        "a binary STL must carry at least an 80-byte header and a u32 count, got {} bytes",
        bytes.len()
    );
    let n_triangles = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(
        bytes.len(),
        84 + 50 * n_triangles,
        "binary STL byte length must equal 84 + 50*count"
    );
    bytes[84..].chunks_exact(50).map(|record| {
        std::array::from_fn(|vertex| {
            std::array::from_fn(|axis| {
                let at = 12 + vertex * 12 + axis * 4;
                f32::from_le_bytes(record[at..at + 4].try_into().unwrap())
            })
        })
    })
}
