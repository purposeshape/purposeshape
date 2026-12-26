//! Whether a `ranks` row is met (PRD solve-on-the-core 5.7 and 5.8; shared
//! rule 9: the leaf that builds an answer writes its comparison; leaf ζ
//! #11842). A part's ranks are no answer at the row's path, `<root>/solves`
//! answers the planning node, so the row is compared, as a `gap` or a
//! `measure` row is, against what the host answers beside the paths: the
//! solve of the group holding the row's first unknown (`Host::solve`).
//!
//! The row's instance is its path without the last step, `solves`. Each
//! unknown the row lists is named as that instance names it: its own
//! member, or, deeper, the unknown it claims at `/auto[...]`
//! (specification 2.1, "Claims"). The row is met by the solve's part whose
//! unknowns are exactly the row's, as a set, whose ranks are the row's in
//! order: each with the row's `did`, and the row's terms as a multiset,
//! since a rank lists its lines in the walk's read order, which no row was
//! written against. A term is its writer, line, sense and the instance
//! whose braces hold it, each place a root path: a writer below the owner
//! by its steps, and the owner's writer, the instance that wrote the
//! owner's braces, as the row's instance's parent. A path the host refuses,
//! and an answer that is no solve, are misses naming what was answered.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    DemandError, HostAnswer, ObjectiveLine, PartRanksAnswer, RankDid, RankRecord, Writer,
};
use reify_eval_source::Sense as WrittenSense;

use crate::objective_forms::{PartRanks, RankOutcome, RankTerm, Sense};

/// The unknown whose group's solve the `ranks` row at `at` is compared
/// against: the row's first unknown, as the row's instance names it. None
/// where `at` is no `solves` or that unknown is not below its instance.
pub fn solve_unknown(at: &InstancePath, expected: &PartRanks) -> Option<InstancePath> {
    let instance = row_instance(at)?;
    own_name(at, instance, expected.part.first()?)
}

/// How the solve the host `answered` misses the `ranks` row `expected` at
/// `at`; none where it meets it.
pub fn ranks_mismatch(
    at: &InstancePath,
    expected: &PartRanks,
    answered: &Result<HostAnswer, DemandError>,
) -> Option<String> {
    let answer = match answered {
        Ok(answer) => answer,
        Err(refused) => {
            return Some(format!(
                "the host refuses the solve the ranks row at `{at}` is compared against: \
                 {refused}"
            ));
        }
    };
    let HostAnswer::Solve(solve) = answer else {
        return Some(format!(
            "expected a solve whose part has the ranks {expected:?}, answered {answer:?}"
        ));
    };
    let Some(instance) = row_instance(at) else {
        return Some(format!(
            "a ranks row at `{at}`, which names no instance's `solves`"
        ));
    };
    let unknowns: Option<Vec<Vec<PathStep>>> = expected
        .part
        .iter()
        .map(|unknown| {
            let named = own_name(at, instance, unknown)?;
            named
                .steps()
                .strip_prefix(instance)
                .map(<[PathStep]>::to_vec)
        })
        .collect();
    let Some(unknowns) = unknowns else {
        return Some(format!(
            "an unknown of the ranks row's part {:?} is not below `{at}`'s instance",
            expected.part
        ));
    };
    let Some(part) = solve
        .parts
        .iter()
        .find(|part| same_members(&part.unknowns, &unknowns))
    else {
        return Some(format!(
            "no part of the solve has the unknowns {:?}: its parts are {:?}",
            expected.part,
            solve
                .parts
                .iter()
                .map(|part| &part.unknowns)
                .collect::<Vec<_>>()
        ));
    };
    part_mismatch(at, instance, expected, part)
}

