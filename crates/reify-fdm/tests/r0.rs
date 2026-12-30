// SPDX-License-Identifier: AGPL-3.0-or-later

//! Integration tests for the θ / 3790 R0 constitutive mapping
//! (`reify_fdm::r0`): the closed-form Rodríguez 2003 orthotropic law,
//! Halpin-Tsai fibre reinforcement, the lumped-cooling build-Z knockdown, and
//! the toolpath → per-zone material mapping, with its refusals (no observed
//! temperature, no deposition time) and the empty zone's borrow.
//!
//! Assertions are **ordering / interval / structural** — the R0 physics is
//! construction-guaranteed (no magnitude calibration is pinned here), matching
//! the plan's RED-premise checks. The one exception: the build-Z knockdown tests
//! pin `z_ratio` exactly against `lumped_cooling_z_ratio` at hand-computed
//! inter-layer times; the cooling law's own magnitudes remain uncalibrated.

use reify_fdm::{
    BUILD_Z_MODULUS_RATIO, BaseElastic, BeadRole, CouponOverride, InfillPattern,
    OrthotropicConstants, Toolpath, Zone, effective_transverse_isotropic, parse_prusaslicer_gcode,
};
use reify_fdm::r0::{
    BeadSource, R0Datum, R0Options, R0Refusal, RasterMesostructure, halpin_tsai_modulus,
    lumped_cooling_z_ratio, r0_region_materials, rodriguez_orthotropic,
};

// ── step-7 helpers ───────────────────────────────────────────────────────────

/// All unit segment directions of the beads with a given role.
fn role_segment_dirs(tp: &Toolpath, role: BeadRole) -> Vec<[f64; 3]> {
    let mut dirs = Vec::new();
    for b in tp.beads.iter().filter(|b| b.role == role) {
        for w in b.centerline.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if n > 1e-9 {
                dirs.push([d[0] / n, d[1] / n, d[2] / n]);
            }
        }
    }
    dirs
}

/// True when `a` and `b` are parallel (or anti-parallel) — zero cross product.
fn is_parallel(a: [f64; 3], b: [f64; 3]) -> bool {
    let c = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() < 1e-9
}

fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// A PLA-like base filament: E ≈ 2.3 GPa, ν = 0.35, ρ ≈ 1.24 g/cc.
fn pla_base() -> BaseElastic {
    BaseElastic {
        youngs_modulus: 2.3e9,
        poisson_ratio: 0.35,
        density: 1240.0,
    }
}

/// Rodríguez 2003 closed-form orthotropy: a unidirectional raster is stiffest
/// along the bead (E1), knocked down transverse in-plane (E2), and weakest in
/// build-Z (E3) — the `E1 > E2 > E3` ordering. Shear/Poisson are positive and
/// finite; a dense (ρ=1) along-raster modulus stays within a small fraction of
/// the base modulus.
#[test]
fn rodriguez_orthotropic_orders_e1_gt_e2_gt_e3() {
    let base = pla_base();
    // Unidirectional raster: transverse neck knockdown < 1 and inter-layer bond
    // knockdown < 1 (the two structural reductions of the Rodríguez model).
    let meso = RasterMesostructure {
        transverse_ratio: 0.7,
        z_ratio: 0.6,
    };
    let c = rodriguez_orthotropic(base, 1.0, meso);

    // Build-Z weakest, along-raster stiffest: E1 > E2 > E3.
    assert!(c.e1 > c.e2, "along-raster E1 ({}) > transverse E2 ({})", c.e1, c.e2);
    assert!(c.e2 > c.e3, "transverse E2 ({}) > build-Z E3 ({})", c.e2, c.e3);
    assert!(c.e1 > c.e3, "E1 ({}) > build-Z E3 ({}) — build-Z weakest", c.e1, c.e3);

    // Shear moduli and Poisson ratios are positive and finite.
    for (name, v) in [("g12", c.g12), ("g13", c.g13), ("g23", c.g23)] {
        assert!(v.is_finite() && v > 0.0, "{name} must be positive finite, got {v}");
    }
    for (name, v) in [("nu12", c.nu12), ("nu13", c.nu13), ("nu23", c.nu23)] {
        assert!(v.is_finite() && v > 0.0, "{name} must be positive finite, got {v}");
    }
    assert!(c.density.is_finite() && c.density > 0.0, "density positive finite");

    // Dense along-raster modulus is within a small fraction of the base modulus
    // (continuous material along the bead — no infill knockdown at ρ=1).
    assert!(
        (c.e1 - base.youngs_modulus).abs() <= 0.1 * base.youngs_modulus,
        "dense along-raster E1 ({}) should be within 10% of base E ({})",
        c.e1,
        base.youngs_modulus
    );
}

