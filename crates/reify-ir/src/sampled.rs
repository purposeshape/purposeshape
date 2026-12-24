//! Shared axis-grid utilities for sampled fields.
//!
//! Both `reify-eval` (user-defined `sampled` field sources) and
//! `reify-kernel-openvdb` (imported OpenVDB grids) need the same
//! axis-grid builder.  This module is the single canonical home so
//! that the two call-sites share one implementation and one cap constant.
//!
//! It is also the single home of the `Regular3D` data layout:
//! [`flat_index_3d`] states where node `(i, j, k)` sits in
//! [`SampledField::data`], and [`SampledField::at_3d`] and
//! [`SampledField::from_fn_3d`] read and write through it, so no caller
//! restates the order.

use crate::value::{InterpolationKind, SampledField, SampledGridKind};
use std::sync::atomic::AtomicBool;

/// Ordinal of node `idx = [i, j, k]` in a `Regular3D` grid holding
/// `counts = [ni, nj, nk]` nodes per axis.
///
/// Axis 0 is outermost and axis 2 varies fastest:
/// `i * nj * nk + j * nk + k`. In a field holding one value per node the
/// ordinal is the value's position in the data; a field interleaving
/// `stride` components per node starts node `idx`'s components at
/// `ordinal * stride`.
#[inline]
pub fn flat_index_3d(counts: [usize; 3], idx: [usize; 3]) -> usize {
    debug_assert!(
        idx.iter().zip(counts).all(|(&n, count)| n < count),
        "flat_index_3d: index {idx:?} is out of range for counts {counts:?}"
    );
    let [_, nj, nk] = counts;
    let [i, j, k] = idx;
    i * nj * nk + j * nk + k
}

impl SampledField {
    /// Ordinal of node `idx`, by [`flat_index_3d`] over this field's per-axis
    /// node counts. It is the node's position in [`SampledField::data`] only
    /// when the field holds one value per node; an interleaved field's
    /// components for the node start at `self.flat_index_3d(idx) * stride`.
    ///
    /// # Panics
    ///
    /// When the field does not hold exactly three axis grids.
    #[inline]
    pub fn flat_index_3d(&self, idx: [usize; 3]) -> usize {
        let [x, y, z] = self.axis_grids.as_slice() else {
            panic!(
                "SampledField::flat_index_3d: field `{}` is {:?} with {} axis grids, not 3",
                self.name,
                self.kind,
                self.axis_grids.len()
            );
        };
        flat_index_3d([x.len(), y.len(), z.len()], idx)
    }

    /// The sample stored at node `idx` of a three-axis field holding one value
    /// per node. An interleaved field has no single sample per node: read its
    /// components from `self.flat_index_3d(idx) * stride` instead.
    #[inline]
    pub fn at_3d(&self, idx: [usize; 3]) -> f64 {
        debug_assert!(
            self.data.len() == self.node_count(),
            "SampledField::at_3d: field `{}` holds {} data values for {} nodes, \
             not one value per node",
            self.name,
            self.data.len(),
            self.node_count()
        );
        self.data[self.flat_index_3d(idx)]
    }

    fn node_count(&self) -> usize {
        self.axis_grids.iter().map(Vec::len).product()
    }

