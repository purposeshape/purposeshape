//! The extents of the walks: which combinations of openers, fillings,
//! outcomes, sets of slots on trial, problems, readings, views and routes
//! each walk plays, as data, for the gate's walks and for the wider walks.
//! The gate's walks play the gate's outcomes (`Outcomes::TheGates`); the
//! wider walks and a wrong kind's one filling play every outcome.

use super::openers::Opener;
use super::problem::{Problems, SetsOnTrial};
use super::reading::{Reading, Views};
use super::route::{Requests, Route};
use super::template::{Family, Fillings, IntInput, KindOfFamily, Outcomes};
use super::walk::{Deciding, Extent, Line, OfTheFillings, Play, cases};

/// The most cases a wider walk plays: .claude/skills/eval-core-trial-truth/SKILL.md, "Run it".
pub const WIDER_CASES_AT_MOST: usize = 6_500;

/// Each set of slots on trial, each candidate alone, read in order, cold.
fn each_candidate_alone(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::Singles,
        deciding,
        plays: Play::cold(&[Problems::Alone], &[Reading::InOrder]),
    }
}

/// Every set of slots on trial; the problem in order read in every order,
/// and the problem reversed and doubled read in order; cold.
fn the_whole_domain(opener: Opener, deciding: Deciding) -> Line {
    let in_order = Play::cold(&[Problems::InOrder], &Reading::EVERY);
    let others = Play::cold(
        &[Problems::Reversed, Problems::Doubled],
        &[Reading::InOrder],
    );
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: in_order.into_iter().chain(others).collect(),
    }
}

/// Every set of slots on trial, the problem in order read in order, cold.
fn the_problem_in_order(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::cold(&[Problems::InOrder], &[Reading::InOrder]),
    }
}

/// The routes on which Q, every read of the family, is asked beside the
/// opener: after it, before it, and with it.
const AROUND_Q: [Route; 3] = [Route::AfterTheRest, Route::BeforeTheRest, Route::Together];

/// The gate's routes other than cold: those around Q; across an edit of
/// "i0" one up and one down, the requests left live; and across an edit of
/// an input no read reaches one up, the requests live and ended.
fn the_gates_routes() -> Vec<Route> {
    let i = Route::across_edits(&[IntInput::I], &[1, -1], &[Requests::Live]);
    let unreached = Route::across_edits(&[IntInput::OfTheFirstOnTrial], &[1], &Requests::EVERY);
    [AROUND_Q.to_vec(), i, unreached].concat()
}

/// Over the family's smallest fillings, every set of slots on trial, the
/// problem in order read in order, one view at a time, on each of
/// `routes`: what a route varies is what the core holds when the opener
/// is asked, not the shape of the design.
fn on_the_routes(opener: Opener, deciding: Deciding, routes: &[Route]) -> Line {
    let in_order = [Problems::InOrder];
    Line {
        opener,
        fillings: OfTheFillings::TheSmallest,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::each(&in_order, &[Reading::InOrder], Views::OneAtATime, routes),
    }
}

/// Over the family's smallest fillings, every set of slots on trial, the
/// problem in order read in order, views held together, cold.
fn views_held_together(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::TheSmallest,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::views_held(&[Problems::InOrder], &[Reading::InOrder]),
    }
}

/// The gate's extent for a probe family: the gate's fillings and outcomes;
/// each single
/// slot on trial, each candidate alone, read in order; `the_whole_domain`;
/// and over the smallest fillings, the problem in order on every route
/// but cold, and with views held together.
pub fn probe_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        outcomes: Outcomes::TheGates,
        lines: vec![
            each_candidate_alone(Opener::Probe, Deciding::Nothing),
            the_whole_domain(Opener::Probe, Deciding::Nothing),
            on_the_routes(Opener::Probe, Deciding::Nothing, &the_gates_routes()),
            views_held_together(Opener::Probe, Deciding::Nothing),
        ],
    }
}

/// Every route but cold: those around Q, and the edits of every int input
/// of `family` one up and one down, with the requests left live and ended.
fn every_route_but_cold(family: &Family) -> Vec<Route> {
    let edits = Route::across_edits(&family.int_inputs(), &[1, -1], &Requests::EVERY);
    [AROUND_Q.to_vec(), edits].concat()
}

/// Every route of `family`: cold, and `every_route_but_cold`.
fn every_route(family: &Family) -> Vec<Route> {
    [vec![Route::Cold], every_route_but_cold(family)].concat()
}

