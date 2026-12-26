//! The flat side: a kind standing at every instance's `solves` that,
//! through the public solve seam alone and before any trial, builds the
//! flat problem of each group of its instance's unknowns, and of each
//! single unknown of a group of two or more (a part short of its group),
//! and answers them as built. It decides nothing.
//!
//! Then, where it is given a grid listing every unknown of a group
//! (`grid.rs`), it opens a trial at each combination of the group's lists
//! as the reference does (`Trial::supposing`) and walks the group's part
//! asking measures (`trial_walk::walk_part`), answering every verdict the
//! walk read and, for each with a gap, whether the walk says the part can
//! affect a place it starts at. A part short of its group is not walked.
//!
//! Since the probe stands at every instance's `solves`, no unknown below
//! the owner is decided on its host: a place the part cannot affect whose
//! value an inner solve decides reads undefined there.

use std::fmt::Write as _;

use reify_eval_core::{Cx, Failure, Hash128, Kind, KindId, Outcome, Produced};
use reify_eval_instances::before_trial::{self, OwnProblem, OwnUnknown, ReadFailed};
use reify_eval_instances::flat_problem::{self, Flat, FlatFailed};
use reify_eval_instances::trial_walk::{self, Asks, Reading, Trial, VerdictSeen};
use reify_eval_instances::{MemberKinds, Registration, Supposed, UnknownName};

use crate::design::Design;
use crate::grid::{self, Grid, GridReader};
use crate::program::{path, quiet};

/// What the probe answers at one instance's `solves`.
#[derive(Debug, Clone)]
pub struct ProbeReport {
    /// Each group's part, in the relation's order, each followed by its
    /// single unknowns alone where it has two or more.
    pub parts: Vec<PartBuilt>,
}

/// One part and what building its flat problem gave.
#[derive(Debug, Clone)]
pub struct PartBuilt {
    /// The part's unknowns, in its group's order.
    pub unknowns: Vec<UnknownName>,
    /// The part is one unknown of a group of two or more.
    pub short_of_group: bool,
    pub flat: Result<Flat, FlatFailed>,
    /// Each trial the probe walked the part at.
    pub walked: Vec<WalkedPoint>,
}

/// One trial of a part, walked.
#[derive(Debug, Clone)]
pub struct WalkedPoint {
    /// Each part unknown's index into its list of the grid, in the part's
    /// order.
    pub indices: Vec<usize>,
    /// Every verdict the walk read, in the order read.
    pub verdicts: Vec<WalkedVerdict>,
}

/// A verdict the walk read, with the walk's own answer for its gap.
#[derive(Debug, Clone)]
pub struct WalkedVerdict {
    pub seen: VerdictSeen,
    /// Whether the part can affect some place its gap starts at
    /// (`Walked::part_can_affect`); none where it has no gap.
    pub part_can_affect_its_gap: Option<bool>,
}

pub struct Probe;

impl Kind for Probe {
    type Out = ProbeReport;
    const ID: KindId = KindId("flat-problem-check.probe");
    const VERSION: u32 = 3;

    async fn run(cx: &Cx) -> Produced<ProbeReport> {
        match built(cx).await {
            Ok(report) => Produced::Deterministic(Outcome::of(report)),
            Err(failed) => Produced::Deterministic(Outcome::Failure(Failure::BlockedBy {
                at: failed.at().clone(),
            })),
        }
    }

    fn content(out: &ProbeReport) -> Option<Hash128> {
        Some(Hash128::of_bytes(content_text(out).as_bytes()))
    }

