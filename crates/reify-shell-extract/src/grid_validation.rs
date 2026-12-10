//! Shared Regular3D input validation for `reify-shell-extract` algorithms.
//!
//! This module holds the whole Regular3D structural invariant set — grid
//! kind, axis-vector lengths, non-empty axes, axis geometry and flat-data
//! length — that every entry point in this crate enforces through
//! [`validate_regular3d`] before it indexes the field.

use reify_ir::value::{SampledField, SampledGridKind};

/// Structural validation errors for Regular3D [`SampledField`] inputs,
/// shared across the algorithms in this crate.
///
/// Produced by [`validate_regular3d`]; converted to each algorithm's
/// error enum via `From<GridValidationError>` impls.
///
/// `#[non_exhaustive]` lets future variants be added without breaking
/// external exhaustive-match consumers.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum GridValidationError {
    /// The input [`SampledField`] is not 3D — only
    /// [`SampledGridKind::Regular3D`] is supported by the 3D algorithms
    /// in this crate.
    UnsupportedGridKind {
        /// The actual kind found on the input field.
        found: SampledGridKind,
    },
    /// One or more of `bounds_min` / `bounds_max` / `spacing` /
    /// `axis_grids` does not have length 3 on a `Regular3D` field.
    AxisLengthMismatch {
        /// Length of the supplied `bounds_min` vector.
        bounds_min_len: usize,
        /// Length of the supplied `bounds_max` vector.
        bounds_max_len: usize,
        /// Length of the supplied `spacing` vector.
        spacing_len: usize,
        /// Length of the supplied `axis_grids` vector.
        axis_grids_len: usize,
    },
    /// One axis's grid coordinate vector is empty.
    EmptyAxisGrid {
        /// Index of the offending axis (0 / 1 / 2 for x / y / z).
        axis: usize,
    },
    /// A per-axis geometry invariant is violated. Covers two related
    /// classes of caller-side construction error:
    ///
    /// - **Non-positive / non-finite spacing** (`!(spacing > 0.0 &&
    ///   spacing.is_finite())`): zero → divide-by-zero in
    ///   `sample_at_world`; negative → flipped index direction in
    ///   trilinear interpolation; NaN or ±Inf → NaN propagation through
    ///   fractional-index math. The `is_finite` guard in `sample_at_world`
    ///   would silently discard all of these as OOB rather than surfacing
    ///   them as a typed error.
    /// - **Inverted bounds** (`bounds_min > bounds_max`): `world_at_index`
    ///   and `sample_at_world` produce geometrically nonsensical results;
    ///   the `is_finite` guard masks them as OOB. (Equal bounds —
    ///   zero-extent axis — is allowed: a 1-voxel axis is a valid
    ///   degenerate-but-legal configuration.)
    ///
    /// Carries all four per-axis data fields so callers (and the Display
    /// impl) can determine which condition fired without sub-enum
    /// scaffolding.
    InvalidAxisGeometry {
        /// Index of the offending axis (0/1/2 for x/y/z).
        axis: usize,
        /// The `spacing` value on the offending axis.
        spacing: f64,
        /// The `bounds_min` value on the offending axis.
        bounds_min: f64,
        /// The `bounds_max` value on the offending axis.
        bounds_max: f64,
    },
    /// The flat `data` vector length does not match `nx * ny * nz`
    /// (where `nx/ny/nz = axis_grids[i].len()`). Defends the inner
    /// triple-nested loop's `sample_at_index` (a `data` read at
    /// [`SampledField::flat_index_3d`]) from a caller-side construction
    /// error that would otherwise produce an opaque out-of-bounds panic
    /// mid-iteration.
    DataLengthMismatch {
        /// The required flat-data length: `nx * ny * nz`.
        expected: usize,
        /// The actual length of `sdf.data`.
        found: usize,
    },
    /// The product `nx * ny * nz` (where `nx/ny/nz = axis_grids[i].len()`)
    /// overflows `usize` when computing the expected flat-data length.
    ///
    /// Defends the `DataLengthMismatch` check (and the downstream `data`
    /// reads at [`SampledField::flat_index_3d`]) from a wrapped-product
    /// false-positive: without this variant, an overflow would fall back to
    /// `unwrap_or(usize::MAX)` and surface as a spurious
    /// `DataLengthMismatch { expected: usize::MAX, found: actual }` — a
    /// confusing sentinel that lies about which condition
    /// fired. The dedicated variant carries the actual extent values so
    /// callers can report precisely why the product cannot fit in `usize`.
    AxisExtentsOverflow {
        /// Length of `axis_grids[0]`.
        nx: usize,
        /// Length of `axis_grids[1]`.
        ny: usize,
        /// Length of `axis_grids[2]`.
        nz: usize,
    },
}

