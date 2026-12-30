// SPDX-License-Identifier: AGPL-3.0-or-later

//! FDM as-printed constitutive mapping — **R0 fidelity rung** (task θ / 3790).
//!
//! Where the R-fast rung (task δ, `reify-eval` `as_printed_material`) derives
//! per-zone effective properties from the stdlib `FDMProcess` alone
//! (Gibson-Ashby infill knockdown + a fixed build-Z modulus ratio of 0.67),
//! the R0 rung maps a **real sliced [`Toolpath`]** (task ζ,
//! [`crate::toolpath`]) to per-zone orthotropic constants using closed-form
//! physics. The toolpath supplies the *measured* per-zone inputs — mean bead
//! width / height / nominal temperature, dominant bead direction, and (through
//! the lumped-cooling model) the build-Z knockdown ratio. The in-plane
//! transverse split `E2/E1`, by contrast, is a **fixed Rodríguez-model
//! parameter** ([`R0_TRANSVERSE_RATIO`]), not a toolpath-derived quantity. The
//! three composed laws are:
//!
//! - **Rodríguez 2003 orthotropic** ([`rodriguez_orthotropic`]) — the FDM
//!   mesostructure (continuous bead axis vs inter-bead necks/voids vs
//!   inter-layer bonds) gives a genuine `E1 > E2 > E3` ordering: stiffest
//!   along the bead, knocked down transverse in-plane, weakest in build-Z.
//! - **Halpin-Tsai fibre** ([`halpin_tsai_modulus`] /
//!   [`halpin_tsai_reinforced`]) — short-fibre stiffening of the base
//!   filament. Opt-in; **inert by default** (`vol_fraction = 0` returns the
//!   matrix modulus exactly), since the stdlib `FDMProcess` carries no fibre
//!   fields yet.
//! - **Lumped-cooling build-Z knockdown** ([`lumped_cooling_z_ratio`]) — the
//!   R0 replacement for R-fast's fixed `0.67`: a lumped-capacitance cooling
//!   model converts the interface deposition temperature and the inter-layer
//!   time into an inter-layer bond fraction `∈ (0, 1)` that scales `E3`.
//!
//! [`r0_region_materials`] buckets the toolpath beads by [`BeadRole`] into the
//! wall / skin / infill zones, measures each zone's mean width / height /
//! nominal temperature + dominant bead-centerline direction, and composes the
//! three laws into a per-zone [`OrthotropicConstants`] plus the frame x-axis
//! (the dominant local bead direction). The downstream θ `FDMPrint` trampoline
//! (`reify-eval`) wraps these into the `AsPrintedZones` material field.
//!
//! The deposition temperature and the inter-layer time are measured or the print
//! is refused ([`R0Refusal`]); neither is ever assumed. A zone the print lays no
//! bead of is measured from the whole print's beads, and its region says so
//! ([`BeadSource::WholePrint`]).
//!
//! # Units
//!
//! [`crate::toolpath`] stores native G-code **millimetres**; this module owns
//! the **mm → SI** conversion (its module doc explicitly delegates it here).
//! Lengths exposed to the field (mean widths/heights, the toolpath AABB) are
//! converted to metres; constitutive moduli stay SI throughout (base material
//! Pa × dimensionless R0 factors).

use std::collections::{BTreeMap, BTreeSet};

use crate::correlation::{BaseElastic, OrthotropicConstants};
use crate::toolpath::{Bead, BeadRole, Toolpath};
use crate::zone::Zone;

// ── Rodríguez 2003 orthotropic law ──────────────────────────────────────────

