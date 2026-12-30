//! A family of cases: one small design, the paths asked, and every way to
//! ask for them.

use std::fmt;

use reify_eval_core::{Input, InputKey, Path, StepKey};

use crate::every_order;

pub struct Family {
    pub name: &'static str,
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Path>,
    /// Those of `asked` that answer "cycle": each on a ring of waits, or
    /// below a node on one.
    pub on_a_ring: Vec<Path>,
    pub sections: Sections,
}

/// Whether a family's nodes run sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sections {
    None,
    /// On both resources of held_sections.rs, at one time in some order.
    OnTwoResources,
}

impl Family {
    /// The asked paths at `places`, by name.
    pub fn shown(&self, places: &[usize]) -> String {
        let named: Vec<_> = places.iter().map(|at| shown(&self.asked[*at])).collect();
        named.join(", ")
    }

    /// The family, asked for those of its paths at `places` alone.
    pub fn asking(mut self, places: &[usize]) -> Self {
        self.asked = places.iter().map(|at| self.asked[*at].clone()).collect();
        self.on_a_ring.retain(|path| self.asked.contains(path));
        self
    }

    /// Every way to ask for every path of the family. One request asks for
    /// its paths in no order: a demand sorts them.
    pub fn cases(&self) -> Vec<Case> {
        let together = Case {
            entry: Entry::Together,
            order: (0..self.asked.len()).collect(),
        };
        let one_by_one = [Entry::Apart, Entry::InTurn].into_iter().flat_map(|entry| {
            let orders = every_order::orders(self.asked.len()).into_iter();
            orders.map(move |order| Case { entry, order })
        });
        [together].into_iter().chain(one_by_one).collect()
    }
}

/// How a host asks for several paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// One request for them all.
    Together,
    /// One request for each, every one opened before any turn.
    Apart,
    /// One request for each, run to rest before the next is opened, and
    /// left live.
    InTurn,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Entry::Together => "in one request",
            Entry::Apart => "each in a request of its own, all opened before any turn",
            Entry::InTurn => "each in a request of its own, run to rest before the next is opened",
        })
    }
}

/// One way to ask: how, and the places in `Family::asked` in the order
/// they are asked for.
pub struct Case {
    pub entry: Entry,
    pub order: Vec<usize>,
}

/// `path` as its root and steps, each by its name, joined by "/".
pub fn shown(path: &Path) -> String {
    let steps = path.steps().iter().map(|step| match step.key() {
        StepKey::Name(name) => name.to_string(),
        other => format!("{other:?}"),
    });
    let root = path.root_name().name().to_owned();
    [root]
        .into_iter()
        .chain(steps)
        .collect::<Vec<_>>()
        .join("/")
}