impl std::fmt::Display for GridValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GridValidationError::UnsupportedGridKind { found } => write!(
                f,
                "reify-shell-extract requires a Regular3D SampledField input; \
                 got {found:?}"
            ),
            GridValidationError::AxisLengthMismatch {
                bounds_min_len,
                bounds_max_len,
                spacing_len,
                axis_grids_len,
            } => write!(
                f,
                "Regular3D SampledField axis-vector length mismatch: \
                 bounds_min has {bounds_min_len}, bounds_max has {bounds_max_len}, \
                 spacing has {spacing_len}, axis_grids has {axis_grids_len} \
                 (all four must be 3)"
            ),
            GridValidationError::EmptyAxisGrid { axis } => write!(
                f,
                "Regular3D SampledField axis_grids[{axis}] is empty \
                 (a non-empty per-axis grid is required)"
            ),
            GridValidationError::InvalidAxisGeometry {
                axis,
                spacing,
                bounds_min,
                bounds_max,
            } => {
                let sp_bad = !(spacing.is_finite() && *spacing > 0.0);
                let bn_bad =
                    !bounds_min.is_finite() || !bounds_max.is_finite() || bounds_min > bounds_max;
                match (sp_bad, bn_bad) {
                    (true, true) => write!(
                        f,
                        "Regular3D SampledField axis {axis} has invalid spacing {spacing} \
                         AND invalid bounds (bounds_min={bounds_min}, bounds_max={bounds_max}): \
                         spacing must be finite and positive; \
                         bounds must be finite and non-inverted"
                    ),
                    (true, false) => write!(
                        f,
                        "Regular3D SampledField axis {axis} has invalid spacing {spacing}: \
                         spacing must be finite and positive (got {spacing}); \
                         bounds_min={bounds_min}, bounds_max={bounds_max}"
                    ),
                    (false, true) => write!(
                        f,
                        "Regular3D SampledField axis {axis} has invalid bounds: \
                         bounds_min={bounds_min}, bounds_max={bounds_max} \
                         (bounds must be finite and bounds_min ≤ bounds_max; \
                         spacing={spacing})"
                    ),
                    (false, false) => write!(
                        f,
                        "Regular3D SampledField axis {axis}: no violation detected \
                         (spacing={spacing}, bounds_min={bounds_min}, \
                         bounds_max={bounds_max}) \
                         — variant was constructed outside the validator"
                    ),
                }
            }
            GridValidationError::DataLengthMismatch { expected, found } => write!(
                f,
                "Regular3D SampledField data length mismatch: \
                 expected {expected} values (nx*ny*nz) but found {found} \
                 (caller-side construction error: flat data does not match axis grid extents)"
            ),
            GridValidationError::AxisExtentsOverflow { nx, ny, nz } => write!(
                f,
                "Regular3D SampledField axis extents nx={nx}, ny={ny}, nz={nz} \
                 overflow usize when computing the flat data length nx*ny*nz \
                 (caller-side construction error: axis grid lengths are individually valid \
                 but their product cannot fit in usize)"
            ),
        }
    }
}

impl std::error::Error for GridValidationError {}

