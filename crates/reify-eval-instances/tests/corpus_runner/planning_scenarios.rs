//! The scenarios of the planning node (docs/prds/solve-on-the-core.md
//! sections 5.4 and 10), built by leaf δ (#11839), each on a host with the
//! solve crate's kinds at every instance's `solves`.
//!
//! H2, as δ answers it: a group the solve cannot be solved for yet answers
//! the failure "not built yet" naming its kind and the task that builds it,
//! and the rest of the design is answered. A source reaches two such kinds
//! end to end: an unknown inside structure another unknown of its group
//! controls (#11864), and pose unknowns alone (#11860). The third kind the
//! planning step answers, pose and real unknowns in one part (#11864), no
//! source can form today, since no constraint reads a pose before the
//! geometry kinds (#10611), so each placement forms a group of its own; the
//! classifier's unit test in reify-eval-solve's `unbuilt_kinds.rs` holds
//! it. Leaf ζ (#11842) adds several tied unknowns (#12086): a part of two
//! real unknowns that every listed value fits and no objective reads,
//! beside a part the reference decides, answers "not built yet" for every
//! unknown of the group.
//!
//! The entry `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open`
//! carries the structure model, but its rows at `Asm.b`, `Asm/auto[b.len]`
//! and `Asm.b.len` are disputed under esc-11839-1: `b`'s guard reads the
//! failed `Asm.x` and is blocked by it, and a failed guard blocks what it
//! guards (the instance plan's D13 item 17). So H2 asserts none of them.

use reify_core::PathStep;
use reify_eval_core::KindId;
use reify_eval_instances::{
    AnswerFailure, GroupAnswer, HostAnswer, InstanceFailure, MemberKinds, PlanningAnswer, Settings,
    SolveFailure, SummaryAnswer, Totals, Unbuilt, UnbuiltSolve,
};
use reify_eval_solve::kind_ids;

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{
    answers, answers_on, assert_in_both_orders_on, candidates, mm, satisfied, summary_totals,
};
use crate::scenario_builders::{compiled, failed, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

/// The failure "not built yet" for `kind`, as the host answers it.
pub fn not_built_yet(kind: UnbuiltSolve) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { kind }))
}

/// The planning answer whose groups hold the unknowns at `groups`, each a
/// path whose steps below its root are the unknown's.
pub fn planning(groups: &[&[&str]]) -> HostAnswer {
    HostAnswer::Planning(PlanningAnswer {
        groups: groups
            .iter()
            .map(|unknowns| GroupAnswer {
                unknowns: unknowns.iter().map(|at| below_root(at)).collect(),
            })
            .collect(),
    })
}

fn below_root(at: &str) -> Vec<PathStep> {
    path(at).steps().to_vec()
}

/// The structure model of the disputed entry, an independent unknown `y`,
/// and a part with no unknown, `w`, whose constraint is the third.
const STRUCTURE: &str = "structure def Beam { param len : Length   constraint len >= 10mm   \
                         constraint len <= 10mm }\nstructure def Asm {\n    let x : Length = \
                         auto\n    constraint x == 20mm\n    sub b : Beam where x > 15mm { len \
                         = auto }\n    let y : Length = auto\n    constraint y == 5mm\n    let w \
                         : Length = 3mm\n    constraint w > 0mm\n}\n";

/// Two real unknowns `a` and `b` that every listed value fits and no
/// objective reads, one part, beside `c`, which `c == 5mm` decides; the
/// guarded constraint, whose guard is false, joins `a` and `c` in one group.
const SEVERAL_TIED: &str = "structure def S { param link : Bool = false   let a : Length = \
                            auto   let b : Length = auto   let c : Length = auto   constraint \
                            a >= 1mm   constraint b >= 1mm   constraint a + b <= 10mm   \
                            constraint c == 5mm   constraint a + c <= 100mm where link }\n";

/// A sub placed `at auto` beside nothing else to decide.
const POSE_ONLY: &str = "structure def Beam { param len : Length = 1mm }\nstructure def X { sub \
                         b : Beam at auto }\n";