/// The two structural knockdown ratios of the Rodríguez mesostructure that turn
/// an isotropic base modulus into an FDM orthotropic stiffness.
///
/// Both are dimensionless multipliers in `(0, 1]`: `1.0` recovers in-plane /
/// inter-layer isotropy, `< 1` produces the genuine orthotropic split that
/// distinguishes R0 from the R-fast transverse-isotropic baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterMesostructure {
    /// In-plane transverse knockdown `E2 / E1 ∈ (0, 1]` — the fraction of
    /// along-bead stiffness retained across the inter-bead neck/void. `< 1`
    /// because load transverse to the raster crosses the weaker bead-to-bead
    /// contacts rather than continuous material.
    pub transverse_ratio: f64,
    /// Build-Z knockdown `E3 / E2 ∈ (0, 1]` — the inter-layer bond ratio
    /// (supplied by [`lumped_cooling_z_ratio`]). `< 1` makes build-Z the
    /// weakest axis (Contract C3 / C4 invariant).
    pub z_ratio: f64,
}

/// Closed-form Rodríguez 2003 orthotropic stiffness for a unidirectional FDM
/// raster (ASTM-style coupon mesostructure model).
///
/// Axis convention mirrors [`OrthotropicConstants`]: `1` = along-bead (strong),
/// `2` = transverse in-plane, `3` = build-Z (weakest). The closed form is:
///
/// - `E1 = E_base · ρ` — continuous deposited material along the bead, scaled by
///   the relative density `ρ` (`solid_fraction`); at `ρ = 1` it recovers the
///   base modulus.
/// - `E2 = E1 · transverse_ratio` — transverse load crosses the inter-bead
///   necks/voids.
/// - `E3 = E2 · z_ratio` — the inter-layer bond is the weakest path.
///
/// With `transverse_ratio < 1` and `z_ratio < 1` this yields `E1 > E2 > E3` by
/// construction. Shear moduli use the geometric-mean estimate per plane (no
/// independent shear data — same convention as
/// [`crate::correlation::effective_orthotropic`]); Poisson ratios default to
/// the isotropic base value; effective density is `ρ_base · ρ`.
pub fn rodriguez_orthotropic(
    base: BaseElastic,
    solid_fraction: f64,
    meso: RasterMesostructure,
) -> OrthotropicConstants {
    debug_assert!(
        solid_fraction > 0.0 && solid_fraction <= 1.0,
        "solid_fraction (relative density) must be in (0, 1]; got {solid_fraction}"
    );
    debug_assert!(
        meso.transverse_ratio > 0.0 && meso.transverse_ratio <= 1.0,
        "transverse_ratio must be in (0, 1]; got {}",
        meso.transverse_ratio
    );
    debug_assert!(
        meso.z_ratio > 0.0 && meso.z_ratio <= 1.0,
        "z_ratio must be in (0, 1]; got {}",
        meso.z_ratio
    );

    // Along-bead (strong) → transverse in-plane → build-Z (weakest).
    let e1 = base.youngs_modulus * solid_fraction;
    let e2 = e1 * meso.transverse_ratio;
    let e3 = e2 * meso.z_ratio;

    let nu12 = base.poisson_ratio;
    let nu13 = base.poisson_ratio;
    let nu23 = base.poisson_ratio;

    // Geometric-mean shear estimate per plane (no independent shear data).
    let g12 = (e1 * e2).sqrt() / (2.0 * (1.0 + nu12));
    let g13 = (e1 * e3).sqrt() / (2.0 * (1.0 + nu13));
    let g23 = (e2 * e3).sqrt() / (2.0 * (1.0 + nu23));

    let density = base.density * solid_fraction;

    OrthotropicConstants {
        e1,
        e2,
        e3,
        g12,
        g13,
        g23,
        nu12,
        nu13,
        nu23,
        density,
    }
}

// ── Halpin-Tsai short-fibre reinforcement ───────────────────────────────────

/// Short-fibre reinforcement of the base filament (opt-in; **inert by
/// default**). The stdlib `FDMProcess` carries no fibre fields yet, so the R0
/// mapping passes a zero-`vol_fraction` fibre (an exact no-op) unless a future
/// fibre-filament surface supplies one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fibre {
    /// Fibre Young's modulus, Pa (e.g. glass ≈ 70 GPa, carbon ≈ 230 GPa).
    pub modulus: f64,
    /// Fibre volume fraction `∈ [0, 1)`. `0` ⇒ inert (no reinforcement).
    pub vol_fraction: f64,
    /// Fibre aspect ratio `l / d` (length over diameter); larger ⇒ stiffer
    /// (the Halpin-Tsai `ξ` grows, approaching the Voigt bound).
    pub aspect_ratio: f64,
}

