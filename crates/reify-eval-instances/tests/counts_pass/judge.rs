//! The three duties judged on one design, and the measure.
//!
//! - Cover (`missed`): where two trials that differ only in one unknown
//!   give a constraint different states (satisfied, violated,
//!   undetermined, absent, of undetermined presence), the relation counts
//!   that constraint for that unknown. Where a gap starts at a place in
//!   some trial and that place's own answer differs between two such
//!   trials, the relation says the unknown can affect the place. Where a
//!   term of the goal has different values, the relation uses it for the
//!   unknown.
//! - Groups (`too_small`): two unknowns that one constraint or one term
//!   is seen to vary with, each in some pair of trials, are in one group
//!   of the owner's problem, or both answer "cycle".
//! - The harm (`harmed`): with the reference trying the same values for
//!   the owner's unknowns, a decided candidate violates no constraint the
//!   trials show varying with an unknown of the owner. The harm judges the
//!   instance crate's own reading of the relation (`part_reach`, the walk
//!   of a part, the reference's acceptance), which `relation.rs` cannot
//!   call. A candidate decided between listed values, the default's
//!   midpoint (docs/prds/solve-on-the-core.md D15), is judged at a trial
//!   worked out at that point.
//!
//! The measure (`listed`, `excess`): each (unknown, constraint) pair the
//! relation counts, and those of them no pair of trials shows varying. The
//! pass may list more than trials show, and must where it cannot tell; the
//! excess is reported, never failed.

use reify_core::InstancePath;
use reify_eval_instances::{AnswerFailure, HostAnswer, UnknownName, VerdictAnswer};
use reify_ir::Value;

use crate::design::{Design, Literal};
use crate::relation::{Reaches, Relations};
use crate::trials::{Held, Seen, TermAt, Trial, Trials, worked_out, worked_out_asking};

/// What judging one design found.
#[derive(Debug, Default)]
pub struct Judged {
    pub design: String,
    /// The design could not be worked out or read: a fault of the design
    /// or of the crates, never a verdict on the pass.
    pub fault: Option<String>,
    pub missed: Vec<String>,
    pub too_small: Vec<String>,
    pub harmed: Vec<String>,
    pub reached: Reach,
    /// Each unknown's counted constraints, among those any trial found, by
    /// the unknown's index: what the check of "the same however written"
    /// compares.
    pub counted: Vec<Vec<InstancePath>>,
    /// The owner's groups, each as indices of the design's unknowns.
    pub groups: Vec<Vec<usize>>,
    /// Every constraint inside the owner any trial found.
    pub constraints: Vec<InstancePath>,
}

/// What a design's trials reached, which a family must keep above zero.
#[derive(Debug, Default, Clone, Copy)]
pub struct Reach {
    /// (unknown, constraint) pairs some pair of trials shows varying.
    pub varying: usize,
    /// (unknown, place) pairs where a gap's place varies.
    pub varying_places: usize,
    /// (unknown, term) pairs where a term varies.
    pub varying_terms: usize,
    /// Pairs of unknowns sharing a link the trials show.
    pub shared: usize,
    /// Decided runs whose candidate was judged for the harm.
    pub decided: usize,
    /// (unknown, constraint) pairs the relation counts.
    pub listed: usize,
    /// Of `listed`, those no pair of trials shows varying.
    pub excess: usize,
}

impl Reach {
    pub fn add(&mut self, other: Reach) {
        self.varying += other.varying;
        self.varying_places += other.varying_places;
        self.varying_terms += other.varying_terms;
        self.shared += other.shared;
        self.decided += other.decided;
        self.listed += other.listed;
        self.excess += other.excess;
    }
}

