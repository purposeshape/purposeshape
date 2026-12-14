//! The runner's cores run in the core's debug mode (contract 4.4,
//! docs/prds/instances-on-the-core.md section 12.2 φ): every final answer
//! is re-derived from its snapshot's index. What the core reports of itself
//! is never silent: in a corpus flow each report is a problem naming the
//! entry, and a scenario host asserts it heard none.

use reify_eval_instances::{CoreReport, Host, HostAnswer, MemberKinds, Settings};

use crate::corpus_tree::{EntryId, Problem};
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{load, solving_host_and_kinds};

/// One problem per report of the core, each naming `entry`, the path and
/// what the core found.
pub fn report_problems(entry: &EntryId, reports: &[CoreReport]) -> Vec<Problem> {
    reports
        .iter()
        .map(|report| Problem::new(entry, report_text(report)))
        .collect()
}

/// Asserts that `host`'s core reported nothing of itself, listing every
/// report it did.
pub fn assert_quiet(host: &Host) {
    let reports: Vec<String> = host.reports().iter().map(report_text).collect();
    assert!(
        reports.is_empty(),
        "the host's core reported {} faults of itself:\n{}",
        reports.len(),
        reports.join("\n")
    );
}

fn report_text(report: &CoreReport) -> String {
    match report {
        CoreReport::Disagreed { path, rederived } => format!(
            "the core's debug mode re-derived the final answer told at `{path}` otherwise: \
             {rederived}"
        ),
        CoreReport::ClaimFailed {
            path,
            kind,
            failure,
        } => format!(
            "a run of `{kind}` at `{path}` claimed its result deterministic, and the claim \
             proved false: {failure}"
        ),
    }
}

const SOURCE: &str = "structure def A { param t : Length = 1mm  let u = t * 2 }\n";

/// Each way the runner builds a core, by what builds it: every corpus
/// flow's, and every scenario test's.
fn runners_hosts() -> [(&'static str, (Host, MemberKinds)); 2] {
    [
        ("solving_host_and_kinds", solving_host_and_kinds()),
        ("Host::debugging", (Host::debugging(), MemberKinds::built())),
    ]
}

#[test]
fn the_runners_cores_run_in_debug_mode() {
    let definitions = compiled(SOURCE);
    for (built_by, (mut host, kinds)) in runners_hosts() {
        let loaded = load(
            &mut host,
            &definitions,
            &kinds,
            &[in_entry("A")],
            &Settings::default(),
            None,
        );
        let answer = host
            .answer(&loaded, &path("A.u"))
            .unwrap_or_else(|error| panic!("`A.u` can be asked: {error}"));
        assert!(
            matches!(answer, HostAnswer::Value(_)),
            "`A.u` on the host {built_by} builds answers a value, not {answer:?}"
        );
        assert!(
            host.counts().answers_rederived > 0,
            "the core of the host {built_by} builds re-derives its final answers, as the \
             debug mode does; it re-derived none"
        );
    }
}

/// A seeded failure of the runner (PRD 12.1 rule 10): each report the core
/// tells is a problem naming the entry, the path and what the core found.
#[test]
fn a_report_of_the_debug_mode_is_a_problem_naming_the_entry() {
    let entry = EntryId {
        theme: "other".to_string(),
        name: "seeded-debug-mode-reports".to_string(),
    };
    let reports = [
        CoreReport::Disagreed {
            path: "Pair.b.w".to_string(),
            rederived: "NothingFiled".to_string(),
        },
        CoreReport::ClaimFailed {
            path: "Pair.b.area".to_string(),
            kind: "instances.cell",
            failure: "OtherContentThanHeld".to_string(),
        },
    ];
    let problems: Vec<String> = report_problems(&entry, &reports)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        problems.len(),
        2,
        "one problem per report, got {problems:#?}"
    );
    let named = [
        ("Pair.b.w", vec!["NothingFiled"]),
        (
            "Pair.b.area",
            vec!["instances.cell", "OtherContentThanHeld"],
        ),
    ];
    for (problem, (at, found)) in problems.iter().zip(named) {
        assert!(
            problem.starts_with("other/seeded-debug-mode-reports: "),
            "the problem names the entry: {problem}"
        );
        for text in std::iter::once(at).chain(found) {
            assert!(
                problem.contains(text),
                "the problem names `{text}`: {problem}"
            );
        }
    }
    assert!(
        report_problems(&entry, &[]).is_empty(),
        "no report is no problem"
    );
}
