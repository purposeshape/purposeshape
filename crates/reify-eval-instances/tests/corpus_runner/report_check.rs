//! Whether a `report` row is met (docs/prds/solve-on-the-core.md 5.4 and
//! 5.8; shared rule 9: the leaf that builds an answer writes its
//! comparison; leaf η #11843). A report is no answer at the row's path,
//! and no typed step names a group's report node, so the row is compared,
//! as a `ranks` row is, against what the host answers beside the paths:
//! for each `solves` path the row names, the planning node there (asked
//! among the paths, so in both orders) and `Host::report` of each of its
//! groups, asked through the group's first unknown.
//!
//! The row is met where every such report is a report for a loop, equal to
//! the row as sets: its solves rendered `<row path>.<steps>/solves`, its
//! closing reads as written, its places for an `auto` rendered `<row
//! path>.<steps>`, every place of a loop report being below the writer, the
//! row's instance. A planning node that is no planning or holds no group,
//! so that no report names the loop, misses it, as does a group whose
//! report was not asked.

use std::collections::HashMap;

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{DemandError, HostAnswer, LoopReportAnswer, ReportAnswer};

use crate::relation_forms::Report;

/// What asking one path gave.
type Asked = Result<HostAnswer, DemandError>;

/// The unknown through which the report node of each group of the
/// planning node at `solves` is asked: the group's first unknown, below
/// the instance whose `solves` it is. None where `planning` is no planning,
/// or `solves` names no instance's `solves`.
pub fn group_unknowns(solves: &InstancePath, planning: &HostAnswer) -> Vec<InstancePath> {
    let HostAnswer::Planning(planning) = planning else {
        return Vec::new();
    };
    let Some((PathStep::Solves, instance)) = solves.steps().split_last() else {
        return Vec::new();
    };
    planning
        .groups
        .iter()
        .filter_map(|group| group.unknowns.first())
        .filter_map(|unknown| {
            let steps = instance.iter().chain(unknown).cloned().collect();
            InstancePath::from_steps(solves.root().clone(), steps).ok()
        })
        .collect()
}

/// How the reports the host answered miss the `report` row `expected` at
/// `at`; none where they meet it. `answers` holds the planning node at
/// each `solves` path the row names, `reports` the report of each of their
/// groups by its first unknown.
pub fn report_mismatch(
    at: &InstancePath,
    expected: &Report,
    answers: &HashMap<InstancePath, Asked>,
    reports: &HashMap<InstancePath, Asked>,
) -> Option<String> {
    for solves in &expected.solves {
        let planning = match answers.get(solves) {
            Some(Ok(planning)) => planning,
            Some(Err(refused)) => return Some(format!("`{solves}` cannot be asked: {refused}")),
            None => return Some(format!("its run asked no planning node at `{solves}`")),
        };
        if !matches!(planning, HostAnswer::Planning(_)) {
            return Some(format!(
                "expected a planning node at `{solves}`, answered {planning:?}"
            ));
        }
        let unknowns = group_unknowns(solves, planning);
        if unknowns.is_empty() {
            return Some(format!(
                "the planning node at `{solves}` holds no group, so no report names the loop"
            ));
        }
        for unknown in unknowns {
            let answer = match reports.get(&unknown) {
                Some(Ok(answer)) => answer,
                Some(Err(refused)) => {
                    return Some(format!(
                        "the report of the group holding `{unknown}` cannot be asked: {refused}"
                    ));
                }
                None => {
                    return Some(format!(
                        "its run asked no report of the group holding `{unknown}`"
                    ));
                }
            };
            if let Some(why) = loop_missed(at, expected, answer) {
                return Some(format!(
                    "the report of the group holding `{unknown}`: {why}"
                ));
            }
        }
    }
    None
}

