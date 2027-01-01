//! The scenarios of what a solve that decided nothing shows beside its
//! unknown (docs/prds/solve-on-the-core.md sections 5.8 and 10), written by
//! leaf η (#11843): I4, the summary carrying an undecided unknown in its own
//! right with its reason, and `check` failing on it; what the summary counts
//! as failed; the `check` outcome with the flag for a partial design; H1 for
//! a solve, a decision asked by path with everything it carries; where a
//! blocked answer's failure starts; and K3, the report for a loop, which a
//! report node builds where its solve is on a ring.
//!
//! Each loads its model on the solve crate's kinds with the reference's
//! candidates, on a host in the core's debug mode, and asks its paths in
//! order and in reverse, each on a fresh host (K2). A source unit test
//! cannot link the solve crate, so these run in the runner.

use std::collections::BTreeSet;

use reify_core::{InstancePath, PathName, PathStep};
use reify_eval_instances::{
    AnswerFailure, BestPointAnswer, Check, DecisionAnswer, DemandError, Edge, Host, HostAnswer,
    Loaded, LoopReportAnswer, MemberKinds, ObjectiveLine, ReasonAnswer, ReportAnswer, Settings,
    SettledBy, Side, SolveFailure, StoppedBy, SummaryAnswer, Totals, TrialStateAnswer,
    TrialVerdictAnswer, Writer,
};
use reify_eval_source::{DefinitionList, Member, Sense, UnitId};
use reify_ir::Value;

