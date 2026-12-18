//! Number and unit formatting for display: significant-figure rounding, engineering notation, unit labels and the display-unit resolver.

use std::borrow::Cow;
use std::sync::OnceLock;

use reify_core::dimension::DimensionVector;

/// Number of significant figures values are rounded to before display.
///
/// 12 (not 10) cleans every observed 1-ulp f64 artifact from the SI-m
/// canonical storage round-trip (6.4 / 105 / 475.2 / 247.2) while preserving
/// legitimately small or high-precision tolerances (e.g. `0.00005`, or a
/// 12-digit value like `0.000123456789012`). f64 has ~15-17 significant
/// decimal digits, so 12 stays comfortably inside round-trip fidelity.
const DISPLAY_SIG_FIGS: u32 = 12;

/// Returns `true` iff `v` is an exact whole number below the `1e15` ceiling
/// that [`format_display_number`] renders via a lossless `i64` cast rather
/// than `f64` `Display`.
///
/// Single-sourced so [`round_to_sig_figs`]'s fast-path exemption (skip
/// rounding for values `format_display_number` will render as a bare
/// integer anyway) and `format_display_number`'s own integer-render branch
/// can never silently diverge — see `round_to_sig_figs`'s doc comment for
/// why the ceiling must match exactly.
#[inline]
fn renders_as_integer(v: f64) -> bool {
    v == v.trunc() && v.abs() < 1e15
}

/// Round `v` to `sig` significant figures for display, cleaning up 1-ulp f64
/// noise without reintroducing float error of its own.
///
/// Rounds via a decimal scientific-notation round-trip —
/// `format!("{:.*e}", sig - 1, v).parse::<f64>()` — rather than multiplying
/// and dividing by a power of ten (which would reintroduce its own float
/// error, since the product/quotient is generally not exactly representable).
/// Formatting to `sig - 1` fractional digits in scientific notation asks the
/// standard float formatter for the correctly-rounded decimal at exactly
/// `sig` significant figures; parsing it back gives the nearest f64 to that
/// clean decimal.
///
/// Returns `v` unchanged for non-finite (`NaN`/`inf`) or zero values, so
/// callers preserve `"NaN"` / `"inf"` / `"0"` display exactly as before.
fn round_to_sig_figs(v: f64, sig: u32) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    // Fast path: an exact whole number below 1e15 — the same ceiling
    // `format_display_number` uses to decide whether to render via an
    // integer cast — passes through unrounded instead of being truncated to
    // `sig` figures. This is deliberately NOT `10^sig`: an exact large
    // integer (e.g. a MONEY total or a large count) with more than `sig`
    // digits, such as `1_000_000_000_001`, previously round-tripped
    // losslessly (format_display_number rendered it via `{}` on an `i64`
    // cast with no rounding at all), and truncating it to `sig` figures
    // would zero out its trailing digits — a real display regression for
    // exact integers, not just noise cleanup. Bounding the exemption at 1e15
    // instead keeps that lossless behaviour for every value
    // format_display_number would render as a bare integer anyway, while
    // still cleaning up noisy (non-whole) values and whole numbers at or
    // beyond 1e15. This function also runs once per scalar during recursive
    // composite rendering (List/Set/Map/Matrix), so skipping the allocating
    // format!/parse round-trip for already-clean whole values is also a
    // perf win. Noisy near-whole values such as `105.00000000000001` have
    // `v != v.trunc()` and correctly fall through to the round-trip below,
    // as does any whole number at or beyond 1e15.
    if renders_as_integer(v) {
        return v;
    }
    format!("{:.*e}", (sig - 1) as usize, v)
        .parse::<f64>()
        .unwrap_or(v)
}