/// How `answer` misses the report for a loop `expected` names, as sets.
fn loop_missed(at: &InstancePath, expected: &Report, answer: &HostAnswer) -> Option<String> {
    let HostAnswer::Report(ReportAnswer {
        for_loop: Some(report),
    }) = answer
    else {
        return Some(format!(
            "expected the report for a loop {expected:?}, answered {answer:?}"
        ));
    };
    let LoopReportAnswer {
        solves,
        closing_reads,
        auto_at,
    } = report;
    let Some(closing_reads) = closing_reads
        .iter()
        .cloned()
        .collect::<Option<Vec<String>>>()
    else {
        return Some(format!(
            "expected the closing reads {:?}, answered a closing read with no source text: \
             {closing_reads:?}",
            expected.closing_reads
        ));
    };
    let solves: Vec<String> = solves
        .iter()
        .map(|steps| rendered(at, steps, Some(PathStep::Solves)))
        .collect();
    let auto_at: Vec<String> = auto_at
        .iter()
        .map(|steps| rendered(at, steps, None))
        .collect();
    let row_solves: Vec<String> = expected.solves.iter().map(ToString::to_string).collect();
    let row_auto_at: Vec<String> = expected.auto_at.iter().map(ToString::to_string).collect();
    let met = same_set(&solves, &row_solves)
        && same_set(&closing_reads, &expected.closing_reads)
        && same_set(&auto_at, &row_auto_at);
    (!met).then(|| {
        format!(
            "expected the solves {row_solves:?}, the closing reads {:?} and `auto` at \
             {row_auto_at:?}, answered the solves {solves:?}, the closing reads \
             {closing_reads:?} and `auto` at {auto_at:?}",
            expected.closing_reads
        )
    })
}

/// The place at `steps` below the row's instance `at`, then `last` where
/// given, as a row writes it.
fn rendered(at: &InstancePath, steps: &[PathStep], last: Option<PathStep>) -> String {
    let all = at
        .steps()
        .iter()
        .chain(steps)
        .cloned()
        .chain(last)
        .collect();
    InstancePath::from_steps(at.root().clone(), all)
        .map_or_else(|_| format!("{steps:?}"), |path| path.to_string())
}