impl Fibre {
    /// The inert (no-reinforcement) fibre: `vol_fraction = 0`, so
    /// [`halpin_tsai_reinforced`] returns the base material unchanged.
    pub const INERT: Fibre = Fibre {
        modulus: 0.0,
        vol_fraction: 0.0,
        aspect_ratio: 1.0,
    };
}

/// Halpin-Tsai longitudinal modulus of a short-fibre composite.
///
/// `E = E_m · (1 + ξ·η·V_f) / (1 − η·V_f)` with `η = (E_f/E_m − 1)/(E_f/E_m + ξ)`
/// and `ξ = 2·(l/d)` (the standard aspect-ratio reinforcing factor for the
/// fibre-axis modulus). At `V_f = 0` this is exactly `E_m` (`η·V_f = 0`). For
/// `E_f > E_m` and `V_f > 0` it lies strictly between `E_m` and the Voigt bound
/// `E_m(1−V_f) + E_f·V_f`, increasing monotonically in both `V_f` and the
/// aspect ratio.
pub fn halpin_tsai_modulus(matrix_e: f64, fibre_e: f64, vol_fraction: f64, aspect_ratio: f64) -> f64 {
    let xi = 2.0 * aspect_ratio;
    let ratio = fibre_e / matrix_e;
    let eta = (ratio - 1.0) / (ratio + xi);
    matrix_e * (1.0 + xi * eta * vol_fraction) / (1.0 - eta * vol_fraction)
}

/// Apply [`halpin_tsai_modulus`] reinforcement to a base filament, returning the
/// reinforced [`BaseElastic`]. Poisson ratio and density are carried through
/// unchanged (the R0 mapping reinforces stiffness only; a full mixture density
/// is a future fibre-surface concern). With [`Fibre::INERT`] (or any
/// `vol_fraction = 0`) the base is returned **exactly unchanged**.
pub fn halpin_tsai_reinforced(base: BaseElastic, fibre: &Fibre) -> BaseElastic {
    BaseElastic {
        youngs_modulus: halpin_tsai_modulus(
            base.youngs_modulus,
            fibre.modulus,
            fibre.vol_fraction,
            fibre.aspect_ratio,
        ),
        ..base
    }
}

// ── Lumped-cooling build-Z knockdown ────────────────────────────────────────

/// Inter-layer bond fraction from a lumped-capacitance cooling model — the R0
/// build-Z modulus knockdown `E3/E2 ∈ (0, 1)` that replaces R-fast's fixed
/// `0.67`.
///
/// The just-deposited interface cools from the nominal deposition temperature
/// toward ambient over the inter-layer time `t` with time constant `τ`:
///
/// ```text
/// T_interface = T_ambient + (T_nominal − T_ambient)·exp(−t/τ)
/// ```
///
/// The bond fraction is `1 − exp(−ΔT / temp_scale)` where `ΔT = T_interface −
/// T_ambient` — a still-hot interface (large `ΔT`) re-melts and fuses the
/// incoming layer well (ratio → 1); a cold interface barely bonds (ratio → 0).
/// For valid inputs (`T_nominal > T_ambient`, positive `t`, `τ`, `temp_scale`)
/// the result is strictly in `(0, 1)`, rises monotonically with `T_nominal`,
/// and falls monotonically with the inter-layer time. A defensive `clamp` keeps
/// degenerate inputs inside the open interval.
pub fn lumped_cooling_z_ratio(
    nominal_temp: f64,
    ambient_temp: f64,
    layer_time: f64,
    cooling_tau: f64,
    temp_scale: f64,
) -> f64 {
    let interface_temp =
        ambient_temp + (nominal_temp - ambient_temp) * (-layer_time / cooling_tau).exp();
    let delta = interface_temp - ambient_temp;
    let ratio = 1.0 - (-delta / temp_scale).exp();
    // Open-interval safety net for degenerate inputs (nominal ≤ ambient,
    // non-positive τ/scale); valid inputs already land strictly inside.
    ratio.clamp(f64::MIN_POSITIVE, 1.0 - f64::EPSILON)
}