use crate::compile_step::entry_file;
use crate::corpus_tree::{self, LoadedEntry};
use crate::debug_mode::assert_quiet;
use crate::decision_nodes::decision_node;
use crate::evaluate_step::entry_kinds;
use crate::ordered_answers::{candidates, mm};
use crate::scenario_builders::{BEAM, compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

fn member(name: &str) -> PathStep {
    PathStep::Member(PathName::new(name).expect("a test name is a name"))
}

/// What `paths` answer for `source` loaded at `root` with `kinds`, given
/// `solving`, asked in order on a fresh host; asked in reverse on another,
/// each path answers the same (K2). No fault of either core is reported.
fn in_both_orders(
    source: &str,
    root: &str,
    kinds: &MemberKinds,
    solving: &Solving,
    paths: &[&str],
) -> Vec<HostAnswer> {
    asked_in_both_orders(source, root, kinds, solving, paths, Host::answer)
}

/// What `ask` gives at each of `paths` for `source` loaded at `root` with
/// `kinds`, given `solving`, asked in order on a fresh host; asked in
/// reverse on another, each path gives the same (K2). No fault of either
/// core is reported.
fn asked_in_both_orders<T: PartialEq + std::fmt::Debug>(
    source: &str,
    root: &str,
    kinds: &MemberKinds,
    solving: &Solving,
    paths: &[&str],
    ask: fn(&mut Host, &Loaded, &InstancePath) -> Result<T, DemandError>,
) -> Vec<T> {
    let asked = |order: &[&str]| -> Vec<T> {
        let mut host = solve_host();
        let definitions = compiled(source);
        let loaded = load(
            &mut host,
            &definitions,
            kinds,
            &[in_entry(root)],
            &Settings::default(),
            solving,
        );
        let answers = order
            .iter()
            .map(|at| {
                ask(&mut host, &loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect();
        assert_quiet(&mut host);
        answers
    };
    let forward = asked(paths);
    let reversed: Vec<&str> = paths.iter().rev().copied().collect();
    let mut backward = asked(&reversed);
    backward.reverse();
    for ((at, forward), backward) in paths.iter().zip(&forward).zip(&backward) {
        assert_eq!(forward, backward, "`{at}` asked in order and in reverse");
    }
    forward
}

/// The decision node of the unknown at `unknown`, as path text.
fn node(unknown: &str) -> String {
    decision_node(&path(unknown))
        .unwrap_or_else(|| panic!("`{unknown}` names an unknown"))
        .to_string()
}

fn summary(answer: &HostAnswer) -> &SummaryAnswer {
    match answer {
        HostAnswer::Summary(summary) => summary,
        other => panic!("a summary is asked, not {other:?}"),
    }
}

fn undefined(answer: &HostAnswer) -> bool {
    matches!(answer, HostAnswer::Value(value) if value.is_undef())
}

/// The corpus entry `id`, whatever bookkeeping says of it: a scenario
/// reads a model by its entry.
fn entry(id: &str) -> LoadedEntry {
    let (entries, problems) = corpus_tree::load_corpus(&corpus_tree::corpus_root());
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    entries
        .into_iter()
        .find(|entry| entry.id.to_string() == id)
        .unwrap_or_else(|| panic!("the corpus has the entry `{id}`"))
}

/// What `paths` answer for the corpus entry `id` loaded at `root`, with
/// its table of member kinds and what it gives the solve, in both orders.
fn entry_answers(id: &str, root: &str, paths: &[&str]) -> Vec<HostAnswer> {
    entry_asked(id, root, paths, Host::answer)
}

/// What `ask` gives at each of `paths` for the corpus entry `id` loaded at
/// `root`, with its table of member kinds and what it gives the solve, in
/// both orders.
fn entry_asked<T: PartialEq + std::fmt::Debug>(
    id: &str,
    root: &str,
    paths: &[&str],
    ask: fn(&mut Host, &Loaded, &InstancePath) -> Result<T, DemandError>,
) -> Vec<T> {
    let entry = entry(id);
    let source = &entry_file(&entry)
        .unwrap_or_else(|| panic!("{id} has one entry file"))
        .text;
    let solving = Solving::of_entry(&entry).unwrap_or_else(|problem| panic!("{problem}"));
    asked_in_both_orders(source, root, &entry_kinds(&entry), &solving, paths, ask)
}

const LONE: &str = "structure def Lone { param x : Length = auto   constraint x >= 5mm   \
                    constraint x <= 3mm }\n";

const SPARE: &str = "structure def Spare { param n : Int = auto }\n";

/// The constraints `turned_down` names, each by its typed steps.
fn constraints(turned_down: &[TrialVerdictAnswer]) -> Vec<Vec<PathStep>> {
    turned_down
        .iter()
        .map(|verdict| verdict.constraint.clone())
        .collect()
}

/// I4 (PRD 10): an unknown a solve tried and did not decide shows in the
/// design's summary in its own right, with its reason, whether or not a
/// member reads it (Leo, 2026-12-08), and `check` fails on it. The three
/// totals a `summary` row compares still count only the constraints (the
/// F3 ruling's "summary 3 undetermined").
#[test]
fn scenario_i4() {
    let lone = Solving::listing(candidates(&[("Lone.x", &[mm(2.0), mm(4.0), mm(6.0)])]));
    let answers = in_both_orders(
        LONE,
        "Lone",
        &solve_kinds(),
        &lone,
        &[&node("Lone.x"), "Lone.x", "Lone/summary"],
    );
    let both = vec![vec![PathStep::Constraint(0)], vec![PathStep::Constraint(1)]];
    match &answers[0] {
        HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
            turned_down,
            ..
        })) => assert_eq!(constraints(turned_down), both),
        other => panic!("Lone.x's decision is no value fits, not {other:?}"),
    }
    assert!(
        undefined(&answers[1]),
        "Lone.x is undefined: {:?}",
        answers[1]
    );
    let lone_summary = summary(&answers[2]);
    assert_eq!(
        lone_summary.totals(),
        Totals {
            violated: 0,
            undetermined: 2,
            failed: 0
        }
    );
    match lone_summary.undecided.as_slice() {
        [unknown] => {
            assert_eq!(unknown.at, vec![member("x")]);
            match &unknown.reason {
                ReasonAnswer::NoValueFits { turned_down, .. } => {
                    assert_eq!(constraints(turned_down), both);
                }
                other => panic!("Lone.x is undecided for no value fits, not {other:?}"),
            }
        }
        other => panic!("the summary carries Lone.x undecided, alone: {other:?}"),
    }
    assert_eq!(lone_summary.check(), Check::Fails);

    let spare = Solving::listing(candidates(&[("Spare.n", &[Value::Int(1), Value::Int(2)])]));
    let answers = in_both_orders(SPARE, "Spare", &solve_kinds(), &spare, &["Spare/summary"]);
    let spare_summary = summary(&answers[0]);
    assert_eq!(spare_summary.totals(), Totals::default());
    match spare_summary.undecided.as_slice() {
        [unknown] => {
            assert_eq!(unknown.at, vec![member("n")]);
            assert_eq!(
                unknown.reason,
                ReasonAnswer::NotUnique {
                    shown: Box::new([Value::Int(1), Value::Int(2)])
                }
            );
        }
        other => panic!("the summary carries Spare.n undecided, alone: {other:?}"),
    }
    assert_eq!(
        spare_summary.check(),
        Check::Fails,
        "an undecided unknown nothing reads no longer passes silently"
    );

    let one = Solving::listing(candidates(&[("Spare.n", &[Value::Int(1)])]));
    let answers = in_both_orders(SPARE, "Spare", &solve_kinds(), &one, &["Spare/summary"]);
    let decided = summary(&answers[0]);
    assert!(decided.undecided.is_empty(), "{decided:?}");
    assert_eq!(decided.check(), Check::Passes);
}

/// A solve's failure is counted failed at its unknown (PRD 5.8), and the
/// summary lists each entry it counts failed, once: on the model of
/// `solve-left-out/counting-constraint-that-fails-blocks-the-solve`, `x`,
/// whose solve is blocked, and `blank`, which blocks it.
#[test]
fn a_solve_s_failure_is_counted_failed_at_its_unknown() {
    let answers = entry_answers(
        "solve-left-out/counting-constraint-that-fails-blocks-the-solve",
        "S",
        &["S/summary"],
    );
    let failed = &summary(&answers[0]).failed;
    for at in [vec![member("x")], vec![member("blank")]] {
        assert_eq!(
            failed.iter().filter(|listed| **listed == at).count(),
            1,
            "{at:?} is listed failed once: {failed:?}"
        );
    }
    assert_eq!(summary(&answers[0]).check(), Check::Fails);
}

/// `check` passes with the flag for a partial design where everything
/// undetermined is so only because a root parameter has no value (PRD 5.8,
/// the class paragraph): `solve-left-out/missing-root-parameter-constraint-
/// left-out` at `Bracket`, whose stress constraint reads the root's `load`.
#[test]
fn check_with_a_partial_cause_passes_with_the_partial_flag() {
    let answers = entry_answers(
        "solve-left-out/missing-root-parameter-constraint-left-out",
        "Bracket",
        &["Bracket/summary"],
    );
    let bracket = summary(&answers[0]);
    assert!(bracket.undecided.is_empty(), "{bracket:?}");
    assert_eq!(bracket.check(), Check::PassesWithPartialFlag);
}

/// An objective line of the definition of the instance `writer` steps
/// below the solve's instance.
fn line(writer: &[&str], text: &str, sense: Sense) -> ObjectiveLine {
    ObjectiveLine {
        writer: Writer::Below(writer.iter().map(|name| member(name)).collect()),
        line: text.into(),
        sense,
        in_braces_of: None,
    }
}

/// The decision of the unknown at `unknown` of the corpus entry `id`
/// loaded at `root`, asked by path at its decision node, in both orders.
fn decision_of(id: &str, root: &str, unknown: &str) -> DecisionAnswer {
    match entry_answers(id, root, &[&node(unknown)]).remove(0) {
        HostAnswer::Decision(decision) => decision,
        other => panic!("{unknown}'s decision node answers a decision, not {other:?}"),
    }
}

/// Whether `value` is a length within a nanometre of `millimetres`: a
/// value the default chose is found within the stated tolerance.
fn near(value: &Value, millimetres: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|metres| (metres - millimetres / 1000.0).abs() < 1e-9)
}

