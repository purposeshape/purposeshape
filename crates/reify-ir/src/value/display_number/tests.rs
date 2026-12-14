use super::*;

// ── dimension_unit_label registry curation tests (task #5234) ────────────
// dimension_unit_label now sources curated names from L1's unit-ladder
// registry (reify_core::unit_ladders, via registry_display_default) for
// any dimension whose default rung has si_scale == 1.0 — Mass, Pressure,
// Density, Force, Energy, Power. format_display_pair's `to_display_units`
// is UNCHANGED by this task and still composes MASS_DENSITY's base-SI
// symbols ("kg·m^-3") — seeing "kg/m³" here (hover) and "kg·m^-3" there
// (GUI-cell / format_display_pair) for the same dimension is an
// expected, temporary divergence that L4/L6 (tasks #5235/#5237) unify.

#[test]
fn dimension_unit_label_mass_density_uses_curated_registry_name() {
    assert_eq!(
        dimension_unit_label(&DimensionVector::MASS_DENSITY),
        "kg/m^3",
        "dimension_unit_label(MASS_DENSITY) should adopt the registry's curated \"kg/m^3\", not compose \"kg·m^-3\""
    );
}

#[test]
fn dimension_unit_label_curates_scale_one_registry_dims() {
    // Pressure/Force/Energy/Power all have a coherent-SI (si_scale ==
    // 1.0) default rung in the registry, so dimension_unit_label should
    // now adopt their curated names instead of composing base-SI symbols.
    assert_eq!(dimension_unit_label(&DimensionVector::PRESSURE), "Pa");
    assert_eq!(dimension_unit_label(&DimensionVector::FORCE), "N");
    assert_eq!(dimension_unit_label(&DimensionVector::ENERGY), "J");
    assert_eq!(dimension_unit_label(&DimensionVector::POWER), "W");
}

#[test]
fn dimension_unit_label_curates_frequency_and_stiffness() {
    // Task #6674 grows the curated set (PRD display-unit-preference §4,
    // final bullet) with two more coherent-SI ladders.
    assert_eq!(dimension_unit_label(&DimensionVector::FREQUENCY), "Hz");
    assert_eq!(dimension_unit_label(&DimensionVector::STIFFNESS), "N/m");
    // TRANSLATIONAL_STIFFNESS is the SAME DimensionVector as STIFFNESS
    // (reify_core's NAMED_DIMENSIONS — the alias row sits after "Stiffness" so
    // canonical_name() keeps reporting "Stiffness"), so the alias
    // inherits the curation for free. Stated as behaviour rather than a
    // name-identity assertion: whichever name the registry is keyed on,
    // reaching the dimension through the alias must still yield "N/m".
    assert_eq!(
        dimension_unit_label(&DimensionVector::TRANSLATIONAL_STIFFNESS),
        "N/m",
        "the TranslationalStiffness alias must inherit Stiffness's curated label"
    );
}

#[test]
fn dimension_unit_label_scaled_default_rung_dims_stay_on_raw_si_label() {
    // Length/Angle's registry default rung is SCALED (mm @ 1e-3, deg @
    // π/180), but dimension_unit_label's caller (format_hover) renders
    // the RAW si_value — so these must NOT adopt the registry's scaled
    // label (which would misrender the raw magnitude, e.g. "0.08 mm" for
    // a raw 0.08 m) and must stay on their existing raw-SI arms.
    assert_eq!(
        dimension_unit_label(&DimensionVector::LENGTH),
        "m",
        "LENGTH must stay \"m\" (raw SI), not adopt the registry's scaled \"mm\" label"
    );
    assert_eq!(
        dimension_unit_label(&DimensionVector::ANGLE),
        "rad",
        "ANGLE must stay \"rad\" (raw SI), not adopt the registry's scaled \"deg\" label"
    );
}

#[test]
fn dimension_unit_label_unaffected_arms_unchanged() {
    // Mass's registry default rung is already si_scale == 1.0 with label
    // "kg", so curation is a no-op in output (even though it now flows
    // through the registry lookup instead of a hardcoded arm).
    // Dimensionless is untouched by the registry lookup entirely.
    assert_eq!(dimension_unit_label(&DimensionVector::MASS), "kg");
    assert_eq!(dimension_unit_label(&DimensionVector::DIMENSIONLESS), "");
}