    fn size(out: &ProbeReport) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.parts.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// Every part's flat problem, each built before any trial (after the
/// first trial a plain read is refused); then each group walked at every
/// combination of the grid's lists.
async fn built(cx: &Cx) -> Result<ProbeReport, ReadFailed> {
    let owner = before_trial::problem(cx).await?;
    let mut parts = Vec::new();
    let mut groups = Vec::new();
    for group in &owner.relation().groups {
        let part: Vec<OwnUnknown<'_>> = group
            .unknowns
            .iter()
            .filter_map(|name| owner.own(name))
            .collect();
        groups.push((parts.len(), part.clone()));
        parts.push(PartBuilt {
            unknowns: part.iter().map(OwnUnknown::name).collect(),
            short_of_group: false,
            flat: flat_problem::of_part(cx, &owner, &part).await,
            walked: Vec::new(),
        });
        if part.len() >= 2 {
            for single in &part {
                parts.push(PartBuilt {
                    unknowns: vec![single.name()],
                    short_of_group: true,
                    flat: flat_problem::of_part(cx, &owner, std::slice::from_ref(single)).await,
                    walked: Vec::new(),
                });
            }
        }
    }
    if let Some(grid) = grid::read(cx).await {
        for (at, part) in groups {
            parts[at].walked = walked(cx, &owner, &part, &grid).await;
        }
    }
    Ok(ProbeReport { parts })
}

/// The part `part` walked at every combination of its unknowns' lists in
/// `grid`; none where the grid lists some unknown of it nothing.
async fn walked(
    cx: &Cx,
    owner: &OwnProblem,
    part: &[OwnUnknown<'_>],
    grid: &Grid,
) -> Vec<WalkedPoint> {
    let Some(lists) = part
        .iter()
        .map(|unknown| grid.at(&unknown.step()))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    let mut points = Vec::new();
    for indices in combinations(&lists) {
        let supposed = part
            .iter()
            .zip(&lists)
            .zip(&indices)
            .map(|((unknown, values), &index)| {
                (*unknown, Supposed::Candidate(values[index].clone()))
            });
        let trial = Trial::supposing(cx, supposed);
        let asks = Asks {
            measures: true,
            terms: false,
        };
        let walk = trial_walk::walk_part(&trial, owner, part, asks, |_| false).await;
        drop(trial);
        let verdicts =
            walk.readings()
                .iter()
                .filter_map(|reading| match reading {
                    Reading::Verdict(verdict) => Some(WalkedVerdict {
                        seen: verdict.clone(),
                        part_can_affect_its_gap: verdict.gap.as_ref().map(|gap| {
                            gap.starts().iter().any(|start| walk.part_can_affect(start))
                        }),
                    }),
                    Reading::Structure(_) => None,
                })
                .collect();
        points.push(WalkedPoint { indices, verdicts });
    }
    points
}

/// Every combination of an index into each of `lists`, the last varying
/// fastest.
fn combinations<T>(lists: &[&[T]]) -> Vec<Vec<usize>> {
    lists.iter().fold(vec![Vec::new()], |partial, list| {
        partial
            .iter()
            .flat_map(|prefix| {
                (0..list.len()).map(move |index| {
                    let mut next = prefix.clone();
                    next.push(index);
                    next
                })
            })
            .collect()
    })
}

/// The report in words that do not hang on a map's order: every value and
/// place sorted.
fn content_text(out: &ProbeReport) -> String {
    let mut text = String::new();
    for part in &out.parts {
        let _ = write!(
            text,
            "{:?} {} {:?} ",
            part.unknowns, part.short_of_group, part.walked
        );
        match &part.flat {
            Err(failed) => {
                let _ = write!(text, "failed {failed:?};");
            }
            Ok(flat) => {
                let problem = flat.problem();
                let mut values: Vec<String> = problem
                    .values()
                    .iter()
                    .map(|(id, value)| format!("{id:?}={value:?}@{:?}", problem.cell_place(id)))
                    .collect();
                values.sort();
                let cells: Vec<String> = problem
                    .dependent_cells()
                    .iter()
                    .map(|(id, expr)| format!("{id:?}={expr:?}@{:?}", problem.cell_place(id)))
                    .collect();
                let _ = write!(
                    text,
                    "{:?} {:?} {:?} {:?} {:?} {cells:?} {values:?} {:?};",
                    flat.plain(),
                    flat.not_plain(),
                    flat.unentered(),
                    problem.autos(),
                    problem.constraints(),
                    problem.functions(),
                );
            }
        }
    }
    text
}

/// What the probe answered at the owner's `solves`, the design written
/// with `auto` loaded on a fresh host whose every `solves` is the probe,
/// with the design's grid; or why it could not be read.
pub fn probed(design: &Design) -> Result<ProbeReport, String> {
    let (mut host, loaded) = design.with_auto().loaded_on(
        Registration::new().kind::<Probe>().kind::<GridReader>(),
        &MemberKinds::built().with_solves(Probe::ID),
        vec![Grid::of(design).input()],
    )?;
    let solves = path(&format!("{}/solves", design.owner));
    let report = host
        .value_at::<ProbeReport>(&loaded, &solves)
        .ok_or_else(|| {
            format!(
                "`{solves}` answers no report: {:?}",
                host.answer(&loaded, &solves)
            )
        })?;
    quiet(&mut host)?;
    Ok((*report).clone())
}
