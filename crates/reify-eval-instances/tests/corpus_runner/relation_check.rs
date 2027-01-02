//! Whether a `counts` or `ties` row is met (PRD solve-on-the-core 5.3 and
//! 5.11; shared rule 9: the leaf that builds an answer writes its
//! comparison; leaf γ₁ #11836). Both are rows on an unknown's path, and
//! neither is one answer's: each is compared against the relation its
//! owner's `problem` carries. Each constraint a row names is first found in
//! the problem of the instance that holds it, so a misspelt row is a
//! mismatch rather than a row met by default.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::affect::{ProblemRelation, Reach, Reached};
use reify_eval_instances::{AnswerFailure, HostAnswer};

use crate::evaluate_step::Answers;
use crate::relation_forms::{Counts, Ties};

/// The `problem` paths a `counts` or `ties` row at `path`, naming
/// `constraints`, reads: its owner's; for a constraint below the owner,
/// that of each instance on the way to the one whose own constraint it is,
/// whose parent names it; and that instance's own, which lists it.
pub fn problem_paths(path: &InstancePath, constraints: &[&InstancePath]) -> Vec<InstancePath> {
    let Some(owner) = owner_of(path) else {
        return Vec::new();
    };
    let mut paths = vec![problem_of(&owner)];
    for constraint in constraints {
        let Some(below) = below_owner(&owner, constraint) else {
            continue;
        };
        for end in instance_ends(below) {
            let at = InstancePath::from_steps(
                owner.root().clone(),
                owner.steps().iter().chain(&below[..end]).cloned().collect(),
            )
            .unwrap_or_else(|error| panic!("a prefix of `{constraint}` is a path: {error}"));
            let problem = problem_of(&at);
            if !paths.contains(&problem) {
                paths.push(problem);
            }
        }
    }
    paths
}

/// How the relation misses the `counts` row at `path`; none where it meets
/// it.
pub fn counts_mismatch(path: &InstancePath, counts: &Counts, answers: &Answers) -> Option<String> {
    let reach = match unknown_reach(path, answers) {
        Ok((_, _, reach)) => reach,
        Err(why) => return Some(why),
    };
    let owner = owner_of(path).expect("an unknown's reach was read, so it has an owner");
    let mut missed = Vec::new();
    for (constraint, expected) in counts
        .constraints
        .iter()
        .map(|constraint| (constraint, true))
        .chain(counts.not.iter().map(|constraint| (constraint, false)))
    {
        if let Err(why) = listed_constraint(&owner, constraint, answers) {
            missed.push(why);
            continue;
        }
        match counts_for(&reach, &owner, constraint, answers) {
            Ok(found) if found == expected => {}
            Ok(found) => missed.push(format!(
                "`{constraint}` {} for it",
                if found { "counts" } else { "does not count" }
            )),
            Err(why) => missed.push(why),
        }
    }
    (!missed.is_empty()).then(|| {
        format!(
            "the relation of `{}` misses the counts row: {}",
            problem_of(&owner),
            missed.join("; ")
        )
    })
}

/// How the relation misses the `ties` row at `path`; none where it meets
/// it.
pub fn ties_mismatch(path: &InstancePath, ties: &Ties, answers: &Answers) -> Option<String> {
    let (owner, relation) = match owner_relation(path, answers) {
        Ok(read) => read,
        Err(why) => return Some(why),
    };
    let last: Vec<PathStep> = path.steps().last().cloned().into_iter().collect();
    let Some(group) = relation.groups.iter().find(|group| {
        group
            .unknowns
            .iter()
            .any(|unknown| unknown.typed().as_slice() == last.as_slice())
    }) else {
        return Some(format!(
            "`{}` lists no unknown `{path}` in a group",
            problem_of(&owner)
        ));
    };
    let grouped: Vec<InstancePath> = group
        .unknowns
        .iter()
        .map(|unknown| joined(&owner, &unknown.typed()))
        .collect();
    let mut missed = Vec::new();
    let same_set = grouped.len() == ties.unknowns.len()
        && ties
            .unknowns
            .iter()
            .all(|unknown| grouped.contains(unknown));
    if !same_set {
        missed.push(format!(
            "its group is {}, not {}",
            listed(&grouped),
            listed(&ties.unknowns)
        ));
    }
    for by in &ties.by {
        if let Err(why) = listed_constraint(&owner, by, answers) {
            missed.push(why);
            continue;
        }
        let mut tied = 0;
        for unknown in &group.unknowns {
            let Some(reach) = relation.of_unknown(unknown) else {
                continue;
            };
            match counts_for(reach, &owner, by, answers) {
                Ok(true) => tied += 1,
                Ok(false) => {}
                Err(why) => missed.push(why),
            }
        }
        if tied < 2 {
            missed.push(format!("`{by}` counts for {tied} of its group's unknowns"));
        }
    }
    (!missed.is_empty()).then(|| {
        format!(
            "the relation of `{}` misses the ties row: {}",
            problem_of(&owner),
            missed.join("; ")
        )
    })
}

