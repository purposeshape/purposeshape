//! The plans that share the corpus (docs/prds/instances-on-the-core.md and
//! docs/prds/solve-on-the-core.md), each of which owns some of its words
//! and disputes.

use std::fmt;

use serde::Deserialize;

/// A plan sharing the corpus, spelled as its PRD's file stem. A row naming
/// any other plan fails to load, naming the plans accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub enum Plan {
    Instance,
    Solve,
}

impl Plan {
    pub const ALL: &'static [Plan] = &[Plan::Instance, Plan::Solve];

    pub fn name(self) -> &'static str {
        match self {
            Plan::Instance => "instances-on-the-core",
            Plan::Solve => "solve-on-the-core",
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
