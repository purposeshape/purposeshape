//! The source-shape vocabulary the structural detectors share: which `cfg`
//! attributes gate test-only code ([`CfgGate`], read through a named
//! [`TestRegionPolicy`]).
//!
//! Each detector names the policy it reads with rather than carrying a private
//! copy of the recogniser, so the one axis that genuinely varies between them,
//! which attribute shapes count as test-only, is a const each detector picks,
//! and every other rule is shared.
//!
//! Imports only the two leaf modules `scan_util` and `comment_lex`, so every
//! detector can import it without forming a module cycle.

/// What a line's leading `cfg` attribute says about the test build.
///
/// Produced by [`CfgGate::classify`]; consumed through a [`TestRegionPolicy`],
/// never by matching on a substring of the attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgGate {
    /// The predicate negates something (`not(` anywhere in it): the gated item
    /// can be compiled into a production build.
    NotTest,
    /// Exactly the bare `test` predicate.
    Test,
    /// `any(..)` holding a bare `test` predicate.
    AnyWithTest,
    /// `all(..)` holding a bare `test` predicate.
    AllWithTest,
    /// No bare `test` predicate, but a `feature = "test…"` one.
    TestFeature,
    /// Any other attribute, and any line that does not open with a `cfg`
    /// attribute.
    Other,
}

impl CfgGate {
    /// Classify the LEADING attribute of `line` (leading whitespace is
    /// ignored): `#[cfg(P)]` or `#![cfg(P)]`, whitespace-insensitive inside
    /// `P`. Text after the attribute is ignored, so `#[cfg(test)] fn f() {}`
    /// classifies as [`CfgGate::Test`]. An attribute the line does not close is
    /// [`CfgGate::Other`].
    ///
    /// The verdicts are checked in variant order, so a negation wins over
    /// everything else and a bare `test` wins over a test-named feature.
    pub fn classify(line: &str) -> CfgGate {
        let Some(predicate) = cfg_predicate(line.trim_start()) else {
            return CfgGate::Other;
        };
        let p: String = predicate.chars().filter(|c| !c.is_whitespace()).collect();
        let bare_test = has_bare_test_predicate(&p);
        if p.contains("not(") {
            CfgGate::NotTest
        } else if p == "test" {
            CfgGate::Test
        } else if bare_test && p.starts_with("any(") {
            CfgGate::AnyWithTest
        } else if bare_test && p.starts_with("all(") {
            CfgGate::AllWithTest
        } else if !bare_test && p.contains("feature=\"test") {
            CfgGate::TestFeature
        } else {
            CfgGate::Other
        }
    }
}

/// The predicate text `P` of a leading `#[cfg(P)]` / `#![cfg(P)]`, or `None`
/// when `trimmed` does not open with one the line closes. Parentheses inside a
/// quoted feature name do not count towards the balance.
fn cfg_predicate(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("#[cfg(")
        .or_else(|| trimmed.strip_prefix("#![cfg("))?;
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'(' => depth += 1,
            b')' if depth == 0 => {
                return rest[i + 1..].trim_start().starts_with(']').then(|| &rest[..i]);
            }
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `true` when `predicate` contains the `test` cfg predicate as a whole token.
///
/// The neighbour test is what separates the bare predicate in
/// `any(test, feature = "test-support")` from the `test` inside the feature
/// NAME beside it: matching the substring alone would treat every
/// `feature = "test-*"` gate as test-only.
fn has_bare_test_predicate(predicate: &str) -> bool {
    let bytes = predicate.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = predicate[from..].find("test") {
        let at = from + rel;
        let end = at + "test".len();
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let after = bytes.get(end).copied();
        if !is_predicate_glue(before) && !is_predicate_glue(after) {
            return true;
        }
        from = end;
    }
    false
}

/// Bytes that make an adjacent `test` part of a LARGER token: an identifier
/// character, a `-` (`feature = "test-support"`) or a quote (`feature = "test"`,
/// a feature name rather than the cfg predicate).
fn is_predicate_glue(b: Option<u8>) -> bool {
    matches!(b, Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'"')
}

/// Which [`CfgGate`] verdicts a detector treats as gating test-only code.
///
/// Every policy rejects [`CfgGate::NotTest`]: a negated predicate describes
/// the production build, and reading its body as test code would blind a
/// detector to exactly the code it governs. The rejection is of the whole
/// `not(`-bearing family, not only `not(test)`: a body reachable when `test`
/// is off (`any(test, not(feature = "x"))`, `not(feature = "test-fixtures")`)
/// is a production body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestRegionPolicy {
    admitted: &'static [CfgGate],
}

impl TestRegionPolicy {
    /// `true` when `gate` marks test-only code under this policy.
    pub fn admits(self, gate: CfgGate) -> bool {
        self.admitted.contains(&gate)
    }
}