pub fn judged(design: &Design) -> Judged {
    let mut judged = Judged {
        design: design.name.clone(),
        ..Judged::default()
    };
    let trials = match worked_out(design) {
        Ok(trials) => trials,
        Err(why) => {
            judged.fault = Some(why);
            return judged;
        }
    };
    let (host, loaded) = match design.with_auto().loaded() {
        Ok(loaded) => loaded,
        Err(why) => {
            judged.fault = Some(format!("written with `auto`: {why}"));
            return judged;
        }
    };
    judged.constraints = trials.constraints.clone();
    let mut relations = Relations::read(host, loaded, design.owner_path());
    let mut names = Vec::new();
    for index in 0..design.unknowns.len() {
        match relations.unknown_named(&design.unknown_path(index)) {
            Some(name) => names.push(name),
            None => {
                judged.fault = Some(format!(
                    "the owner's problem lists no unknown at `{}` ({:?})",
                    design.unknowns[index].at, relations.unread
                ));
                return judged;
            }
        }
    }
    let varying: Vec<Vec<InstancePath>> = (0..names.len())
        .map(|index| varying_constraints(&trials, index))
        .collect();
    let varying_terms: Vec<Vec<TermAt>> = (0..names.len())
        .map(|index| varying_terms(&trials, index))
        .collect();
    for (index, name) in names.iter().enumerate() {
        let reached = relations.reached(std::slice::from_ref(name));
        cover(
            design,
            &trials,
            &mut relations,
            &reached,
            index,
            &varying[index],
            &mut judged,
        );
        cover_terms(
            design,
            &trials,
            &mut relations,
            &reached,
            index,
            &varying_terms[index],
            &mut judged,
        );
    }
    judged.groups = groups(&mut relations, &names);
    never_too_small(
        design,
        &mut relations,
        &varying,
        &varying_terms,
        &mut judged,
    );
    harm(design, &trials, &mut relations, &varying, &mut judged);
    if !relations.unread.is_empty() {
        judged.fault = Some(format!(
            "a problem could not be read: {:?}",
            relations.unread
        ));
    }
    judged
}

fn varying_constraints(trials: &Trials, index: usize) -> Vec<InstancePath> {
    trials
        .constraints
        .iter()
        .filter(|constraint| {
            trials.neighbours(index).iter().any(|(left, right)| {
                left.verdicts.get(*constraint) != right.verdicts.get(*constraint)
            })
        })
        .cloned()
        .collect()
}

fn varying_terms(trials: &Trials, index: usize) -> Vec<TermAt> {
    trials
        .terms
        .iter()
        .filter(|term| {
            trials
                .neighbours(index)
                .iter()
                .any(|(left, right)| left.terms.get(*term) != right.terms.get(*term))
        })
        .cloned()
        .collect()
}

fn cover(
    design: &Design,
    trials: &Trials,
    relations: &mut Relations,
    reached: &Reaches,
    index: usize,
    varying: &[InstancePath],
    judged: &mut Judged,
) {
    let slot = design.unknowns[index].slot;
    let mut counted = Vec::new();
    for constraint in &trials.constraints {
        let counts = relations.counts(reached, constraint);
        let varies = varying.contains(constraint);
        if counts {
            counted.push(constraint.clone());
            judged.reached.listed += 1;
        }
        if varies {
            judged.reached.varying += 1;
        }
        if counts && !varies {
            judged.reached.excess += 1;
        }
        if varies && !counts {
            judged.missed.push(format!(
                "`{constraint}` is not counted for `{slot}`, but {}",
                witness(design, trials, index, |trial| format!(
                    "{:?}",
                    trial.verdicts.get(constraint).unwrap_or(&Seen::Absent)
                ))
            ));
        }
    }
    judged.counted.push(counted);
    for place in &trials.places {
        let varies = trials
            .neighbours(index)
            .iter()
            .any(|(left, right)| left.places.get(place) != right.places.get(place));
        if !varies {
            continue;
        }
        judged.reached.varying_places += 1;
        if !relations.affects_place(reached, place) {
            judged.missed.push(format!(
                "a gap starts at `{place}`, which the relation says `{slot}` cannot affect, but {}",
                witness(design, trials, index, |trial| {
                    match trial.places.get(place) {
                        Some(Held::Value(value)) => format!("{value}"),
                        Some(Held::Answer(answer)) => answer.clone(),
                        None => "not asked".to_owned(),
                    }
                })
            ));
        }
    }
}

