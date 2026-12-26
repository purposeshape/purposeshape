//! Scenario V5 (docs/prds/solve-on-the-core.md section 10): a limit is a
//! setting. Each setting of section 5.10, lowered on an entry, changes the
//! answer to "none found" naming it, and the answer comes back when it is
//! raised.
//!
//! The scenario is a table, [`V5_CASES`], one case per setting: an entry
//! run with the reference, through the runner's own `[settings]` path
//! (`Solving::of_entry`, `solving::load`), on one host. The setting at the
//! number of combinations the case's search tries gives the decisions; one
//! below gives "none found" naming the setting and that value; no setting
//! gives the decisions again; and the host reports no fault. That shows the
//! solve's body reads the setting and that the setting bounds the answer,
//! both ways, on one host.
//!
//! It does not show that the setting is in the solve's key. The core does
//! not promise that two fresh loads on one host share a stored result, so
//! a solve that read the setting outside its key could answer alike here.
//! That a setting is in the keys of exactly the solves it bounds is held by
//! how reify-eval-solve reads it, as its `setting_inputs.rs` module doc
//! says: one snapshot input per set row, bound in every solve declaration
//! and read by a body only for the rows its search declares, which the
//! core puts in that body's key.
//!
//! Leaf ι (#11845) writes the case of `discrete_combinations`, the
//! reference's own limit. Each search leaf adds the cases of the rows its
//! search reads: κ₂ (#11847), λ (#11848), ξ (#11851) and μ (#11849).

use reify_eval_instances::{DecisionAnswer, HostAnswer, Loaded, ReasonAnswer, Settings, StoppedBy};
use reify_eval_solve::Setting;

use crate::decision_nodes::decision_node;
use crate::expected_value::parse;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::seeded::seeded;
use crate::solving::{Solving, load, solve_host, solve_kinds};
use crate::value_match::value_mismatch;

/// One case of scenario V5: an entry whose answers a setting bounds.
struct V5Case {
    /// The setting the case lowers and raises.
    setting: Setting,
    /// The words the entry needs.
    needs: &'static str,
    /// The entry's source and its root.
    source: &'static str,
    root: &'static str,
    /// The candidate lists, each an unknown's path and its values as
    /// written.
    candidates: &'static [(&'static str, &'static [&'static str])],
    /// Each unknown, and the value it is decided at, as written.
    decided: &'static [(&'static str, &'static str)],
    /// How many combinations the case's search tries.
    tries: u64,
}

const V5_CASES: &[V5Case] = &[V5Case {
    setting: Setting::DiscreteCombinations,
    needs: r#""unknown", "constraint", "reference", "settings""#,
    source: "structure def Asm { let a : Int = auto  let b : Int = auto  \
             constraint a * 10 + b == 25 }\n",
    root: "Asm",
    // Twelve combinations, one fitting: `a` 2 with `b` 5, the eighth.
    candidates: &[
        ("Asm.a", &["1", "2", "3"]),
        ("Asm.b", &["2", "3", "4", "5"]),
    ],
    decided: &[("Asm.a", "2"), ("Asm.b", "5")],
    tries: 12,
}];

impl V5Case {
    /// The case's entry, its `[settings]` setting the case's setting to
    /// `value` where there is one.
    fn entry_text(&self, value: Option<u64>) -> String {
        let settings = value.map_or_else(String::new, |value| {
            format!("\n[settings]\n{} = {value}\n", self.setting.key())
        });
        let candidates: String = self
            .candidates
            .iter()
            .map(|(unknown, values)| {
                let values: Vec<String> =
                    values.iter().map(|value| format!("\"{value}\"")).collect();
                format!(
                    "\n[[candidates.unknown]]\npath = \"{unknown}\"\nvalues = [{}]\n",
                    values.join(", ")
                )
            })
            .collect();
        let rows: String = self
            .decided
            .iter()
            .map(|(unknown, _)| {
                format!("\n[[expect]]\npath = \"{unknown}\"\ndecision = {{ word = \"decided\" }}\n")
            })
            .collect();
        format!(
            "tests = \"seeded\"\nrule = \"seeded\"\nprovenance = \"PRD 10, scenario V5\"\n\
             needs = [{}]\nanswer_basis = \"seeded\"\n{settings}{candidates}{rows}",
            self.needs
        )
    }

    /// Each unknown's decision, asked at its decision node, of the case's
    /// entry loaded on `host` with its setting at `value`, or unset.
    fn decisions(
        &self,
        host: &mut reify_eval_instances::Host,
        value: Option<u64>,
    ) -> Vec<DecisionAnswer> {
        let entry = seeded("seeded-v5", &self.entry_text(value), self.source);
        let solving = Solving::of_entry(&entry)
            .unwrap_or_else(|problem| panic!("V5 `{}`: {problem}", self.setting.key()));
        let loaded: Loaded = load(
            host,
            &compiled(self.source),
            &solve_kinds(),
            &[in_entry(self.root)],
            &Settings::default(),
            &solving,
        );
        self.decided
            .iter()
            .map(|(unknown, _)| {
                let at = decision_node(&path(unknown))
                    .unwrap_or_else(|| panic!("`{unknown}` has a decision node"));
                match host.answer(&loaded, &at) {
                    Ok(HostAnswer::Decision(decision)) => decision,
                    other => panic!(
                        "V5 `{}`: `{at}` answers a decision, got {other:?}",
                        self.setting.key()
                    ),
                }
            })
            .collect()
    }
}

/// V5: each setting, at the number of combinations its case's search tries,
/// gives the decisions; one below, "none found" naming it and that value,
/// whatever fits; unset, the decisions again; and no fault is reported.
#[test]
fn scenario_v5() {
    for case in V5_CASES {
        let key = case.setting.key();
        let mut host = solve_host();

        let at_tries = case.decisions(&mut host, Some(case.tries));
        for ((unknown, written), answer) in case.decided.iter().zip(&at_tries) {
            let DecisionAnswer::Decided { value, .. } = answer else {
                panic!(
                    "V5 `{key}` = {}: `{unknown}` is decided, got {answer:?}",
                    case.tries
                );
            };
            let expected = parse(written).unwrap_or_else(|error| panic!("`{written}`: {error}"));
            if let Some(missed) = value_mismatch(&expected, value) {
                panic!(
                    "V5 `{key}` = {}: `{unknown}` is decided at {written}: {missed}",
                    case.tries
                );
            }
        }

        let below = case.tries - 1;
        for ((unknown, _), answer) in case
            .decided
            .iter()
            .zip(case.decisions(&mut host, Some(below)))
        {
            assert!(
                matches!(
                    &answer,
                    DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
                        stopped_by: StoppedBy::Setting { key: named, value },
                        ..
                    }) if *named == key && *value == below
                ),
                "V5 `{key}` = {below}: `{unknown}` is none found naming `{key}` and {below}, \
                 got {answer:?}"
            );
        }

        assert_eq!(
            case.decisions(&mut host, None),
            at_tries,
            "V5 `{key}` unset: the default bounds no case, so the decisions come back"
        );
        let reports = host.take_reports();
        assert!(
            reports.is_empty(),
            "V5 `{key}`: the host reports {reports:?}"
        );
    }
}
