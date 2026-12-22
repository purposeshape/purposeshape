//! The plans that share the corpus (docs/prds/instances-on-the-core.md,
//! docs/prds/solve-on-the-core.md and docs/prds/geometry-on-the-core.md),
//! each of which owns some of its words and disputes.

use std::fmt;

use serde::Deserialize;

/// A plan sharing the corpus, spelled as its PRD's file stem. A row naming
/// any other plan fails to load, naming the plans accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub enum Plan {
    Instance,
    Solve,
    Geometry,
}

impl Plan {
    pub const ALL: &'static [Plan] = &[Plan::Instance, Plan::Solve, Plan::Geometry];

    pub fn name(self) -> &'static str {
        match self {
            Plan::Instance => "instances-on-the-core",
            Plan::Solve => "solve-on-the-core",
            Plan::Geometry => "geometry-on-the-core",
        }
    }
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl TryFrom<String> for Plan {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Plan::ALL
            .iter()
            .copied()
            .find(|plan| plan.name() == text)
            .ok_or_else(|| {
                let names: Vec<&str> = Plan::ALL.iter().map(|plan| plan.name()).collect();
                format!(
                    "unknown plan `{text}`, expected one of `{}`",
                    names.join("`, `")
                )
            })
    }
}

#[test]
fn each_plan_round_trips_through_its_name_and_an_unknown_name_is_refused_naming_every_plan() {
    for &plan in Plan::ALL {
        assert_eq!(plan.to_string(), plan.name());
        assert_eq!(Plan::try_from(plan.name().to_string()), Ok(plan));
    }

    let refusal = Plan::try_from("geometry".to_string()).unwrap_err();
    assert!(
        refusal.contains("`geometry`")
            && Plan::ALL
                .iter()
                .all(|plan| refusal.contains(&format!("`{plan}`"))),
        "an unknown plan is refused naming it and every plan sharing the corpus, got: {refusal}"
    );
}

#[test]
fn the_geometry_plan_is_named_by_its_prd_stem_and_shares_the_corpus() {
    assert_eq!(
        Plan::try_from("geometry-on-the-core".to_string()),
        Ok(Plan::Geometry)
    );
    assert!(Plan::ALL.contains(&Plan::Geometry));
}
