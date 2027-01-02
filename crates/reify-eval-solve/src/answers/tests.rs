use reify_eval_instances::{
    BestPoint, Decision, Reason, SettledBy, SolveFailure, StoppedBy, TrialVerdict,
    UnbuiltSolve, UnknownSort,
};
use reify_ir::Value;

use reify_core::{PathName, PathStep};
use reify_eval_instances::{Edge, ObjectiveLine, Side, Stretch, Writer};
use reify_eval_source::Sense;

use super::{
    Answered, Compared, DefaultAsk, FinderRun, Fitting, NothingShown, PartAnswer, PartOutcome,
    PartUnknown, ShowsNothing, answer,
};
use crate::closeness::Closeness;
use crate::ranks::{TermRead, TermReading, UnreadTerms, UsedTerm, UsedTerms};
use crate::stretch::StretchAnswer;

const D: UnknownSort = UnknownSort::Discrete;
const R: UnknownSort = UnknownSort::Real;

/// A test's unknowns name no place, so the best point a test part's
/// answer carries holds its trial's verdicts alone, and no verdict can be
/// built outside reify-eval-instances. Which candidate the point is,
/// `best_points`' tests pin for a stop; for C4 the tests here read the
/// kept trial itself
/// (`the_trial_a_part_answers_is_kept_whole_in_either_order`), and the
/// solve's tests show the point named, values and verdicts
/// (`a_c4_none_found_carries_the_point_of_the_trial_it_answers_under_every_order`,
/// `the_default_s_none_found_under_two_holdings_carries_the_point_first_in_value_order`).
impl PartUnknown for &'static str {
    fn best_point(
        _unknowns: &[Self],
        _values: Vec<Value>,
        verdicts: Vec<TrialVerdict>,
    ) -> BestPoint {
        BestPoint {
            values: Vec::new(),
            verdicts,
        }
    }
}

/// The best point a test part's answer carries, its trials reading no
/// verdict.
fn test_point() -> Option<Box<BestPoint>> {
    Some(Box::new(BestPoint {
        values: Vec::new(),
        verdicts: Vec::new(),
    }))
}

/// `value` decided where fit and the `==` comparison left it one value.
fn pinned(value: Value) -> Decision {
    Decision::decided(value, SettledBy::Pinned)
}

/// The outcome of a part of `unknowns`, none listed, whose search was
/// not stopped, before any trial.
fn outcome(unknowns: &[(&'static str, UnknownSort)]) -> PartOutcome<&'static str> {
    PartOutcome::new(unknowns.to_vec(), vec![Vec::new(); unknowns.len()], None)
}

/// The outcome of a part of `unknowns` listed `listed`, before any
/// trial.
fn listed(
    unknowns: &[(&'static str, UnknownSort)],
    listed: Vec<Vec<Value>>,
) -> PartOutcome<&'static str> {
    PartOutcome::new(unknowns.to_vec(), listed, None)
}

/// The outcome of a part of `unknowns`, none listed, whose search
/// `stopped_by` stopped, before any trial.
fn stopped(
    unknowns: &[(&'static str, UnknownSort)],
    stopped_by: StoppedBy,
) -> PartOutcome<&'static str> {
    PartOutcome::new(
        unknowns.to_vec(),
        vec![Vec::new(); unknowns.len()],
        Some(stopped_by),
    )
}

/// `part` after one trial for each of `fitting`, in order, whose
/// candidate fits.
fn fit_all(part: &mut PartOutcome<&'static str>, fitting: Vec<Fitting<&'static str>>) {
    for candidate in fitting {
        part.fits(candidate);
    }
}

fn fits(values: Vec<Value>, misses: &[f64]) -> Fitting<&'static str> {
    Fitting {
        values,
        closeness: Closeness::missing(misses),
        terms: UsedTerms::default(),
        verdicts: Vec::new(),
    }
}

fn ints(values: &[i64]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}

fn decisions(answered: Answered<&'static str>) -> Vec<(&'static str, Decision)> {
    match answered.answer {
        Compared::Answer(PartAnswer::Decisions(decisions)) => decisions,
        other => panic!("decisions, not {other:?}"),
    }
}

fn failure(answered: Answered<&'static str>) -> SolveFailure {
    match answered.answer {
        Compared::Answer(PartAnswer::Failure(failure)) => failure,
        other => panic!("a failure that covers the solve, not {other:?}"),
    }
}

fn not_unique(shown: [Value; 2]) -> Decision {
    Decision::NotDecided(Reason::NotUnique {
        shown: Box::new(shown),
    })
}

/// No candidate fits: each unknown has no value, a value and never a
/// failure (spec 2.7), with the constraints that turned candidates
/// down.
#[test]
fn none_fits_gives_each_unknown_no_value_fits() {
    let answered = decisions(answer(outcome(&[("a", D), ("b", R)])));
    let none_fits = Decision::NotDecided(Reason::NoValueFits {
        turned_down: Vec::new(),
        inner: None,
    });
    assert_eq!(answered, vec![("a", none_fits.clone()), ("b", none_fits)]);
}

#[test]
fn with_one_best_candidate_every_unknown_is_decided() {
    let mut part = outcome(&[("a", D), ("b", R)]);
    fit_all(
        &mut part,
        vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![
            ("a", pinned(Value::Int(3))),
            ("b", pinned(Value::length(0.005))),
        ]
    );
}

/// The best are the fitting candidates no fitting one beats: a closer
/// `==` beats a looser one, so a real unknown is decided by it.
#[test]
fn the_closest_fitting_candidate_is_the_best() {
    let mut part = outcome(&[("x", R)]);
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::length(0.01)], &[0.5]),
            fits(vec![Value::length(0.02)], &[]),
            fits(vec![Value::length(0.03)], &[0.9]),
        ],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![("x", pinned(Value::length(0.02)))]
    );
}

