#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::error::{AnchorProblem, HarnessError};
    use reify_core::{DiagnosticCode, Severity};

    const FILE: &str = "crates/reify-spec-conformance/fixtures/9.2/probe.ri";

    fn index() -> AnchorIndex {
        AnchorIndex::from_texts(
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
            "sc-0dead0 2026-08-27 retired for the test\n",
        )
        .expect("synthetic anchor texts")
    }

    /// A valid accept-mode header plus `extra` header lines and `body`.
    fn accept_with(extra: &str, body: &str) -> String {
        format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n{extra}\nlet x = 1\n{body}"
        )
    }

    fn errors_of(text: &str) -> Vec<HarnessError> {
        let errs = Fixture::from_source(FILE, text, &index()).expect_err("expected errors");
        for e in &errs {
            assert!(e.to_string().contains(FILE), "Display must name the fixture: {e}");
        }
        errs
    }

    fn only_error(text: &str) -> HarnessError {
        let errs = errors_of(text);
        assert_eq!(errs.len(), 1, "expected one error for {text:?}, got {errs:#?}");
        errs.into_iter().next().unwrap()
    }

    fn assert_shape(text: &str, rule_id: &str) {
        match only_error(text) {
            HarnessError::ShapeViolation { rule, .. } => {
                assert!(rule.starts_with(rule_id), "expected rule {rule_id}, got {rule}");
            }
            other => panic!("expected ShapeViolation {rule_id}, got {other:?}"),
        }
    }

    fn assert_malformed(text: &str, key: &str) {
        match only_error(text) {
            HarnessError::MalformedDirective { why, .. } => {
                assert!(why.contains(key), "why must name `{key}`: {why}");
            }
            other => panic!("{text:?}: expected MalformedDirective, got {other:?}"),
        }
    }

    #[test]
    fn unknown_key_is_rejected_by_name() {
        match only_error(&accept_with("//@ colour: blue", "")) {
            HarnessError::UnknownDirective { key, .. } => assert_eq!(key, "colour"),
            other => panic!("expected UnknownDirective, got {other:?}"),
        }
        let e = only_error(&accept_with("//@ colour: blue", ""));
        assert!(e.to_string().contains("unknown directive"), "{e}");
        assert!(e.to_string().contains("colour"), "{e}");
    }

    #[test]
    fn non_repeatable_key_twice_is_a_duplicate() {
        match only_error(&accept_with("//@ tier: cli", "")) {
            HarnessError::DuplicateDirective { key, line, .. } => {
                assert_eq!((key.as_str(), line), ("tier", 5));
            }
            other => panic!("expected DuplicateDirective, got {other:?}"),
        }
    }

    #[test]
    fn each_required_key_missing_is_reported() {
        let full = [
            "//@ anchors: sc-f3d1cd",
            "//@ tier: fast",
            "//@ driver: check",
            "//@ mode: accept",
        ];
        for (skip, key) in ["anchors", "tier", "driver", "mode"].iter().enumerate() {
            let header: Vec<&str> = full
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, l)| *l)
                .collect();
            let text = format!("{}\nlet x = 1\n", header.join("\n"));
            match only_error(&text) {
                HarnessError::MissingDirective { key: k, .. } => assert_eq!(k, *key),
                other => panic!("expected MissingDirective {key}, got {other:?}"),
            }
        }
    }

    #[test]
    fn closed_set_values_outside_the_set_are_malformed() {
        let base = |key: &str, value: &str| {
            let mut lines = vec![
                ("anchors", "sc-f3d1cd".to_string()),
                ("tier", "fast".to_string()),
                ("driver", "check".to_string()),
                ("mode", "accept".to_string()),
            ];
            match lines.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value.to_string(),
                None => lines.push((
                    match key {
                        "phase" => "phase",
                        _ => "regime",
                    },
                    value.to_string(),
                )),
            }
            let header: Vec<String> =
                lines.iter().map(|(k, v)| format!("//@ {k}: {v}")).collect();
            format!("{}\nlet x = 1\n", header.join("\n"))
        };
        for (key, bad) in [
            ("tier", "slow"),
            ("driver", "compile"),
            ("mode", "maybe"),
            ("phase", "link"),
            ("regime", "approximate"),
        ] {
            assert_malformed(&base(key, bad), key);
        }
        assert!(Tier::parse("cross-driver").is_some());
        assert_eq!(Tier::ALL.len(), 5);
        assert_eq!(Driver::ALL.len(), 6);
        assert_eq!(Mode::ALL.len(), 5);
        assert_eq!(Phase::ALL.len(), 3);
        assert_eq!(Regime::ALL.len(), 2);
        for t in Tier::ALL {
            assert_eq!(Tier::parse(t.as_str()), Some(*t));
        }
    }

    #[test]
    fn malformed_anchor_lists_are_rejected() {
        for anchors in ["9.2.2", "sc-F3D1CD", "sc-f3d1cd, sc-f3d1cd", ","] {
            let text = format!(
                "//@ anchors: {anchors}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
            );
            assert_malformed(&text, "anchors");
        }
    }

    #[test]
    fn missing_and_tombstoned_anchors_are_unresolved() {
        for (id, kind) in [
            ("sc-abcdef", AnchorProblem::Missing),
            ("sc-0dead0", AnchorProblem::Tombstoned),
        ] {
            let text = format!(
                "//@ anchors: sc-f3d1cd, {id}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
            );
            match only_error(&text) {
                HarnessError::UnresolvedAnchor { anchor, kind: k, .. } => {
                    assert_eq!((anchor.as_str(), k), (id, kind));
                }
                other => panic!("expected UnresolvedAnchor, got {other:?}"),
            }
        }
    }

    #[test]
    fn unknown_mnemonics_are_rejected_through_the_bridge() {
        let reject = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: reject\n//@ phase: check\n";
        let text = format!("{reject}//@ code: E_NO_SUCH_MNEMONIC\nlet x = 1\n");
        match only_error(&text) {
            HarnessError::UnknownMnemonic { mnemonic, line, .. } => {
                assert_eq!((mnemonic.as_str(), line), ("E_NO_SUCH_MNEMONIC", 6));
            }
            other => panic!("expected UnknownMnemonic, got {other:?}"),
        }
        let text = format!("{reject}let x = 1 //~ ERROR E_NO_SUCH_MNEMONIC\n");
        match only_error(&text) {
            HarnessError::UnknownMnemonic { mnemonic, line, .. } => {
                assert_eq!((mnemonic.as_str(), line), ("E_NO_SUCH_MNEMONIC", 6));
            }
            other => panic!("expected UnknownMnemonic, got {other:?}"),
        }
    }

    const REJECT_HEAD: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: reject\n";
    const VALUE_HEAD: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: eval\n//@ mode: value\n";

    #[test]
    fn shape_rules_are_enforced_by_name() {
        assert_shape(
            &format!("{REJECT_HEAD}//@ code: E_FALLBACK_TYPE\nlet x = 1\n"),
            "reject-needs-phase",
        );
        assert_shape(
            &format!("{REJECT_HEAD}//@ phase: check\nlet x = 1\n"),
            "reject-needs-expectation",
        );
        assert_shape(&accept_with("//@ code: E_FALLBACK_TYPE", ""), "code-only-on-reject");
        assert_shape(
            &format!("{VALUE_HEAD}//@ query: x == 5mm\nlet x = 5mm\n"),
            "value-needs-regime",
        );
        assert_shape(
            &format!("{VALUE_HEAD}//@ regime: closed-form\nlet x = 5mm\n"),
            "value-needs-query",
        );
        assert_shape(
            &format!("{VALUE_HEAD}//@ regime: iterative\n//@ query: x == 5mm\nlet x = 5mm\n"),
            "iterative-needs-tolerance",
        );
        assert_shape(
            &accept_with("//@ tolerance: 1e-6 mm", ""),
            "tolerance-needs-query",
        );
        assert_shape(&accept_with("//@ query: x == 1", ""), "query-only-on-value");
    }

    #[test]
    fn malformed_values_are_rejected() {
        let value = |extra: &str| {
            format!("{VALUE_HEAD}//@ regime: iterative\n//@ query: x == 5mm\n{extra}\nlet x = 5mm\n")
        };
        assert_malformed(&value("//@ tolerance: 0.001"), "tolerance");
        assert_malformed(&value("//@ tolerance: 1e-6 furlongs_per_fortnight"), "tolerance");
        assert_malformed(&value("//@ tolerance: -1 mm"), "tolerance");
        assert_malformed(
            &format!("{VALUE_HEAD}//@ regime: closed-form\n//@ query: x is 5mm\nlet x = 5mm\n"),
            "query",
        );
        assert_malformed(&accept_with("//@ deferred: task 6908 pending", ""), "deferred");
        assert_malformed(&accept_with("//@ deferred: #69a8 pending", ""), "deferred");
        assert_malformed(&accept_with("//@ feature: Units, units", ""), "feature");
        assert_malformed(&accept_with("//@ annex: tessellation,,ulp", ""), "annex");
    }

    #[test]
    fn a_valid_reject_fixture_resolves_codes_and_annotations() {
        let text = format!(
            "{REJECT_HEAD}//@ phase: check\n//@ code: E_FALLBACK_TYPE\n\nlet a = 1\nlet b = g(a) //~ ERROR E_GEOMETRY_UNBOUNDED\n//~ WARN W_SHADOW\n"
        );
        let f = Fixture::from_source(FILE, &text, &index()).expect("valid reject fixture");
        assert_eq!(f.path, FILE);
        assert_eq!(f.anchors, vec!["sc-f3d1cd".to_string()]);
        assert_eq!((f.tier, f.driver, f.mode), (Tier::Fast, Driver::Check, Mode::Reject));
        assert_eq!(f.phase, Some(Phase::Check));
        assert_eq!(f.codes, vec![DiagnosticCode::FallbackType]);
        assert_eq!(
            f.annotations,
            vec![
                Annotation {
                    severity: Severity::Error,
                    code: DiagnosticCode::GeometryUnbounded,
                    bound_line: 8,
                },
                Annotation {
                    severity: Severity::Warning,
                    code: DiagnosticCode::Shadowing,
                    bound_line: 8,
                },
            ]
        );
    }

    #[test]
    fn a_valid_iterative_value_fixture_parses() {
        let text = format!(
            "{VALUE_HEAD}//@ regime: iterative\n//@ query: x == 5mm\n//@ tolerance: 1e-6 mm\n//@ feature: units, solver-fixpoint\n//@ deferred: #6909 value-mode driver\nlet x = 5mm\n"
        );
        let f = Fixture::from_source(FILE, &text, &index()).expect("valid value fixture");
        assert_eq!(f.regime, Some(Regime::Iterative));
        assert_eq!(
            f.query,
            Some(Query { name: "x".into(), expected_text: "5mm".into() })
        );
        let tol = f.tolerance.expect("tolerance");
        assert_eq!((tol.value, tol.unit.as_str()), (1e-6, "mm"));
        assert_eq!(f.features, vec!["units".to_string(), "solver-fixpoint".to_string()]);
        assert_eq!(
            f.deferred,
            Some(Deferred { task: 6909, reason: "value-mode driver".into() })
        );
    }

    #[test]
    fn independent_errors_are_all_reported() {
        let text = "//@ anchors: sc-abcdef\n//@ colour: blue\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n";
        let errs = errors_of(text);
        assert_eq!(errs.len(), 2, "{errs:#?}");
        assert!(errs.iter().any(|e| matches!(e, HarnessError::UnknownDirective { .. })));
        assert!(errs.iter().any(|e| matches!(e, HarnessError::UnresolvedAnchor { .. })));
    }

    #[test]
    fn line_grammar_errors_surface_through_the_fixture() {
        let errs = errors_of(&accept_with("", "//@ tier: cli\n"));
        assert!(
            errs.iter().any(|e| matches!(e, HarnessError::MisplacedDirective { .. })),
            "{errs:#?}"
        );
    }

    #[test]
    fn keys_table_is_the_vocabulary() {
        let names: Vec<&str> = KEYS.iter().map(|k| k.name).collect();
        assert_eq!(
            names,
            vec![
                "anchors", "tier", "driver", "mode", "phase", "code", "query", "tolerance",
                "regime", "feature", "deferred", "annex",
            ]
        );
        let required: Vec<&str> = KEYS.iter().filter(|k| k.required).map(|k| k.name).collect();
        assert_eq!(required, vec!["anchors", "tier", "driver", "mode"]);
    }
}