    /// A `Regular3D`, linearly interpolated field of `counts[a]` nodes along
    /// axis `a`, starting at `origin[a]` and `spacing[a]` apart, holding
    /// `phi` at every node's world position.
    ///
    /// # Panics
    ///
    /// When any count is zero.
    pub fn from_fn_3d(
        name: impl Into<String>,
        origin: [f64; 3],
        spacing: [f64; 3],
        counts: [usize; 3],
        mut phi: impl FnMut([f64; 3]) -> f64,
    ) -> SampledField {
        assert!(
            counts.iter().all(|&count| count >= 1),
            "SampledField::from_fn_3d: every axis needs at least one node, got counts {counts:?}"
        );
        let axis_grids: Vec<Vec<f64>> = (0..3)
            .map(|a| {
                (0..counts[a])
                    .map(|n| origin[a] + n as f64 * spacing[a])
                    .collect()
            })
            .collect();
        let mut data = vec![0.0; counts.iter().product()];
        for (i, &x) in axis_grids[0].iter().enumerate() {
            for (j, &y) in axis_grids[1].iter().enumerate() {
                for (k, &z) in axis_grids[2].iter().enumerate() {
                    data[flat_index_3d(counts, [i, j, k])] = phi([x, y, z]);
                }
            }
        }
        SampledField {
            name: name.into(),
            kind: SampledGridKind::Regular3D,
            bounds_min: origin.to_vec(),
            bounds_max: axis_grids.iter().map(|grid| grid[grid.len() - 1]).collect(),
            spacing: spacing.to_vec(),
            axis_grids,
            interpolation: InterpolationKind::Linear,
            data,
            oob_emitted: AtomicBool::new(false),
        }
    }

    /// Whether `self` and `other` sample the same physical grid: equal kind,
    /// interpolation, bounds, spacing and axis grids, with floats compared by
    /// bit pattern as `PartialEq` does (`+0.0` and `-0.0` differ, same-bit
    /// NaNs match).
    ///
    /// The predicate ignores `name`, `data` and `oob_emitted`, so a caller
    /// that needs equal payload lengths checks `data.len()` itself.
    pub fn same_grid(&self, other: &SampledField) -> bool {
        let SampledField {
            name: _,
            kind,
            bounds_min,
            bounds_max,
            spacing,
            axis_grids,
            interpolation,
            data: _,
            oob_emitted: _,
        } = self;
        *kind == other.kind
            && *interpolation == other.interpolation
            && floats_bit_eq(bounds_min, &other.bounds_min)
            && floats_bit_eq(bounds_max, &other.bounds_max)
            && floats_bit_eq(spacing, &other.spacing)
            && axis_grids.len() == other.axis_grids.len()
            && axis_grids
                .iter()
                .zip(&other.axis_grids)
                .all(|(axis, other_axis)| floats_bit_eq(axis, other_axis))
    }

    /// A field named `name` holding `data` on this field's grid, with a fresh
    /// out-of-bounds warning flag. `data` may hold a different number of
    /// components per node than `self.data` does, but on a grid with nodes it
    /// must hold a whole number of them (a debug assertion).
    pub fn with_data(&self, name: impl Into<String>, data: Vec<f64>) -> SampledField {
        let name = name.into();
        let node_count: usize = self.axis_grids.iter().map(Vec::len).product();
        debug_assert!(
            node_count == 0 || data.len().is_multiple_of(node_count),
            "SampledField::with_data({name:?}): {} values are not a whole number of \
             components for each of {node_count} grid nodes",
            data.len(),
        );
        SampledField {
            name,
            kind: self.kind,
            bounds_min: self.bounds_min.clone(),
            bounds_max: self.bounds_max.clone(),
            spacing: self.spacing.clone(),
            axis_grids: self.axis_grids.clone(),
            interpolation: self.interpolation,
            data,
            oob_emitted: AtomicBool::new(false),
        }
    }
}