// ── Toolpath → per-zone R0 materials ────────────────────────────────────────

/// Native G-code millimetres → SI metres.
const MM_TO_M: f64 = 1.0e-3;

/// In-plane transverse neck knockdown `E2/E1` for the R0 raster mesostructure
/// (`< 1` ⇒ genuine orthotropy, the structural differentiator from the R-fast
/// transverse-isotropic baseline).
///
/// This is a **fixed Rodríguez-model parameter**, NOT a toolpath-measured
/// quantity: every zone receives the same `E2/E1` regardless of the sliced
/// deposition, so the integration test's `e1 ≠ e2` assertion verifies that the
/// split is non-unity (orthotropy is present), not that it tracks the slice.
/// R0's *measured* anisotropy enters elsewhere — through the cooling-derived
/// build-Z ratio ([`lumped_cooling_z_ratio`], a function of the per-zone mean
/// temperature + inter-layer time) and the per-zone mean geometry / dominant
/// bead direction. Deriving the transverse split from raster geometry (bead
/// spacing / overlap vs nominal width) is a higher-rung refinement.
pub const R0_TRANSVERSE_RATIO: f64 = 0.8;

/// Default build-chamber ambient temperature, °C (lumped-cooling reference).
pub const DEFAULT_AMBIENT_TEMP_C: f64 = 25.0;
/// Default lumped-capacitance cooling time constant, s.
pub const DEFAULT_COOLING_TAU_S: f64 = 8.0;
/// Default inter-layer bond temperature scale, °C.
pub const DEFAULT_BOND_TEMP_SCALE_C: f64 = 60.0;

/// The bead direction of a zone none of whose centerline segments has a
/// length. Parsed G-code lays no such bead; a hand-built [`Toolpath`] can.
const FALLBACK_DIR: [f64; 3] = [1.0, 0.0, 0.0];

/// Non-toolpath inputs to the R0 constitutive mapping (the stdlib `FDMProcess`
/// + `AsPrintedOptions` half).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct R0Options {
    /// Sparse-infill relative density `ρ ∈ (0, 1]` (mirrors
    /// `FDMProcess.infill_density`). Dense zones (wall / skin) always use `ρ=1`.
    pub infill_density: f64,
    /// Optional Halpin-Tsai fibre reinforcement. `None` ⇒ inert
    /// ([`Fibre::INERT`]).
    pub fibre: Option<Fibre>,
    /// Build direction (the frame z-axis / weakest axis). Carried for the
    /// downstream trampoline's frame; the bead direction supplies the x-axis.
    pub build_direction: [f64; 3],
    /// Lumped-cooling ambient temperature, °C.
    pub ambient_temp_c: f64,
    /// Lumped-cooling time constant, s.
    pub cooling_tau_s: f64,
    /// Lumped-cooling bond temperature scale, °C.
    pub temp_scale_c: f64,
}

impl Default for R0Options {
    fn default() -> Self {
        R0Options {
            infill_density: 0.2,
            fibre: None,
            build_direction: [0.0, 0.0, 1.0],
            ambient_temp_c: DEFAULT_AMBIENT_TEMP_C,
            cooling_tau_s: DEFAULT_COOLING_TAU_S,
            temp_scale_c: DEFAULT_BOND_TEMP_SCALE_C,
        }
    }
}

/// Whose beads an R0 zone is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeadSource {
    /// The zone's own beads.
    Own,
    /// Every bead of the print, whatever its role: the print lays no bead of
    /// this zone.
    WholePrint,
}

/// A measured input of the R0 cooling law that a print can lack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum R0Datum {
    /// The deposition temperature, from an `M104`/`M109` before some bead.
    Temperature,
    /// The inter-layer time, from the deposition time of some layer the beads
    /// occupy.
    Timing,
}

