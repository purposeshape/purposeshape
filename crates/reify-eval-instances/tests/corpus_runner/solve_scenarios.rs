//! The solve's scenarios (docs/prds/instances-on-the-core.md section 10):
//! an unknown's cell, the `solves` seam it reads its decision from, and the
//! test solver of decision D8, driven through `Host` over sources the second
//! output compiles.

use reify_core::{DefinitionName, DimensionVector};
use reify_eval_instances::{
    AnswerFailure, Host, HostAnswer, InstanceFailure, Loaded, MemberKinds, Settings,
    TestCandidates, Totals, Unbuilt, VerdictAnswer,
};
use reify_ir::Value;

use crate::scenario_builders::{compiled, failed, in_entry, path};
use crate::solving::{SOLVE_KIND, load};

/// What a fresh host, loaded with `source` and `member_kinds` at `root`,
/// answers at each of `paths`, asked in that order: with no solve, or,
/// where `solving` gives candidates, with the test solver over them.
fn answers(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&TestCandidates>,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let mut host = match solving {
        None => Host::new(),
        Some(_) => Host::with_test_solver(),
    };
    let loaded = load(
        &mut host,
        &definitions,
        member_kinds,
        &[in_entry(root)],
        &Settings::default(),
        solving,
    );
    paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect()
}

/// Asserts that `expected[i]` is what `paths[i]` answers, asked in order and
/// asked in reverse, each on a fresh host.
fn assert_in_both_orders(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&TestCandidates>,
    expected: &[(&str, HostAnswer)],
) {
    let in_order: Vec<&str> = expected.iter().map(|(at, _)| *at).collect();
    let reversed: Vec<&str> = in_order.iter().rev().copied().collect();
    let forward = answers(source, root, member_kinds, solving, &in_order);
    let backward = answers(source, root, member_kinds, solving, &reversed);
    for ((at, answer), (forward, backward)) in expected
        .iter()
        .zip(forward.iter().zip(backward.iter().rev()))
    {
        assert_eq!(forward, answer, "`{at}` asked in order");
        assert_eq!(backward, answer, "`{at}` asked in reverse");
    }
}

fn mm(millimetres: f64) -> Value {
    Value::Scalar {
        si_value: millimetres / 1000.0,
        dimension: DimensionVector::LENGTH,
    }
}

fn satisfied() -> HostAnswer {
    HostAnswer::Verdict(VerdictAnswer::Satisfied)
}

fn summary_totals(answer: &HostAnswer) -> Totals {
    match answer {
        HostAnswer::Summary(summary) => summary.totals(),
        other => panic!("a summary is asked, not {other:?}"),
    }
}

/// The test solver's candidates: each path's list, in order.
fn candidates(lists: &[(&str, &[Value])]) -> TestCandidates {
    TestCandidates::new(
        lists
            .iter()
            .map(|(at, values)| (path(at), values.to_vec()))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|refusal| panic!("the candidates {lists:?} are taken: {refusal:?}"))
}

/// The table of member kinds this crate builds, its solve the test solver.
fn solving_kinds() -> MemberKinds {
    MemberKinds::built().with_test_solver()
}

/// A fresh host whose core evaluates the test solver, loaded with `source`
/// at `roots` and the candidates `solving`.
fn solving_host(source: &str, roots: &[&str], solving: &TestCandidates) -> (Host, Loaded) {
    let definitions = compiled(source);
    let roots: Vec<DefinitionName> = roots.iter().map(|root| in_entry(root)).collect();
    let mut host = Host::with_test_solver();
    let loaded = load(
        &mut host,
        &definitions,
        &solving_kinds(),
        &roots,
        &Settings::default(),
        Some(solving),
    );
    (host, loaded)
}

/// What `at` answers, and how many times the test solver's solve ran on
/// the host's core to answer it.
fn answer_and_solve_runs(host: &mut Host, loaded: &Loaded, at: &str) -> (HostAnswer, u64) {
    let before = host.body_runs();
    let answer = host
        .answer(loaded, &path(at))
        .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
    (answer, host.body_runs().since(&before).of_kind(SOLVE_KIND))
}

/// Scenario S7: with no solve supplied, `solves` answers no-kind-supplied,
/// naming the solve; a named unknown that reads its decision there is
/// blocked, and so is the constraint that reads the unknown.
#[test]
fn scenario_s7() {
    const SOURCE: &str = "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";
    let no_solve = InstanceFailure::NotBuilt(Unbuilt::Solve);
    assert_eq!(no_solve.code(), "no-kind-supplied");

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm/solves", failed(AnswerFailure::Instance(no_solve))),
            ("Asm.x", failed(AnswerFailure::Blocked)),
            ("Asm/constraint[0]", failed(AnswerFailure::Blocked)),
        ],
    );
}

