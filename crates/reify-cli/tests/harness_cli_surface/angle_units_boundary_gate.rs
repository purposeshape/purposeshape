//! The process-boundary half of the angle-units §9 boundary gate
//! (`docs/prds/v0_6/angle-units-surface-convergence.md`, task 5796): rows B1, B2,
//! B2b, B3 and B4, and the units-surface rows B7, B8, B9 and B10, as `reify eval`
//! reports them (PRD D8), read from its exit code and its printed lines.
//!
//! The in-process twin, which reads the emitted `GeometryOp`s and the
//! compile-vs-eval layer split, is
//! `crates/reify-eval/tests/harness_geometry/angle_units_boundary_e2e.rs`.
//!
//! This harness never includes `tests/common`, so the binary is spawned through
//! `reify_test_support::bin_run`, over sources written into a fresh temp dir.

use std::process::Output;

use reify_core::units::ANGLE_MIGRATION_HINT;
use reify_test_support::bin_run::{describe, run_bin};

/// A `.ri` source together with the file stem its `module` declaration must
/// match. On a mismatch the CLI reports `E_MODULE_PATH_MISMATCH` and the row
/// would measure that instead of the angle gate, so the constructors write the
/// `module` line from the same stem.
struct RiSource {
    stem: &'static str,
    source: String,
}

impl RiSource {
    /// A module `stem` whose body, after the `module` line, is `body`.
    fn module(stem: &'static str, body: &str) -> Self {
        Self {
            stem,
            source: format!("module {stem}\n\n{body}"),
        }
    }

    /// A module `stem` holding `structure def S { <lets> }`.
    fn structure(stem: &'static str, lets: &str) -> Self {
        Self::module(stem, &format!("structure def S {{\n{lets}\n}}\n"))
    }

    /// Writes the source as `<stem>.ri` into a fresh temp dir and runs
    /// `reify eval` over it.
    fn eval(&self) -> Output {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let path = dir.path().join(format!("{}.ri", self.stem));
        std::fs::write(&path, &self.source).expect("failed to write temp module");
        run_bin(
            "reify",
            ["eval", path.to_str().expect("temp path is UTF-8")],
        )
    }
}