/// Scenario H1 (PRD 10) for a solve: a decision asked by path at its
/// decision node (`<owner>/solves.<unknown>`) is answered with everything
/// it carries, every name typed below the solve's instance (PRD 5.8, leaf
/// η #11843), and the same in either order of request on fresh hosts: what
/// settled a decided value (an objective's rank with its lines, the
/// default with its stretch, or pinned), and each reason with what it
/// carries. The name avoids reify-core's `scenario_h1`.
#[test]
fn scenario_h1_solve() {
    assert_eq!(
        decision_of(
            "solve-objectives/user-objective-ranks-before-the-used-parts-own",
            "Asm",
            "Asm.y",
        ),
        DecisionAnswer::Decided {
            value: mm(100.0),
            notes: Vec::new(),
            settled_by: SettledBy::Objective {
                rank: 0,
                lines: vec![line(&[], "maximize y", Sense::Maximize)],
            },
        }
    );

    match decision_of(
        "solve-objectives/default-settles-an-unknown-no-objective-reads",
        "Asm",
        "Asm.y",
    ) {
        DecisionAnswer::Decided {
            value,
            notes,
            settled_by: SettledBy::Default { stretch },
        } => {
            assert!(near(&value, 5.0), "Asm.y is 5 mm: {value:?}");
            assert!(notes.is_empty(), "{notes:?}");
            assert!(
                near(&stretch.low, 0.0),
                "the stretch is from 0 mm: {stretch:?}"
            );
            assert!(
                near(&stretch.high, 10.0),
                "the stretch is to 10 mm: {stretch:?}"
            );
        }
        other => panic!("Asm.y is settled by the default, not {other:?}"),
    }

    assert_eq!(
        decision_of(
            "solve-default/default-is-the-middle-of-the-widest-stretch-that-fits",
            "Pinned",
            "Pinned.x",
        ),
        DecisionAnswer::Decided {
            value: mm(20.0),
            notes: Vec::new(),
            settled_by: SettledBy::Pinned,
        }
    );

    assert_eq!(
        decision_of(
            "solve-counts/constraint-violated-at-every-value-still-counts",
            "Asm",
            "Asm.x",
        ),
        DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
            turned_down: vec![TrialVerdictAnswer {
                constraint: vec![PathStep::Constraint(1)],
                state: TrialStateAnswer::Violated,
            }],
            inner: None,
        })
    );

    assert_eq!(
        decision_of(
            "solve-objectives/not-unique-is-judged-unknown-by-unknown",
            "Lid",
            "Lid.clips",
        ),
        DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
            shown: Box::new([Value::Int(2), Value::Int(3)]),
        })
    );

    match decision_of(
        "solve-default/default-stretch-reaching-the-range-edge-is-none-found",
        "OneSidedProduct",
        "OneSidedProduct.t",
    ) {
        DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
            stopped_by,
            tie,
            best,
        }) => {
            assert_eq!(
                stopped_by,
                StoppedBy::RangeEdge {
                    edge: Edge::Upper,
                    missing_bound: Side::Above,
                }
            );
            assert!(tie.is_empty(), "{tie:?}");
            assert_eq!(
                best.as_deref(),
                Some(&BestPointAnswer {
                    values: vec![(vec![member("t")], mm(100.0))],
                    verdicts: vec![TrialVerdictAnswer {
                        constraint: vec![PathStep::Constraint(0)],
                        state: TrialStateAnswer::Satisfied,
                    }],
                }),
                "the best point is the upper listed value, where the run of fitting values \
                 reaches the edge"
            );
        }
        other => panic!("OneSidedProduct.t is none found, not {other:?}"),
    }

    assert_eq!(
        decision_of(
            "solve-ranks/one-rank-with-two-senses-or-two-dimensions",
            "Both",
            "Both.x",
        ),
        DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict {
            rank: 0,
            objectives: vec![
                line(&[], "minimize x", Sense::Minimize),
                line(&[], "maximize x", Sense::Maximize),
            ],
        })
    );

    assert_eq!(
        decision_of(
            "solve-objectives/objective-undetermined-under-fitting-trial",
            "Bracket",
            "Bracket.t",
        ),
        DecisionAnswer::NotDecided(ReasonAnswer::ObjectiveUndetermined {
            rank: 0,
            objective: line(&[], "minimize t * load", Sense::Minimize),
            term: 0,
            text: Some("t * load".into()),
            cause: vec![vec![member("load")]],
        })
    );
}