/// `not-unique-is-judged-unknown-by-unknown`'s shape: an unknown with
/// one value across the best is decided, one that differs is not unique
/// showing two best candidates that differ in it.
#[test]
fn not_unique_is_judged_unknown_by_unknown() {
    let mut part = outcome(&[("wall", D), ("n", D)]);
    fit_all(
        &mut part,
        vec![
            fits(ints(&[2, 1]), &[]),
            fits(ints(&[2, 1]), &[]),
            fits(ints(&[2, 3]), &[]),
        ],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![
            ("wall", pinned(Value::Int(2))),
            ("n", not_unique([Value::Int(1), Value::Int(3)])),
        ]
    );
}

/// A candidate the best beats takes no part in the judgement.
#[test]
fn a_fitting_candidate_that_is_not_best_makes_nothing_not_unique() {
    let mut part = outcome(&[("n", D)]);
    fit_all(
        &mut part,
        vec![fits(ints(&[1]), &[0.5]), fits(ints(&[2]), &[])],
    );
    assert_eq!(decisions(answer(part)), vec![("n", pinned(Value::Int(2)))]);
}

#[test]
fn an_unknown_of_other_sort_differing_across_the_best_is_not_unique() {
    let mut part = outcome(&[("label", UnknownSort::Other)]);
    let text = |text: &str| Value::String(text.to_owned());
    fit_all(
        &mut part,
        vec![fits(vec![text("a")], &[]), fits(vec![text("b")], &[])],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![("label", not_unique([text("a"), text("b")]))]
    );
}

/// A real unknown that differs across the best, no objective reading
/// it and no `==` separating its values, is the default's to choose
/// (spec 2.2, "Third"): its listed values with whether the candidate
/// holding every other unknown fits there, and its values left.
#[test]
fn a_real_unknown_differing_across_the_best_is_the_defaults() {
    let mut part = listed(
        &[("n", D), ("x", R)],
        vec![
            ints(&[1, 2]),
            [0.002, 0.004, 0.006, 0.008].map(Value::length).to_vec(),
        ],
    );
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::Int(1), Value::length(0.004)], &[]),
            fits(vec![Value::Int(1), Value::length(0.006)], &[]),
            fits(vec![Value::Int(2), Value::length(0.008)], &[0.5]),
        ],
    );
    let Compared::Default(ask) = answer(part).answer else {
        panic!("the default's to choose");
    };
    assert_eq!(
        ask.listed,
        vec![
            (Value::length(0.002), false),
            (Value::length(0.004), true),
            (Value::length(0.006), true),
            (Value::length(0.008), false),
        ]
    );
    assert_eq!(ask.left, vec![Value::length(0.004), Value::length(0.006)]);
    assert_eq!(
        ask.candidate(Value::length(0.005)),
        vec![Value::Int(1), Value::length(0.005)]
    );

    let stretch = Stretch {
        low: Value::length(0.003),
        high: Value::length(0.007),
    };
    let found = StretchAnswer::Midpoint {
        value: Value::length(0.005),
        stretch: stretch.clone(),
    };
    // The midpoint's check, judged whole: it meets no `==`, as the values
    // left do, so it is kept.
    let check = fits(vec![Value::Int(1), Value::length(0.005)], &[]);
    assert_eq!(
        ask.clone().answered(run(found, vec![check])),
        vec![
            ("n", pinned(Value::Int(1))),
            (
                "x",
                Decision::decided(
                    Value::length(0.005),
                    SettledBy::Default {
                        stretch: Box::new(stretch)
                    }
                )
            ),
        ]
    );
    // A run reaching an edge carries the trial of the fitting listed
    // value at that edge as its best point (leaf η #11843).
    let above = StretchAnswer::NoneFound {
        missing_bound: Side::Above,
        edge: Value::length(0.006),
    };
    assert_eq!(
        ask.clone().answered(run(above, Vec::new()))[1].1,
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::RangeEdge {
                edge: Edge::Upper,
                missing_bound: Side::Above,
            },
            tie: Vec::new(),
            best: test_point(),
        })
    );
    // A midpoint that did not fit carries its own trial, which the
    // finder asked for; with no such trial, no point is claimed.
    let broken = || StretchAnswer::MidpointDoesNotFit {
        midpoint: Value::length(0.005),
    };
    let midpoint_trial = FinderRun {
        tried: vec![(Value::length(0.005), Vec::new())],
        ..run(broken(), Vec::new())
    };
    assert_eq!(
        ask.clone().answered(midpoint_trial)[1].1,
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::MidpointDoesNotFit,
            tie: Vec::new(),
            best: test_point(),
        })
    );
    assert_eq!(
        ask.answered(run(broken(), Vec::new()))[1].1,
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::MidpointDoesNotFit,
            tie: Vec::new(),
            best: None,
        })
    );
}

/// Two real unknowns left open are the rooms search's (#12086), a
/// failure that covers the solve.
#[test]
fn two_real_unknowns_left_open_are_not_built_yet() {
    let mut part = outcome(&[("a", R), ("b", R)]);
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::length(0.002), Value::length(0.002)], &[]),
            fits(vec![Value::length(0.004), Value::length(0.002)], &[]),
            fits(vec![Value::length(0.002), Value::length(0.004)], &[]),
        ],
    );
    let failure = failure(answer(part));
    assert_eq!(
        failure,
        SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::SeveralTiedRealUnknowns
        }
    );
    assert_eq!(failure.task(), Some(12086));
}