/// How `part`'s ranks miss the row's, in order.
fn part_mismatch(
    at: &InstancePath,
    instance: &[PathStep],
    expected: &PartRanks,
    part: &PartRanksAnswer,
) -> Option<String> {
    let missed = || {
        let answered: Vec<String> = part
            .ranks
            .iter()
            .map(|rank| shown(at, instance, rank))
            .collect();
        Some(format!(
            "expected the ranks {:?}, answered [{}]",
            expected.ranks,
            answered.join("; ")
        ))
    };
    if part.ranks.len() != expected.ranks.len() {
        return missed();
    }
    let met =
        expected.ranks.iter().zip(&part.ranks).all(|(row, rank)| {
            did(row.did) == rank.did && same_terms(at, instance, &row.terms, rank)
        });
    if met { None } else { missed() }
}

/// Whether `rank`'s lines are the row's `terms`, as a multiset.
fn same_terms(
    at: &InstancePath,
    instance: &[PathStep],
    terms: &[RankTerm],
    rank: &RankRecord,
) -> bool {
    if terms.len() != rank.terms.len() {
        return false;
    }
    let mut left: Vec<Option<Term>> = rank
        .terms
        .iter()
        .map(|line| term_of(at, instance, line))
        .collect();
    terms.iter().all(|term| {
        let expected = Term {
            writer: term.writer.clone(),
            line: term.line.clone(),
            sense: term.sense,
            in_braces_of: term.in_braces_of.clone(),
        };
        let found = left
            .iter()
            .position(|answered| answered.as_ref() == Some(&expected));
        found.map(|at| left.remove(at)).is_some()
    })
}

/// A term of a rank as a row names it.
#[derive(Debug, PartialEq)]
struct Term {
    writer: InstancePath,
    line: String,
    sense: Sense,
    in_braces_of: Option<InstancePath>,
}

/// The objective line `line` of the solve at `at` as a row names it; none
/// where a place it names has no root path (the owner's writer of a root's
/// solve).
fn term_of(at: &InstancePath, instance: &[PathStep], line: &ObjectiveLine) -> Option<Term> {
    let writer = writer_path(at, instance, &line.writer)?;
    let in_braces_of = match &line.in_braces_of {
        Some(steps) => Some(below(at, instance, steps)?),
        None => None,
    };
    Some(Term {
        writer,
        line: line.line.to_string(),
        sense: match line.sense {
            WrittenSense::Minimize => Sense::Minimize,
            WrittenSense::Maximize => Sense::Maximize,
        },
        in_braces_of,
    })
}

/// The root path of `writer`, who wrote a line of the solve of the
/// instance at `instance` of `at`'s root, as a row names a writer: below
/// the instance by its steps, or the owner's writer, the instance that
/// wrote the owner's braces, as the instance's parent. None where it has
/// no root path (the owner's writer of a root's solve). Shared with
/// carried_check.rs, which renders a conflict's objectives so (leaf η
/// #11843).
pub fn writer_path(
    at: &InstancePath,
    instance: &[PathStep],
    writer: &Writer,
) -> Option<InstancePath> {
    match writer {
        Writer::Below(steps) => below(at, instance, steps),
        Writer::OwnersWriter => {
            let (_, parent) = instance.split_last()?;
            below(at, parent, &[])
        }
    }
}

/// `rank` as a row would name it, for a mismatch's text.
fn shown(at: &InstancePath, instance: &[PathStep], rank: &RankRecord) -> String {
    let terms: Vec<String> = rank
        .terms
        .iter()
        .map(|line| match term_of(at, instance, line) {
            Some(term) => format!("{term:?}"),
            None => format!("{line:?}"),
        })
        .collect();
    format!("{:?}: [{}]", rank.did, terms.join(", "))
}

/// The root path of the place at `steps` below the instance at `instance`
/// of `at`'s root.
fn below(at: &InstancePath, instance: &[PathStep], steps: &[PathStep]) -> Option<InstancePath> {
    let all = instance.iter().chain(steps).cloned().collect();
    InstancePath::from_steps(at.root().clone(), all).ok()
}

/// The steps of the instance a row at `at` is about: `at` without its last
/// step, which must be `solves`.
fn row_instance(at: &InstancePath) -> Option<&[PathStep]> {
    match at.steps().split_last() {
        Some((PathStep::Solves, instance)) => Some(instance),
        _ => None,
    }
}