/// The owner of the unknown at `path`: its path less its last step, a
/// member or an `auto` site; none for any other path.
fn owner_of(path: &InstancePath) -> Option<InstancePath> {
    let (last, before) = path.steps().split_last()?;
    matches!(last, PathStep::Member(_) | PathStep::Auto(_))
        .then(|| InstancePath::from_steps(path.root().clone(), before.to_vec()).ok())
        .flatten()
}

pub fn problem_of(instance: &InstancePath) -> InstancePath {
    instance
        .then(PathStep::Problem)
        .unwrap_or_else(|error| panic!("`{instance}` has a problem: {error}"))
}

pub fn joined(instance: &InstancePath, steps: &[PathStep]) -> InstancePath {
    InstancePath::from_steps(
        instance.root().clone(),
        instance.steps().iter().chain(steps).cloned().collect(),
    )
    .unwrap_or_else(|error| panic!("a step below `{instance}` is a path: {error}"))
}

pub fn listed(paths: &[InstancePath]) -> String {
    let texts: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
    format!("[{}]", texts.join(", "))
}

/// The steps of `path` below `instance`; none where it is not below it.
fn below_owner<'p>(instance: &InstancePath, path: &'p InstancePath) -> Option<&'p [PathStep]> {
    (path.root() == instance.root() && path.steps().starts_with(instance.steps()))
        .then(|| &path.steps()[instance.steps().len()..])
}

/// The lengths of the prefixes of `below`, a constraint's steps below an
/// owner, that end an instance on the way to the constraint's own
/// instance, that one included: each instance is a member, with a made
/// site or an element after it, or a connector.
fn instance_ends(below: &[PathStep]) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut at = 0;
    while at < below.len() {
        match &below[at] {
            PathStep::Member(_) => {
                at += 1;
                while matches!(
                    below.get(at),
                    Some(PathStep::Made(_) | PathStep::Element(_))
                ) {
                    at += 1;
                }
                ends.push(at);
            }
            PathStep::Connect(_) => {
                at += 1;
                ends.push(at);
            }
            _ => break,
        }
    }
    ends
}

/// Whether `constraint`, which a row at an unknown of `owner` names, is a
/// constraint: one the problem of the instance holding it lists, its own
/// or its braces', or an element of one; or why not.
///
/// On a host with no solve kinds, two instances answer no problem: one
/// whose presence an unknown can affect (its presence is undetermined),
/// and a made instance whose making reads an unknown (blocked). Inside
/// either, only the instance is checked: its parent's relation must reach
/// it, or reach whole a member holding it; the constraint's number cannot
/// be checked there. On a host that
/// solves, both answer their problems, and the number is checked.
fn listed_constraint(
    owner: &InstancePath,
    constraint: &InstancePath,
    answers: &Answers,
) -> Result<(), String> {
    let below = below_owner(owner, constraint)
        .ok_or_else(|| format!("`{constraint}` is not below `{owner}`"))?;
    let ends = instance_ends(below);
    let end = ends.last().copied().unwrap_or(0);
    let holder = joined(owner, &below[..end]);
    let local = &below[end..];
    let problem = problem_of(&holder);
    match answers.get(&problem) {
        Some(Ok(HostAnswer::Problem(answer))) => answer
            .constraints
            .iter()
            .any(|listed| local.starts_with(&listed.at))
            .then_some(())
            .ok_or_else(|| format!("`{constraint}` names no constraint `{problem}` lists")),
        Some(Ok(HostAnswer::Failed(
            AnswerFailure::PresenceUndetermined(_) | AnswerFailure::Blocked,
        ))) if end > 0 => {
            let start = ends.iter().rev().nth(1).copied().unwrap_or(0);
            let parent = joined(owner, &below[..start]);
            let steps = &below[start..end];
            let relation = relation_at(&parent, answers)?;
            let reaches = relation
                .unknowns
                .iter()
                .map(|unknown| &unknown.reach)
                .chain(relation.inputs.iter().map(|input| &input.reach));
            reaches
                .flat_map(|reach| &reach.below)
                .any(|reached| {
                    reached.steps == steps
                        || (reached.reached == Reached::Whole && steps.starts_with(&reached.steps))
                })
                .then_some(())
                .ok_or_else(|| {
                    format!(
                        "`{constraint}` names no constraint: `{problem}` answers no problem, \
                         and `{}` reaches no instance there",
                        problem_of(&parent)
                    )
                })
        }
        Some(Ok(other)) => Err(format!(
            "`{constraint}` names no constraint: `{problem}` answered {other:?}"
        )),
        Some(Err(error)) => Err(format!("`{problem}` cannot be asked: {error}")),
        None => Err(format!("`{problem}` was not asked")),
    }
}

