//! One design run in each order of an extent, and what a run is held to.
//!
//! Two things go by the name of a round. A round of a unit is one
//! evaluation of it, the last included. The walker
//! (`reify_eval_kind_checks::choices`) counts as a round each time the
//! core comes for ready work, which is called a turn here.

use std::fmt;
use std::str::FromStr;

use reify_core::InstancePath;
use reify_eval_core::Path;
use reify_eval_kind_checks::choices::{Bound, Choice, Choices, Extent, Offered, Plan};
use reify_eval_kind_checks::orders::{
    Broken, Stopped, run_held_to_plan, shown_choices, walk_orders,
};

use super::designs::{Design, Told};
use crate::adapter::take_most_rounds;
use crate::host::core_calls::OnCore;
use crate::host::{Settings, demand, load};
use crate::member_kinds::MemberKinds;
use crate::test_support::{compiled, in_entry};

/// The most turns a run in the core's own order may take; what it takes
/// sets the bound of the other orders.
const OWN_ORDER: Bound = Bound::far_above(10_000);

/// How a run breaks what it is held to.
enum Breach {
    /// It panicked: past its bound, in the core, or because something other
    /// than its choices decided it.
    Stopped(String),
    ToldOtherwise {
        path: &'static str,
        told: String,
        due: String,
    },
    /// The unit that took the most rounds took other than the design states.
    OtherRounds { took: usize, stated: usize },
}

impl From<Stopped> for Breach {
    fn from(Stopped(message): Stopped) -> Self {
        Breach::Stopped(message)
    }
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Breach::Stopped(message) => write!(
                f,
                "the run stopped (rounds in this message are turns for ready work, not a unit's \
                 rounds): {message}"
            ),
            Breach::ToldOtherwise { path, told, due } => {
                write!(f, "{path} is told {told}, where the design gives {due}")
            }
            Breach::OtherRounds { took, stated } => write!(
                f,
                "the unit that took the most rounds took {took}, where the design states {stated}"
            ),
        }
    }
}

/// A run that broke what it is held to, told so that it can be run again.
struct Failed {
    design: &'static str,
    /// What was asked, and in which orders.
    asked: String,
    broken: Broken<Breach>,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Broken { made, breach } = &self.broken;
        writeln!(f, "a design is not answered as it must be")?;
        writeln!(f, "design: {}", self.design)?;
        writeln!(f, "asked: {}", self.asked)?;
        writeln!(
            f,
            "choices, each the ready entry taken, from 0, of how many:"
        )?;
        writeln!(f, "  {}", shown_choices(made))?;
        write!(f, "{breach}")
    }
}

/// What a run that broke nothing took.
struct Ran {
    made: Vec<Choice>,
    turns: u64,
    /// The rounds of the unit that took the most.
    rounds: usize,
}

/// What the orders of one extent reached, so that a walk that held nothing
/// of orders shows.
#[derive(Default)]
struct Reached {
    /// Orders that differ.
    orders: u64,
    /// Turns, over every order run, that offered more than one ready entry.
    with_a_choice: usize,
    most_offered: usize,
    /// The turns of the longest run.
    longest_run: u64,
    /// The most rounds of one unit.
    rounds: usize,
}

impl Reached {
    fn ran(&mut self, ran: &Ran) {
        let offered = || ran.made.iter().map(|choice| choice.options);
        self.with_a_choice += offered().filter(|options| *options > 1).count();
        self.most_offered = self.most_offered.max(offered().max().unwrap_or(0));
        self.longest_run = self.longest_run.max(ran.turns);
        self.rounds = self.rounds.max(ran.rounds);
    }
}

impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "distinct orders: {}, turns with a choice: {}, most entries at one turn: {}, longest \
             run in turns: {}, most rounds of one unit: {}",
            self.orders, self.with_a_choice, self.most_offered, self.longest_run, self.rounds
        )
    }
}

/// A path asked, with what it must be told.
type Asked = (&'static str, Told);

/// A design with the inputs of its snapshot.
struct Loaded<'d> {
    design: &'d Design,
    inputs: load::Inputs,
}

impl<'d> Loaded<'d> {
    fn of(design: &'d Design) -> Self {
        let inputs = load::inputs(
            &compiled(&design.source),
            &MemberKinds::built(),
            &[in_entry(design.root)],
            &Settings::default(),
        );
        Self { design, inputs }
    }