/// Format a floating-point number for display: whole numbers render without
/// decimal points (e.g. `80.0` → `"80"`), and values are first rounded to
/// [`DISPLAY_SIG_FIGS`] significant figures to clean up 1-ulp f64 noise
/// (e.g. `6.3999999999999995` → `"6.4"`).
///
/// Reached by [`Value::format_display`](crate::Value::format_display), [`Value::format_display_pair`](crate::Value::format_display_pair), and
/// [`Value::format_display_triple`](crate::Value::format_display_triple) — i.e. the GUI values panel, the debug
/// MCP `engine_state` snapshot, the GUI constraint pretty-printer
/// (`format_expr`), and `reify-expr` string interpolation (`interp_render`
/// calls `format_display()` directly). It is *not* reached by
/// [`Value::format_hover`](crate::Value::format_hover) (LSP hover) or the raw `impl Display for Value`
/// (used by `reify eval`'s plain `id = value` cell printing and
/// `reify-cli`'s MCP value-change tracking) — both of those format floats
/// via Rust's unrounded shortest-round-trip `Display` and are unaffected by
/// the [`DISPLAY_SIG_FIGS`] floor.
pub fn format_display_number(v: f64) -> String {
    let v = round_to_sig_figs(v, DISPLAY_SIG_FIGS);
    if renders_as_integer(v) {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

/// Relative snap-to-zero threshold for [`format_display_number_rel`] (task
/// 5339, follow-up papercut to 5198).
///
/// Bracketed by the two observed ratios, not guessed: the `BottomDeck.centroid`
/// dust ratio is `3.86564423998e-13 / 21.5084347502 ≈ 1.80e-14` (must snap),
/// and the smallest legitimate tolerance ratio is `0.00005 / 21.5 ≈ 2.33e-6`
/// (task 5198; must survive). `1e-9` sits ~5 and ~3 orders from them
/// respectively.
///
/// This is three orders coarser than the ~1e-12 relative resolution
/// [`DISPLAY_SIG_FIGS`] already provides, so a genuine term in the
/// 1e-12..1e-9 band (e.g. `1e-10` next to a `1.0` sibling) is
/// display-representable yet snapped anyway. That band is knowingly
/// sacrificed for margin on both sides — tighten only on a newly observed
/// case that actually falls inside it.
const DISPLAY_REL_ZERO_EPSILON: f64 = 1e-9;

/// Format `v` like [`format_display_number`] does, but additionally snap it
/// to `"0"` when it is dust *relative to* `reference` — the max-magnitude
/// leaf in the containing aggregate (task 5339).
///
/// This is the relative counterpart to `format_display_number`'s absolute
/// 1-ulp cleanup, which has no sibling context and so cannot see that
/// `3.86564423998e-13` is dust next to `21.5084347502`. Non-snapping
/// values delegate to the byte-identical `format_display_number`, keeping
/// this purely additive over the task-5198 behaviour.
///
/// The `reference` finite-and-positive guard is load-bearing: it is what
/// stops a single `inf` or zero sibling from zeroing out otherwise
/// legitimate finite components.
pub(super) fn format_display_number_rel(v: f64, reference: f64) -> String {
    if reference.is_finite() && reference > 0.0 && v != 0.0 && v.abs() < DISPLAY_REL_ZERO_EPSILON * reference {
        return "0".to_string();
    }
    format_display_number(v)
}

/// Render `exponent` as Unicode superscript digits, with `⁻` (U+207B) for a
/// negative value — the exponent half of PRD display-unit-preference §5c's
/// `4.2×10⁻³` form.
///
/// The glyphs come from two different Unicode blocks: `¹` `²` `³` are Latin-1
/// Supplement code points (U+00B9/U+00B2/U+00B3) while `⁰` and `⁴`-`⁹` live in
/// Superscripts and Subscripts (U+2070, U+2074-U+2079). A contiguous-range
/// mapping would silently mangle three of the ten, so they are tabulated.
fn superscript_exponent(exponent: i32) -> String {
    const SUPERSCRIPT_DIGITS: [char; 10] = [
        '\u{2070}', '\u{00B9}', '\u{00B2}', '\u{00B3}', '\u{2074}', '\u{2075}', '\u{2076}',
        '\u{2077}', '\u{2078}', '\u{2079}',
    ];
    let mut out = String::new();
    if exponent < 0 {
        out.push('\u{207B}');
    }
    // Format the magnitude via `unsigned_abs` so `i32::MIN` cannot overflow.
    for byte in exponent.unsigned_abs().to_string().bytes() {
        out.push(SUPERSCRIPT_DIGITS[(byte - b'0') as usize]);
    }
    out
}

/// Render a `(mantissa, exponent)` split as PRD display-unit-preference §5c's
/// engineering notation, e.g. `4.2×10⁻³`.
///
/// The mantissa goes through [`format_display_number`] like every other
/// display magnitude, so an auto-scaled cell keeps the same
/// sig-fig/trailing-zero convention as a plain one.
///
/// ASCII `4.2e-3` was considered and declined: §5c's worked example shows the
/// `×10ⁿ` form, and this crate still emits Unicode in display strings — the
/// composed `Display` fallback keeps its U+00B7 separator (`kg·m^-3`), which
/// contract C2 accepts because an arbitrary `DimensionVector` has no finite
/// enumeration to curate.
///
/// Task λ (#5788) ASCII-normalized the finite curated LABEL tables (`mm²`,
/// `mm³`, `kg/m³` are now `mm^2`, `mm^3`, `kg/m^3`) but deliberately left this
/// formatter alone, per PRD §10: it formats the NUMBER, not the unit, so there
/// is no `@display(...)` literal for a grammar to accept. See the fence test
/// `engineering_notation_keeps_its_superscript_digits`.
///
/// An `exponent` of zero short-circuits to the bare mantissa. That is
/// unreachable from
/// [`DimensionLadder::auto_scaled`](reify_core::DimensionLadder::auto_scaled)
/// — an exponent-0 magnitude is by definition in band at the anchor rung, so
/// a rung would have been selected instead — but is guarded so the helper is
/// total.
fn format_engineering(mantissa: f64, exponent: i32) -> String {
    let magnitude = format_display_number(mantissa);
    if exponent == 0 {
        return magnitude;
    }
    format!("{magnitude}\u{00D7}10{}", superscript_exponent(exponent))
}

/// Map a DimensionVector to a human-readable SI unit label.
///
/// Used by [`Value::format_hover`](crate::Value::format_hover) for user-facing display, which renders
/// the RAW (unscaled) `si_value` — so a curated name is only safe to adopt
/// here when it is valid *at that raw magnitude*.
///
/// `LENGTH`/`AREA`/`VOLUME`/`ANGLE` keep their own hardcoded raw-SI arms
/// (`"m"`/`"m^2"`/`"m^3"`/`"rad"`) rather than the unit-ladder registry's
/// curated name, because their registry default rung is *scaled*
/// (mm/mm^2/mm^3/deg) — adopting it here would misrender the raw magnitude
/// (e.g. a raw `0.08` m would read `"0.08 mm"`). `MONEY` and dimensionless
/// keep their own arms too: Money is not a registry ladder dimension, and
/// dimensionless has no unit at all.
///
/// For any other dimension, this consults [`registry_display_default`]
/// (task #5232's unit-ladder registry, PRD display-unit-preference §4) and
/// adopts its curated name ONLY when the default rung's `si_scale` is
/// exactly `1.0` — i.e. the curated name is itself a raw-SI unit, valid at
/// the raw magnitude `format_hover` renders. This curates Mass, Pressure,
/// Density, Force, Energy, and Power (all coherent-SI by construction).
/// Any dimension without a scale-1.0 registry entry falls back to
/// composing the base-SI unit label from
/// [`Display`](std::fmt::Display) (e.g. `"kg·m^-3"` for mass density)
/// rather than a bare placeholder — hence the `Cow` return: known arms
/// borrow a `'static` string, the composed fallback owns a freshly
/// formatted one.
///
/// # Stability — PROVISIONAL public surface
///
/// Widened from a private helper by task λ (#5788, §11 Q2) so task μ can read
/// the curated raw-SI label across the crate boundary. Task #6674 then added
/// the first real consumers — the `Value::Scalar` and `Value::Complex` arms of
/// [`Display`](std::fmt::Display), which source the `reify eval` cell's unit
/// from here — so the `&DimensionVector -> Cow<'static, str>` shape is now
/// settled as adequate for a label-only caller. That consumer is IN-CRATE,
/// though: the CROSS-CRATE `pub` widening λ made for μ still has no non-test
/// caller outside the crate, so the open question is the visibility, not the
/// signature, and narrowing back to `pub(crate)` remains on the table.
/// `crates/reify-ir/tests/api_surface.rs` records this under its explicit
/// `PROVISIONAL SURFACE` banner, NOT in the pinned contract: it records only
/// that both the flat and module-path spellings resolve, and that file states
/// outright that narrowing an item below the banner is a normal edit rather
/// than an API break. Narrowing therefore means deleting that block, not
/// arguing a contract change.
///
/// #6674 pre-empted only the coherent-SI LABEL half of L4 task #5235's eval
/// call site; #5235 REPLACES this call rather than extending it, and still
/// owns the `DisplayPreference` plumbing, the Length→mm / Angle→deg MAGNITUDE
/// change, and the three other surfaces.
/// In-crate callers wanting the rendered value should keep using
/// [`Value::format_hover`](crate::Value::format_hover) / `format_display_pair` / `resolve_display`, which
/// remain the stable surface.
pub fn dimension_unit_label(dim: &DimensionVector) -> Cow<'static, str> {
    if *dim == DimensionVector::LENGTH {
        Cow::Borrowed("m")
    } else if *dim == DimensionVector::AREA {
        Cow::Borrowed("m^2")
    } else if *dim == DimensionVector::VOLUME {
        Cow::Borrowed("m^3")
    } else if *dim == DimensionVector::ANGLE {
        Cow::Borrowed("rad")
    } else if *dim == DimensionVector::MONEY {
        Cow::Borrowed("USD")
    } else if dim.is_dimensionless() {
        Cow::Borrowed("")
    } else if let Some((si_scale, label)) = registry_display_default(dim) {
        if si_scale == 1.0 {
            Cow::Borrowed(label)
        } else {
            Cow::Owned(format!("{dim}"))
        }
    } else {
        Cow::Owned(format!("{dim}"))
    }
}

/// A single resolved display rung: a unit label and its SI scale factor.
///
/// Represents a rung that has *already won* PRD display-unit-preference
/// §6.1's precedence order (e.g. an explicit `@display` annotation or a
/// user-picked GUI unit) — [`resolve_display`] renders `si_value /
/// si_scale` under `label` directly and does **not** re-run that
/// precedence itself.
// G-allow: shared display formatter input type (PRD display-unit-preference §6.2); the four surfaces route onto it in L4 task #5235 (pending) — no non-test caller until then
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayPreference {
    /// User-facing unit label (e.g. `"mm"`, `"L"`, `"kPa"`).
    pub label: String,
    /// `display_magnitude = si_value / si_scale`.
    pub si_scale: f64,
}

impl DisplayPreference {
    /// Construct a resolved display preference from a label and SI scale factor.
    pub fn new(label: impl Into<String>, si_scale: f64) -> Self {
        Self {
            label: label.into(),
            si_scale,
        }
    }
}

/// Process-wide cache of [`reify_core::unit_ladders`]'s registry, populated
/// once on first use.
///
/// Both [`resolve_display`] and [`dimension_unit_label`] consult this via
/// [`registry_ladder`] rather than calling `unit_ladders()` directly, so the
/// registry's ~30 `String`s are allocated once per process (not once per
/// format call) and both callers can return borrowed `&'static str` labels.
static LADDERS: OnceLock<Vec<reify_core::DimensionLadder>> = OnceLock::new();

/// Look up `dim`'s curated default display rung in the cached unit-ladder
/// registry (task #5232 / PRD display-unit-preference §4), keyed by
/// [`DimensionVector::canonical_name`].
///
/// Returns `Some((si_scale, label))` for the ladder's `is_default` rung, or
/// `None` when `dim` has no `canonical_name()` (e.g. dimensionless or a
/// composite dimension) or is not present in the registry (e.g. `Money`,
/// `Velocity`) — callers fall through to their own uncurated handling in
/// that case.
fn registry_display_default(dim: &DimensionVector) -> Option<(f64, &'static str)> {
    let ladder = registry_ladder(dim)?;
    let default_rung = ladder.units.iter().find(|u| u.is_default)?;
    Some((default_rung.si_scale, default_rung.label.as_str()))
}

/// Look up `dim`'s whole ladder in the cached unit-ladder registry, keyed by
/// [`DimensionVector::canonical_name`].
///
/// The single lookup path every registry consumer shares — [`resolve_display`]
/// (which resolves the whole of §6.1 rungs 3/4 from the ladder it gets back,
/// auto-scaled *and* static) and [`registry_display_default`] (which narrows to
/// the `is_default` rung for [`dimension_unit_label`]) — so no two can disagree
/// about which ladder a dimension resolves to. Returns `None` when `dim` has no
/// `canonical_name()` or is not in the registry — see
/// [`registry_display_default`] for the caller contract.
fn registry_ladder(dim: &DimensionVector) -> Option<&'static reify_core::DimensionLadder> {
    let name = dim.canonical_name()?;
    let ladders = LADDERS.get_or_init(reify_core::unit_ladders);
    ladders.iter().find(|l| l.dimension == name)
}