/// A discrete unknown left open makes every unknown still open not
/// unique: the default never ranks candidates that differ in it. The
/// real one is shown by what the default takes with each value of the
/// discrete one held, one ask per holding in the order first held;
/// where the default took fewer than two differing values, by the
/// candidates left.
#[test]
fn a_discrete_unknown_left_open_leaves_a_real_one_open_not_unique() {
    let mut part = listed(
        &[("n", D), ("x", R)],
        vec![
            vec![Value::Int(1), Value::Int(2)],
            vec![Value::length(0.002), Value::length(0.004), Value::length(0.006)],
        ],
    );
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::Int(1), Value::length(0.004)], &[]),
            fits(vec![Value::Int(2), Value::length(0.006)], &[]),
            fits(vec![Value::Int(2), Value::length(0.004)], &[]),
        ],
    );
    let Compared::Shown(shown) = answer(part).answer else {
        panic!("the real unknown is shown by the default");
    };
    assert_eq!(shown.asks.len(), 1);
    let (at, asks) = &shown.asks[0];
    assert_eq!(*at, 1);
    let held: Vec<Vec<Value>> = asks.iter().map(|ask| ask.left.clone()).collect();
    assert_eq!(
        held,
        vec![
            vec![Value::length(0.004)],
            vec![Value::length(0.006), Value::length(0.004)]
        ]
    );
    let n = ("n", not_unique([Value::Int(1), Value::Int(2)]));
    assert_eq!(
        shown.clone().answered(vec![vec![None, Some(Value::length(0.005))]]),
        PartAnswer::Decisions(vec![
            n.clone(),
            ("x", not_unique([Value::length(0.004), Value::length(0.006)])),
        ])
    );
    assert_eq!(
        shown.answered(vec![vec![
            Some(Value::length(0.003)),
            Some(Value::length(0.005))
        ]]),
        PartAnswer::Decisions(vec![
            n,
            ("x", not_unique([Value::length(0.003), Value::length(0.005)])),
        ])
    );
}

fn objective(text: &str) -> ObjectiveLine {
    ObjectiveLine {
        writer: Writer::Below(vec![PathStep::Member(
            PathName::new("a").expect("an identifier"),
        )]),
        line: text.into(),
        sense: Sense::Minimize,
        in_braces_of: None,
    }
}

/// A term with the same value under every candidate, read directly by
/// `readers`.
fn flat_term(readers: &[&'static str]) -> TermReading<&'static str> {
    term_read(TermRead::Value(Value::Real(1.0)), readers)
}

/// The term of `minimize k`, read as `read` under a candidate, read
/// directly by `readers`.
fn term_read(read: TermRead, readers: &[&'static str]) -> TermReading<&'static str> {
    TermReading {
        used: UsedTerm {
            objective: objective("minimize k"),
            objective_at: 0,
            term: 0,
            text: None,
        },
        read,
        read_directly_by: readers.to_vec(),
    }
}

/// A real unknown a used term reads directly and leaves with several
/// values is not unique (2.2, "Third"); one it does not read directly is
/// the default's.
#[test]
fn a_real_unknown_an_objective_reads_directly_is_not_unique() {
    let with_readers = |readers: &[&'static str]| {
        let mut part = listed(
            &[("x", R)],
            vec![[0.002, 0.004, 0.006, 0.008].map(Value::length).to_vec()],
        );
        fit_all(
            &mut part,
            [0.004, 0.006]
                .map(|x| Fitting {
                    values: vec![Value::length(x)],
                    closeness: Closeness::missing(&[]),
                    terms: vec![flat_term(readers)].into(),
                    verdicts: Vec::new(),
                })
                .to_vec(),
        );
        answer(part)
    };
    let answered = with_readers(&["x"]);
    assert_eq!(
        answered
            .ranks
            .iter()
            .map(|rank| rank.did)
            .collect::<Vec<_>>(),
        vec![reify_eval_instances::RankDid::Flat]
    );
    assert_eq!(
        decisions(answered),
        vec![(
            "x",
            not_unique([Value::length(0.004), Value::length(0.006)])
        )]
    );
    assert!(matches!(with_readers(&[]).answer, Compared::Default(_)));
}

/// An objective inside an instance a trial could not enter reads its unknown
/// directly as one the trial read does (#13325): no term of it is known, so
/// the unknown keeps its values, and the default does not choose among them.
/// One no objective inside reads directly is the default's.
#[test]
fn a_real_unknown_an_unread_objective_reads_directly_is_not_unique() {
    let with_readers = |readers: &[&'static str]| {
        let mut part = listed(
            &[("x", R)],
            vec![[0.002, 0.004, 0.006, 0.008].map(Value::length).to_vec()],
        );
        let fitting = [0.004, 0.006].map(|x| Fitting {
            terms: UsedTerms {
                read: Vec::new(),
                unread: vec![UnreadTerms {
                    at: vec![PathStep::Member(PathName::new("o").expect("an identifier"))],
                    writer: None,
                    read_directly_by: readers.to_vec(),
                }],
            },
            ..fits(vec![Value::length(x)], &[])
        });
        fit_all(&mut part, fitting.to_vec());
        answer(part)
    };
    let answered = with_readers(&["x"]);
    assert_eq!(answered.ranks, Vec::new(), "no line was read");
    assert_eq!(
        decisions(answered),
        vec![(
            "x",
            not_unique([Value::length(0.004), Value::length(0.006)])
        )]
    );
    assert!(matches!(with_readers(&[]).answer, Compared::Default(_)));
}

/// The `==` comparison leaves a real unknown separate values where a
/// fitting candidate agreeing on every other unknown is less close:
/// not unique, and the default does not choose.
#[test]
fn a_real_unknown_the_equality_leaves_separate_values_is_not_unique() {
    let mut part = listed(
        &[("side", R)],
        vec![vec![
            Value::Real(-1.0),
            Value::Real(0.9999999999),
            Value::Real(1.0),
        ]],
    );
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::Real(-1.0)], &[]),
            fits(vec![Value::Real(0.9999999999)], &[0.5]),
            fits(vec![Value::Real(1.0)], &[]),
        ],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![("side", not_unique([Value::Real(-1.0), Value::Real(1.0)]))]
    );
}