/// Halpin-Tsai short-fibre stiffening: identity at `Vf=0`, bounded strictly
/// between the matrix modulus and the Voigt rule-of-mixtures upper bound,
/// monotone increasing in fibre volume fraction, and increasing in aspect ratio.
#[test]
fn halpin_tsai_modulus_is_bounded_and_monotone() {
    let em = 2.3e9; // matrix (base filament) modulus
    let ef = 70.0e9; // glass-fibre-like reinforcement modulus (> matrix)
    let ar = 20.0; // fibre aspect ratio l/d

    // (a) Vf = 0 returns the matrix modulus EXACTLY (η·Vf = 0 ⇒ factor 1.0).
    assert_eq!(
        halpin_tsai_modulus(em, ef, 0.0, ar),
        em,
        "Vf=0 must recover the matrix modulus exactly"
    );

    // (b) For Vf > 0 the result lies strictly between Em and the Voigt bound
    //     Em(1−Vf)+Ef·Vf, and increases monotonically with Vf.
    let mut prev = em;
    for &vf in &[0.05, 0.10, 0.20, 0.30] {
        let e = halpin_tsai_modulus(em, ef, vf, ar);
        let voigt = em * (1.0 - vf) + ef * vf;
        assert!(e > em, "Vf={vf}: E ({e}) must exceed the matrix modulus ({em})");
        assert!(e < voigt, "Vf={vf}: E ({e}) must stay below the Voigt bound ({voigt})");
        assert!(e > prev, "Vf={vf}: E ({e}) must increase with Vf (prev {prev})");
        prev = e;
    }

    // (c) A larger aspect ratio raises the modulus (ξ grows ⇒ closer to Voigt).
    let vf = 0.2;
    assert!(
        halpin_tsai_modulus(em, ef, vf, 50.0) > halpin_tsai_modulus(em, ef, vf, 5.0),
        "higher aspect ratio must raise the Halpin-Tsai modulus"
    );
}

/// Lumped-cooling build-Z knockdown: the inter-layer bond fraction that replaces
/// R-fast's fixed 0.67. The ratio is in the open interval `(0, 1)`; a hotter
/// interface or a shorter inter-layer time (more re-melt / better fusion) gives
/// a ratio closer to 1, and the function is monotone in each input.
#[test]
fn lumped_cooling_z_ratio_in_unit_interval_and_monotone() {
    let ambient = 25.0; // °C build-chamber reference
    let tau = 8.0; // s lumped-capacitance time constant
    let scale = 60.0; // °C bond temperature scale

    // (a) Every ratio over a realistic input grid stays in the OPEN (0, 1).
    for &nominal in &[180.0, 210.0, 240.0] {
        for &layer_time in &[2.0, 10.0, 30.0] {
            let r = lumped_cooling_z_ratio(nominal, ambient, layer_time, tau, scale);
            assert!(
                r > 0.0 && r < 1.0,
                "ratio must be in (0,1); got {r} (nominal={nominal}, layer_time={layer_time})"
            );
        }
    }

    // (b) Monotone in interface temperature: hotter ⇒ closer to 1.
    let cold = lumped_cooling_z_ratio(180.0, ambient, 10.0, tau, scale);
    let hot = lumped_cooling_z_ratio(240.0, ambient, 10.0, tau, scale);
    assert!(hot > cold, "hotter interface ({hot}) must beat colder ({cold})");

    // (c) Monotone (inverse) in inter-layer time: shorter ⇒ closer to 1.
    let quick = lumped_cooling_z_ratio(210.0, ambient, 2.0, tau, scale);
    let slow = lumped_cooling_z_ratio(210.0, ambient, 30.0, tau, scale);
    assert!(quick > slow, "shorter inter-layer time ({quick}) must beat longer ({slow})");
}

