//! The process-boundary half of the angle-units §9 boundary gate
//! (`docs/prds/v0_6/angle-units-surface-convergence.md`, task 5796): rows B1, B2,
//! B2b, B3 and B4 as `reify eval` reports them (PRD D8), read from its exit code
//! and its rendered stderr lines.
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
    /// A module `stem` holding `structure def S { <lets> }`.
    fn structure(stem: &'static str, lets: &str) -> Self {
        Self {
            stem,
            source: format!("module {stem}\n\nstructure def S {{\n{lets}\n}}\n"),
        }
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