/// A rank that conflicts stops the comparison: what has one value among
/// the candidates left is decided, the rest have the reason.
#[test]
fn a_rank_that_conflicts_gives_every_unknown_still_open_its_reason() {
    let mut part = outcome(&[("n", D), ("x", R)]);
    let low = objective("minimize len");
    let high = ObjectiveLine {
        sense: Sense::Maximize,
        ..objective("maximize h")
    };
    let reads = |line: &ObjectiveLine, value: f64| TermReading {
        used: UsedTerm {
            objective: line.clone(),
            objective_at: 0,
            term: 0,
            text: None,
        },
        read: TermRead::Value(Value::length(value)),
        read_directly_by: Vec::new(),
    };
    fit_all(
        &mut part,
        [(0.004, 0.004), (0.006, 0.006)]
            .map(|(len, h)| Fitting {
                values: vec![Value::Int(1), Value::length(len)],
                closeness: Closeness::missing(&[]),
                terms: vec![reads(&low, len), reads(&high, h)].into(),
                verdicts: Vec::new(),
            })
            .to_vec(),
    );
    let conflict = Decision::NotDecided(Reason::ObjectivesConflict {
        rank: 0,
        objectives: vec![low, high],
    });
    assert_eq!(
        decisions(answer(part)),
        vec![("n", pinned(Value::Int(1))), ("x", conflict)]
    );
}

/// A real unknown with one value across the best is decided though a
/// discrete one differs.
#[test]
fn a_real_unknown_with_one_value_across_the_best_is_decided() {
    let mut part = outcome(&[("n", D), ("x", R)]);
    fit_all(
        &mut part,
        vec![
            fits(vec![Value::Int(1), Value::length(0.004)], &[]),
            fits(vec![Value::Int(2), Value::length(0.004)], &[]),
        ],
    );
    assert_eq!(
        decisions(answer(part)),
        vec![
            ("n", not_unique([Value::Int(1), Value::Int(2)])),
            ("x", pinned(Value::length(0.004))),
        ]
    );
}

/// C4: a trial that showed nothing gives "none found", whatever other
/// candidates were turned down.
#[test]
fn a_trial_that_showed_nothing_with_no_fit_gives_none_found() {
    let mut part = outcome(&[("u", R)]);
    part.showed_nothing(
        ints(&[1]),
        ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        },
        Vec::new(),
    );
    let none_found = Decision::NotDecided(Reason::NoneFound {
        stopped_by: StoppedBy::NoCandidates,
        tie: Vec::new(),
        best: test_point(),
    });
    assert_eq!(decisions(answer(part)), vec![("u", none_found)]);
}

/// C4: an inner solve's own failure is the part's answer where nothing
/// fits, not "no value fits".
#[test]
fn a_trial_that_showed_an_inner_failure_with_no_fit_gives_that_failure() {
    let mut part = outcome(&[("u", R)]);
    let inner = SolveFailure::NotBuiltYet {
        kind: UnbuiltSolve::RealSearch,
    };
    part.showed_nothing(ints(&[1]), ShowsNothing::Failure(inner.clone()), Vec::new());
    assert_eq!(failure(answer(part)), inner);
}

// Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
/// C4: the outer solve may not count a candidate whose trial showed
/// nothing as not fitting. Its closeness is unknown, so it could be the
/// sole best, and deciding the candidate that fits could break C3: the
/// part answers the inner solve's own failure whatever fits.
#[test]
fn a_trial_that_showed_an_inner_failure_answers_that_failure_though_another_candidate_fits() {
    let mut part = outcome(&[("n", D)]);
    fit_all(&mut part, vec![fits(ints(&[2]), &[])]);
    let inner = SolveFailure::NotBuiltYet {
        kind: UnbuiltSolve::RealSearch,
    };
    part.showed_nothing(ints(&[1]), ShowsNothing::Failure(inner.clone()), Vec::new());
    assert_eq!(failure(answer(part)), inner);
}

// Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
/// C4: a trial whose inner solve answered "none found" shows nothing,
/// so every unknown of the part answers "none found" whatever fits.
#[test]
fn a_trial_that_showed_none_found_answers_none_found_though_another_candidate_fits() {
    let mut part = outcome(&[("a", D), ("b", R)]);
    fit_all(
        &mut part,
        vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
    );
    part.showed_nothing(
        vec![Value::Int(4), Value::length(0.005)],
        ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        },
        Vec::new(),
    );
    let none_found = Decision::NotDecided(Reason::NoneFound {
        stopped_by: StoppedBy::NoCandidates,
        tie: vec![],
        best: test_point(),
    });
    assert_eq!(
        decisions(answer(part)),
        vec![("a", none_found.clone()), ("b", none_found)]
    );
}

fn stopped_at(limit: u64) -> StoppedBy {
    StoppedBy::Setting {
        key: "discrete_combinations",
        value: limit,
    }
}

/// A search that stopped has not tried every candidate, so it cannot
/// claim a best: every unknown of the part answers "none found",
/// naming what stopped it, whatever fits.
#[test]
fn a_stopped_part_answers_none_found_naming_the_setting_whatever_fits() {
    let mut part = stopped(&[("a", D), ("b", R)], stopped_at(4));
    fit_all(
        &mut part,
        vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
    );
    let none_found = Decision::NotDecided(Reason::NoneFound {
        stopped_by: stopped_at(4),
        tie: Vec::new(),
        best: test_point(),
    });
    assert_eq!(
        decisions(answer(part)),
        vec![("a", none_found.clone()), ("b", none_found)]
    );
}

