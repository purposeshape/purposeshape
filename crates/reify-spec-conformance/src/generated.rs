#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::fixture::{Driver, ExpectedValue, Fixture, Mode, Query, Regime, Tier};
    use crate::layout::{FIXTURES_DIR, section_of};
    use std::collections::BTreeSet;

    /// Every anchor a generated case may cite: the §9.2 paragraphs whose
    /// tables the generator enumerates.
    const GENERATED_ANCHORS: &[&str] = &[
        "sc-dc50ac",
        "sc-da4bd2",
        "sc-f3d1cd",
        "sc-4b453f",
        "sc-b99f58",
        "sc-7d950c",
        "sc-29c0df",
    ];

    fn index() -> AnchorIndex {
        let spec: String = GENERATED_ANCHORS
            .iter()
            .map(|id| format!("<!-- sc-anchor: {id} -->\nP.\n"))
            .collect();
        AnchorIndex::in_memory(&spec, "").expect("synthetic anchors")
    }

    fn case(id: &str) -> GeneratedCase {
        cases()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("no generated case {id}"))
    }

    #[test]
    fn kleene_is_min_and_max_over_false_undef_true() {
        use K3::{F, T, U};
        assert_eq!(K3::ALL, &[F, U, T], "the order is F < U < T");
        for &a in K3::ALL {
            assert_eq!(K3::not(K3::not(a)), a, "not is a reflection");
            for &b in K3::ALL {
                assert_eq!(K3::and(a, b), a.min(b), "and({a:?}, {b:?})");
                assert_eq!(K3::or(a, b), a.max(b), "or({a:?}, {b:?})");
                assert_eq!(K3::implies(a, b), K3::or(K3::not(a), b));
            }
        }
        assert_eq!((K3::not(T), K3::not(U), K3::not(F)), (F, U, T));
    }

    /// The spec's normative §9.2.3 rows the definition must reproduce.
    #[test]
    fn kleene_agrees_with_the_spec_table_rows() {
        use K3::{F, T, U};
        assert_eq!(K3::and(F, U), F);
        assert_eq!(K3::or(T, U), T);
        assert_eq!(K3::implies(F, U), T);
        assert_eq!(K3::implies(U, T), T);
        assert_eq!(K3::implies(T, U), U);
        assert_eq!(K3::not(U), U);
    }

    #[test]
    fn the_kleene_cases_expect_what_the_definition_gives() {
        for (id, expected) in [
            ("and_t_u", ExpectedValue::Undef),
            ("and_f_u", ExpectedValue::False),
            ("and_u_f", ExpectedValue::False),
            ("or_t_u", ExpectedValue::True),
            ("or_u_f", ExpectedValue::Undef),
            ("implies_f_u", ExpectedValue::True),
            ("implies_u_t", ExpectedValue::True),
            ("implies_t_u", ExpectedValue::Undef),
            ("implies_t_f", ExpectedValue::False),
            ("not_u", ExpectedValue::Undef),
            ("not_t", ExpectedValue::False),
        ] {
            assert_eq!(case(id).expected, expected, "{id}");
        }
    }

    #[test]
    fn each_family_has_its_case_count_and_every_id_is_unique() {
        let all = cases();
        let count = |family: Family| all.iter().filter(|c| c.family == family).count();
        assert_eq!(count(Family::And), 9);
        assert_eq!(count(Family::Or), 9);
        assert_eq!(count(Family::Implies), 9);
        assert_eq!(count(Family::Not), 3);
        // Six operators x three undef positions, plus the chained comparison.
        assert_eq!(count(Family::Comparison), 19);
        // Six operators x three undef positions, plus unary minus.
        assert_eq!(count(Family::Arithmetic), 19);
        // The three condition states, plus the branch-equivalence case.
        assert_eq!(count(Family::Conditional), 4);
        assert_eq!(all.len(), 9 + 9 + 9 + 3 + 19 + 19 + 4);
        let ids: BTreeSet<&str> = all.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "case ids are unique");
    }

    #[test]
    fn the_strict_families_expect_undef_and_the_conditional_follows_its_condition() {
        for c in cases()
            .iter()
            .filter(|c| matches!(c.family, Family::Comparison | Family::Arithmetic))
        {
            assert_eq!(c.expected, ExpectedValue::Undef, "{}", c.id);
        }
        assert_eq!(case("cmp_chained").expected, ExpectedValue::Undef);
        assert_eq!(case("cond_true").expected, ExpectedValue::True);
        assert_eq!(case("cond_false").expected, ExpectedValue::True);
        assert_eq!(case("cond_undef").expected, ExpectedValue::Undef);
        assert_eq!(
            case("cond_undef_same_branches").expected,
            ExpectedValue::Undef
        );
    }

    #[test]
    fn anchors_follow_the_families() {
        for c in cases() {
            let expected: Vec<&str> = match c.family {
                Family::And | Family::Or if c.one_undef_operand() => {
                    vec!["sc-4b453f", "sc-b99f58"]
                }
                Family::And | Family::Or | Family::Implies | Family::Not => vec!["sc-4b453f"],
                Family::Comparison => vec!["sc-f3d1cd"],
                Family::Arithmetic => vec!["sc-dc50ac", "sc-da4bd2"],
                Family::Conditional if c.id == "cond_undef_same_branches" => {
                    vec!["sc-7d950c", "sc-29c0df"]
                }
                Family::Conditional => vec!["sc-7d950c"],
            };
            assert_eq!(c.anchors, expected, "{}", c.id);
        }
        assert!(case("and_t_u").one_undef_operand());
        assert!(!case("and_u_u").one_undef_operand());
        assert!(!case("and_t_f").one_undef_operand());
    }

    #[test]
    fn every_rendered_fixture_parses_as_a_fast_eval_closed_form_value_fixture() {
        let index = index();
        for c in cases() {
            let path = c.rel_path();
            assert_eq!(path, format!("{FIXTURES_DIR}/9.2/gen_{}.ri", c.id));
            assert_eq!(section_of(&path), Some("9.2"), "flat in the section dir");
            assert_eq!(c.stem(), format!("gen_{}", c.id));
            let text = c.render();
            assert!(
                text.starts_with(GENERATED_MARKER),
                "{path}: the first line says the file is generated"
            );
            assert!(
                text.lines().any(|l| l == format!("module {}", c.stem())),
                "{path}: the module line names the file stem\n{text}"
            );
            let f = Fixture::from_source(&path, &text, &index)
                .unwrap_or_else(|e| panic!("{path} does not parse: {e:#?}\n{text}"));
            assert_eq!(
                (f.tier, f.driver, f.mode, f.regime),
                (
                    Tier::Fast,
                    Driver::Eval,
                    Mode::Value,
                    Some(Regime::ClosedForm)
                ),
                "{path}"
            );
            assert_eq!(f.anchors, c.anchors, "{path}");
            assert_eq!(
                f.query,
                Some(Query {
                    name: "r".into(),
                    expected: c.expected,
                }),
                "{path}"
            );
            assert_eq!(f.deferred, None, "{path}: a generated case is judged");
        }
    }

    #[test]
    fn rendering_is_deterministic() {
        let a: Vec<String> = cases().iter().map(GeneratedCase::render).collect();
        let b: Vec<String> = cases().iter().map(GeneratedCase::render).collect();
        assert_eq!(a, b);
    }
}