fn floats_bit_eq(xs: &[f64], ys: &[f64]) -> bool {
    xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Maximum number of intervals allowed per axis in [`linspace_inclusive`].
///
/// A legitimately-finite but enormous combination such as
/// `bounds_min = 0.0`, `bounds_max = 1e308`, `spacing = 1.0` would
/// make `(span / spacing).round() as usize` saturate on overflow and
/// attempt to allocate an astronomically large `Vec`.  This constant
/// provides a hard upper bound that rejects such inputs before any
/// allocation occurs.
///
/// 10 million intervals ≈ 80 MB for `Vec<f64>` per axis, which is large
/// but still physically meaningful for scientific datasets (e.g. a 1 mm
/// resolution 10 km grid).  Callers that exceed this limit should treat
/// it as a configuration error and surface a user-facing diagnostic.
///
/// # `cfg(test)` note
///
/// Within `reify-types`'s own unit tests, this constant is set to `8`
/// to keep cap-boundary tests fast (< 1 µs instead of ~500 ms for
/// the 10 M allocation).  Downstream crates (`reify-eval`,
/// `reify-kernel-openvdb`) compile `reify-types` without `cfg(test)`,
/// so they always see the production cap (`10_000_000`).
#[cfg(not(test))]
pub const LINSPACE_MAX_INTERVALS: usize = 10_000_000;

/// # ⚠ WARNING — test-only shrunk cap
///
/// This `cfg(test)` override sets `LINSPACE_MAX_INTERVALS` to `8` **only**
/// inside `reify-types`'s own unit-test binary.  The value is intentionally
/// small to keep the cap-boundary tests fast (< 1 µs instead of ~500 ms for
/// the 10 M allocation).
///
/// The `cap_boundary_*` tests in `mod tests` at the bottom of this file are
/// the legitimate consumers — they treat `LINSPACE_MAX_INTERVALS` as a
/// **symbolic boundary value** and never compare it to the literal
/// `10_000_000` or depend on its magnitude.
///
/// **If you add a new `reify-types` test that references `LINSPACE_MAX_INTERVALS`
/// by name, you MUST follow one of these patterns:**
///
/// - **Hardcode** the expected value your test cares about (e.g. write
///   `assert_eq!(result, 10_000_000)` rather than
///   `assert_eq!(result, LINSPACE_MAX_INTERVALS)`), or
/// - **Gate** on the production cap explicitly (e.g. declare a local
///   `const PROD_CAP: usize = 10_000_000;` with an explanatory comment).
///
/// Do **not** compare `LINSPACE_MAX_INTERVALS` against the literal
/// `10_000_000` inside a `#[cfg(test)]` context or otherwise rely on the
/// production magnitude — the constant silently resolves to `8` there.
///
/// Downstream crates (`reify-eval`, `reify-kernel-openvdb`) compile
/// `reify-types` without `cfg(test)`, so they always see the production
/// cap (`10_000_000`).
#[cfg(test)]
pub const LINSPACE_MAX_INTERVALS: usize = 8;

/// Reason why [`linspace_inclusive`] rejected its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinspaceError {
    /// The computed interval count exceeds [`LINSPACE_MAX_INTERVALS`].
    ///
    /// Carries the **finite** computed count so callers can embed it in a
    /// user-facing diagnostic (e.g. "requires 11 000 000 grid intervals,
    /// exceeds the 10 000 000 interval cap") without recomputing it.
    ///
    /// This variant is only returned when the span/spacing ratio is strictly
    /// less than `usize::MAX as f64` (= 2^64 on 64-bit targets), so the
    /// cast to `usize` is exact and the count fits in a `usize`.
    Excessive {
        /// The computed interval count.  Guaranteed to be
        /// `> LINSPACE_MAX_INTERVALS` and representable as a finite `usize`.
        n_intervals: usize,
    },
    /// `(stop - start) / spacing` exceeds `usize::MAX as f64`.
    ///
    /// The interval count cannot be meaningfully represented as a `usize`,
    /// so no numeric payload is carried — embedding a saturated `usize::MAX`
    /// in a user-facing diagnostic would falsely imply a precise (though
    /// absurd) count.  Distinct from [`LinspaceError::Excessive`], which
    /// always carries a valid finite count.
    Overflow,
}

