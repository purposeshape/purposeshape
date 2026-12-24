//! Value-typed G-code AST shared across dialects.
//!
//! Populated incrementally by the TDD steps in
//! `docs/prds/v0_3/trajectory-input-shaping.md` §11 task μ.
//!
//! Design note: variants are *semantic* (LinearMove, ArcMove, …) rather
//! than literal G-code numbers, so every dialect (Marlin, Klipper) lowers
//! into one shared AST.

/// A single parsed G-code command from any supported dialect.
#[derive(Debug, Clone, PartialEq)]
pub enum GcodeCommand {
    /// G0 (rapid) / G1 (feed) linear move. `rapid` discriminates the two.
    LinearMove(LinearMove),
    /// G2 (CW) / G3 (CCW) arc move, IJK form.
    ArcMove(ArcMove),
    /// G92 set-position. Each `Some(_)` axis is rebased to the supplied
    /// value; `None` axes are left untouched. A bare `G92` with all-None
    /// axes is permitted (Marlin treats it as a no-op).
    SetPosition(SetPosition),
    /// Standalone `F<value>` feedrate update on its own line.
    Feedrate(Feedrate),
    /// M104 (set) / M109 (set and wait) hotend temperature. Emits no motion
    /// (PRD §7.1 "ignored for trajectory").
    SetHotendTemperature(SetHotendTemperature),
    /// M82 (absolute) / M83 (relative) extruder mode: how later `E` words
    /// read. Emits no motion (PRD §7.1).
    ExtrusionMode(ExtrusionMode),
    /// G90 (absolute) / G91 (relative) positioning mode: how later X/Y/Z
    /// words read. Emits no motion (PRD §7.1). See [`PositioningMode`] for
    /// why it does not touch the extruder.
    PositioningMode(PositioningMode),
    /// Klipper-dialect `SET_VELOCITY_LIMIT KEY=VAL ...` directive. Carries
    /// ordered KEY=VALUE pairs as raw strings; semantic interpretation of
    /// the keys/values is the consumer's responsibility (task ο,
    /// `gcode_import`). Stored as `Vec<(String, String)>`: order matters for
    /// round-trip `Display`, and raw strings keep the parser
    /// dialect-agnostic.
    SetVelocityLimit(SetVelocityLimit),
    /// Klipper-dialect `INPUT_SHAPER KEY=VAL ...` directive. The
    /// **variant identity** itself is the cross-task signal: consumer
    /// task ο (`gcode_import`) detects this variant on its lowering path
    /// to emit `W_GcodeDialectShaperConflict` (PRD §10.1) when the
    /// in-PRD shaper-design supersedes the file-declared shaper.
    /// Parameters are carried as raw strings for the same reasons as
    /// [`SetVelocityLimit`].
    InputShaper(InputShaper),
}

/// Parameters for a G0/G1 linear move.
///
/// Each axis is `Option<f64>` because Marlin permits omitting axes that
/// keep their current target; the parser preserves the omission rather
/// than substituting a default so the AST round-trip stays loss-less.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearMove {
    /// `true` for G0 (rapid traverse), `false` for G1 (feed move).
    pub rapid: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    /// Extruder axis (E) — distinct from XYZ for printer dialects.
    pub e: Option<f64>,
    /// In-line `F<value>` feedrate override, if present.
    pub feedrate: Option<f64>,
}

/// Rotation sense for an [`ArcMove`]. G2 → [`ArcDirection::Cw`],
/// G3 → [`ArcDirection::Ccw`].
#[derive(Debug, Clone, PartialEq)]
pub enum ArcDirection {
    Cw,
    Ccw,
}

/// Parameters for a G2/G3 arc move in IJK form.
///
/// `i`/`j`/`k` are the center-offset components relative to the current
/// position (Marlin's default arc form); see the PRD §7.1 Marlin subset
/// for the supported parameter set.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcMove {
    pub direction: ArcDirection,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub i: Option<f64>,
    pub j: Option<f64>,
    pub k: Option<f64>,
    pub e: Option<f64>,
    pub feedrate: Option<f64>,
}

