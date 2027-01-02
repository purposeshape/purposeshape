//! Whether a `gap` or an `affected_by` row is met (PRD solve-on-the-core
//! 5.3; shared rule 9: the leaf that builds an answer writes its
//! comparison; leaf γ₂ #11837). Neither is one answer's, as
//! `relation_check` compares `counts` and `ties` apart.
//!
//! An `affected_by` row on a place is met by the relation of the instance
//! holding the place, which that instance's `problem` carries: the unknowns
//! that can affect the place, as paths from the row's root, are the row's,
//! as sets. A place the relation does not list is a miss naming it. Every
//! such row in the corpus is at a root, so the comparison composes nothing
//! upward. A place below a root that an input reaches is a miss naming
//! that input, never a row met by default.
//!
//! A `gap` row on a constraint is met by where the host finds the verdict's
//! gap starts (`Host::gap`): the places, as paths from the root, are the
//! row's, as sets.

use reify_core::{InstancePath, PathElement, PathStep};
use reify_eval_instances::affect::Place;
use reify_eval_instances::{DemandError, GapAnswer, HostAnswer};

use crate::evaluate_step::Answers;
use crate::relation_check::{joined, listed, problem_of};
use crate::relation_forms::Gap;

/// The `problem` path an `affected_by` row at `path` reads: that of the
/// instance holding its place; none where `path` names no place a gap can
/// start at.
pub fn problem_path(path: &InstancePath) -> Option<InstancePath> {
    held(path).map(|(instance, _)| problem_of(&instance))
}

/// How the relation misses the `affected_by` row at `path`, which names
/// `unknowns`; none where it meets it.
pub fn affected_by_mismatch(
    path: &InstancePath,
    unknowns: &[InstancePath],
    answers: &Answers,
) -> Option<String> {
    let Some((instance, steps)) = held(path) else {
        return Some(format!("`{path}` names no place where a gap can start"));
    };
    let problem = problem_of(&instance);
    let relation = match answers.get(&problem) {
        Some(Ok(HostAnswer::Problem(answer))) => &answer.relation,
        other => return Some(format!("`{problem}` answered {other:?}")),
    };
    let Some(listed_place) = relation
        .places
        .iter()
        .find(|held| place_is(&held.place, &steps))
    else {
        return Some(format!(
            "the relation of `{problem}` lists no place `{path}`"
        ));
    };
    let affected_by = &listed_place.affected_by;
    if !affected_by.inputs.is_empty() {
        return Some(format!(
            "`{path}` is affected through its instance's inputs {:?}, which this comparison does \
             not compose upward",
            affected_by.inputs
        ));
    }
    let found: Vec<InstancePath> = affected_by
        .unknowns
        .iter()
        .map(|unknown| joined(&instance, &unknown.typed()))
        .collect();
    (!same_set(&found, unknowns)).then(|| {
        format!(
            "the relation of `{problem}` has `{path}` affected by {}, not {}",
            listed(&found),
            listed(unknowns)
        )
    })
}

/// How the host's `answer` to where the gap of the verdict at `path`
/// starts misses the `gap` row `gap`; none where it meets it.
pub fn gap_mismatch(
    path: &InstancePath,
    gap: &Gap,
    answer: &Result<Option<GapAnswer>, DemandError>,
) -> Option<String> {
    let Ok(Some(found)) = answer else {
        return Some(format!(
            "expected the gap of `{path}` to start at {}, answered {answer:?}",
            listed(&gap.starts_at)
        ));
    };
    let root = InstancePath::from_steps(path.root().clone(), Vec::new())
        .unwrap_or_else(|error| panic!("`{path}`'s root is a path: {error}"));
    let starts: Vec<InstancePath> = found
        .starts_at
        .iter()
        .map(|steps| joined(&root, steps))
        .collect();
    (!same_set(&starts, &gap.starts_at)).then(|| {
        format!(
            "the gap of `{path}` starts at {}, not {}",
            listed(&starts),
            listed(&gap.starts_at)
        )
    })
}