/// Inclusive linspace from `start` to `stop` with step `spacing`.
///
/// Produces `[start, start+spacing, …, stop]` (or as close as
/// `round((stop-start)/spacing)` admits).  Returns `Ok([start])` for
/// degenerate-but-valid inputs (non-positive spacing or `stop < start`).
///
/// # Errors
///
/// - [`LinspaceError::Overflow`] — when `(stop - start) / spacing` exceeds
///   `usize::MAX as f64`.  The count is not representable; callers should
///   emit a distinct "overflow" diagnostic rather than a cap-exceeded one.
/// - [`LinspaceError::Excessive`] — when the computed interval count exceeds
///   [`LINSPACE_MAX_INTERVALS`] but still fits in a `usize`.  The finite
///   count is embedded in the error for use in user-facing diagnostics.
///
/// # Why this lives in `reify-types`
///
/// This is the single canonical implementation for the two downstream
/// sampled-field call sites (`reify-eval::build_sampled_field` and
/// `reify-kernel-openvdb::lower_to_sampled`).  Each call site maps
/// `LinspaceError` to its own domain error convention.
///
/// # Defensive properties
///
/// The `spacing <= 0.0 || !is_finite()` and `span < 0.0` branches are
/// defense-in-depth.  Both downstream call sites pre-flight-check
/// finite/positive spacing before calling this helper.  They remain here
/// so this function stays safe to call from any future site that might not
/// run the same pre-flight checks.
pub fn linspace_inclusive(start: f64, stop: f64, spacing: f64) -> Result<Vec<f64>, LinspaceError> {
    // Defense-in-depth: callers pre-flight-check these, but we guard here too.
    if spacing <= 0.0 || !spacing.is_finite() || !start.is_finite() || !stop.is_finite() {
        return Ok(vec![start]);
    }
    let span = stop - start;
    if span < 0.0 {
        return Ok(vec![start]);
    }
    // Detect overflow BEFORE the `as usize` cast.
    //
    // On 64-bit platforms, `usize::MAX as f64` rounds UP to 2^64 (the nearest
    // representable f64 ≥ usize::MAX, since f64 has only a 53-bit mantissa and
    // 2^64-1 is not exactly representable).  Using `>=` therefore catches both:
    //   • ratio == 2^64 exactly — `2^64 as usize` would saturate to usize::MAX
    //   • ratio > 2^64 — plainly overflows
    // Values below 2^64 produce valid, finite usize values via `as usize`; the
    // largest representable f64 below 2^64 is 2^64 - 2048, which still greatly
    // exceeds the production cap (10 M) and is caught by the Excessive branch.
    let ratio = span / spacing;
    if ratio >= usize::MAX as f64 {
        return Err(LinspaceError::Overflow);
    }
    // Round to nearest integer to avoid floating-point cliff effects:
    // e.g. (2.0 - 0.0) / 1.0 may evaluate to 1.999… which .floor() → 1,
    // producing [0.0, 1.0] instead of [0.0, 1.0, 2.0].
    let n_intervals = ratio.round() as usize;
    if n_intervals > LINSPACE_MAX_INTERVALS {
        return Err(LinspaceError::Excessive { n_intervals });
    }
    Ok((0..=n_intervals)
        .map(|i| start + (i as f64) * spacing)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{LINSPACE_MAX_INTERVALS, LinspaceError, linspace_inclusive};

    #[test]
    fn basic_linspace() {
        let v = linspace_inclusive(0.0, 2.0, 1.0).expect("should not be capped");
        assert_eq!(v, vec![0.0, 1.0, 2.0]);
    }

    #[test]
    fn degenerate_negative_span() {
        // stop < start → degenerate; returns [start]
        let v = linspace_inclusive(1.0, 0.0, 1.0).expect("degenerate is Ok");
        assert_eq!(v, vec![1.0]);
    }

    #[test]
    fn degenerate_non_positive_spacing() {
        // spacing <= 0 → degenerate; returns [start]
        let v = linspace_inclusive(0.0, 1.0, -1.0).expect("degenerate is Ok");
        assert_eq!(v, vec![0.0]);
    }

    #[test]
    fn cap_overflow_returns_overflow_variant() {
        // bounds_min=0.0, bounds_max=1e308, spacing=1.0 → ratio overflows usize
        assert!(matches!(
            linspace_inclusive(0.0, 1e308, 1.0),
            Err(LinspaceError::Overflow)
        ));
    }

    #[test]
    fn cap_boundary_just_under() {
        // start=0.0, stop=LINSPACE_MAX_INTERVALS as f64, spacing=1.0
        // → n_intervals == LINSPACE_MAX_INTERVALS exactly → should be Ok.
        // With cfg(test) cap = 8: allocates 9 f64 (< 100 bytes) instead of ~80 MB.
        let stop = LINSPACE_MAX_INTERVALS as f64;
        let v = linspace_inclusive(0.0, stop, 1.0).expect("exactly at cap should be Ok");
        assert_eq!(v.len(), LINSPACE_MAX_INTERVALS + 1);
    }

    #[test]
    fn cap_boundary_just_over() {
        // n_intervals == LINSPACE_MAX_INTERVALS + 1 → Err(Excessive).
        // Guards against an off-by-one flip from `>` to `>=` in the cap check.
        let result = linspace_inclusive(0.0, (LINSPACE_MAX_INTERVALS + 1) as f64, 1.0);
        assert!(
            matches!(result, Err(LinspaceError::Excessive { n_intervals }) if n_intervals == LINSPACE_MAX_INTERVALS + 1)
        );
    }

    #[test]
    fn cap_excessive_n_intervals_is_finite_when_just_over_cap() {
        // Pins that the Err variant carries the EXACT finite count rather than
        // a saturated sentinel (usize::MAX).  Parity with OpenVDB ingest, which
        // embeds n_intervals in the IngestError::ExcessiveAxisLength payload.
        let expected = LINSPACE_MAX_INTERVALS + 1;
        match linspace_inclusive(0.0, expected as f64, 1.0) {
            Err(LinspaceError::Excessive { n_intervals }) => {
                assert_eq!(
                    n_intervals, expected,
                    "n_intervals should be the exact finite count {expected}, not a sentinel"
                );
            }
            other => panic!(
                "expected Err(LinspaceError::Excessive {{ n_intervals: {expected} }}), got {other:?}"
            ),
        }
    }
}

#[cfg(test)]
mod regular_3d_layout_tests {
    use super::flat_index_3d;
    use crate::value::{InterpolationKind, SampledField, SampledGridKind};
    use std::sync::atomic::AtomicBool;

    /// Non-cubic, so a layout that swapped two axes lands on other indices.
    const COUNTS: [usize; 3] = [2, 3, 4];

    fn every_index(counts: [usize; 3]) -> impl Iterator<Item = [usize; 3]> {
        (0..counts[0]).flat_map(move |i| {
            (0..counts[1]).flat_map(move |j| (0..counts[2]).map(move |k| [i, j, k]))
        })
    }

    fn counting_field() -> SampledField {
        let axis_grids: Vec<Vec<f64>> = COUNTS
            .iter()
            .map(|&n| (0..n).map(|i| i as f64).collect())
            .collect();
        SampledField {
            name: "counting".to_string(),
            kind: SampledGridKind::Regular3D,
            bounds_min: vec![0.0; 3],
            bounds_max: axis_grids.iter().map(|grid| grid[grid.len() - 1]).collect(),
            spacing: vec![1.0; 3],
            axis_grids,
            interpolation: InterpolationKind::Linear,
            data: (0..24).map(f64::from).collect(),
            oob_emitted: AtomicBool::new(false),
        }
    }

    #[test]
    fn flat_index_walks_axis_0_outermost_and_the_last_axis_fastest() {
        let flat: Vec<usize> = every_index(COUNTS)
            .map(|idx| flat_index_3d(COUNTS, idx))
            .collect();
        assert_eq!(flat, (0..24).collect::<Vec<_>>());
    }

    #[test]
    fn a_field_reads_its_data_through_the_shared_layout() {
        let field = counting_field();
        assert_eq!(field.at_3d([0, 0, 1]), 1.0);
        assert_eq!(field.at_3d([0, 1, 0]), 4.0);
        assert_eq!(field.at_3d([1, 0, 0]), 12.0);
        assert_eq!(field.at_3d([1, 2, 3]), 23.0);
        for idx in every_index(COUNTS) {
            assert_eq!(
                field.flat_index_3d(idx),
                flat_index_3d(COUNTS, idx),
                "at {idx:?}"
            );
        }
    }

    #[test]
    fn from_fn_3d_samples_phi_at_every_world_node() {
        let origin = [-1.0, 0.5, 2.0];
        let spacing = [0.5, 0.25, 1.0];
        let phi = |[x, y, z]: [f64; 3]| x + 10.0 * y + 100.0 * z;
        let field = SampledField::from_fn_3d("f", origin, spacing, COUNTS, phi);

        assert_eq!(field.name, "f");
        assert_eq!(field.kind, SampledGridKind::Regular3D);
        assert_eq!(field.interpolation, InterpolationKind::Linear);
        for a in 0..3 {
            let expected: Vec<f64> = (0..COUNTS[a])
                .map(|n| origin[a] + n as f64 * spacing[a])
                .collect();
            assert_eq!(field.axis_grids[a], expected, "axis {a}");
        }
        assert_eq!(field.bounds_min, origin.to_vec());
        let last_nodes: Vec<f64> = field
            .axis_grids
            .iter()
            .map(|grid| grid[grid.len() - 1])
            .collect();
        assert_eq!(field.bounds_max, last_nodes);
        assert_eq!(field.spacing, spacing.to_vec());
        assert_eq!(field.data.len(), 24);
        for idx @ [i, j, k] in every_index(COUNTS) {
            let world = [
                field.axis_grids[0][i],
                field.axis_grids[1][j],
                field.axis_grids[2][k],
            ];
            assert_eq!(field.at_3d(idx), phi(world), "at {idx:?}");
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "index [0, 3, 0] is out of range for counts [2, 3, 4]")]
    fn an_out_of_range_index_names_itself_and_the_counts() {
        flat_index_3d(COUNTS, [0, 3, 0]);
    }

    #[test]
    #[should_panic(expected = "field `plane` is Regular2D with 2 axis grids, not 3")]
    fn a_field_without_three_axes_names_itself_its_kind_and_its_axis_count() {
        let mut field = counting_field();
        field.name = "plane".to_string();
        field.kind = SampledGridKind::Regular2D;
        field.axis_grids.truncate(2);
        field.flat_index_3d([0, 0, 0]);
    }

    #[test]
    #[should_panic(expected = "every axis needs at least one node, got counts [2, 0, 3]")]
    fn from_fn_3d_names_the_counts_when_an_axis_is_empty() {
        SampledField::from_fn_3d("empty", [0.0; 3], [1.0; 3], [2, 0, 3], |_| 0.0);
    }

    #[test]
    fn an_interleaved_field_finds_a_nodes_components_at_its_ordinal_times_the_stride() {
        const STRIDE: usize = 2;
        let mut field = counting_field();
        field.data = (0..24 * STRIDE).map(|n| n as f64).collect();
        let start = field.flat_index_3d([1, 2, 3]) * STRIDE;
        assert_eq!(field.data[start..start + STRIDE], [46.0, 47.0]);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "field `counting` holds 48 data values for 24 nodes")]
    fn at_3d_on_an_interleaved_field_names_the_field_its_data_length_and_node_count() {
        let mut field = counting_field();
        field.data = (0..48).map(f64::from).collect();
        field.at_3d([1, 2, 3]);
    }
}

