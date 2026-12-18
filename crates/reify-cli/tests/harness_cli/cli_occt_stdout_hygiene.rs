//! OCCT message chatter never reaches the `reify` binary's stdout (task #5206).
//!
//! stdout is a data channel: `reify eval` cell lines, `reify build` output.
//! OCCT's process-global `Message::DefaultMessenger()` defaults to a printer on
//! `std::cout` with ANSI colour, so without routing, the STEP writer's transfer
//! statistics ("Statistics on Transfer (Write)", "Step File Name : /tmp/
//! reify_step_… Write Done") and reify's own revolve-synthesis
//! `Message_Warning` land in that channel.
//!
//! The C++ printer writes straight to fd 1, so no in-process Rust test can see
//! it: only a spawned `reify` can. Each case spawns the real binary with stdout
//! and stderr captured separately and checks stdout alone.

use crate::common;

/// Markers of OCCT messenger output: ESC (the printer's ANSI colour), the STEP
/// writer's banner lines, and the STEP temp-file name.
const OCCT_CHATTER_MARKERS: [&str; 5] = [
    "\u{1b}",
    "Statistics on Transfer",
    "Write  Done",
    "Write Done",
    "reify_step_",
];

/// Fail when `stdout` carries OCCT messenger output, quoting each offending line.
fn assert_no_occt_chatter(stdout: &str, context: &str) {
    let offending: Vec<String> = stdout
        .lines()
        .filter(|line| OCCT_CHATTER_MARKERS.iter().any(|m| line.contains(m)))
        .map(|line| format!("{line:?}"))
        .collect();
    assert!(
        offending.is_empty(),
        "{context}: OCCT messenger output leaked onto stdout, a data channel. \
         Offending lines:\n{}\n--- full stdout ---\n{stdout}",
        offending.join("\n")
    );
}

#[test]
fn build_step_export_keeps_stdout_free_of_occt_banner() {
    let result = common::run_build_at(&common::example_path("geometric_relations/bolt_plate.ri"));

    assert!(
        result.status.success(),
        "reify build of bolt_plate.ri must succeed.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    let written = std::fs::metadata(&result.output_path)
        .unwrap_or_else(|e| panic!("no STEP file at {}: {e}", result.output_path.display()));
    assert!(written.len() > 0, "the STEP file must be non-empty");
    assert_no_occt_chatter(&result.stdout, "reify build bolt_plate.ri -o out.step");
}

#[test]
fn eval_of_relate_module_keeps_stdout_free_of_occt_banner() {
    let (status, stdout, stderr) = common::run_subcommand(
        "eval",
        &common::example_path("geometric_relations/bolt_plate.ri"),
    );

    assert!(
        status.success(),
        "reify eval of bolt_plate.ri must succeed.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_no_occt_chatter(&stdout, "reify eval bolt_plate.ri");
}

#[test]
fn eval_of_revolve_module_keeps_stdout_free_of_occt_warnings() {
    let (status, stdout, stderr) = common::run_subcommand(
        "eval",
        &common::example_path("geometric_relations/feature_datum_axis.ri"),
    );

    assert!(
        status.success(),
        "reify eval of feature_datum_axis.ri must succeed.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_no_occt_chatter(&stdout, "reify eval feature_datum_axis.ri");
}