/// Why a toolpath maps to no R0 materials: the first zone, in wall, skin,
/// infill order, whose beads lack a measured input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R0Refusal {
    /// The refused zone.
    pub zone: Zone,
    /// The input its beads lack.
    pub missing: R0Datum,
    /// Whose beads it was looked for on.
    pub bead_source: BeadSource,
}

impl R0Refusal {
    /// What a usable print has.
    pub fn expected(&self) -> &'static str {
        match self.missing {
            R0Datum::Temperature => {
                "a deposition temperature (M104 or M109) set before the zone's beads"
            }
            R0Datum::Timing => {
                "a deposition time, from a bead of positive feedrate, on a layer of the zone"
            }
        }
    }

    /// What this print has instead.
    pub fn got(&self) -> String {
        let zone = self.zone;
        let source = match self.bead_source {
            BeadSource::Own => format!("the {zone} zone's beads"),
            BeadSource::WholePrint => {
                format!("the whole print's beads, read because it lays none in the {zone} zone")
            }
        };
        match self.missing {
            R0Datum::Temperature => format!("no observed temperature on {source}"),
            R0Datum::Timing => format!("no deposition time on the layers of {source}"),
        }
    }
}

impl std::fmt::Display for R0Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {}, got {}", self.expected(), self.got())
    }
}

/// One printed zone's R0 material: the orthotropic constants plus the frame
/// x-axis (dominant local bead direction) and the measured mean bead geometry
/// (SI metres — θ owns the mm→SI conversion).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct R0Region {
    /// Rodríguez orthotropic constants (build-Z weakest).
    pub constants: OrthotropicConstants,
    /// Frame x-axis: the dominant unit bead-centerline direction in the zone.
    pub bead_direction: [f64; 3],
    /// Mean extrusion width, metres.
    pub mean_width_m: f64,
    /// Mean layer height, metres.
    pub mean_height_m: f64,
    /// Whose beads the zone was measured from.
    pub bead_source: BeadSource,
}

/// The three printed zones of the R0 as-printed material field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct R0RegionMaterials {
    /// Perimeter shell (dense, `ρ=1`).
    pub wall: R0Region,
    /// Solid top/bottom skin (dense, `ρ=1`).
    pub skin: R0Region,
    /// Sparse interior lattice (`ρ = infill_density`).
    pub infill: R0Region,
}

impl R0RegionMaterials {
    /// Each region with the zone it belongs to, in wall, skin, infill order.
    pub fn zones(&self) -> [(Zone, &R0Region); 3] {
        [
            (Zone::Wall, &self.wall),
            (Zone::Skin, &self.skin),
            (Zone::Infill, &self.infill),
        ]
    }
}

/// Map a sliced [`Toolpath`] to per-zone orthotropic R0 materials.
///
/// Beads are bucketed by [`BeadRole`]: `Perimeter → wall`, `SolidInfill → skin`
/// (both dense, `ρ=1`), `SparseInfill → infill` (`ρ = opts.infill_density`).
/// Each zone's mean width / height / nominal temperature + dominant bead
/// direction are measured from its beads; the three R0 laws are then composed
/// — `halpin_tsai_reinforced` (inert by default) feeds
/// `rodriguez_orthotropic`, whose build-Z knockdown comes from
/// `lumped_cooling_z_ratio`. Each zone's build-Z knockdown uses the mean
/// deposition time of the toolpath layers its beads occupy (the inter-layer
/// cooling interval), not the time of its own beads. A zone the print lays no
/// bead of is measured from every bead of the print, and its
/// [`R0Region::bead_source`] says so.
///
/// # Errors
/// [`R0Refusal`] when a zone's beads observed no deposition temperature, or none
/// of the layers they occupy has a deposition time. A beadless toolpath observes
/// no temperature.
pub fn r0_region_materials(
    toolpath: &Toolpath,
    base: BaseElastic,
    opts: &R0Options,
) -> Result<R0RegionMaterials, R0Refusal> {
    let all_beads: Vec<&Bead> = toolpath.beads.iter().collect();
    // Every layer's deposition time, whatever the role of the beads in it.
    let layer_times = LayerTimes::of(&toolpath.beads);
    let region = |zone: Zone, role: BeadRole, rho: f64| {
        let own_beads = role_beads(toolpath, role);
        build_region(zone, &own_beads, &all_beads, &layer_times, rho, base, opts)
    };

    Ok(R0RegionMaterials {
        wall: region(Zone::Wall, BeadRole::Perimeter, 1.0)?,
        skin: region(Zone::Skin, BeadRole::SolidInfill, 1.0)?,
        infill: region(Zone::Infill, BeadRole::SparseInfill, opts.infill_density)?,
    })
}