#[cfg(test)]
mod grid_identity_tests {
    use crate::value::{InterpolationKind, SampledField, SampledGridKind};
    use std::sync::atomic::Ordering;

    /// Non-cubic, so a grid with two axes swapped is a different grid.
    const COUNTS: [usize; 3] = [2, 3, 4];

    fn grid_field(name: &str) -> SampledField {
        SampledField::from_fn_3d(
            name,
            [-1.0, 0.5, 2.0],
            [0.5, 0.25, 1.0],
            COUNTS,
            |[x, y, z]| x + 10.0 * y + 100.0 * z,
        )
    }

    #[test]
    fn same_grid_ignores_name_data_and_the_oob_flag() {
        let source = grid_field("stress");
        let mut other = grid_field("displacement");
        other.data = vec![7.0; source.data.len() * 3];
        other.oob_emitted.store(true, Ordering::Release);

        assert!(source.same_grid(&other));
        assert!(other.same_grid(&source));
    }

    type Perturbation = fn(&mut SampledField);

    fn one_grid_field_perturbations() -> Vec<(&'static str, Perturbation)> {
        vec![
            ("kind", |f| f.kind = SampledGridKind::Regular2D),
            ("interpolation", |f| {
                f.interpolation = InterpolationKind::NearestNeighbor
            }),
            ("bounds_min", |f| f.bounds_min[1] += 1.0),
            ("bounds_max", |f| f.bounds_max[2] += 1.0),
            ("spacing", |f| f.spacing[0] *= 2.0),
            ("one axis_grids coordinate", |f| f.axis_grids[1][2] += 0.125),
            ("outer axis_grids count", |f| {
                f.axis_grids.pop();
            }),
            ("one inner axis length", |f| {
                f.axis_grids[2].push(6.0);
            }),
        ]
    }