/// A part answered before the ranks, by a setting's stop or by a trial
/// that showed nothing (C4), records each rank its fitting candidates'
/// terms show as not reached, so a report can tell it from a part with
/// no objective; a part none of whose candidates fits records none.
#[test]
fn a_part_answered_before_the_ranks_records_them_not_reached() {
    let reading = |len: f64| Fitting {
        values: vec![Value::length(len)],
        closeness: Closeness::missing(&[]),
        terms: vec![flat_term(&[])].into(),
        verdicts: Vec::new(),
    };
    let not_reached = vec![reify_eval_instances::RankRecord {
        terms: vec![objective("minimize k")],
        did: reify_eval_instances::RankDid::NotReached,
    }];

    let mut part = stopped(&[("x", R)], stopped_at(2));
    fit_all(&mut part, vec![reading(0.004), reading(0.006)]);
    assert_eq!(answer(part).ranks, not_reached);

    let mut shown_nothing = outcome(&[("x", R)]);
    fit_all(&mut shown_nothing, vec![reading(0.004)]);
    shown_nothing.showed_nothing(
        vec![Value::length(0.006)],
        ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        },
        Vec::new(),
    );
    assert_eq!(answer(shown_nothing).ranks, not_reached);

    assert_eq!(answer(outcome(&[("x", R)])).ranks, Vec::new());
}

/// C4 is judged first: a trial that showed nothing gives the part its
/// answer though the search also stopped.
#[test]
fn a_trial_that_showed_nothing_outranks_the_stop() {
    let inner = SolveFailure::NotBuiltYet {
        kind: UnbuiltSolve::RealSearch,
    };
    let mut part = stopped(&[("n", D)], stopped_at(4));
    fit_all(&mut part, vec![fits(ints(&[2]), &[])]);
    part.showed_nothing(ints(&[1]), ShowsNothing::Failure(inner.clone()), Vec::new());
    assert_eq!(failure(answer(part)), inner);

    let mut part = stopped(&[("n", D)], stopped_at(4));
    part.showed_nothing(
        ints(&[3]),
        ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        },
        Vec::new(),
    );
    assert_eq!(
        decisions(answer(part)),
        vec![(
            "n",
            Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
                best: test_point(),
            })
        )]
    );
}

/// "None found" inside, stopped by `stopped_by`, tying no constraint.
fn inner_none_found(stopped_by: StoppedBy) -> ShowsNothing {
    ShowsNothing::NoneFound {
        stopped_by,
        tie: Vec::new(),
    }
}

/// "Not built yet" inside, naming the search `kind`.
fn inner_not_built(kind: UnbuiltSolve) -> ShowsNothing {
    ShowsNothing::Failure(SolveFailure::NotBuiltYet { kind })
}

