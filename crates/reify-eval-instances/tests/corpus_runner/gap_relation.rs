//! The runner's side of the two forms leaf γ₂ (#11837;
//! docs/prds/solve-on-the-core.md 5.3, 12.1 rule 9) answers: an
//! `affected_by` row is met by the relation of the instance holding its
//! place, which its `problem` carries, and a `gap` row by where the host
//! finds the verdict's gap starts (`Host::gap`). Both are compared in
//! `gap_check`.
//!
//! No entry needing `gap-origins` runs when the leaf lands: each also
//! needs a word of a leaf to come (the reference, an objective or a
//! search). The sweep below meets their `affected_by` rows anyway: those
//! rows read the relation, which needs no solve, so it runs on a host with
//! no solve kinds.

use reify_core::InstancePath;
use reify_eval_instances::{Host, MemberKinds, Settings};

use crate::compile_step::{compiled, entry_file};
use crate::declared_roots::declared_roots;
use crate::evaluate_step::Answers;
use crate::expectation::Form;
use crate::gap_check::{affected_by_mismatch, gap_mismatch, problem_path};
use crate::needs::Need;
use crate::relation_forms::Gap;
use crate::scenario_builders::{self, in_entry, path};
use crate::scenario_corpus::scenario_corpus;

#[test]
fn gap_origins_relation_of_the_corpus() {
    let (all, problems) = scenario_corpus();
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    let mut met = Vec::new();
    let mut missed = Vec::new();
    for entry in all
        .iter()
        .filter(|entry| entry.record.needs.contains(&Need::GapOrigins))
    {
        let rows: Vec<(&InstancePath, &Vec<InstancePath>)> = entry
            .record
            .expect
            .iter()
            .filter(|row| row.after_edit.is_none())
            .filter_map(|row| match (&row.path, &row.form) {
                (Some(at), Form::AffectedBy(unknowns)) => Some((at, unknowns)),
                _ => None,
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        let file = entry_file(entry).unwrap_or_else(|| panic!("{} has one entry file", entry.id));
        let output =
            compiled(entry, file, &file.text).unwrap_or_else(|problem| panic!("{problem}"));
        let paths: Vec<&InstancePath> = entry
            .record
            .expect
            .iter()
            .filter(|row| row.after_edit.is_none())
            .filter_map(|row| row.path.as_ref())
            .collect();
        let roots = declared_roots(entry, &output.definitions, &paths);
        let mut host = Host::debugging();
        let loaded = host.load(
            &output.definitions,
            &MemberKinds::built(),
            &roots,
            &Settings::default(),
        );
        for (at, unknowns) in rows {
            let answers: Answers = problem_path(at)
                .into_iter()
                .map(|problem| {
                    let asked = host.answer(&loaded, &problem);
                    (problem, asked)
                })
                .collect();
            match affected_by_mismatch(at, unknowns, &answers) {
                None => met.push(at.to_string()),
                Some(why) => missed.push(format!("{}: `{at}`: {why}", entry.id)),
            }
        }
        assert!(
            host.take_reports().is_empty(),
            "{}: the core reports no fault of itself",
            entry.id
        );
    }
    assert!(
        missed.is_empty(),
        "{} rows missed:\n{}",
        missed.len(),
        missed.join("\n")
    );
    for row in ["BracketLet.stress", "LetForm.y"] {
        assert!(
            met.iter().any(|at| at == row),
            "the sweep meets the `affected_by` row at `{row}`, among {met:?}"
        );
    }
}

/// A bracket with no unknown: its stress constraint's gap starts at
/// `load`, and its second constraint holds.
const BRACKET: &str = "structure def B { param load : Force  param t : Length = 5mm  let stress = \
                       load / (t * 20mm)  constraint stress <= 200MPa  constraint t >= 1mm }\n";

fn gap_row(starts: &[&str]) -> Gap {
    Gap {
        starts_at: starts.iter().map(|start| path(start)).collect(),
    }
}

#[test]
fn gap_rows_are_compared_against_the_host() {
    let mut host = Host::debugging();
    let loaded = host.load(
        &scenario_builders::compiled(BRACKET),
        &MemberKinds::built(),
        &[in_entry("B")],
        &Settings::default(),
    );
    let stress = path("B/constraint[0]");
    let answer = host.gap(&loaded, &stress);
    assert_eq!(gap_mismatch(&stress, &gap_row(&["B.load"]), &answer), None);
    let missed =
        gap_mismatch(&stress, &gap_row(&["B.t"]), &answer).expect("a row naming `B.t` is missed");
    assert!(
        missed.contains("B.t") && missed.contains("B.load"),
        "the miss names both lists: {missed}"
    );
    let holds = path("B/constraint[1]");
    let answer = host.gap(&loaded, &holds);
    let missed = gap_mismatch(&holds, &gap_row(&["B.load"]), &answer)
        .expect("a row at a satisfied verdict is missed");
    assert!(
        missed.contains(&format!("{answer:?}")),
        "the miss names the answer, {answer:?}: {missed}"
    );
    assert!(host.take_reports().is_empty());
}
