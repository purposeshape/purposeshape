//! The models measured: N instances of one definition `Part`, made as
//! subs, as a collection's elements, or as values.

use reify_core::InstancePath;
use reify_eval_instances::{DemandError, HostAnswer};

const PART: &str =
    "structure def Part { param t : Length = 3mm  pub let area = t * t  constraint t > 1mm }\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// `Asm` holds N subs of `Part`, one per line.
    IdenticalSubs,
    /// `Asm` holds a collection of N `Part`s.
    Collection,
    /// `Asm` makes N equal values `Part(t: 3mm)` and reads each one's area.
    MadeValues,
}

impl Model {
    pub fn name(self) -> &'static str {
        match self {
            Model::IdenticalSubs => "identical subs",
            Model::Collection => "collection",
            Model::MadeValues => "made values",
        }
    }

    /// The program of `Part` and an `Asm` holding `n` of it.
    pub fn source(self, n: usize) -> String {
        let asm: String = match self {
            Model::IdenticalSubs => {
                let subs: String = (0..n).map(|i| format!("  sub p{i} : Part\n")).collect();
                format!("structure def Asm {{\n{subs}}}\n")
            }
            Model::Collection => {
                format!("structure def Asm {{ sub xs : List<Part>  constraint xs.count == {n} }}\n")
            }
            Model::MadeValues => {
                let values: String = (0..n)
                    .map(|i| format!("  let v{i} = Part(t: 3mm)\n  let a{i} = v{i}.area\n"))
                    .collect();
                format!("structure def Asm {{\n{values}}}\n")
            }
        };
        format!("{PART}{asm}")
    }

    /// The paths asked, each in a request of its own, before the root's
    /// summary when the model is demanded one path after another, and what
    /// each answers.
    pub fn one_after_another(self, n: usize) -> Vec<(InstancePath, Expected)> {
        let asks: Vec<(String, Expected)> = match self {
            Model::IdenticalSubs => (0..n)
                .map(|i| (format!("Asm.p{i}/summary"), Expected::Summary))
                .collect(),
            Model::Collection => (0..n)
                .map(|i| (format!("Asm.xs[{i}]/summary"), Expected::Summary))
                .collect(),
            Model::MadeValues => (0..n)
                .flat_map(|i| {
                    [
                        (format!("Asm.a{i}"), Expected::Value),
                        (format!("Asm.v{i}/made[0]/summary"), Expected::Summary),
                    ]
                })
                .collect(),
        };
        asks.iter()
            .map(|(text, expected)| (path(text), *expected))
            .collect()
    }
}

/// What a path asked one after another answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    /// An instance's summary.
    Summary,
    /// A cell's value.
    Value,
}

impl Expected {
    pub fn met_by(self, answer: &Result<HostAnswer, DemandError>) -> bool {
        matches!(
            (self, answer),
            (Expected::Summary, Ok(HostAnswer::Summary(_)))
                | (Expected::Value, Ok(HostAnswer::Value(_)))
        )
    }
}

pub fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}
