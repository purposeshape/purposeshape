//! Every combination of a level's listed values worked out, each on a
//! fresh host given the source with a literal for each of the level's
//! slots: what each shows, and which of the level's unknowns are there.
//! An unknown written as a sub's argument (`sub a : Beam { len = auto }`)
//! has no site in the literal form; it is there where the parameter it
//! fills is.

use reify_core::{AutoAnchor, AutoSiteSegment, InstancePath, PathStep};
use reify_eval_instances::HostAnswer;

use crate::design::Design;
use crate::evidence::read::{self, Reading, Unjudged};
use crate::program::quiet;
use crate::trials::TermAt;

/// What every combination showed.
pub struct Shown {
    /// Each combination of the design's unknowns, with its reading.
    pub readings: Vec<(Vec<usize>, Reading)>,
    /// The design's unknowns whose cell is there, by index.
    pub present: Vec<usize>,
    /// Those whose cell is absent at every combination.
    pub absent: Vec<usize>,
}

/// `constraints` and `terms` read at every combination of `design`, a miss
/// read for each of `equalities`; could not be judged where a host cannot
/// be had, its core reports of itself, or an unknown is absent at some
/// combinations only.
pub fn shown(
    design: &Design,
    constraints: &[InstancePath],
    equalities: &[InstancePath],
    terms: &[TermAt],
) -> Result<Shown, Unjudged> {
    let owner = design.owner_path();
    let mut readings = Vec::new();
    let mut absent_at = Vec::new();
    for combination in design.combinations() {
        let at = |why: String| format!("at {}: {why}", design.describe(&combination));
        let (mut host, loaded) = design.at(&combination).loaded().map_err(at)?;
        absent_at.push(
            (0..design.unknowns.len())
                .map(|u| {
                    matches!(
                        host.answer(&loaded, &literal_cell(&design.unknown_path(u))),
                        Ok(HostAnswer::Absent)
                    )
                })
                .collect::<Vec<bool>>(),
        );
        let reading = read::read(&mut host, &loaded, &owner, constraints, equalities, terms);
        quiet(&mut host).map_err(at)?;
        readings.push((combination, reading));
    }
    let (present, absent) = split_by_presence(design, &absent_at)?;
    Ok(Shown {
        readings,
        present,
        absent,
    })
}

/// The design's present and absent unknowns; could not be judged where an
/// unknown is absent at some combinations only.
fn split_by_presence(
    design: &Design,
    absent_at: &[Vec<bool>],
) -> Result<(Vec<usize>, Vec<usize>), Unjudged> {
    let mut present = Vec::new();
    let mut absent = Vec::new();
    for u in 0..design.unknowns.len() {
        let count = absent_at.iter().filter(|row| row[u]).count();
        if count == 0 {
            present.push(u);
        } else if count == absent_at.len() {
            absent.push(u);
        } else {
            return Err(format!(
                "`{}` is absent at some of the level's combinations only",
                design.unknowns[u].slot
            ));
        }
    }
    Ok((present, absent))
}

/// Where the unknown at `at` is in the literal form: the parameter a sub's
/// argument `auto` fills, or `at` itself.
fn literal_cell(at: &InstancePath) -> InstancePath {
    let Some((PathStep::Auto(site), owner)) = at.steps().split_last() else {
        return at.clone();
    };
    let (AutoAnchor::Member { name, key: None }, [AutoSiteSegment::Argument(parameter)]) =
        (site.anchor(), site.segments())
    else {
        return at.clone();
    };
    let steps = owner
        .iter()
        .cloned()
        .chain([
            PathStep::Member(name.clone()),
            PathStep::Member(parameter.clone()),
        ])
        .collect();
    InstancePath::from_steps(at.root().clone(), steps)
        .unwrap_or_else(|error| panic!("the parameter `{at}` fills is a path: {error}"))
}
