//! A faulty leaf's diagnostic is located at its FIRST fault, whichever diagnostic speaks.
//!
//! INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), tasks #5392 and
//! #6156: a parse error a user cannot locate is only marginally better than silence.
//!
//! The leaf guard `lower_guarded` (docs/prds/v0_6/syntax-lowering-contract.md §6.2, D4) lowers
//! a faulty leaf FIRST and refuses it after. So the body's own diagnostic speaks: a member's
//! `invalid let:` inside a guarded block (a container, never refused whole), or the `ERROR`
//! arm of a port or connect body. The guard's own `invalid <label>: <bounded excerpt>` speaks
//! only when that inner pass was silent, as for a connect whose mapping lacks its target (a
//! MISSING node no inner arm reports). Either way the span must point at the fault rather
//! than at the start of the construct; the excerpt says WHICH construct, the span says WHERE.
//!
//! Asserted through the public `reify_syntax::parse` API, on both the byte offset (derived with
//! `str::find`, never hard-coded) and the rendered `line:col: ` prefix a user actually reads.

use crate::parse_error_lookup::{assert_located, only_error_starting_with, parse_errors};

#[test]
fn guarded_block_member_fault_is_located_at_the_missing_value() {
    let source = "structure S {\n  param x: Real = 1\n  where x > 0 {\n    let y =\n  }\n}\n";
    let errors = parse_errors(source);
    let error = only_error_starting_with(&errors, "invalid let: ");
    assert_eq!(error.message, "invalid let: let y =");
    // The fault is a zero-width MISSING value directly after the `=`.
    let missing_value = source.find("let y =").unwrap() + "let y =".len();
    assert_located(error, source, missing_value, "4:12");
}

#[test]
fn port_body_fault_is_reported_by_the_body_at_the_junk() {
    let source = "structure S {\n  port a : in T {\n    >= )\n    <= (\n  }\n}\n";
    let errors = parse_errors(source);
    let error = only_error_starting_with(&errors, "syntax error in port body: ");
    assert_located(error, source, source.find(">= )").unwrap(), "3:5");
    assert_eq!(error.message, "syntax error in port body: >= )…");
}

#[test]
fn connect_body_fault_is_reported_by_the_body_at_the_junk() {
    let source = "structure S {\n  port a : out T\n  port b : in T\n  connect a -> b : BoltSet {\n    >= )\n    <= (\n  }\n}\n";
    let errors = parse_errors(source);
    let error = only_error_starting_with(&errors, "syntax error in connect body: ");
    assert_located(error, source, source.find(">= )").unwrap(), "5:5");
    assert_eq!(error.message, "syntax error in connect body: >= )…");
}

#[test]
fn malformed_port_mapping_is_located_at_the_missing_target() {
    let source = "structure S { port a : out T port b : in T connect a -> b { shaft -> } }";
    let errors = parse_errors(source);
    let error = only_error_starting_with(&errors, "invalid connect: ");
    // The mapping has a "from" but no "to": the fault is a MISSING identifier after the `->`.
    let missing_target = source.find("shaft ->").unwrap() + "shaft ->".len();
    assert_located(error, source, missing_target, "1:69");
    assert_eq!(
        error.message,
        "invalid connect: connect a -> b { shaft -> }"
    );
}
