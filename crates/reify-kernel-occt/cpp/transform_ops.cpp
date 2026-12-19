// Places or replicates an existing shape under rigid or affine transforms.
#include "occt_wrapper_internal.h"

// stdlib
#include <string>

// OCCT loft / offset / shell / thicken
#include <TopTools_ListOfShape.hxx>

// OCCT transforms
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <gp_Trsf.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

// OCCT BRep serialization
#include <BRepTools.hxx>

#include <sstream>
#include <cmath>
#include <stdexcept>

namespace occt {

/// Build a `gp_Trsf` from the 7-float `Transform3Props` POD.
///
/// Field order in `Transform3Props`: { qw, qx, qy, qz, tx, ty, tz }.
/// OCCT's `gp_Quaternion` constructor order is (x, y, z, w) — the mapping is explicit.
///
/// **Requires** a unit quaternion (`|q|² ∈ [1-1e-6, 1+1e-6]`). Passing a non-unit
/// quaternion would silently produce a non-rigid `gp_Trsf`, causing
/// `trsf.Inverted()` in the cheaper-by-topology branch to violate rigid-invariance.
/// Callers (e.g. kinematic-chain accumulators) must normalise before wrapping in
/// a `Transform3`; drift exceeding 1e-6 raises a `QueryError::QueryFailed`.
gp_Trsf build_trsf(const Transform3Props& t) {
    // Validate unit quaternion before handing to OCCT. Non-unit inputs produce
    // silently wrong transforms — better to fail loudly than return bad distances.
    const double norm_sq = t.qw * t.qw + t.qx * t.qx + t.qy * t.qy + t.qz * t.qz;
    constexpr double UNIT_QT_EPS = 1e-6;
    if (std::abs(norm_sq - 1.0) > UNIT_QT_EPS) {
        throw std::runtime_error(
            "build_trsf: non-unit quaternion (|q|^2 = " +
            std::to_string(norm_sq) + ", expected 1 +/- 1e-6); "
            "caller must normalise the quaternion before passing a Transform3");
    }
    // Quaternion order: OCCT is (x,y,z,w) — Transform3.qw last in the call.
    gp_Quaternion q(t.qx, t.qy, t.qz, t.qw);
    gp_Trsf trsf;
    trsf.SetRotation(q);
    trsf.SetTranslationPart(gp_Vec(t.tx, t.ty, t.tz));
    return trsf;
}

/// Apply `trsf` to `shape` via `BRepBuilderAPI_Transform(…, Standard_False)`.
///
/// Standard_False = location-only path: the result shares the source TShape and
/// encodes the rigid isometry solely via TopLoc_Location — a lightweight,
/// non-destructive operation that preserves the round-trip invariant
/// (T ∘ T⁻¹ = identity, no float-drift accumulation across repeated applications).
/// The returned shape shares topology pointers with the original.
///
/// Multi-instance deduplication (when multiple placed bodies sharing one source
/// TShape are emitted into one STEP compound) is handled by `make_compound` via
/// BRepBuilderAPI_Copy — NOT here.  This keeps all callers (apply_transform_to_shape,
/// dist_with_pre_compose) on the lightweight location-only path.
TopoDS_Shape apply_location_trsf(const TopoDS_Shape& shape, const gp_Trsf& trsf) {
    BRepBuilderAPI_Transform xform(shape, trsf, Standard_False);
    xform.Build();
    if (!xform.IsDone()) {
        throw std::runtime_error("BRepBuilderAPI_Transform failed");
    }
    return xform.Shape();
}

std::unique_ptr<OcctShape> apply_transform_to_shape(
    const OcctShape& shape,
    const Transform3Props& t)
{
    return wrap_occt_call("apply_transform_to_shape", [&]() {
        // build_trsf validates the unit-quaternion invariant (|q|² ∈ [1±1e-6])
        // and throws std::runtime_error on violation; that error is caught by
        // wrap_occt_call and surfaced as a cxx::Exception with the same message.
        //
        // Delegates to apply_location_trsf (Standard_False / location-only).
        // See apply_location_trsf for the full rationale: shared TShape,
        // round-trip invariant, and multi-instance bake deferred to make_compound.
        const gp_Trsf trsf = build_trsf(t);
        auto result = std::make_unique<OcctShape>();
        result->shape = apply_location_trsf(shape.shape, trsf);
        return result;
    });
}

bool shapes_share_tshape(const OcctShape& a, const OcctShape& b) {
    // TopoDS_Shape::IsPartner returns true iff the two shapes share the same
    // underlying TShape (ignoring location and orientation).  This is the
    // tolerance-free TShape-identity predicate — distinct from IsSame (which
    // also checks location) and IsEqual (which also checks orientation).
    // Used by apply_transform_integration.rs section (g) to assert that
    // Standard_False (location-only) leaves the source TShape intact.
    return a.shape.IsPartner(b.shape);
}

std::unique_ptr<OcctShape> translate_shape(const OcctShape& shape, double dx, double dy, double dz) {
    return wrap_occt_call("translate_shape", [&]() {
        gp_Trsf trsf;
        trsf.SetTranslation(gp_Vec(dx, dy, dz));
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (translate) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

// ANGULAR UNIT CONTRACT for every rotation/revolution entry point in the
// wrapper units that share occt_wrapper_internal.h
// (INV-AD-4; #6184; docs/prds/v0_6/angle-dimension-completion.md).
//
// `angle_rad` arrives from reify's IR as SI RADIANS and is consumed here with
// NO conversion, because OCCT's angular convention is radians universally:
// `gp_Trsf::SetRotation(axis, angle)` and `BRepPrimAPI_MakeRevol(profile, axis,
// angle)` both read radians. The reify-side `_rad` name and the OCCT-side
// expectation therefore AGREE — and that agreement is the boundary declaration,
// not an accident of both sides happening to pick the same unit.
//
// Contrast the two neighbouring conventions, so the reader does not
// over-generalise from this one:
//   - LENGTHS also cross this bridge unscaled (model space is SI metres), but
//     ARE rescaled x1000 by the STEP writer at export time. Angles are not
//     rescaled anywhere, because rad = 1 by SI coherence.
//   - SolveSpace is the one genuine DEGREE crossing in the tree
//     (`SLVS_C_ANGLE` reads `valA` in degrees); see
//     `crates/reify-constraints/src/solvespace.rs`. Nothing in THOSE units is in
//     degrees.
//
// `rotate_around_shape` and `make_revolve_with_history` carry the same
// contract; this is the one place it is written out.
std::unique_ptr<OcctShape> rotate_shape(const OcctShape& shape, double ax, double ay, double az, double angle_rad) {
    return wrap_occt_call("rotate_shape", [&]() {
        gp_Ax1 axis(gp_Pnt(0, 0, 0), gp_Dir(ax, ay, az));
        gp_Trsf trsf;
        trsf.SetRotation(axis, angle_rad);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (rotate) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> scale_shape(const OcctShape& shape, double factor, double cx, double cy, double cz) {
    return wrap_occt_call("scale_shape", [&]() {
        gp_Trsf trsf;
        trsf.SetScale(gp_Pnt(cx, cy, cz), factor);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (scale) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

// `angle_rad` is SI radians, consumed unconverted — see the ANGULAR UNIT
// CONTRACT on `rotate_shape` above (#6184).
std::unique_ptr<OcctShape> rotate_around_shape(const OcctShape& shape,
    double px, double py, double pz,
    double ax, double ay, double az,
    double angle_rad) {
    return wrap_occt_call("rotate_around_shape", [&]() {
        // gp_Ax1 defines an axis through a point with a direction.
        // trsf.SetRotation(axis, angle) then rotates around that axis,
        // correctly handling the non-origin pivot point.
        gp_Ax1 axis(gp_Pnt(px, py, pz), gp_Dir(ax, ay, az));
        gp_Trsf trsf;
        trsf.SetRotation(axis, angle_rad);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (rotate_around) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> gtransform_shape(const OcctShape& shape,
    double m00, double m01, double m02,
    double m10, double m11, double m12,
    double m20, double m21, double m22,
    double tx, double ty, double tz) {
    return wrap_occt_call("gtransform_shape", [&]() {
        // Reject singular linear part before dispatch: BRepBuilderAPI_GTransform on a
        // det=0 gp_GTrsf can silently emit a zero-volume / non-manifold shape without
        // marking IsDone() false, producing hard-to-diagnose downstream failures.
        // Cofactor expansion along row 0:
        const double det =
            m00 * (m11 * m22 - m12 * m21)
          - m01 * (m10 * m22 - m12 * m20)
          + m02 * (m10 * m21 - m11 * m20);
        // Scale-invariant singularity guard: compare |det| against the Hadamard bound
        // (product of row magnitudes) rather than an absolute threshold.
        //
        // Motivation: det scales as the cube of the matrix entries, so an absolute floor
        // (e.g. 1e-12) wrongly rejects legitimately non-singular small-scale matrices.
        // For example, diag(1e-5, 1e-5, 1e-5) has det=1e-15 < 1e-12 but is perfectly
        // non-singular; a uniform scale of 1e-4 would also be falsely flagged.
        //
        // |det(M)| / (||row0|| · ||row1|| · ||row2||) ∈ [0, 1] by Hadamard's inequality;
        // → 0 iff M is rank-deficient.  We reject when this relative ratio is < 1e-12.
        // If any row has zero magnitude (hadamard == 0.0), M is trivially rank-deficient.
        const double row0_norm = std::sqrt(m00*m00 + m01*m01 + m02*m02);
        const double row1_norm = std::sqrt(m10*m10 + m11*m11 + m12*m12);
        const double row2_norm = std::sqrt(m20*m20 + m21*m21 + m22*m22);
        const double hadamard  = row0_norm * row1_norm * row2_norm;
        if (hadamard == 0.0 || std::abs(det) < 1e-12 * hadamard) {
            std::ostringstream oss;
            oss << "linear part is singular (det=" << det << ")";
            throw std::runtime_error(oss.str());
        }
        // Build gp_GTrsf from 3×3 linear matrix (row-major) + translation XYZ.
        gp_Mat linear(m00, m01, m02,
                      m10, m11, m12,
                      m20, m21, m22);
        gp_XYZ translation(tx, ty, tz);
        gp_GTrsf gtrsf(linear, translation);
        BRepBuilderAPI_GTransform gtransform(shape.shape, gtrsf, /*Copy=*/true);
        gtransform.Build();
        if (!gtransform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_GTransform failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = gtransform.Shape();
        // BRepBuilderAPI_GTransform has no copy-mesh switch: BRepTools_GTrsfModification
        // carries the source's triangulation and polygons onto the result even though it
        // rewrites every analytic surface as a B-spline. A source tessellated first thus
        // yields a result BRepCheck_Analyzer rejects and whose re-tessellation silently
        // reuses the carried mesh. Dropping it matches the theCopyMesh=false default of
        // BRepBuilderAPI_Transform, which every gp_Trsf transform here relies on (#6652).
        ::BRepTools::Clean(result->shape);
        return result;
    });
}

std::unique_ptr<OcctShape> mirror_shape(const OcctShape& shape,
    double ox, double oy, double oz,
    double nx, double ny, double nz) {
    return wrap_occt_call("mirror_shape", [&]() {
        gp_Ax2 mirror_plane(gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz));
        gp_Trsf trsf;
        trsf.SetMirror(mirror_plane);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (mirror) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> linear_pattern(const OcctShape& shape,
    double dx, double dy, double dz,
    uint32_t count, double spacing,
    const BooleanProgressPort& port) {
    return wrap_occt_call("linear_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (count < 1) {
            throw std::runtime_error("linear_pattern: count must be >= 1");
        }
        // Normalize direction
        double mag = std::sqrt(dx*dx + dy*dy + dz*dz);
        if (mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern: direction must be non-zero");
        }
        double ndx = dx / mag, ndy = dy / mag, ndz = dz / mag;

        // Build every instance (original at index 0, then each translated copy)
        // into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 1; i < count; ++i) {
            double dist = spacing * static_cast<double>(i);
            gp_Trsf trsf;
            trsf.SetTranslation(gp_Vec(ndx * dist, ndy * dist, ndz * dist));
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("linear_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> linear_pattern_2d(const OcctShape& shape,
    double dx1, double dy1, double dz1,
    uint32_t count1, double spacing1,
    double dx2, double dy2, double dz2,
    uint32_t count2, double spacing2,
    const BooleanProgressPort& port) {
    return wrap_occt_call("linear_pattern_2d", [&]() {
        BooleanBuildProgress progress(port);
        if (count1 < 1) {
            throw std::runtime_error("linear_pattern_2d: count1 must be >= 1");
        }
        if (count2 < 1) {
            throw std::runtime_error("linear_pattern_2d: count2 must be >= 1");
        }
        // Normalize direction 1
        double mag1 = std::sqrt(dx1*dx1 + dy1*dy1 + dz1*dz1);
        if (mag1 < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern_2d: direction1 must be non-zero");
        }
        double ndx1 = dx1 / mag1, ndy1 = dy1 / mag1, ndz1 = dz1 / mag1;

        // Normalize direction 2
        double mag2 = std::sqrt(dx2*dx2 + dy2*dy2 + dz2*dz2);
        if (mag2 < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern_2d: direction2 must be non-zero");
        }
        double ndx2 = dx2 / mag2, ndy2 = dy2 / mag2, ndz2 = dz2 / mag2;

        // Build every grid instance (original at index 0, then each translated
        // copy) into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 0; i < count1; ++i) {
            for (uint32_t j = 0; j < count2; ++j) {
                if (i == 0 && j == 0) continue; // original already appended
                double tx = static_cast<double>(i) * spacing1 * ndx1
                          + static_cast<double>(j) * spacing2 * ndx2;
                double ty = static_cast<double>(i) * spacing1 * ndy1
                          + static_cast<double>(j) * spacing2 * ndy2;
                double tz = static_cast<double>(i) * spacing1 * ndz1
                          + static_cast<double>(j) * spacing2 * ndz2;
                gp_Trsf trsf;
                trsf.SetTranslation(gp_Vec(tx, ty, tz));
                BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
                transform.Build();
                if (!transform.IsDone()) {
                    throw std::runtime_error("linear_pattern_2d: transform failed");
                }
                instances.Append(transform.Shape());
            }
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> circular_pattern(const OcctShape& shape,
    double ox, double oy, double oz,
    double ax, double ay, double az,
    uint32_t count, double total_angle,
    const BooleanProgressPort& port) {
    return wrap_occt_call("circular_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (count < 1) {
            throw std::runtime_error("circular_pattern: count must be >= 1");
        }
        gp_Ax1 axis(gp_Pnt(ox, oy, oz), gp_Dir(ax, ay, az));

        // Build every instance (original at index 0, then each rotated copy)
        // into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 1; i < count; ++i) {
            double angle_i = total_angle * static_cast<double>(i) / static_cast<double>(count);
            gp_Trsf trsf;
            trsf.SetRotation(axis, angle_i);
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("circular_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> arbitrary_pattern(const OcctShape& shape,
    const rust::Vec<double>& flat_transforms, uint32_t num_transforms,
    const BooleanProgressPort& port) {
    return wrap_occt_call("arbitrary_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (num_transforms == 0) {
            throw std::runtime_error("arbitrary_pattern: num_transforms must be > 0");
        }
        if (flat_transforms.size() != static_cast<size_t>(num_transforms) * 7) {
            throw std::runtime_error("arbitrary_pattern: flat_transforms.size() != num_transforms * 7");
        }

        // Build every instance (original at index 0, then each transformed
        // copy) into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 0; i < num_transforms; ++i) {
            // Stride-7 per-instance rigid transform: [qw,qx,qy,qz,tx,ty,tz]
            // (same field order as Transform3Props / build_trsf).
            const Transform3Props props{
                flat_transforms[i * 7 + 0],
                flat_transforms[i * 7 + 1],
                flat_transforms[i * 7 + 2],
                flat_transforms[i * 7 + 3],
                flat_transforms[i * 7 + 4],
                flat_transforms[i * 7 + 5],
                flat_transforms[i * 7 + 6],
            };
            const gp_Trsf trsf = build_trsf(props);
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("arbitrary_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

} // namespace occt