    #[test]
    fn same_grid_rejects_a_difference_in_any_one_grid_field() {
        let source = grid_field("f");
        for (label, perturb) in one_grid_field_perturbations() {
            let mut other = grid_field("f");
            perturb(&mut other);
            assert!(
                !source.same_grid(&other),
                "{label}: source.same_grid(other)"
            );
            assert!(
                !other.same_grid(&source),
                "{label}: other.same_grid(source)"
            );
        }
    }

    #[test]
    fn equality_rejects_a_difference_in_any_one_grid_field_the_name_or_the_data() {
        let mut cases = one_grid_field_perturbations();
        cases.push(("name", |f| f.name = "g".to_string()));
        cases.push(("one data value", |f| f.data[5] += 1.0));
        cases.push(("data length", |f| f.data.push(0.0)));
        let source = grid_field("f");
        for (label, perturb) in cases {
            let mut other = grid_field("f");
            perturb(&mut other);
            assert_ne!(source, other, "{label}");
            assert_ne!(other, source, "{label}");
        }
    }

    #[test]
    fn same_grid_compares_floats_by_bit_pattern() {
        let mut positive_zero = grid_field("f");
        positive_zero.spacing[1] = 0.0;
        let mut negative_zero = grid_field("f");
        negative_zero.spacing[1] = -0.0;
        assert!(!positive_zero.same_grid(&negative_zero), "+0.0 vs -0.0");

        let mut nan_a = grid_field("f");
        nan_a.bounds_max[0] = f64::NAN;
        let mut nan_b = grid_field("f");
        nan_b.bounds_max[0] = f64::NAN;
        assert!(nan_a.same_grid(&nan_b), "same-bit NaNs");

        let mut other_nan = grid_field("f");
        other_nan.bounds_max[0] = f64::from_bits(f64::NAN.to_bits() ^ 1);
        assert!(other_nan.bounds_max[0].is_nan());
        assert!(
            nan_a.same_grid(&other_nan),
            "NaNs with different bit patterns are one value"
        );
    }

