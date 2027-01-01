//! What an edit of how an argument is written runs again
//! (docs/prds/solve-on-the-core.md 5.8, #13025). An argument's source text
//! is in no member table and in no input: the loaded program keeps it beside
//! the units, and the host attaches it when it shows a loop's report
//! (docs/evaluation-core-contract.md 3.1, 5.4). So an edit of a literal
//! argument leaves its parent's table, instance, problem and planning node
//! alone, and an edit of spacing runs nothing, while a report names the
//! argument as it is now written.
//!
//! Each case loads its model on one host in the core's debug mode, asks
//! every path, edits, asks again and counts the bodies run since; the
//! answers after the edit are those of a fresh load of the edited source.
//! No store lookup is counted: each path is asked in a request of its own,
//! so lookups grow with the paths asked whatever an edit reaches.

use reify_core::InstancePath;
use reify_eval_instances::{
    AnswerFailure, BodyRuns, DemandError, Host, HostAnswer, Loaded, ReportAnswer, Settings,
};

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{candidates, mm};
use crate::scenario_builders::{BEAM, compiled, in_entry, path};
use crate::solving::{SOLVE_KIND, Solving, load, solve_host, solve_kinds};

const INSTANCE: &str = "instances.instance";
const PROBLEM: &str = "instances.problem";
const CELL: &str = "instances.cell";
const PLANNING: &str = reify_eval_solve::kind_ids::PLANNING.0;
const REPORT: &str = reify_eval_solve::kind_ids::REPORT.0;

/// One way a path is asked of a loaded program.
type Ask = fn(&mut Host, &Loaded, &InstancePath) -> Result<HostAnswer, DemandError>;