/// Validate that `sdf` is a structurally correct Regular3D [`SampledField`].
///
/// Checks in order:
/// 1. `sdf.kind == Regular3D` (returns [`GridValidationError::UnsupportedGridKind`])
/// 2. All four axis vectors have length 3 (returns [`GridValidationError::AxisLengthMismatch`])
/// 3. No `axis_grids[i]` is empty (returns [`GridValidationError::EmptyAxisGrid`])
/// 4. Every axis has finite, positive spacing and finite, non-inverted bounds
///    (returns [`GridValidationError::InvalidAxisGeometry`])
/// 5. `data.len() == nx * ny * nz` over the `axis_grids` extents (returns
///    [`GridValidationError::AxisExtentsOverflow`] when the product overflows,
///    else [`GridValidationError::DataLengthMismatch`])
///
/// Each check relies on the ones before it: (4) and (5) index the
/// 3-element vectors and the axis grids that (2) and (3) proved present.
pub(crate) fn validate_regular3d(sdf: &SampledField) -> Result<(), GridValidationError> {
    // (1) Reject non-3D inputs up front.
    if sdf.kind != SampledGridKind::Regular3D {
        return Err(GridValidationError::UnsupportedGridKind { found: sdf.kind });
    }

    // (2) Defend downstream indexing: Regular3D requires every axis vector
    // to have length 3.
    if sdf.bounds_min.len() != 3
        || sdf.bounds_max.len() != 3
        || sdf.spacing.len() != 3
        || sdf.axis_grids.len() != 3
    {
        return Err(GridValidationError::AxisLengthMismatch {
            bounds_min_len: sdf.bounds_min.len(),
            bounds_max_len: sdf.bounds_max.len(),
            spacing_len: sdf.spacing.len(),
            axis_grids_len: sdf.axis_grids.len(),
        });
    }

    // (3) Each axis grid must be non-empty.
    for (axis, axis_grid) in sdf.axis_grids.iter().enumerate() {
        if axis_grid.is_empty() {
            return Err(GridValidationError::EmptyAxisGrid { axis });
        }
    }

    // (4) Axis geometry. Spacing rule — the single predicate
    // `is_finite() && > 0.0` rejects zero (divide-by-zero in
    // sample_at_world), negative (flipped index direction), NaN and ±Inf
    // (NaN propagation through fractional-index math). Bound rule — rejects
    // non-finite bounds (NaN bounds bypass the `bmin > bmax` comparison via
    // IEEE-754 false return) and inverted bounds. Equal bounds (zero-extent,
    // single-voxel axis) stay legal: the crate doctests use that
    // configuration.
    for axis in 0..3 {
        let sp = sdf.spacing[axis];
        let bmin = sdf.bounds_min[axis];
        let bmax = sdf.bounds_max[axis];
        if !(sp.is_finite() && sp > 0.0 && bmin.is_finite() && bmax.is_finite() && bmin <= bmax) {
            return Err(GridValidationError::InvalidAxisGeometry {
                axis,
                spacing: sp,
                bounds_min: bmin,
                bounds_max: bmax,
            });
        }
    }

    // (5) The flat data vector covers exactly nx*ny*nz samples, so every
    // in-range `flat_index_3d` read is in bounds.
    validate_flat_data_length(
        sdf.axis_grids[0].len(),
        sdf.axis_grids[1].len(),
        sdf.axis_grids[2].len(),
        sdf.data.len(),
    )
}