/// The instance holding the place `path` names, and the place's steps
/// below it: a member, an unknown with no name or a constraint, one step;
/// an element of a list collection read by index, a forall block's
/// constraint about one element, or a constraint written in braces, two; and
/// such a block's written in braces, three.
fn held(path: &InstancePath) -> Option<(InstancePath, Vec<PathStep>)> {
    let steps = path.steps();
    let below = match steps {
        [
            ..,
            PathStep::Braces,
            PathStep::Constraint(_),
            PathStep::Element(_),
        ] => 3,
        [.., PathStep::Braces, PathStep::Constraint(_)]
        | [.., PathStep::Constraint(_), PathStep::Element(_)]
        | [
            ..,
            PathStep::Member(_),
            PathStep::Element(PathElement::Index(_)),
        ] => 2,
        [
            ..,
            PathStep::Member(_) | PathStep::Constraint(_) | PathStep::Auto(_),
        ] => 1,
        _ => return None,
    };
    let (instance, place) = steps.split_at(steps.len() - below);
    let instance = InstancePath::from_steps(path.root().clone(), instance.to_vec()).ok()?;
    Some((instance, place.to_vec()))
}

/// Whether the relation's `place` is the one at `steps` below its instance:
/// a forall block's verdict on a keyed entry is that entry's place, and on
/// any other element the block's.
fn place_is(place: &Place, steps: &[PathStep]) -> bool {
    match (place, steps) {
        (Place::Member(name), [PathStep::Member(at)]) => name == at,
        (Place::Element(name), [PathStep::Member(at), PathStep::Element(_)]) => name == at,
        (
            Place::Constraint(name),
            [
                block @ ..,
                PathStep::Element(PathElement::Index(_) | PathElement::SetMember(_)),
            ],
        ) => name.typed() == block,
        (Place::Constraint(name), steps) => name.typed() == steps,
        (Place::Auto(site), [PathStep::Auto(at)]) => site == at,
        _ => false,
    }
}

/// Whether `a` and `b` hold the same paths, each once.
fn same_set(a: &[InstancePath], b: &[InstancePath]) -> bool {
    once_each(a) && once_each(b) && a.len() == b.len() && a.iter().all(|path| b.contains(path))
}