/// The answer of a part of `unknowns` two of whose trials showed nothing,
/// `first`'s and then `second`'s, each its candidate's values with what it
/// showed; and the answer with the two trials run the other way round.
/// Which nothing a part answers never rests on the order its trials ran
/// (C5), so a test asserts the two are one answer.
fn both_orders(
    unknowns: &[(&'static str, UnknownSort)],
    first: (Vec<Value>, ShowsNothing),
    second: (Vec<Value>, ShowsNothing),
) -> [Answered<&'static str>; 2] {
    let run = |trials: [&(Vec<Value>, ShowsNothing); 2]| {
        let mut part = outcome(unknowns);
        for (values, nothing) in trials {
            part.showed_nothing(values.clone(), nothing.clone(), Vec::new());
        }
        answer(part)
    };
    [run([&first, &second]), run([&second, &first])]
}

/// The stop every unknown's "none found" names in `answered`.
fn the_stop(answered: Answered<&'static str>) -> StoppedBy {
    let stops: Vec<StoppedBy> = decisions(answered)
        .into_iter()
        .map(|(_, decision)| match decision {
            Decision::NotDecided(Reason::NoneFound { stopped_by, .. }) => stopped_by,
            other => panic!("\"none found\", not {other:?}"),
        })
        .collect();
    assert!(
        stops.windows(2).all(|pair| pair[0] == pair[1]),
        "every unknown names one stop: {stops:?}"
    );
    stops[0].clone()
}

// Reproduces #13046 (spec Part 3, C4 with C5; the check's reading 2).
/// Of two trials that showed nothing, a failure inside outranks a "none
/// found" inside, whichever ran first: the part answers the failure.
/// The "none found" is at the candidate first in value order, so the
/// kind, not the candidate, decides.
#[test]
fn a_failure_inside_outranks_a_none_found_inside_in_either_order() {
    let inner = SolveFailure::NotBuiltYet {
        kind: UnbuiltSolve::RealSearch,
    };
    for answered in both_orders(
        &[("n", D)],
        (ints(&[1]), inner_none_found(StoppedBy::NoCandidates)),
        (ints(&[2]), ShowsNothing::Failure(inner.clone())),
    ) {
        assert_eq!(failure(answered), inner);
    }
}

// Reproduces #13046 (C5).
/// Of two trials whose inner solves answered "none found" with different
/// stops, the part answers the stop of the candidate first in value
/// order, whichever ran first.
#[test]
fn of_two_none_found_the_first_candidate_in_value_order_gives_the_stop() {
    for answered in both_orders(
        &[("n", D)],
        (ints(&[2]), inner_none_found(StoppedBy::NoCandidates)),
        (ints(&[1]), inner_none_found(stopped_at(4))),
    ) {
        assert_eq!(the_stop(answered), stopped_at(4));
    }
}

// Reproduces #13046 (C5).
/// Of two trials whose inner solves answered different failures of
/// their own, the part answers the failure of the candidate first in
/// value order, whichever ran first.
#[test]
fn of_two_failures_the_first_candidate_in_value_order_gives_the_failure() {
    for answered in both_orders(
        &[("n", D)],
        (ints(&[2]), inner_not_built(UnbuiltSolve::DiscreteSearch)),
        (ints(&[1]), inner_not_built(UnbuiltSolve::RealSearch)),
    ) {
        assert_eq!(
            failure(answered),
            SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::RealSearch
            }
        );
    }
}

// Reproduces #13046 (C5).
/// The value order compares numbers by their value, not their text (9
/// before 10), and a part's values unknown by unknown in the part's
/// order: the first unknown that differs decides, so [1, 5] comes before
/// [1, 7] and [0, 9] before [1, 0]. Shown by the stop each carries.
#[test]
fn the_value_order_compares_numbers_by_value_and_unknowns_in_part_order() {
    for answered in both_orders(
        &[("n", D)],
        (ints(&[10]), inner_none_found(stopped_at(10))),
        (ints(&[9]), inner_none_found(stopped_at(9))),
    ) {
        assert_eq!(the_stop(answered), stopped_at(9));
    }
    let two = [("a", D), ("b", D)];
    for answered in both_orders(
        &two,
        (ints(&[1, 7]), inner_none_found(stopped_at(17))),
        (ints(&[1, 5]), inner_none_found(stopped_at(15))),
    ) {
        assert_eq!(the_stop(answered), stopped_at(15));
    }
    for answered in both_orders(
        &two,
        (ints(&[1, 0]), inner_none_found(stopped_at(10))),
        (ints(&[0, 9]), inner_none_found(stopped_at(9))),
    ) {
        assert_eq!(the_stop(answered), stopped_at(9));
    }
}

// Reproduces #13046 (spec Part 3, C4 with C5; PRD 5.8's C4 point).
/// The trial a part answers is kept whole, in either order: the
/// candidate's values and what its trial showed are one trial's, the
/// first in value order, never one trial's nothing with the other's
/// candidate. A test part's best point holds no values, and no verdict
/// can be built outside reify-eval-instances, so this reads the kept
/// trial itself; the solve's tests show its point named, values and
/// verdicts.
#[test]
fn the_trial_a_part_answers_is_kept_whole_in_either_order() {
    let trial = |n: i64| NothingShown {
        values: ints(&[n, 0]),
        nothing: inner_none_found(stopped_at(n as u64)),
        verdicts: Vec::new(),
    };
    for trials in [[trial(1), trial(2)], [trial(2), trial(1)]] {
        let mut part = outcome(&[("n", D), ("m", D)]);
        for shown in trials {
            part.showed_nothing(shown.values, shown.nothing, shown.verdicts);
        }
        assert_eq!(part.shows_nothing, Some(trial(1)));
    }
}

/// Fitting candidates are kept in the order their trials ran: an
/// unknown left not unique shows the first fitting value first.
#[test]
fn fitting_candidates_are_kept_in_the_order_tried() {
    let in_order = |first: i64, second: i64| {
        let mut part = outcome(&[("n", D)]);
        part.fits(fits(ints(&[first]), &[]));
        part.fits(fits(ints(&[second]), &[]));
        decisions(answer(part))
    };
    assert_eq!(
        in_order(3, 1),
        vec![("n", not_unique([Value::Int(3), Value::Int(1)]))]
    );
    assert_eq!(
        in_order(1, 3),
        vec![("n", not_unique([Value::Int(1), Value::Int(3)]))]
    );
}

/// What "no value fits" names comes from the best points of the
/// candidates turned down (leaf η #11843; `best_points`): a part whose
/// candidates were turned down by no named constraint, only by an
/// unnamed objection, names none.
#[test]
fn a_part_turned_down_only_unnamed_names_no_constraint() {
    let mut part = outcome(&[("n", D)]);
    part.turned_down(ints(&[1]), Vec::new(), true, Vec::new(), None);
    part.turned_down(ints(&[2]), Vec::new(), true, Vec::new(), None);
    assert_eq!(
        decisions(answer(part)),
        vec![(
            "n",
            Decision::NotDecided(Reason::NoValueFits {
                turned_down: Vec::new(),
                inner: None,
            })
        )]
    );
}

/// A stopped search whose part had no candidate tried reached no point,
/// so its "none found" carries none; one that tried a candidate carries
/// the point it reached, a turned-down one where none fit.
#[test]
fn a_stopped_part_carries_the_best_point_it_reached() {
    let none_found = |best| {
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: stopped_at(1),
            tie: Vec::new(),
            best,
        })
    };
    assert_eq!(
        decisions(answer(stopped(&[("n", D)], stopped_at(1)))),
        vec![("n", none_found(None))]
    );
    let mut part = stopped(&[("n", D)], stopped_at(1));
    part.turned_down(ints(&[1]), Vec::new(), true, Vec::new(), None);
    assert_eq!(
        decisions(answer(part)),
        vec![("n", none_found(test_point()))]
    );
}

fn mm(millimetres: f64) -> Value {
    Value::length(millimetres * 1e-3)
}

/// What the stretch finder found, `answer`, having checked `checked` (each
/// value it would give that fit, judged whole), its halving trials read
/// no verdict.
fn run(answer: StretchAnswer, checked: Vec<Fitting<&'static str>>) -> FinderRun<&'static str> {
    FinderRun {
        answer,
        tried: Vec::new(),
        checked,
    }
}

/// The candidate `x` at `millimetres`, reading no `==` and the term of
/// `minimize k`, not directly, as `read`.
fn reads(millimetres: f64, read: TermRead) -> Fitting<&'static str> {
    Fitting {
        values: vec![mm(millimetres)],
        closeness: Closeness::missing(&[]),
        terms: vec![term_read(read, &[])].into(),
        verdicts: Vec::new(),
    }
}