/// The committed PrusaSlicer bracket fixture (real sliced toolpath). Roles:
/// External perimeter + Perimeter → wall; Top solid infill → skin; Internal
/// infill → infill; Custom / Skirt-Brim are skipped.
const BRACKET_FIXTURE: &str = include_str!("fixtures/prusaslicer_bracket.gcode");

/// A PLA-like base filament shared by the toolpath-mapping tests.
fn pla() -> BaseElastic {
    pla_base()
}

/// step-7(a): every populated region of the real bracket toolpath is build-Z
/// weakest + orthotropic, its frame x-axis is a unit vector aligned to an actual
/// bead direction in that role, and widths/heights are mm→SI converted.
#[test]
fn r0_region_materials_fixture_build_z_weakest_and_bead_aligned() {
    let tp = parse_prusaslicer_gcode(BRACKET_FIXTURE).expect("fixture must parse");
    let regions =
        r0_region_materials(&tp, pla(), &R0Options::default()).expect("a usable print maps");

    for (name, region, role) in [
        ("wall", &regions.wall, BeadRole::Perimeter),
        ("skin", &regions.skin, BeadRole::SolidInfill),
        ("infill", &regions.infill, BeadRole::SparseInfill),
    ] {
        let c = &region.constants;
        // Build-Z weakest, orthotropic (E1 ≥ E2): E1 > E2 > E3.
        assert!(c.e1 >= c.e2, "{name}: orthotropic E1 ({}) ≥ E2 ({})", c.e1, c.e2);
        assert!(c.e3 < c.e2, "{name}: build-Z E3 ({}) < transverse E2 ({})", c.e3, c.e2);
        assert!(c.e3 < c.e1, "{name}: build-Z E3 ({}) < along-bead E1 ({})", c.e3, c.e1);

        // Frame x-axis: a unit vector aligned to an ACTUAL bead direction in
        // that role (every role above is populated in the fixture).
        let x = region.bead_direction;
        assert!((norm3(x) - 1.0).abs() < 1e-9, "{name}: x-axis must be unit, got {x:?}");
        let dirs = role_segment_dirs(&tp, role);
        assert!(!dirs.is_empty(), "{name}: role must be populated in the fixture");
        assert!(
            dirs.iter().any(|&d| is_parallel(d, x)),
            "{name}: x-axis {x:?} must be parallel to a real {role:?} bead direction"
        );

        // mm → SI: the fixture beads are 0.45 mm wide, 0.2 mm tall.
        assert!(
            (region.mean_width_m - 0.00045).abs() < 1e-9,
            "{name}: mean width should be 0.45 mm = 0.00045 m, got {}",
            region.mean_width_m
        );
        assert!(
            (region.mean_height_m - 0.0002).abs() < 1e-9,
            "{name}: mean height should be 0.2 mm = 0.0002 m, got {}",
            region.mean_height_m
        );
    }
}

/// step-7(b): a synthetic UNIFORM toolpath (one role / width / direction, solid
/// infill ρ=1) ⇒ wall == skin == infill (constant-input ⇒ constant field).
#[test]
fn r0_region_materials_uniform_toolpath_is_constant() {
    // Two parallel +X solid-infill beads, identical width / height / temp.
    let src = "\
M83
M104 S210
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;TYPE:Solid infill
;WIDTH:0.45
G1 X0 Y0 F9000
G1 X10 Y0 E1.0
G1 X0 Y1 F9000
G1 X10 Y1 E1.0
";
    let tp = parse_prusaslicer_gcode(src).expect("uniform snippet must parse");
    // Solid infill ρ=1 so the (empty, borrowing) infill region is dense too.
    let opts = R0Options {
        infill_density: 1.0,
        ..R0Options::default()
    };
    let regions = r0_region_materials(&tp, pla(), &opts).expect("a usable print maps");

    assert_eq!(
        regions.wall.constants, regions.skin.constants,
        "uniform toolpath: wall and skin constants must match"
    );
    assert_eq!(
        regions.skin.constants, regions.infill.constants,
        "uniform toolpath: skin and infill constants must match"
    );
    assert_eq!(
        regions.wall.bead_direction, regions.infill.bead_direction,
        "uniform toolpath: all zone frame x-axes must match"
    );
}

