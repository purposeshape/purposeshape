//! The flat side: a kind standing at every instance's `solves` that,
//! through the public solve seam alone and before any trial, builds the
//! flat problem of each group of its instance's unknowns, and of each
//! single unknown of a group of two or more (a part short of its group),
//! and answers them as built. It decides nothing.
//!
//! Since the probe stands at every instance's `solves`, no unknown below
//! the owner is decided on its host: a place the part cannot affect whose
//! value an inner solve decides reads undefined there.

use std::fmt::Write as _;

use reify_eval_core::{Cx, Failure, Hash128, Kind, KindId, Outcome, Produced};
use reify_eval_instances::before_trial::{self, OwnUnknown, ReadFailed};
use reify_eval_instances::flat_problem::{self, Flat, FlatFailed};
use reify_eval_instances::{MemberKinds, Registration, UnknownName};

use crate::design::Design;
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
}

pub struct Probe;

impl Kind for Probe {
    type Out = ProbeReport;
    const ID: KindId = KindId("flat-problem-check.probe");
    const VERSION: u32 = 1;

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

/// Every part's flat problem, each built before any trial.
async fn built(cx: &Cx) -> Result<ProbeReport, ReadFailed> {
    let owner = before_trial::problem(cx).await?;
    let mut parts = Vec::new();
    for group in &owner.relation().groups {
        let part: Vec<OwnUnknown<'_>> = group
            .unknowns
            .iter()
            .filter_map(|name| owner.own(name))
            .collect();
        parts.push(PartBuilt {
            unknowns: part.iter().map(OwnUnknown::name).collect(),
            short_of_group: false,
            flat: flat_problem::of_part(cx, &owner, &part).await,
        });
        if part.len() >= 2 {
            for single in &part {
                parts.push(PartBuilt {
                    unknowns: vec![single.name()],
                    short_of_group: true,
                    flat: flat_problem::of_part(cx, &owner, std::slice::from_ref(single)).await,
                });
            }
        }
    }
    Ok(ProbeReport { parts })
}

/// The report in words that do not hang on a map's order: every value and
/// place sorted.
fn content_text(out: &ProbeReport) -> String {
    let mut text = String::new();
    for part in &out.parts {
        let _ = write!(text, "{:?} {} ", part.unknowns, part.short_of_group);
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
/// with `auto` loaded on a fresh host whose every `solves` is the probe;
/// or why it could not be read.
pub fn probed(design: &Design) -> Result<ProbeReport, String> {
    let (mut host, loaded) = design.with_auto().loaded_on(
        Registration::new().kind::<Probe>(),
        &MemberKinds::built().with_solves(Probe::ID),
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