/// Scenario S7 on unknowns with no name of their own: an `auto` written as
/// a sub's argument, in braces or a call, or as a keyed entry's, is a cell
/// of the instance that wrote it, at `/auto[site]`, blocked with no solve
/// supplied; the parameter it is written for reads it there and is blocked
/// too. The summary counts each failure once, where it is: the three
/// unknowns at `Asm`, and in each Beam its `len`, its constraint and the
/// verdict on its arguments, which read `len`.
#[test]
fn scenario_s7_unnamed() {
    const SOURCE: &str = "structure def Beam { param len : Length = 50mm   constraint len <= \
                          100mm }\nstructure def Asm { sub a : Beam { len = auto }   sub b = \
                          Beam(len: auto)   sub vents : Keyed<Beam> { \"k\" => { len = auto } \
                          } }\n";
    let blocked = failed(AnswerFailure::Blocked);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm/auto[a.len]", blocked.clone()),
            ("Asm/auto[b.len]", blocked.clone()),
            ("Asm/auto[vents[\"k\"].len]", blocked.clone()),
            ("Asm.a.len", blocked.clone()),
            ("Asm.b.len", blocked.clone()),
            ("Asm.vents[\"k\"].len", blocked.clone()),
        ],
    );
    for asked in [&["Asm/summary"][..], &["Asm.a.len", "Asm/summary"][..]] {
        let answers = answers(SOURCE, "Asm", &MemberKinds::built(), None, asked);
        assert_eq!(
            summary_totals(answers.last().expect("the summary is asked")),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 12,
            },
            "asked {asked:?}"
        );
    }
}