/// S3's curated alphabet, per task λ (#5788) contract C2: the two raw-SI
/// arms that carry an exponent spell it ASCII (`m^2`/`m^3`), not with the
/// Latin-1 superscripts U+00B2/U+00B3.
///
/// This closes a real coverage gap rather than restating an existing pin.
/// Every SIBLING arm of `dimension_unit_label` is already pinned — LENGTH
/// and ANGLE by `..._scaled_default_rung_dims_stay_on_raw_si_label`, MONEY
/// by `..._money_returns_usd`, MASS/dimensionless by
/// `..._unaffected_arms_unchanged` — but AREA and VOLUME, the two arms C2
/// actually moves, are covered by NO test today. Flipping them without
/// this would be an untested production change.
///
/// The unchanged neighbours are asserted alongside deliberately: the arms
/// are an if-else chain over `DimensionVector` equality, so a future
/// reordering could silently reroute a dimension into the composed
/// `Display` fallback (`"kg·m^-3"`-style) while the AREA/VOLUME pins alone
/// still passed.
///
/// The negative sweep is what makes the pin unfalsifiable by relabelling:
/// on its own the positive `assert_eq!`s would also be satisfied by some
/// third spelling, and on its own the sweep would be satisfied by the arms
/// returning `""`. Superscripts are written as `\u{00B2}`/`\u{00B3}`
/// escapes (addendum L2) so this test survives a glyph-normalizing tool —
/// which would otherwise rewrite the very characters it exists to reject.
#[test]
fn dimension_unit_label_uses_ascii_exponent_labels() {
    // The two arms C2 moves.
    assert_eq!(
        dimension_unit_label(&DimensionVector::AREA),
        "m^2",
        "AREA's raw-SI arm must spell its exponent ASCII"
    );
    assert_eq!(
        dimension_unit_label(&DimensionVector::VOLUME),
        "m^3",
        "VOLUME's raw-SI arm must spell its exponent ASCII"
    );

    // Unchanged neighbours: a reordered if-else chain must not reroute
    // these into the composed fallback.
    assert_eq!(dimension_unit_label(&DimensionVector::LENGTH), "m");
    assert_eq!(dimension_unit_label(&DimensionVector::ANGLE), "rad");
    assert_eq!(dimension_unit_label(&DimensionVector::MONEY), "USD");
    assert_eq!(dimension_unit_label(&DimensionVector::MASS), "kg");

    // Negative sweep: no superscript exponent glyph in any curated arm.
    for dim in [
        DimensionVector::AREA,
        DimensionVector::VOLUME,
        DimensionVector::MASS_DENSITY,
    ] {
        let label = dimension_unit_label(&dim);
        for bad in ['\u{00B2}', '\u{00B3}'] {
            assert!(
                !label.contains(bad),
                "dimension_unit_label({dim:?}) returned {label:?}, which contains {bad:?}"
            );
        }
    }
}

/// THE PRD-§10 FENCE, the value module's twin of dimension.rs's
/// `s1_composed_labels_keep_middot_separator`. Green before task λ (#5788)
/// and required to STAY green after it: the ENGINEERING-NOTATION formatter
/// keeps its superscript digits, and λ must not "finish the job" by
/// normalizing them too.
///
/// WHY the split is not arbitrary. `×10ⁿ` formats the NUMBER, not the
/// unit. C2 normalizes the finite curated LABEL tables because a label is
/// something a user types into `@display(...)` and a grammar must accept —
/// but `1.27×10³ kg/m^3` is not a literal form in any grammar, so there is
/// nothing to accept and nothing to normalize. PRD §10 puts the magnitude
/// formatter explicitly out of scope.
///
/// WHY this is a test and not a comment: the value module carries 27 glyph-bearing
/// lines, and in three places (`resolve_display_none_renders_engineering_
/// notation_when_no_rung_fits`) a `×10ⁿ` MAGNITUDE and a curated LABEL sit
/// on ADJACENT LINES — so the site a sweep must skip is one line from the
/// site it must hit. A comment saying "do not sweep" is invisible to the
/// next agent running a regex over this file; a failing assertion is not.
#[test]
fn engineering_notation_keeps_its_superscript_digits() {
    assert_eq!(
        superscript_exponent(3),
        "\u{00B3}",
        "the exponent half of §5c's ×10ⁿ form stays Unicode"
    );

    let rendered = format_engineering(1.27, 3);
    assert!(
        rendered.contains('\u{00D7}'),
        "engineering notation must keep U+00D7 (×), got {rendered:?}"
    );
    assert!(
        rendered.contains('\u{00B3}'),
        "engineering notation must keep its superscript digits, got {rendered:?}"
    );
    assert!(
        !rendered.contains("10^3"),
        "the magnitude formatter must NOT be ASCII-normalized like the \
         curated labels were — PRD §10 puts it out of scope; got {rendered:?}"
    );
}

// ── resolve_display shared formatter tests (task #5234 step-1) ───────────
// PRD display-unit-preference §6.2: `resolve_display` is the new shared
// formatter the four L4 call sites (task #5235) will route onto. These
// lock its contract ahead of any caller: `preference: None` falls through
// §6.1 rungs 3-5 (curated registry default, dimensionless, composed
// fallback); `preference: Some` renders the already-resolved rung
// directly without re-running precedence.