/// The default's ask for the one real unknown `x`, listed `listed`
/// (millimetres), of which `fitting` fit.
fn ask_for_x(listed_mm: &[f64], fitting: Vec<Fitting<&'static str>>) -> DefaultAsk<&'static str> {
    let mut part = listed(
        &[("x", R)],
        vec![listed_mm.iter().map(|&at| mm(at)).collect()],
    );
    fit_all(&mut part, fitting);
    match answer(part).answer {
        Compared::Default(ask) => ask,
        other => panic!("the default's to choose, not {other:?}"),
    }
}

/// The task's counterexample, as acceptance judged it: `x` listed -1, 0,
/// 2 and 3 mm, 0 and 2 mm fitting and meeting the `==` exactly.
fn exact_at_0_and_2() -> DefaultAsk<&'static str> {
    ask_for_x(
        &[-1.0, 0.0, 2.0, 3.0],
        vec![fits(vec![mm(0.0)], &[0.0]), fits(vec![mm(2.0)], &[0.0])],
    )
}

/// The stretch 0 to 2 mm, and its midpoint 1 mm, the finder's answer.
fn midpoint_of_0_to_2() -> (StretchAnswer, Decision) {
    let stretch = Stretch {
        low: mm(0.0),
        high: mm(2.0),
    };
    let decided = Decision::decided(
        mm(1.0),
        SettledBy::Default {
            stretch: Box::new(stretch.clone()),
        },
    );
    (
        StretchAnswer::Midpoint {
            value: mm(1.0),
            stretch,
        },
        decided,
    )
}

// Reproduces #13047 (specification 2.2, "First"; fix point 1).
/// The default's midpoint is given only where, put beside the candidates
/// the first two comparisons left, the `==` comparison keeps it: a
/// midpoint less close than 0 and 2 mm leaves them, not unique. One as
/// close, or reading no `==` at all (which compares as exact), is given.
#[test]
fn a_midpoint_less_close_than_the_values_left_leaves_them_not_unique() {
    let ask = exact_at_0_and_2();
    let (midpoint, decided) = midpoint_of_0_to_2();
    assert_eq!(
        ask.clone()
            .answered(run(midpoint.clone(), vec![fits(vec![mm(1.0)], &[0.5])])),
        vec![("x", not_unique([mm(0.0), mm(2.0)]))]
    );
    assert_eq!(
        ask.clone()
            .answered(run(midpoint.clone(), vec![fits(vec![mm(1.0)], &[0.0])])),
        vec![("x", decided.clone())]
    );
    assert_eq!(
        ask.answered(run(midpoint, vec![fits(vec![mm(1.0)], &[])])),
        vec![("x", decided)]
    );
}

// Reproduces #13047 (specification 2.2, "Second"; fix point 1).
/// The ranks judge the checked midpoint too: one a used term puts below
/// the values left leaves them, one it puts strictly above them is given,
/// and one under which the term is undetermined stops the rank, so the
/// values left stand.
#[test]
fn a_midpoint_a_used_term_puts_below_the_values_left_leaves_them() {
    let ask = ask_for_x(
        &[-1.0, 0.0, 2.0, 3.0],
        vec![
            reads(0.0, TermRead::Value(Value::Real(0.0))),
            reads(2.0, TermRead::Value(Value::Real(0.0))),
        ],
    );
    let (midpoint, decided) = midpoint_of_0_to_2();
    let checked = |read| run(midpoint.clone(), vec![reads(1.0, read)]);
    let left = vec![("x", not_unique([mm(0.0), mm(2.0)]))];
    assert_eq!(
        ask.clone()
            .answered(checked(TermRead::Value(Value::Real(1.0)))),
        left
    );
    assert_eq!(
        ask.clone()
            .answered(checked(TermRead::Value(Value::Real(-1.0)))),
        vec![("x", decided)]
    );
    assert_eq!(
        ask.answered(checked(TermRead::Undetermined { cause: vec![] })),
        left
    );
}

// Reproduces #13047 (fix point 1).
/// Two tied midpoints, each checked: where one is less close than the
/// values left, the values left stand; where both are as close, they are
/// not unique, both shown, as before.
#[test]
fn of_two_tied_midpoints_one_less_close_leaves_the_values_left() {
    let ask = exact_at_0_and_2();
    let tied = || StretchAnswer::TiedMidpoints([mm(0.5), mm(1.5)]);
    assert_eq!(
        ask.clone().answered(run(
            tied(),
            vec![fits(vec![mm(0.5)], &[0.0]), fits(vec![mm(1.5)], &[0.5])]
        )),
        vec![("x", not_unique([mm(0.0), mm(2.0)]))]
    );
    assert_eq!(
        ask.answered(run(
            tied(),
            vec![fits(vec![mm(0.5)], &[0.0]), fits(vec![mm(1.5)], &[0.0])]
        )),
        vec![("x", not_unique([mm(0.5), mm(1.5)]))]
    );
}

/// The ask of a part where only 0 mm of `x`'s listed -1, 0 and 3 mm fits,
/// no `==` read, a used term read not directly: the lone value bracketed
/// by values that do not fit goes to the default.
fn lone_at_0() -> DefaultAsk<&'static str> {
    ask_for_x(
        &[-1.0, 0.0, 3.0],
        vec![reads(0.0, TermRead::Value(Value::Real(0.0)))],
    )
}

/// A midpoint of the stretch around 0 mm, the term reading it 1.
fn worse_midpoint_beside_0() -> FinderRun<&'static str> {
    run(
        StretchAnswer::Midpoint {
            value: mm(0.25),
            stretch: Stretch {
                low: mm(-0.5),
                high: mm(1.0),
            },
        },
        vec![reads(0.25, TermRead::Value(Value::Real(1.0)))],
    )
}

// Reproduces #13047 (fix point 1).
/// Where the default was asked for a lone value bracketed by values that
/// do not fit, and its midpoint loses to that value, the value stands as
/// listed: decided, pinned, as the ranks gave it.
#[test]
fn a_lone_value_left_stands_as_listed_where_its_midpoint_loses() {
    let ask = lone_at_0();
    assert_eq!(
        ask.answered(worse_midpoint_beside_0()),
        vec![("x", pinned(mm(0.0)))]
    );
}

