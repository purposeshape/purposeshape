//! A family of cases: one small design, the paths asked, and every way to
//! ask for them.

use std::fmt;

use reify_eval_core::{Demand, Input, InputKey, Path, Priority, StepKey};

use super::choices::Offered;
use crate::every_order;

pub struct Family {
    pub name: &'static str,
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Path>,
    /// Those of `asked` that answer "cycle": each on a ring of waits, or
    /// below a node on one.
    pub on_a_ring: Vec<Path>,
    /// Those of `asked` that a failure outside the inputs leaves pending.
    pub pending: Vec<Path>,
    /// Those of `asked` demanded at a higher priority than the others.
    pub urgent: Vec<Path>,
    pub sections: Sections,
    /// What a core before the walked one was asked, where the walked core
    /// is built on the store it left; an empty store where none was.
    pub earlier: Option<Earlier>,
    pub offered: Offered,
}

/// What an earlier core was asked, in one request on a snapshot of its own.
pub struct Earlier {
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Path>,
}

/// Whether a family's nodes run sections, on the resources of
/// held_sections.rs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sections {
    None,
    /// No two resources have a section in flight at one time.
    OneAtATime,
    /// Both resources have, in some order.
    TwoAtOnce,
}

impl Family {
    /// The paths `asked` of a design of `inputs`, each at the lowest
    /// priority on an empty store, where none is on a ring or pending and
    /// no node runs a section.
    pub fn of(name: &'static str, inputs: Vec<(InputKey, Input)>, asked: Vec<Path>) -> Self {
        Self {
            name,
            inputs,
            asked,
            on_a_ring: Vec::new(),
            pending: Vec::new(),
            urgent: Vec::new(),
            sections: Sections::None,
            earlier: None,
            offered: Offered::HighestRank,
        }
    }

    /// A demand for the asked paths at `places`, each at its priority.
    pub fn demand(&self, places: &[usize]) -> Demand {
        let asked = places.iter().map(|at| &self.asked[*at]);
        let (urgent, others) = asked
            .cloned()
            .partition::<Vec<_>, _>(|path| self.urgent.contains(path));
        Demand::of(others).with(Priority::new(1), urgent)
    }

    /// The asked paths at `places`, by name.
    pub fn shown(&self, places: &[usize]) -> String {
        let named: Vec<_> = places.iter().map(|at| shown(&self.asked[*at])).collect();
        named.join(", ")
    }

    /// The family, asked for those of its paths at `places` alone.
    pub fn asking(mut self, places: &[usize]) -> Self {
        self.asked = places.iter().map(|at| self.asked[*at].clone()).collect();
        for some in [&mut self.on_a_ring, &mut self.pending, &mut self.urgent] {
            some.retain(|path| self.asked.contains(path));
        }
        self
    }

    /// The family, its orders those among the entries `offered`.
    pub fn offering(mut self, offered: Offered) -> Self {
        self.offered = offered;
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