/// Borrow every bead with the given role.
fn role_beads(toolpath: &Toolpath, role: BeadRole) -> Vec<&Bead> {
    toolpath.beads.iter().filter(|b| b.role == role).collect()
}

/// Deposition time, s, of one bead: centerline length / feedrate (mm /
/// (mm·min⁻¹) → min → s). `None` for a bead with a non-positive feedrate or a
/// zero-length centerline — it contributes no time.
fn bead_deposition_time_s(b: &Bead) -> Option<f64> {
    let len = polyline_length_mm(&b.centerline);
    (b.speed > 0.0 && len > 0.0).then(|| len / b.speed * 60.0)
}

/// The per-layer **deposition** time, s, of a toolpath: for each `layer_index`,
/// the summed [`bead_deposition_time_s`] of every bead on that layer, whatever
/// its role — the nozzle visits every role in a layer before the next layer
/// lands, so that sum is how long the layer's interface cools.
///
/// Travel moves and sacrificial extrusions (skirt/brim, wipe tower) are not in
/// the [`Toolpath`], so this is a **lower bound** on the wall-clock layer time.
///
/// Keyed by `layer_index`. Each entry is summed in bead-slice order, so the map's
/// own iteration order never matters; the order that does is the cross-layer
/// mean's, which [`LayerTimes::mean_over_layers_of`] pins.
struct LayerTimes(BTreeMap<usize, f64>);

impl LayerTimes {
    /// Sum the deposition time of every bead into its layer's entry.
    fn of(beads: &[Bead]) -> Self {
        let mut times = BTreeMap::new();
        for b in beads {
            if let Some(t) = bead_deposition_time_s(b) {
                *times.entry(b.layer_index).or_insert(0.0) += t;
            }
        }
        LayerTimes(times)
    }

    /// Mean layer time, s, over the DISTINCT layers `beads` occupy (one cooled
    /// interface per layer — not bead-weighted). A layer with no positive
    /// deposition time contributes nothing; `None` if no layer qualifies.
    ///
    /// The layer set is a `BTreeSet` (never a `HashSet`): its ordered iteration
    /// fixes the floating-point summation order of this mean, so repeat builds
    /// are bit-identical.
    fn mean_over_layers_of(&self, beads: &[&Bead]) -> Option<f64> {
        let layers: BTreeSet<usize> = beads.iter().map(|b| b.layer_index).collect();
        mean(
            layers
                .iter()
                .filter_map(|l| self.0.get(l).copied().filter(|&t| t > 0.0)),
        )
    }
}

/// Arithmetic mean of `values`, summed in iteration order, or `None` if empty.
fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (total, count) = values.fold((0.0, 0u32), |(total, count), v| (total + v, count + 1));
    (count > 0).then(|| total / f64::from(count))
}

/// Per-zone measured deposition statistics (native mm / °C / s). The mean
/// temperature excludes beads with no observed temperature; the mean inter-layer
/// time is the mean deposition time of the layers the zone's beads occupy.
struct BeadStats {
    mean_width_mm: f64,
    mean_height_mm: f64,
    mean_temp_c: f64,
    mean_inter_layer_time_s: f64,
    dominant_dir: [f64; 3],
}

