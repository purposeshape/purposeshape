//! CLI gate for examples/tolerancing/datum_anchored_position_zone.ri: GD&T
//! zones anchored on projected feature datums (zones ι).
//!
//! Cell-name and Bool anchors only. The numeric oracles (zone volumes,
//! centroids on the datum, containment both ways) live in reify-eval's
//! harness_geometry member datum_anchored_zone_e2e.rs.

use crate::common;

#[test]
fn eval_datum_anchored_position_zone_example_succeeds() {
    let path = common::example_path("tolerancing/datum_anchored_position_zone.ri");
    let (status, stdout, stderr) = common::run_subcommand("eval", &path);

    assert!(
        status.success(),
        "reify eval datum_anchored_position_zone.ri should exit 0;\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    // `reify eval` prints diagnostics as lowercase `error:`; capitalised
    // `Error:` comes from CLI argument parsing. Either one fails the gate.
    assert!(
        !stderr.contains("error:") && !stderr.contains("Error:"),
        "stderr should contain no error diagnostics;\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("pilot_in_position = true"),
        "the pilot's actual axis must lie inside the position zone anchored on datum A;\n\
         stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    for cell in [
        "datum_a",
        "position_zone",
        "runout_zone",
        "perpendicularity_zone",
    ] {
        // `.{cell} = ` so the module name `datum_anchored_position_zone`,
        // which contains `datum_a` and `position_zone`, cannot satisfy it.
        assert!(
            stdout.contains(&format!(".{cell} = ")),
            "stdout should contain the {cell:?} cell;\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }
    let pos_line = stdout
        .lines()
        .find(|line| line.contains(".pos = "))
        .unwrap_or_else(|| panic!("stdout should print the `pos` callout;\nstdout:\n{stdout}"));
    assert!(
        pos_line.contains("datum_refs: axis("),
        "the Position callout's datum_refs must hold datum A's axis; got {pos_line:?}"
    );
}
