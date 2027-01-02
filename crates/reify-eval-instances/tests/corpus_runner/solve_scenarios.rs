//! The solve's scenarios (docs/prds/instances-on-the-core.md section 10):
//! an unknown's cell, the `solves` seam it reads its decision from, and the
//! solve that decides it, the solve crate's reference over listed
//! candidates (docs/prds/solve-on-the-core.md 5.5; leaf ε₃, #11841, moved
//! them off the test solver of decision D8), driven through `Host` over
//! sources the second output compiles.

use reify_core::{DefinitionName, PathStep};
use reify_eval_core::{Cx, Failure, Hash128, Kind, KindId, Outcome, Produced};
use reify_eval_instances::{
    AnswerFailure, CallAnswer, ChildInstancesAnswer, Class, DecisionAnswer, Host, HostAnswer,
    InstanceFailure, KernelSlot, Loaded, MemberKinds, ProblemAnswer, ReasonAnswer, Registration,
    Settings, Totals, TrialStateAnswer, TrialVerdictAnswer, Unbuilt, VerdictAnswer,
};
use reify_eval_solve::ReferenceCandidates;

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{
    answers, assert_in_both_orders, candidates, mm, satisfied, summary_totals,
};
use crate::scenario_builders::{compiled, failed, in_entry, path};
use crate::solving::{SOLVE_KIND, Solving, host_and_kinds, load, solve_kinds};

/// A fresh host whose core evaluates the solve crate's kinds, loaded with
/// `source` at `roots` and the candidates `solving` for the reference.
fn solving_host(source: &str, roots: &[&str], solving: &ReferenceCandidates) -> (Host, Loaded) {
    let definitions = compiled(source);
    let roots: Vec<DefinitionName> = roots.iter().map(|root| in_entry(root)).collect();
    let (mut host, kinds) = host_and_kinds();
    let loaded = load(
        &mut host,
        &definitions,
        &kinds,
        &roots,
        &Settings::default(),
        &Solving::listing(solving.clone()),
    );
    (host, loaded)
}

/// What `at` answers, and how many times the solve crate's solve ran on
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
/// unknowns at `Asm` and `Asm/solves`, which it reads since `Asm` writes an
/// unknown (PRD solve-on-the-core 5.4), and in each Beam its `len`, its
/// constraint and the verdict on its arguments, which read `len`.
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
            // 12, and `Asm/solves` since PRD solve-on-the-core 5.4.
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 13,
            },
            "asked {asked:?}"
        );
    }
}

/// Scenario S5: the reference decides an unknown parameter under the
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
        &solve_kinds(),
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
        let answers = answers(SOURCE, "Rig", &solve_kinds(), Some(&solving), asked);
        assert_eq!(
            summary_totals(answers.last().expect("the summary is asked")),
            Totals::default(),
            "asked {asked:?}"
        );
    }
}

