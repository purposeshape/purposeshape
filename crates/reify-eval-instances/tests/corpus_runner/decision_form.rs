//! An unknown's decision and what it carries, as an `[[expect]]` row pins
//! it (docs/prds/solve-on-the-core.md sections 5.8 and 5.11).

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::Decision;

    #[derive(Deserialize)]
    struct Row {
        #[expect(dead_code, reason = "only whether the decision reads is asserted")]
        decision: Decision,
    }

    fn read(decision: &str) -> Result<(), String> {
        toml::from_str::<Row>(&format!("decision = {decision}"))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn refused(case: &str, decision: &str, named: &str) {
        match read(decision) {
            Ok(()) => panic!("{case}: `{decision}` must be refused"),
            Err(error) => assert!(
                error.contains(named),
                "{case}: the refusal must name {named}, got: {error}"
            ),
        }
    }

    #[test]
    fn a_decided_value_part_is_exactly_one_of_four() {
        for decision in [
            r#"{ word = "decided" }"#,
            r#"{ word = "decided", value = "3 mm" }"#,
            r#"{ word = "decided", one_of = ["1", "2"] }"#,
            r#"{ word = "decided", range = { above = "1 mm" } }"#,
            r#"{ word = "decided", near = { value = "3.06", within = "0.000001" } }"#,
        ] {
            if let Err(error) = read(decision) {
                panic!("`{decision}` must read: {error}");
            }
        }
        refused(
            "two value parts",
            r#"{ word = "decided", value = "3 mm", near = { value = "3 mm", within = "1 mm" } }"#,
            "`value`, `near`",
        );
        refused(
            "a value part beside a word that is not decided",
            r#"{ word = "none-found", value = "3 mm" }"#,
            "`value`",
        );
    }

    #[test]
    fn a_range_holds_at_least_one_bound_and_one_per_side() {
        refused(
            "a range with no bound",
            r#"{ word = "decided", range = {} }"#,
            "no bound",
        );
        refused(
            "two lower bounds",
            r#"{ word = "decided", range = { above = "1 mm", at_least = "1 mm" } }"#,
            "`above`, `at_least`",
        );
        refused(
            "two upper bounds",
            r#"{ word = "decided", range = { below = "2 mm", at_most = "2 mm" } }"#,
            "`below`, `at_most`",
        );
        if let Err(error) =
            read(r#"{ word = "decided", range = { above = "1 mm", at_most = "1.001 mm" } }"#)
        {
            panic!("a range with one bound each side must read: {error}");
        }
    }
}
