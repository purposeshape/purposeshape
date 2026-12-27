//! Every combination of a level's listed values worked out, each on a
//! fresh host given the source with a literal for each of the level's
//! slots: what each shows, and which of the level's unknowns are there.
//! An unknown written as a sub's argument, by name (`sub a : Beam { len =
//! auto }`) or by path (`sub m : Mid { leaf.t = auto }`), has no site in the
//! literal form; it is there where the parameter it fills is.

use reify_core::{AutoAnchor, AutoSiteSegment, InstancePath, PathStep};
use reify_eval_instances::HostAnswer;

use crate::design::Design;
use crate::evidence::read::{self, Reading, TermRead, Unjudged};
use crate::program::quiet;
use crate::trials::{Held, TermAt, Trial, worked_out_asking};

/// What every combination showed.
pub struct Shown {
    /// Every constraint inside the owner any combination found.
    pub constraints: Vec<InstancePath>,
    /// Every term of an objective inside the owner any combination found.
    pub terms: Vec<TermAt>,
    /// Each combination of the design's unknowns, with its reading of
    /// `constraints` and `terms`.
    pub readings: Vec<(Vec<usize>, Reading)>,
    /// The design's unknowns whose cell is there, by index.
    pub present: Vec<usize>,
    /// Those whose cell is absent at every combination.
    pub absent: Vec<usize>,
    /// The hosts made: one per combination, and one more for each
    /// combination at which a term has no value, to read it typed.
    pub hosts: usize,
}

/// Every combination of `design` worked out once, its constraints and
/// terms read, a miss read for each of `equalities`; could not be judged
/// where a host cannot be had, its core reports of itself, or an unknown is
/// absent at some combinations only.
pub fn shown(design: &Design, equalities: &[InstancePath]) -> Result<Shown, Unjudged> {
    let owner = design.owner_path();
    let (trials, asked) = worked_out_asking(design, |host, loaded, constraints| {
        let absent: Vec<bool> = (0..design.unknowns.len())
            .map(|u| {
                matches!(
                    host.answer(loaded, &literal_cell(&design.unknown_path(u))),
                    Ok(HostAnswer::Absent)
                )
            })
            .collect();
        (
            absent,
            read::read(host, loaded, &owner, constraints, equalities, &[]),
        )
    })?;
    let mut hosts = trials.trials.len();
    let mut readings = Vec::new();
    let mut absent_at = Vec::new();
    for (trial, (absent, reading)) in trials.trials.iter().zip(asked) {
        let terms = match held_terms(trial, &trials.terms) {
            Some(terms) => terms,
            None => {
                hosts += 1;
                terms_read_again(design, &trial.combination, &trials.terms)?
            }
        };
        absent_at.push(absent);
        readings.push((trial.combination.clone(), Reading { terms, ..reading }));
    }
    let (present, absent) = split_by_presence(design, &absent_at)?;
    Ok(Shown {
        constraints: trials.constraints,
        terms: trials.terms,
        readings,
        present,
        absent,
        hosts,
    })
}

/// Each term's value as the trial holds it; none where a term holds an
/// answer that is no value, which only a typed read tells apart.
fn held_terms(trial: &Trial, terms: &[TermAt]) -> Option<Vec<Result<TermRead, Unjudged>>> {
    terms
        .iter()
        .map(|term| match trial.terms.get(term) {
            Some(Held::Value(value)) => Some(read::term_value(value, term)),
            _ => None,
        })
        .collect()
}

/// `terms` read typed on a fresh host of the combination `combination`.
fn terms_read_again(
    design: &Design,
    combination: &[usize],
    terms: &[TermAt],
) -> Result<Vec<Result<TermRead, Unjudged>>, Unjudged> {
    let at = |why: String| format!("at {}: {why}", design.describe(combination));
    let (mut host, loaded) = design.at(combination).loaded().map_err(at)?;
    let reading = read::read(&mut host, &loaded, &design.owner_path(), &[], &[], terms);
    quiet(&mut host).map_err(at)?;
    Ok(reading.terms)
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
/// argument `auto` fills, through each sub its path names, or `at` itself.
fn literal_cell(at: &InstancePath) -> InstancePath {
    let Some((PathStep::Auto(site), owner)) = at.steps().split_last() else {
        return at.clone();
    };
    let AutoAnchor::Member { name, key: None } = site.anchor() else {
        return at.clone();
    };
    let arguments: Option<Vec<PathStep>> = site
        .segments()
        .iter()
        .map(|segment| match segment {
            AutoSiteSegment::Argument(name) => Some(PathStep::Member(name.clone())),
            AutoSiteSegment::Chain(_) | AutoSiteSegment::Placement => None,
        })
        .collect();
    let Some(arguments) = arguments else {
        return at.clone();
    };
    let steps = owner
        .iter()
        .cloned()
        .chain([PathStep::Member(name.clone())])
        .chain(arguments)
        .collect();
    InstancePath::from_steps(at.root().clone(), steps)
        .unwrap_or_else(|error| panic!("the parameter `{at}` fills is a path: {error}"))
}

/// An argument's unknown is read at the parameter it fills, whether it is
/// written by name or by path; a named unknown at its own path.
#[test]
fn an_argument_s_unknown_is_read_at_the_parameter_it_fills() {
    use crate::program::path;
    for (at, cell) in [
        ("Asm.u", "Asm.u"),
        ("Asm/auto[d.t]", "Asm.d.t"),
        ("Top/auto[m.leaf.t]", "Top.m.leaf.t"),
        ("Asm.s/auto[top.m.leaf.t]", "Asm.s.top.m.leaf.t"),
    ] {
        assert_eq!(literal_cell(&path(at)), path(cell), "`{at}`");
    }
}