/// The lines of the whole wider extent by `opener` deciding by `deciding`:
/// every filling and every set on trial; every problem read in every order,
/// one view at a time on every route of `family`, and, where the opener can
/// hold its views together, with views held together, cold.
fn wider_lines(family: &Family, opener: Opener, deciding: Deciding) -> Vec<Line> {
    let line = |plays| Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays,
    };
    let routes = every_route(family);
    let one_at_a_time = Play::each(
        &Problems::EVERY,
        &Reading::EVERY,
        Views::OneAtATime,
        &routes,
    );
    let held = Play::views_held(&Problems::EVERY, &Reading::EVERY);
    let held = opener.holds_views_together().then(|| line(held));
    [line(one_at_a_time)].into_iter().chain(held).collect()
}

/// The whole wider extent for a probe family `family`: `wider_lines`.
fn probe_whole(family: &Family) -> Extent {
    Extent {
        fillings: Fillings::Every,
        outcomes: Outcomes::Every,
        lines: wider_lines(family, Opener::Probe, Deciding::Nothing),
    }
}

/// `line` over the fillings the family does not name its smallest.
fn over_the_rest(line: Line) -> Line {
    Line {
        fillings: OfTheFillings::TheRest,
        ..line
    }
}

/// Over the family's smallest fillings, every set of slots on trial, every
/// problem read in every order, one view at a time, cold.
fn every_problem_read_every_way(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::TheSmallest,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::cold(&Problems::EVERY, &Reading::EVERY),
    }
}

/// The lines of a narrowed wider extent by `opener` deciding by `deciding`:
/// over the fillings `family` does not name its smallest, the problem in
/// order read in order, cold; over its smallest, every problem read in
/// every order, cold, and the problem in order read in order on every route
/// but cold and with views held together.
fn narrowed_lines(family: &Family, opener: Opener, deciding: Deciding) -> Vec<Line> {
    vec![
        over_the_rest(the_problem_in_order(opener, deciding)),
        every_problem_read_every_way(opener, deciding),
        on_the_routes(opener, deciding, &every_route_but_cold(family)),
        views_held_together(opener, deciding),
    ]
}

/// The narrowed wider extent for a probe family `family`: `narrowed_lines`.
fn narrowed_probe(family: &Family) -> Extent {
    Extent {
        fillings: Fillings::Every,
        outcomes: Outcomes::Every,
        lines: narrowed_lines(family, Opener::Probe, Deciding::Nothing),
    }
}

/// The gate's extent for a solve family: under the reading solve, as the
/// probe family's gate with the first deciding list, and each other
/// deciding list on the problem in order read in order, cold; under the
/// toy solve, each deciding list on the problem in order. A deciding list
/// changes the decision and nothing a trial reads, so the routes and views
/// held together are played with the first only.
pub fn solve_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        outcomes: Outcomes::TheGates,
        lines: vec![
            each_candidate_alone(Opener::ReadingSolve, Deciding::TheFirst),
            the_whole_domain(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
            on_the_routes(
                Opener::ReadingSolve,
                Deciding::TheFirst,
                &the_gates_routes(),
            ),
            views_held_together(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ToySolve, Deciding::Every),
        ],
    }
}

/// The whole wider extent for a solve family `family`: `wider_lines` with
/// every deciding list, under the reading solve and under the toy solve.
fn solve_whole(family: &Family) -> Extent {
    let openers = [Opener::ReadingSolve, Opener::ToySolve];
    let lines = openers.map(|opener| wider_lines(family, opener, Deciding::Every));
    Extent {
        fillings: Fillings::Every,
        outcomes: Outcomes::Every,
        lines: lines.into_iter().flatten().collect(),
    }
}

/// The narrowed wider extent for a solve family `family`: `narrowed_lines`
/// under the reading solve with the first deciding list; and on every
/// filling, as the gate plays them, its other deciding lists and the toy
/// solve on each deciding list, the problem in order read in order, cold.
fn narrowed_solve(family: &Family) -> Extent {
    let first = narrowed_lines(family, Opener::ReadingSolve, Deciding::TheFirst);
    let others = [
        the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
        the_problem_in_order(Opener::ToySolve, Deciding::Every),
    ];
    Extent {
        fillings: Fillings::Every,
        outcomes: Outcomes::Every,
        lines: first.into_iter().chain(others).collect(),
    }
}

