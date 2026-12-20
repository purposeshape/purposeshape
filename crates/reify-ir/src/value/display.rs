//! How a `Value` renders: hover text, GUI display strings and the `Display` impl.

use super::display_number::{
    dimension_unit_label, format_display_number, format_display_number_rel,
};
use super::geometry_description::GeometryDescription;
use super::value_type::{Value, normalize_range_flags, user_fields};

/// ` { name: value, … }` for an enum payload in stored order, or "" for a unit variant.
/// Stored order is the variant's declaration order, kept on purpose: structure
/// instances display their fields sorted by name instead.
fn enum_payload_suffix(payload: &[(String, Value)], render: impl Fn(&Value) -> String) -> String {
    if payload.is_empty() {
        return String::new();
    }
    let fields: Vec<String> = payload
        .iter()
        .map(|(name, value)| format!("{name}: {}", render(value)))
        .collect();
    format!(" {{ {} }}", fields.join(", "))
}

impl Value {
    /// Format this value for user-friendly display (e.g., hover tooltips).
    ///
    /// Unlike the [`Display`](std::fmt::Display) impl which shows raw
    /// dimension vectors, this method uses human-readable SI unit labels.
    ///
    /// **Known numeric-formatting divergence from the GUI/MCP path:** the
    /// `Real`/`Scalar`/`Complex` arms below format the raw `f64` directly
    /// (e.g. `format!("{si_value}")`) and do *not* route through
    /// [`format_display_number`]'s significant-figure rounding, so a value
    /// that renders as `"6.4"` via [`Value::format_display`] /
    /// [`Value::format_display_pair`] (the GUI values panel and debug MCP
    /// `engine_state` snapshot) can still show 1-ulp noise here, e.g.
    /// `"6.3999999999999995"`. This is a deliberate scoping decision, not an
    /// oversight — task #5198's display-formatting fixes were scoped to the
    /// GUI values panel, debug MCP snapshot, and constraint pretty-printer,
    /// not LSP hover (see `format_display_number`'s doc comment for the
    /// full reachability boundary). Unifying every value+unit display
    /// surface (eval `Display`, GUI cell, LSP hover, string interpolation)
    /// behind one formatter is tracked by
    /// `docs/prds/display-unit-preference.md` §7c (shared `resolve_display`
    /// formatter — task 5234) and §7d (routing hover onto it — task 5235);
    /// this divergence should close there, not be patched ad hoc here.
    pub fn format_hover(&self) -> String {
        match self {
            Value::Bool(b) => format!("{b}"),
            Value::Int(i) => format!("{i}"),
            Value::Real(r) => format!("{r}"),
            Value::String(s) => format!("\"{s}\""),
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let unit = dimension_unit_label(dimension);
                if unit.is_empty() {
                    format!("{si_value}")
                } else {
                    format!("{si_value} {unit}")
                }
            }
            Value::Enum {
                type_name,
                variant,
                payload,
            } => format!(
                "{type_name}::{variant}{}",
                enum_payload_suffix(payload, Value::format_hover)
            ),
            Value::List(items) => {
                let inner: Vec<String> = items.iter().map(Value::format_hover).collect();
                format!("[{}]", inner.join(", "))
            }
            Value::Set(items) => {
                let inner: Vec<String> = items.iter().map(Value::format_hover).collect();
                format!("{{{}}}", inner.join(", "))
            }
            Value::Map(entries) => {
                let inner: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.format_hover(), v.format_hover()))
                    .collect();
                format!("{{{}}}", inner.join(", "))
            }
            Value::Option(inner) => match inner {
                None => "none".to_string(),
                Some(v) => format!("some({})", v.format_hover()),
            },
            Value::Tensor(items) => {
                let inner: Vec<String> = items.iter().map(Value::format_hover).collect();
                format!("[{}]", inner.join(", "))
            }
            Value::Lambda { .. } => "<lambda>".to_string(),
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => {
                format!("Field<{}, {}>({:?})", domain_type, codomain_type, source)
            }
            Value::Complex { re, im, dimension } => {
                let unit = dimension_unit_label(dimension);
                let (sign, im_abs) = if *im < 0.0 {
                    ("-", im.abs())
                } else {
                    ("+", *im)
                };
                if unit.is_empty() {
                    format!("{re} {sign} {im_abs}i")
                } else {
                    format!("{re} {sign} {im_abs}i {unit}")
                }
            }
            Value::Matrix(rows) => {
                let inner: Vec<String> = rows
                    .iter()
                    .map(|row| {
                        let cols: Vec<String> = row.iter().map(Value::format_hover).collect();
                        format!("[{}]", cols.join(", "))
                    })
                    .collect();
                format!("[{}]", inner.join(", "))
            }
            Value::Point(components) => {
                let inner: Vec<String> = components.iter().map(Value::format_hover).collect();
                format!("Point({})", inner.join(", "))
            }
            Value::Vector(components) => {
                let inner: Vec<String> = components.iter().map(Value::format_hover).collect();
                format!("Vector({})", inner.join(", "))
            }
            Value::Orientation { w, x, y, z } => {
                format!("Orientation(w={w}, x={x}, y={y}, z={z})")
            }
            Value::Frame { origin, basis } => {
                format!(
                    "Frame(origin={}, basis={})",
                    origin.format_hover(),
                    basis.format_hover()
                )
            }
            Value::Transform {
                rotation,
                translation,
            } => {
                format!(
                    "Transform(rotation={}, translation={})",
                    rotation.format_hover(),
                    translation.format_hover()
                )
            }
            Value::Plane { origin, normal } => {
                format!(
                    "Plane(origin={}, normal={})",
                    origin.format_hover(),
                    normal.format_hover()
                )
            }
            Value::Axis { origin, direction } => {
                format!(
                    "Axis(origin={}, direction={})",
                    origin.format_hover(),
                    direction.format_hover()
                )
            }
            Value::Direction(u) => {
                let [x, y, z] = u.components();
                format!("Direction(x={x}, y={y}, z={z})")
            }
            Value::BoundingBox { min, max } => {
                format!(
                    "BoundingBox(min={}, max={})",
                    min.format_hover(),
                    max.format_hover()
                )
            }
            Value::Range { lower, upper, .. } => {
                let lo = lower
                    .as_ref()
                    .map(|v| v.format_hover())
                    .unwrap_or_else(|| "..".to_string());
                let hi = upper
                    .as_ref()
                    .map(|v| v.format_hover())
                    .unwrap_or_else(|| "..".to_string());
                format!("{lo}..{hi}")
            }
            Value::SampledField(sf) => format!(
                "SampledField('{}', {:?}, {} samples)",
                sf.name,
                sf.kind,
                sf.data.len()
            ),
            Value::StructureInstance(data) => {
                // `@@materialized_annotations` overlay excluded from hover output.
                let mut entries: Vec<(&String, &Value)> = user_fields(data).collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                let type_name = &data.type_name;
                if entries.is_empty() {
                    format!("{type_name} {{ }}")
                } else {
                    let inner: Vec<String> = entries
                        .iter()
                        .map(|(k, v)| format!("{k}: {}", v.format_hover()))
                        .collect();
                    format!("{type_name} {{ {} }}", inner.join(", "))
                }
            }
            Value::GeometryHandle { realization_ref, .. } => {
                format!("<Geometry: {realization_ref}>")
            }
            Value::AffineMap { linear, translation } => {
                format!(
                    "AffineMap(linear=[[{}, {}, {}], [{}, {}, {}], [{}, {}, {}]], translation=[{}, {}, {}])",
                    linear[0][0], linear[0][1], linear[0][2],
                    linear[1][0], linear[1][1], linear[1][2],
                    linear[2][0], linear[2][1], linear[2][2],
                    translation[0], translation[1], translation[2],
                )
            }
            Value::Selector(sv) => format!("Selector({})", sv.kind),
            Value::Feature(fid) => format!("Feature({fid})"), // task 4808 / P1 γ
            Value::Geometry(description) => geometry_summary(description),
            Value::Undef => "(undefined)".to_string(),
        }
    }

    /// Format this value for GUI display, returning only the display string.
    ///
    /// For Scalar and Complex, the unit is discarded. Use [`format_display_pair`](Value::format_display_pair)
    /// directly when the unit must be preserved.
    ///
    /// This avoids the unnecessary `String::new()` allocations that `format_display_pair().0`
    /// would create on every recursive call inside composite types.
    pub fn format_display(&self) -> String {
        match self {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let (display_value, _unit) = dimension.to_display_units(*si_value);
                format_display_number(display_value)
            }
            Value::Int(i) => i.to_string(),
            Value::Real(r) => format_display_number(*r),
            Value::Bool(b) => b.to_string(),
            Value::String(s) => s.clone(),
            Value::Enum {
                variant, payload, ..
            } => format!(
                "{variant}{}",
                enum_payload_suffix(payload, Value::format_display)
            ),
            Value::List(items) => {
                let strs: Vec<String> = items.iter().map(|v| v.format_display()).collect();
                format!("[{}]", strs.join(", "))
            }
            Value::Set(items) => {
                let strs: Vec<String> = items.iter().map(|v| v.format_display()).collect();
                format!("set{{{}}}", strs.join(", "))
            }
            Value::Map(entries) => {
                let strs: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{} => {}", k.format_display(), v.format_display()))
                    .collect();
                format!("map{{{}}}", strs.join(", "))
            }
            Value::Option(opt) => match opt {
                Some(inner) => inner.format_display(),
                None => "none".to_string(),
            },
            Value::Lambda { .. } => "<lambda>".to_string(),
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => format!("Field<{}, {}>({:?})", domain_type, codomain_type, source),
            // Aggregate variants (task 5339): the only place the
            // whole-aggregate reference is seeded. One delegating arm, not
            // four inlined copies, so `format_display_rel` solely owns
            // aggregate rendering and cannot drift from it.
            Value::Tensor(_) | Value::Point(_) | Value::Vector(_) | Value::Matrix(_) => {
                self.format_display_rel(aggregate_magnitude(self))
            }
            Value::Complex { re, im, dimension } => {
                let (display_re, _) = dimension.to_display_units(*re);
                let (display_im, _) = dimension.to_display_units(*im);
                format!(
                    "{} + {}i",
                    format_display_number(display_re),
                    format_display_number(display_im)
                )
            }
            Value::Orientation { w, x, y, z } => {
                format!("[{}, {}, {}, {}]q", w, x, y, z)
            }
            Value::Frame { origin, basis } => {
                format!(
                    "frame({}, {})",
                    origin.format_display(),
                    basis.format_display()
                )
            }
            Value::Transform {
                rotation,
                translation,
            } => format!(
                "transform({}, {})",
                rotation.format_display(),
                translation.format_display()
            ),
            Value::Plane { origin, normal } => {
                format!(
                    "plane({}, {})",
                    origin.format_display(),
                    normal.format_display()
                )
            }
            Value::Axis { origin, direction } => {
                format!(
                    "axis({}, {})",
                    origin.format_display(),
                    direction.format_display()
                )
            }
            Value::Direction(u) => {
                let [x, y, z] = u.components();
                format!("dir({}, {}, {})", x, y, z)
            }
            Value::BoundingBox { min, max } => {
                format!("bbox({}, {})", min.format_display(), max.format_display())
            }
            Value::Range {
                lower,
                upper,
                lower_inclusive,
                upper_inclusive,
            } => {
                let (lower_inclusive, upper_inclusive) =
                    normalize_range_flags(lower, upper, *lower_inclusive, *upper_inclusive);
                let lower_bracket = if lower_inclusive { "[" } else { "(" };
                let upper_bracket = if upper_inclusive { "]" } else { ")" };
                let lower_str = lower
                    .as_ref()
                    .map(|v| v.format_display())
                    .unwrap_or_else(|| "-\u{221E}".to_string());
                let upper_str = upper
                    .as_ref()
                    .map(|v| v.format_display())
                    .unwrap_or_else(|| "+\u{221E}".to_string());
                format!(
                    "{}{}..{}{}",
                    lower_bracket, lower_str, upper_str, upper_bracket
                )
            }
            Value::SampledField(sf) => {
                format!("SampledField('{}', {} samples)", sf.name, sf.data.len())
            }
            Value::StructureInstance(data) => {
                // `@@materialized_annotations` overlay excluded from display output.
                let mut entries: Vec<(&String, &Value)> = user_fields(data).collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                let type_name = &data.type_name;
                if entries.is_empty() {
                    format!("{type_name} {{ }}")
                } else {
                    let inner: Vec<String> = entries
                        .iter()
                        .map(|(k, v)| format!("{k}: {}", v.format_display()))
                        .collect();
                    format!("{type_name} {{ {} }}", inner.join(", "))
                }
            }
            Value::GeometryHandle { realization_ref, .. } => {
                format!("<Geometry: {realization_ref}>")
            }
            Value::AffineMap { linear, translation } => {
                format!(
                    "affine_map([[{}, {}, {}], [{}, {}, {}], [{}, {}, {}]], [{}, {}, {}])",
                    linear[0][0], linear[0][1], linear[0][2],
                    linear[1][0], linear[1][1], linear[1][2],
                    linear[2][0], linear[2][1], linear[2][2],
                    translation[0], translation[1], translation[2],
                )
            }
            Value::Selector(sv) => format!("Selector({})", sv.kind),
            Value::Feature(fid) => format!("Feature({fid})"), // task 4808 / P1 γ
            Value::Geometry(description) => geometry_summary(description),
            Value::Undef => "undefined".to_string(),
        }
    }

    /// Format this value for GUI display like [`format_display`](Value::format_display),
    /// but snap to `"0"` when this value is dust relative to `reference` (task 5339).
    ///
    /// `reference` is the whole-aggregate magnitude seeded once by
    /// [`format_display`](Value::format_display) (see [`aggregate_magnitude`])
    /// and threaded *unchanged* through every nesting level — never
    /// recomputed per-subtree, so a `Point` inside a `Tensor` is judged
    /// against the outer aggregate rather than its own smaller local max.
    /// Aggregate variants must stay in sync with `aggregate_magnitude`; any
    /// variant missing here falls back to the unsnapped
    /// [`format_display`](Value::format_display).
    fn format_display_rel(&self, reference: f64) -> String {
        match self {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let (display_value, _unit) = dimension.to_display_units(*si_value);
                format_display_number_rel(display_value, reference)
            }
            Value::Real(r) => format_display_number_rel(*r, reference),
            Value::Complex { re, im, dimension } => format!(
                "{} + {}i",
                format_display_number_rel(dimension.display_scale(*re), reference),
                format_display_number_rel(dimension.display_scale(*im), reference)
            ),
            Value::Tensor(items) => format!("[{}]", join_rel(items, reference)),
            Value::Point(items) => format!("point({})", join_rel(items, reference)),
            Value::Vector(items) => format!("vec({})", join_rel(items, reference)),
            Value::Matrix(rows) => format!("[{}]", join_rows_rel(rows, reference)),
            _ => self.format_display(),
        }
    }

    /// Format this value for GUI display, returning `(formatted_value, unit_string)`.
    ///
    /// Unlike [`format_hover`](Value::format_hover) which shows raw SI values,
    /// this method converts to standard engineering display units (mm, deg, mm^2, mm^3)
    /// via [`DimensionVector::to_display_units`](reify_core::dimension::DimensionVector::to_display_units).
    pub fn format_display_pair(&self) -> (String, String) {
        match self {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let (display_value, unit) = dimension.to_display_units(*si_value);
                (format_display_number(display_value), unit.to_string())
            }
            Value::Complex { re, im, dimension } => {
                let (display_re, unit) = dimension.to_display_units(*re);
                // Only `im`'s scaled magnitude is needed here (the unit label
                // is shared with `re`), so scale it directly via
                // `display_scale` instead of a second `to_display_units`
                // call — for an uncurated (composed-fallback) dimension that
                // second call would allocate a `String` label via `Display`
                // only to immediately discard it.
                let display_im = dimension.display_scale(*im);
                let formatted = format!(
                    "{} + {}i",
                    format_display_number(display_re),
                    format_display_number(display_im)
                );
                (formatted, unit.to_string())
            }
            Value::Option(Some(inner)) => inner.format_display_pair(),
            _ => (self.format_display(), String::new()),
        }
    }

    /// Format this value for auto-resolve emit, returning
    /// `Some((display_value_f64, formatted_number_string, unit_string))`.
    ///
    /// Returns `None` for variants that are not physical scalars (i.e. anything
    /// other than `Value::Scalar` or `Value::Option(Some(Scalar))`).  The `None`
    /// case is the caller's signal to emit a non-scalar sentinel rather than a
    /// real value.
    ///
    /// For `Value::Scalar`, the `f64` component is the engineering-unit value
    /// (e.g. millimetres, degrees) and the strings are the formatted number
    /// and unit symbol respectively.
    ///
    /// For `Value::Option(Some(inner))`, this recurses into `inner`.
    // G-allow: task #3648 (done) auto-resolve emit feature; consumer is the auto-resolve diagnostic Display in subsequent #3648 (done) steps
    pub fn format_display_triple(&self) -> Option<(f64, String, String)> {
        match self {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let (display_value, unit) = dimension.to_display_units(*si_value);
                Some((
                    display_value,
                    format_display_number(display_value),
                    unit.to_string(),
                ))
            }
            Value::Option(Some(inner)) => inner.format_display_triple(),
            _ => None,
        }
    }
}