/// The two parallel +X solid-infill beads of
/// `r0_region_materials_uniform_toolpath_is_constant`, with an optional
/// temperature command before the first bead (`lead_temp`) and another after
/// the travel that ends bead 1 (`mid_temp`). Every stat but temperature is
/// identical across calls by construction.
fn two_solid_infill_beads(lead_temp: Option<&str>, mid_temp: Option<&str>) -> Toolpath {
    let src = format!(
        "\
M83
{lead}
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;TYPE:Solid infill
;WIDTH:0.45
G1 X0 Y0 F9000
G1 X10 Y0 E1.0
G1 X0 Y1 F9000
{mid}
G1 X10 Y1 E1.0
",
        lead = lead_temp.unwrap_or(""),
        mid = mid_temp.unwrap_or(""),
    );
    parse_prusaslicer_gcode(&src).expect("two-bead snippet must parse")
}

/// A print whose beads observed no deposition temperature is refused: R0's
/// build-Z knockdown is a cooling law, and no temperature it could assume was
/// measured from this print. The zones are read wall first, and this print lays
/// no perimeter, so the wall is refused over the whole print's beads.
#[test]
fn r0_region_materials_refuses_a_print_with_no_observed_temperature() {
    let unobserved = two_solid_infill_beads(None, None);
    assert!(
        unobserved.beads.iter().all(|b| b.nominal_temp.is_none()),
        "premise: no bead of the temperature-less snippet observed a temperature"
    );

    let refusal = r0_region_materials(&unobserved, pla(), &R0Options::default())
        .expect_err("a print with no observed temperature is refused");
    assert_eq!(
        refusal,
        R0Refusal {
            zone: Zone::Wall,
            missing: R0Datum::Temperature,
            bead_source: BeadSource::WholePrint,
        }
    );
    let message = refusal.to_string();
    for needle in ["wall", "temperature"] {
        assert!(
            message.contains(needle),
            "the refusal must name {needle:?}: {message}"
        );
    }
}

/// Each zone is measured on its own: a zone with beads of its own, none of which
/// observed a temperature, is refused by name even when the print's other zones
/// did observe one. It never borrows their temperature.
#[test]
fn r0_region_materials_refuses_a_populated_zone_that_lacks_a_temperature() {
    let src = "\
M83
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;WIDTH:0.45
;TYPE:Internal infill
G1 X0 Y4 F9000
G1 X30 Y4 E1.0 F1200
M104 S210
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F600
;TYPE:Solid infill
G1 X0 Y2 F9000
G1 X20 Y2 E1.0 F600
";
    let tp = parse_prusaslicer_gcode(src).expect("infill-first snippet must parse");
    assert_eq!(
        tp.beads
            .iter()
            .map(|b| (b.role, b.nominal_temp))
            .collect::<Vec<_>>(),
        vec![
            (BeadRole::SparseInfill, None),
            (BeadRole::Perimeter, Some(210.0)),
            (BeadRole::SolidInfill, Some(210.0)),
        ],
        "premise: only the infill bead is laid before the temperature command"
    );
    assert!(
        tp.beads.iter().all(|b| b.speed > 0.0),
        "premise: every bead has a deposition time"
    );

    assert_eq!(
        r0_region_materials(&tp, pla(), &R0Options::default()),
        Err(R0Refusal {
            zone: Zone::Infill,
            missing: R0Datum::Temperature,
            bead_source: BeadSource::Own,
        })
    );
}

