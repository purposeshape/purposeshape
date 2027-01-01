//! `reify check` must not pass a design whose parts cross.

use crate::common;

/// `Crossing` holds two bars that cross at 45 degrees, `Clear` the same bars
/// 200 mm apart. Both state the same three constraints: the boolean, the scalar
/// and the snapshot form of "these parts do not foul".
///
/// A temp module rather than a `tests/fixtures/` file because every `.ri`
/// under `crates/**` is swept by the corpus walkers.
const SOURCE: &str = r#"module verdict
import std.prelude
structure def Crossing {
    let bar_a = box(100mm, 10mm, 10mm)
    let bar_b = rotate(box(100mm, 10mm, 10mm), dir(0, 0, 1), 45deg)
    let shared = volume(intersection(bar_a, bar_b))
    let fouls = intersects(bar_a, bar_b)
    let gap = distance(bar_a, bar_b)
    constraint not fouls
    constraint gap > 0mm
    let m = body(body(mechanism(), "bar_a", fixed()), "bar_b", fixed())
    let s = snapshot(m, [])
    let pairs = interferes(s)
    constraint pairs.count == 0
}
structure def Clear {
    let bar_a = box(100mm, 10mm, 10mm)
    let turned = rotate(box(100mm, 10mm, 10mm), dir(0, 0, 1), 45deg)
    let bar_b = translate(turned, 200mm, 0mm, 0mm)
    let fouls = intersects(bar_a, bar_b)
    let gap = distance(bar_a, bar_b)
    constraint not fouls
    constraint gap > 0mm
    let m = body(body(mechanism(), "bar_a", fixed()), "bar_b", fixed())
    let s = snapshot(m, [])
    let pairs = interferes(s)
    constraint pairs.count == 0
}
"#;

/// Reproduces defect `explore:20261231T084856:3`: `check` passed the crossing
/// bars on all three constraints.
#[test]
fn check_reports_crossing_rotated_bars_violated() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    // The stem must match the `module` declaration, or `check` reports
    // E_MODULE_PATH_MISMATCH instead.
    let path = dir.path().join("verdict.ri");
    std::fs::write(&path, SOURCE).expect("failed to write temp module");

    let (status, stdout, stderr) =
        common::run_with_args(&["check", path.to_str().expect("temp path is UTF-8")]);

    assert!(
        !status.success(),
        "`reify check` must fail a design whose bars cross, got {status:?}.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    for (verdict, structure) in [("VIOLATED", "Crossing"), ("OK", "Clear")] {
        for index in 0..3 {
            let line = format!("{verdict} {structure}#constraint[{index}]");
            assert!(
                stdout.contains(&line),
                "stdout must contain {line:?}.\nstdout: {stdout}\nstderr: {stderr}"
            );
        }
    }
}