/// Whether no path is in `paths` twice.
fn once_each(paths: &[InstancePath]) -> bool {
    paths
        .iter()
        .enumerate()
        .all(|(i, path)| !paths[..i].contains(path))
}

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathElement, PathStep};
    use reify_eval_instances::Settings;

    use super::{affected_by_mismatch, problem_path};
    use crate::evaluate_step::{BesidePaths, asked_fresh};
    use crate::ordered_answers::mm;
    use crate::relation_check::listed;
    use crate::scenario_builders::{compiled, in_entry, path};
    use crate::solving::{Solving, solve_kinds};

    /// In `Top`'s own body a forall block over a keyed collection whose entry
    /// "a" alone is given an unknown; one over a keyed collection given none,
    /// every verdict of which reads `v`; one over a list collection, and one
    /// over a set. In the braces of its sub, a block over the sub's own keyed
    /// collection, each entry of which is given an unknown of its own. No
    /// verdict reads two unknowns: that would tie them, and what can affect one
    /// of two tied unknowns can affect the other.
    const BLOCKS: &str = "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid { param x : Length = auto   param y : Length = auto   constraint x \
         >= 1mm   constraint y >= 1mm   sub ys : Keyed<Leaf> { \"a\" => { t = x }   \"b\" => { \
         t = y } } }\n\
         structure def Top { let u : Length = auto   let v : Length = auto   constraint u >= \
         1mm   constraint v >= 1mm\n\
         sub xs : Keyed<Leaf> { \"a\" => { t = u }   \"b\" => { t = 9mm } }\n\
         forall e in self.xs: constraint e.t <= 7mm\n\
         sub zs : Keyed<Leaf> { \"a\" => { t = 5mm } }\n\
         forall e in self.zs: constraint e.t <= v\n\
         sub ps : List<Leaf>   constraint ps.count == 2\n\
         forall p in self.ps: constraint p.t <= v\n\
         forall d in set{v, 9mm}: constraint d <= 7mm\n\
         sub m : Mid { forall e in ys: constraint e.t <= 7mm } }\n";

    /// How the relation of [`BLOCKS`]'s `Top`, or of the instance below it
    /// that holds the place, misses the row at `at` that names `unknowns`.
    fn missed(at: &InstancePath, unknowns: &[&str]) -> Option<String> {
        let (answers, _, reports) = asked_fresh(
            &compiled(BLOCKS),
            &[in_entry("Top")],
            &Settings::default(),
            &solve_kinds(),
            &Solving::default(),
            problem_path(at).iter(),
            &BesidePaths::default(),
        );
        assert!(reports.is_empty(), "{reports:?}");
        let unknowns: Vec<InstancePath> = unknowns.iter().map(|text| path(text)).collect();
        affected_by_mismatch(at, &unknowns, &answers)
    }

    /// A row on a keyed block's verdict is met by what can affect that entry's
    /// verdict, and one on the block by what every entry reads, in an
    /// instance's own body and in a sub's braces; a row on a verdict on an
    /// element the source does not name, a list collection's or a set's, by
    /// what can affect the block.
    #[test]
    fn an_affected_by_row_names_a_keyed_block_s_verdict_or_the_block() {
        for (at, unknowns) in [
            ("Top/constraint[2][\"a\"]", &["Top.u"][..]),
            ("Top/constraint[2][\"b\"]", &[]),
            ("Top/constraint[2]", &[]),
            ("Top/constraint[3][\"a\"]", &["Top.v"]),
            ("Top/constraint[3]", &["Top.v"]),
            ("Top.m/braces/constraint[0][\"a\"]", &["Top.m.x"]),
            ("Top.m/braces/constraint[0][\"b\"]", &["Top.m.y"]),
            ("Top.m/braces/constraint[0]", &[]),
            ("Top/constraint[4][0]", &["Top.v"]),
            ("Top/constraint[4][1]", &["Top.v"]),
            ("Top/constraint[4]", &["Top.v"]),
            ("Top/constraint[5]", &["Top.v"]),
        ] {
            assert_eq!(missed(&path(at), unknowns), None, "`{at}`");
        }
        let on_member = path("Top/constraint[5]")
            .then(PathStep::Element(PathElement::SetMember(
                mm(9.0).element_key(),
            )))
            .expect("an element may follow a constraint");
        assert_eq!(missed(&on_member, &["Top.v"]), None);
    }

    /// A row that names for one entry what only another is given is missed,
    /// naming what the relation has; and one on an entry the collection does
    /// not have is missed as no place, not met by the block.
    #[test]
    fn an_affected_by_row_on_another_entry_s_verdict_is_missed() {
        for (block, on_a, on_b) in [
            ("Top/constraint[2]", "Top.u", &[][..]),
            ("Top.m/braces/constraint[0]", "Top.m.x", &["Top.m.y"]),
        ] {
            let on = |key: &str| path(&format!("{block}[\"{key}\"]"));
            let why = missed(&on("b"), &[on_a])
                .unwrap_or_else(|| panic!("`{on_a}` cannot affect `{block}`'s verdict on \"b\""));
            let found: Vec<InstancePath> = on_b.iter().map(|text| path(text)).collect();
            let found = format!("affected by {}, not", listed(&found));
            assert!(why.contains(&found), "{why}");
            let why = missed(&on("c"), &[])
                .unwrap_or_else(|| panic!("`{block}` has no verdict on \"c\""));
            assert!(why.contains("lists no place"), "{why}");
        }
    }
}