/// Scenario S3: an unknown whose guard is false is absent, is not
/// decided, and is left out of its owner's group, which holds the present
/// unknowns alone.
#[test]
fn scenario_s3() {
    const SOURCE: &str = "structure def Asm { param on : Bool = false   let x : Length = auto   \
                          constraint x == 20mm   where on { let y : Length = auto   constraint \
                          y == 5mm } }\n";
    let solving = candidates(&[("Asm.x", &[mm(10.0), mm(20.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.y", HostAnswer::Absent),
            ("Asm.x", HostAnswer::Value(mm(20.0))),
            ("Asm/constraint[0]", satisfied()),
            ("Asm/constraint[1]", HostAnswer::Absent),
        ],
    );
}

/// A sub that is absent, read as a value by a line in the braces of another
/// sub, or by an argument such a line reads, leaves the line undetermined.
/// No value of that other sub's unknown can change this, so its solve
/// leaves the line out and the other bound decides, as it does where the
/// line reads a member of the absent sub. With the sub present, the line
/// holds the unknown.
#[test]
fn a_line_that_reads_an_absent_sibling_as_a_value_is_left_out_of_the_solve() {
    let solving = candidates(&[("Asm.other.w", &[5.0, 6.0, 7.0, 8.0].map(mm))]);
    let undetermined = HostAnswer::Verdict(VerdictAnswer::Undetermined(Class::Other));
    for line in [
        "constraint w <= t_of(self.leaf)",
        "t = t_of(self.leaf)  constraint w <= t",
    ] {
        for (on, w, verdict) in [(false, 7.0, undetermined.clone()), (true, 6.0, satisfied())] {
            // Shown where the assertion below fails: which source it is of.
            println!("{line}, on = {on}");
            assert_in_both_orders(
                &format!(
                    "structure def Leaf {{ param t : Length = 1mm }}\n\
                     structure def Other {{ param t : Length = 1mm   param w : Length = auto }}\n\
                     fn t_of(leaf : Leaf) -> Length {{ leaf.t }}\n\
                     structure def Asm {{ param on : Bool = {on}   sub leaf : Leaf where on {{ t = \
                     6mm }}   sub other : Other {{ {line}   constraint w <= 7mm   maximize w }} }}\n"
                ),
                "Asm",
                &solve_kinds(),
                Some(&solving),
                &[
                    ("Asm.other.w", HostAnswer::Value(mm(w))),
                    ("Asm.other/braces/constraint[0]", verdict),
                    ("Asm.other/braces/constraint[1]", satisfied()),
                ],
            );
        }
    }
}

/// The program of a root `Asm` with the sub `leaf`, declared by `leaf`, and
/// an unknown `w` held by `line` and by 7 mm: `Asm`'s own where `own`, else
/// that of a second sub, `other`, in whose braces the lines are written.
/// With the paths of `w` and of `line`'s constraint.
fn asm_reading_its_leaf(leaf: &str, line: &str, own: bool) -> (String, [&'static str; 2]) {
    const DEFINITIONS: &str = "structure def Pin { param d : Length = 1mm }\n\
         structure def Leaf { param t : Length = 1mm   constraint t >= 1mm   sub pin : Pin }\n\
         structure def Switched { param t : Length = 1mm   param on : Bool   constraint t >= \
         1mm where on }\n\
         structure def Other { param w : Length = auto }\n";
    let lines = format!("{line}   constraint w <= 7mm   maximize w");
    let (written, at) = if own {
        let own = format!("param w : Length = auto   {lines}");
        (own, ["Asm.w", "Asm/constraint[0]"])
    } else {
        let braces = format!("sub other : Other {{ {lines} }}");
        (braces, ["Asm.other.w", "Asm.other/braces/constraint[0]"])
    };
    (
        format!("{DEFINITIONS}structure def Asm {{ {leaf}   {written} }}\n"),
        at,
    )
}

// Reproduces followup:13244:ce6c14d3017fbd9b.
/// A line that asks a structural query of a sub, or whether a member of it
/// is constrained, where the sub is absent or of undetermined presence. No
/// value of `w` can change whether `leaf` is there, so the solve leaves the
/// line out and the other bound decides, alike in the braces of a sibling
/// and in the owner's own body. With `leaf` present, the line holds `w`.
#[test]
fn a_line_that_queries_a_sub_that_may_be_absent_is_left_out_of_the_solve() {
    let undetermined = |class| HostAnswer::Verdict(VerdictAnswer::Undetermined(class));
    let presence = |class| failed(AnswerFailure::PresenceUndetermined(class));
    let of_count = [undetermined(Class::Other), undetermined(Class::Partial)];
    let guarded_by_count = [presence(Class::Other), presence(Class::Partial)];
    let guarded_by_constrained = [HostAnswer::Absent, presence(Class::Partial)];
    for (line, [absent, of_undetermined_presence]) in [
        (
            "constraint w <= self.leaf.children.count * 6mm",
            of_count.clone(),
        ),
        (
            "constraint w <= self.leaf.members.count * 6mm",
            of_count.clone(),
        ),
        (
            "constraint w <= self.leaf.descendants.count * 6mm",
            of_count,
        ),
        (
            "constraint w <= 6mm where self.leaf.children.count > 0",
            guarded_by_count,
        ),
        (
            "constraint w <= 6mm where constrained(self.leaf.t)",
            guarded_by_constrained,
        ),
    ] {
        for (on, w, answer) in [
            (" = false", 7.0, absent),
            ("", 7.0, of_undetermined_presence),
            (" = true", 6.0, satisfied()),
        ] {
            for own in [false, true] {
                // Shown where the assertion below fails: which source it is of.
                println!("{line}, on{on}, own = {own}");
                let leaf = format!("param on : Bool{on}   sub leaf : Leaf where on");
                let (source, [unknown, constraint]) = asm_reading_its_leaf(&leaf, line, own);
                assert_in_both_orders(
                    &source,
                    "Asm",
                    &solve_kinds(),
                    Some(&candidates(&[(unknown, &[5.0, 6.0, 7.0, 8.0].map(mm))])),
                    &[
                        (unknown, HostAnswer::Value(mm(w))),
                        (constraint, answer.clone()),
                    ],
                );
            }
        }
    }
}

/// A line guarded by whether a sub's member is constrained, where the guard
/// of the one constraint on that member has no value. No value of `w` can
/// give that guard one, so the solve leaves the line out and the other
/// bound decides, alike in the braces of a sibling and in the owner's own
/// body.
#[test]
fn a_line_guarded_by_constrained_is_left_out_where_the_constraint_s_guard_has_no_value() {
    for own in [false, true] {
        // Shown where the assertion below fails: which source it is of.
        println!("own = {own}");
        let (source, [unknown, constraint]) = asm_reading_its_leaf(
            "sub leaf : Switched",
            "constraint w <= 6mm where constrained(self.leaf.t)",
            own,
        );
        assert_in_both_orders(
            &source,
            "Asm",
            &solve_kinds(),
            Some(&candidates(&[(unknown, &[5.0, 6.0, 7.0, 8.0].map(mm))])),
            &[
                (unknown, HostAnswer::Value(mm(7.0))),
                (
                    constraint,
                    failed(AnswerFailure::PresenceUndetermined(Class::Other)),
                ),
            ],
        );
    }
}

/// A kind of the kernel slot whose every call fails, as a call fails where
/// the kernel cannot compute it.
struct FailingCall;

impl Kind for FailingCall {
    type Out = CallAnswer;
    const ID: KindId = KindId("corpus.failing-call");
    const VERSION: u32 = 1;

    async fn run(_: &Cx) -> Produced<CallAnswer> {
        Produced::Deterministic(Outcome::Failure(Failure::OfKind {
            kind: Self::ID,
            code: "no-answer",
        }))
    }

    fn content(out: &CallAnswer) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &CallAnswer) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}

/// A fresh host loaded with `source` at the root `Vol` and the candidates
/// `solving`, on which every call of `volume` fails.
fn failing_volume_host(source: &str, solving: &ReferenceCandidates) -> (Host, Loaded) {
    let registration = reify_eval_solve::kinds(Registration::new()).kind::<FailingCall>();
    let mut host = Host::debugging_with(registration);
    let slot = KernelSlot::empty().with_call("volume", FailingCall::ID);
    let loaded = load(
        &mut host,
        &compiled(source),
        &solve_kinds().with_kernel(slot),
        &[in_entry("Vol")],
        &Settings::default(),
        &Solving::listing(solving.clone()),
    );
    (host, loaded)
}

/// What is blocked by a built-in call that failed starts at the call, below
/// the node that asked it: the cell that asked it, a constraint that reads
/// that cell, and a constraint that asks a call itself.
#[test]
fn what_a_failed_call_blocks_starts_at_the_call() {
    const SOURCE: &str = "structure def Vol { let body = box(1mm, 1mm, 1mm)   let v = \
                          volume(body)   constraint v <= 1mm * 1mm * 1mm   constraint \
                          volume(body) <= 1mm * 1mm * 1mm }\n";
    let (mut host, loaded) = failing_volume_host(SOURCE, &candidates(&[]));
    for (at, start) in [
        ("Vol.v", "Vol.v/call[0]"),
        ("Vol/constraint[0]", "Vol.v/call[0]"),
        ("Vol/constraint[1]", "Vol/constraint[1]/call[0]"),
    ] {
        assert_eq!(
            host.answer(&loaded, &path(at)),
            Ok(failed(AnswerFailure::Blocked)),
            "`{at}`"
        );
        assert_eq!(
            host.blocked_by(&loaded, &path(at)),
            Ok(Some(vec![path(start).steps().to_vec()])),
            "`{at}`"
        );
    }
    assert_quiet(&mut host);
}

/// What is blocked by a guard that failed starts where the guard's failure
/// starts, not at the guarded node: the guarded constraint itself, and a
/// constraint that asks whether the member it is on is constrained.
#[test]
fn what_a_failed_guard_blocks_starts_where_the_guard_s_failure_starts() {
    const SOURCE: &str = "structure def Leaf { param t : Length = 1mm   let body = box(1mm, 1mm, \
                          1mm)   let v = volume(body)   constraint t >= 1mm where v <= 1mm * 1mm \
                          * 1mm }\nstructure def Vol { sub leaf : Leaf   constraint \
                          constrained(self.leaf.t) }\n";
    let (mut host, loaded) = failing_volume_host(SOURCE, &candidates(&[]));
    for at in ["Vol/constraint[0]", "Vol.leaf/constraint[0]"] {
        assert_eq!(
            host.answer(&loaded, &path(at)),
            Ok(failed(AnswerFailure::Blocked)),
            "`{at}`"
        );
        assert_eq!(
            host.blocked_by(&loaded, &path(at)),
            Ok(Some(vec![path("Vol.leaf.v/call[0]").steps().to_vec()])),
            "`{at}`"
        );
    }
    assert_quiet(&mut host);
}

/// What is blocked by a failed test of whether a sub's member is
/// constrained starts at the sub: the failure is the test's own, and no
/// typed step names the test's node.
#[test]
fn what_a_failed_constrained_test_of_a_sub_blocks_starts_at_the_sub() {
    const SOURCE: &str = "structure def Plate { param t : Length }\nstructure def Leaf { param t \
                          : Length = 1mm   let d = Plate(t: t) }\nstructure def Vol { sub leaf : \
                          Leaf   constraint constrained(self.leaf.t) }\n";
    let (mut host, loaded) = solving_host(SOURCE, &["Vol"], &candidates(&[]));
    let constraint = path("Vol/constraint[0]");
    assert_eq!(
        host.answer(&loaded, &constraint),
        Ok(failed(AnswerFailure::Blocked))
    );
    assert_eq!(
        host.blocked_by(&loaded, &constraint),
        Ok(Some(vec![path("Vol.leaf").steps().to_vec()]))
    );
    assert_quiet(&mut host);
}

/// So does what a failed test blocks where the value is given by path: the
/// test's node that refuses is the one for that path, in the sub whose
/// braces give it, and no typed step names it either.
#[test]
fn what_a_failed_constrained_test_through_a_path_blocks_starts_at_the_sub_given_it() {
    const SOURCE: &str = "structure def Plate { param t : Length }\nstructure def Leaf { param t \
                          : Length = 1mm }\nstructure def Mid { sub leaf : Leaf   let d = \
                          Plate(t: self.leaf.t) }\nstructure def Vol { param u : Length = 2mm   \
                          sub m : Mid { leaf.t = self.u }   constraint constrained(self.u) }\n";
    let (mut host, loaded) = solving_host(SOURCE, &["Vol"], &candidates(&[]));
    let constraint = path("Vol/constraint[0]");
    assert_eq!(
        host.answer(&loaded, &constraint),
        Ok(failed(AnswerFailure::Blocked))
    );
    assert_eq!(
        host.blocked_by(&loaded, &constraint),
        Ok(Some(vec![path("Vol.m").steps().to_vec()]))
    );
    assert_quiet(&mut host);
}

/// A candidate under which a built-in call fails is turned down by the
/// constraint that reads the call's cell, and the solve's answer names the
/// call as where the constraint's failure starts.
#[test]
fn a_solve_names_the_failed_call_that_turned_its_candidate_down() {
    const SOURCE: &str = "structure def Vol { param x : Length = auto   let body = box(x, x, \
                          x)   let v = volume(body)   constraint v <= 1mm * 1mm * 1mm }\n";
    let (mut host, loaded) = failing_volume_host(SOURCE, &candidates(&[("Vol.x", &[mm(5.0)])]));
    let steps = |at: &str| path(at).steps().to_vec();
    let solved = match host.solve(&loaded, &path("Vol.x")) {
        Ok(HostAnswer::Solve(solved)) => solved,
        other => panic!("`Vol.x`'s solve answers its decisions: {other:?}"),
    };
    let turned_down = TrialVerdictAnswer {
        constraint: steps("Vol/constraint[0]"),
        state: TrialStateAnswer::Failed {
            starts: vec![steps("Vol.v/call[0]")],
        },
    };
    assert_eq!(
        solved.decisions,
        [(
            steps("Vol.x"),
            DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
                turned_down: vec![turned_down],
                inner: None,
            })
        )]
    );
    assert_quiet(&mut host);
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
        &solve_kinds(),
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
        let answers = answers(SOURCE, "Outer", &solve_kinds(), Some(&solving), asked);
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
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.a.t", HostAnswer::Value(mm(6.0))),
            ("Asm.b.t", HostAnswer::Value(mm(3.0))),
            ("Asm.b/braces/constraint[0]", satisfied()),
        ],
    );
    for asked in [&["Asm/summary"][..], &["Asm.b.t", "Asm/summary"][..]] {
        let answers = answers(SOURCE, "Asm", &solve_kinds(), Some(&solving), asked);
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
    assert_quiet(&mut host);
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
    assert_quiet(&mut host);
}

