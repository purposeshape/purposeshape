//! The source-shape recognisers the structural detectors share.

/// What a line's leading `cfg` attribute says about the test build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgGate {
    NotTest,
    Test,
    AnyWithTest,
    AllWithTest,
    TestFeature,
    Other,
}

impl CfgGate {
    /// Classify the leading attribute of `line`.
    pub fn classify(_line: &str) -> CfgGate {
        CfgGate::Other
    }
}

/// Which [`CfgGate`] verdicts a detector treats as test-only code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestRegionPolicy {
    admitted: &'static [CfgGate],
}

impl TestRegionPolicy {
    /// `true` when `gate` marks test-only code under this policy.
    pub fn admits(self, gate: CfgGate) -> bool {
        let _ = (self.admitted, gate);
        false
    }
}

pub const TEST_ONLY_STRICT: TestRegionPolicy = TestRegionPolicy { admitted: &[] };

pub const TEST_OR_ANY_TEST: TestRegionPolicy = TestRegionPolicy { admitted: &[] };

pub const TEST_OR_TEST_FEATURE: TestRegionPolicy = TestRegionPolicy { admitted: &[] };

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