/// A bead with no observed temperature contributes nothing to its zone's mean
/// temperature: a toolpath whose first bead precedes `M104 S220` models the
/// same material as one where `M104 S220` precedes both beads.
#[test]
fn r0_region_materials_averages_only_observed_temperatures() {
    let set_220 = Some("M104 S220");
    let first_bead_unobserved = two_solid_infill_beads(None, set_220);
    let both_observed = two_solid_infill_beads(set_220, None);
    assert_eq!(
        first_bead_unobserved
            .beads
            .iter()
            .map(|b| b.nominal_temp)
            .collect::<Vec<_>>(),
        vec![None, Some(220.0)],
        "premise: only the second bead observed a temperature"
    );

    let opts = R0Options::default();
    assert_eq!(
        r0_region_materials(&first_bead_unobserved, pla(), &opts).expect("a usable print maps"),
        r0_region_materials(&both_observed, pla(), &opts).expect("a usable print maps"),
        "the unobserved bead must not drag the mean temperature toward 0 °C"
    );
}

/// step-7(c): on the same base, the R0 region constants differ STRUCTURALLY
/// from the R-fast transverse-isotropic baseline — R0 is orthotropic (E1 ≠ E2)
/// with a cooling-derived build-Z ratio ≠ R-fast's fixed 0.67.
#[test]
fn r0_region_materials_differs_from_r_fast_baseline() {
    let tp = parse_prusaslicer_gcode(BRACKET_FIXTURE).expect("fixture must parse");
    let base = pla();
    let regions =
        r0_region_materials(&tp, base, &R0Options::default()).expect("a usable print maps");
    let wall = &regions.wall.constants;

    // R-fast baseline: in-plane isotropic + the fixed 0.67 build-Z ratio.
    let rfast =
        effective_transverse_isotropic(base, 1.0, InfillPattern::Gyroid, &CouponOverride::default());
    assert!(
        (rfast.e_axial / rfast.e_in_plane - BUILD_Z_MODULUS_RATIO).abs() < 1e-9,
        "R-fast baseline must carry the fixed 0.67 build-Z ratio"
    );

    // R0 is orthotropic (a genuine in-plane split the transverse-iso law cannot
    // represent) ...
    assert!(
        wall.e1 > wall.e2,
        "R0 wall is orthotropic (E1 {} > E2 {}); R-fast is in-plane isotropic",
        wall.e1,
        wall.e2
    );
    // ... and its build-Z ratio is cooling-derived, not the fixed 0.67.
    let r0_z_ratio = wall.e3 / wall.e1;
    assert!(
        (r0_z_ratio - BUILD_Z_MODULUS_RATIO).abs() > 1e-3,
        "R0 build-Z ratio {r0_z_ratio} must differ from R-fast's fixed {BUILD_Z_MODULUS_RATIO}"
    );
}

/// A beadless toolpath measures nothing, so it is refused like any other print
/// that observed no temperature, not mapped to a default material.
#[test]
fn r0_region_materials_refuses_a_beadless_toolpath() {
    let empty = Toolpath {
        beads: vec![],
        layers: vec![],
        in_layer_adjacency: vec![],
        inter_layer_adjacency: vec![],
    };
    assert_eq!(
        r0_region_materials(&empty, pla(), &R0Options::default()),
        Err(R0Refusal {
            zone: Zone::Wall,
            missing: R0Datum::Temperature,
            bead_source: BeadSource::WholePrint,
        })
    );
}

/// A print that lays no sparse-infill bead has no infill of its own to measure:
/// its infill zone borrows the whole print's beads, and the region says so. The
/// zones the print did lay are measured from their own beads.
#[test]
fn a_fully_solid_print_borrows_the_whole_print_for_its_infill_zone() {
    let src = "\
M83
M104 S210
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;WIDTH:0.45
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F600
;TYPE:Solid infill
G1 X0 Y2 F9000
G1 X20 Y2 E1.0 F600
";
    let tp = parse_prusaslicer_gcode(src).expect("fully solid snippet must parse");
    let regions = r0_region_materials(&tp, pla(), &R0Options::default())
        .expect("an empty zone borrows; it is not refused");

    assert_eq!(regions.infill.bead_source, BeadSource::WholePrint);
    assert_eq!(
        regions.zones(),
        [
            (Zone::Wall, &regions.wall),
            (Zone::Skin, &regions.skin),
            (Zone::Infill, &regions.infill),
        ]
    );
    assert_eq!(
        regions.zones().map(|(_, region)| region.bead_source),
        [BeadSource::Own, BeadSource::Own, BeadSource::WholePrint],
        "only the infill zone borrows"
    );
}