/// Scenario S5: the test solver decides an unknown parameter under the
/// constraints of its own definition and of the braces that wrote its sub,
/// which force a value the definition alone, whose first candidate is
/// 12 mm, would not choose.
#[test]
fn scenario_s5() {
    const SOURCE: &str = "structure def Motor { param shaft_d : Length = auto   constraint \
                          shaft_d >= 4mm   constraint shaft_d <= 20mm }\nstructure def Rig { \
                          sub motor : Motor { constraint shaft_d >= 20mm } }\n";
    let solving = candidates(&[("Rig.motor.shaft_d", &[mm(12.0), mm(25.0), mm(20.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Rig",
        &solving_kinds(),
        Some(&solving),
        &[
            ("Rig.motor.shaft_d", HostAnswer::Value(mm(20.0))),
            ("Rig.motor/braces/constraint[0]", satisfied()),
        ],
    );
    for asked in [
        &["Rig/summary"][..],
        &["Rig.motor.shaft_d", "Rig/summary"][..],
    ] {
        let answers = answers(SOURCE, "Rig", &solving_kinds(), Some(&solving), asked);
        assert_eq!(
            summary_totals(answers.last().expect("the summary is asked")),
            Totals::default(),
            "asked {asked:?}"
        );
    }
}

/// Scenario S3: an unknown whose guard is false is absent, is not
/// decided, and is left out of its owner's group, which the test solver
/// matches as the present unknowns alone.
#[test]
fn scenario_s3() {
    const SOURCE: &str = "structure def Asm { param on : Bool = false   let x : Length = auto   \
                          constraint x == 20mm   where on { let y : Length = auto   constraint \
                          y == 5mm } }\n";
    let solving = candidates(&[("Asm.x", &[mm(10.0), mm(20.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &solving_kinds(),
        Some(&solving),
        &[
            ("Asm.y", HostAnswer::Absent),
            ("Asm.x", HostAnswer::Value(mm(20.0))),
            ("Asm/constraint[0]", satisfied()),
            ("Asm/constraint[1]", HostAnswer::Absent),
        ],
    );
}

/// Scenario S2: a trial's substitution at an unknown's cell reaches
/// everything at and below its owner that reads it, the instances the
/// owner's cells made included, while the state around the owner sees
/// only the decided value.
///
/// With x the unknown: Asm's own bound is x <= 30 mm; the sub `p` needs
/// x >= 15 mm; the Plate `d` makes needs 40 mm - x >= 15 mm, so x <= 25 mm;
/// and Asm's constraint on `d` needs x <= 35 mm. So 10 mm is rejected only
/// by `p`, below the owner; 28 mm only by the instance `d` made, which the
/// constraint on `d` reads; 40 mm by Asm's own bound; and 20 mm is taken.
#[test]
fn scenario_s2() {
    const SOURCE: &str = "structure def Plate { param t : Length   constraint t >= 15mm }\n\
                          structure def Asm { pub let x : Length = auto   constraint x <= 30mm   \
                          sub p : Plate { t = x }   let d = Plate(t: 40mm - x)   constraint d.t \
                          >= 5mm }\nstructure def Outer { sub asm : Asm   let seen = self.asm.x \
                          }\n";
    let solving = candidates(&[("Outer.asm.x", &[mm(10.0), mm(28.0), mm(40.0), mm(20.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Outer",
        &solving_kinds(),
        Some(&solving),
        &[
            ("Outer.asm.x", HostAnswer::Value(mm(20.0))),
            ("Outer.seen", HostAnswer::Value(mm(20.0))),
            ("Outer.asm.p/constraint[0]", satisfied()),
            ("Outer.asm/constraint[0]", satisfied()),
            ("Outer.asm/constraint[1]", satisfied()),
        ],
    );
    for asked in [&["Outer/summary"][..], &["Outer.seen", "Outer/summary"][..]] {
        let answers = answers(SOURCE, "Outer", &solving_kinds(), Some(&solving), asked);
        assert_eq!(
            summary_totals(answers.last().expect("the summary is asked")),
            Totals::default(),
            "asked {asked:?}"
        );
    }
}

/// Scenario S8: a parameter whose default is `auto`, given an argument
/// under a guard, is that argument where the guard holds, with no solve
/// deciding it, and an unknown its instance's solve decides where the
/// guard is false.
#[test]
fn scenario_s8() {
    const SOURCE: &str = "structure def Plate { param t : Length = auto   constraint t >= 3mm }\n\
                          structure def Asm { param thick : Bool = true   param thin : Bool = \
                          false   sub a : Plate { t = 6mm where thick }   sub b : Plate { t = \
                          6mm where thin   constraint t <= 3mm } }\n";
    let solving = candidates(&[("Asm.b.t", &[mm(6.0), mm(3.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &solving_kinds(),
        Some(&solving),
        &[
            ("Asm.a.t", HostAnswer::Value(mm(6.0))),
            ("Asm.b.t", HostAnswer::Value(mm(3.0))),
            ("Asm.b/braces/constraint[0]", satisfied()),
        ],
    );
    for asked in [&["Asm/summary"][..], &["Asm.b.t", "Asm/summary"][..]] {
        let answers = answers(SOURCE, "Asm", &solving_kinds(), Some(&solving), asked);
        assert_eq!(
            summary_totals(answers.last().expect("the summary is asked")),
            Totals::default(),
            "asked {asked:?}"
        );
    }
}

/// A solve runs once for its owner, and its result is stored (contract 6):
/// asking one unknown runs it, and the owner's constraint and its other
/// unknown then read what it decided with no further run.
#[test]
fn a_solve_runs_once_for_every_reader_of_its_owner() {
    const SOURCE: &str = "structure def Asm { let x : Length = auto   let y : Length = auto   \
                          constraint x + y == 30mm   constraint x == 10mm }\n";
    let solving = candidates(&[
        ("Asm.x", &[mm(20.0), mm(10.0)]),
        ("Asm.y", &[mm(10.0), mm(20.0)]),
    ]);
    let (mut host, loaded) = solving_host(SOURCE, &["Asm"], &solving);

    assert_eq!(
        answer_and_solve_runs(&mut host, &loaded, "Asm.x"),
        (HostAnswer::Value(mm(10.0)), 1)
    );
    assert_eq!(
        answer_and_solve_runs(&mut host, &loaded, "Asm/constraint[0]"),
        (satisfied(), 0)
    );
    assert_eq!(
        answer_and_solve_runs(&mut host, &loaded, "Asm.y"),
        (HostAnswer::Value(mm(20.0)), 0)
    );
}

/// A solve owned by a sub, whose trials walk nothing above that sub, is
/// reused at a second place of its root (contract 5.3): each sub of the
/// root's second place reads what the root's own sub reads, so its unknown
/// costs no solve run there. Each Beam's solve runs once at the root, as
/// in the entry `child-auto-decided-per-instance`.
#[test]
fn a_sub_s_solve_is_reused_at_a_second_place() {
    const SOURCE: &str = "structure def Beam { param base : Length = 1mm   param len : Length = \
                          auto   constraint len == base * 2 }\nstructure def Asm { sub a : Beam \
                          { base = 1mm }   sub b : Beam { base = 2mm } }\nstructure def Holder { \
                          sub r : Asm }\n";
    let solving = candidates(&[
        ("Asm.a.len", &[mm(4.0), mm(2.0)]),
        ("Asm.b.len", &[mm(2.0), mm(4.0)]),
    ]);
    let (mut host, loaded) = solving_host(SOURCE, &["Asm", "Holder"], &solving);

    for (sub, decided) in [("a", mm(2.0)), ("b", mm(4.0))] {
        let at_root = format!("Asm.{sub}.len");
        let at_second_place = format!("Holder.r.{sub}.len");
        assert_eq!(
            answer_and_solve_runs(&mut host, &loaded, &at_root),
            (HostAnswer::Value(decided.clone()), 1),
            "`{at_root}` runs its solve"
        );
        assert_eq!(
            answer_and_solve_runs(&mut host, &loaded, &at_second_place),
            (HostAnswer::Value(decided), 0),
            "`{at_second_place}` reuses the solve `{at_root}` ran"
        );
    }
}