/// Whether `one` and `other` hold the same items, whatever their order.
fn same_set<T: PartialEq>(one: &[T], other: &[T]) -> bool {
    one.iter().all(|item| other.contains(item)) && other.iter().all(|item| one.contains(item))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_instances::{
        GroupAnswer, HostAnswer, LoopReportAnswer, PlanningAnswer, ReportAnswer,
    };
    use serde::Deserialize;

    use super::{Asked, group_unknowns, report_mismatch};
    use crate::expectation::{Expectation, Form};
    use crate::relation_forms::Report;
    use crate::scenario_builders::path;

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    /// The K3 row of `solve-nesting/loop-between-solves-is-cycle`.
    const K3: &str = r#"report = { solves = ["Asm.a/solves", "Asm.b/solves"], closing_reads = ["len = self.b.k", "len = self.a.k"], auto_at = ["Asm.a.k", "Asm.b.k"] }"#;

    fn report_row(body: &str) -> Report {
        let text = format!("[[expect]]\npath = \"Asm\"\n{body}\n");
        match toml::from_str::<Rows>(&text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form
        {
            Form::Report(report) => report,
            other => panic!("a report row, got {other:?}"),
        }
    }

    fn members(names: &[&str]) -> Vec<PathStep> {
        names
            .iter()
            .map(|text| PathStep::Member(PathName::new(*text).expect("an identifier")))
            .collect()
    }

    fn planning(groups: &[&[&str]]) -> Asked {
        Ok(HostAnswer::Planning(PlanningAnswer {
            groups: groups
                .iter()
                .map(|unknowns| GroupAnswer {
                    unknowns: unknowns.iter().map(|name| members(&[name])).collect(),
                })
                .collect(),
        }))
    }

    fn loop_report(solves: &[&str], reads: &[&str], auto_at: &[&[&str]]) -> Asked {
        Ok(HostAnswer::Report(ReportAnswer {
            for_loop: Some(LoopReportAnswer {
                solves: solves.iter().map(|name| members(&[name])).collect(),
                closing_reads: reads.iter().map(|read| Some(read.to_string())).collect(),
                auto_at: auto_at.iter().map(|steps| members(steps)).collect(),
            }),
        }))
    }

    /// The planning answers at `Asm.a/solves` and `Asm.b/solves`, one
    /// group of `k` each.
    fn k3_answers() -> HashMap<InstancePath, Asked> {
        HashMap::from([
            (path("Asm.a/solves"), planning(&[&["k"]])),
            (path("Asm.b/solves"), planning(&[&["k"]])),
        ])
    }

    fn k3_reports(a: Asked, b: Asked) -> HashMap<InstancePath, Asked> {
        HashMap::from([(path("Asm.a.k"), a), (path("Asm.b.k"), b)])
    }

    fn whole_ring() -> Asked {
        loop_report(
            &["b", "a"],
            &["len = self.b.k", "len = self.a.k"],
            &[&["b", "k"], &["a", "k"]],
        )
    }

    /// Each group of each planning node the row names reports the loop
    /// the row names, as sets, each place below the row's instance.
    #[test]
    fn a_report_row_is_met_by_every_group_s_loop_report_as_sets() {
        let row = report_row(K3);
        let met = loop_report(
            &["a", "b"],
            &["len = self.a.k", "len = self.b.k"],
            &[&["a", "k"], &["b", "k"]],
        );
        assert_eq!(
            report_mismatch(
                &path("Asm"),
                &row,
                &k3_answers(),
                &k3_reports(met, whole_ring())
            ),
            None
        );
    }

    /// A report that names no loop, names another read, names a read with
    /// no source text, or is no report, and a solve whose planning node
    /// holds no group or is no planning, each miss the row, naming what was
    /// answered.
    #[test]
    fn a_report_row_is_missed_by_any_report_unlike_it() {
        let row = report_row(K3);
        let at = path("Asm");
        let no_loop = Ok(HostAnswer::Report(ReportAnswer { for_loop: None }));
        let half = loop_report(
            &["a", "b"],
            &["len = self.b.k"],
            &[&["a", "k"], &["b", "k"]],
        );
        let untexted = Ok(HostAnswer::Report(ReportAnswer {
            for_loop: Some(LoopReportAnswer {
                solves: vec![members(&["a"]), members(&["b"])],
                closing_reads: vec![Some("len = self.a.k".to_string()), None],
                auto_at: vec![members(&["a", "k"]), members(&["b", "k"])],
            }),
        }));
        for (a, named) in [
            (no_loop, "None"),
            (half, "len = self.b.k"),
            (untexted, "no source text"),
            (Ok(HostAnswer::Present), "Present"),
        ] {
            let found = report_mismatch(&at, &row, &k3_answers(), &k3_reports(a, whole_ring()))
                .unwrap_or_else(|| panic!("the row is missed"));
            assert!(found.contains(named), "the miss names {named}: {found}");
        }
        let mut answers = k3_answers();
        answers.insert(path("Asm.b/solves"), planning(&[]));
        let found = report_mismatch(&at, &row, &answers, &k3_reports(whole_ring(), whole_ring()))
            .expect("a solve with no group reports nothing");
        assert!(found.contains("Asm.b/solves"), "{found}");
        answers.insert(path("Asm.b/solves"), Ok(HostAnswer::Absent));
        let found = report_mismatch(&at, &row, &answers, &k3_reports(whole_ring(), whole_ring()))
            .expect("no planning node reports nothing");
        assert!(found.contains("Absent"), "{found}");
        let only_a = HashMap::from([(path("Asm.a.k"), whole_ring())]);
        let found = report_mismatch(&at, &row, &k3_answers(), &only_a)
            .expect("a group whose report was not asked misses");
        assert!(found.contains("Asm.b.k"), "{found}");
    }

    /// The report node of each group is asked through the group's first
    /// unknown, below the instance whose `solves` holds it.
    #[test]
    fn each_group_is_asked_through_its_first_unknown() {
        let planning = planning(&[&["a", "b"], &["c"]]).expect("a planning");
        let asked: Vec<String> = group_unknowns(&path("S.k/solves"), &planning)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(asked, ["S.k.a", "S.k.c"]);
        assert!(group_unknowns(&path("S.k/solves"), &HostAnswer::Absent).is_empty());
    }
}