/// Scenario S6: an owner's solve nests the solve of an instance below it.
/// A made instance given the owner's unknown is decided again under each of
/// the owner's trials, so its `depth` follows the `w` the owner takes. A
/// constraint in a sub's braces that reads the owner's unknown is read by
/// the sub's solve under the owner's trial, before that solve opens its
/// view, so the two are decided together with no cycle.
#[test]
fn scenario_s6() {
    const MADE: &str = "structure def Slot { param width : Length   param depth : Length = auto \
                        constraint depth == width / 2 }\nstructure def Asm { let w : Length = \
                        auto   constraint w == 8mm   let c = Slot(width: w)   let dd = c.depth \
                        }\n";
    let solving = candidates(&[
        ("Asm.w", &[mm(6.0), mm(8.0)]),
        ("Asm.c/made[0].depth", &[mm(3.0), mm(4.0)]),
    ]);
    assert_in_both_orders(
        MADE,
        "Asm",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.w", HostAnswer::Value(mm(8.0))),
            ("Asm.c/made[0].depth", HostAnswer::Value(mm(4.0))),
            ("Asm.dd", HostAnswer::Value(mm(4.0))),
        ],
    );

    const BRACES: &str = "structure def Motor { param shaft_d : Length = auto   constraint \
                          shaft_d >= 4mm   constraint shaft_d <= 20mm }\nstructure def Rig { let \
                          w : Length = auto   constraint w == 10mm   sub m : Motor { constraint \
                          shaft_d == w + 5mm } }\n";
    let solving = candidates(&[
        ("Rig.w", &[mm(5.0), mm(10.0)]),
        ("Rig.m.shaft_d", &[mm(10.0), mm(15.0)]),
    ]);
    assert_in_both_orders(
        BRACES,
        "Rig",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Rig.w", HostAnswer::Value(mm(10.0))),
            ("Rig.m.shaft_d", HostAnswer::Value(mm(15.0))),
            ("Rig.m/braces/constraint[0]", satisfied()),
        ],
    );
}

