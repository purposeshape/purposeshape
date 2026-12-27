//! `reify check` refuses a value that is not geometry at a `Geometry` constructor
//! field or param default, and passes the geometry and datum values such a slot
//! accepts (spec §4.9).

use std::process::ExitStatus;

use crate::common;

/// Runs `reify check` on `body` as the module `stem`.
///
/// A temp module rather than a `tests/fixtures/` file because every `.ri`
/// under `crates/**` is swept by the corpus walkers.
fn check_module(stem: &str, body: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    // The stem must match the `module` declaration, or `check` reports
    // E_MODULE_PATH_MISMATCH instead.
    let path = dir.path().join(format!("{stem}.ri"));
    std::fs::write(&path, format!("module {stem}\n\n{body}")).expect("failed to write temp module");
    common::run_with_args(&["check", path.to_str().expect("temp path is UTF-8")])
}

#[test]
fn check_refuses_non_geometry_values_at_geometry_slots() {
    let (status, stdout, stderr) = check_module(
        "geometry_slot_reject",
        r#"structure def K { param g : Geometry = undef }
structure def Defaulted { param d : Geometry = 42 }
structure def Root {
    let a = K(g: 42)
    let b = K(g: "x")
    sub c = K(g: true)
    sub e = Defaulted()
}
"#,
    );

    assert!(
        !status.success(),
        "a non-geometry value at a Geometry slot must make `reify check` fail, got \
         {status:?}.\nstdout: {stdout}\nstderr: {stderr}"
    );
    for (slot, ty) in [("g", "Int"), ("g", "String"), ("g", "Bool"), ("d", "Int")] {
        let message = format!(
            "argument '{slot}' has type '{ty}' but param '{slot}' requires type 'Geometry'"
        );
        assert!(
            stderr.contains(&message),
            "stderr must contain {message:?}.\nstatus: {status:?}\nstdout: {stdout}\n\
             stderr: {stderr}"
        );
    }
}

#[test]
fn check_accepts_geometry_and_datum_values_at_geometry_slots() {
    let (status, stdout, stderr) = check_module(
        "geometry_slot_accept",
        r#"structure def K { param g : Geometry = undef }
structure def D { param r : DatumRef = plane_xy(0mm) }
fn typed_cube(s : Length) -> Geometry { box(s, s, s) }
fn untyped_cube(s : Length) { box(s, s, s) }
structure def Root {
    param big : Bool = true
    let solid = box(1mm, 2mm, 3mm)
    let inline = K(g: box(1mm, 2mm, 3mm))
    let bound = K(g: solid)
    let moved = K(g: translate(solid, 1mm, 0mm, 0mm))
    let chosen = K(g: if big then box(2mm, 2mm, 2mm) else box(1mm, 1mm, 1mm))
    let typed = K(g: typed_cube(1mm))
    let untyped = K(g: untyped_cube(1mm))
    let absent = K(g: undef)
    let datum = D(r: axis_z(point3(0mm, 0mm, 0mm)))
}
"#,
    );

    assert!(
        status.success(),
        "geometry and datum values at Geometry slots must pass `reify check`, got \
         {status:?}.\nstdout: {stdout}\nstderr: {stderr}"
    );
}
