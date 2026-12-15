use super::*;

/// Contract C-3 of docs/prds/v0_6/result-and-fallback.md: the recovery
/// combinators carry a default-vs-element contract, and `or_else`, `is_some`
/// and `is_none` carry none.
#[test]
fn fallback_combinators_are_exactly_the_c3_recovery_set() {
    for name in ["unwrap_or", "or_default", "fallback", "get_or"] {
        assert!(is_fallback_combinator(name), "{name} is a C-3 recovery combinator");
    }
    for name in ["or_else", "is_some", "is_none"] {
        assert!(!is_fallback_combinator(name), "{name} has no default-vs-element contract");
    }
}