// ── Build-Z knockdown: inter-layer time, not per-bead deposition time ────────

/// One layer (0) of four single-segment beads at hand-computable feedrates. Each
/// bead is a `;TYPE:` line, an F9000 travel, and ONE extruding move that carries
/// its own `F`, so the parsed bead's speed is that move's feedrate:
///
/// | role               | length | feed      | time  |
/// |--------------------|--------|-----------|-------|
/// | External perimeter | 10 mm  | F600      | 1.0 s |
/// | Perimeter          | 10 mm  | F600      | 1.0 s |
/// | Solid infill       | 20 mm  | F600      | 2.0 s |
/// | Internal infill    | 30 mm  | F1200     | 1.5 s |
///
/// The layer's total deposition time is 5.5 s.
const LAYER_0_GCODE: &str = "\
M83
M104 S210
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;WIDTH:0.45
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F600
;TYPE:Perimeter
G1 X0 Y1 F9000
G1 X10 Y1 E1.0 F600
;TYPE:Solid infill
G1 X0 Y2 F9000
G1 X20 Y2 E1.0 F600
;TYPE:Internal infill
G1 X0 Y4 F9000
G1 X30 Y4 E1.0 F1200
";

/// A second layer (1) holding one External perimeter bead, 10 mm at F600 (1.0 s).
const LAYER_1_GCODE: &str = "\
;LAYER_CHANGE
;Z:0.4
;HEIGHT:0.2
G1 Z0.4 F7200
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F600
";

/// The build-Z knockdown the region's constants carry: `rodriguez_orthotropic`
/// sets `e3 = e2 * z_ratio`, so `e3 / e2` recovers it (to ~2 ulp) for every `ρ`.
fn z_ratio_of(c: &OrthotropicConstants) -> f64 {
    c.e3 / c.e2
}

/// `actual` equals `expected` within relative tolerance `rel`; `what` states the
/// hand-computed seconds the expectation was built from.
fn assert_rel_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: z_ratio {actual} != expected {expected} (relative tolerance {rel})"
    );
}

/// finding fk-20b195b3fbd2 (review-reify-20261218): the R0 build-Z knockdown fed
/// `lumped_cooling_z_ratio` each zone's mean **per-bead** deposition time, but
/// that function's `layer_time` is the **inter-layer** time — how long the
/// deposited interface cools before the next layer lands, i.e. the whole layer's
/// deposition time (the nozzle visits every role in a layer before the next
/// layer lands on a bead).
///
/// The layer holds four beads taking 1.0 s + 1.0 s + 2.0 s + 1.5 s = 5.5 s, so
/// every zone cools for 5.5 s. The per-bead code gave the wall 1.0 s, the skin
/// 2.0 s and the infill 1.5 s.
#[test]
fn r0_build_z_knockdown_cools_for_the_whole_layer_deposition_time() {
    let tp = parse_prusaslicer_gcode(LAYER_0_GCODE).expect("layer-0 snippet must parse");
    assert_eq!(tp.beads.len(), 4, "premise: four beads");
    assert!(
        tp.beads.iter().all(|b| b.layer_index == 0),
        "premise: every bead is on layer 0"
    );
    assert_eq!(
        tp.beads.iter().map(|b| b.speed).collect::<Vec<_>>(),
        vec![600.0, 600.0, 600.0, 1200.0],
        "premise: each bead carries its own extruding move's feedrate (mm/min)"
    );

    let opts = R0Options::default();
    let regions = r0_region_materials(&tp, pla(), &opts).expect("a usable print maps");
    let expected = lumped_cooling_z_ratio(
        210.0,
        opts.ambient_temp_c,
        5.5,
        opts.cooling_tau_s,
        opts.temp_scale_c,
    );

    for (name, region) in [
        ("wall (per-bead code: 1.0 s)", &regions.wall),
        ("skin (per-bead code: 2.0 s)", &regions.skin),
        ("infill (per-bead code: 1.5 s)", &regions.infill),
    ] {
        assert_rel_close(
            z_ratio_of(&region.constants),
            expected,
            1e-12,
            &format!("{name}: layer 0 deposits for 1.0+1.0+2.0+1.5 = 5.5 s"),
        );
    }
}