/// Where a blocked answer's failure starts (PRD 5.8; the corpus's
/// `blocked_by`), followed through the final answer by the one follower
/// the trial walk uses (leaf η #11843), on the model of
/// `solve-left-out/counting-constraint-that-fails-blocks-the-solve`: the
/// two constraints that read `x` start at `x`, whose solve's own failure is
/// where theirs starts; the one that reads `blank` at `blank`; `x` itself,
/// the solve's own failure, at what blocked its solve, `blank`; and a path
/// whose answer is no blocked failure (`blank`'s own failure, the instance)
/// at none.
#[test]
fn a_blocked_answer_names_where_its_failure_starts() {
    let starts = entry_asked(
        "solve-left-out/counting-constraint-that-fails-blocks-the-solve",
        "S",
        &[
            "S/constraint[0]",
            "S/constraint[1]",
            "S/constraint[2]",
            "S.x",
            "S/solves.x",
            "S.blank",
            "S",
        ],
        Host::blocked_by,
    );
    let x = Some(vec![vec![member("x")]]);
    let blank = Some(vec![vec![member("blank")]]);
    assert_eq!(
        starts,
        vec![
            x.clone(),
            x,
            blank.clone(),
            blank.clone(),
            blank,
            None,
            None
        ],
        "constraint[0], constraint[1], constraint[2], x, x's decision, blank, S"
    );
}