/// Check that `data_len == nx * ny * nz`; see
/// [`GridValidationError::AxisExtentsOverflow`] for the overflow path and
/// [`GridValidationError::DataLengthMismatch`] for the mismatch path.
fn validate_flat_data_length(
    nx: usize,
    ny: usize,
    nz: usize,
    data_len: usize,
) -> Result<(), GridValidationError> {
    let expected = nx
        .checked_mul(ny)
        .and_then(|p| p.checked_mul(nz))
        .ok_or(GridValidationError::AxisExtentsOverflow { nx, ny, nz })?;
    if data_len != expected {
        return Err(GridValidationError::DataLengthMismatch {
            expected,
            found: data_len,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{GridValidationError, validate_flat_data_length, validate_regular3d};
    use reify_ir::value::{InterpolationKind, SampledField, SampledGridKind};
    use std::sync::atomic::AtomicBool;

    // ── Fixture helpers ───────────────────────────────────────────────────────

    /// Minimal valid Regular3D field: 3×3×3 at unit spacing, all φ = +1.
    fn minimal_3d_field() -> SampledField {
        SampledField {
            name: "test-3x3x3".to_string(),
            kind: SampledGridKind::Regular3D,
            bounds_min: vec![0.0, 0.0, 0.0],
            bounds_max: vec![2.0, 2.0, 2.0],
            spacing: vec![1.0, 1.0, 1.0],
            axis_grids: vec![
                vec![0.0, 1.0, 2.0],
                vec![0.0, 1.0, 2.0],
                vec![0.0, 1.0, 2.0],
            ],
            interpolation: InterpolationKind::Linear,
            data: vec![1.0; 27],
            oob_emitted: AtomicBool::new(false),
        }
    }

    /// 2×2×2 Regular3D field with the given per-axis spacing and bounds, so
    /// each axis-geometry test specifies only the one value it violates.
    fn geometry_test_field(
        spacing: [f64; 3],
        bounds_min: [f64; 3],
        bounds_max: [f64; 3],
    ) -> SampledField {
        SampledField {
            name: "test-geom".to_string(),
            kind: SampledGridKind::Regular3D,
            bounds_min: bounds_min.to_vec(),
            bounds_max: bounds_max.to_vec(),
            spacing: spacing.to_vec(),
            axis_grids: vec![vec![0.0, 1.0], vec![0.0, 1.0], vec![0.0, 1.0]],
            interpolation: InterpolationKind::Linear,
            data: vec![0.0; 8],
            oob_emitted: AtomicBool::new(false),
        }
    }

    fn one_d_field() -> SampledField {
        SampledField {
            name: "test-1d".to_string(),
            kind: SampledGridKind::Regular1D,
            bounds_min: vec![0.0],
            bounds_max: vec![2.0],
            spacing: vec![1.0],
            axis_grids: vec![vec![0.0, 1.0, 2.0]],
            interpolation: InterpolationKind::Linear,
            data: vec![1.0, -1.0, 1.0],
            oob_emitted: AtomicBool::new(false),
        }
    }

    fn two_d_field() -> SampledField {
        SampledField {
            name: "test-2d".to_string(),
            kind: SampledGridKind::Regular2D,
            bounds_min: vec![0.0, 0.0],
            bounds_max: vec![2.0, 2.0],
            spacing: vec![1.0, 1.0],
            axis_grids: vec![vec![0.0, 1.0, 2.0], vec![0.0, 1.0, 2.0]],
            interpolation: InterpolationKind::Linear,
            data: vec![1.0; 9],
            oob_emitted: AtomicBool::new(false),
        }
    }

    // ── validate_regular3d tests ──────────────────────────────────────────────

    /// A valid Regular3D field must return `Ok(())`.
    #[test]
    fn validate_regular3d_accepts_valid_field() {
        let sdf = minimal_3d_field();
        assert!(
            validate_regular3d(&sdf).is_ok(),
            "valid Regular3D field must pass validation"
        );
    }

    /// A Regular1D field must be rejected with `UnsupportedGridKind`.
    #[test]
    fn validate_regular3d_rejects_regular1d() {
        let sdf = one_d_field();
        let err = validate_regular3d(&sdf).expect_err("1D field must be rejected");
        assert_eq!(
            err,
            GridValidationError::UnsupportedGridKind {
                found: SampledGridKind::Regular1D
            }
        );
    }

    /// A Regular2D field must be rejected with `UnsupportedGridKind`.
    #[test]
    fn validate_regular3d_rejects_regular2d() {
        let sdf = two_d_field();
        let err = validate_regular3d(&sdf).expect_err("2D field must be rejected");
        assert_eq!(
            err,
            GridValidationError::UnsupportedGridKind {
                found: SampledGridKind::Regular2D
            }
        );
    }

    /// Regular3D field with `bounds_min.len() != 3` → `AxisLengthMismatch`.
    #[test]
    fn validate_regular3d_rejects_axis_length_mismatch() {
        let mut sdf = minimal_3d_field();
        sdf.bounds_min = vec![0.0]; // length 1, not 3
        let err = validate_regular3d(&sdf).expect_err("axis length mismatch must be rejected");
        assert_eq!(
            err,
            GridValidationError::AxisLengthMismatch {
                bounds_min_len: 1,
                bounds_max_len: 3,
                spacing_len: 3,
                axis_grids_len: 3,
            }
        );
    }

    /// Regular3D with `axis_grids[0] = []` → `EmptyAxisGrid { axis: 0 }`.
    #[test]
    fn validate_regular3d_rejects_empty_axis_grid() {
        let mut sdf = minimal_3d_field();
        sdf.axis_grids[0] = vec![]; // empty first axis
        let err = validate_regular3d(&sdf).expect_err("empty axis grid must be rejected");
        assert_eq!(err, GridValidationError::EmptyAxisGrid { axis: 0 });
    }

    /// Table-driven empty-axis-grid test covering all three axes (0, 1, 2).
    ///
    /// Pins that `validate_regular3d` reports the correct axis index from
    /// `enumerate()`. An off-by-one or mis-zip in the loop would be caught
    /// because the assertion message names the failing axis.
    #[test]
    fn validate_regular3d_rejects_empty_axis_grid_table_driven() {
        for axis in 0..3 {
            let mut sdf = minimal_3d_field();
            sdf.axis_grids[axis] = vec![];
            let err = validate_regular3d(&sdf)
                .expect_err(&format!("empty axis_grids[{axis}] must be rejected"));
            assert_eq!(
                err,
                GridValidationError::EmptyAxisGrid { axis },
                "axis_grids[{axis}] empty must report axis={axis}"
            );
        }
    }

    /// Table-driven axis-length-mismatch tests covering bounds_max, spacing,
    /// and axis_grids fields (bounds_min is already covered by
    /// `validate_regular3d_rejects_axis_length_mismatch`).
    ///
    /// Pins that the four `*_len` field assignments in `AxisLengthMismatch`
    /// are correct for each field. A future swap of field assignments would
    /// trip a named failing case.
    #[test]
    fn validate_regular3d_rejects_axis_length_mismatch_non_bounds_min() {
        // (field name, mutated sdf, expected error)
        type AxisLenCase = (&'static str, fn(&mut SampledField), GridValidationError);
        let cases: &[AxisLenCase] = &[
            (
                "bounds_max",
                |sdf| sdf.bounds_max = vec![2.0],
                GridValidationError::AxisLengthMismatch {
                    bounds_min_len: 3,
                    bounds_max_len: 1,
                    spacing_len: 3,
                    axis_grids_len: 3,
                },
            ),
            (
                "spacing",
                |sdf| sdf.spacing = vec![1.0],
                GridValidationError::AxisLengthMismatch {
                    bounds_min_len: 3,
                    bounds_max_len: 3,
                    spacing_len: 1,
                    axis_grids_len: 3,
                },
            ),
            (
                "axis_grids",
                |sdf| sdf.axis_grids = vec![vec![0.0, 1.0, 2.0]],
                GridValidationError::AxisLengthMismatch {
                    bounds_min_len: 3,
                    bounds_max_len: 3,
                    spacing_len: 3,
                    axis_grids_len: 1,
                },
            ),
        ];
        for (field, mutate, expected) in cases {
            let mut sdf = minimal_3d_field();
            mutate(&mut sdf);
            let err =
                validate_regular3d(&sdf).expect_err(&format!("{field} length-1 must be rejected"));
            assert_eq!(
                err, *expected,
                "{field} length-1 mismatch must report correct lengths in AxisLengthMismatch"
            );
        }
    }

    // ── axis-geometry tests ───────────────────────────────────────────────────

    /// Every finite-valued axis-geometry violation reports the FIRST offending
    /// axis with its exact spacing and bounds. Spacing must be finite and
    /// positive: zero divides by zero in `sample_at_world`, negative flips the
    /// index direction, ±Inf propagates NaN through fractional-index math.
    /// Bounds must be finite and non-inverted. The axis-1 and axis-2 cases pin
    /// that the per-axis loop reports the axis it found, not always 0.
    #[test]
    fn validate_regular3d_rejects_invalid_axis_geometry_with_exact_fields() {
        // (case, spacing, bounds_min, bounds_max, offending axis)
        type GeometryCase = (&'static str, [f64; 3], [f64; 3], [f64; 3], usize);
        let inf = f64::INFINITY;
        let cases: &[GeometryCase] = &[
            ("zero spacing", [0.0, 1.0, 1.0], [0.0; 3], [1.0; 3], 0),
            ("negative spacing", [-1.0, 1.0, 1.0], [0.0; 3], [1.0; 3], 0),
            ("+Inf spacing", [inf, 1.0, 1.0], [0.0; 3], [1.0; 3], 0),
            ("-Inf spacing", [-inf, 1.0, 1.0], [0.0; 3], [1.0; 3], 0),
            ("+Inf bounds_max", [1.0; 3], [0.0; 3], [inf, 1.0, 1.0], 0),
            ("-Inf bounds_min", [1.0; 3], [-inf, 0.0, 0.0], [1.0; 3], 0),
            (
                "inverted bounds",
                [1.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 1.0],
                0,
            ),
            (
                "zero spacing on axis 1",
                [1.0, 0.0, 1.0],
                [0.0; 3],
                [1.0; 3],
                1,
            ),
            (
                "inverted bounds on axis 2",
                [1.0; 3],
                [0.0, 0.0, 1.0],
                [1.0, 1.0, 0.0],
                2,
            ),
        ];
        for &(case, spacing, bounds_min, bounds_max, axis) in cases {
            let sdf = geometry_test_field(spacing, bounds_min, bounds_max);
            let err = validate_regular3d(&sdf).expect_err(&format!("{case} must be rejected"));
            assert_eq!(
                err,
                GridValidationError::InvalidAxisGeometry {
                    axis,
                    spacing: spacing[axis],
                    bounds_min: bounds_min[axis],
                    bounds_max: bounds_max[axis],
                },
                "{case}"
            );
        }
    }

    /// NaN spacing on axis 0 → `InvalidAxisGeometry`. Pattern-match plus
    /// `is_nan()`, because NaN != NaN under the derived `PartialEq`.
    #[test]
    fn validate_regular3d_rejects_nan_spacing() {
        let sdf = geometry_test_field([f64::NAN, 1.0, 1.0], [0.0; 3], [1.0; 3]);
        match validate_regular3d(&sdf) {
            Err(GridValidationError::InvalidAxisGeometry {
                axis: 0, spacing, ..
            }) if spacing.is_nan() => {}
            other => panic!(
                "expected InvalidAxisGeometry {{ axis: 0, spacing: NaN, .. }}, got {other:?}"
            ),
        }
    }

    /// NaN bounds_min on axis 0 → `InvalidAxisGeometry`. `NaN > x` is false
    /// under IEEE-754, so only the `is_finite()` half of the bound rule
    /// catches it.
    #[test]
    fn validate_regular3d_rejects_nan_bounds() {
        let sdf = geometry_test_field([1.0; 3], [f64::NAN, 0.0, 0.0], [1.0; 3]);
        match validate_regular3d(&sdf) {
            Err(GridValidationError::InvalidAxisGeometry {
                axis: 0,
                bounds_min,
                ..
            }) if bounds_min.is_nan() => {}
            other => panic!(
                "expected InvalidAxisGeometry {{ axis: 0, bounds_min: NaN, .. }}, got {other:?}"
            ),
        }
    }

    /// A zero-extent axis (bounds_min == bounds_max, one node per axis) is a
    /// degenerate but legal configuration: the crate doctests rely on it.
    #[test]
    fn validate_regular3d_accepts_zero_extent_axes() {
        let mut sdf = geometry_test_field([1.0; 3], [0.0; 3], [0.0; 3]);
        sdf.axis_grids = vec![vec![0.0], vec![0.0], vec![0.0]];
        sdf.data = vec![1.0];
        assert_eq!(validate_regular3d(&sdf), Ok(()));
    }

    // ── flat-data-length tests ────────────────────────────────────────────────

    /// 2×2×2 grid with one sample missing → `DataLengthMismatch { 8, 7 }`.
    #[test]
    fn validate_regular3d_rejects_data_one_short() {
        let mut sdf = geometry_test_field([1.0; 3], [0.0; 3], [1.0; 3]);
        sdf.data.pop();
        assert_eq!(
            validate_regular3d(&sdf),
            Err(GridValidationError::DataLengthMismatch {
                expected: 8,
                found: 7,
            })
        );
    }

    /// Non-cubic 3×4×5 grid with 59 samples → `DataLengthMismatch { 60, 59 }`,
    /// so the expected length is the product of three DIFFERENT extents.
    #[test]
    fn validate_regular3d_rejects_data_length_mismatch_on_asymmetric_extents() {
        let sdf = SampledField {
            name: "test-asymmetric-3x4x5".to_string(),
            kind: SampledGridKind::Regular3D,
            bounds_min: vec![0.0, 0.0, 0.0],
            bounds_max: vec![2.0, 3.0, 4.0],
            spacing: vec![1.0, 1.0, 1.0],
            axis_grids: vec![
                vec![0.0, 1.0, 2.0],
                vec![0.0, 1.0, 2.0, 3.0],
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
            ],
            interpolation: InterpolationKind::Linear,
            data: vec![0.0; 59],
            oob_emitted: AtomicBool::new(false),
        };
        assert_eq!(
            validate_regular3d(&sdf),
            Err(GridValidationError::DataLengthMismatch {
                expected: 60,
                found: 59,
            })
        );
    }

    /// Geometry is checked before data length: a field violating both reports
    /// the geometry error.
    #[test]
    fn validate_regular3d_reports_axis_geometry_before_data_length() {
        let mut sdf = geometry_test_field([0.0, 1.0, 1.0], [0.0; 3], [1.0; 3]);
        sdf.data.pop();
        assert_eq!(
            validate_regular3d(&sdf),
            Err(GridValidationError::InvalidAxisGeometry {
                axis: 0,
                spacing: 0.0,
                bounds_min: 0.0,
                bounds_max: 1.0,
            })
        );
    }

    /// Unit test of the flat-length helper: its overflow branch is unreachable
    /// through `validate_regular3d` without allocating three 2^22-node axis
    /// grids.
    #[test]
    fn validate_flat_data_length_routes_overflow_and_mismatch() {
        assert_eq!(validate_flat_data_length(2, 3, 4, 24), Ok(()));

        // 2^22 cubed = 2^66 overflows both 32- and 64-bit usize.
        let n = 1usize << 22;
        assert_eq!(
            validate_flat_data_length(n, n, n, 0),
            Err(GridValidationError::AxisExtentsOverflow {
                nx: n,
                ny: n,
                nz: n
            })
        );

        assert_eq!(
            validate_flat_data_length(2, 3, 4, 23),
            Err(GridValidationError::DataLengthMismatch {
                expected: 24,
                found: 23,
            })
        );
    }

    /// `AxisExtentsOverflow` Display names each of the three extents.
    #[test]
    fn axis_extents_overflow_display_includes_extent_values() {
        let msg = GridValidationError::AxisExtentsOverflow {
            nx: 3_000_000,
            ny: 4_000_000,
            nz: 5_000_000,
        }
        .to_string();
        for extent in ["3000000", "4000000", "5000000"] {
            assert!(
                msg.contains(extent),
                "AxisExtentsOverflow Display must include {extent}: {msg}"
            );
        }
    }
}