/// Scenario S9 (design 6.4, requirement 2): an owner's unknown given to a
/// sub whose own constraints hold for one argument only is decided there.
/// Under `len := 10mm` the sub's solve finds no `k`, so the owner rejects
/// that trial and takes 48 mm, where the sub takes 2 mm.
#[test]
fn scenario_s9() {
    const SOURCE: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                          constraint k == 2mm   constraint len + k == 50mm }\nstructure def Asm { \
                          sub a : Beam { len = auto } }\n";
    let solving = candidates(&[
        ("Asm/auto[a.len]", &[mm(10.0), mm(48.0)]),
        ("Asm.a.k", &[mm(2.0)]),
    ]);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.a.len", HostAnswer::Value(mm(48.0))),
            ("Asm.a.k", HostAnswer::Value(mm(2.0))),
            ("Asm.a/constraint[1]", satisfied()),
        ],
    );
}

/// Scenario S10 (PRD 5.6 item 6): a sub's solve reads only what its own
/// problem lists. `m`'s constraints never read `note`, so writing the
/// owner's unknown `w` for it leaves `m`'s solve outside `Asm`'s: deciding
/// `m.d` runs exactly as many solves as with `note` a constant. The count
/// is the core's own, never a clock.
#[test]
fn scenario_s10() {
    let source = |note: &str| {
        format!(
            "structure def Motor {{ param d : Length = auto   param note : Length = 0mm   \
             constraint d >= 4mm   constraint d <= 4mm }}\nstructure def Asm {{ let w : Length \
             = auto   constraint w == self.m.d * 2   sub m : Motor {{ note = {note} }} }}\n"
        )
    };
    let solving = candidates(&[("Asm.w", &[mm(8.0)]), ("Asm.m.d", &[mm(4.0)])]);

    assert_in_both_orders(
        &source("w"),
        "Asm",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.w", HostAnswer::Value(mm(8.0))),
            ("Asm.m.d", HostAnswer::Value(mm(4.0))),
        ],
    );
    let runs_for = |note: &str| {
        let (mut host, loaded) = solving_host(&source(note), &["Asm"], &solving);
        let answered = answer_and_solve_runs(&mut host, &loaded, "Asm.m.d");
        assert_quiet(&mut host);
        answered
    };
    let (written_w, runs_with_w) = runs_for("w");
    let (written_constant, runs_with_constant) = runs_for("1mm");
    assert_eq!(written_w, HostAnswer::Value(mm(4.0)));
    assert_eq!(written_constant, HostAnswer::Value(mm(4.0)));
    assert_eq!(
        runs_with_w, runs_with_constant,
        "`m`'s solve never reads `note`, so `Asm`'s is not run for it"
    );
}