/// The loop report `answer` carries; none where it is no report for a
/// loop.
fn for_loop(answer: &HostAnswer) -> Option<&LoopReportAnswer> {
    match answer {
        HostAnswer::Report(ReportAnswer { for_loop }) => for_loop.as_ref(),
        _ => None,
    }
}

/// `places`, each by its member names, as a set.
fn place_set(places: &[Vec<PathStep>]) -> BTreeSet<String> {
    places.iter().map(|steps| format!("{steps:?}")).collect()
}

/// The places named by `names`, each a list of member names, as a set.
fn named_places(names: &[&[&str]]) -> BTreeSet<String> {
    let places: Vec<Vec<PathStep>> = names
        .iter()
        .map(|steps| steps.iter().map(|name| member(name)).collect())
        .collect();
    place_set(&places)
}

fn text_set(texts: &[&str]) -> BTreeSet<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

/// Asserts that `answer`, the report at `at`, reports the loop of a ring
/// of two solves, `a`'s and `b`'s: it names those two solves, `reads` as
/// the reads that close the loop as written, and the two places, `a.k`
/// and `b.k`, at which an `auto` would decide the loop in one place.
fn assert_reports_ring_of_two(at: &str, answer: &HostAnswer, reads: &[&str]) {
    let report = for_loop(answer)
        .unwrap_or_else(|| panic!("{at}'s report node reports a loop, not {answer:?}"));
    assert_eq!(
        place_set(&report.solves),
        named_places(&[&["a"], &["b"]]),
        "{at}: {report:?}"
    );
    assert_eq!(
        report
            .closing_reads
            .iter()
            .cloned()
            .collect::<Option<BTreeSet<_>>>(),
        Some(text_set(reads)),
        "{at}: {report:?}"
    );
    assert_eq!(
        place_set(&report.auto_at),
        named_places(&[&["a", "k"], &["b", "k"]]),
        "{at}: {report:?}"
    );
}

/// Scenario K3 (PRD 10): the report node of each solve on a ring builds
/// the report for the loop (PRD 5.4, 5.8; leaf η #11843), whichever solve
/// is asked first: on `solve-nesting/loop-between-solves-is-cycle`'s
/// `Asm`, the reports at `Asm.a.k` and `Asm.b.k` each name the two solves
/// below the writer `Asm`, the two reads that close the loop as written,
/// and the two places at which an `auto` would decide the loop in one
/// place; the two unknowns still answer "cycle".
#[test]
fn scenario_k3() {
    let id = "solve-nesting/loop-between-solves-is-cycle";
    let unknowns = ["Asm.a.k", "Asm.b.k"];
    let reports = entry_asked(id, "Asm", &unknowns, Host::report);
    for (at, answer) in unknowns.iter().zip(&reports) {
        assert_reports_ring_of_two(at, answer, &["len = self.b.k", "len = self.a.k"]);
    }
    assert_eq!(reports[0], reports[1], "one loop, one report");
    for (at, answer) in unknowns.iter().zip(entry_answers(id, "Asm", &unknowns)) {
        assert_eq!(
            answer,
            HostAnswer::Failed(AnswerFailure::Cycle),
            "{at} still answers cycle"
        );
    }
}