/// A zone's inter-layer time is the plain mean of the layer deposition times over
/// the DISTINCT layers its beads occupy.
///
/// Layer 0 takes 5.5 s; layer 1 holds one External perimeter bead, 1.0 s. The
/// wall (Perimeter role) occupies layers {0, 1}, so its time is
/// (5.5 + 1.0) / 2 = 3.25 s. A bead-weighted mean would count layer 0 twice —
/// (5.5 + 5.5 + 1.0) / 3 = 4.0 s — and the old per-bead code gave 1.0 s, so this
/// pins the layer-set rule. The skin and infill sit on layer {0} only: 5.5 s.
#[test]
fn r0_build_z_knockdown_averages_layer_times_over_the_zone_layer_set() {
    let src = format!("{LAYER_0_GCODE}{LAYER_1_GCODE}");
    let tp = parse_prusaslicer_gcode(&src).expect("two-layer snippet must parse");
    assert_eq!(tp.beads.len(), 5, "premise: five beads");
    assert_eq!(
        tp.beads.last().map(|b| b.layer_index),
        Some(1),
        "premise: the last bead is on layer 1"
    );

    let opts = R0Options::default();
    let regions = r0_region_materials(&tp, pla(), &opts).expect("a usable print maps");
    let z_at = |layer_time: f64| {
        lumped_cooling_z_ratio(
            210.0,
            opts.ambient_temp_c,
            layer_time,
            opts.cooling_tau_s,
            opts.temp_scale_c,
        )
    };

    assert_rel_close(
        z_ratio_of(&regions.wall.constants),
        z_at(3.25),
        1e-12,
        "wall: layers {0, 1} take 5.5 s and 1.0 s, mean 3.25 s (bead-weighted 4.0 s, per-bead 1.0 s)",
    );
    for (name, region) in [("skin", &regions.skin), ("infill", &regions.infill)] {
        assert_rel_close(
            z_ratio_of(&region.constants),
            z_at(5.5),
            1e-12,
            &format!("{name}: layer {{0}} alone takes 5.5 s"),
        );
    }
}

/// Layer-0 beads whose roles belong to NO zone — Bridge and Support — each 10 mm
/// at F600 (1.0 s). They sit after the four zone beads of [`LAYER_0_GCODE`].
const LAYER_0_NON_ZONE_GCODE: &str = "\
;TYPE:Bridge infill
G1 X0 Y5 F9000
G1 X10 Y5 E1.0 F600
;TYPE:Support material
G1 X0 Y6 F9000
G1 X10 Y6 E1.0 F600
";