/// A `param`'s default that writes a constructor `auto` reads it at its
/// owner's `/auto[site]` also where it runs as the false side of a guarded
/// braces assignment: `h`'s `p` is made with the 3 mm its owner decides.
#[test]
fn a_guarded_braces_default_reads_its_constructor_auto_at_its_owner() {
    const SOURCE: &str = "structure def Plate { param t : Length }\nstructure def Holder { param p \
                          : Plate = Plate(t: auto)   let pt = p.t }\nstructure def Asm { param on \
                          : Bool = false   sub h : Holder { p = Plate(t: 2mm) where on } }\n";
    let solving = candidates(&[("Asm.h/auto[p#0.t]", &[mm(3.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Asm.h/auto[p#0.t]", HostAnswer::Value(mm(3.0))),
            ("Asm.h.pt", HostAnswer::Value(mm(3.0))),
        ],
    );
}

/// Every step list `problem` holds: its unknowns, constraints and
/// objectives with their guards, and its children's guards and counts.
fn problem_paths(problem: &ProblemAnswer) -> Vec<&[PathStep]> {
    let unknowns = problem.unknowns.iter().flat_map(|unknown| {
        std::iter::once(unknown.at.as_slice())
            .chain(unknown.guards.iter().map(Vec::as_slice))
            .chain(unknown.given_under.as_deref())
    });
    let constraints = problem.constraints.iter().flat_map(|constraint| {
        std::iter::once(constraint.at.as_slice()).chain(constraint.guards.iter().map(Vec::as_slice))
    });
    let objectives = problem
        .objectives
        .iter()
        .flat_map(|objective| objective.guards.iter().map(Vec::as_slice));
    let children = problem.children.iter().flat_map(|child| {
        let count = match &child.instances {
            ChildInstancesAnswer::Counted { count } => Some(count.as_slice()),
            ChildInstancesAnswer::One { .. } | ChildInstancesAnswer::Keyed(_) => None,
        };
        child.guards.iter().map(Vec::as_slice).chain(count)
    });
    unknowns
        .chain(constraints)
        .chain(objectives)
        .chain(children)
        .collect()
}

/// Scenario S4 (PRD 5.6 item 10): a purpose only checks. The only value
/// `Bracket`'s own constraints allow, 2 mm, violates the purpose it
/// applies, and is decided as it would be without the purpose line; its
/// own constraints hold and the purpose's is violated. `Bracket`'s problem
/// lists nothing at or below `/purpose[0]`: exclusion by path.
#[test]
fn scenario_s4() {
    const SOURCE: &str = "purpose robust(subject : Structure) { constraint subject.t >= 3mm }\n\
                          structure def Bracket { param t : Length = auto   constraint t >= 1mm \
                            constraint t <= 2mm   purpose robust(self) }\n";
    let solving = candidates(&[("Bracket.t", &[mm(3.0), mm(2.0)])]);

    assert_in_both_orders(
        SOURCE,
        "Bracket",
        &solve_kinds(),
        Some(&solving),
        &[
            ("Bracket.t", HostAnswer::Value(mm(2.0))),
            ("Bracket/constraint[0]", satisfied()),
            ("Bracket/constraint[1]", satisfied()),
            (
                "Bracket/purpose[0]/constraint[0]",
                HostAnswer::Verdict(VerdictAnswer::Violated),
            ),
        ],
    );

    let [HostAnswer::Problem(problem)] = &answers(
        SOURCE,
        "Bracket",
        &solve_kinds(),
        Some(&solving),
        &["Bracket/problem"],
    )[..] else {
        panic!("Bracket's problem is answered");
    };
    let purpose = PathStep::Purpose(0);
    for at in problem_paths(problem) {
        assert!(
            !at.contains(&purpose),
            "{at:?} is at or below `/purpose[0]`, in {problem:?}"
        );
    }
    let constraints: Vec<&[PathStep]> = problem
        .constraints
        .iter()
        .map(|constraint| constraint.at.as_slice())
        .collect();
    assert_eq!(
        constraints,
        [
            &[PathStep::Constraint(0)][..],
            &[PathStep::Constraint(1)][..]
        ]
    );
}