/// On `BEAM` and `model`, loaded at `root`, whose subs `a` and `b` are
/// each given the other's `k`: each of the two solves answers "cycle", and
/// the report at each names the ring of two, with `reads` the reads that
/// close it as written, and the two reports are one, whichever solve is
/// asked first.
fn assert_ring_of_two_is_reported(model: &str, root: &str, reads: &[&str]) {
    let source = format!("{BEAM}{model}");
    let unknowns = [format!("{root}.a.k"), format!("{root}.b.k")];
    let unknowns: Vec<&str> = unknowns.iter().map(String::as_str).collect();
    let none = Solving::listing_any(None);
    let solves = asked_in_both_orders(&source, root, &solve_kinds(), &none, &unknowns, Host::solve);
    for (at, solve) in unknowns.iter().zip(&solves) {
        assert_eq!(
            *solve,
            HostAnswer::Failed(AnswerFailure::Cycle),
            "{at}'s solve is on the ring"
        );
    }
    let reports = asked_in_both_orders(
        &source,
        root,
        &solve_kinds(),
        &none,
        &unknowns,
        Host::report,
    );
    for (at, answer) in unknowns.iter().zip(&reports) {
        assert_reports_ring_of_two(at, answer, reads);
    }
    assert_eq!(reports[0], reports[1], "one loop, one report");
}

/// A ring written in call form is reported as one written in braces is
/// (PRD 5.8, the report for a loop): `Asm`'s two beams are each given the
/// other's `k` by an argument in call form, `Beam(len: ..)`, with no
/// braces, so each solve's writer is `Asm` though neither sub writes
/// braces. The closing reads are named by the call-form text.
#[test]
fn a_ring_written_in_call_form_is_reported_from_each_solve() {
    assert_ring_of_two_is_reported(
        "structure def Asm { sub a = Beam(len: self.b.k)   sub b = Beam(len: self.a.k) }\n",
        "Asm",
        &["len: self.b.k", "len: self.a.k"],
    );
}

/// A ring half in braces and half in call form gives one report, the
/// same from either solve: `Mix`'s `a` is given `b`'s `k` in braces,
/// `{ len = .. }`, and `b` is given `a`'s in call form, `Beam(len: ..)`.
/// Each closing read is named by the text it is written in.
#[test]
fn a_ring_half_in_braces_and_half_in_call_form_gives_one_report() {
    assert_ring_of_two_is_reported(
        "structure def Mix { sub a : Beam { len = self.b.k }   sub b = Beam(len: self.a.k) }\n",
        "Mix",
        &["len = self.b.k", "len: self.a.k"],
    );
}

/// Three beams, two of them written with one text: each report names that
/// text once. The two arguments are two units, which a stored report names
/// apart, so it is where the report is shown that the text is told to be
/// one.
#[test]
fn two_arguments_written_alike_are_named_by_their_one_text_once() {
    let source = format!(
        "{BEAM}structure def Asm {{ sub a = Beam(len: self.b.k)   sub c = Beam(len: self.b.k)   \
         sub b = Beam(len: self.a.k + self.c.k) }}\n"
    );
    let unknowns = ["Asm.a.k", "Asm.b.k", "Asm.c.k"];
    let reports = asked_in_both_orders(
        &source,
        "Asm",
        &solve_kinds(),
        &Solving::listing_any(None),
        &unknowns,
        Host::report,
    );
    for (at, answer) in unknowns.iter().zip(&reports) {
        let report = for_loop(answer)
            .unwrap_or_else(|| panic!("{at}'s report node reports a loop, not {answer:?}"));
        let named = |text: &str| {
            report
                .closing_reads
                .iter()
                .filter(|read| read.as_deref() == Some(text))
                .count()
        };
        assert_eq!(named("len: self.b.k"), 1, "{at}: {report:?}");
        assert_eq!(named("len: self.a.k + self.c.k"), 1, "{at}: {report:?}");
        assert_eq!(report.closing_reads.len(), 2, "{at}: {report:?}");
    }
}

/// The unit of the first argument of the sub `sub` of the entry definition
/// `definition`.
fn first_argument_unit(definitions: &DefinitionList, definition: &str, sub: &str) -> UnitId {
    table_member(definitions, definition, sub).arguments[0]
        .unit
        .unwrap_or_else(|| panic!("the argument of `{definition}.{sub}` has a unit"))
}

/// The member `named` of the entry definition `definition`'s table.
fn table_member<'d>(definitions: &'d DefinitionList, definition: &str, named: &str) -> &'d Member {
    definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines `{definition}`"))
        .members
        .iter()
        .find(|member| {
            member
                .name
                .as_ref()
                .is_some_and(|name| name.as_str() == named)
        })
        .unwrap_or_else(|| panic!("`{definition}` declares `{named}`"))
}