/// Compute the reference magnitude for [`format_display_number_rel`]'s
/// relative snap: the max absolute display-unit magnitude over every numeric
/// leaf reachable from `v` (task 5339).
///
/// Magnitudes are taken via [`DimensionVector::display_scale`] — the same
/// scale [`Value::format_display`] applies via `to_display_units` — so the
/// reference is commensurable with the values `format_display_rel` snaps.
/// The recursing arms must stay in sync with [`Value::format_display_rel`]'s:
/// both must agree on what "the aggregate" spans, or a nested member gets
/// judged against a reference it did not contribute to.
///
/// Members with no arm here (`List`/`Set`/`Map`/`Option`/…) contribute `0.0`,
/// which in an otherwise-empty aggregate leaves `reference == 0.0` and so
/// disables snapping for that container. That is a deliberate under-snap,
/// never a wrong snap.
///
/// PRECONDITION: the aggregate is dimensionally homogeneous — every `Scalar`
/// leaf shares one [`DimensionVector`]. `reify-core`'s `Type::Point`,
/// `Type::Vector`, and `Type::Tensor` each carry a single `quantity` type, so
/// this holds for every type-checked `Value`; a hand-constructed
/// mixed-dimension aggregate is out of contract and would compare across
/// incompatible units (e.g. mm³ against mm).
fn aggregate_magnitude(v: &Value) -> f64 {
    match v {
        Value::Scalar {
            si_value,
            dimension,
        } => dimension.display_scale(*si_value).abs(),
        Value::Real(r) => r.abs(),
        Value::Int(i) => (*i as f64).abs(),
        Value::Complex { re, im, dimension } => dimension
            .display_scale(*re)
            .abs()
            .max(dimension.display_scale(*im).abs()),
        Value::Point(items) | Value::Vector(items) | Value::Tensor(items) => {
            items.iter().map(aggregate_magnitude).fold(0.0, f64::max)
        }
        Value::Matrix(rows) => rows
            .iter()
            .flatten()
            .map(aggregate_magnitude)
            .fold(0.0, f64::max),
        _ => 0.0,
    }
}