fn cover_terms(
    design: &Design,
    trials: &Trials,
    relations: &mut Relations,
    reached: &Reaches,
    index: usize,
    varying: &[TermAt],
    judged: &mut Judged,
) {
    if let Some(goal) = &design.goal {
        let listed = relations.owner_relation().and_then(|relation| {
            relation
                .objectives
                .first()
                .map(|objective| objective.terms.len())
        });
        if listed != Some(goal.terms.len()) {
            judged.fault = Some(format!(
                "the goal `{}` is written with {} terms, and the relation lists {listed:?}",
                goal.line,
                goal.terms.len()
            ));
            return;
        }
    }
    for term in varying {
        judged.reached.varying_terms += 1;
        if !relations.uses_term(reached, term) {
            judged.missed.push(format!(
                "{} is not used for `{}`, but {}",
                term_words(design, term),
                design.unknowns[index].slot,
                witness(design, trials, index, |trial| match trial.terms.get(term) {
                    Some(Held::Value(value)) => format!("{value}"),
                    Some(Held::Answer(answer)) => answer.clone(),
                    None => "not asked".to_owned(),
                })
            ));
        }
    }
}

/// The term `term`, in words: as the goal writes it, or by its place.
fn term_words(design: &Design, term: &TermAt) -> String {
    match &design.goal {
        Some(goal) if term.instance == design.owner_path() => {
            format!("the term `{}` of `{}`", goal.terms[term.term], goal.line)
        }
        _ => format!(
            "term {} of objective {} of `{}`",
            term.term, term.objective, term.instance
        ),
    }
}

/// The owner's groups, each as indices of `names`.
fn groups(relations: &mut Relations, names: &[UnknownName]) -> Vec<Vec<usize>> {
    let Some(relation) = relations.owner_relation() else {
        return Vec::new();
    };
    relation
        .groups
        .iter()
        .map(|group| {
            names
                .iter()
                .enumerate()
                .filter(|(_, name)| group.unknowns.contains(name))
                .map(|(index, _)| index)
                .collect::<Vec<usize>>()
        })
        .filter(|group| !group.is_empty())
        .collect()
}

fn never_too_small(
    design: &Design,
    relations: &mut Relations,
    varying: &[Vec<InstancePath>],
    varying_terms: &[Vec<TermAt>],
    judged: &mut Judged,
) {
    for left in 0..varying.len() {
        for right in left + 1..varying.len() {
            let link = varying[left]
                .iter()
                .find(|constraint| varying[right].contains(constraint))
                .map(|constraint| format!("`{constraint}`"))
                .or_else(|| {
                    varying_terms[left]
                        .iter()
                        .find(|term| varying_terms[right].contains(term))
                        .map(|term| term_words(design, term))
                });
            let Some(link) = link else {
                continue;
            };
            judged.reached.shared += 1;
            let together = judged
                .groups
                .iter()
                .any(|group| group.contains(&left) && group.contains(&right));
            if together || (cycle(design, relations, left) && cycle(design, relations, right)) {
                continue;
            }
            judged.too_small.push(format!(
                "`{}` and `{}` both vary {link}, and are in different groups ({:?})",
                design.unknowns[left].slot, design.unknowns[right].slot, judged.groups
            ));
        }
    }
}

fn cycle(design: &Design, relations: &mut Relations, index: usize) -> bool {
    let (host, loaded) = relations.host();
    matches!(
        host.answer(loaded, &design.unknown_path(index)),
        Ok(HostAnswer::Failed(AnswerFailure::Cycle))
    )
}

/// Where the reference decides every unknown of the owner, judges the
/// trial at the decided values: the listed trial, or one worked out at a
/// decision between listed values (the default's midpoint).
fn harm(
    design: &Design,
    trials: &Trials,
    relations: &mut Relations,
    varying: &[Vec<InstancePath>],
    judged: &mut Judged,
) {
    let Some(values) = decided_values(design, relations) else {
        return;
    };
    let shown = match listed_combination(design, &values) {
        Some(combination) => {
            let Some(trial) = trials.at(&combination) else {
                return;
            };
            Ok((design.describe(&combination), violated_in(trial, varying)))
        }
        None => written(design, &values)
            .and_then(|literals| violated_at_decision(design, literals, varying)),
    };
    match shown {
        Ok((described, violated)) => judged_at(&described, &violated, judged),
        Err(fault) => judged.fault = Some(fault),
    }
}