    #[test]
    fn with_data_puts_a_new_payload_on_the_source_grid_with_a_fresh_oob_flag() {
        let mut source = grid_field("tensor");
        source.data = (0..24 * 9).map(|n| n as f64).collect();
        source.oob_emitted.store(true, Ordering::Release);
        let before = source.clone();

        let projected: Vec<f64> = (0..24).map(|n| -(n as f64)).collect();
        let result = source.with_data("von_mises", projected.clone());

        assert_eq!(result.name, "von_mises");
        assert_eq!(result.data, projected);
        assert!(result.same_grid(&source));
        assert!(!result.oob_emitted.load(Ordering::Acquire));

        assert_eq!(source, before);
        assert!(source.oob_emitted.load(Ordering::Acquire));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(
        expected = "25 values are not a whole number of components for each of 24 grid nodes"
    )]
    fn with_data_rejects_a_payload_that_is_not_whole_components_per_node() {
        grid_field("tensor").with_data("von_mises", vec![0.0; 25]);
    }

    #[test]
    fn with_data_accepts_any_payload_on_a_grid_with_no_nodes() {
        let mut empty = grid_field("f");
        empty.axis_grids[1].clear();
        assert_eq!(empty.with_data("g", vec![1.0, 2.0]).data, vec![1.0, 2.0]);
    }
}