    /// Asks `on_core` for `asked` in one request, and holds what each is
    /// told to what the design states.
    fn hold_told(&self, mut on_core: OnCore, asked: &[Asked]) -> Result<(), Breach> {
        let snapshot = on_core.snapshot(self.inputs.clone().into_iter().collect());
        let paths: Vec<_> = asked.iter().map(|(path, _)| core_path(path)).collect();
        let answers = on_core.final_answers(&snapshot, &paths);
        for ((path, due), answer) in asked.iter().zip(answers) {
            let told = due.typed_alike(answer);
            if told != *due {
                return Err(Breach::ToldOtherwise {
                    path,
                    told: format!("{told:?}"),
                    due: format!("{due:?}"),
                });
            }
        }
        Ok(())
    }

    /// One run by `plan`, of at most `most_turns`, on a fresh core asked for
    /// `asked` in one request.
    fn run(&self, plan: Plan, most_turns: Bound, asked: &[Asked]) -> Result<Ran, Broken<Breach>> {
        let choices = Choices::new(plan, Offered::HighestRank, most_turns);
        take_most_rounds();
        run_held_to_plan(&choices, || {
            self.hold_told(OnCore::scheduled(choices.clone()), asked)
        })?;
        Ok(Ran {
            made: choices.made(),
            turns: choices.rounds(),
            rounds: take_most_rounds(),
        })
    }

    /// One run by `plan` asked for every path of the design, whose longest
    /// unit is held to the rounds the design states.
    fn run_whole(&self, plan: Plan, most_turns: Bound) -> Result<Ran, Broken<Breach>> {
        let ran = self.run(plan, most_turns, &self.design.asked)?;
        let (took, stated) = (ran.rounds, self.design.rounds);
        if took == stated {
            return Ok(ran);
        }
        Err(Broken {
            made: ran.made,
            breach: Breach::OtherRounds { took, stated },
        })
    }

    /// Holds each asked path, asked alone of a core with no schedule, to
    /// what the design states. It is asked first of one with a schedule, in
    /// the core's own order, whose turns are bounded, so that a unit whose
    /// rounds never end fails and does not hang.
    fn hold_each_alone(&self) -> Result<(), Box<Failed>> {
        self.design.asked.chunks(1).try_for_each(|asked| {
            let own = self.run(Plan::OWN_ORDER, OWN_ORDER, asked);
            let alone = own.and_then(|Ran { made, .. }| {
                self.hold_told(OnCore::new(), asked)
                    .map_err(|breach| Broken { made, breach })
            });
            alone.map_err(|broken| self.failed(asked, "alone, in the core's own order", broken))
        })
    }

    /// Runs the design in each order of `extent`.
    fn walk(&self, extent: Extent) -> Result<Reached, Box<Failed>> {
        let failed = |broken| {
            let how = format!("in one request, {extent}");
            self.failed(&self.design.asked, &how, broken)
        };
        let own = self.run_whole(Plan::OWN_ORDER, OWN_ORDER).map_err(failed)?;
        let bound = Bound::for_a_case_that_took(own.turns);
        let mut reached = Reached::default();
        reached.orders = walk_orders(extent, |plan| {
            let ran = self.run_whole(plan, bound)?;
            reached.ran(&ran);
            Ok(ran.made)
        })
        .map_err(failed)?;
        Ok(reached)
    }

    fn failed(&self, asked: &[Asked], how: &str, broken: Broken<Breach>) -> Box<Failed> {
        let asked: Vec<_> = asked.iter().map(|(path, _)| *path).collect();
        Box::new(Failed {
            design: self.design.name,
            asked: format!("{}, {how}", asked.join(", ")),
            broken,
        })
    }
}

/// The core's path of the typed path `text`.
fn core_path(text: &str) -> Path {
    let typed = InstancePath::from_str(text).expect("a design's path parses");
    demand::core_path(&typed).expect("a design's path can be asked")
}

/// Holds each path of `design`, asked alone, to what the design states,
/// then runs the design in each order of each of `extents`, and prints what
/// each walk reached.
///
/// # Panics
///
/// If a run breaks what it is held to, telling its choices; or if a walk met
/// no turn with a choice, so that it held nothing of orders.
pub(super) fn walk(design: &Design, extents: &[Extent]) {
    let loaded = Loaded::of(design);
    loaded
        .hold_each_alone()
        .unwrap_or_else(|failed| panic!("{failed}"));
    for extent in extents {
        let reached = loaded
            .walk(*extent)
            .unwrap_or_else(|failed| panic!("{failed}"));
        println!("{}, {extent}: {reached}", design.name);
        assert!(
            reached.orders > 1 && reached.with_a_choice > 0,
            "the design never offers a choice of ready entry, so its walk holds nothing: {}, \
             {extent}: {reached}",
            design.name
        );
    }
}
