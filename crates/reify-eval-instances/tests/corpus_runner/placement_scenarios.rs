//! A sub's placement, `sub b : T at pose`, as a host sees it
//! (docs/prds/instances-on-the-core.md section 5.2): a cell of the declarer
//! at `/at[b]`, present under the sub's guards; `at auto`, an unknown of
//! the declarer at `/auto[b/at]` that its `problem` lists; and `at` on a
//! collection, which a compile refuses.

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, DiagnosticCode, PathName, PathStep};
use reify_eval_instances::{
    AnswerFailure, HostAnswer, MemberKinds, SolveFailure, Totals, UnbuiltSolve,
};

use crate::ordered_answers::{answers, assert_in_both_orders, candidates, mm, summary_totals};
use crate::scenario_builders::{compiled_with_errors, failed};
use crate::solving::solve_kinds;

const BEAM: &str = "structure def Beam { param len : Length = 1mm }\n";

/// A placement is a cell of the declarer at `/at[name]`: it answers what a
/// `let` of the same expression answers in the same definition, and is
/// present under the guards of its sub. A sub's guard is written before its
/// `at`.
#[test]
fn a_placement_is_a_cell_at_at_name_under_the_subs_guards() {
    let source = format!(
        "{BEAM}structure def Asm {{\n    param on : Bool = false\n    let p : Length = 2mm\n    \
         let same : Length = p\n    sub b : Beam at p\n    sub c : Beam where on at p\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let same = answers(&source, "Asm", &MemberKinds::built(), None, &["Asm.same"]);
    assert_eq!(same, [HostAnswer::Value(mm(2.0))]);
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm/at[b]", same[0].clone()),
            ("Asm/at[c]", HostAnswer::Absent),
            ("Asm.b", HostAnswer::Present),
        ],
    );
}

fn placement_site(sub: &str) -> AutoSite {
    AutoSite::new(
        AutoAnchor::Member {
            name: PathName::new(sub).expect("an identifier"),
            key: None,
        },
        vec![AutoSiteSegment::Placement],
    )
    .expect("one segment")
}

/// `at auto` is an unknown of the declarer at `/auto[name/at]`, present
/// under the sub's guards: its `problem` lists it, and the placement reads
/// its decision. The solve crate's reference answers a pose unknown "not
/// built yet", naming the leaf that builds pose unknowns (leaf φ, #11860),
/// even with a list given, and the placement reading it is blocked. That
/// the placement answers its unknown's decided value is held in src, where
/// a probe decides it: `solve_probe::tests::
/// a_placement_written_at_auto_answers_its_unknown_s_decision`. With no
/// solve supplied, the unknown and the placement reading it are blocked,
/// each counted once, as is `/solves`, which the summary reads since `Asm`
/// writes an unknown (PRD solve-on-the-core 5.4).
#[test]
fn at_auto_is_an_unknown_at_auto_name_at_listed_in_problem() {
    let source = format!(
        "{BEAM}structure def Asm {{\n    param on : Bool = true\n    sub b : Beam where on at \
         auto\n}}\n"
    );
    let solving = candidates(&[("Asm/auto[b/at]", &[mm(3.0)])]);
    let kinds = solve_kinds();

    let answered = answers(&source, "Asm", &kinds, Some(&solving), &["Asm/problem"]);
    let HostAnswer::Problem(problem) = &answered[0] else {
        panic!("Asm's problem is listed, not {:?}", answered[0]);
    };
    let unknown = problem
        .unknowns
        .iter()
        .find(|unknown| unknown.at == [PathStep::Auto(placement_site("b"))])
        .unwrap_or_else(|| panic!("b's placement is Asm's unknown: {:?}", problem.unknowns));
    assert_eq!(unknown.guards, [vec![PathStep::Guard(0)]]);

    let pose = UnbuiltSolve::PoseUnknowns;
    assert_eq!(pose.task(), 11860, "leaf φ builds pose unknowns");
    assert_in_both_orders(
        &source,
        "Asm",
        &kinds,
        Some(&solving),
        &[
            (
                "Asm/auto[b/at]",
                failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
                    kind: pose,
                })),
            ),
            ("Asm/at[b]", failed(AnswerFailure::Blocked)),
        ],
    );

    let blocked = failed(AnswerFailure::Blocked);
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[("Asm/auto[b/at]", blocked.clone()), ("Asm/at[b]", blocked)],
    );
    for asked in [&["Asm/summary"][..], &["Asm/at[b]", "Asm/summary"][..]] {
        let answered = answers(&source, "Asm", &MemberKinds::built(), None, asked);
        // The unknown, the placement and `Asm/solves` (PRD solve-on-the-core 5.4).
        assert_eq!(
            summary_totals(answered.last().expect("the summary is asked")),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 3,
            },
            "asked {asked:?}"
        );
    }
}

/// A placement belongs to a single sub: one written on a collection is
/// reported.
#[test]
fn at_on_a_collection_is_a_compile_error() {
    let source = format!(
        "{BEAM}structure def Asm {{\n    let p : Length = 2mm\n    sub vs : List<Beam> at p\n    \
         constraint vs.count == 2\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&source);
    let codes: Vec<Option<DiagnosticCode>> = errors.iter().map(|error| error.code).collect();
    assert_eq!(
        codes,
        [Some(DiagnosticCode::AtOnCollectionSub)],
        "{errors:?}"
    );
}
