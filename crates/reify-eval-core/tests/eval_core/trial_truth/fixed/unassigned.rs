//! The family "an unassigned unknown" (contract 8: "A solver that assigns
//! unknowns one at a time gives the unassigned ones an outcome that says
//! so"): a view supposing absent, or a failure, at a place, and an int as
//! a control, opened by the check's own opener that supposes any outcome
//! (`openers::SupposingAny`). The reference interpreter has no meaning for
//! that kind, so no trial comes from it: each trial's edited snapshot is
//! made by hand, the slot's declaration in "r.m" replaced by a constant
//! holding what the trial supposed. Each design is one where that edit
//! speaks for every read: no other view-opener, no node that reads "r.m"
//! as data, no passed binding through the slot. Each read is judged by K1
//! against that edited snapshot, and where flagged "did not depend" by K2
//! against the snapshot itself. With no reference there is no trace of a
//! trial's working-out to judge the flag by, so K3 and K4 are not judged.
//! The slot is a plain cell, which does not read its opener, so a failure
//! is graded as in a probe family.

use std::fmt;

use reify_eval_core::{Answer, Binding, Core, Declaration, Input, InputKey, Outcome, Step};

use crate::constant::{constant_absent, constant_failure, constant_of};
use crate::probe::{Log, Saw};
use crate::sequences::design::{
    Decl, Inputs, ModelPath, Val, cell, collection, constant, core_members, declaration, declarer,
    index, input, int, named, step, to_core,
};
use crate::sequences::edited_snapshot::fresh_core;
use crate::sequences::edited_trials::sight;
use crate::sequences::under_r::{at, r, read};
use crate::toy;
use crate::trial_truth::families::shared::{guard_over, reads};
use crate::trial_truth::mismatch::{Against, Check, Failures, Fault, Mismatch, ReadShown, Shown};
use crate::trial_truth::openers::{Plan, SUPPOSING_ANY, Supposed};
use crate::trial_truth::oracle::{Sights, fresh};
use crate::trial_truth::problem::Problems;
use crate::trial_truth::reached::{Count, Reached};
use crate::trial_truth::reading::Reading;
use crate::trial_truth::route::{HostCall, Route, Start, play, route_in_words};
use crate::trial_truth::template::{KindOfFamily, Member};

/// What the cell i holds, over the input "i0".
const I_HOLDS: i64 = 1000;

/// One design: the slot, a member of r that is a plain cell over the input
/// "`slot`0" holding `holds`; the int a trial supposes there as a control;
/// the design's other members of r; and the reads, every member of r but
/// the opener, the paths below them that matter, and one where nothing is
/// declared.
struct Design {
    name: &'static str,
    slot: &'static str,
    holds: i64,
    control: i64,
    own: Vec<Member>,
    reads: Vec<ModelPath>,
}

/// x = cell[a]: a node over the slot a.
fn a_cell_over_the_slot() -> Design {
    Design {
        name: "a cell over the slot",
        slot: "a",
        holds: 2,
        control: 7,
        own: vec![Member::of("x", cell([read(&["a"])]), "cell[a]".to_owned())],
        reads: reads(&[&["a"], &["x"], &["i"], &["none"]]),
    }
}

/// g = guard(f, {x = cell[30]}): a guard on the slot f, with a member.
fn a_guard_on_the_slot() -> Design {
    let words = "a guard on f over the members input \"g.m\": x = cell[30]".to_owned();
    let held = vec![("x", cell([constant(int(30))]))];
    Design {
        name: "a guard on the slot with a member",
        slot: "f",
        holds: 5,
        control: 13,
        own: vec![guard_over("g", read(&["f"]), held, &[], words)],
        reads: reads(&[&["f"], &["g"], &["g", "x"], &["i"], &["none"]]),
    }
}

/// list = collection(n, elem): a collection whose count is the slot n.
fn a_count_on_the_slot() -> Design {
    let element: Decl = cell([constant(int(-6))]);
    let mut list = Member::of(
        "list",
        collection(read(&["n"]), input("elem")),
        "a collection of n elements, each cell[-6] (the input \"elem\")".to_owned(),
    );
    list.inputs.push((named("elem"), declaration(element)));
    let elements = (0..3).map(|element| at(&["list"]).child(index(element)));
    Design {
        name: "a collection whose count is the slot",
        slot: "n",
        holds: 1,
        control: 2,
        own: vec![list],
        reads: [
            reads(&[&["n"], &["list"]]),
            elements.collect(),
            reads(&[&["i"], &["none"]]),
        ]
        .concat(),
    }
}

impl Design {
    /// What a trial supposes at the slot: absent, the failure that says the
    /// unknown is unassigned, and the control.
    fn supposed(&self) -> [Supposed; 3] {
        [
            Supposed::Absent,
            Supposed::Unassigned,
            Supposed::Int(self.control),
        ]
    }