/// Parameters for a G92 set-position command. Each `Some(_)` axis is
/// the new logical position; `None` axes are left untouched.
#[derive(Debug, Clone, PartialEq)]
pub struct SetPosition {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub e: Option<f64>,
}

/// Payload for a standalone `F<value>` feedrate line. In-line feedrate
/// overrides (e.g. `G1 X10 F1200`) are captured by the host command's
/// `feedrate` field, not as a separate `Feedrate` AST node.
#[derive(Debug, Clone, PartialEq)]
pub struct Feedrate {
    pub value: f64,
}

/// Parameters for an M104 / M109 hotend-temperature command.
///
/// Every word is parsed strictly at the boundary (a finite number after a
/// letter Marlin defines for these codes), so a malformed `S` is a located
/// parse error rather than a value a consumer silently drops.
#[derive(Debug, Clone, PartialEq)]
pub struct SetHotendTemperature {
    /// `true` for M109 (set and wait), `false` for M104 (set only).
    pub wait: bool,
    /// The `S` word: the target temperature in °C. `None` for a line without
    /// one (e.g. a bare `M104`).
    pub target: Option<f64>,
    /// Marlin's other words for these codes (`T` tool, `R`, `B`, `F`, `I`),
    /// in source order, so the AST round-trip keeps them.
    pub other_words: Vec<(char, f64)>,
}

/// Extruder mode selected by M82 / M83: how an `E` word reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtrusionMode {
    /// M82: an `E` word is the absolute extruder position (power-on default).
    Absolute,
    /// M83: an `E` word is a per-move extruder delta.
    Relative,
}

/// Positioning mode selected by G90 / G91: how X/Y/Z words read.
///
/// # Scope: XYZ only
///
/// In this workspace's consumers (`reify-fdm`'s toolpath parser and
/// `reify-stdlib`'s `gcode_import`), G90/G91 select the X/Y/Z mode only, and
/// the extruder's mode is set by M82/M83 ([`ExtrusionMode`]) alone. Firmware
/// disagrees here: Marlin 1.x makes `E` relative under G91 whatever M82 says,
/// while Marlin 2 resets the M82/M83 choice on every G90/G91. Neither
/// coupling is modelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositioningMode {
    /// G90: X/Y/Z words are absolute coordinates (power-on default).
    Absolute,
    /// G91: X/Y/Z words are per-move deltas.
    Relative,
}

/// Payload for Klipper's `SET_VELOCITY_LIMIT KEY=VAL ...` directive
/// (PRD §7.1 Klipper subset; task ν).
///
/// `params` holds ordered `(KEY, VALUE)` pairs in source order, both as
/// raw strings (no semantic coercion at parse time). The round-trip
/// `Display` impl writes the pairs back in stored order so a directive
/// like `SET_VELOCITY_LIMIT ACCEL=3000 VELOCITY=200` re-emits exactly
/// the same source spelling. Empty `params` corresponds to a bare
/// `SET_VELOCITY_LIMIT` line.
#[derive(Debug, Clone, PartialEq)]
pub struct SetVelocityLimit {
    pub params: Vec<(String, String)>,
}

/// Payload for Klipper's `INPUT_SHAPER KEY=VAL ...` directive (PRD §7.1
/// Klipper subset; task ν).
///
/// The variant carrying this struct is itself the cross-task signal:
/// consumer task ο (`gcode_import`) dispatches on
/// `GcodeCommand::InputShaper` identity to emit
/// `W_GcodeDialectShaperConflict` when the file-declared shaper is
/// superseded by the in-PRD shaper-design (PRD §10.1). This task
/// (ν) only preserves the directive; it does NOT emit the warning.
///
/// `params` is ordered + raw-string for the same round-trip reasons as
/// [`SetVelocityLimit`].
#[derive(Debug, Clone, PartialEq)]
pub struct InputShaper {
    pub params: Vec<(String, String)>,
}