/// A problem lists the children two definitions write: `Mix`'s own, and the
/// connector `Asm` writes in the braces of its sub `m`. An argument's unit
/// is numbered among its own definition's, so the connector's and one of
/// `Mix`'s are written alike with one number. The report finds the solve's
/// own instance among those children by what was written for it, so that
/// must say whose units it names.
#[test]
fn a_connector_written_in_braces_is_not_taken_for_a_sub_whose_unit_has_its_number() {
    let source = format!(
        "trait Shaft {{ param d : Length }}\n{BEAM}\
         structure def Mix {{ sub a = Beam(len: self.b.k)   sub b = Beam(len: self.a.k)   \
         port p : out Shaft {{ param d : Length = 1mm }}   \
         port q : in Shaft {{ param d : Length = 1mm }} }}\n\
         structure def Asm {{ sub m : Mix {{ connect p -> q : Beam {{ len = 1mm }} }} }}\n"
    );
    let definitions = compiled(&source);
    let connector = table_member(&definitions, "Asm", "m")
        .braces
        .as_ref()
        .and_then(|braces| {
            braces
                .iter()
                .find_map(|member| member.connection.as_ref()?.connector.as_ref())
        })
        .and_then(|connector| connector.arguments[0].unit)
        .expect("the connector's argument has a unit");
    assert!(
        ["a", "b"]
            .map(|sub| first_argument_unit(&definitions, "Mix", sub))
            .contains(&connector),
        "the premise: the connector's argument is numbered as one of `Mix`'s: {connector:?}"
    );

    let unknowns = ["Asm.m.a.k", "Asm.m.b.k"];
    let reports = asked_in_both_orders(
        &source,
        "Asm",
        &solve_kinds(),
        &Solving::listing_any(None),
        &unknowns,
        Host::report,
    );
    for (at, answer) in unknowns.iter().zip(&reports) {
        assert_reports_ring_of_two(at, answer, &["len: self.b.k", "len: self.a.k"]);
    }
}

/// A sub given its own result is a ring of one solve: the report names
/// that solve, the one read, and the one place
/// (`unknowns/sibling-or-self-result-arguments-cycle`'s `Loop`).
#[test]
fn a_self_loop_reports_its_own_solve() {
    let answers = entry_asked(
        "unknowns/sibling-or-self-result-arguments-cycle",
        "Loop",
        &["Loop.a.k"],
        Host::report,
    );
    assert_eq!(
        answers[0],
        HostAnswer::Report(ReportAnswer {
            for_loop: Some(LoopReportAnswer {
                solves: vec![vec![member("a")]],
                closing_reads: vec![Some("len = self.a.k * 2".to_string())],
                auto_at: vec![vec![member("a"), member("k")]],
            }),
        })
    );
}

/// A report node off a ring (PRD 5.4, as δ built it): where its solve
/// answers a result there is no loop to report, and where it answers a
/// failure of its own, here "not built yet" for pose unknowns, the report
/// node answers that failure.
#[test]
fn a_report_off_a_ring_answers_no_loop() {
    let one = Solving::listing(candidates(&[("One.x", &[mm(20.0)])]));
    let answers = asked_in_both_orders(
        "structure def One { param x : Length = auto   constraint x == 20mm }\n",
        "One",
        &solve_kinds(),
        &one,
        &["One.x"],
        Host::report,
    );
    assert_eq!(
        answers[0],
        HostAnswer::Report(ReportAnswer { for_loop: None })
    );

    let pose = "structure def Beam { param len : Length = 1mm }\nstructure def X { sub b : \
                Beam at auto }\n";
    let none = Solving::listing_any(None);
    let solves = asked_in_both_orders(
        pose,
        "X",
        &solve_kinds(),
        &none,
        &["X/auto[b/at]"],
        Host::solve,
    );
    assert!(
        matches!(
            solves[0],
            HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { .. }))
        ),
        "the pose solve is not built yet: {:?}",
        solves[0]
    );
    let reports = asked_in_both_orders(
        pose,
        "X",
        &solve_kinds(),
        &none,
        &["X/auto[b/at]"],
        Host::report,
    );
    assert_eq!(
        reports, solves,
        "the report answers its solve's own failure"
    );
}