    /// Every member of r but the opener, in words: the slot, i, and the
    /// design's own.
    fn members(&self) -> Vec<Member> {
        let input_name = format!("{}0", self.slot);
        let slot = Member::of(
            self.slot,
            cell([input(&input_name)]),
            format!("a cell over the input \"{input_name}\" = {}", self.holds),
        );
        let i = Member::of(
            "i",
            cell([input("i0")]),
            format!("a cell over the input \"i0\" = {I_HOLDS}"),
        );
        [slot, i]
            .into_iter()
            .chain(self.own.iter().cloned())
            .collect()
    }

    /// The design in the model, its opener left out: the model has no
    /// meaning for the opener's kind.
    fn model(&self) -> Inputs {
        let members = self.members();
        let own = members.iter().flat_map(|member| member.inputs.clone());
        let held = members
            .iter()
            .map(|member| (member.name, member.decl.clone()));
        let inputs = [
            (named(&format!("{}0", self.slot)), int(self.holds)),
            (named("i0"), int(I_HOLDS)),
        ];
        r(held, inputs.into_iter().chain(own))
    }
}

/// The opener p, supposing at the slot `slot` what its plan at "plan" says
/// and reading `reads` as its constraints, in order.
fn the_opener(slot: &str, reads: &[ModelPath]) -> Declaration {
    let opener = Declaration::new(SUPPOSING_ANY)
        .bind("plan", Binding::Input(InputKey::named("plan")))
        .bind("u0", read(&[slot]).to_core());
    let constraints = reads.iter().enumerate();
    constraints.fold(opener, |opener, (at, read)| {
        opener.bind(format!("c{at}"), declarer(read.steps.clone()).to_core())
    })
}

/// The constant an edited snapshot holds at the slot for `supposed`.
fn held(supposed: &Supposed) -> Declaration {
    match supposed {
        Supposed::Absent => constant_absent(),
        Supposed::Unassigned => constant_failure(Supposed::failure()),
        Supposed::Int(value) => constant_of(*value),
    }
}

/// The core's inputs of `model`, with `plan` at "plan" and each of `in_r`
/// declared in r at its step, beside what "r.m" holds or in its place.
fn core_inputs(
    model: &Inputs,
    in_r: &[(Step, Declaration)],
    plan: &Plan,
) -> Vec<(InputKey, Input)> {
    let r_members = named("r.m");
    let inputs = model.iter().zip(to_core(model));
    let inputs = inputs.map(|((key, value), core)| match value {
        Val::Members(members) if *key == r_members => {
            let mut members = core_members(members);
            members.extend(in_r.iter().cloned());
            (core.0, toy::input_of(toy::Members(members)))
        }
        _ => core,
    });
    let plan = (InputKey::named("plan"), toy::input_of(plan.clone()));
    inputs.chain([plan]).collect()
}

/// One case: a design, the opener's plan of trials, given as `problems`
/// says, and its reads in the order `reading` says.
struct Case<'a> {
    design: &'a Design,
    trials: Vec<Supposed>,
    problems: Problems,
    reading: Reading,
}

impl Case<'_> {
    fn reads(&self) -> Vec<ModelPath> {
        self.reading.of(&self.design.reads)
    }

    fn plan(&self) -> Plan {
        Plan {
            trials: self.trials.clone(),
            constraints: self.reads().len() as u64,
        }
    }

    /// The core's inputs of the snapshot S, or of S edited so that the slot
    /// holds `edit`.
    fn inputs(&self, edit: Option<&Supposed>) -> Vec<(InputKey, Input)> {
        let opener = (step("p"), the_opener(self.design.slot, &self.reads()));
        let edit = edit.map(|supposed| (step(self.design.slot), held(supposed)));
        let in_r: Vec<_> = [opener].into_iter().chain(edit).collect();
        core_inputs(&self.design.model(), &in_r, &self.plan())
    }
}

impl fmt::Display for Case<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let design = self.design;
        writeln!(
            f,
            "design family: an unassigned unknown, as {}",
            KindOfFamily::Probe.in_words()
        )?;
        writeln!(
            f,
            "the design S, {}: the root scope r over \"r.m\", holding",
            design.name
        )?;
        for member in design.members() {
            writeln!(f, "  {} = {}", member.name, member.words)?;
        }
        writeln!(
            f,
            "  p = the opener supposing any outcome, at {}, as its plan at \"plan\" says",
            design.slot
        )?;
        writeln!(
            f,
            "on trial: {}; the plan, {}:",
            design.slot,
            self.problems.in_words()
        )?;
        for (at, supposed) in self.trials.iter().enumerate() {
            writeln!(
                f,
                "  trial {at}: {} := {}",
                design.slot,
                supposed.in_words()
            )?;
        }
        writeln!(
            f,
            "the opener reads {}",
            self.reading.in_words(&design.reads)
        )?;
        write!(f, "{}", route_in_words(Route::Cold, &[the_ask()]))
    }
}

/// The cold route's one host call: the opener asked.
fn the_ask() -> HostCall {
    HostCall::Ask(vec![at(&["p"])])
}

/// The snapshot's and each trial's edited snapshot's answers at a case's
/// reads, by a fresh core with no view.
struct Oracle {
    surrounding: Sights,
    edited: Vec<Sights>,
}