/// The unknown at `unknown` as the instance at `instance` of `at`'s root
/// names it: its own member or `/auto[...]` as written, or the unknown it
/// claims at `/auto[...]` for a member deeper below it. None where
/// `unknown` is not below the instance.
fn own_name(
    at: &InstancePath,
    instance: &[PathStep],
    unknown: &InstancePath,
) -> Option<InstancePath> {
    if unknown.root() != at.root() {
        return None;
    }
    let rest = unknown.steps().strip_prefix(instance)?;
    match rest {
        [] => None,
        [_] => Some(unknown.clone()),
        deeper => {
            let names: Option<Vec<String>> = deeper
                .iter()
                .map(|step| match step {
                    PathStep::Member(name) => Some(name.as_str().to_owned()),
                    _ => None,
                })
                .collect();
            let owner = below(at, instance, &[])?;
            format!("{owner}/auto[{}]", names?.join(".")).parse().ok()
        }
    }
}

fn same_members(one: &[Vec<PathStep>], other: &[Vec<PathStep>]) -> bool {
    one.len() == other.len() && one.iter().all(|unknown| other.contains(unknown))
}

/// The rank outcome a row writes, as the solve records it.
fn did(outcome: RankOutcome) -> RankDid {
    match outcome {
        RankOutcome::Narrowed => RankDid::Narrowed,
        RankOutcome::Flat => RankDid::Flat,
        RankOutcome::NotReached => RankDid::NotReached,
        RankOutcome::Conflict => RankDid::Conflict,
        RankOutcome::Undetermined => RankDid::Undetermined,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_instances::{
        AnswerFailure, DemandError, HostAnswer, ObjectiveLine, PartRanksAnswer, RankDid,
        RankRecord, SolveAnswer, Writer,
    };
    use reify_eval_source::Sense;
    use serde::Deserialize;

    use super::{ranks_mismatch, solve_unknown};
    use crate::expectation::{Expectation, Form};
    use crate::objective_forms::PartRanks;

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    fn path(text: &str) -> InstancePath {
        InstancePath::from_str(text).expect("a test path parses")
    }

    /// The `ranks` row at `at`, written `ranks`.
    fn row(at: &str, ranks: &str) -> PartRanks {
        let text = format!("[[expect]]\npath = \"{at}\"\nranks = {ranks}\n");
        let form = toml::from_str::<Rows>(&text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form;
        match form {
            Form::Ranks(ranks) => ranks,
            other => panic!("a ranks row, got {other:?}"),
        }
    }

    /// The typed steps of `text`, a path below `root`'s instance.
    fn steps(root: &str, text: &str) -> Vec<PathStep> {
        let full = path(&format!("{root}{text}"));
        full.steps().to_vec()
    }

    fn member(name: &str) -> PathStep {
        PathStep::Member(PathName::new(name).expect("an identifier"))
    }

    fn line(writer: Writer, text: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer,
            line: text.into(),
            sense,
            in_braces_of: None,
        }
    }

    fn below(names: &[&str]) -> Writer {
        Writer::Below(names.iter().map(|name| member(name)).collect())
    }

    fn rank(terms: Vec<ObjectiveLine>, did: RankDid) -> RankRecord {
        RankRecord { terms, did }
    }

    fn solve(parts: Vec<PartRanksAnswer>) -> Result<HostAnswer, DemandError> {
        Ok(HostAnswer::Solve(SolveAnswer {
            decisions: Vec::new(),
            parts,
        }))
    }

    /// `two-parts-of-opposite-sense-in-one-rank`'s row at `AsmBP/solves`.
    const ASM_BP: &str = r#"{ part = ["AsmBP.a.len", "AsmBP.p.h"], ranks = [{ did = "narrowed", terms = [{ writer = "AsmBP", line = "maximize self.p.h", sense = "maximize" }] }, { did = "narrowed", terms = [{ writer = "AsmBP.a", line = "minimize len", sense = "minimize" }, { writer = "AsmBP.p", line = "maximize h", sense = "maximize" }] }] }"#;

    /// AsmBP's part as the solve answers it, its unknowns claimed at
    /// `/auto[a.len]` and `/auto[p.h]`, rank 1's lines in `rank_1`'s order,
    /// beside a part of no objective.
    fn asm_bp(
        unknowns: [&str; 2],
        rank_1: Vec<ObjectiveLine>,
        dids: [RankDid; 2],
    ) -> Vec<PartRanksAnswer> {
        vec![
            PartRanksAnswer {
                unknowns: vec![steps("AsmBP", ".k")],
                ranks: Vec::new(),
            },
            PartRanksAnswer {
                unknowns: unknowns.iter().map(|at| steps("AsmBP", at)).collect(),
                ranks: vec![
                    rank(
                        vec![line(below(&[]), "maximize self.p.h", Sense::Maximize)],
                        dids[0],
                    ),
                    rank(rank_1, dids[1]),
                ],
            },
        ]
    }

    fn len() -> ObjectiveLine {
        line(below(&["a"]), "minimize len", Sense::Minimize)
    }

    fn h() -> ObjectiveLine {
        line(below(&["p"]), "maximize h", Sense::Maximize)
    }

    const NARROWED: [RankDid; 2] = [RankDid::Narrowed, RankDid::Narrowed];

    /// A row is met by its part's ranks, in order, each rank's terms as a
    /// multiset, whichever order the part lists its unknowns in, beside
    /// another part of the group.
    #[test]
    fn a_ranks_row_is_met_by_its_parts_ranks_each_ranks_terms_in_any_order() {
        let at = path("AsmBP/solves");
        let expected = row("AsmBP/solves", ASM_BP);
        for answered in [
            asm_bp(["/auto[a.len]", "/auto[p.h]"], vec![len(), h()], NARROWED),
            asm_bp(["/auto[p.h]", "/auto[a.len]"], vec![h(), len()], NARROWED),
        ] {
            assert_eq!(
                ranks_mismatch(&at, &expected, &solve(answered.clone())),
                None,
                "{answered:?}"
            );
        }
    }

    /// A different `did`, a missing or another term, a different writer,
    /// sense or line, and the ranks in another order each miss the row.
    #[test]
    fn a_ranks_row_is_missed_by_any_rank_that_differs() {
        let at = path("AsmBP/solves");
        let expected = row("AsmBP/solves", ASM_BP);
        let unknowns = ["/auto[a.len]", "/auto[p.h]"];
        let swapped = {
            let mut parts = asm_bp(unknowns, vec![len(), h()], NARROWED);
            parts[1].ranks.reverse();
            parts
        };
        let mut wrong_writer = h();
        wrong_writer.writer = below(&["a"]);
        let mut wrong_sense = h();
        wrong_sense.sense = Sense::Minimize;
        let mut in_braces = h();
        in_braces.in_braces_of = Some(vec![member("p")]);
        for (what, answered) in [
            (
                "another did",
                asm_bp(
                    unknowns,
                    vec![len(), h()],
                    [RankDid::Narrowed, RankDid::Flat],
                ),
            ),
            ("a missing term", asm_bp(unknowns, vec![len()], NARROWED)),
            (
                "an extra term",
                asm_bp(unknowns, vec![len(), h(), h()], NARROWED),
            ),
            (
                "another writer",
                asm_bp(unknowns, vec![len(), wrong_writer], NARROWED),
            ),
            (
                "another sense",
                asm_bp(unknowns, vec![len(), wrong_sense], NARROWED),
            ),
            (
                "a line in braces",
                asm_bp(unknowns, vec![len(), in_braces], NARROWED),
            ),
            ("the ranks in another order", swapped),
        ] {
            assert!(
                ranks_mismatch(&at, &expected, &solve(answered)).is_some(),
                "{what} misses the row"
            );
        }
    }

    /// A part whose unknowns are not the row's, a solve with no such part,
    /// an answer that is no solve, and a refused path each miss the row.
    #[test]
    fn a_ranks_row_is_missed_where_no_part_has_its_unknowns() {
        let at = path("AsmBP/solves");
        let expected = row("AsmBP/solves", ASM_BP);
        let mut fewer = asm_bp(["/auto[a.len]", "/auto[p.h]"], vec![len(), h()], NARROWED);
        fewer[1].unknowns.pop();
        let refused = Err(DemandError::NoNodeAt {
            path: Box::new(path("AsmBP.a.len")),
            step: Box::new(member("len")),
        });
        for (what, answered) in [
            ("a part of fewer unknowns", solve(fewer)),
            ("a solve of no part", solve(Vec::new())),
            ("a failure", Ok(HostAnswer::Failed(AnswerFailure::Blocked))),
            ("the planning node's absence", Ok(HostAnswer::Absent)),
            ("a refusal", refused),
        ] {
            assert!(
                ranks_mismatch(&at, &expected, &answered).is_some(),
                "{what} misses the row"
            );
        }
    }

    /// A line in the braces of the owner's own sub is written by the
    /// instance that wrote those braces, outside the owner: the row names
    /// it by the row's instance's parent, and the instance whose braces
    /// hold it by the row's instance itself.
    #[test]
    fn the_owners_writer_is_the_rows_instances_parent() {
        let at = path("Asm8.p/solves");
        let expected = row(
            "Asm8.p/solves",
            r#"{ part = ["Asm8.p.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm8", line = "maximize t", sense = "maximize", in_braces_of = "Asm8.p" }] }, { did = "not-reached", terms = [{ writer = "Asm8.p", line = "minimize t", sense = "minimize" }] }] }"#,
        );
        let braces = |writer: Writer| ObjectiveLine {
            in_braces_of: Some(Vec::new()),
            ..line(writer, "maximize t", Sense::Maximize)
        };
        let part = |first: ObjectiveLine| {
            vec![PartRanksAnswer {
                unknowns: vec![vec![member("t")]],
                ranks: vec![
                    rank(vec![first], RankDid::Narrowed),
                    rank(
                        vec![line(below(&[]), "minimize t", Sense::Minimize)],
                        RankDid::NotReached,
                    ),
                ],
            }]
        };
        assert_eq!(
            ranks_mismatch(&at, &expected, &solve(part(braces(Writer::OwnersWriter)))),
            None
        );
        for missed in [
            braces(below(&[])),
            line(Writer::OwnersWriter, "maximize t", Sense::Maximize),
        ] {
            assert!(
                ranks_mismatch(&at, &expected, &solve(part(missed.clone()))).is_some(),
                "{missed:?} misses the row"
            );
        }
    }

    /// The solve a row is compared against is the group's holding its
    /// first unknown, named as the row's instance names it: its own
    /// member, or the unknown it claims deeper at `/auto[...]`.
    #[test]
    fn the_solve_asked_is_of_the_rows_first_unknown_as_its_instance_names_it() {
        for (at, ranks, unknown) in [
            ("AsmBP/solves", ASM_BP, "AsmBP/auto[a.len]"),
            (
                "Asm8.p/solves",
                r#"{ part = ["Asm8.p.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm8.p", line = "minimize t", sense = "minimize" }] }] }"#,
                "Asm8.p.t",
            ),
            (
                "TopUser/solves",
                r#"{ part = ["TopUser.m.leaf.t"], ranks = [{ did = "narrowed", terms = [{ writer = "TopUser", line = "minimize self.m.leaf.t", sense = "minimize" }] }] }"#,
                "TopUser/auto[m.leaf.t]",
            ),
        ] {
            assert_eq!(
                solve_unknown(&path(at), &row(at, ranks)),
                Some(path(unknown)),
                "{at}"
            );
        }
        let elsewhere = r#"{ part = ["Other.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Other", line = "minimize t", sense = "minimize" }] }] }"#;
        assert_eq!(
            solve_unknown(&path("Asm/solves"), &row("Asm/solves", elsewhere)),
            None,
            "an unknown not below the row's instance names no solve"
        );
    }
}
