//! The keys `MockGeometryKernel` files its seeded query answers under: one per `GeometryQuery`
//! variant and the handles it names, with distance pairs and densities canonicalised.

use reify_ir::{GeometryHandleId, GeometryQuery};

/// Key for per-query-type result configuration in MockGeometryKernel.
///
/// Each variant matches a `GeometryQuery` discriminant plus the relevant handle IDs,
/// enabling different return values for Volume vs SurfaceArea on the same handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum QueryKey {
    Volume(GeometryHandleId),
    SurfaceArea(GeometryHandleId),
    Centroid(GeometryHandleId),
    BoundingBox(GeometryHandleId),
    /// Distance keys both handles. Axis floats are converted to ordered bits for hashing.
    Distance {
        from: GeometryHandleId,
        to: GeometryHandleId,
    },
    /// MomentOfInertia keys the handle + axis (f64 bits for hashing).
    MomentOfInertia {
        handle: GeometryHandleId,
        axis_bits: [u64; 3],
    },
    /// AdjacentFaces keys the handle + 0-based face index.
    AdjacentFaces {
        shape: GeometryHandleId,
        face_index: usize,
    },
    /// AncestorFacesOfEdge keys the handle + 0-based edge index.
    AncestorFacesOfEdge {
        shape: GeometryHandleId,
        edge_index: usize,
    },
    /// SharedEdges keys the handle + both 0-based face indices.
    SharedEdges {
        shape: GeometryHandleId,
        face_a: usize,
        face_b: usize,
    },
    IsWatertight(GeometryHandleId),
    IsManifold(GeometryHandleId),
    IsOrientable(GeometryHandleId),
    /// IsClosed keys the geometry handle (θ conformance predicate, task #4171).
    IsClosed(GeometryHandleId),
    /// IsConnected keys the geometry handle (θ conformance predicate, task #4171).
    IsConnected(GeometryHandleId),
    /// IsBounded keys the geometry handle (θ conformance predicate, task #4171).
    IsBounded(GeometryHandleId),
    /// CenterOfMass keys the handle + density (hashed via f64::to_bits).
    CenterOfMass {
        handle: GeometryHandleId,
        density_bits: u64,
    },
    /// InertiaTensor keys the handle + density (hashed via f64::to_bits).
    InertiaTensor {
        handle: GeometryHandleId,
        density_bits: u64,
    },
    /// EdgeLength keys the (single) edge handle.
    EdgeLength(GeometryHandleId),
    /// EdgeTangent keys the (single) edge handle.
    EdgeTangent(GeometryHandleId),
    /// FaceNormal keys the (single) face handle.
    FaceNormal(GeometryHandleId),
    /// FaceSurfaceKind keys the (single) face handle.
    FaceSurfaceKind(GeometryHandleId),
    /// EdgeCurveKind keys the (single) edge handle.
    EdgeCurveKind(GeometryHandleId),
    /// FaceAnalyticDatum keys the (single) face handle (geometric-relations ε).
    FaceAnalyticDatum(GeometryHandleId),
    /// EdgeAnalyticDatum keys the (single) edge handle (geometric-relations ε).
    EdgeAnalyticDatum(GeometryHandleId),
    /// ShapeLocalTolerance keys the (single) sub-shape handle (geometric-relations ε).
    ShapeLocalTolerance(GeometryHandleId),
    /// OwnerBody keys the (single) child sub-handle (the `extract_*`
    /// product). The stored `Value` should be a `Value::Int` carrying the
    /// parent body's `GeometryHandleId.0`.
    OwnerBody(GeometryHandleId),
    /// ClosestPointOnShape keys the geometry handle + query point (f64 bits
    /// via `density_bits` so ±0.0 canonicalise and NaN debug-asserts).
    /// Powers the v0.1 stdlib `closest_point` helper (task 2324).
    ClosestPointOnShape {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// PointOnShape keys the geometry handle + query point + tolerance.
    /// Powers the v0.1 stdlib `is_on` helper (task 2324). Tolerance is bit-keyed
    /// so a future explicit-tolerance overload can stage distinct results
    /// without re-staging the same handle/point pair.
    PointOnShape {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
        tol_bits: u64,
    },
    /// Contains keys the solid handle + query point + tolerance.
    /// Powers the v0.1 stdlib `contains` helper (task 3611, KGQ-β).
    /// Tolerance is bit-keyed so a future explicit-tolerance overload can
    /// stage distinct results without re-staging the same handle/point pair.
    Contains {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
        tol_bits: u64,
    },
    /// GeoEquiv keys the two shape handles (canonicalised to canonical min/max
    /// order since geo_equiv is symmetric) and the tolerance as bit-keyed
    /// `u64` (via `density_bits`).
    /// Powers the v0.1 stdlib `geo_equiv(a, b, tol)` helper (task 3613, KGQ-δ).
    GeoEquiv {
        left: GeometryHandleId,
        right: GeometryHandleId,
        tol_bits: u64,
    },
    /// SurfaceAngle keys the two face handles. The angle is unsigned (the
    /// kernel returns `acos(|n_a · n_b|)`-style absolute-cos), so face_a
    /// and face_b are pair-canonicalised with `normalize_distance_pair` so
    /// `(a, b)` and `(b, a)` map to the same key. Powers the v0.1 stdlib
    /// `angle_between_surfaces` helper (task 2324).
    SurfaceAngle {
        face_a: GeometryHandleId,
        face_b: GeometryHandleId,
    },
    /// FaceNormalAt keys the face handle + query point (f64 bits via
    /// `density_bits` for ±0.0 canonicalisation + NaN debug-assert).
    /// Powers the v0.3 stdlib `normal(surface, point)` helper (task 3615, KGQ-ζ).
    FaceNormalAt {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// CurveCurvatureAt keys the edge handle + world query point (f64 bits).
    /// Powers the v0.3 stdlib `curvature(curve, point)` helper (task 3621, KGQ-μ).
    CurveCurvatureAt {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// SurfaceCurvatureAt keys the face handle + parametric (u, v) coordinates
    /// (f64 bits). Powers the v0.3 stdlib `curvature(surface, point)` helper
    /// (task 3621, KGQ-μ).
    SurfaceCurvatureAt {
        handle: GeometryHandleId,
        u_bits: u64,
        v_bits: u64,
    },
    /// MaxDeviation keys both geometry handles + tessellation tolerance (f64
    /// bits via `density_bits` for ±0.0 canonicalisation + NaN debug-assert).
    /// Powers the ζ / C4 `max_deviation(actual, nominal) -> Length` callable
    /// (task 4479).
    MaxDeviation {
        actual: GeometryHandleId,
        nominal: GeometryHandleId,
        tolerance_bits: u64,
    },
}

/// Normalize a distance pair to canonical (min, max) order so that
/// Distance(A, B) and Distance(B, A) map to the same key.
pub(super) fn normalize_distance_pair(
    a: GeometryHandleId,
    b: GeometryHandleId,
) -> (GeometryHandleId, GeometryHandleId) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Convert a density value to a stable `u64` bit pattern suitable for use as a
/// `HashMap` key.
///
/// **Canonicalization**: `-0.0` and `+0.0` are equal under IEEE 754 (`-0.0 == 0.0`)
/// but have different bit patterns. This function maps both to `0u64` so that
/// `with_*_result(handle, -0.0, …)` and a subsequent `query(…, density: 0.0)`
/// resolve to the same key.
///
/// **NaN contract**: `debug_assert!` fires in debug builds if `density` is NaN.
/// `NaN.to_bits()` would produce a bit pattern that never compares equal to itself,
/// causing HashMap lookups to silently miss. The assert is elided in release builds.
pub(super) fn density_bits(density: f64) -> u64 {
    debug_assert!(
        !density.is_nan(),
        "density is NaN — to_bits would not roundtrip and HashMap lookup would silently miss"
    );
    if density == 0.0 {
        0u64
    } else {
        density.to_bits()
    }
}

impl QueryKey {
    /// Every handle this key names. Exhaustive, field patterns included, so
    /// a new variant or a new handle field does not compile until it says
    /// which handles it holds.
    pub(super) fn handles(&self) -> Vec<GeometryHandleId> {
        match self {
            QueryKey::Volume(handle)
            | QueryKey::SurfaceArea(handle)
            | QueryKey::Centroid(handle)
            | QueryKey::BoundingBox(handle)
            | QueryKey::IsWatertight(handle)
            | QueryKey::IsManifold(handle)
            | QueryKey::IsOrientable(handle)
            | QueryKey::IsClosed(handle)
            | QueryKey::IsConnected(handle)
            | QueryKey::IsBounded(handle)
            | QueryKey::EdgeLength(handle)
            | QueryKey::EdgeTangent(handle)
            | QueryKey::FaceNormal(handle)
            | QueryKey::FaceSurfaceKind(handle)
            | QueryKey::EdgeCurveKind(handle)
            | QueryKey::FaceAnalyticDatum(handle)
            | QueryKey::EdgeAnalyticDatum(handle)
            | QueryKey::ShapeLocalTolerance(handle)
            | QueryKey::OwnerBody(handle)
            | QueryKey::MomentOfInertia {
                handle,
                axis_bits: _,
            }
            | QueryKey::CenterOfMass {
                handle,
                density_bits: _,
            }
            | QueryKey::InertiaTensor {
                handle,
                density_bits: _,
            }
            | QueryKey::ClosestPointOnShape {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::PointOnShape {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
                tol_bits: _,
            }
            | QueryKey::Contains {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
                tol_bits: _,
            }
            | QueryKey::FaceNormalAt {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::CurveCurvatureAt {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::SurfaceCurvatureAt {
                handle,
                u_bits: _,
                v_bits: _,
            }
            | QueryKey::AdjacentFaces {
                shape: handle,
                face_index: _,
            }
            | QueryKey::AncestorFacesOfEdge {
                shape: handle,
                edge_index: _,
            }
            | QueryKey::SharedEdges {
                shape: handle,
                face_a: _,
                face_b: _,
            } => vec![*handle],
            QueryKey::Distance { from: a, to: b }
            | QueryKey::GeoEquiv {
                left: a,
                right: b,
                tol_bits: _,
            }
            | QueryKey::SurfaceAngle {
                face_a: a,
                face_b: b,
            }
            | QueryKey::MaxDeviation {
                actual: a,
                nominal: b,
                tolerance_bits: _,
            } => vec![*a, *b],
        }
    }

    pub(super) fn from_query(query: &GeometryQuery) -> Self {
        match query {
            GeometryQuery::Volume(id) => QueryKey::Volume(*id),
            GeometryQuery::SurfaceArea(id) => QueryKey::SurfaceArea(*id),
            GeometryQuery::Centroid(id) => QueryKey::Centroid(*id),
            GeometryQuery::BoundingBox(id) | GeometryQuery::ConservativeBoundingBox(id) => {
                QueryKey::BoundingBox(*id)
            }
            GeometryQuery::Distance { from, to } => {
                let (lo, hi) = normalize_distance_pair(*from, *to);
                QueryKey::Distance { from: lo, to: hi }
            }
            GeometryQuery::MomentOfInertia { handle, axis } => {
                debug_assert!(
                    !axis[0].is_nan() && !axis[1].is_nan() && !axis[2].is_nan(),
                    "MomentOfInertia axis contains NaN: {:?} — NaN bits break HashMap lookup",
                    axis
                );
                QueryKey::MomentOfInertia {
                    handle: *handle,
                    axis_bits: [axis[0].to_bits(), axis[1].to_bits(), axis[2].to_bits()],
                }
            }
            GeometryQuery::AdjacentFaces { shape, face_index } => QueryKey::AdjacentFaces {
                shape: *shape,
                face_index: *face_index,
            },
            GeometryQuery::AncestorFacesOfEdge { shape, edge_index } => {
                QueryKey::AncestorFacesOfEdge {
                    shape: *shape,
                    edge_index: *edge_index,
                }
            }
            GeometryQuery::SharedEdges {
                shape,
                face_a,
                face_b,
            } => QueryKey::SharedEdges {
                shape: *shape,
                face_a: *face_a,
                face_b: *face_b,
            },
            GeometryQuery::IsWatertight(id) => QueryKey::IsWatertight(*id),
            GeometryQuery::IsManifold(id) => QueryKey::IsManifold(*id),
            GeometryQuery::IsOrientable(id) => QueryKey::IsOrientable(*id),
            // θ conformance predicates (task #4171): hashed by handle alone.
            GeometryQuery::IsClosed(id) => QueryKey::IsClosed(*id),
            GeometryQuery::IsConnected(id) => QueryKey::IsConnected(*id),
            GeometryQuery::IsBounded(id) => QueryKey::IsBounded(*id),
            GeometryQuery::CenterOfMass { handle, density } => {
                let density_bits = density_bits(*density);
                QueryKey::CenterOfMass {
                    handle: *handle,
                    density_bits,
                }
            }
            GeometryQuery::InertiaTensor { handle, density } => {
                let density_bits = density_bits(*density);
                QueryKey::InertiaTensor {
                    handle: *handle,
                    density_bits,
                }
            }
            // Edge/face property queries from task 318: hashed by handle alone
            // (single-handle scalar/vector queries, no extra params to key on).
            GeometryQuery::EdgeLength(id) => QueryKey::EdgeLength(*id),
            GeometryQuery::EdgeTangent(id) => QueryKey::EdgeTangent(*id),
            GeometryQuery::FaceNormal(id) => QueryKey::FaceNormal(*id),
            // Geometry-kind classification queries from task 2658 (PRD line 78);
            // hashed by handle alone (no extra params).
            GeometryQuery::FaceSurfaceKind(id) => QueryKey::FaceSurfaceKind(*id),
            GeometryQuery::EdgeCurveKind(id) => QueryKey::EdgeCurveKind(*id),
            // ε: analytic-datum + local-tolerance queries hashed by their
            // single sub-shape handle (no extra params), parallel to the
            // FaceSurfaceKind / EdgeCurveKind classification arms.
            GeometryQuery::FaceAnalyticDatum(id) => QueryKey::FaceAnalyticDatum(*id),
            GeometryQuery::EdgeAnalyticDatum(id) => QueryKey::EdgeAnalyticDatum(*id),
            GeometryQuery::ShapeLocalTolerance(id) => QueryKey::ShapeLocalTolerance(*id),
            // Owner-body provenance from task 2658 (PRD line 81); hashed by
            // the child sub-handle alone.
            GeometryQuery::OwnerBody(id) => QueryKey::OwnerBody(*id),
            // Topology selectors from task 2324 (PRD §3.9). f64 fields hashed
            // via density_bits for ±0.0 canonicalisation + NaN debug-assert.
            GeometryQuery::ClosestPointOnShape { handle, px, py, pz } => {
                QueryKey::ClosestPointOnShape {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::PointOnShape {
                handle,
                px,
                py,
                pz,
                tolerance,
            } => QueryKey::PointOnShape {
                handle: *handle,
                px_bits: density_bits(*px),
                py_bits: density_bits(*py),
                pz_bits: density_bits(*pz),
                tol_bits: density_bits(*tolerance),
            },
            GeometryQuery::Contains {
                handle,
                px,
                py,
                pz,
                tolerance,
            } => QueryKey::Contains {
                handle: *handle,
                px_bits: density_bits(*px),
                py_bits: density_bits(*py),
                pz_bits: density_bits(*pz),
                tol_bits: density_bits(*tolerance),
            },
            GeometryQuery::GeoEquiv {
                left,
                right,
                tolerance,
            } => {
                let (lo, hi) = normalize_distance_pair(*left, *right);
                QueryKey::GeoEquiv {
                    left: lo,
                    right: hi,
                    tol_bits: density_bits(*tolerance),
                }
            }
            GeometryQuery::SurfaceAngle { face_a, face_b } => {
                let (lo, hi) = normalize_distance_pair(*face_a, *face_b);
                QueryKey::SurfaceAngle {
                    face_a: lo,
                    face_b: hi,
                }
            }
            GeometryQuery::FaceNormalAt { handle, px, py, pz } => {
                QueryKey::FaceNormalAt {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::CurveCurvatureAt { handle, px, py, pz } => {
                QueryKey::CurveCurvatureAt {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::SurfaceCurvatureAt { handle, u, v } => {
                QueryKey::SurfaceCurvatureAt {
                    handle: *handle,
                    u_bits: density_bits(*u),
                    v_bits: density_bits(*v),
                }
            }
            // ζ / C4: MaxDeviation keys both handles + tolerance (bit-keyed
            // via density_bits so ±0.0 canonicalises and NaN debug-asserts).
            GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance,
            } => QueryKey::MaxDeviation {
                actual: *actual,
                nominal: *nominal,
                tolerance_bits: density_bits(*tolerance),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_distance_pair_canonical_order() {
        let lo = GeometryHandleId(1);
        let hi = GeometryHandleId(5);

        // (high, low) → (low, high)
        assert_eq!(normalize_distance_pair(hi, lo), (lo, hi));
        // (low, high) → unchanged
        assert_eq!(normalize_distance_pair(lo, hi), (lo, hi));
        // equal IDs → (id, id)
        assert_eq!(normalize_distance_pair(lo, lo), (lo, lo));
    }

    #[test]
    fn density_bits_canonicalizes_signed_zero_and_passes_through_finite_values() {
        // +0.0 → 0u64
        assert_eq!(super::density_bits(0.0_f64), 0u64);
        // -0.0 → 0u64 (canonicalization invariant: -0.0 and +0.0 must produce the same key)
        assert_eq!(super::density_bits(-0.0_f64), 0u64);
        // Finite positive: bits must round-trip exactly
        assert_eq!(super::density_bits(1.0_f64), 1.0_f64.to_bits());
        // Realistic density value
        assert_eq!(super::density_bits(7850.0_f64), 7850.0_f64.to_bits());
        // Non-zero non-special: infinity is a valid f64 bit pattern (not NaN)
        assert_eq!(super::density_bits(f64::INFINITY), f64::INFINITY.to_bits());
    }
}