#[test]
fn resolve_display_none_curated_scale_one_dims_render_raw_magnitude() {
    assert_eq!(
        resolve_display(101_325.0, &DimensionVector::PRESSURE, None),
        ("101325".to_string(), "Pa".to_string()),
        "Pressure's default rung has si_scale 1.0, so the raw SI magnitude is the display magnitude"
    );
    assert_eq!(
        resolve_display(2.5, &DimensionVector::MASS, None),
        ("2.5".to_string(), "kg".to_string())
    );
    assert_eq!(
        resolve_display(1270.0, &DimensionVector::MASS_DENSITY, None),
        ("1270".to_string(), "kg/m^3".to_string())
    );
    assert_eq!(
        resolve_display(250.0, &DimensionVector::FORCE, None),
        ("250".to_string(), "N".to_string())
    );
    assert_eq!(
        resolve_display(1500.0, &DimensionVector::ENERGY, None),
        ("1500".to_string(), "J".to_string())
    );
    assert_eq!(
        resolve_display(750.0, &DimensionVector::POWER, None),
        ("750".to_string(), "W".to_string())
    );
}

/// Rung-3 output for the dimensions whose curated default rung is a
/// *scaled* one.
///
/// The Area and Volume expectations moved with task #5236: PRD §5e makes
/// rung 3 the point where a default-ON dimension auto-scales, so Area
/// `0.0045` is now `45 cm²` (was `4500 mm²`) and Volume `0.007` is now
/// `7 L` (was `7000000 mm³` — and `7 L` is the PRD's own G1 figure,
/// reached here with no `@display` pin at all). These lines encoded
/// pre-§5 rung-3 behaviour that §5 changes on purpose, so they are
/// updated rather than preserved.
///
/// The other two rows are unchanged and say why the change is narrow:
/// Length `0.08` already reads `80 mm` in band, so it hops zero rungs;
/// Angle carries `auto_scale: None` (§5b excludes discrete deg/rad), so
/// the policy never engages for it.
///
/// No user-visible surface moves yet either way — `resolve_display` still
/// has no production caller until L4 (#5235) routes the four surfaces
/// onto it.
#[test]
fn resolve_display_none_scaled_default_rung_dims_scale_magnitude_and_label() {
    assert_eq!(
        resolve_display(0.08, &DimensionVector::LENGTH, None),
        ("80".to_string(), "mm".to_string())
    );
    assert_eq!(
        resolve_display(0.0045, &DimensionVector::AREA, None),
        ("45".to_string(), "cm^2".to_string())
    );
    assert_eq!(
        resolve_display(0.007, &DimensionVector::VOLUME, None),
        ("7".to_string(), "L".to_string())
    );
    assert_eq!(
        resolve_display(std::f64::consts::PI, &DimensionVector::ANGLE, None),
        ("180".to_string(), "deg".to_string())
    );
}

/// §5e rung 3, default-ON: an unpinned Length hops to whichever rung keeps
/// the mantissa in `[1, 1000)`, and — per §5b's stability argument — hops
/// as few rungs off the familiar default as possible.
#[test]
fn resolve_display_none_default_on_dims_hop_to_the_in_band_rung() {
    assert_eq!(
        resolve_display(5.0, &DimensionVector::LENGTH, None),
        ("500".to_string(), "cm".to_string()),
        "5 m is 5000 mm (out of band), so it hops one rung to 500 cm"
    );
    assert_eq!(
        resolve_display(50.0, &DimensionVector::LENGTH, None),
        ("50".to_string(), "m".to_string()),
        "50 m needs two hops: 50000 mm and 5000 cm are both out of band"
    );
    assert_eq!(
        resolve_display(0.5, &DimensionVector::LENGTH, None),
        ("500".to_string(), "mm".to_string()),
        "0.5 m is in band at BOTH mm (500) and cm (50); the minimal hop wins"
    );

    // §5a's decimal-sibling eligibility, observed end-to-end: an unpinned
    // metric Length can never flip unit *system* into inches, at any
    // magnitude.
    for exponent in -6..=6 {
        for mantissa in [1.0, 2.5, 4.2, 7.5] {
            let si_value = mantissa * 10f64.powi(exponent);
            for signed in [si_value, -si_value] {
                let (_, label) = resolve_display(signed, &DimensionVector::LENGTH, None);
                assert_ne!(
                    label, "in",
                    "auto-scaling flipped an unpinned metric Length to inches at {signed}"
                );
            }
        }
    }
}