/// What `host` answers at each of `asked` of `loaded`.
fn answers(host: &mut Host, loaded: &Loaded, asked: &[(&str, Ask)]) -> Vec<HostAnswer> {
    asked
        .iter()
        .map(|(at, ask)| {
            ask(host, loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect()
}

/// The program `source` loaded at `Asm` on `host`, given `solving`.
fn loaded(host: &mut Host, source: &str, solving: &Solving) -> Loaded {
    load(
        host,
        &compiled(source),
        &solve_kinds(),
        &[in_entry("Asm")],
        &Settings::default(),
        solving,
    )
}

/// What the program `before`, each of `asked` asked of it, answers there
/// after it is edited into `after`, and the bodies that asking again ran.
/// The answers are those of a fresh load of `after`, and no core reports a
/// fault.
fn after_edit(
    (before, after): (&str, &str),
    solving: &Solving,
    asked: &[(&str, Ask)],
) -> (Vec<HostAnswer>, BodyRuns) {
    let mut host = solve_host();
    let first = loaded(&mut host, before, solving);
    answers(&mut host, &first, asked);
    let edited = first.edit(
        &compiled(after),
        &solve_kinds(),
        &[in_entry("Asm")],
        &Settings::default(),
    );
    let counted = host.body_runs();
    let again = answers(&mut host, &edited, asked);
    let runs = host.body_runs().since(&counted);
    assert_quiet(&mut host);

    let mut fresh_host = solve_host();
    let fresh = loaded(&mut fresh_host, after, solving);
    for (((at, _), again), fresh) in
        asked
            .iter()
            .zip(&again)
            .zip(answers(&mut fresh_host, &fresh, asked))
    {
        assert_eq!(*again, fresh, "`{at}` answers as a fresh load of {after:?}");
    }
    assert_quiet(&mut fresh_host);
    (again, runs)
}

/// The kinds `runs` counts a body of.
fn kinds_run(runs: &BodyRuns) -> Vec<&'static str> {
    runs.by_kind()
        .filter(|(_, count)| *count > 0)
        .map(|(kind, _)| kind)
        .collect()
}

/// Two parts, each of which decides its `x` from the `w` it is given.
/// `Asm.a` is given `w` as `argument` writes it.
fn parts(argument: &str) -> String {
    format!(
        "structure def Part {{ param w : Length = 5mm   pub let x : Length = auto   \
         constraint x == w }}\n\
         structure def Asm {{ sub a = Part(w: {argument})   sub b = Part(w: 20mm) }}\n"
    )
}

/// What [`after_edit`] gives for [`parts`] whose first argument is edited
/// from `before` to `after`, every path of the two parts asked.
fn parts_edited(before: &str, after: &str) -> (Vec<HostAnswer>, BodyRuns) {
    let tried: Vec<_> = (10..=21).map(|w| mm(f64::from(w))).collect();
    let solving = Solving::listing(candidates(&[("Asm.a.x", &tried), ("Asm.b.x", &tried)]));
    let asked: Vec<(&str, Ask)> = [
        "Asm.a.x",
        "Asm.b.x",
        "Asm",
        "Asm/problem",
        "Asm/solves",
        "Asm/summary",
        "Asm.a",
        "Asm.a.w",
        "Asm.a/constraint[0]",
        "Asm.a/problem",
        "Asm.a/solves",
        "Asm.b",
        "Asm.b.w",
        "Asm.b/constraint[0]",
        "Asm.b/problem",
        "Asm.b/solves",
    ]
    .map(|at| (at, Host::answer as Ask))
    .to_vec();
    after_edit((&parts(before), &parts(after)), &solving, &asked)
}

/// An edit of a literal argument changes its own unit's input alone
/// (contract 3.1), so the part it is given to is solved again, and no
/// instance, problem or planning node is found again. The solve's own run
/// shows the count is live.
#[test]
fn an_edit_of_a_literal_argument_solves_again_and_declares_nothing_again() {
    let (again, runs) = parts_edited("12mm", "14mm");
    assert_eq!(again[0], HostAnswer::Value(mm(14.0)), "`Asm.a.x`");
    assert_eq!(again[1], HostAnswer::Value(mm(20.0)), "`Asm.b.x`");
    for kind in [INSTANCE, PROBLEM, PLANNING] {
        assert_eq!(runs.of_kind(kind), 0, "no `{kind}` body runs: {runs:?}");
    }
    assert!(
        runs.of_kind(SOLVE_KIND) > 0,
        "the part given another length is solved again: {runs:?}"
    );
}

/// An argument written otherwise that gives the same value runs its cell,
/// and what reads the cell finds it unchanged.
#[test]
fn an_edit_of_an_argument_to_the_same_value_runs_its_cell_alone() {
    let (again, runs) = parts_edited("12mm", "12mm*1");
    assert_eq!(again[0], HostAnswer::Value(mm(12.0)), "`Asm.a.x`");
    assert_eq!(kinds_run(&runs), [CELL], "{runs:?}");
}

/// An edit of an argument's spacing alone changes no input (contract 3.1),
/// so it runs nothing.
#[test]
fn an_edit_of_an_argument_s_spacing_runs_nothing() {
    let (again, runs) = parts_edited("6mm*2", "6mm * 2");
    assert_eq!(again[0], HostAnswer::Value(mm(12.0)), "`Asm.a.x`");
    assert_eq!(kinds_run(&runs), Vec::<&str>::new(), "{runs:?}");
}

/// A ring of two solves, `a` given `b`'s `k` as `argument` writes it.
fn ring(argument: &str) -> String {
    format!(
        "{BEAM}structure def Asm {{ sub a : Beam {{ len = {argument} }}   \
         sub b = Beam(len: self.a.k) }}\n"
    )
}

/// The bodies run by asking a ring's two reports, and its two unknowns,
/// again after its first argument is edited from `before` to `after`. Both
/// reports name that argument as it is now written.
fn ring_edited(before: &str, after: &str) -> BodyRuns {
    let asked: [(&str, Ask); 4] = [
        ("Asm.a.k", Host::report),
        ("Asm.b.k", Host::report),
        ("Asm.a.k", Host::answer),
        ("Asm.b.k", Host::answer),
    ];
    let (again, runs) = after_edit((&ring(before), &ring(after)), &Solving::default(), &asked);
    for ((at, _), report) in asked.iter().zip(&again).take(2) {
        let HostAnswer::Report(ReportAnswer {
            for_loop: Some(report),
        }) = report
        else {
            panic!("`{at}`'s report node reports its loop, not {report:?}");
        };
        assert_eq!(
            report.closing_reads,
            [
                Some(format!("len = {after}")),
                Some("len: self.a.k".to_string())
            ],
            "`{at}`'s report names both arguments as now written"
        );
    }
    for answer in &again[2..] {
        assert_eq!(
            *answer,
            HostAnswer::Failed(AnswerFailure::Cycle),
            "each unknown of the ring answers cycle"
        );
    }
    runs
}

/// The report for a loop names an argument as it is now written after an
/// edit of its spacing alone, which runs nothing: the stored report names
/// the argument, and its text is attached when the report is shown.
#[test]
fn a_report_names_a_respaced_argument_as_now_written_and_nothing_runs() {
    let runs = ring_edited("self.b.k*1", "self.b.k * 1");
    assert_eq!(kinds_run(&runs), Vec::<&str>::new(), "{runs:?}");
}

/// An edit of what an argument on a ring computes runs the ring's cells
/// and solves again, which answer "cycle" again, so no report runs again;
/// each report names the argument as it is now written.
#[test]
fn a_report_names_an_edited_argument_as_now_written_and_no_report_runs() {
    let runs = ring_edited("self.b.k*1", "self.b.k*2");
    for kind in [INSTANCE, PROBLEM, PLANNING, REPORT] {
        assert_eq!(runs.of_kind(kind), 0, "no `{kind}` body runs: {runs:?}");
    }
    assert!(
        runs.of_kind(CELL) > 0,
        "the edited argument's cell runs again: {runs:?}"
    );
}