/// Each of the owner's unknowns decided, in the design's order; none
/// where one is not decided a value, or is decided undef.
fn decided_values(design: &Design, relations: &mut Relations) -> Option<Vec<Value>> {
    (0..design.unknowns.len())
        .map(|index| {
            let (host, loaded) = relations.host();
            match host.answer(loaded, &design.unknown_path(index)) {
                Ok(HostAnswer::Value(value)) if !value.is_undef() => Some(value),
                _ => None,
            }
        })
        .collect()
}

/// The combination of listed values `values` are; none where one is none
/// of its unknown's listed values.
fn listed_combination(design: &Design, values: &[Value]) -> Option<Vec<usize>> {
    design
        .unknowns
        .iter()
        .zip(values)
        .map(|(unknown, value)| {
            unknown
                .values
                .iter()
                .position(|literal| same_value(&literal.value(), value))
        })
        .collect()
}

/// `values` as the literals the walk writes; or, for the first it cannot
/// write, why.
fn written(design: &Design, values: &[Value]) -> Result<Vec<Literal>, String> {
    design
        .unknowns
        .iter()
        .zip(values)
        .map(|(unknown, value)| {
            Literal::of(value).ok_or_else(|| {
                format!(
                    "`{}` is decided {value}, which the walk cannot write as a literal",
                    unknown.slot
                )
            })
        })
        .collect()
}

/// Each constraint varying with the owner's unknowns that `trial` shows
/// violated.
fn violated_in(trial: &Trial, varying: &[Vec<InstancePath>]) -> Vec<InstancePath> {
    varying
        .iter()
        .flatten()
        .filter(|constraint| trial.verdicts.get(*constraint) == Some(&Seen::Violated))
        .cloned()
        .collect()
}

/// The design pinned at `literals` in words, and each constraint varying
/// with the owner's unknowns that its one trial shows violated; or why
/// that trial could not be made, which is a fault of the design or of the
/// crates, like any trial's. Each varying constraint is asked at the
/// trial's own host, so one that the trial's own search for constraints
/// does not find at that point is still read.
fn violated_at_decision(
    design: &Design,
    literals: Vec<Literal>,
    varying: &[Vec<InstancePath>],
) -> Result<(String, Vec<InstancePath>), String> {
    let point = design.pinned(literals);
    let described = point.describe(&vec![0; point.unknowns.len()]);
    let (_, asked) = worked_out_asking(&point, |host, loaded, _| {
        varying
            .iter()
            .flatten()
            .filter(|constraint| {
                matches!(
                    host.answer(loaded, constraint),
                    Ok(HostAnswer::Verdict(VerdictAnswer::Violated))
                )
            })
            .cloned()
            .collect::<Vec<InstancePath>>()
    })
    .map_err(|why| format!("the trial at the decision {described}: {why}"))?;
    let violated = asked
        .into_iter()
        .next()
        .ok_or_else(|| format!("the trial at the decision {described} was not made"))?;
    Ok((described, violated))
}

/// Counts a decided run, and reports each constraint in `violated`, which
/// varies with the owner's unknowns and is violated at the decided point
/// `described`.
fn judged_at(described: &str, violated: &[InstancePath], judged: &mut Judged) {
    judged.reached.decided += 1;
    for constraint in violated {
        judged.harmed.push(format!(
            "decided at {described}, where `{constraint}`, which varies with the owner's unknowns, is violated"
        ));
    }
}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (
            Value::Scalar {
                si_value: a,
                dimension: da,
            },
            Value::Scalar {
                si_value: b,
                dimension: db,
            },
        ) => da == db && (a - b).abs() <= 1e-12,
        _ => left == right,
    }
}

