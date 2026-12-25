//! Marlin positioning-mode parsing: `G90` / `G91` select absolute / relative
//! XYZ coordinates and parse into a typed [`PositioningMode`].

use reify_gcode::ast::{GcodeCommand, PositioningMode};
use reify_gcode::parse_marlin;

#[test]
fn g90_selects_absolute_positioning() {
    let got = parse_marlin("G90").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::PositioningMode(PositioningMode::Absolute)]
    );
}

#[test]
fn g91_selects_relative_positioning() {
    let got = parse_marlin("G91").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::PositioningMode(PositioningMode::Relative)]
    );
}
