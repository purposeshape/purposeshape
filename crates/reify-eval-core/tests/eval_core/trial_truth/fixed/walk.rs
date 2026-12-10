//! A fixed design whose answers the reference interpreter gives, and the
//! walk of a family of them: each design asked on each route on a core
//! under test, the host's answers judged by the family's own check, each
//! failure graded as its kind of family grades it.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{Answer, Core, KindId};

use crate::sequences::design::{Inputs, Key, ModelPath, Val};
use crate::sequences::reference::Reference;
use crate::sequences::seen::Seen;
use crate::sequences::under_r::{at, r};
use crate::trial_truth::mismatch::{
    Check, Failures, Fault, HostAgainst, HostShown, Mismatch, Shown,
};
use crate::trial_truth::reached::{Count, Reached};
use crate::trial_truth::route::{Asks, HostCall, Route, Start, Told, play, route_in_words};
use crate::trial_truth::template::{KindOfFamily, Member};

/// A fixed design: every member of r, its opener among them, in words; the
/// inputs beside r's members; and what the family's check states the
/// opener answers.
pub struct Fixed {
    /// The design in a phrase.
    pub name: &'static str,
    pub members: Vec<Member>,
    pub others: Vec<(Key, Val)>,
    /// The name of the opener, a member of r.
    pub opener: &'static str,
    pub opener_answers: Seen,
}

impl Fixed {
    pub fn opener(&self) -> ModelPath {
        at(&[self.opener])
    }

    /// Q: every member of r but the opener.
    pub fn q(&self) -> Vec<ModelPath> {
        let others = self
            .members
            .iter()
            .filter(|member| member.name != self.opener);
        others.map(|member| at(&[member.name])).collect()
    }

    pub fn design(&self) -> Inputs {
        let own = self.members.iter().flat_map(|member| member.inputs.clone());
        let held = self
            .members
            .iter()
            .map(|member| (member.name, member.decl.clone()));
        r(held, self.others.iter().cloned().chain(own))
    }
}

/// One case: a fixed design of the family `family`, as `kind`, on `route`.
struct Case<'a> {
    family: &'static str,
    kind: KindOfFamily,
    fixed: &'a Fixed,
    route: Route,
}

impl Case<'_> {
    fn script(&self) -> Vec<HostCall> {
        let no_edit =
            |input| panic!("a fixed design is played on no route across an edit of {input:?}");
        let asks = Asks {
            opener: &self.fixed.opener(),
            q: &self.fixed.q(),
            cold_asks_q: true,
            input: &no_edit,
        };
        self.route.script(&asks)
    }
}

impl fmt::Display for Case<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "design family: {}, as {}",
            self.family,
            self.kind.in_words()
        )?;
        writeln!(
            f,
            "the design S, {}: the root scope r over \"r.m\", holding",
            self.fixed.name
        )?;
        for member in &self.fixed.members {
            writeln!(f, "  {} = {}", member.name, member.words)?;
        }
        write!(f, "{}", route_in_words(self.route, &self.script()))
    }
}

/// What the host was told on a case's route, and what the reference
/// interpreter answers at each path told.
pub struct Heard {
    /// Each answer told, as seen, with its path.
    pub told: Vec<(ModelPath, Seen)>,
    pub reference: BTreeMap<ModelPath, Seen>,
}

impl Heard {
    /// Each answer told at `path`.
    pub fn at<'a>(&'a self, path: &'a ModelPath) -> impl Iterator<Item = &'a Seen> {
        let told = self.told.iter().filter(move |(at, _)| at == path);
        told.map(|(_, seen)| seen)
    }
}

/// The fault of the host's answer `host` at `place` against `against`,
/// under `check`.
pub fn host_fault(check: Check, place: &ModelPath, host: &Seen, against: HostAgainst) -> Fault {
    Fault {
        check,
        shown: Shown::Host(Box::new(HostShown {
            place: place.clone(),
            host: host.clone(),
            against,
        })),
    }
}

/// Under `check`, the faults of the answers `heard` told that the reference
/// interpreter does not give, and of the opener's that are not what
/// `fixed` states.
pub fn against_the_reference_and_stated(
    check: Check,
    fixed: &Fixed,
    heard: &Heard,
    reached: &mut Reached,
) -> Vec<Fault> {
    let opener = fixed.opener();
    let stated = heard
        .at(&opener)
        .filter(|host| **host != fixed.opener_answers);
    let stated = stated.map(|host| {
        let words = format!("{:?}", fixed.opener_answers);
        host_fault(check, &opener, host, HostAgainst::Stated(words))
    });
    reached.add(Count::ComparedWithTheReference, heard.told.len() as u64);
    let unlike = heard.told.iter().filter_map(|(place, host)| {
        let reference = &heard.reference[place];
        (host != reference).then(|| {
            host_fault(
                check,
                place,
                host,
                HostAgainst::Reference(reference.clone()),
            )
        })
    });
    stated.chain(unlike).collect()
}

/// What the host was told, `told`, beside what `reference` answers at each
/// path told.
fn heard(told: &Told, reference: &mut Reference) -> Heard {
    let told = told.asks.iter().flat_map(|ask| ask.heard.iter());
    let told = told.map(|(path, outcome)| {
        let seen = Seen::of_answer(Answer::Final(outcome.clone()));
        (path.clone(), seen)
    });
    let told: Vec<_> = told.collect();
    let answers = told.iter().map(|(path, _)| {
        let expected = reference.answer(path).expect("the design is valid");
        (path.clone(), Seen::of_expected(&expected.outcome))
    });
    let reference = answers.collect();
    Heard { told, reference }
}

/// What judges a family's case: its faults in what the host heard on a
/// design, counting what the case reached.
pub type Judge = dyn Fn(&Fixed, &Heard, &mut Reached) -> Vec<Fault>;

/// The routes a family of fixed designs is played on: the opener asked
/// alone, before Q, after it and with it.
pub const AROUND_THE_OPENER: [Route; 4] = [
    Route::Cold,
    Route::AfterTheRest,
    Route::BeforeTheRest,
    Route::Together,
];

/// A family of fixed designs: its name, its kind of family and its
/// designs.
pub struct Family {
    pub name: &'static str,
    pub kind: KindOfFamily,
    pub designs: Vec<Fixed>,
}

/// Walks `family` on each of `routes`, on cores `core_under_test` builds
/// whose opener's kind is `opener`, each case judged by `judge`: what the
/// walk reached, or the first mismatch of each check it failed.
pub fn walk(
    family: &Family,
    routes: &[Route],
    opener: KindId,
    core_under_test: &dyn Fn() -> Core,
    judge: &Judge,
) -> Result<Reached, Failures> {
    let mut reached = Reached::default();
    let mut failures = Failures::default();
    for fixed in &family.designs {
        let design = fixed.design();
        let mut reference = Reference::new(design.clone());
        for route in routes {
            let case = Case {
                family: family.name,
                kind: family.kind,
                fixed,
                route: *route,
            };
            reached.add(Count::RunsOfTheCoreUnderTest, 1);
            let faults = match play(
                &case.script(),
                core_under_test(),
                Start::of(&design),
                opener,
            ) {
                Ok(told) => {
                    reached.add(Count::Cases, 1);
                    judge(fixed, &heard(&told, &mut reference), &mut reached)
                }
                Err(broken) => vec![Fault {
                    check: Check::Always,
                    shown: Shown::Broken(broken),
                }],
            };
            for fault in faults {
                failures.keep(fault, |fault| {
                    Mismatch::new(fault, family.kind, case.to_string())
                });
            }
        }
    }
    failures.or_reached(reached)
}