/// The wider extent of a family as one kind of family, and the cases a walk
/// over the family's whole extent as that kind plays.
struct Wider {
    whole_cases: usize,
    extent: Extent,
}

/// The wider extent of `family` as `kind`: its whole extent where a walk
/// over it plays at most `WIDER_CASES_AT_MOST` cases, else its narrowed one.
fn wider(family: &Family, kind: KindOfFamily) -> Wider {
    let (whole, narrowed): (Extent, fn(&Family) -> Extent) = match kind {
        KindOfFamily::Probe => (probe_whole(family), narrowed_probe),
        KindOfFamily::Solve => (solve_whole(family), narrowed_solve),
    };
    let whole_cases = cases(family, kind, &whole);
    let extent = match whole_cases <= WIDER_CASES_AT_MOST {
        true => whole,
        false => narrowed(family),
    };
    Wider {
        whole_cases,
        extent,
    }
}

/// The wider extent for a probe family `family`: `wider` as a probe family.
pub fn probe_wider(family: &Family) -> Extent {
    wider(family, KindOfFamily::Probe).extent
}

/// The wider extent for a solve family `family`: `wider` as a solve family.
pub fn solve_wider(family: &Family) -> Extent {
    wider(family, KindOfFamily::Solve).extent
}

/// The gate's extent for a probe family whose row needs no route but
/// `routes` beside cold: the gate's fillings and outcomes; each single slot
/// on trial,
/// each candidate alone, read in order; `the_whole_domain`; and over the
/// smallest fillings, the problem in order on each of `routes`.
pub fn probe_gate_cold_and(routes: &[Route]) -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        outcomes: Outcomes::TheGates,
        lines: vec![
            each_candidate_alone(Opener::Probe, Deciding::Nothing),
            the_whole_domain(Opener::Probe, Deciding::Nothing),
            on_the_routes(Opener::Probe, Deciding::Nothing, routes),
        ],
    }
}

/// The gate's extent for a solve family whose row needs no route but
/// `routes` beside cold: under the reading solve, as the probe family's
/// with the first deciding list, and each other deciding list on the
/// problem in order read in order, cold; under the toy solve, each
/// deciding list on the problem in order.
pub fn solve_gate_cold_and(routes: &[Route]) -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        outcomes: Outcomes::TheGates,
        lines: vec![
            each_candidate_alone(Opener::ReadingSolve, Deciding::TheFirst),
            the_whole_domain(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
            on_the_routes(Opener::ReadingSolve, Deciding::TheFirst, routes),
            the_problem_in_order(Opener::ToySolve, Deciding::Every),
        ],
    }
}

/// The first filling of a family, each candidate of a single slot alone,
/// read in order, cold, by `opener` with what `deciding` names: enough for
/// a wrong kind to show.
pub(super) fn one_filling(opener: Opener, deciding: Deciding) -> Extent {
    Extent {
        fillings: Fillings::TheFirst(1),
        outcomes: Outcomes::Every,
        lines: vec![each_candidate_alone(opener, deciding)],
    }
}

mod tests {
    use super::{WIDER_CASES_AT_MOST, Wider, wider};
    use crate::trial_truth::families::every_family;
    use crate::trial_truth::template::KindOfFamily;
    use crate::trial_truth::walk::cases;

    #[test]
    fn each_wider_walk_is_its_family_s_whole_where_that_fits_and_within_the_budget_otherwise() {
        let mut broken = Vec::new();
        for family in every_family() {
            for kind in [KindOfFamily::Probe, KindOfFamily::Solve] {
                let Wider {
                    whole_cases: whole,
                    extent,
                } = wider(&family, kind);
                let played = cases(&family, kind, &extent);
                let within = played <= WIDER_CASES_AT_MOST;
                let whole_where_it_fits = whole > WIDER_CASES_AT_MOST || played == whole;
                if !within || !whole_where_it_fits {
                    broken.push(format!(
                        "{}, as {}: plays {played} cases of the whole's {whole}",
                        family.name,
                        kind.in_words()
                    ));
                }
            }
        }
        assert!(
            broken.is_empty(),
            "each wider walk plays its family's whole where that is at most \
             {WIDER_CASES_AT_MOST} cases, and at most {WIDER_CASES_AT_MOST} otherwise:\n{}",
            broken.join("\n")
        );
    }
}
