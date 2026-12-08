//! The models measured: N instances of one definition `Part`, made as
//! subs, as a collection's elements, or as values.

use reify_core::InstancePath;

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
    /// summary when the model is demanded one path after another.
    pub fn one_after_another(self, n: usize) -> Vec<InstancePath> {
        let texts: Vec<String> = match self {
            Model::IdenticalSubs => (0..n).map(|i| format!("Asm.p{i}/summary")).collect(),
            Model::Collection => (0..n).map(|i| format!("Asm.xs[{i}]/summary")).collect(),
            Model::MadeValues => (0..n)
                .flat_map(|i| [format!("Asm.a{i}"), format!("Asm.v{i}/made[0]/summary")])
                .collect(),
        };
        texts.iter().map(|text| path(text)).collect()
    }
}

pub fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}
