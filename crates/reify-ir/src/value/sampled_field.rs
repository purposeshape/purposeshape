//! The sampled-field payload: a gridded sample set, its grid shape and interpolation kind, and its NaN-safe total order.

/// Spatial-grid shape stored on a [`SampledField`].
///
/// Determines how many axes are active and how the runtime extracts query
/// coordinates from a `sample(field, point)` argument:
/// - `Regular1D`: scalar coordinate (`Real` or `Scalar`).
/// - `Regular2D`: 2-component `Point` / `Vector` (or 2-element list).
/// - `Regular3D`: 3-component `Point` / `Vector` (or 3-element list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampledGridKind {
    Regular1D,
    Regular2D,
    Regular3D,
}

/// Language-level interpolation method declared in `interpolation = …` config.
///
/// This is a parallel enum to `reify_expr::interp::InterpolationMethod`; it
/// lives in `reify-types` because `Value::SampledField` carries it directly,
/// and `reify-types` cannot depend on `reify-expr` (would form a cycle).
/// The `From<InterpolationKind> for InterpolationMethod` mapping is defined
/// in `reify-expr/src/sampled.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterpolationKind {
    Linear,
    NearestNeighbor,
    Cubic,
    /// Deferred to post-v0.1; falls back to Linear at runtime with
    /// `W_INTERPOLATION_DEFERRED` warning emitted by `interp::resolve_method`.
    Rbf,
    /// Deferred to post-v0.1; falls back to Linear at runtime with
    /// `W_INTERPOLATION_DEFERRED` warning emitted by `interp::resolve_method`.
    Kriging,
}

/// Runtime payload for a v0.2 sampled field — the data behind
/// `field def F { source = sampled { … } }`.
///
/// Stored as `Arc<Value::SampledField>` under the `lambda` slot of a
/// `Value::Field { source: FieldSourceKind::Sampled, .. }`. Sample dispatch
/// in `crates/reify-expr/src/sampled.rs::sample_at_point` extracts query
/// coordinates from the argument point, detects out-of-bounds, and
/// delegates to `interp::interpolate_1d/2d/3d`.
///
/// # Once-per-field-per-session OOB warning
///
/// `oob_emitted` is an `AtomicBool` that backs the once-per-field
/// `W_FIELD_OUT_OF_BOUNDS` semantics (see
/// `crates/reify-types/src/diagnostics.rs::DiagnosticCode::FieldOutOfBounds`).
/// It is intentionally **excluded** from `PartialEq`, `Ord`, `Hash`, and
/// `content_hash`: it is a runtime-only state slot and not part of the
/// semantic content. The flag is reset whenever
/// `engine_eval::elaborate_field` constructs a fresh `SampledField`,
/// matching the spec's "per session" lifetime.
#[derive(Debug)]
pub struct SampledField {
    /// Field name (used in the `W_FIELD_OUT_OF_BOUNDS` diagnostic message).
    pub name: String,
    /// Spatial-grid shape — selects 1D / 2D / 3D dispatch in `sample_at_point`.
    pub kind: SampledGridKind,
    /// Per-axis lower bound (in SI units).  Length matches axis count
    /// (1 / 2 / 3 for `Regular1D` / `Regular2D` / `Regular3D`).
    pub bounds_min: Vec<f64>,
    /// Per-axis upper bound (in SI units).
    pub bounds_max: Vec<f64>,
    /// Per-axis grid spacing (in SI units).
    pub spacing: Vec<f64>,
    /// Per-axis grid coordinates (`linspace(bounds_min[i], bounds_max[i], spacing[i])`).
    /// Pre-computed at elaboration time so `sample_at_point` can pass slices
    /// directly to `interp::interpolate_Nd`.
    pub axis_grids: Vec<Vec<f64>>,
    /// Interpolation method declared in `interpolation = …` config.
    pub interpolation: InterpolationKind,
    /// Flat data values (in SI units), axis 0 outermost and the last axis
    /// fastest: for `Regular3D`, node `(i, j, k)` is `data[i*nj*nk + j*nk + k]`
    /// as [`SampledField::flat_index_3d`] defines.  Length must equal the
    /// product `axis_grids[0].len() * axis_grids[1].len() * …`.
    pub data: Vec<f64>,
    /// Once-per-session OOB warning suppression flag.  Atomic so concurrent
    /// `sample()` calls (e.g. from a parallel snapshot evaluation) all see
    /// at-most-one warning.  Excluded from `PartialEq`/`Ord`/`Hash`/content_hash.
    ///
    /// **clippy::mutable_key_type note:** because `AtomicBool` has interior
    /// mutability, every `BTreeMap<Value, _>` site (notably `Value::Map`) is
    /// flagged by the `mutable_key_type` lint.  The flag is a runtime-only
    /// observability slot — it never participates in equality/ordering/hash
    /// — so the lint is suppressed at the crate level for crates that hold
    /// `Value`-keyed maps (see `#![allow(clippy::mutable_key_type)]` in
    /// `reify-types`, `reify-stdlib`, `reify-eval`, `reify-expr`,
    /// `reify-compiler`, `reify-constraints`, `reify-lsp`,
    /// `reify-test-support`).  Wrapping in `Arc` does NOT silence the
    /// lint (clippy traverses `Arc<T>` to inspect `T`).
    pub oob_emitted: std::sync::atomic::AtomicBool,
}