/// Only the bare `test` predicate gates test code. Used by PDOCCOVER and by
/// jcodemunch's declaration suppression.
///
/// PDOCCOVER is deliberately narrow: a broader match would blank a production
/// `*_NAMES` registry that sits behind an ordinary feature gate. For
/// jcodemunch's suppression this is exactly the set its `cfg(test)` substring
/// test matched on every live attribute line, so adopting it changes no
/// output, while a broader policy would newly suppress symbols under
/// `any(test, feature = …)` gates with no finding behind the change.
pub const TEST_ONLY_STRICT: TestRegionPolicy = TestRegionPolicy {
    admitted: &[CfgGate::Test],
};

/// The bare `test` predicate, or `any(..)` holding one. Used by PDIAG, whose
/// skip removes diagnostic sites from the codes-mandatory census, so
/// UNDER-skipping is the safe direction: an unskipped site is merely counted
/// into the baseline.
///
/// - `all(test, …)` is excluded. Zero such blocks in the tree contain a
///   `Diagnostic::{error,warning}` constructor, so admitting it would buy
///   nothing.
/// - `feature = "test…"` is excluded: a feature-gated body can be present in a
///   production build. The tree carries 44 `#[cfg(feature = "test-fixtures")]`
///   gates (measured 2026-12-13; PDIAG's own doc had said 38).
pub const TEST_OR_ANY_TEST: TestRegionPolicy = TestRegionPolicy {
    admitted: &[CfgGate::Test, CfgGate::AnyWithTest],
};

/// Every unnegated shape that names `test`: the bare predicate, `any(..)` or
/// `all(..)` holding it, and a `feature = "test…"` gate. Used by P2, which
/// suppresses stub markers in test scaffolding; there a test-feature gate
/// marks fixture code, and a missed production stub is what the negation
/// rejection guards against.
pub const TEST_OR_TEST_FEATURE: TestRegionPolicy = TestRegionPolicy {
    admitted: &[
        CfgGate::Test,
        CfgGate::AnyWithTest,
        CfgGate::AllWithTest,
        CfgGate::TestFeature,
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    /// B9's shared attribute corpus, one row per shape, with the verdict
    /// [`CfgGate::classify`] owes it.
    const ATTRIBUTE_CORPUS: &[(&str, CfgGate)] = &[
        ("#[cfg(test)]", CfgGate::Test),
        ("#![cfg(test)]", CfgGate::Test),
        ("#[cfg( test )]", CfgGate::Test),
        ("#[cfg(any(test, feature = \"test-support\"))]", CfgGate::AnyWithTest),
        ("#[cfg(any(debug_assertions, test))]", CfgGate::AnyWithTest),
        ("#[cfg(all(test, unix))]", CfgGate::AllWithTest),
        ("#[cfg(feature = \"test-fixtures\")]", CfgGate::TestFeature),
        ("#[cfg(feature=\"testing\")]", CfgGate::TestFeature),
        ("#[cfg(not(test))]", CfgGate::NotTest),
        ("#[cfg(not(feature = \"test-fixtures\"))]", CfgGate::NotTest),
        ("#[cfg(any(not(test), feature = \"x\"))]", CfgGate::NotTest),
        (
            "#[cfg(not(any(test, feature = \"test-instrumentation\")))]",
            CfgGate::NotTest,
        ),
        ("#[cfg(feature = \"fastest\")]", CfgGate::Other),
        ("#[cfg_attr(test, allow(x))]", CfgGate::Other),
        ("#[allow(dead_code)]", CfgGate::Other),
        ("#[cfg(test)] fn f() {}", CfgGate::Test),
        ("let gated = cfg!(test);", CfgGate::Other),
    ];

    /// Assert `policy` admits exactly the corpus rows listed in `admitted`,
    /// so every row carries a verdict and a listed row the corpus lacks is
    /// caught too.
    fn assert_verdicts(policy: TestRegionPolicy, admitted: &[&str]) {
        for line in admitted {
            assert!(
                ATTRIBUTE_CORPUS.iter().any(|(row, _)| row == line),
                "{line:?} is not a corpus row"
            );
        }
        for (line, _) in ATTRIBUTE_CORPUS {
            assert_eq!(
                policy.admits(CfgGate::classify(line)),
                admitted.contains(line),
                "{policy:?} verdict on {line:?}"
            );
        }
    }

    #[test]
    fn classify_gives_each_corpus_row_its_verdict() {
        for (line, gate) in ATTRIBUTE_CORPUS {
            assert_eq!(CfgGate::classify(line), *gate, "{line:?}");
        }
    }

    #[test]
    fn test_only_strict_admits_only_the_bare_test_predicate() {
        assert_verdicts(
            TEST_ONLY_STRICT,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }

    #[test]
    fn test_or_any_test_admits_an_any_with_a_bare_test_too() {
        assert_verdicts(
            TEST_OR_ANY_TEST,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(any(test, feature = \"test-support\"))]",
                "#[cfg(any(debug_assertions, test))]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }

    #[test]
    fn test_or_test_feature_admits_every_unnegated_test_shape() {
        assert_verdicts(
            TEST_OR_TEST_FEATURE,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(any(test, feature = \"test-support\"))]",
                "#[cfg(any(debug_assertions, test))]",
                "#[cfg(all(test, unix))]",
                "#[cfg(feature = \"test-fixtures\")]",
                "#[cfg(feature=\"testing\")]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }
}