impl Oracle {
    fn of(case: &Case, reached: &mut Reached) -> Oracle {
        let at_reads =
            |inputs: Vec<(InputKey, Input)>| fresh(fresh_core, inputs, &case.design.reads);
        let edited: Vec<_> = case
            .trials
            .iter()
            .map(|supposed| at_reads(case.inputs(Some(supposed))))
            .collect();
        reached.add(Count::RunsOfAnOracleCore, edited.len() as u64 + 1);
        Oracle {
            surrounding: at_reads(case.inputs(None)),
            edited,
        }
    }

    /// The first of K1 and K2 the read `read` of trial `trial` fails, if
    /// any.
    fn judged(&self, trial: usize, read: usize, place: &ModelPath, saw: &Saw) -> Option<Fault> {
        let fault = |check, against| Fault {
            check,
            shown: Shown::Read(Box::new(ReadShown {
                trial,
                read,
                place: Some(place.clone()),
                saw: saw.clone(),
                against,
            })),
        };
        let edited = &self.edited[trial][place];
        if saw.sight != *edited {
            return Some(fault(Check::K1, Against::Edited(edited.clone())));
        }
        let surrounding = &self.surrounding[place];
        (!saw.depended && saw.sight != *surrounding)
            .then(|| fault(Check::K2, Against::Surrounding(surrounding.clone())))
    }
}

/// The log the opener told on `case`, played on `core`: none, with the
/// fault, where the route broke "Always" or the opener told no log of a row
/// per trial and a read per constraint in each.
fn told(case: &Case, core: Core) -> Result<Log, Fault> {
    let model = case.design.model();
    let start = Start {
        design: &model,
        inputs: case.inputs(None),
    };
    let told = play(&[the_ask()], core, start, SUPPOSING_ANY).map_err(|broken| Fault {
        check: Check::Always,
        shown: Shown::Broken(broken),
    })?;
    let p = at(&["p"]);
    let (_, outcome) = told.of(&p).next().expect("the route asked the opener");
    let rows = vec![case.reads().len(); case.trials.len()];
    let not_lined_up = |told: String| Fault {
        check: Check::LinesUp,
        shown: Shown::NotLinedUp {
            told,
            trials: rows.clone(),
        },
    };
    match outcome.clone().downcast::<Log>() {
        Outcome::Value(log) => {
            let lengths: Vec<usize> = log.0.iter().map(Vec::len).collect();
            match lengths == rows {
                true => Ok(Log::clone(&log)),
                false => Err(not_lined_up(format!("a log of {lengths:?} reads"))),
            }
        }
        _ => Err(not_lined_up(format!(
            "{:?}",
            sight(Answer::Final(outcome.clone()))
        ))),
    }
}

/// Judges `case`, played on `core`: its faults, counting what it reached.
fn judge(case: &Case, core: Core, reached: &mut Reached) -> Vec<Fault> {
    reached.add(Count::RunsOfTheCoreUnderTest, 1);
    let log = match told(case, core) {
        Ok(log) => log,
        Err(fault) => return vec![fault],
    };
    reached.add(Count::Cases, 1);
    let oracle = Oracle::of(case, reached);
    let reads = case.reads();
    let mut faults = Vec::new();
    for (trial, (row, supposed)) in log.0.iter().zip(&case.trials).enumerate() {
        reached.add(Count::Trials, 1);
        reached.add(
            Count::TrialsSupposingAbsent,
            u64::from(*supposed == Supposed::Absent),
        );
        reached.add(
            Count::TrialsSupposingAFailure,
            u64::from(*supposed == Supposed::Unassigned),
        );
        for (read, (saw, place)) in row.iter().zip(&reads).enumerate() {
            reached.add(Count::ReadsJudged, 1);
            reached.add(Count::ComparedByK1, 1);
            let flagged = match saw.depended {
                true => Count::Depended,
                false => Count::NotDepended,
            };
            reached.add(flagged, 1);
            faults.extend(oracle.judged(trial, read, place, saw));
        }
    }
    faults
}

/// Walks the family "an unassigned unknown": each design, each of its
/// outcomes supposed alone, all in order, and each twice in a row, the
/// reads made in every order; on cores `core_under_test` builds, whose
/// opener supposing any outcome is registered.
pub fn walk(core_under_test: &dyn Fn() -> Core) -> Result<Reached, Failures> {
    let mut reached = Reached::default();
    let mut failures = Failures::default();
    let problems = [Problems::Alone, Problems::InOrder, Problems::Doubled];
    for design in [
        a_cell_over_the_slot(),
        a_guard_on_the_slot(),
        a_count_on_the_slot(),
    ] {
        for problems in problems {
            for trials in problems.of(&design.supposed()) {
                for reading in Reading::EVERY {
                    let case = Case {
                        design: &design,
                        trials: trials.clone(),
                        problems,
                        reading,
                    };
                    for fault in judge(&case, core_under_test(), &mut reached) {
                        failures.keep(fault, |fault| {
                            Mismatch::new(fault, KindOfFamily::Probe, case.to_string())
                        });
                    }
                }
            }
        }
    }
    failures.or_reached(reached)
}