// Fix point 2 of #13047.
/// A midpoint whose own trial did not fit is "none found", whatever the
/// finder checked before it (the first of two tied midpoints, here less
/// close than the values left); most room and a run to an edge check
/// nothing and answer as before.
#[test]
fn a_midpoint_that_does_not_fit_is_none_found_whatever_was_checked() {
    let ask = exact_at_0_and_2();
    let broken = FinderRun {
        tried: vec![(mm(0.5), Vec::new()), (mm(1.5), Vec::new())],
        ..run(
            StretchAnswer::MidpointDoesNotFit { midpoint: mm(1.5) },
            vec![fits(vec![mm(0.5)], &[0.5])],
        )
    };
    assert_eq!(
        ask.clone().answered(broken),
        vec![(
            "x",
            Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::MidpointDoesNotFit,
                tie: Vec::new(),
                best: test_point(),
            })
        )]
    );
    let stretch = Stretch {
        low: mm(0.0),
        high: mm(2.0),
    };
    let most_room = StretchAnswer::MostRoom {
        value: mm(2.0),
        stretch: stretch.clone(),
    };
    assert_eq!(
        ask.clone().answered(run(most_room, Vec::new())),
        vec![(
            "x",
            Decision::decided(
                mm(2.0),
                SettledBy::Default {
                    stretch: Box::new(stretch)
                }
            )
        )]
    );
    let above = StretchAnswer::NoneFound {
        missing_bound: Side::Above,
        edge: mm(2.0),
    };
    assert_eq!(
        ask.answered(run(above, Vec::new())),
        vec![(
            "x",
            Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::RangeEdge {
                    edge: Edge::Upper,
                    missing_bound: Side::Above,
                },
                tie: Vec::new(),
                best: test_point(),
            })
        )]
    );
}

/// What the default takes under a holding of the other unknowns: the
/// midpoint where the comparisons keep it, the lone value left where that
/// stands, and nothing where several values stand or the finder claims no
/// value.
#[test]
fn what_the_default_takes_under_a_holding() {
    let ask = exact_at_0_and_2();
    let (midpoint, _) = midpoint_of_0_to_2();
    let kept = run(midpoint.clone(), vec![fits(vec![mm(1.0)], &[0.0])]);
    assert_eq!(ask.taken(&kept), Some(mm(1.0)));
    let loses = run(midpoint, vec![fits(vec![mm(1.0)], &[0.5])]);
    assert_eq!(ask.taken(&loses), None);
    assert_eq!(lone_at_0().taken(&worse_midpoint_beside_0()), Some(mm(0.0)));
    let most_room = StretchAnswer::MostRoom {
        value: mm(2.0),
        stretch: Stretch {
            low: mm(0.0),
            high: mm(2.0),
        },
    };
    assert_eq!(ask.taken(&run(most_room, Vec::new())), Some(mm(2.0)));
    let claims_none = [
        run(
            StretchAnswer::TiedMidpoints([mm(0.5), mm(1.5)]),
            vec![fits(vec![mm(0.5)], &[0.0]), fits(vec![mm(1.5)], &[0.0])],
        ),
        run(StretchAnswer::NotUnique([mm(0.0), mm(2.0)]), Vec::new()),
        run(
            StretchAnswer::NoneFound {
                missing_bound: Side::Below,
                edge: mm(0.0),
            },
            Vec::new(),
        ),
        run(
            StretchAnswer::MidpointDoesNotFit { midpoint: mm(1.0) },
            Vec::new(),
        ),
    ];
    for found in &claims_none {
        assert_eq!(ask.taken(found), None, "{:?}", found.answer);
    }
}

/// Two values left with equal room are listed values already tried: the
/// finder checked neither, so nothing is put beside the candidates left,
/// and they are not unique as the finder found them.
#[test]
fn two_values_left_with_equal_room_are_not_unique_unchecked() {
    let ask = exact_at_0_and_2();
    assert_eq!(
        ask.answered(run(
            StretchAnswer::NotUnique([mm(0.0), mm(2.0)]),
            Vec::new()
        )),
        vec![("x", not_unique([mm(0.0), mm(2.0)]))]
    );
}

/// The checks a run carries are the values its answer gives that the
/// finder checked, one each, in the order asked: a midpoint the solve
/// gave no check for is a fault, never a value given unjudged.
#[test]
#[should_panic(expected = "gives 1 value(s) it checked, and the run carries 0 check(s)")]
fn a_midpoint_whose_check_the_run_does_not_carry_is_refused() {
    let (midpoint, _) = midpoint_of_0_to_2();
    exact_at_0_and_2().answered(run(midpoint, Vec::new()));
}

/// As above, for tied midpoints, of which the run carries one check only.
#[test]
#[should_panic(expected = "gives 2 value(s) it checked, and the run carries 1 check(s)")]
fn tied_midpoints_whose_second_check_the_run_does_not_carry_are_refused() {
    let tied = run(
        StretchAnswer::TiedMidpoints([mm(0.5), mm(1.5)]),
        vec![fits(vec![mm(0.5)], &[0.0])],
    );
    exact_at_0_and_2().taken(&tied);
}

/// As above, where the run carries a check of another value than the one
/// its answer gives.
#[test]
#[should_panic(expected = "gives 1 value(s) it checked, and the run carries 1 check(s)")]
fn a_midpoint_whose_check_is_of_another_value_is_refused() {
    let (midpoint, _) = midpoint_of_0_to_2();
    exact_at_0_and_2().answered(run(midpoint, vec![fits(vec![mm(0.5)], &[0.0])]));
}
