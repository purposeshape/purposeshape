//! A family of cases: one small design, the paths asked, and every way to
//! ask for them.

use std::fmt;

use reify_eval_core::{Demand, Input, InputKey, Path, Priority, StepKey};

use super::choices::Offered;
use crate::every_order;
use crate::toy::Got;

pub struct Family {
    pub name: &'static str,
    pub inputs: Vec<(InputKey, Input)>,
    /// The paths asked, each with what the design gives there: what every
    /// request for it must be told last.
    pub asked: Vec<(Path, Got)>,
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
    /// priority on an empty store, where no node runs a section.
    pub fn of(
        name: &'static str,
        inputs: Vec<(InputKey, Input)>,
        asked: impl IntoIterator<Item = (Path, Got)>,
    ) -> Self {
        Self {
            name,
            inputs,
            asked: asked.into_iter().collect(),
            urgent: Vec::new(),
            sections: Sections::None,
            earlier: None,
            offered: Offered::HighestRank,
        }
    }

    /// The asked path at `at`.
    pub fn path(&self, at: usize) -> &Path {
        &self.asked[at].0
    }

    /// What a request for the asked path at `at` must be told last.
    pub fn due(&self, at: usize) -> &Got {
        &self.asked[at].1
    }

    /// Whether what some asked path is due is as `is` says.
    pub fn some_due(&self, is: impl Fn(&Got) -> bool) -> bool {
        self.asked.iter().any(|(_, due)| is(due))
    }

    /// The place of every asked path.
    pub fn places(&self) -> Vec<usize> {
        (0..self.asked.len()).collect()
    }

    /// A demand for the asked paths at `places`, each at its priority.
    pub fn demand(&self, places: &[usize]) -> Demand {
        let asked = places.iter().map(|at| self.path(*at));
        let (urgent, others) = asked
            .cloned()
            .partition::<Vec<_>, _>(|path| self.urgent.contains(path));
        Demand::of(others).with(Priority::new(1), urgent)
    }

    /// The asked paths at `places`, by name.
    pub fn shown(&self, places: &[usize]) -> String {
        let named: Vec<_> = places.iter().map(|at| shown(self.path(*at))).collect();
        named.join(", ")
    }

    /// The family, asked for those of its paths at `places` alone.
    pub fn asking(mut self, places: &[usize]) -> Self {
        self.asked = places.iter().map(|at| self.asked[*at].clone()).collect();
        self
    }

    /// The family, its orders those among the entries `offered`.
    pub fn offering(mut self, offered: Offered) -> Self {
        self.offered = offered;
        self
    }

    /// Every way to ask for every path of the family. One request asks for
    /// its paths in no order: a demand sorts them. Without sections a turn
    /// comes to rest, so to open a request at the next turn is to open it
    /// at rest.
    pub fn cases(&self) -> Vec<Case> {
        let together = Case {
            entry: Entry::Together,
            order: self.places(),
        };
        let mut entries = vec![Entry::Apart, Entry::InTurn];
        if self.sections != Sections::None {
            entries.push(Entry::AtTheNextTurn);
        }
        let one_by_one = entries.into_iter().flat_map(|entry| {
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
    /// One request for each, one turn taken between one and the next, so
    /// that a later one comes while a section is in flight.
    AtTheNextTurn,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Entry::Together => "in one request",
            Entry::Apart => "each in a request of its own, all opened before any turn",
            Entry::InTurn => "each in a request of its own, run to rest before the next is opened",
            Entry::AtTheNextTurn => "each in a request of its own, opened one turn after another",
        })
    }
}

/// One way to ask: how, and the places in `Family::asked` in the order
/// they are asked for.
pub struct Case {
    pub entry: Entry,
    pub order: Vec<usize>,
}

impl Case {
    /// The places each request asks for, in the order they are opened.
    pub fn requests(&self) -> impl Iterator<Item = &[usize]> {
        let each = match self.entry {
            Entry::Together => self.order.len(),
            Entry::Apart | Entry::InTurn | Entry::AtTheNextTurn => 1,
        };
        self.order.chunks(each)
    }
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