/// A model whose solves meet a ring, read for its source: the entry `id`
/// at `root`, its `unknowns`, each read that could close a loop by its
/// text and the cell it gives, the instance owning each unknown, the
/// reads among them whose cells answer "cycle" (`cycling`, as measured)
/// and, for each unknown, the places of its group's unknowns (`groups`:
/// the `auto`s its report names).
struct RingModel {
    id: &'static str,
    root: &'static str,
    unknowns: &'static [&'static str],
    reads: &'static [(&'static str, &'static str)],
    owners: &'static [&'static str],
    cycling: &'static [&'static str],
    groups: &'static [&'static [&'static [&'static str]]],
}

/// A report whose solve meets its ring otherwise than through a read of
/// what it is given still answers a report, never "cycle" (PRD 8: the
/// report reads its solve plainly, off the ring), naming only reads whose
/// cells answer "cycle": on
/// `braces/guard-of-argument-reading-receivers-solve-left-open`'s source
/// (a disputed entry, read for its source only), `a`'s solve meets the
/// ring through the guard of the argument it is given; on
/// `braces/braces-constraint-reads-sibling-solved-value`'s `Pair`, two
/// braces constraints read each other's writer names, and each solve meets
/// the ring under a trial. In both models every solve answers "cycle",
/// each report names exactly its own solve and its group's `auto`s, and no
/// candidate read's cell answers "cycle", so no report names a closing
/// read (PRD 5.8, "As built (η)").
#[test]
fn a_report_whose_solve_reaches_a_ring_only_through_a_guard_names_what_it_finds() {
    let models = [
        RingModel {
            id: "braces/guard-of-argument-reading-receivers-solve-left-open",
            root: "Asm",
            unknowns: &["Asm.a.t", "Asm.a.w"],
            reads: &[("t = 6mm", "Asm.a.t")],
            owners: &["a"],
            cycling: &[],
            groups: &[&[&["a", "t"], &["a", "w"]], &[&["a", "t"], &["a", "w"]]],
        },
        RingModel {
            id: "braces/braces-constraint-reads-sibling-solved-value",
            root: "Pair",
            unknowns: &["Pair.a.shaft_d", "Pair.b.shaft_d"],
            reads: &[("b", "Pair.b"), ("a", "Pair.a")],
            owners: &["a", "b"],
            cycling: &[],
            groups: &[&[&["a", "shaft_d"]], &[&["b", "shaft_d"]]],
        },
    ];
    for RingModel {
        id,
        root,
        unknowns,
        reads,
        owners,
        cycling,
        groups,
    } in models
    {
        assert_eq!(groups.len(), unknowns.len(), "{id}: one group per unknown");
        let read_cells: Vec<&str> = reads.iter().map(|(_, cell)| *cell).collect();
        let measured: BTreeSet<String> = reads
            .iter()
            .zip(entry_answers(id, root, &read_cells))
            .filter(|(_, answer)| *answer == HostAnswer::Failed(AnswerFailure::Cycle))
            .map(|((text, _), _)| (*text).to_string())
            .collect();
        let cycling: BTreeSet<String> = cycling.iter().map(|text| (*text).to_string()).collect();
        assert_eq!(
            measured, cycling,
            "{id}: the candidate reads whose cells answer cycle"
        );
        let solves = entry_asked(id, root, unknowns, Host::solve);
        let reports = entry_asked(id, root, unknowns, Host::report);
        for ((((at, solve), answer), owner), group) in unknowns
            .iter()
            .zip(&solves)
            .zip(&reports)
            .zip(owners.iter().cycle())
            .zip(groups.iter())
        {
            assert_eq!(
                *solve,
                HostAnswer::Failed(AnswerFailure::Cycle),
                "{id}: {at}'s solve meets the ring"
            );
            let report = for_loop(answer).unwrap_or_else(|| {
                panic!("{id}: {at}'s solve is on a ring, so its report reports a loop: {answer:?}")
            });
            assert_eq!(
                report.solves,
                vec![vec![member(owner)]],
                "{id}: {at}'s report names exactly its own solve: {report:?}"
            );
            let closing: Option<BTreeSet<String>> = report.closing_reads.iter().cloned().collect();
            assert_eq!(
                closing,
                Some(cycling.clone()),
                "{id}: {at}'s report names exactly the reads whose cells answer cycle: {report:?}"
            );
            assert_eq!(
                place_set(&report.auto_at),
                named_places(group),
                "{id}: {at}'s report names exactly its group's unknowns: {report:?}"
            );
        }
    }
}