fn context(output: &Output) -> String {
    describe(output)
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The C1 rejection line as `reify eval` renders it, the file's one copy of
/// its template. The `error: ` prefix makes Error severity part of the claim.
fn angle_rejection_line(builtin: &str, arg: &str, got: &str) -> String {
    format!("error: {builtin}: {arg} argument expects Angle, got {got}; {ANGLE_MIGRATION_HINT}")
}

/// Whether some whole stderr line equals `expected`.
fn has_stderr_line(output: &Output, expected: &str) -> bool {
    stderr_of(output).lines().any(|line| line == expected)
}

/// The stderr lines that read as an argument rejection.
fn rejection_lines(output: &Output) -> Vec<String> {
    stderr_of(output)
        .lines()
        .filter(|l| l.contains("argument expects") || l.contains(ANGLE_MIGRATION_HINT))
        .map(str::to_owned)
        .collect()
}

/// One gated producer called with a bare angle.
struct BareAngleRow {
    stem: &'static str,
    builtin: &'static str,
    arg: &'static str,
    got: &'static str,
    lets: &'static str,
}

const BARE_ANGLE_ROWS: &[BareAngleRow] = &[
    BareAngleRow {
        stem: "bare_rotate",
        builtin: "rotate",
        arg: "angle",
        got: "Int",
        lets: "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 45)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_rotate_around",
        builtin: "rotate_around",
        arg: "angle",
        got: "Int",
        lets: "    let g = rotate_around(box(10mm, 10mm, 10mm), point3(0mm, 0mm, 0mm), dir(0, 0, 1), 45)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_revolve_point_dir",
        builtin: "revolve",
        arg: "angle",
        got: "Real",
        lets: "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 6.28)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_revolve_axis",
        builtin: "revolve",
        arg: "angle",
        got: "Int",
        lets: "    let g = revolve(rectangle(20mm, 10mm), axis_y(point3(-10mm, 0mm, 0mm)), 90)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_arc_start",
        builtin: "arc",
        arg: "start_angle",
        got: "Int",
        lets: "    let a = arc(point3(0mm, 0mm, 0mm), 5mm, 0, 90deg, dir(0, 0, 1))\n    let g = box(10mm, 10mm, 10mm)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_arc_end",
        builtin: "arc",
        arg: "end_angle",
        got: "Real",
        lets: "    let a = arc(point3(0mm, 0mm, 0mm), 5mm, 0deg, 1.57, dir(0, 0, 1))\n    let g = box(10mm, 10mm, 10mm)\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_draft_all_faces",
        builtin: "draft",
        arg: "angle",
        got: "Int",
        lets: "    let g = draft(box(20mm, 20mm, 20mm), 5, plane_xy(-10mm))\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_draft_curated",
        builtin: "draft",
        arg: "angle",
        got: "Int",
        lets: "    let b = box(20mm, 20mm, 20mm)\n    let g = draft(b, faces_by_normal(b, dir(1, 0, 0), 1deg), 5, plane_xy(-10mm))\n    param geometry : Solid = g",
    },
    BareAngleRow {
        stem: "bare_circular_pattern",
        builtin: "circular_pattern",
        arg: "angle",
        got: "Int",
        lets: "    let g = circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, 360)\n    param geometry : Solid = g",
    },
];

#[test]
fn bare_angle_exits_1_naming_angle_and_the_hint_at_every_gated_producer() {
    let mut failures = Vec::new();
    for row in BARE_ANGLE_ROWS {
        let out = RiSource::structure(row.stem, row.lets).eval();
        let expected = angle_rejection_line(row.builtin, row.arg, row.got);
        if out.status.code() != Some(1) || !has_stderr_line(&out, &expected) {
            failures.push(format!(
                "{}: expected exit 1 AND the stderr line `{expected}`\n{}",
                row.stem,
                context(&out)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} bare-angle rows failed (B1):\n\n{}",
        failures.len(),
        BARE_ANGLE_ROWS.len(),
        failures.join("\n\n")
    );
}

/// One producer called with a dimensioned angle, as (stem, lets).
const DIMENSIONED_ANGLE_ROWS: &[(&str, &str)] = &[
    (
        "dimensioned_rotate_deg",
        "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 45deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_rotate_rad",
        "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 1.5rad)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_rotate_let_bound",
        "    let a : Angle = 45deg\n    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), a)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_rotate_arithmetic",
        "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 30deg + 15deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_rotate_around",
        "    let g = rotate_around(box(10mm, 10mm, 10mm), point3(0mm, 0mm, 0mm), dir(0, 0, 1), 45deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_revolve_point_dir",
        "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 45deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_revolve_axis",
        "    let g = revolve(rectangle(20mm, 10mm), axis_y(point3(-10mm, 0mm, 0mm)), 45deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_arc",
        "    let a = arc(point3(0mm, 0mm, 0mm), 5mm, 0deg, 45deg, dir(0, 0, 1))\n    let g = box(10mm, 10mm, 10mm)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_circular_pattern",
        "    let g = circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, 45deg)\n    param geometry : Solid = g",
    ),
    (
        "dimensioned_draft_curated",
        "    let b = box(20mm, 20mm, 20mm)\n    let g = draft(b, faces_by_normal(b, dir(1, 0, 0), 1deg), 5deg, plane_xy(-10mm))\n    param geometry : Solid = g",
    ),
];

#[test]
fn dimensioned_angles_exit_0_with_no_angle_line() {
    let mut failures = Vec::new();
    for (stem, lets) in DIMENSIONED_ANGLE_ROWS {
        let out = RiSource::structure(stem, lets).eval();
        let rejections = rejection_lines(&out);
        if !out.status.success() || !rejections.is_empty() {
            failures.push(format!(
                "{stem}: expected exit 0 and no rejection line; rejection lines: {rejections:?}\n{}",
                context(&out)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} dimensioned-angle rows failed (B2):\n\n{}",
        failures.len(),
        DIMENSIONED_ANGLE_ROWS.len(),
        failures.join("\n\n")
    );
}

#[test]
fn revolve_full_exits_0_with_no_angle_line() {
    let out = RiSource::structure(
        "revolve_full_tau",
        "    let g = revolve_full(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0))\n    param geometry : Solid = g",
    )
    .eval();
    let blame = "a failure here means the TAU that the revolve_full lowering synthesizes \
                 is no longer ANGLE-typed (PRD D10 / PRD 1 task 5742)";
    let angle_lines: Vec<String> = stderr_of(&out)
        .lines()
        .filter(|l| l.contains("expects Angle") || l.contains(ANGLE_MIGRATION_HINT))
        .map(str::to_owned)
        .collect();
    assert!(
        out.status.success() && angle_lines.is_empty(),
        "revolve_full must exit 0 with no angle line; {blame}; angle lines: {angle_lines:?}\n{}",
        context(&out)
    );
    assert!(
        stdout_of(&out).lines().any(|l| l.starts_with("S.g = ")),
        "revolve_full's realization must be built and printed as `S.g = ...`; {blame}\n{}",
        context(&out)
    );
}

#[test]
fn unit_vector_components_stay_bare_at_eval() {
    let out = RiSource::structure(
        "bare_direction_components",
        "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 2 * pi * 1rad)\n    param geometry : Solid = g",
    )
    .eval();
    let rejections: Vec<String> = stderr_of(&out)
        .lines()
        .filter(|l| l.contains("argument expects"))
        .map(str::to_owned)
        .collect();
    assert!(
        out.status.success() && rejections.is_empty(),
        "the bare components inside dir(...) must not be gated (C1 inv. 4); \
         rejection lines: {rejections:?}\n{}",
        context(&out)
    );
}

#[test]
fn bare_rotate_is_stopped_by_the_compile_slot_before_eval() {
    let bare = &BARE_ANGLE_ROWS[0];
    assert_eq!(
        bare.stem, "bare_rotate",
        "row 0 is the bare rotate/3 fixture"
    );
    let out = RiSource::structure(bare.stem, bare.lets).eval();
    let expected = angle_rejection_line(bare.builtin, bare.arg, bare.got);
    let hits = stderr_of(&out)
        .lines()
        .filter(|line| *line == expected)
        .count();
    let cells: Vec<String> = stdout_of(&out)
        .lines()
        .filter(|l| l.starts_with("S."))
        .map(str::to_owned)
        .collect();
    assert!(
        out.status.code() == Some(1) && hits == 1 && cells.is_empty(),
        "a bare rotate angle must exit 1 with `{expected}` printed exactly once (got {hits}) \
         and no `S.` cell on stdout: the compile slot fires and `reify eval` returns before \
         the build, so the eval gate is never reached; cells: {cells:?}\n{}",
        context(&out)
    );

    let orientation = RiSource::structure(
        "rotate_orientation_form",
        "    let g = rotate(box(10mm, 10mm, 10mm), orient_identity())\n    param geometry : Solid = g",
    )
    .eval();
    let rejections = rejection_lines(&orientation);
    assert!(
        orientation.status.success() && rejections.is_empty(),
        "the 2-arg orientation form of rotate must not draw an angle rejection; \
         rejection lines: {rejections:?}\n{}",
        context(&orientation)
    );
}

// ── The units-surface rows: B7, B8, B9, B10 ─────────────────────────────────

/// Spelled once here: the compiler's own copies are private consts in
/// reify-compiler/src/entity.rs.
const ENERGY_AT_TORQUE_HINT: &str = "; torque in Reify carries an angle divisor — write \
     `5N*m/rad` or `5Nm`, not `5N*m` (which is Energy)";
const TORQUE_AT_ENERGY_HINT: &str = "; `N*m/rad` is Torque; an energy is `N*m` (or `J`)";

/// A module `stem` that imports `std.prelude` (where `N`, `m`, `Nm` and `J`
/// live) and holds `structure def S { <lets> }`.
fn prelude_structure(stem: &'static str, lets: &str) -> RiSource {
    RiSource::module(
        stem,
        &format!("import std.prelude\n\nstructure def S {{\n{lets}\n}}\n"),
    )
}

/// The printed value of `cell` (`S.x`, say): the text after `S.x = ` on its
/// stdout line.
fn cell_value(output: &Output, cell: &str) -> Option<String> {
    let prefix = format!("{cell} = ");
    stdout_of(output)
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()).map(str::to_owned))
}

/// The 1-based line and char column of the `·` in `source`.
fn middot_position(source: &str) -> (usize, usize) {
    source
        .lines()
        .enumerate()
        .find_map(|(i, line)| line.chars().position(|c| c == '·').map(|c| (i + 1, c + 1)))
        .expect("the fixture holds a `·`")
}

#[test]
fn middot_is_a_unit_multiply_only_inside_a_unit_expression() {
    for (stem, lets) in [
        ("middot_between_numbers", "    let x = 5 · 3"),
        ("middot_before_spaced_unit", "    let x = 5N· m"),
    ] {
        let source = prelude_structure(stem, lets);
        let (line, col) = middot_position(&source.source);
        let expected = format!("Parse error: {line}:{col}:");
        let out = source.eval();
        assert!(
            !out.status.success() && stderr_of(&out).lines().any(|l| l.starts_with(&expected)),
            "{stem}: `{}` must be a parse error at the `·` ({line}:{col}), not a unit \
             multiply\n{}",
            lets.trim(),
            context(&out)
        );
    }

    let out = prelude_structure(
        "middot_inside_unit_expression",
        "    let x = 5N·m\n    let y = 5N*m",
    )
    .eval();
    let (x, y) = (cell_value(&out, "S.x"), cell_value(&out, "S.y"));
    assert!(
        out.status.success() && x.is_some() && x == y,
        "`5N·m` must parse and print what `5N*m` prints; S.x = {x:?}, S.y = {y:?}\n{}",
        context(&out)
    );
}

/// The stderr line that names both `Scalar[...]` dimensions and ends with
/// `hint`, if any.
fn teaching_line(output: &Output, hint: &str) -> Option<String> {
    stderr_of(output)
        .lines()
        .find(|l| {
            l.starts_with("error: ")
                && l.contains("`Scalar[Torque]`")
                && l.contains("`Scalar[Energy]`")
                && l.ends_with(hint)
        })
        .map(str::to_owned)
}

#[test]
fn energy_and_torque_are_named_and_taught_in_both_directions() {
    let energy_at_torque =
        prelude_structure("energy_at_torque", "    param t : Torque = 5N*m").eval();
    assert!(
        energy_at_torque.status.code() == Some(1)
            && teaching_line(&energy_at_torque, ENERGY_AT_TORQUE_HINT).is_some(),
        "an Energy initializer at a Torque param must exit 1 naming both dimensions \
         and ending with the C4 hint\n{}",
        context(&energy_at_torque)
    );

    let torque_at_energy =
        prelude_structure("torque_at_energy", "    param e : Energy = 5N*m/rad").eval();
    assert!(
        torque_at_energy.status.code() == Some(1)
            && teaching_line(&torque_at_energy, TORQUE_AT_ENERGY_HINT).is_some(),
        "a Torque initializer at an Energy param must exit 1 with the reverse hint\n{}",
        context(&torque_at_energy)
    );

    let torque = prelude_structure("torque_from_nm", "    param t : Torque = 5Nm").eval();
    assert!(
        torque.status.success(),
        "`5Nm` is a Torque\n{}",
        context(&torque)
    );
}

#[test]
#[allow(non_snake_case)]
fn nm_and_Nm_are_distinct_and_case_is_significant() {
    let out = prelude_structure(
        "newton_metre_vs_nanometre",
        "    let t = 5Nm\n    let u = 5N*m/rad\n    let n = 5nm",
    )
    .eval();
    let (t, u, n) = (
        cell_value(&out, "S.t"),
        cell_value(&out, "S.u"),
        cell_value(&out, "S.n"),
    );
    assert!(
        out.status.success()
            && t.is_some()
            && t == u
            && n.as_deref() == Some("0.000000005 m")
            && t != n,
        "`5Nm` must print the torque `5N*m/rad` prints and `5nm` must print \
         `0.000000005 m`; S.t = {t:?}, S.u = {u:?}, S.n = {n:?}\n{}",
        context(&out)
    );

    for (stem, unit) in [("upper_case_nm", "NM"), ("mixed_case_nm", "nM")] {
        let out = prelude_structure(stem, &format!("    let t = 5{unit}")).eval();
        let expected = format!("error: unknown unit: {unit}");
        assert!(
            out.status.code() == Some(1) && has_stderr_line(&out, &expected),
            "`5{unit}` must exit 1 with `{expected}`: unit symbols are case-sensitive\n{}",
            context(&out)
        );
    }
}

/// A `RotaryPort` conformer whose `max_torque` initializer is `max_torque`,
/// beside a `Reference` structure printing a `5N*m/rad` literal.
fn rotary_conformer(stem: &'static str, max_torque: &str) -> RiSource {
    RiSource::module(
        stem,
        &format!(
            "import std.prelude\nimport std.ports\nimport std.ports.mechanical\n\n\
             structure def RotaryConformer : RotaryPort {{\n\
             \x20   param frame : Frame = frame_at(point3(0mm, 0mm, 0mm), dir(1, 0, 0), dir(0, 0, 1))\n\
             \x20   param max_speed : AngularVelocity = 1rad / 1s\n\
             \x20   param max_torque : Torque = {max_torque}\n\
             \x20   param axis : Direction = dir(0, 0, 1)\n\
             }}\n\n\
             structure def Reference {{\n\
             \x20   let u = 5N*m/rad\n\
             }}\n"
        ),
    )
}

#[test]
fn stdlib_torque_alias_retired_without_regression() {
    let out = rotary_conformer("rotary_conformer_nm", "5Nm").eval();
    let (max_torque, reference) = (
        cell_value(&out, "RotaryConformer.max_torque"),
        cell_value(&out, "Reference.u"),
    );
    assert!(
        out.status.success() && max_torque.is_some() && max_torque == reference,
        "a RotaryPort conformer's `max_torque : Torque = 5Nm` must resolve and print \
         what `5N*m/rad` prints; max_torque = {max_torque:?}, reference = {reference:?}\n{}",
        context(&out)
    );

    let energy = rotary_conformer("rotary_conformer_energy", "5N*m").eval();
    let line = teaching_line(&energy, ENERGY_AT_TORQUE_HINT);
    assert!(
        energy.status.code() == Some(1)
            && line.as_deref().is_some_and(|l| l.contains("'max_torque'")),
        "an Energy `max_torque` on the stdlib RotaryPort must exit 1 with the B8 \
         teaching line naming `max_torque`; line = {line:?}\n{}",
        context(&energy)
    );

    let flexures = RiSource::module(
        "flexures_consumer",
        "import std.prelude\nimport std.flexures\n\nstructure def S {\n    param t : Torque = 0Nm\n}\n",
    )
    .eval();
    assert!(
        flexures.status.success(),
        "a module importing std.flexures must still compile and evaluate\n{}",
        context(&flexures)
    );
}
