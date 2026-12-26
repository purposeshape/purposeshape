//! Marlin M-code parsing (PRD §7.1 — M104/M109/M82/M83 emit no motion).
//!
//! M104/M109 parse into a typed [`SetHotendTemperature`] (the `S` target is
//! parsed strictly at the boundary) and M82/M83 into a typed
//! [`ExtrusionMode`], so a consumer never re-interprets raw parameter text.
//! Source order is preserved in a mixed M/G sequence.

use reify_gcode::ast::{ExtrusionMode, GcodeCommand, LinearMove, SetHotendTemperature};
use reify_gcode::parse_marlin;

#[test]
fn m104_parses_the_s_target() {
    let got = parse_marlin("M104 S210").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::SetHotendTemperature(SetHotendTemperature {
            wait: false,
            target: Some(210.0),
            other_words: vec![],
        })]
    );
}

#[test]
fn m109_is_the_waiting_form() {
    let got = parse_marlin("M109 S215").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::SetHotendTemperature(SetHotendTemperature {
            wait: true,
            target: Some(215.0),
            other_words: vec![],
        })]
    );
}

#[test]
fn bare_m104_has_no_target() {
    let got = parse_marlin("M104").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::SetHotendTemperature(SetHotendTemperature {
            wait: false,
            target: None,
            other_words: vec![],
        })]
    );
}

#[test]
fn m104_keeps_marlins_other_words_in_source_order() {
    let got = parse_marlin("M104 S200 T0").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::SetHotendTemperature(SetHotendTemperature {
            wait: false,
            target: Some(200.0),
            other_words: vec![('T', 0.0)],
        })]
    );
}

#[test]
fn m82_selects_absolute_extrusion() {
    let got = parse_marlin("M82").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::ExtrusionMode(ExtrusionMode::Absolute)]
    );
}

#[test]
fn m83_selects_relative_extrusion() {
    let got = parse_marlin("M83").unwrap();
    assert_eq!(
        got,
        vec![GcodeCommand::ExtrusionMode(ExtrusionMode::Relative)]
    );
}

#[test]
fn mixed_mcode_gcode_sequence_preserves_order() {
    let got = parse_marlin("M104 S200\nG1 X10\nM82").unwrap();
    assert_eq!(
        got,
        vec![
            GcodeCommand::SetHotendTemperature(SetHotendTemperature {
                wait: false,
                target: Some(200.0),
                other_words: vec![],
            }),
            GcodeCommand::LinearMove(LinearMove {
                rapid: false,
                x: Some(10.0),
                y: None,
                z: None,
                e: None,
                feedrate: None,
            }),
            GcodeCommand::ExtrusionMode(ExtrusionMode::Absolute),
        ]
    );
}