#[test]
fn scenario_h2_solve() {
    let kinds = solve_kinds();
    let structure = UnbuiltSolve::StructureControlledBySameSolve;
    assert_in_both_orders_on(
        solve_host,
        STRUCTURE,
        "Asm",
        &kinds,
        None,
        &[
            (
                "Asm/solves",
                planning(&[&["Asm.x", "Asm/auto[b.len]"], &["Asm.y"]]),
            ),
            ("Asm.x", not_built_yet(structure)),
            ("Asm.y", not_built_yet(UnbuiltSolve::RealSearch)),
            ("Asm/constraint[2]", satisfied()),
        ],
    );
    assert_eq!(structure.task(), 11864, "the decision task builds it");
    assert_eq!(
        UnbuiltSolve::RealSearch.task(),
        11848,
        "`y` is listed no candidates: leaf λ builds the real search that would derive them"
    );
    for asked in [&["Asm/summary"][..], &["Asm.x", "Asm/summary"][..]] {
        let answered = answers_on(solve_host(), STRUCTURE, "Asm", &kinds, None, asked);
        // Failed, 7: the members `x`, `y` and `b`, and two cells that are
        // no member, `b`'s guard and `auto[b.len]`, each blocked by `x`;
        // the constraints on `x` and `y`, blocked. `w`'s holds.
        assert_eq!(
            summary_totals(answered.last().expect("the summary is asked")),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 7,
            },
            "asked {asked:?}"
        );
    }

    let pose = UnbuiltSolve::PoseUnknowns;
    assert_in_both_orders_on(
        solve_host,
        POSE_ONLY,
        "X",
        &kinds,
        None,
        &[
            ("X/solves", planning(&[&["X/auto[b/at]"]])),
            ("X/auto[b/at]", not_built_yet(pose)),
        ],
    );
    assert_eq!(pose.task(), 11860, "leaf φ builds it");
    let answered = answers_on(solve_host(), POSE_ONLY, "X", &kinds, None, &["X/summary"]);
    // Failed: the placement's unknown, and the placement cell reading it.
    assert_eq!(
        summary_totals(&answered[0]),
        Totals {
            violated: 0,
            undetermined: 0,
            failed: 2,
        }
    );

    let tied = UnbuiltSolve::SeveralTiedRealUnknowns;
    let lists = candidates(&[
        ("S.a", &[mm(2.0), mm(4.0)]),
        ("S.b", &[mm(2.0), mm(4.0)]),
        ("S.c", &[mm(5.0), mm(6.0)]),
    ]);
    assert_in_both_orders_on(
        solve_host,
        SEVERAL_TIED,
        "S",
        &kinds,
        Some(&lists),
        &[
            ("S/solves.a", not_built_yet(tied)),
            ("S/solves.b", not_built_yet(tied)),
            ("S/solves.c", not_built_yet(tied)),
        ],
    );
    assert_eq!(tied.task(), 12086, "the rooms search builds it");
}

/// A root that writes an objective and no unknown.
const OBJECTIVE_ONLY: &str = "pub structure def X { let w : Length = 3mm   minimize w }\n";

fn summary(answer: &HostAnswer) -> &SummaryAnswer {
    match answer {
        HostAnswer::Summary(summary) => summary,
        other => panic!("a summary is asked, not {other:?}"),
    }
}

/// The summary reads the planning node of an instance that writes an
/// objective (PRD 5.4), so a failure of it is counted: with no kind at
/// `solves`, the one failure is the planning node's. With the solve
/// crate's kinds the planning node answers no group, there being no
/// unknown, and the summary counts nothing for it.
#[test]
fn the_summary_counts_the_planning_node_of_an_instance_writing_an_objective() {
    let no_solve = answers(
        OBJECTIVE_ONLY,
        "X",
        &MemberKinds::built(),
        None,
        &["X/solves", "X/summary"],
    );
    assert_eq!(
        no_solve[0],
        failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
            Unbuilt::Solve
        )))
    );
    assert_eq!(summary(&no_solve[1]).members.failed, 1);
    assert_eq!(
        summary_totals(&no_solve[1]),
        Totals {
            violated: 0,
            undetermined: 0,
            failed: 1,
        }
    );

    let solved = answers_on(
        solve_host(),
        OBJECTIVE_ONLY,
        "X",
        &solve_kinds(),
        None,
        &["X/solves", "X/summary"],
    );
    assert_eq!(solved[0], planning(&[]));
    assert_eq!(summary_totals(&solved[1]), Totals::default());
}

/// An objective under a guard.
const OBJECTIVE_UNDER_GUARD: &str =
    "pub structure def X { let w : Length = 3mm   where w > 1mm { minimize w } }\n";

/// An objective under a guard in a sub's braces.
const BRACES_OBJECTIVE_UNDER_GUARD: &str = "structure def S { param w : Length = 2mm }\n\
                                            pub structure def B { sub s : S { where w > 1mm { \
                                            minimize w } } }\n";