/// The relation the problem of `path`'s owner carries, or why it cannot
/// be read.
fn owner_relation(
    path: &InstancePath,
    answers: &Answers,
) -> Result<(InstancePath, ProblemRelation), String> {
    let owner = owner_of(path).ok_or_else(|| format!("`{path}` is no unknown's path"))?;
    let relation = relation_at(&owner, answers)?;
    Ok((owner, relation))
}

/// The relation of the instance at `instance`, read from its problem's
/// answer.
fn relation_at(instance: &InstancePath, answers: &Answers) -> Result<ProblemRelation, String> {
    let problem = problem_of(instance);
    match answers.get(&problem) {
        Some(Ok(HostAnswer::Problem(answer))) => Ok(answer.relation.clone()),
        Some(Ok(other)) => Err(format!(
            "`{problem}` answered {other:?}, so its relation cannot be read"
        )),
        Some(Err(error)) => Err(format!("`{problem}` cannot be asked: {error}")),
        None => Err(format!("`{problem}` was not asked")),
    }
}

/// The owner, its relation and the reach of the unknown at `path`.
fn unknown_reach(
    path: &InstancePath,
    answers: &Answers,
) -> Result<(InstancePath, ProblemRelation, Reach), String> {
    let (owner, relation) = owner_relation(path, answers)?;
    let last = path
        .steps()
        .last()
        .expect("an unknown's path has a last step");
    let reach = relation
        .unknowns
        .iter()
        .find(|listed| listed.unknown.typed() == std::slice::from_ref(last))
        .map(|listed| listed.reach.clone())
        .ok_or_else(|| format!("`{}` lists no unknown `{path}`", problem_of(&owner)))?;
    Ok((owner, relation, reach))
}

/// Whether the relation's `named` is the constraint at `constraint`, or the
/// two are a forall block and a verdict of it: a row names a block for any
/// verdict of it, and the relation names one so whose elements the source does
/// not name.
fn names(named: &[PathStep], constraint: &[PathStep]) -> bool {
    let block_of = |steps: &[PathStep]| match steps {
        [block @ .., PathStep::Element(_)] if matches!(block, [.., PathStep::Constraint(_)]) => {
            Some(block.to_vec())
        }
        _ => None,
    };
    named == constraint
        || block_of(named).is_some_and(|block| block == constraint)
        || block_of(constraint).is_some_and(|block| block == named)
}