/// §5b/§5e, the no-op half: a default-OFF dimension (Mass, Pressure,
/// Density — `enabled: false`) and a structurally excluded one (Angle,
/// Force, Energy, Power — `auto_scale: None`) render their static default
/// rung's raw magnitude, full stop, however far out of band it sits. §5e
/// also states engineering notation does not apply to them either, so no
/// output here may contain `×10`.
///
/// This is the behavioural anchor for the `enabled` posture pinned in
/// `reify_core::display_units`: it observes the *consequence* of the
/// default-ON/OFF split rather than echoing the flag.
#[test]
fn resolve_display_none_default_off_and_excluded_dims_never_auto_scale() {
    let cases: &[(DimensionVector, f64, &str, &str)] = &[
        // Default-OFF (§5b): each magnitude is far outside [1, 1000), and
        // each ladder has a rung that would take it in band — g for Mass,
        // kPa for Pressure, g/cm³ for Density — which the posture forbids.
        (DimensionVector::MASS, 2.5e-6, "0.0000025", "kg"),
        (DimensionVector::PRESSURE, 1.01325e5, "101325", "Pa"),
        (
            DimensionVector::MASS_DENSITY,
            7850.0,
            "7850",
            "kg/m^3",
        ),
        // Structurally excluded (`auto_scale: None`).
        (DimensionVector::ANGLE, std::f64::consts::PI, "180", "deg"),
        (DimensionVector::FORCE, 250_000.0, "250000", "N"),
        (DimensionVector::ENERGY, 1.5e-5, "0.000015", "J"),
        (DimensionVector::POWER, 750_000.0, "750000", "W"),
    ];

    for (dimension, si_value, magnitude, label) in cases {
        let actual = resolve_display(*si_value, dimension, None);
        assert_eq!(
            actual,
            (magnitude.to_string(), label.to_string()),
            "{dimension:?} @ {si_value} must render its static default rung unchanged"
        );
        assert!(
            !actual.0.contains('\u{00D7}'),
            "{dimension:?} @ {si_value} reached engineering notation, which §5e forbids \
             for default-OFF and excluded dimensions: {actual:?}"
        );
    }
}

/// §5d: an explicit unit pin is authoritative and stable regardless of
/// magnitude — auto-scaling only acts on a cell with no pin. This is a
/// regression lock on `resolve_display`'s existing `Some(pref)` early
/// return rather than new behaviour: that early return **is** the
/// pin-suppression rule, so §5d needs no separate flag or guard.
///
/// The Volume cases are §5d's own worked tie-in to G1: `capacity` is
/// pinned to `"L"`, and even if an edit drove it to `0.0007 m³` or
/// `0.7 m³` the cell stays in liters rather than hopping to mL or m³.
#[test]
fn resolve_display_some_preference_suppresses_auto_scaling() {
    let liters = DisplayPreference::new("L", 1e-3);
    assert_eq!(
        resolve_display(0.0007, &DimensionVector::VOLUME, Some(&liters)),
        ("0.7".to_string(), "L".to_string()),
        "a pinned rung stays pinned below the band — no hop to mL"
    );
    assert_eq!(
        resolve_display(0.7, &DimensionVector::VOLUME, Some(&liters)),
        ("700".to_string(), "L".to_string())
    );

    // A pin can also hold a Length at a rung auto-scaling would have moved
    // off, in both directions — including one far enough out of band that
    // an unpinned cell would reach §5c's engineering notation.
    let mm = DisplayPreference::new("mm", 1e-3);
    assert_eq!(
        resolve_display(5.0, &DimensionVector::LENGTH, Some(&mm)),
        ("5000".to_string(), "mm".to_string()),
        "unpinned this would read 500 cm; the pin holds it at mm"
    );
    let tiny = resolve_display(1e-9, &DimensionVector::LENGTH, Some(&mm));
    assert_eq!(tiny, ("0.000001".to_string(), "mm".to_string()));
    assert!(
        !tiny.0.contains('\u{00D7}'),
        "a pinned rung must never render in engineering notation: {tiny:?}"
    );
}

/// §5c: when auto-scaling is on but no rung keeps the mantissa in band,
/// the magnitude renders in engineering notation at the ladder's static
/// default rung — the `4.2×10⁻³`-style form the PRD's own example shows.
///
/// Area `0.5 m²` is the registry's genuine coverage gap: its eligible
/// rungs span SI `[1e-6, 0.1) ∪ [1, 1000)`, so nothing lands in band
/// there (5e5 mm², 5e3 cm², 0.5 m²).
#[test]
fn resolve_display_none_renders_engineering_notation_when_no_rung_fits() {
    assert_eq!(
        resolve_display(0.5, &DimensionVector::AREA, None),
        (
            "500\u{00D7}10\u{00B3}".to_string(),
            "mm^2".to_string()
        ),
        "no Area rung lands in band at 0.5 m²"
    );

    // Negative and multi-digit exponents, pinning ⁻ (U+207B), the
    // Latin-1 ¹²³ code points and the two-digit exponent path.
    assert_eq!(
        resolve_display(1e-9, &DimensionVector::LENGTH, None),
        ("1\u{00D7}10\u{207B}\u{2076}".to_string(), "mm".to_string())
    );
    assert_eq!(
        resolve_display(5000.0, &DimensionVector::VOLUME, None),
        (
            "5\u{00D7}10\u{00B9}\u{00B2}".to_string(),
            "mm^3".to_string()
        )
    );

    // The mantissa goes through `format_display_number` like every other
    // display magnitude, so its sig-fig/trailing-zero convention holds and
    // no float noise leaks: 4.2e-9 m divides to a mantissa of
    // 4.200000000000001, which must render "4.2" — the exact shape of
    // §5c's own `4.2×10⁻³` example.
    assert_eq!(
        resolve_display(4.2e-9, &DimensionVector::LENGTH, None),
        (
            "4.2\u{00D7}10\u{207B}\u{2076}".to_string(),
            "mm".to_string()
        )
    );
    assert_eq!(
        resolve_display(0.5678, &DimensionVector::AREA, None),
        (
            "567.8\u{00D7}10\u{00B3}".to_string(),
            "mm^2".to_string()
        )
    );
}