/// Compose the R0 laws for one zone from its own beads, or from the whole
/// print's when it has none.
fn build_region(
    zone: Zone,
    own_beads: &[&Bead],
    all_beads: &[&Bead],
    layer_times: &LayerTimes,
    rho: f64,
    base: BaseElastic,
    opts: &R0Options,
) -> Result<R0Region, R0Refusal> {
    let (beads, bead_source) = if own_beads.is_empty() {
        (all_beads, BeadSource::WholePrint)
    } else {
        (own_beads, BeadSource::Own)
    };
    let stats = aggregate(beads, layer_times).map_err(|missing| R0Refusal {
        zone,
        missing,
        bead_source,
    })?;

    // halpin_tsai_reinforced (inert default) → rodriguez_orthotropic, with the
    // build-Z knockdown from the lumped-cooling model.
    let reinforced = halpin_tsai_reinforced(base, &opts.fibre.unwrap_or(Fibre::INERT));
    let z_ratio = lumped_cooling_z_ratio(
        stats.mean_temp_c,
        opts.ambient_temp_c,
        stats.mean_inter_layer_time_s,
        opts.cooling_tau_s,
        opts.temp_scale_c,
    );
    let meso = RasterMesostructure {
        transverse_ratio: R0_TRANSVERSE_RATIO,
        z_ratio,
    };
    let rho = rho.clamp(f64::MIN_POSITIVE, 1.0);
    let constants = rodriguez_orthotropic(reinforced, rho, meso);

    Ok(R0Region {
        constants,
        bead_direction: stats.dominant_dir,
        mean_width_m: stats.mean_width_mm * MM_TO_M,
        mean_height_m: stats.mean_height_mm * MM_TO_M,
        bead_source,
    })
}

/// Mean width / height / observed temperature / inter-layer time + dominant
/// direction over a bead set, or the [`R0Datum`] it lacks; an empty set lacks a
/// temperature. The inter-layer time is the mean deposition time of the layers
/// the beads occupy ([`LayerTimes`]), not the beads' own deposition time.
fn aggregate(beads: &[&Bead], layer_times: &LayerTimes) -> Result<BeadStats, R0Datum> {
    let mean_temp_c =
        mean(beads.iter().filter_map(|b| b.nominal_temp)).ok_or(R0Datum::Temperature)?;
    let mean_inter_layer_time_s = layer_times
        .mean_over_layers_of(beads)
        .ok_or(R0Datum::Timing)?;

    // A bead observed a temperature, so the set is not empty.
    let n = beads.len() as f64;
    Ok(BeadStats {
        mean_width_mm: beads.iter().map(|b| b.width).sum::<f64>() / n,
        mean_height_mm: beads.iter().map(|b| b.height).sum::<f64>() / n,
        mean_temp_c,
        mean_inter_layer_time_s,
        dominant_dir: dominant_direction(beads).unwrap_or(FALLBACK_DIR),
    })
}

/// Total length (mm) of a centerline polyline.
fn polyline_length_mm(pts: &[[f64; 3]]) -> f64 {
    pts.windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .sum()
}

/// The dominant bead-centerline direction in a zone: the unit direction of the
/// **longest single segment** (sign-canonicalised so it is deterministic). This
/// is, by construction, parallel to a real deposited bead — the frame x-axis.
fn dominant_direction(beads: &[&Bead]) -> Option<[f64; 3]> {
    let mut best_len = 0.0;
    let mut best_dir = None;
    for b in beads {
        for w in b.centerline.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if len > best_len + 1e-12 {
                best_len = len;
                best_dir = Some([d[0] / len, d[1] / len, d[2] / len]);
            }
        }
    }
    best_dir.map(canonicalize_sign)
}

/// Flip a direction so its first non-negligible component is positive (a line
/// and its reverse are the same orientation; this picks one deterministically).
fn canonicalize_sign(d: [f64; 3]) -> [f64; 3] {
    let lead = d.iter().copied().find(|c| c.abs() > 1e-12).unwrap_or(0.0);
    if lead < 0.0 {
        [-d[0], -d[1], -d[2]]
    } else {
        d
    }
}
