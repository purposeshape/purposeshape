//! A family of cases: one small design, the paths asked, every way to ask
//! for them, and the edit that made its snapshot, where one did.

use std::fmt;

use reify_eval_core::{Demand, Input, InputKey, Path, Priority, StepKey};
use reify_eval_kind_checks::choices::Offered;

use crate::every_order;
use crate::toy::{self, Got};

/// A path asked, with what the design gives there: what every request for
/// it must be told last.
pub type Due = (Path, Got);

#[derive(Clone)]
pub struct Family {
    pub name: &'static str,
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Due>,
    /// Those of `asked` demanded at a higher priority than the others.
    pub urgent: Vec<Path>,
    pub sections: Sections,
    /// What a core before the walked one was asked, where the walked core
    /// is built on the store it left; an empty store where none was.
    pub earlier: Option<Earlier>,
    /// What the walked snapshot is edited from; none where the host makes
    /// it of its inputs.
    pub edited_from: Option<EditedFrom>,
    pub offered: Offered,
}

/// What an earlier core was asked, in one request on a snapshot of its own.
#[derive(Clone)]
pub struct Earlier {
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Path>,
}

/// The snapshot a family's own is edited from, on the one core. What is
/// asked there is asked in one request, which is at rest and live as the
/// first request on the edited snapshot comes: so that one inherits.
#[derive(Clone)]
pub struct EditedFrom {
    /// Each input the edit sets, as it is before the edit.
    pub before: Vec<(InputKey, Input)>,
    pub asked: Vec<Due>,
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
        asked: impl IntoIterator<Item = Due>,
    ) -> Self {
        Self {
            name,
            inputs,
            asked: asked.into_iter().collect(),
            urgent: Vec::new(),
            sections: Sections::None,
            earlier: None,
            edited_from: None,
            offered: Offered::HighestRank,
        }
    }

    /// The asked path at `at`.
    pub fn path(&self, at: usize) -> &Path {
        &self.asked[at].0
    }

    /// The asked paths at `places`, each with what it is due.
    pub fn due_at(&self, places: &[usize]) -> Vec<Due> {
        places.iter().map(|at| self.asked[*at].clone()).collect()
    }

    /// The design as it is before the edit, asked for what is asked there.
    pub fn before_the_edit(&self) -> Option<Family> {
        let EditedFrom { before, asked } = self.edited_from.as_ref()?;
        let inputs = toy::with_changed(&self.inputs, before);
        Some(Family {
            sections: self.sections,
            earlier: self.earlier.clone(),
            ..Family::of(self.name, inputs, asked.clone())
        })
    }

    /// The inputs the edit sets, each as the walked snapshot has it.
    pub fn the_edit(&self) -> Vec<(InputKey, Input)> {
        let from = self.edited_from.iter();
        let set: Vec<_> = from
            .flat_map(|from| &from.before)
            .map(|(key, _)| key)
            .collect();
        let edited = self.inputs.iter().filter(|(key, _)| set.contains(&key));
        edited.cloned().collect()
    }

    /// The family, its snapshot made of its inputs and inheriting nothing.
    pub fn made_afresh(&self) -> Family {
        Family {
            edited_from: None,
            ..self.clone()
        }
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
        self.asked = self.due_at(places);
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
    /// at rest. Where an edit made its snapshot, each of these is a case
    /// for each thing the host may do with the one edited from.
    pub fn cases(&self) -> Vec<Case> {
        let mut entries = vec![Entry::Apart, Entry::InTurn];
        if self.sections != Sections::None {
            entries.push(Entry::AtTheNextTurn);
        }
        let one_by_one = entries.into_iter().flat_map(|entry| {
            let orders = every_order::orders(self.asked.len()).into_iter();
            orders.map(move |order| (entry, order))
        });
        let mut asked = vec![(Entry::Together, self.places())];
        asked.extend(one_by_one);
        asked.extend(self.one_last());
        let sources = match self.edited_from {
            None => &[Source::Kept][..],
            Some(_) => &Source::EACH,
        };
        let each = asked.into_iter().flat_map(|(entry, order)| {
            sources.iter().map(move |source| Case {
                entry,
                order: order.clone(),
                source: *source,
            })
        });
        each.collect()
    }

    /// Each asked path asked for a turn after the others, which are asked
    /// for in one request: there where that is another way than those that
    /// ask for them one by one, and where what is inherited, which the first
    /// request on an edited snapshot decides, turns on it.
    fn one_last(&self) -> Vec<(Entry, Vec<usize>)> {
        let places = self.places();
        let edited = self.edited_from.is_some() && self.sections != Sections::None;
        if !edited || places.len() < 3 {
            return Vec::new();
        }
        let last = |last: &usize| {
            let others = places.iter().filter(|at| *at != last).chain([last]);
            (Entry::OneLast, others.copied().collect())
        };
        places.iter().map(last).collect()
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
    /// One request for all but the last, and one for the last a turn later.
    OneLast,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Entry::Together => "in one request",
            Entry::Apart => "each in a request of its own, all opened before any turn",
            Entry::InTurn => "each in a request of its own, run to rest before the next is opened",
            Entry::AtTheNextTurn => "each in a request of its own, opened one turn after another",
            Entry::OneLast => "all but the last in one request, and the last a turn later",
        })
    }
}

/// What the host does with the snapshot edited from, and with the request
/// live on it, once the first request on the edited snapshot is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// It holds the one and leaves the other live.
    Kept,
    /// It lets go of the snapshot, which its live request keeps.
    Unheld,
    /// It ends the request and holds the snapshot.
    Ended,
    /// It ends the request and lets go of the snapshot, as a slider that has
    /// moved on does.
    LetGo,
}

impl Source {
    const EACH: [Source; 4] = [Source::Kept, Source::Unheld, Source::Ended, Source::LetGo];

    pub fn ends_the_request(self) -> bool {
        matches!(self, Source::Ended | Source::LetGo)
    }

    pub fn lets_the_snapshot_go(self) -> bool {
        matches!(self, Source::Unheld | Source::LetGo)
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Source::Kept => "held, its request live",
            Source::Unheld => "let go, its request live",
            Source::Ended => "held, its request ended",
            Source::LetGo => "let go, its request ended",
        })
    }
}

/// One way to ask: how, the places in `Family::asked` in the order they are
/// asked for, and what becomes of the snapshot edited from.
pub struct Case {
    pub entry: Entry,
    pub order: Vec<usize>,
    pub source: Source,
}

impl Case {
    /// The places each request asks for, in the order they are opened.
    pub fn requests(&self) -> impl Iterator<Item = &[usize]> {
        let each = match self.entry {
            Entry::Together => self.order.len(),
            Entry::Apart | Entry::InTurn | Entry::AtTheNextTurn => 1,
            Entry::OneLast => self.order.len() - 1,
        };
        self.order.chunks(each)
    }

    /// The case, of `family`, in words.
    pub fn shown(&self, family: &Family) -> String {
        let asked = format!("{}, {}", family.shown(&self.order), self.entry);
        let Some(before) = family.before_the_edit() else {
            return asked;
        };
        let kept = before.shown(&before.places());
        let source = self.source;
        format!("{kept}, and on the snapshot edited from that, then {source}: {asked}")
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