impl SampledField {
    /// [`SampledField::same_grid`] plus `name` equality: the two fields carry
    /// the same name on the same physical grid, whatever data they hold.
    ///
    /// ## `#[doc(hidden)]` rationale
    ///
    /// This method is `pub` because its primary caller, `reify-eval`'s
    /// significance filter, lives in a downstream crate.  It is `#[doc(hidden)]`
    /// because it is an internal contract between the two crates and is not part
    /// of `SampledField`'s stable public API.
    #[doc(hidden)]
    pub fn grid_metadata_eq(&self, other: &Self) -> bool {
        self.same_grid(other) && self.name == other.name
    }
}

impl Clone for SampledField {
    /// Cloning a `SampledField` produces a fresh `oob_emitted = false`.
    /// Cloning is rare in normal operation (the `Arc<Value::SampledField>`
    /// is shared); this impl exists primarily because `Value` derives
    /// `Clone` and propagates through every variant.
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            kind: self.kind,
            bounds_min: self.bounds_min.clone(),
            bounds_max: self.bounds_max.clone(),
            spacing: self.spacing.clone(),
            axis_grids: self.axis_grids.clone(),
            interpolation: self.interpolation,
            data: self.data.clone(),
            // Fresh runtime flag — clones get their own warning slot.
            oob_emitted: std::sync::atomic::AtomicBool::new(
                self.oob_emitted.load(std::sync::atomic::Ordering::Acquire),
            ),
        }
    }
}

impl PartialEq for SampledField {
    /// [`SampledField::grid_metadata_eq`] plus bit-equal `data`. Excludes
    /// `oob_emitted` because it is a runtime-mutability slot, NOT semantic
    /// content.
    fn eq(&self, other: &Self) -> bool {
        self.grid_metadata_eq(other)
            && self.data.len() == other.data.len()
            && self
                .data
                .iter()
                .zip(&other.data)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Eq for SampledField {}

impl PartialOrd for SampledField {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SampledField {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Lexicographic over the semantic content fields, excluding oob_emitted.
        // Float comparisons use IEEE 754 total_cmp() — consistent with how
        // Value::Real / Value::Scalar are ordered elsewhere in this module.
        fn cmp_floats(a: &[f64], b: &[f64]) -> std::cmp::Ordering {
            a.len().cmp(&b.len()).then_with(|| {
                a.iter()
                    .zip(b.iter())
                    .map(|(x, y)| x.total_cmp(y))
                    .find(|o| !o.is_eq())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        }
        self.name
            .cmp(&other.name)
            .then_with(|| format!("{:?}", self.kind).cmp(&format!("{:?}", other.kind)))
            .then_with(|| cmp_floats(&self.bounds_min, &other.bounds_min))
            .then_with(|| cmp_floats(&self.bounds_max, &other.bounds_max))
            .then_with(|| cmp_floats(&self.spacing, &other.spacing))
            .then_with(|| {
                self.axis_grids
                    .len()
                    .cmp(&other.axis_grids.len())
                    .then_with(|| {
                        self.axis_grids
                            .iter()
                            .zip(other.axis_grids.iter())
                            .map(|(a, b)| cmp_floats(a, b))
                            .find(|o| !o.is_eq())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            })
            .then_with(|| {
                format!("{:?}", self.interpolation).cmp(&format!("{:?}", other.interpolation))
            })
            .then_with(|| cmp_floats(&self.data, &other.data))
    }
}

#[cfg(test)]
mod tests;