/// Two trials differing only in the unknown `index` and what `shown`
/// says of each, in words.
fn witness(
    design: &Design,
    trials: &Trials,
    index: usize,
    shown: impl Fn(&crate::trials::Trial) -> String,
) -> String {
    trials
        .neighbours(index)
        .into_iter()
        .find(|(left, right)| shown(left) != shown(right))
        .map_or_else(
            || "no witness".to_owned(),
            |(left, right)| {
                format!(
                    "at {} it is {} and at {} it is {}",
                    design.describe(&left.combination),
                    shown(left),
                    design.describe(&right.combination),
                    shown(right)
                )
            },
        )
}

/// A lone fitting value between two that do not is not pinned: the
/// reference halves to the stretch's ends and decides the midpoint
/// (docs/prds/solve-on-the-core.md D15). The harm is still judged, at a
/// trial worked out at the decided point.
#[test]
fn a_decision_between_listed_values_is_judged_at_its_own_trial() {
    let design = lone_fitting_value();
    let listed = design.unknowns[0].values.clone();

    let (mut host, loaded) = design
        .with_auto()
        .loaded()
        .unwrap_or_else(|why| panic!("the auto form loads: {why}"));
    let decided = host.answer(&loaded, &design.unknown_path(0));
    let Ok(HostAnswer::Value(value)) = &decided else {
        panic!("`Asm.u` is decided a value, not {decided:?}");
    };
    assert!(
        listed
            .iter()
            .all(|literal| !same_value(&literal.value(), value)),
        "`Asm.u` is decided {value}, which is a listed value: the design no longer reaches the default's midpoint"
    );

    let judged = judged(&design);
    assert!(
        judged.fault.is_none(),
        "no fault: {:?}; harmed {:?}",
        judged.fault,
        judged.harmed
    );
    assert!(
        judged.harmed.is_empty(),
        "no harm at the decided point: {:?}",
        judged.harmed
    );
    assert_eq!(
        judged.reached.decided, 1,
        "the decided run is judged for the harm; harmed {:?}",
        judged.harmed
    );
}

/// The trial at a decision between listed values reads its constraints at
/// that point: `Asm` pinned at 12.5 mm, which is no listed value, shows
/// `Asm/constraint[0]` (`u >= 15mm`) violated and Plate's `t <= 30mm` not,
/// so a midpoint that broke a varying constraint would be reported.
#[test]
fn the_trial_at_a_decision_shows_what_is_violated_there() {
    use crate::design::Literal::Mm;
    use crate::program::path;
    let design = lone_fitting_value();
    let trials = worked_out(&design).unwrap_or_else(|why| panic!("the trials are made: {why}"));
    let varying = vec![varying_constraints(&trials, 0)];
    let own = path("Asm/constraint[0]");
    assert!(
        varying[0].contains(&own) && varying[0].len() >= 2,
        "`u >= 15mm` and Plate's `t <= 30mm` vary with `u`: {varying:?}"
    );

    let (described, violated) = violated_at_decision(&design, vec![Mm(12.5)], &varying)
        .unwrap_or_else(|why| panic!("the trial at 12.5 mm is made: {why}"));
    assert_eq!(described, "u = 12.5mm");
    assert_eq!(
        violated,
        vec![own],
        "only `u >= 15mm` is violated at 12.5 mm"
    );

    let mut judged = Judged::default();
    judged_at(&described, &violated, &mut judged);
    assert_eq!(judged.reached.decided, 1);
    assert_eq!(
        judged.harmed,
        vec![
            "decided at u = 12.5mm, where `Asm/constraint[0]`, which varies with the owner's \
             unknowns, is violated"
                .to_owned()
        ]
    );
}

/// `Asm`'s `u` over 10, 25 and 40 mm, where only 25 mm fits: `u >= 15mm`,
/// and Plate's `t <= 30mm` through `d`. Plate's `w >= 2mm` is violated at
/// every value, so it varies with nothing.
fn lone_fitting_value() -> Design {
    use crate::design::Literal::Mm;
    const PLATE: &str = "structure def Plate { param t : Length   param w : Length = 1mm   constraint t <= 30mm   constraint w >= 2mm }\n";
    Design::new(
        "a lone fitting value between two that do not",
        "Asm",
        format!(
            "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
             constraint u >= 15mm }}"
        ),
    )
    .unknown("u", "Asm.u", &[Mm(10.0), Mm(25.0), Mm(40.0)])
}