/// Shared display formatter (PRD display-unit-preference §6.2): resolve an
/// SI-stored scalar to a `(formatted_magnitude, unit_label)` pair.
///
/// `preference`, when `Some`, is a rung that has already won §6.1's
/// precedence order — this renders `si_value / preference.si_scale` under
/// `preference.label` directly and does not re-run precedence. A
/// `preference` whose `si_scale` is zero or non-finite is treated as if it
/// were absent (guards against a garbage `DisplayPreference` producing an
/// `inf`/`NaN` display magnitude): this falls through to the `None`
/// handling below instead. When `None` (or the preference was degenerate),
/// falls through §6.1 rungs 3-5: the dimension's curated registry ladder
/// (rungs 3/4, via [`registry_ladder`]), then `is_dimensionless()` (empty
/// label), then the composed base-SI [`Display`](std::fmt::Display) fallback
/// (rung 5).
///
/// The magnitude is always formatted via [`format_display_number`], so
/// this stays numerically consistent with [`Value::format_display_pair`](crate::Value::format_display_pair).
///
/// **§5d — an explicit pin suppresses auto-scaling.** The `Some(pref)` early
/// return below *is* that rule: a pin that has won §6.1's precedence renders
/// at its own rung regardless of magnitude, and never reaches the auto-scaling
/// arm at all. No separate flag, guard or bypass implements §5d — it is
/// structural.
///
/// **§5e — rung 3 is where auto-scaling engages.** With no pin (or a
/// degenerate one), the dimension's ladder decides via
/// [`DimensionLadder::auto_scaled`](reify_core::DimensionLadder::auto_scaled):
/// a default-ON dimension (Length, Area, Volume) hops to whichever rung keeps
/// the mantissa in band, falling back to §5c engineering notation when none
/// does; a default-OFF or structurally excluded one stays on its static
/// default rung, which is byte-identical to the pre-§5 output.
// G-allow: shared display formatter (PRD display-unit-preference §6.2); the four surfaces route onto it in L4 task #5235 (pending) — no non-test caller until then
pub fn resolve_display(
    si_value: f64,
    dimension: &DimensionVector,
    preference: Option<&DisplayPreference>,
) -> (String, String) {
    // §5d: an explicit pin is authoritative and stable regardless of
    // magnitude, so it returns before auto-scaling is ever consulted.
    if let Some(pref) = preference
        && pref.si_scale.is_finite()
        && pref.si_scale != 0.0
    {
        return (
            format_display_number(si_value / pref.si_scale),
            pref.label.clone(),
        );
    }
    // §5e rung 3: unpinned, so the dimension's auto-scale posture decides.
    if let Some(ladder) = registry_ladder(dimension) {
        match ladder.auto_scaled(si_value) {
            reify_core::AutoScaleChoice::Rung(rung) => {
                return (
                    format_display_number(si_value / rung.si_scale),
                    rung.label.clone(),
                );
            }
            // §5c: no rung fits, so render the magnitude against the static
            // default rung in engineering notation.
            reify_core::AutoScaleChoice::Engineering {
                rung,
                mantissa,
                exponent,
            } => {
                return (format_engineering(mantissa, exponent), rung.label.clone());
            }
            // Posture gate said no (or the magnitude is unusable), so rungs
            // 3/4 render at the ladder's static default rung exactly as they
            // did before §5. Resolved from the `ladder` already in hand rather
            // than via `registry_display_default`, which would re-run
            // `canonical_name()` and a second scan of the registry for the
            // ladder this arm is already holding — and this is the common path
            // for every default-OFF and structurally-excluded dimension (Mass,
            // Pressure, Density, Angle, Force, Energy, Power). A ladder with no
            // `is_default` rung falls through to rung 5 below, as before.
            reify_core::AutoScaleChoice::Static => {
                if let Some(rung) = ladder.units.iter().find(|u| u.is_default) {
                    return (
                        format_display_number(si_value / rung.si_scale),
                        rung.label.clone(),
                    );
                }
            }
        }
    }
    if dimension.is_dimensionless() {
        return (format_display_number(si_value), String::new());
    }
    (format_display_number(si_value), format!("{dimension}"))
}

#[cfg(test)]
mod tests;