/// Zero and non-finite magnitudes render at the static default rung and
/// never reach engineering notation — a cell reading `0×10⁰ mm` instead of
/// `0 mm` would be strictly worse than the pre-§5 output.
#[test]
fn resolve_display_none_zero_and_non_finite_never_reach_engineering_notation() {
    assert_eq!(
        resolve_display(0.0, &DimensionVector::LENGTH, None),
        ("0".to_string(), "mm".to_string())
    );
    for si_value in [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let (magnitude, label) = resolve_display(si_value, &DimensionVector::LENGTH, None);
        assert_eq!(
            label, "mm",
            "{si_value} must stay on the static default rung"
        );
        assert!(
            !magnitude.contains('\u{00D7}'),
            "{si_value} reached engineering notation: {magnitude:?}"
        );
    }
}

/// §5e end-to-end over the *whole* registry — the no-silent-gap guard.
///
/// Every ladder is driven through `resolve_display` at rung 3, so a newly
/// added dimension is picked up automatically rather than needing a
/// hand-maintained list. The dimension→`DimensionVector` mapping comes off
/// `reify_core::NAMED_DIMENSIONS`, the same way
/// `every_ladder_dimension_round_trips_through_canonical_name` does in
/// reify-core.
///
/// §5e admits exactly three outcomes and this pins all three:
///   * **default-ON, finite non-zero** — the magnitude either parses back
///     to an in-band value (a rung hop landed) or is engineering notation
///     with an in-band mantissa and a multiple-of-three exponent. There is
///     no third case: a bare out-of-band plain magnitude would mean the
///     policy silently gave up;
///   * **default-OFF or excluded** — the label is always the ladder's
///     curated `derived_unit_name` (L1's invariant: that equals the
///     `is_default` rung's label) and the string never contains `×10`;
///   * **zero or non-finite, any dimension** — the static default rung's
///     label, and no `×10`.
#[test]
fn resolve_display_none_honours_section5e_across_the_whole_registry() {
    /// Split an engineering-notation magnitude into its mantissa and
    /// exponent halves, or `None` if it is a plain magnitude.
    fn split_engineering(magnitude: &str) -> Option<(f64, i32)> {
        let (mantissa, exponent) = magnitude.split_once('\u{00D7}')?;
        let exponent = exponent
            .strip_prefix("10")
            .expect("engineering notation must read <mantissa>×10<exponent>");
        let digits: String = exponent
            .chars()
            .map(|c| match c {
                '\u{207B}' => '-',
                '\u{2070}' => '0',
                '\u{00B9}' => '1',
                '\u{00B2}' => '2',
                '\u{00B3}' => '3',
                '\u{2074}'..='\u{2079}' => char::from(b'4' + (c as u32 - 0x2074) as u8),
                other => panic!("unexpected glyph {other:?} in exponent {exponent:?}"),
            })
            .collect();
        Some((
            mantissa.parse().expect("mantissa must parse"),
            digits.parse().expect("exponent must parse"),
        ))
    }

    let mut sweep: Vec<f64> = Vec::new();
    for exponent in -12..=12 {
        for mantissa in [1.0, 2.5, 4.2, 7.5] {
            sweep.push(mantissa * 10f64.powi(exponent));
            sweep.push(-mantissa * 10f64.powi(exponent));
        }
    }
    let degenerate = [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

    for ladder in reify_core::unit_ladders() {
        let dim = *reify_core::NAMED_DIMENSIONS
            .iter()
            .find(|(_, name)| *name == ladder.dimension)
            .map(|(dim, _)| dim)
            .unwrap_or_else(|| panic!("no NAMED_DIMENSIONS entry for {:?}", ladder.dimension));
        let name = &ladder.dimension;
        let default_on = ladder.auto_scale.as_ref().is_some_and(|a| a.enabled);

        // Zero and non-finite never auto-scale, whatever the posture.
        for si_value in degenerate {
            let (magnitude, label) = resolve_display(si_value, &dim, None);
            assert_eq!(
                label, ladder.derived_unit_name,
                "{name} @ {si_value} left the static default rung"
            );
            assert!(
                !magnitude.contains('\u{00D7}'),
                "{name} @ {si_value} reached engineering notation: {magnitude:?}"
            );
        }

        for &si_value in &sweep {
            let (magnitude, label) = resolve_display(si_value, &dim, None);

            if !default_on {
                assert_eq!(
                    label, ladder.derived_unit_name,
                    "{name} @ {si_value} hopped a rung despite its §5b posture"
                );
                assert!(
                    !magnitude.contains('\u{00D7}'),
                    "{name} @ {si_value} reached engineering notation, which §5e \
                     forbids for default-OFF and excluded dimensions: {magnitude:?}"
                );
                continue;
            }

            match split_engineering(&magnitude) {
                Some((mantissa, exponent)) => {
                    assert_eq!(
                        exponent % 3,
                        0,
                        "{name} @ {si_value}: exponent {exponent} is not a multiple of three"
                    );
                    assert!(
                        mantissa.abs() >= 1.0 && mantissa.abs() < 1000.0,
                        "{name} @ {si_value}: mantissa {mantissa} outside [1, 1000)"
                    );
                }
                None => {
                    let rendered: f64 = magnitude
                        .parse()
                        .unwrap_or_else(|e| panic!("{name} @ {si_value}: {magnitude:?} {e}"));
                    assert!(
                        rendered.abs() >= 1.0 && rendered.abs() < 1000.0,
                        "{name} @ {si_value}: rendered {magnitude:?} is out of band and is \
                         not engineering notation — §5e admits no third outcome"
                    );
                }
            }
        }
    }
}

/// The exponent glyph mapper, direct. Covers every digit `0-9` at least
/// once plus the `⁻` (U+207B) sign prefix, because the glyphs come from
/// two different Unicode blocks — `¹²³` are Latin-1 Supplement code
/// points while `⁰⁴⁵⁶⁷⁸⁹` live in Superscripts and Subscripts — so a
/// naive contiguous-range mapping would silently mangle three of them.
#[test]
fn superscript_exponent_maps_every_digit_and_the_sign() {
    assert_eq!(superscript_exponent(0), "\u{2070}");
    assert_eq!(superscript_exponent(3), "\u{00B3}");
    assert_eq!(superscript_exponent(-3), "\u{207B}\u{00B3}");
    assert_eq!(superscript_exponent(12), "\u{00B9}\u{00B2}");
    assert_eq!(superscript_exponent(-6), "\u{207B}\u{2076}");
    assert_eq!(superscript_exponent(123), "\u{00B9}\u{00B2}\u{00B3}");
    assert_eq!(
        superscript_exponent(-123),
        "\u{207B}\u{00B9}\u{00B2}\u{00B3}"
    );
    // 4, 5, 7, 8, 9 — the remaining glyphs, all from the second block.
    assert_eq!(
        superscript_exponent(45_789),
        "\u{2074}\u{2075}\u{2077}\u{2078}\u{2079}"
    );
}

#[test]
fn resolve_display_none_dimensionless_renders_empty_label() {
    assert_eq!(
        resolve_display(3.0, &DimensionVector::DIMENSIONLESS, None),
        ("3".to_string(), "".to_string())
    );
}

#[test]
fn resolve_display_none_uncurated_dims_compose_base_unit_fallback() {
    assert_eq!(
        resolve_display(2.0, &DimensionVector::VELOCITY, None),
        ("2".to_string(), "m\u{b7}s^-1".to_string()),
        "Velocity has no registry ladder, so it falls through to the composed Display fallback"
    );
    assert_eq!(
        resolve_display(25.0, &DimensionVector::MONEY, None),
        ("25".to_string(), "USD".to_string()),
        "Money is not a ladder dimension, so composed Display yields \"USD\" naturally"
    );
}

#[test]
fn resolve_display_some_preference_renders_the_resolved_rung_directly() {
    let liters = DisplayPreference::new("L", 1e-3);
    assert_eq!(
        resolve_display(0.007, &DimensionVector::VOLUME, Some(&liters)),
        ("7".to_string(), "L".to_string()),
        "explicit preference overrides the registry default rung (mm^3)"
    );

    let cm = DisplayPreference::new("cm", 1e-2);
    assert_eq!(
        resolve_display(0.08, &DimensionVector::LENGTH, Some(&cm)),
        ("8".to_string(), "cm".to_string())
    );

    let kpa = DisplayPreference::new("kPa", 1e3);
    assert_eq!(
        resolve_display(101_325.0, &DimensionVector::PRESSURE, Some(&kpa)),
        ("101.325".to_string(), "kPa".to_string())
    );
}

#[test]
fn resolve_display_some_degenerate_scale_falls_back_to_none_handling() {
    // A `DisplayPreference` with a zero or non-finite `si_scale` must not
    // reach `si_value / si_scale` (that would render `inf`/`NaN`).
    // `resolve_display` treats it as if `preference` were absent, so the
    // result matches the `None` path for the same `(si_value, dimension)`.
    for degenerate_scale in [0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let broken = DisplayPreference::new("bogus", degenerate_scale);

        assert_eq!(
            resolve_display(101_325.0, &DimensionVector::PRESSURE, Some(&broken)),
            resolve_display(101_325.0, &DimensionVector::PRESSURE, None),
            "degenerate si_scale {degenerate_scale} must fall back to the curated registry default, not \"bogus\"/inf/NaN"
        );
        assert_eq!(
            resolve_display(101_325.0, &DimensionVector::PRESSURE, Some(&broken)),
            ("101325".to_string(), "Pa".to_string())
        );

        // Also lock the rung-5 (uncurated) fallback path for a dimension
        // with no registry ladder, so the guard is verified independent
        // of `registry_display_default` returning `Some`.
        assert_eq!(
            resolve_display(2.0, &DimensionVector::VELOCITY, Some(&broken)),
            resolve_display(2.0, &DimensionVector::VELOCITY, None),
        );

        // A default-ON dimension (task #5236): "treated as absent" must
        // land on the full §5e rung-3 result — the AUTO-SCALED rung —
        // not on the static default rung. Pressure above cannot
        // distinguish these (it is default-OFF, so both are "Pa"); Volume
        // can, because unpinned it hops mm³ → L.
        assert_eq!(
            resolve_display(0.007, &DimensionVector::VOLUME, Some(&broken)),
            resolve_display(0.007, &DimensionVector::VOLUME, None),
        );
        assert_eq!(
            resolve_display(0.007, &DimensionVector::VOLUME, Some(&broken)),
            ("7".to_string(), "L".to_string()),
            "a degenerate pin falls through to auto-scaled rung 3, not the static mm³ rung"
        );
    }
}

// ── format_display_number sig-fig rounding tests (task 5198 fix a) ───────
//
// format_display_number currently does `format!("{}", v)` with zero
// rounding, so Rust's shortest-round-trip printing faithfully renders
// 1-ulp f64 noise left over from the SI-m canonical storage round-trip.
// These pin both the noisy→clean cleanup and the pass-through invariants
// that the eventual rounding helper must not disturb.

#[test]
fn format_display_number_rounds_ulp_noise_fractional() {
    // Real artifact observed in the GUI values panel.
    assert_eq!(format_display_number(6.3999999999999995), "6.4");
}

#[test]
fn format_display_number_rounds_ulp_noise_whole_number() {
    // Real artifact observed in the GUI values panel.
    assert_eq!(format_display_number(105.00000000000001), "105");
}

#[test]
fn format_display_number_rounds_ulp_noise_fractional_large() {
    // Real artifact observed in the GUI values panel.
    assert_eq!(format_display_number(475.19999999999993), "475.2");
}

#[test]
fn format_display_number_rounds_synthetic_ulp_noise() {
    // Synthesize a 1-ulp perturbation of a clean value the same way the
    // real artifacts above arise, rather than relying on a hand-picked
    // noisy literal that might not land on a distinct bit pattern.
    let clean = 247.2_f64;
    let noisy = f64::from_bits(clean.to_bits() + 1);
    assert_ne!(
        format!("{noisy}"),
        "247.2",
        "test precondition: the +1-ulp neighbour must actually print noisy pre-fix"
    );
    assert_eq!(format_display_number(noisy), "247.2");
}

#[test]
fn format_display_number_preserves_small_tolerance() {
    // Small-magnitude smoke test for the 12-not-10 sig-fig choice: a
    // tolerance like 0.00005 must survive unchanged.
    assert_eq!(format_display_number(0.00005), "0.00005");
}

#[test]
fn format_display_number_preserves_twelve_significant_figures() {
    // Pins DISPLAY_SIG_FIGS = 12, not 10: a legitimate 12-significant-figure
    // value must round-trip unchanged. At 10 sig figs this would be
    // rounded away, corrupting a real high-precision tolerance.
    assert_eq!(
        format_display_number(0.000123456789012),
        "0.000123456789012"
    );
}

#[test]
fn format_display_number_zero_unchanged() {
    assert_eq!(format_display_number(0.0), "0");
}

#[test]
fn format_display_number_whole_number_trims_decimal() {
    assert_eq!(format_display_number(80.0), "80");
}

#[test]
fn format_display_number_nan_renders_nan() {
    assert_eq!(format_display_number(f64::NAN), "NaN");
}

#[test]
fn format_display_number_infinity_renders_inf() {
    assert_eq!(format_display_number(f64::INFINITY), "inf");
}

// ── round_to_sig_figs fast-path boundary (task 5198 amend) ───────────────
//
// round_to_sig_figs skips the allocating format!/parse round-trip for
// exact whole numbers below 1e15 — format_display_number's own
// integer-render ceiling, not 10^DISPLAY_SIG_FIGS (an amendment: the
// original narrower `10^sig` guard truncated exact large integers, e.g.
// MONEY totals, that used to round-trip losslessly). These pin the fast
// path's boundary: values below 1e15 must render with full precision
// even when they carry more than DISPLAY_SIG_FIGS digits, and only a
// whole number at or beyond 1e15 falls through to real rounding.

#[test]
fn format_display_number_fast_path_whole_number_below_threshold_unchanged() {
    // 999_999_999_999 has exactly 12 significant figures and sits well
    // below the 1e15 fast-path ceiling — must render unchanged.
    assert_eq!(format_display_number(999_999_999_999.0), "999999999999");
}

#[test]
fn format_display_number_preserves_exact_large_integer_below_1e15() {
    // 1_234_567_890_123 has 13 significant figures — beyond
    // DISPLAY_SIG_FIGS — but is still an exact integer below the 1e15
    // fast-path ceiling, so it must render with full precision instead
    // of being truncated to 12 sig figs (the regression the narrower
    // `10^sig` guard introduced: a MONEY total or large count losing its
    // trailing digits even though it round-tripped losslessly before
    // the sig-fig rounding fix existed).
    assert_eq!(
        format_display_number(1_234_567_890_123.0),
        "1234567890123"
    );
}

#[test]
fn format_display_number_rounds_whole_number_at_1e15_ceiling() {
    // A whole number at/beyond the 1e15 fast-path ceiling falls through
    // to the real round-trip and is rounded to DISPLAY_SIG_FIGS, same as
    // any other value format_display_number can no longer render via
    // its own integer-cast branch (which is also gated on `< 1e15`).
    assert_eq!(
        format_display_number(1_234_567_890_123_456.0),
        "1234567890120000"
    );
}

// ── Negative-value sign handling (task 5198 amend) ────────────────────────
//
// round_to_sig_figs' fast path is guarded by `v.abs() < 1e15`, and its
// fallback round-trips through `format!("{:.*e}", ...)`, which Rust
// renders with a leading '-' preserved. Coverage above only exercises
// positive magnitudes; these lock sign handling through both the
// round-trip path (noisy negative fraction) and the negative whole-number
// fast path.

#[test]
fn format_display_number_rounds_ulp_noise_fractional_negative() {
    // Sign mirror of format_display_number_rounds_ulp_noise_fractional:
    // negative 1-ulp noise must clean up identically, preserving sign.
    assert_eq!(format_display_number(-6.3999999999999995), "-6.4");
}

#[test]
fn format_display_number_whole_number_trims_decimal_negative() {
    // Sign mirror of format_display_number_whole_number_trims_decimal:
    // exercises round_to_sig_figs' abs()-guarded fast path for a negative
    // whole number.
    assert_eq!(format_display_number(-80.0), "-80");
}

// ── format_display_number_rel relative-to-aggregate snap-to-zero (task 5339) ──

#[test]
fn format_display_number_rel_snaps_near_zero_relative_to_reference() {
    // Real artifact: BottomDeck.centroid x component (~1.80e-14 of the
    // z sibling) must snap to "0".
    assert_eq!(
        format_display_number_rel(3.86564423998e-13, 21.5084347502),
        "0"
    );
}

#[test]
fn format_display_number_rel_preserves_above_threshold_value() {
    // ratio = 0.00005 / 21.5 ≈ 2.33e-6, well above the 1e-9 epsilon — a
    // legitimate small tolerance (task 5198) must survive unchanged.
    assert_eq!(format_display_number_rel(0.00005, 21.5), "0.00005");
}

#[test]
fn format_display_number_rel_preserves_the_reference_value_itself() {
    // A value equal to the reference (ratio == 1.0) must render exactly
    // as format_display_number would render it standalone.
    assert_eq!(
        format_display_number_rel(21.5084347502, 21.5084347502),
        format_display_number(21.5084347502)
    );
}

#[test]
fn format_display_number_rel_zero_reference_delegates_to_absolute_path() {
    // reference == 0.0 (e.g. an all-zero or all-comparable-tiny
    // aggregate) disables the relative snap entirely — falls through to
    // the unchanged absolute-path cleanup.
    assert_eq!(
        format_display_number_rel(6.3999999999999995, 0.0),
        "6.4"
    );
}

#[test]
fn format_display_number_rel_non_finite_reference_disables_snapping() {
    // A non-finite reference (e.g. an inf sibling in the aggregate) must
    // never zero out a finite component — falls through unchanged.
    assert_eq!(
        format_display_number_rel(4e-13, f64::INFINITY),
        format_display_number(4e-13)
    );
}

#[test]
fn format_display_number_rel_exact_zero_value_stays_zero() {
    assert_eq!(format_display_number_rel(0.0, 21.5), "0");
}

#[test]
fn format_display_number_rel_negative_dust_snaps_to_positive_zero() {
    // The snap branch returns the literal "0", never "-0" — must hold
    // even for a negative dust value, since the moment_of_inertia
    // off-diagonals in this task's motivating example are negative
    // (e.g. -8.681e-18).
    assert_eq!(format_display_number_rel(-4e-13, 21.5), "0");
}