/// An objective written plainly in a sub's braces.
const BRACES_OBJECTIVE: &str =
    "structure def S { param w : Length = 2mm }\npub structure def B { sub s : S { minimize w } }\n";

/// The summary reads the planning node of an instance that writes an
/// objective (PRD 5.4) wherever the objective is written, so a failure of it
/// is counted: under a `where` block of the instance's own table, under one
/// in a sub's braces, and plainly in a sub's braces. In each the objective
/// is written somewhere other than a top-level member of the instance's own
/// table. With no kind at `solves`, the planning node answers "not built"
/// and that is the model's one failure.
#[test]
fn the_summary_counts_the_planning_node_wherever_a_table_writes_its_objective() {
    for (source, root, at) in [
        (OBJECTIVE_UNDER_GUARD, "X", "X"),
        (BRACES_OBJECTIVE_UNDER_GUARD, "B", "B.s"),
        (BRACES_OBJECTIVE, "B", "B.s"),
    ] {
        let solves = format!("{at}/solves");
        let summary_at = format!("{at}/summary");
        let answered = answers(
            source,
            root,
            &MemberKinds::built(),
            None,
            &[&solves, &summary_at],
        );
        assert_eq!(
            answered[0],
            failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                Unbuilt::Solve
            ))),
            "{solves} of {source:?}"
        );
        assert_eq!(
            summary(&answered[1]).members.failed,
            1,
            "{summary_at} of {source:?}"
        );
        assert_eq!(
            summary_totals(&answered[1]),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 1,
            },
            "{summary_at} of {source:?}"
        );
    }
}

/// The kinds of the solve crate, whose body runs scenario I2 counts.
const SOLVE_CRATE_KINDS: [KindId; 4] = [
    kind_ids::PLANNING,
    kind_ids::SOLVE,
    kind_ids::DECISION,
    kind_ids::REPORT,
];

/// A part with a plain parameter and a constraint, no `auto` and no
/// objective; and one that writes one `auto` and a constraint on it.
const LEAVES: &str = "structure def Leaf { param t : Length = 2mm   constraint t > 1mm \
                      }\nstructure def Tuned { let x : Length = auto   constraint x == 2mm }\n";

/// A root with `subs` subs of `Leaf`, and, where `tuned`, one more of
/// `Tuned`.
fn hundred_subs(subs: usize, tuned: bool) -> String {
    let leaves: String = (0..subs)
        .map(|k| format!("    sub s{k} : Leaf\n"))
        .collect();
    let tuned = if tuned { "    sub tuned : Tuned\n" } else { "" };
    format!("{LEAVES}structure def Root {{\n{leaves}{tuned}}}\n")
}

/// The body runs of each of the solve crate's kinds, after asking the
/// root's summary and each sub's on a fresh solve-crate host.
fn solve_runs(source: &str, subs: usize, tuned: bool) -> [u64; 4] {
    let mut host = solve_host();
    let definitions = compiled(source);
    let loaded = load(
        &mut host,
        &definitions,
        &solve_kinds(),
        &[in_entry("Root")],
        &Settings::default(),
        &Solving::default(),
    );
    let mut asked: Vec<String> = vec!["Root/summary".to_owned()];
    asked.extend((0..subs).map(|k| format!("Root.s{k}/summary")));
    if tuned {
        asked.push("Root.tuned/summary".to_owned());
    }
    for at in &asked {
        host.answer(&loaded, &path(at))
            .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
    }
    assert_quiet(&mut host);
    let runs = host.body_runs();
    SOLVE_CRATE_KINDS.map(|kind| runs.of_kind(kind.0))
}

/// Scenario I2: an instance that writes neither an unknown nor an
/// objective runs no node of a solve. A root of 100 plain subs, its summary
/// and each sub's asked, runs none of the solve crate's kinds; the same
/// root with one more sub that writes an `auto` runs one planning node and
/// one solve, the summary reading the `auto`'s decision through them. The
/// two assertions of `tests/instance_cost` measure the same rule on the
/// host with no solve kind; no file there is edited, and that target runs
/// on the gate.
#[test]
fn scenario_i2() {
    assert_eq!(
        solve_runs(&hundred_subs(100, false), 100, false),
        [0, 0, 0, 0],
        "no solve-crate kind runs for 100 plain subs"
    );
    let [planning_runs, solve_runs_, _, report_runs] =
        solve_runs(&hundred_subs(100, true), 100, true);
    assert_eq!(planning_runs, 1, "one planning node, the tuned sub's");
    assert_eq!(solve_runs_, 1, "one solve, the tuned sub's group's");
    assert_eq!(report_runs, 0, "no report is asked");
}