/// A layer's deposition time counts EVERY toolpath bead on that layer, whatever
/// its role: the nozzle deposits bridges and supports before the next layer lands
/// too, even though no zone's bead set contains them.
///
/// Layer 0 holds the four zone beads (5.5 s) plus a Bridge bead (1.0 s) and a
/// Support bead (1.0 s), so every zone cools for 7.5 s. A `LayerTimes` built from
/// the three zone bead sets (or from `role_beads`) would still give 5.5 s.
#[test]
fn r0_build_z_knockdown_counts_non_zone_beads_in_the_layer_time() {
    let src = format!("{LAYER_0_GCODE}{LAYER_0_NON_ZONE_GCODE}");
    let tp = parse_prusaslicer_gcode(&src).expect("non-zone snippet must parse");
    assert_eq!(
        tp.beads.iter().map(|b| b.role).collect::<Vec<_>>(),
        vec![
            BeadRole::Perimeter,
            BeadRole::Perimeter,
            BeadRole::SolidInfill,
            BeadRole::SparseInfill,
            BeadRole::Bridge,
            BeadRole::Support,
        ],
        "premise: four zone beads, then a Bridge and a Support bead"
    );
    assert!(
        tp.beads.iter().all(|b| b.layer_index == 0),
        "premise: every bead is on layer 0"
    );

    let opts = R0Options::default();
    let regions = r0_region_materials(&tp, pla(), &opts).expect("a usable print maps");
    let expected = lumped_cooling_z_ratio(
        210.0,
        opts.ambient_temp_c,
        7.5,
        opts.cooling_tau_s,
        opts.temp_scale_c,
    );

    for (name, region) in [
        ("wall", &regions.wall),
        ("skin", &regions.skin),
        ("infill", &regions.infill),
    ] {
        assert_rel_close(
            z_ratio_of(&region.constants),
            expected,
            1e-12,
            &format!("{name}: layer 0 deposits 5.5 s of zone beads + 1.0 s bridge + 1.0 s support = 7.5 s (zone-only 5.5 s)"),
        );
    }
}

/// A print none of whose beads has a positive deposition time (zero-feed
/// extruding moves) yields no layer time at all, so there is no inter-layer
/// interval to cool for: it is refused, wall first.
#[test]
fn r0_region_materials_refuses_a_print_whose_beads_have_no_deposition_time() {
    let src = "\
M83
M104 S210
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;WIDTH:0.45
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F0
;TYPE:Solid infill
G1 X0 Y2 F9000
G1 X20 Y2 E1.0 F0
;TYPE:Internal infill
G1 X0 Y4 F9000
G1 X30 Y4 E1.0 F0
";
    let tp = parse_prusaslicer_gcode(src).expect("zero-feed snippet must parse");
    assert_eq!(
        tp.beads.iter().map(|b| b.speed).collect::<Vec<_>>(),
        vec![0.0, 0.0, 0.0],
        "premise: three beads, each with a zero feedrate (no deposition time)"
    );

    assert_eq!(
        r0_region_materials(&tp, pla(), &R0Options::default()),
        Err(R0Refusal {
            zone: Zone::Wall,
            missing: R0Datum::Timing,
            bead_source: BeadSource::Own,
        })
    );
}

/// A layer a zone occupies but which has no deposition time is SKIPPED by the
/// zone's mean — it is not averaged in as 0 s.
///
/// Layer 1 holds only an External perimeter bead with a zero feedrate, so it has
/// no time entry. The wall occupies layers {0, 1}; the mean is over layer 0 alone
/// (5.5 s). Counting layer 1 as 0 s would give (5.5 + 0) / 2 = 2.75 s.
#[test]
fn r0_build_z_knockdown_skips_a_zone_layer_without_a_deposition_time() {
    let layer_1_zero_feed = "\
;LAYER_CHANGE
;Z:0.4
;HEIGHT:0.2
G1 Z0.4 F7200
;TYPE:External perimeter
G1 X0 Y0 F9000
G1 X10 Y0 E1.0 F0
";
    let src = format!("{LAYER_0_GCODE}{layer_1_zero_feed}");
    let tp = parse_prusaslicer_gcode(&src).expect("zero-feed layer-1 snippet must parse");
    assert_eq!(
        tp.beads.last().map(|b| (b.layer_index, b.speed)),
        Some((1, 0.0)),
        "premise: the last bead is the zero-feed bead on layer 1"
    );

    let opts = R0Options::default();
    let regions = r0_region_materials(&tp, pla(), &opts).expect("a usable print maps");
    let expected = lumped_cooling_z_ratio(
        210.0,
        opts.ambient_temp_c,
        5.5,
        opts.cooling_tau_s,
        opts.temp_scale_c,
    );

    assert_rel_close(
        z_ratio_of(&regions.wall.constants),
        expected,
        1e-12,
        "wall: layers {0, 1}, but layer 1 has no time entry, so the mean is layer 0's 5.5 s (counting it as 0 s gives 2.75 s)",
    );
}