/// Render a flat aggregate's items by mapping each through
/// [`Value::format_display_rel`] with the given `reference`, joining with
/// `", "` (task 5339). Shared by that method's `Tensor`/`Point`/`Vector`
/// arms.
fn join_rel(items: &[Value], reference: f64) -> String {
    items
        .iter()
        .map(|v| v.format_display_rel(reference))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Render a `Matrix`'s rows by mapping each row's cells through
/// [`join_rel`] and wrapping each row in `[..]`, producing
/// `"[a, b], [c, d]"`-style joined rows (task 5339).
fn join_rows_rel(rows: &[Vec<Value>], reference: f64) -> String {
    rows.iter()
        .map(|row| format!("[{}]", join_rel(row, reference)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{}", b),
            Value::Int(i) => write!(f, "{}", i),
            Value::Real(r) => {
                // Format cleanly: no trailing ".0" for whole numbers.
                // Use {:.0} instead of `as i64` to avoid silent saturation
                // for f64 values beyond i64 range (e.g., 1e20).
                if *r == r.trunc() && r.is_finite() {
                    write!(f, "{:.0}", r)
                } else {
                    write!(f, "{}", r)
                }
            }
            Value::String(s) => write!(f, "\"{}\"", s),
            Value::Scalar {
                si_value,
                dimension,
            } => {
                // Label only: si_value stays the raw SI magnitude. The empty
                // label is `dimension_unit_label`'s own way of reporting "this
                // dimension has no unit", so branch on what it RETURNED rather
                // than re-derive that condition from the dimension — one
                // encoding of the contract, shared with `format_hover`, which
                // binds and tests the label the same way. Without the branch a
                // dimensionless scalar would render "1.02 " with a trailing
                // space instead of the composed "1.02 dimensionless".
                let unit = dimension_unit_label(dimension);
                if unit.is_empty() {
                    write!(f, "{} {}", si_value, dimension)
                } else {
                    write!(f, "{} {}", si_value, unit)
                }
            }
            Value::Enum {
                type_name,
                variant,
                payload,
            } => write!(
                f,
                "{type_name}::{variant}{}",
                enum_payload_suffix(payload, |v| v.to_string())
            ),
            Value::List(items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, "]")
            }
            Value::Tensor(items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, "]")
            }
            Value::Point(items) => {
                write!(f, "point(")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, ")")
            }
            Value::Vector(items) => {
                write!(f, "vec(")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, ")")
            }
            Value::Set(items) => {
                write!(f, "{{")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, "}}")
            }
            Value::Map(entries) => {
                write!(f, "{{")?;
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}: {}", k, v)?;
                }
                write!(f, "}}")
            }
            Value::Option(None) => write!(f, "None"),
            Value::Option(Some(v)) => write!(f, "Some({})", v),
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => {
                write!(f, "Field<{}, {}>({:?})", domain_type, codomain_type, source)
            }
            Value::Lambda { params, .. } => {
                write!(f, "|")?;
                for (i, (name, _)) in params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", name)?;
                }
                write!(f, "| <lambda>")
            }
            Value::Complex { re, im, dimension } => {
                // Format re and im using Real's whole-number convention (no trailing .0)
                let fmt_f64 = |v: f64| -> String {
                    if v == v.trunc() && v.is_finite() {
                        format!("{:.0}", v)
                    } else {
                        format!("{}", v)
                    }
                };
                let re_str = fmt_f64(*re);
                let im_abs_str = fmt_f64(im.abs());
                let sign = if im.is_sign_negative() { "-" } else { "+" };
                // Same label source as the Scalar arm above and
                // `format_hover`, so one dimension renders one way wherever it
                // surfaces: both arms are reachable from a single `reify eval`
                // cell dump, and curating only the Scalar one would print
                // "101325 Pa" beside "(3+4i) kg·m^-1·s^-2".
                let unit = dimension_unit_label(dimension);
                if unit.is_empty() {
                    write!(f, "{}{}{}", re_str, sign, im_abs_str)?;
                    write!(f, "i")
                } else {
                    write!(f, "({}{}{}i) {}", re_str, sign, im_abs_str, unit)
                }
            }
            Value::Orientation { w, x, y, z } => {
                // Format quaternion components using same whole-number convention as Real
                let fmt_f64 = |v: f64| -> String {
                    if v == v.trunc() && v.is_finite() {
                        format!("{:.0}", v)
                    } else {
                        format!("{}", v)
                    }
                };
                write!(
                    f,
                    "[{}, {}, {}, {}]q",
                    fmt_f64(*w),
                    fmt_f64(*x),
                    fmt_f64(*y),
                    fmt_f64(*z)
                )
            }
            Value::Frame { origin, basis } => {
                write!(f, "frame({}, {})", origin, basis)
            }
            Value::Transform {
                rotation,
                translation,
            } => {
                write!(f, "transform({}, {})", rotation, translation)
            }
            Value::Plane { origin, normal } => {
                write!(f, "plane({}, {})", origin, normal)
            }
            Value::Axis { origin, direction } => {
                write!(f, "axis({}, {})", origin, direction)
            }
            Value::Direction(u) => {
                let [x, y, z] = u.components();
                // The round-trip spelling (direction-typing C2): raw f64 `{}` is the
                // shortest repr that parses back to the same bits, and already
                // prints whole numbers without a trailing ".0".
                write!(f, "dir({}, {}, {})", x, y, z)
            }
            Value::BoundingBox { min, max } => {
                write!(f, "bbox({}, {})", min, max)
            }
            Value::Range {
                lower,
                upper,
                lower_inclusive,
                upper_inclusive,
            } => {
                // Defensive re-normalization: if someone bypassed Value::range(),
                // ensure None bounds never appear as inclusive.
                let (lower_inclusive, upper_inclusive) =
                    normalize_range_flags(lower, upper, *lower_inclusive, *upper_inclusive);
                let lb = if lower_inclusive { '[' } else { '(' };
                let ub = if upper_inclusive { ']' } else { ')' };
                let lower_str = match lower {
                    None => "-inf".to_string(),
                    Some(v) => format!("{}", v),
                };
                let upper_str = match upper {
                    None => "inf".to_string(),
                    Some(v) => format!("{}", v),
                };
                write!(f, "{}{}..{}{}", lb, lower_str, upper_str, ub)
            }
            Value::Matrix(rows) => {
                write!(f, "[")?;
                for (i, row) in rows.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "[")?;
                    for (j, elem) in row.iter().enumerate() {
                        if j > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{}", elem)?;
                    }
                    write!(f, "]")?;
                }
                write!(f, "]")
            }
            Value::SampledField(sf) => {
                write!(
                    f,
                    "sampled_field({}, {:?}, {} samples, {:?})",
                    sf.name,
                    sf.kind,
                    sf.data.len(),
                    sf.interpolation
                )
            }
            Value::StructureInstance(data) => {
                // `TypeName { k1: v1, k2: v2 }` with keys sorted for
                // deterministic output; empty → `TypeName { }`.
                // `@@materialized_annotations` overlay excluded from output.
                let mut entries: Vec<(&String, &Value)> = user_fields(data).collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                let type_name = &data.type_name;
                write!(f, "{type_name} {{")?;
                for (i, (k, v)) in entries.iter().enumerate() {
                    write!(f, "{} {k}: {v}", if i > 0 { "," } else { "" })?;
                }
                write!(f, " }}")
            }
            Value::GeometryHandle { realization_ref, .. } => {
                write!(f, "<Geometry: {realization_ref}>")
            }
            Value::AffineMap { linear, translation } => {
                write!(
                    f,
                    "affine_map(linear=[[{}, {}, {}], [{}, {}, {}], [{}, {}, {}]], translation=[{}, {}, {}])",
                    linear[0][0], linear[0][1], linear[0][2],
                    linear[1][0], linear[1][1], linear[1][2],
                    linear[2][0], linear[2][1], linear[2][2],
                    translation[0], translation[1], translation[2],
                )
            }
            Value::Selector(sv) => {
                // Display: "Selector(<kind>:<hash>)" — non-empty, stable, deterministic.
                write!(f, "Selector({}:{:032x})", sv.kind, sv.content_hash().0)
            }
            Value::Feature(fid) => write!(f, "Feature({fid})"), // task 4808 / P1 γ
            // The description's printed tree.
            Value::Geometry(description) => write!(f, "{description}"),
            Value::Undef => write!(f, "undef"),
        }
    }
}

/// The short text hover and the GUI show for a geometry description: the
/// root operation, and for a selection its kind (`Geometry(box)`,
/// `Geometry(FaceSelector: union)`).
fn geometry_summary(description: &GeometryDescription) -> String {
    match description.selector_kind() {
        None => format!("Geometry({})", description.root_name()),
        Some(kind) => format!("Geometry({kind}: {})", description.root_name()),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod enum_display_tests;