/// Whether `constraint` counts for what reaches `reach` from the instance
/// at `at`: named there, inside an instance reached whole, or, for one
/// further down, through the inputs of an instance below, by that
/// instance's own relation. A constraint of an instance below's own is
/// named where it counts, so it is not looked for in that instance.
fn counts_for(
    reach: &Reach,
    at: &InstancePath,
    constraint: &InstancePath,
    answers: &Answers,
) -> Result<bool, String> {
    let Some(below) = below_owner(at, constraint) else {
        return Err(format!("`{constraint}` is not below `{at}`"));
    };
    if reach
        .constraints
        .iter()
        .any(|named| names(&named.typed(), below))
    {
        return Ok(true);
    }
    for reached in &reach.below {
        if !below.starts_with(&reached.steps) {
            continue;
        }
        let inputs = match &reached.reached {
            Reached::Whole => return Ok(true),
            Reached::Inputs(inputs) => inputs,
        };
        let rest = &below[reached.steps.len()..];
        if !starts_an_instance(rest) {
            continue;
        }
        let child = joined(at, &reached.steps);
        let relation = relation_at(&child, answers)?;
        for input in inputs {
            if let Some(inner) = relation.of_input(input)
                && counts_for(inner, &child, constraint, answers)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether `steps` go into an instance below before reaching a
/// constraint: a member or a connector first.
fn starts_an_instance(steps: &[PathStep]) -> bool {
    matches!(
        steps.first(),
        Some(PathStep::Member(_) | PathStep::Connect(_))
    )
}

#[cfg(test)]
mod tests {
    use reify_core::InstancePath;
    use reify_eval_instances::{HostAnswer, Settings};

    use super::{counts_mismatch, problem_paths, ties_mismatch};
    use crate::answer_check;
    use crate::evaluate_step::{
        Answers, Beside, BesidePaths, answer_problems, asked_fresh, demanded,
    };
    use crate::expectation::Form;
    use crate::relation_forms::{Counts, Ties};
    use crate::scenario_builders::{compiled, in_entry, path};

    /// owner-constraint-reads-child-member-the-unknown-cannot-affect, a
    /// constraint two levels below an owner's unknown, left-out-constraint-
    /// still-ties, and a problem that refuses.
    const SOURCE: &str = "structure def Plate { param t : Length   param w : Length = 1mm   \
                          constraint w >= 2mm }\n\
         structure def AsmS { let u : Length = auto   constraint u == 20mm   sub d : Plate { t \
         = u }   constraint self.d.t <= 30mm   constraint self.d.w >= 2mm }\n\
         structure def AsmV { let u : Length = auto   constraint u == 20mm   let d = Plate(t: \
         u)   constraint d.t <= 30mm   constraint d.w >= 2mm }\n\
         structure def Pair { param p : Length   param q : Length = 1mm   param c : Length = \
         1mm   constraint p + q <= 10mm   constraint c >= 0mm }\n\
         structure def Mid { param a : Length   param b : Length = 2mm   sub x : Pair { p = a   \
         q = b } }\n\
         structure def Deep { let u : Length = auto   constraint u >= 1mm   sub m : Mid { a = u \
         } }\n\
         structure def Tie {\n    param load : Force\n    let a : Length = auto\n    let b \
         : Length = auto\n    constraint a >= 5mm\n    constraint a <= 3mm\n    constraint b == \
         7mm\n    constraint load / (a * b) <= 200MPa\n}\n\
         structure def Loose { let u : Length = auto   constraint u >= 1mm   constraint \
         Plate(t: auto).w >= 1mm }\n\
         structure def Gate { let u : Length = auto   constraint u >= 1mm   sub d : Plate \
         where u > 2mm { t = 3mm } }\n\
         structure def Keys { let u : Length = auto   let v : Length = auto   sub xs : \
         Keyed<Plate> { \"a\" => { t = u }   \"b\" => { t = 9mm } }   forall e in self.xs: \
         constraint e.t <= 7mm   forall e in self.xs: constraint e.t <= v   constraint v >= \
         1mm }\n";

    fn paths(texts: &[&str]) -> Vec<InstancePath> {
        texts.iter().map(|text| path(text)).collect()
    }

    fn counts(constraints: &[&str], not: &[&str]) -> Form {
        Form::Counts(Counts {
            constraints: paths(constraints),
            not: paths(not),
        })
    }

    /// The answers to the paths the row at `at` demands, asked on a fresh
    /// host with `roots` loaded.
    fn answered(at: &str, form: &Form, roots: &[&str]) -> Answers {
        let at = path(at);
        let rows = [(&at, form)];
        let paths = demanded(&rows);
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        asked_fresh(
            &compiled(SOURCE),
            &roots,
            &Settings::default(),
            &crate::solving::solve_kinds(),
            &crate::solving::Solving::default(),
            paths.iter(),
            &BesidePaths::default(),
        )
        .0
    }

    fn counts_problem(at: &str, form: &Form, roots: &[&str]) -> Option<String> {
        let Form::Counts(row) = form else {
            panic!("a counts row: {form:?}");
        };
        counts_mismatch(&path(at), row, &answered(at, form, roots))
    }

    /// The catalogue's two rows: `u` counts for its own constraint and the
    /// owner's on `d.t`, not for the owner's on `d.w` nor the plate's own,
    /// whether `d` is a sub or a made value.
    #[test]
    fn a_counts_row_is_met_by_the_owners_problem() {
        let sub = counts(
            &["AsmS/constraint[0]", "AsmS/constraint[1]"],
            &["AsmS/constraint[2]", "AsmS.d/constraint[0]"],
        );
        assert_eq!(counts_problem("AsmS.u", &sub, &["AsmS"]), None);
        let value = counts(
            &["AsmV/constraint[0]", "AsmV/constraint[1]"],
            &["AsmV/constraint[2]", "AsmV.d/made[0]/constraint[0]"],
        );
        assert_eq!(counts_problem("AsmV.u", &value, &["AsmV"]), None);
    }

    /// A constraint two levels below is reached by composing down through
    /// the child's own problem: `u`, given `Mid`'s `a`, counts for `Pair`'s
    /// `p + q <= 10mm` but not for its `c >= 0mm`.
    #[test]
    fn a_counts_row_composes_down_through_each_childs_problem() {
        let row = counts(&["Deep.m.x/constraint[0]"], &["Deep.m.x/constraint[1]"]);
        assert!(
            problem_paths(&path("Deep.u"), &[&path("Deep.m.x/constraint[0]")])
                .contains(&path("Deep.m/problem"))
        );
        assert_eq!(counts_problem("Deep.u", &row, &["Deep"]), None);
    }

    /// A row the relation contradicts is a mismatch naming the path.
    #[test]
    fn a_counts_row_the_relation_contradicts_is_a_mismatch() {
        let row = counts(&["AsmS/constraint[2]"], &["AsmS/constraint[0]"]);
        let problem =
            counts_problem("AsmS.u", &row, &["AsmS"]).expect("`u` cannot affect `self.d.w >= 2mm`");
        assert!(problem.contains("AsmS/constraint[2]"), "{problem}");
        assert!(problem.contains("AsmS/constraint[0]"), "{problem}");
    }

    /// A row may name a keyed block's verdict on one entry, which counts for
    /// what that entry is given and what the body reads, or the block, which
    /// counts where a verdict on any entry does: a `not` row naming a block one
    /// of whose verdicts counts is a mismatch, as one naming that verdict is.
    #[test]
    fn a_row_names_a_keyed_block_s_verdict_or_the_block() {
        let on_a = ["Keys/constraint[0][\"a\"]", "Keys/constraint[1][\"a\"]"];
        let on_b = ["Keys/constraint[0][\"b\"]", "Keys/constraint[1][\"b\"]"];
        let blocks = ["Keys/constraint[0]", "Keys/constraint[1]"];
        for (at, row) in [
            ("Keys.u", counts(&[on_a, blocks].concat(), &on_b)),
            (
                "Keys.v",
                counts(
                    &[on_a[1], on_b[1], blocks[1]],
                    &[on_a[0], on_b[0], blocks[0]],
                ),
            ),
        ] {
            assert_eq!(counts_problem(at, &row, &["Keys"]), None);
        }
        for named in [on_a[0], blocks[0]] {
            let problem = counts_problem("Keys.u", &counts(&[], &[named]), &["Keys"])
                .unwrap_or_else(|| panic!("`{named}` counts for `u`, so the row is not met"));
            assert!(problem.contains(named), "{problem}");
        }
    }

    /// A row naming a constraint no problem lists is a mismatch naming it,
    /// in `constraints` and in `not` alike: an index past the owner's own,
    /// one past a child's two levels down, and one in an instance that is
    /// not there, beside one the unknown reaches whole, which any number
    /// inside would meet.
    #[test]
    fn a_row_naming_no_constraint_is_a_mismatch() {
        for (at, row, root, named) in [
            (
                "AsmS.u",
                counts(&[], &["AsmS/constraint[9]"]),
                "AsmS",
                "AsmS/constraint[9]",
            ),
            (
                "AsmS.u",
                counts(&["AsmS.d/constraint[4]"], &[]),
                "AsmS",
                "AsmS.d/constraint[4]",
            ),
            (
                "Deep.u",
                counts(&[], &["Deep.m.x/constraint[2]"]),
                "Deep",
                "Deep.m.x/constraint[2]",
            ),
            (
                "Gate.u",
                counts(&["Gate.e/constraint[0]"], &[]),
                "Gate",
                "Gate.e/constraint[0]",
            ),
        ] {
            let problem = counts_problem(at, &row, &[root])
                .unwrap_or_else(|| panic!("`{named}` names no constraint, so the row is not met"));
            assert!(problem.contains(named), "{problem}");
            assert!(problem.contains("names no constraint"), "{problem}");
        }
        let whole = counts(&["Gate/constraint[0]", "Gate.d/constraint[0]"], &[]);
        assert_eq!(
            counts_problem("Gate.u", &whole, &["Gate"]),
            None,
            "`u` reaches `d` whole, through its guard"
        );
        let tie = Ties {
            unknowns: paths(&["Tie.a", "Tie.b"]),
            by: paths(&["Tie/constraint[7]"]),
        };
        let form = Form::Ties(tie.clone());
        let problem = ties_mismatch(&path("Tie.b"), &tie, &answered("Tie.b", &form, &["Tie"]))
            .expect("a ties row naming no constraint is not met");
        assert!(problem.contains("Tie/constraint[7]"), "{problem}");
    }

    /// An owner whose problem fails is reported, never skipped.
    #[test]
    fn an_owners_failed_problem_is_reported() {
        let row = counts(&["Loose/constraint[0]"], &[]);
        let problem =
            counts_problem("Loose.u", &row, &["Loose"]).expect("the owner's problem is refused");
        assert!(problem.contains("Loose/problem"), "{problem}");
    }

    /// solve-left-out/left-out-constraint-still-ties: `a` and `b` are one
    /// group, which `load / (a * b) <= 200MPa` ties; a row naming another
    /// group or a constraint that ties fewer than two is a mismatch.
    #[test]
    fn a_ties_row_is_met_by_the_owners_groups() {
        let ties = |unknowns: &[&str], by: &[&str]| Ties {
            unknowns: paths(unknowns),
            by: paths(by),
        };
        let check = |row: Ties| {
            let form = Form::Ties(row.clone());
            ties_mismatch(&path("Tie.b"), &row, &answered("Tie.b", &form, &["Tie"]))
        };
        assert_eq!(
            check(ties(&["Tie.a", "Tie.b"], &["Tie/constraint[3]"])),
            None
        );
        assert!(check(ties(&["Tie.b"], &["Tie/constraint[3]"])).is_some());
        assert!(check(ties(&["Tie.a", "Tie.b"], &["Tie/constraint[2]"])).is_some());
    }

    /// The paths a counts or ties row demands include its owner's problem.
    #[test]
    fn a_counts_or_ties_row_demands_its_owners_problem() {
        let row = counts(&["AsmS/constraint[0]"], &[]);
        let at = path("AsmS.u");
        assert!(demanded(&[(&at, &row)]).contains(&path("AsmS/problem")));
        let tie = Form::Ties(Ties {
            unknowns: paths(&["Tie.a", "Tie.b"]),
            by: paths(&["Tie/constraint[3]"]),
        });
        let at = path("Tie.b");
        assert!(demanded(&[(&at, &tie)]).contains(&path("Tie/problem")));
    }

    /// One answer never meets a counts or ties row: only the relation can.
    #[test]
    fn one_answer_never_meets_a_counts_row() {
        let row = counts(&["AsmS/constraint[0]"], &[]);
        let at = path("AsmS.u");
        assert!(answer_check::mismatch(&at, &at, &row, &HostAnswer::Present, None).is_some());
    }

    /// The runner takes a counts or a ties row to this comparison: asked
    /// as the runner asks it, through `answer_problems`, a row the relation
    /// meets is no problem, and one it contradicts is one problem, naming
    /// the row's path and the constraint it misses.
    #[test]
    fn the_runner_compares_a_counts_or_ties_row_against_the_relation() {
        let tie = |by: &[&str]| {
            Form::Ties(Ties {
                unknowns: paths(&["Tie.a", "Tie.b"]),
                by: paths(by),
            })
        };
        let cases = [
            (
                "AsmS.u",
                "AsmS",
                counts(&["AsmS/constraint[1]"], &["AsmS/constraint[2]"]),
                None,
            ),
            (
                "AsmS.u",
                "AsmS",
                counts(&["AsmS/constraint[2]"], &[]),
                Some("AsmS/constraint[2]"),
            ),
            ("Tie.b", "Tie", tie(&["Tie/constraint[3]"]), None),
            (
                "Tie.b",
                "Tie",
                tie(&["Tie/constraint[2]"]),
                Some("Tie/constraint[2]"),
            ),
        ];
        for (at, root, form, missed) in cases {
            let row_at = path(at);
            let rows = [(&row_at, &form)];
            let asked = demanded(&rows);
            let asked: Vec<&InstancePath> = asked.iter().collect();
            let problems = answer_problems(
                &asked,
                &rows,
                &answered(at, &form, &[root]),
                &Beside::default(),
            );
            match missed {
                None => assert!(problems.is_empty(), "{form:?}: {problems:#?}"),
                Some(constraint) => {
                    assert_eq!(problems.len(), 1, "{form:?}: {problems:#?}");
                    assert!(problems[0].contains(&format!("`{at}`")), "{problems:#?}");
                    assert!(problems[0].contains(constraint), "{problems:#?}");
                }
            }
        }
    }
}
